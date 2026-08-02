use thiserror::Error;
use tree_sitter::Parser;

use crate::config::Config;
use crate::diagnostic::Diagnostic;
use crate::javadoc;

mod import;
mod printer;

use import::normalize_imports;

#[derive(Debug)]
pub struct FormatOutput {
    pub source: String,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Error)]
pub enum FormatError {
    #[error("tree-sitter could not initialize the Java grammar: {0}")]
    Language(String),
    #[error("Java source contains syntax errors: {message}")]
    Parse {
        line: usize,
        column: usize,
        message: String,
    },
    #[error("Java source contains a construct the formatter does not support: {kind}")]
    Unsupported {
        line: usize,
        column: usize,
        kind: String,
    },
    #[error("Java source is not valid UTF-8")]
    Utf8,
}

pub fn format_source(source: &str, config: &Config) -> Result<FormatOutput, FormatError> {
    if !source.is_char_boundary(source.len()) {
        return Err(FormatError::Utf8);
    }
    let normalized = normalize_newlines(source);
    validate_java(&normalized)?;
    let with_javadocs = normalize_javadocs(
        &normalized,
        config.javadoc_line_width,
        config.indent_size.max(1),
    );
    let with_imports = normalize_imports(&with_javadocs, &config.project_packages);
    validate_java(&with_imports)?;
    let formatted = printer::print_source(&with_imports, config).ok_or_else(|| {
        let (line, column, kind) = printer::first_unhandled(&with_imports);
        FormatError::Unsupported { line, column, kind }
    })?;
    Ok(FormatOutput {
        source: formatted,
        diagnostics: Vec::new(),
    })
}

fn validate_java(source: &str) -> Result<(), FormatError> {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_java::LANGUAGE.into())
        .map_err(|error| FormatError::Language(error.to_string()))?;
    let tree = parser
        .parse(source.as_bytes(), None)
        .ok_or_else(|| FormatError::Parse {
            line: 1,
            column: 1,
            message: "parser returned no tree".to_owned(),
        })?;
    let root = tree.root_node();
    if root.has_error() {
        let error = first_error_node(root).unwrap_or(root);
        let (line, column) = source_position(source, error.start_byte());
        return Err(FormatError::Parse {
            line,
            column,
            message: format!("unexpected `{}`", error.kind()),
        });
    }
    Ok(())
}

fn first_error_node(node: tree_sitter::Node<'_>) -> Option<tree_sitter::Node<'_>> {
    if node.is_missing() {
        return Some(node);
    }
    if node.is_error() {
        return first_leaf_descendant(node).or(Some(node));
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if let Some(error) = first_error_node(child) {
            return Some(error);
        }
    }
    None
}

fn first_leaf_descendant(node: tree_sitter::Node<'_>) -> Option<tree_sitter::Node<'_>> {
    if node.child_count() == 0 {
        return Some(node);
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if let Some(leaf) = first_leaf_descendant(child) {
            return Some(leaf);
        }
    }
    None
}

fn source_position(source: &str, byte: usize) -> (usize, usize) {
    let byte = byte.min(source.len());
    let byte = (0..=byte)
        .rev()
        .find(|candidate| source.is_char_boundary(*candidate))
        .unwrap_or(0);
    let line = source[..byte]
        .bytes()
        .filter(|value| *value == b'\n')
        .count()
        + 1;
    let line_start = source[..byte].rfind('\n').map_or(0, |index| index + 1);
    let column = source[line_start..byte].chars().count() + 1;
    (line, column)
}

fn normalize_newlines(source: &str) -> String {
    source.replace("\r\n", "\n").replace('\r', "\n")
}

/// 计算 byte 之前未闭合的 `{` 数量（用于 javadoc 缩进），跳过字符串、字符与注释。
fn brace_depth_before(source: &str, byte: usize) -> usize {
    let mut depth = 0usize;
    let mut in_string = false;
    let mut in_char = false;
    let mut in_line_comment = false;
    let mut in_block_comment = false;
    let mut chars = source[..byte.min(source.len())].char_indices().peekable();
    while let Some((_, ch)) = chars.next() {
        if in_line_comment {
            if ch == '\n' {
                in_line_comment = false;
            }
            continue;
        }
        if in_block_comment {
            if ch == '*' && chars.peek().is_some_and(|(_, next)| *next == '/') {
                chars.next();
                in_block_comment = false;
            }
            continue;
        }
        if in_string {
            if ch == '\\' {
                chars.next();
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        if in_char {
            if ch == '\\' {
                chars.next();
            } else if ch == '\'' {
                in_char = false;
            }
            continue;
        }
        match ch {
            '/' if chars.peek().is_some_and(|(_, next)| *next == '/') => in_line_comment = true,
            '/' if chars.peek().is_some_and(|(_, next)| *next == '*') => in_block_comment = true,
            '"' => in_string = true,
            '\'' => in_char = true,
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    depth
}

fn normalize_javadocs(source: &str, width: usize, indent_size: usize) -> String {
    let Some(methods) = javadoc::methods(source) else {
        return source.to_owned();
    };
    let mut replacements = methods
        .into_iter()
        .filter_map(|method| {
            let doc = method.doc?;
            let indent = brace_depth_before(source, method.start) * indent_size;
            let formatted = javadoc::format_javadoc(&doc.raw, indent, width);
            let between = remove_blank_lines(&source[doc.end..method.start]);
            Some((doc.start, method.start, format!("{formatted}{between}")))
        })
        .collect::<Vec<_>>();
    replacements.sort_by_key(|replacement| replacement.0);
    let mut result = source.to_owned();
    for (start, end, replacement) in replacements.into_iter().rev() {
        result.replace_range(start..end, &replacement);
    }
    result
}

fn remove_blank_lines(value: &str) -> String {
    let has_line_break = value.contains('\n');
    let lines = value
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect::<Vec<_>>();
    let mut result = String::new();
    if has_line_break {
        result.push('\n');
    }
    result.push_str(&lines.join("\n"));
    result
}
