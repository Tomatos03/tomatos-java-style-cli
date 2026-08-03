use std::collections::HashSet;

use tree_sitter::{Node, Tree};

use crate::util::group_import;

/// 文件中实际出现过的标识符与注释文本，用于判断 import 是否被引用。
#[derive(Debug, Default)]
pub(super) struct Usage {
    identifiers: HashSet<String>,
    comments: Vec<String>,
}

impl Usage {
    fn contains(&self, name: &str) -> bool {
        self.identifiers.contains(name)
            || self
                .comments
                .iter()
                .any(|comment| contains_word(comment, name))
    }
}

/// 收集源码中出现的标识符与注释文本，跳过 import/package 声明自身。
pub(super) fn collect_usage(source: &str, tree: &Tree) -> Usage {
    let mut usage = Usage::default();
    collect_usage_node(
        tree.root_node(),
        source,
        &mut usage.identifiers,
        &mut usage.comments,
    );
    usage
}

fn collect_usage_node<'a>(
    node: Node<'a>,
    source: &'a str,
    identifiers: &mut HashSet<String>,
    comments: &mut Vec<String>,
) {
    if matches!(node.kind(), "import_declaration" | "package_declaration") {
        return;
    }
    match node.kind() {
        "identifier" | "type_identifier" => {
            if let Ok(text) = node.utf8_text(source.as_bytes()) {
                identifiers.insert(text.to_owned());
            }
        }
        "line_comment" | "block_comment" => {
            if let Ok(text) = node.utf8_text(source.as_bytes()) {
                comments.push(text.to_owned());
            }
        }
        _ => {}
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        collect_usage_node(child, source, identifiers, comments);
    }
}

/// 判断 `name` 是否以独立词的形式出现在文本中（两侧不是标识符字符）。
fn contains_word(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(start, _)| {
        let end = start + name.len();
        let before = text[..start].chars().next_back();
        let after = text[end..].chars().next();
        !before.is_some_and(is_identifier_char) && !after.is_some_and(is_identifier_char)
    })
}

fn is_identifier_char(character: char) -> bool {
    character.is_alphanumeric() || character == '_' || character == '$'
}

pub(super) fn normalize_imports(
    source: &str,
    project_packages: &[String],
    usage: &Usage,
) -> String {
    let lines: Vec<&str> = source.lines().collect();
    let mut imports = Vec::new();
    let mut import_indices = Vec::new();
    let mut in_header = true;
    for (index, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if is_package_line(trimmed) {
            continue;
        }
        if in_header && trimmed.starts_with("import ") && trimmed.ends_with(';') {
            let value = trimmed
                .trim_end_matches(';')
                .trim_start_matches("import ")
                .trim();
            let (is_static, path) = value
                .strip_prefix("static ")
                .map_or((false, value), |path| (true, path));
            let import = Import {
                is_static,
                path: path.to_owned(),
            };
            if import.is_wildcard() || usage.contains(import.simple_name()) {
                imports.push(import);
            }
            import_indices.push(index);
            continue;
        }
        if !(trimmed.is_empty()
            || trimmed.starts_with("//")
            || trimmed.starts_with("/*")
            || trimmed.starts_with('*')
            || trimmed.starts_with("package "))
        {
            in_header = false;
        }
    }
    if import_indices.is_empty() {
        return source.to_owned();
    }

    let package_index = lines.iter().position(|line| is_package_line(line.trim()));
    let first_import = *import_indices.first().unwrap();
    let last_import = *import_indices.last().unwrap();
    let comment_between_imports = first_import < last_import
        && lines[first_import + 1..last_import]
            .iter()
            .any(|line| is_comment_line(line.trim()));
    if comment_between_imports {
        // Reordering around comments can detach documentation from its import.
        // Leave the source intact; check_import_order will still report ordering.
        return source.to_owned();
    }
    imports.sort_by(|left, right| {
        group_import(&left.path, project_packages, left.is_static)
            .cmp(&group_import(
                &right.path,
                project_packages,
                right.is_static,
            ))
            .then(left.path.cmp(&right.path))
    });
    let mut result = String::new();
    let mut passed_import_block = false;
    for (index, line) in lines.iter().enumerate() {
        if index == first_import {
            if package_index.is_some() {
                result.push('\n');
            }
            for (position, group) in imports.iter().enumerate() {
                if position > 0
                    && group_import(&group.path, project_packages, group.is_static)
                        != group_import(
                            &imports[position - 1].path,
                            project_packages,
                            imports[position - 1].is_static,
                        )
                {
                    result.push('\n');
                }
                result.push_str("import ");
                if group.is_static {
                    result.push_str("static ");
                }
                result.push_str(&group.path);
                result.push_str(";\n");
            }
            if !imports.is_empty() {
                result.push('\n');
            }
        }
        if import_indices.contains(&index) {
            continue;
        }
        if index > first_import && index <= last_import && line.trim().is_empty() {
            continue;
        }
        if package_index.is_some()
            && index > package_index.unwrap()
            && index < first_import
            && line.trim().is_empty()
        {
            continue;
        }
        if index > last_import && !passed_import_block && line.trim().is_empty() {
            continue;
        }
        if index > last_import && !line.trim().is_empty() {
            passed_import_block = true;
        }
        result.push_str(line);
        result.push('\n');
    }
    if !result.ends_with('\n') {
        result.push('\n');
    }
    result
}

#[derive(Debug)]
struct Import {
    is_static: bool,
    path: String,
}

impl Import {
    fn is_wildcard(&self) -> bool {
        self.path.ends_with(".*")
    }

    fn simple_name(&self) -> &str {
        self.path.rsplit('.').next().unwrap_or(&self.path)
    }
}

fn is_package_line(line: &str) -> bool {
    line.starts_with("package ") && line.ends_with(';')
}

fn is_comment_line(line: &str) -> bool {
    line.starts_with("//") || line.starts_with("/*") || line.starts_with('*')
}
