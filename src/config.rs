use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use thiserror::Error;

pub const DEFAULT_PROJECT_PACKAGE: &str = "com.cloudmall";
pub const DEFAULT_INDENT_SIZE: usize = 4;
pub const DEFAULT_JAVADOC_CONTENT_WIDTH: usize = 100;
pub const DEFAULT_LINE_WIDTH: usize = 100;
pub const DEFAULT_CHAIN_ARGUMENT_LINE_WIDTH: usize = 80;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileConfig {
    #[serde(rename = "project-package", default = "default_project_package")]
    pub project_package: String,
    #[serde(rename = "project-packages", default)]
    pub project_packages: Vec<String>,
    #[serde(rename = "source-dirs", default)]
    pub source_dirs: Vec<PathBuf>,
    #[serde(rename = "indent-size", default = "default_indent_size")]
    pub indent_size: usize,
    #[serde(
        rename = "javadoc-content-width",
        alias = "javadoc-line-width",
        default = "default_javadoc_content_width"
    )]
    pub javadoc_content_width: usize,
    #[serde(rename = "line-width", default = "default_line_width")]
    pub line_width: usize,
    #[serde(
        rename = "chain-argument-line-width",
        default = "default_chain_argument_line_width"
    )]
    pub chain_argument_line_width: usize,
}

impl Default for FileConfig {
    fn default() -> Self {
        Self {
            project_package: DEFAULT_PROJECT_PACKAGE.to_owned(),
            project_packages: vec![DEFAULT_PROJECT_PACKAGE.to_owned()],
            source_dirs: Vec::new(),
            indent_size: DEFAULT_INDENT_SIZE,
            javadoc_content_width: DEFAULT_JAVADOC_CONTENT_WIDTH,
            line_width: DEFAULT_LINE_WIDTH,
            chain_argument_line_width: DEFAULT_CHAIN_ARGUMENT_LINE_WIDTH,
        }
    }
}

fn default_project_package() -> String {
    DEFAULT_PROJECT_PACKAGE.to_owned()
}

fn default_indent_size() -> usize {
    DEFAULT_INDENT_SIZE
}

fn default_javadoc_content_width() -> usize {
    DEFAULT_JAVADOC_CONTENT_WIDTH
}

fn default_line_width() -> usize {
    DEFAULT_LINE_WIDTH
}

fn default_chain_argument_line_width() -> usize {
    DEFAULT_CHAIN_ARGUMENT_LINE_WIDTH
}

#[derive(Debug, Clone)]
pub struct Config {
    pub project_package: String,
    pub project_packages: Vec<String>,
    pub source_dirs: Vec<PathBuf>,
    pub indent_size: usize,
    pub javadoc_content_width: usize,
    pub line_width: usize,
    pub chain_argument_line_width: usize,
    pub path: Option<PathBuf>,
}

impl Config {
    pub fn from_file(path: &Path) -> Result<Self, ConfigError> {
        let text = fs::read_to_string(path).map_err(|source| ConfigError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        let raw: FileConfig = toml::from_str(&text).map_err(|source| ConfigError::Parse {
            path: path.to_path_buf(),
            source,
        })?;
        let base = path.parent().unwrap_or_else(|| Path::new("."));
        let project_packages = effective_project_packages(&raw);
        let source_dirs = raw
            .source_dirs
            .into_iter()
            .map(|dir| {
                if dir.is_absolute() {
                    dir
                } else {
                    base.join(dir)
                }
            })
            .collect();
        Ok(Self {
            project_package: project_packages.first().cloned().unwrap_or_default(),
            project_packages,
            source_dirs,
            indent_size: raw.indent_size,
            javadoc_content_width: raw.javadoc_content_width,
            line_width: raw.line_width,
            chain_argument_line_width: raw.chain_argument_line_width,
            path: Some(path.to_path_buf()),
        })
    }

    pub fn defaults() -> Self {
        Self {
            project_package: DEFAULT_PROJECT_PACKAGE.to_owned(),
            project_packages: vec![DEFAULT_PROJECT_PACKAGE.to_owned()],
            source_dirs: Vec::new(),
            indent_size: DEFAULT_INDENT_SIZE,
            javadoc_content_width: DEFAULT_JAVADOC_CONTENT_WIDTH,
            line_width: DEFAULT_LINE_WIDTH,
            chain_argument_line_width: DEFAULT_CHAIN_ARGUMENT_LINE_WIDTH,
            path: None,
        }
    }

    pub fn with_project_package(mut self, package: Option<String>) -> Self {
        if let Some(package) = package {
            let package = normalize_package_prefix(&package);
            if self.project_packages.is_empty() {
                self.project_packages.push(package);
            } else {
                self.project_packages[0] = package;
            }
            self.project_package = self.project_packages.first().cloned().unwrap_or_default();
        }
        self
    }

    pub fn with_project_packages(mut self, packages: Vec<String>) -> Self {
        self.project_packages = packages
            .into_iter()
            .map(|package| normalize_package_prefix(&package))
            .collect();
        self.project_package = self.project_packages.first().cloned().unwrap_or_default();
        self
    }

    pub fn with_indent_size(mut self, indent_size: Option<usize>) -> Self {
        if let Some(indent_size) = indent_size {
            self.indent_size = indent_size;
        }
        self
    }

    pub fn with_line_width(mut self, line_width: Option<usize>) -> Self {
        if let Some(line_width) = line_width {
            self.line_width = line_width;
        }
        self
    }

    pub fn validate(&self, require_source_dirs: bool) -> Result<(), ConfigError> {
        if self.project_packages.is_empty() {
            return Err(ConfigError::InvalidProjectPackage(String::new()));
        }
        for package in &self.project_packages {
            if package.is_empty()
                || package
                    .split('.')
                    .any(|part| part.is_empty() || !is_java_identifier(part))
            {
                return Err(ConfigError::InvalidProjectPackage(package.clone()));
            }
        }
        if self.indent_size == 0 {
            return Err(ConfigError::InvalidIndentSize);
        }
        if self.javadoc_content_width == 0 {
            return Err(ConfigError::InvalidJavadocContentWidth);
        }
        if self.line_width == 0 {
            return Err(ConfigError::InvalidLineWidth);
        }
        if self.chain_argument_line_width == 0 {
            return Err(ConfigError::InvalidChainArgumentLineWidth);
        }
        if require_source_dirs {
            for dir in &self.source_dirs {
                // 通配符条目在 discover_inputs 阶段展开并校验（展开结果为空时报错）；
                // 此处仅校验字面目录。
                if dir.to_string_lossy().contains('*') {
                    continue;
                }
                if !dir.is_dir() {
                    return Err(ConfigError::SourceDirNotFound(dir.clone()));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_package_override_replaces_only_first_prefix() {
        let config = Config::defaults().with_project_packages(vec![
            "com.cloudmall.*".to_owned(),
            "com.custom.*".to_owned(),
        ]);
        let overridden = config.with_project_package(Some("com.foo.*".to_owned()));
        assert_eq!(overridden.project_packages, vec!["com.foo", "com.custom"]);
        assert_eq!(overridden.project_package, "com.foo");
    }

    #[test]
    fn project_package_override_applies_when_list_is_empty() {
        let overridden = Config::defaults().with_project_package(Some("com.foo".to_owned()));
        assert_eq!(overridden.project_packages, vec!["com.foo"]);
    }
}

fn effective_project_packages(config: &FileConfig) -> Vec<String> {
    let packages = if config.project_packages.is_empty() {
        vec![config.project_package.clone()]
    } else {
        config.project_packages.clone()
    };
    packages
        .into_iter()
        .map(|package| normalize_package_prefix(&package))
        .collect()
}

fn normalize_package_prefix(package: &str) -> String {
    package.strip_suffix(".*").unwrap_or(package).to_owned()
}

fn is_java_identifier(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first == '_' || first == '$' || first.is_ascii_alphabetic())
        && chars.all(|ch| ch == '_' || ch == '$' || ch.is_ascii_alphanumeric())
}

pub fn find_nearest_config(start: &Path) -> Option<PathBuf> {
    let mut current = if start.is_file() {
        start.parent()?.to_path_buf()
    } else {
        start.to_path_buf()
    };
    // 相对路径（如 "."）的 pop() 不会上溯到父目录，先规范化为绝对路径，
    // 使 `jstyle format` 可以从项目任意子目录找到根配置。
    if current.as_os_str().is_empty() {
        current = PathBuf::from(".");
    }
    current = current.canonicalize().unwrap_or(current);
    loop {
        let candidate = current.join("jstyle.toml");
        if candidate.is_file() {
            return Some(candidate);
        }
        if !current.pop() {
            return None;
        }
    }
}

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("cannot read configuration {path}: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("cannot parse configuration {path}: {source}")]
    Parse {
        path: PathBuf,
        source: toml::de::Error,
    },
    #[error("project-package is not a valid Java package: {0}")]
    InvalidProjectPackage(String),
    #[error("indent-size must be greater than zero")]
    InvalidIndentSize,
    #[error("javadoc-content-width must be greater than zero")]
    InvalidJavadocContentWidth,
    #[error("line-width must be greater than zero")]
    InvalidLineWidth,
    #[error("chain-argument-line-width must be greater than zero")]
    InvalidChainArgumentLineWidth,
    #[error("source-dirs must contain at least one directory in no-path mode")]
    MissingSourceDirs,
    #[error("source directory does not exist or is not a directory: {0}")]
    SourceDirNotFound(PathBuf),
    #[error("no jstyle.toml found for no-path mode")]
    MissingConfig,
}
