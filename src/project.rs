use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rayon::prelude::*;

use crate::checker::check_source;
use crate::config::{Config, ConfigError, find_nearest_config};
use crate::diagnostic::Diagnostic;
use crate::formatter::{FormatError, format_source};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunMode {
    Format,
    Check,
}

#[derive(Debug, Clone)]
pub struct ProcessOptions {
    pub mode: RunMode,
    pub jobs: usize,
    pub json: bool,
}

#[derive(Debug, Default)]
pub struct RunSummary {
    pub total: usize,
    pub changed: usize,
    pub unchanged: usize,
    pub skipped: usize,
    pub violations: usize,
    pub errors: usize,
}

impl RunSummary {
    pub fn exit_code(&self, mode: RunMode) -> i32 {
        if self.errors > 0 {
            2
        } else if self.violations > 0 || (mode == RunMode::Check && self.changed > 0) {
            1
        } else {
            0
        }
    }
}

pub fn resolve_config_for_path(
    path: &Path,
    override_package: Option<String>,
    override_indent_size: Option<usize>,
) -> Result<Config, ConfigError> {
    let config = match find_nearest_config(path) {
        Some(config_path) => Config::from_file(&config_path)?,
        None => Config::defaults(),
    }
    .with_project_package(override_package)
    .with_indent_size(override_indent_size);
    config.validate(false)?;
    Ok(config)
}

pub fn discover_inputs(
    paths: &[PathBuf],
    config: Option<&Config>,
) -> Result<Vec<PathBuf>, io::Error> {
    let roots: Vec<PathBuf> = if paths.is_empty() {
        config
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "source-dirs are required"))?
            .source_dirs
            .clone()
    } else {
        paths.to_vec()
    };
    let mut files = Vec::new();
    for root in roots {
        if root == Path::new("-") {
            continue;
        }
        if root.is_file() {
            if root.extension().is_some_and(|ext| ext == "java") {
                files.push(root);
            }
            continue;
        }
        collect_java_files(&root, &mut files)?;
    }
    files.sort();
    files.dedup();
    Ok(files)
}

fn collect_java_files(root: &Path, output: &mut Vec<PathBuf>) -> Result<(), io::Error> {
    if !root.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("input directory does not exist: {}", root.display()),
        ));
    }
    let mut entries = fs::read_dir(root)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|entry| entry.path());
    for entry in entries {
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path)?;
        if metadata.file_type().is_symlink() {
            continue;
        }
        if metadata.is_dir() {
            collect_java_files(&path, output)?;
        } else if path.extension().is_some_and(|ext| ext == "java") {
            output.push(path);
        }
    }
    Ok(())
}

pub fn process_files(
    files: &[PathBuf],
    options: &ProcessOptions,
    config_for: impl Fn(&Path) -> Result<Config, ConfigError> + Sync,
) -> RunSummary {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(options.jobs.max(1))
        .build()
        .expect("valid rayon thread pool");
    let mut results = pool.install(|| {
        files
            .par_iter()
            .map(|path| process_file(path, options, &config_for))
            .collect::<Vec<_>>()
    });
    results.sort_by(|a, b| a.0.cmp(&b.0));

    let mut summary = RunSummary {
        total: files.len(),
        ..RunSummary::default()
    };
    for (_, result) in results {
        match result {
            Ok(file_result) => {
                if file_result.changed {
                    summary.changed += 1;
                } else {
                    summary.unchanged += 1;
                }
                summary.violations += file_result.violations;
                for diagnostic in file_result.diagnostics {
                    print_diagnostic(&diagnostic, options.json);
                }
            }
            Err(diagnostic) => {
                summary.errors += 1;
                summary.skipped += 1;
                print_diagnostic(&diagnostic, options.json);
            }
        }
    }
    summary
}

struct FileResult {
    changed: bool,
    violations: usize,
    diagnostics: Vec<Diagnostic>,
}

fn process_file(
    path: &Path,
    options: &ProcessOptions,
    config_for: &impl Fn(&Path) -> Result<Config, ConfigError>,
) -> (PathBuf, Result<FileResult, Diagnostic>) {
    let result = (|| {
        let config = config_for(path)
            .map_err(|error| Diagnostic::error(path, "config.error", error.to_string()))?;
        let source = fs::read_to_string(path)
            .map_err(|error| Diagnostic::error(path, "io.read", error.to_string()))?;
        let formatted = format_source(&source, &config)
            .map_err(|error| diagnostic_from_format_error(path, error))?;
        let mut diagnostics = formatted.diagnostics;
        let changed = source != formatted.source;
        let mut violations = 0;
        if options.mode == RunMode::Check {
            if changed {
                violations += 1;
                diagnostics.push(Diagnostic::error(
                    path,
                    "format.diff",
                    "file is not formatted",
                ));
            }
            let rule_diagnostics = check_source(path, &source, &config);
            violations += rule_diagnostics.len();
            diagnostics.extend(rule_diagnostics);
        } else if changed {
            atomic_replace(path, formatted.source.as_bytes())
                .map_err(|error| Diagnostic::error(path, "io.write", error.to_string()))?;
        }
        Ok(FileResult {
            changed,
            violations,
            diagnostics,
        })
    })();
    (path.to_path_buf(), result)
}

pub fn diagnostic_from_format_error(path: &Path, error: FormatError) -> Diagnostic {
    match error {
        FormatError::Parse {
            line,
            column,
            message,
        } => Diagnostic::error(
            path,
            "format.parse",
            format!("Java source contains syntax errors: {message}"),
        )
        .at(line, column),
        error => Diagnostic::error(path, "format.parse", error.to_string()),
    }
}

fn atomic_replace(path: &Path, bytes: &[u8]) -> Result<(), io::Error> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("source.java");
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temporary = parent.join(format!(".{file_name}.jstyle-{nonce}.tmp"));
    let metadata = fs::metadata(path)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::set_permissions(&temporary, metadata.permissions())?;
    fs::rename(&temporary, path).inspect_err(|_error| {
        let _ = fs::remove_file(&temporary);
    })
}

fn print_diagnostic(diagnostic: &Diagnostic, json: bool) {
    if json {
        println!("{}", diagnostic.to_json());
    } else {
        eprintln!("{diagnostic}");
    }
}
