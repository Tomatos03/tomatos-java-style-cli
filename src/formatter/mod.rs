use thiserror::Error;
use tree_sitter::Parser;

use crate::config::Config;
use crate::javadoc;
use crate::util::source_position;

mod import;
mod printer;

use import::normalize_imports;

#[derive(Debug)]
pub struct FormatOutput {
    pub source: String,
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

/// 重排收敛的最大轮数。部分规则（如参数注解统一堆叠）需要基于“上一遍输出”再次判定，
/// 循环重排直至稳定，保证单次调用返回的结果即为收敛结果。
const MAX_CONVERGE_PASSES: usize = 8;

pub fn format_source(source: &str, config: &Config) -> Result<FormatOutput, FormatError> {
    if !source.is_char_boundary(source.len()) {
        return Err(FormatError::Utf8);
    }
    let mut current = source.to_owned();
    for _ in 0..MAX_CONVERGE_PASSES {
        let formatted = format_pass(&current, config)?;
        if formatted == current {
            return Ok(FormatOutput { source: formatted });
        }
        current = formatted;
    }
    Ok(FormatOutput { source: current })
}

fn format_pass(source: &str, config: &Config) -> Result<String, FormatError> {
    if !source.is_char_boundary(source.len()) {
        return Err(FormatError::Utf8);
    }
    let mut parser = new_parser()?;
    let normalized = normalize_newlines(source);
    let normalized_tree =
        parser
            .parse(normalized.as_bytes(), None)
            .ok_or_else(|| FormatError::Parse {
                line: 1,
                column: 1,
                message: "parser returned no tree".to_owned(),
            })?;
    validate_tree(&normalized_tree, &normalized)?;
    let with_javadocs = normalize_javadocs(
        &normalized_tree,
        &normalized,
        config.javadoc_content_width,
        config.indent_size.max(1),
    );
    let usage = import::collect_usage(&normalized, &normalized_tree);
    let with_imports = normalize_imports(&with_javadocs, &config.project_packages, &usage);
    let imports_tree =
        parser
            .parse(with_imports.as_bytes(), None)
            .ok_or_else(|| FormatError::Parse {
                line: 1,
                column: 1,
                message: "parser returned no tree".to_owned(),
            })?;
    validate_tree(&imports_tree, &with_imports)?;
    let formatted =
        printer::print_source(&imports_tree, &with_imports, config).ok_or_else(|| {
            let (line, column, kind) = printer::first_unhandled(&with_imports);
            FormatError::Unsupported { line, column, kind }
        })?;
    Ok(formatted)
}

fn new_parser() -> Result<Parser, FormatError> {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_java::LANGUAGE.into())
        .map_err(|error| FormatError::Language(error.to_string()))?;
    Ok(parser)
}

fn validate_tree(tree: &tree_sitter::Tree, source: &str) -> Result<(), FormatError> {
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

fn normalize_newlines(source: &str) -> String {
    source.replace("\r\n", "\n").replace('\r', "\n")
}

/// 计算各 byte 位置之前未闭合的 `{` 数量（用于 javadoc 缩进），跳过字符串、字符与注释。
/// positions 需按升序排列；单次线性扫描，避免每个方法都从文件头重扫。
fn brace_depths_at(source: &str, positions: &[usize]) -> Vec<usize> {
    let mut depths = vec![0; positions.len()];
    if positions.is_empty() {
        return depths;
    }
    let mut depth = 0usize;
    let mut in_string = false;
    let mut in_char = false;
    let mut in_line_comment = false;
    let mut in_block_comment = false;
    let mut next_position = 0;
    let mut chars = source.char_indices().peekable();
    while let Some((index, ch)) = chars.next() {
        while next_position < positions.len() && positions[next_position] <= index {
            depths[next_position] = depth;
            next_position += 1;
        }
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
    for recorded in depths.iter_mut().skip(next_position) {
        *recorded = depth;
    }
    depths
}

fn normalize_javadocs(
    tree: &tree_sitter::Tree,
    source: &str,
    width: usize,
    indent_size: usize,
) -> String {
    let methods = javadoc::methods_from_tree(tree, source);
    if methods.is_empty() {
        return source.to_owned();
    }
    let positions = methods
        .iter()
        .map(|method| method.start)
        .collect::<Vec<_>>();
    let depths = brace_depths_at(source, &positions);
    let mut replacements = methods
        .into_iter()
        .zip(depths)
        .filter_map(|(method, brace_depth)| {
            let doc = method.doc?;
            let indent = brace_depth * indent_size;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brace_depths_track_nested_classes() {
        let source = "class A { class B { void m() {} } }";
        let positions = [source.find("void m()").unwrap()];
        assert_eq!(brace_depths_at(source, &positions), vec![2]);
    }

    #[test]
    fn brace_depths_skip_literals_and_comments() {
        let source = "class A { void m() { String s = \"{ } {\"; char c = '{'; /* } */ } }";
        let positions = [source.find("void m()").unwrap()];
        assert_eq!(brace_depths_at(source, &positions), vec![1]);
    }

    #[test]
    fn brace_depths_record_multiple_positions() {
        let source = "class A { void first() {} void second() {} }";
        let first = source.find("void first()").unwrap();
        let second = source.find("void second()").unwrap();
        assert_eq!(brace_depths_at(source, &[first, second]), vec![1, 1]);
    }
}
