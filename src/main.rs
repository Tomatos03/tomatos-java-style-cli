use std::io::{self, Read};
use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand, ValueEnum};

use tomatos_java_style::checker::check_source;
use tomatos_java_style::config::{Config, ConfigError, find_nearest_config};
use tomatos_java_style::diagnostic::{Diagnostic, print_diagnostic};
use tomatos_java_style::formatter::format_source;
use tomatos_java_style::project::{
    ProcessOptions, RunMode, diagnostic_from_format_error, discover_inputs, process_files,
    resolve_config_for_path,
};

#[derive(Debug, Parser)]
#[command(
    name = "jstyle",
    version,
    about = "Deterministic Java formatter and style checker"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Format Java files in place, or read stdin when the path is '-'.
    Format(Options),
    /// Check formatting and mechanically checkable built-in rules.
    Check(Options),
}

#[derive(Debug, clap::Args)]
struct Options {
    /// Files or directories. With no paths, source-dirs from jstyle.toml are
    /// used (supports `*` wildcards); empty source-dirs auto-discover src/main/java.
    #[arg(value_name = "PATH")]
    paths: Vec<PathBuf>,
    /// Override the first project-package prefix from jstyle.toml.
    #[arg(long)]
    project_package: Option<String>,
    /// Number of spaces per indentation level.
    #[arg(long)]
    indent_size: Option<usize>,
    /// Number of files processed concurrently.
    #[arg(long, default_value_t = default_jobs())]
    jobs: usize,
    /// Diagnostic serialization format.
    #[arg(long, value_enum, default_value_t = MessageFormat::Text)]
    message_format: MessageFormat,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum MessageFormat {
    Text,
    Json,
}

fn default_jobs() -> usize {
    std::thread::available_parallelism()
        .map(|value| value.get())
        .unwrap_or(1)
}

fn main() {
    let cli = Cli::parse();
    let code = match cli.command {
        Command::Format(options) => run(options, RunMode::Format),
        Command::Check(options) => run(options, RunMode::Check),
    };
    std::process::exit(code);
}

fn run(options: Options, mode: RunMode) -> i32 {
    let json = matches!(options.message_format, MessageFormat::Json);
    if options.paths.iter().any(|path| path == Path::new("-")) {
        if options.paths.len() != 1 {
            print_error(
                json,
                Diagnostic::error(
                    Path::new("-"),
                    "cli.stdin",
                    "stdin '-' cannot be combined with other paths",
                ),
            );
            return 2;
        }
        return run_stdin(mode, options.project_package, options.indent_size, json);
    }

    let root_config = if options.paths.is_empty() {
        let Some(path) = find_nearest_config(Path::new(".")) else {
            print_error(
                json,
                Diagnostic::error(
                    Path::new("jstyle.toml"),
                    "config.source-dirs",
                    ConfigError::MissingConfig.to_string(),
                ),
            );
            return 2;
        };
        match Config::from_file(&path).map(|config| {
            config
                .with_project_package(options.project_package.clone())
                .with_indent_size(options.indent_size)
        }) {
            Ok(config) => {
                if let Err(error) = config.validate(true) {
                    print_error(
                        json,
                        Diagnostic::error(&path, "config.source-dirs", error.to_string()),
                    );
                    return 2;
                }
                Some(config)
            }
            Err(error) => {
                print_error(
                    json,
                    Diagnostic::error(&path, "config.error", error.to_string()),
                );
                return 2;
            }
        }
    } else {
        None
    };

    let files = match discover_inputs(&options.paths, root_config.as_ref()) {
        Ok(files) if !files.is_empty() => files,
        Ok(_) => {
            print_error(
                json,
                Diagnostic::error(
                    Path::new("."),
                    "input.empty",
                    "no Java source files were found",
                ),
            );
            return 2;
        }
        Err(error) => {
            print_error(
                json,
                Diagnostic::error(Path::new("."), "input.error", error.to_string()),
            );
            return 2;
        }
    };

    let process_options = ProcessOptions {
        mode,
        jobs: options.jobs,
        json,
    };
    let summary = process_files(&files, &process_options, |path| {
        // Each file resolves its nearest configuration, including nested module configs.
        resolve_config_for_path(path, options.project_package.clone(), options.indent_size)
    });
    if mode == RunMode::Format {
        print_format_summary(&summary, json);
    }
    summary.exit_code(mode)
}

fn run_stdin(
    mode: RunMode,
    project_package: Option<String>,
    indent_size: Option<usize>,
    json: bool,
) -> i32 {
    let mut source = String::new();
    if let Err(error) = io::stdin().read_to_string(&mut source) {
        print_error(
            json,
            Diagnostic::error(Path::new("-"), "io.read", error.to_string()),
        );
        return 2;
    }
    let config = match find_nearest_config(Path::new(".")) {
        Some(path) => match Config::from_file(&path) {
            Ok(config) => config,
            Err(error) => {
                print_error(
                    json,
                    Diagnostic::error(&path, "config.error", error.to_string()),
                );
                return 2;
            }
        },
        None => Config::defaults(),
    }
    .with_project_package(project_package)
    .with_indent_size(indent_size);
    if let Err(error) = config.validate(false) {
        print_error(
            json,
            Diagnostic::error(Path::new("-"), "config.error", error.to_string()),
        );
        return 2;
    }
    let formatted = match format_source(&source, &config) {
        Ok(value) => value,
        Err(error) => {
            print_error(json, diagnostic_from_format_error(Path::new("-"), error));
            return 2;
        }
    };
    if mode == RunMode::Format {
        print!("{}", formatted.source);
        return 0;
    }
    let mut violations = 0;
    if formatted.source != source {
        violations += 1;
        print_error(
            json,
            Diagnostic::error(Path::new("-"), "format.diff", "stdin is not formatted"),
        );
    }
    let diagnostics = check_source(Path::new("-"), &source, &config);
    violations += diagnostics.len();
    for diagnostic in diagnostics {
        print_error(json, diagnostic);
    }
    if violations > 0 { 1 } else { 0 }
}

fn print_format_summary(summary: &tomatos_java_style::project::RunSummary, json: bool) {
    if json {
        println!(
            "{{\"mode\":\"format\",\"total\":{},\"formatted\":{},\"unchanged\":{},\"skipped\":{}}}",
            summary.total, summary.changed, summary.unchanged, summary.skipped
        );
    } else {
        eprintln!(
            "formatted {}, unchanged {}, skipped {}",
            summary.changed, summary.unchanged, summary.skipped
        );
    }
}

fn print_error(json: bool, diagnostic: Diagnostic) {
    print_diagnostic(&diagnostic, json);
}
