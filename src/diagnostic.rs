use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
}

impl Severity {
    fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub path: PathBuf,
    pub line: usize,
    pub column: usize,
    pub severity: Severity,
    pub rule: String,
    pub message: String,
}

impl Diagnostic {
    pub fn error(path: &Path, rule: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            path: path.to_path_buf(),
            line: 1,
            column: 1,
            severity: Severity::Error,
            rule: rule.into(),
            message: message.into(),
        }
    }

    pub fn at(mut self, line: usize, column: usize) -> Self {
        self.line = line.max(1);
        self.column = column.max(1);
        self
    }

    pub fn to_json(&self) -> String {
        format!(
            "{{\"file\":\"{}\",\"line\":{},\"column\":{},\"severity\":\"{}\",\"rule\":\"{}\",\"message\":\"{}\"}}",
            escape_json(&self.path.display().to_string()),
            self.line,
            self.column,
            self.severity.as_str(),
            escape_json(&self.rule),
            escape_json(&self.message),
        )
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}:{}:{}: {}[{}]:\n  {}",
            self.path.display(),
            self.line,
            self.column,
            self.severity.as_str(),
            self.rule,
            self.message
        )
    }
}

/// 以文本或 JSON 形式输出诊断；JSON 模式输出到 stdout，文本模式输出到 stderr。
pub fn print_diagnostic(diagnostic: &Diagnostic, json: bool) {
    if json {
        println!("{}", diagnostic.to_json());
    } else {
        eprintln!("{diagnostic}");
    }
}

fn escape_json(value: &str) -> String {
    let mut result = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '\\' => result.push_str("\\\\"),
            '"' => result.push_str("\\\""),
            '\n' => result.push_str("\\n"),
            '\r' => result.push_str("\\r"),
            '\t' => result.push_str("\\t"),
            '\u{08}' => result.push_str("\\b"),
            '\u{0C}' => result.push_str("\\f"),
            character if character.is_control() => {
                result.push_str(&format!("\\u{:04x}", character as u32));
            }
            character => result.push(character),
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_escapes_all_control_characters() {
        let diagnostic = Diagnostic::error(Path::new("A.java"), "rule", "bad\u{0001}value\u{001f}");
        let json = diagnostic.to_json();
        assert!(json.contains("bad\\u0001value\\u001f"));
        assert!(!json.contains('\u{0001}'));
        assert!(!json.contains('\u{001f}'));
    }

    #[test]
    fn json_keeps_ordinary_utf8_text() {
        let diagnostic = Diagnostic::error(Path::new("A.java"), "rule", "中文 & 英文");
        assert!(diagnostic.to_json().contains("中文 & 英文"));
    }
}
