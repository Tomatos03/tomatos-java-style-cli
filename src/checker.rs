use std::path::Path;

use tree_sitter::{Node, Parser};

use crate::config::Config;
use crate::diagnostic::Diagnostic;
use crate::javadoc::{self, MethodInfo, Tag};
use crate::util::{group_import, named_children, source_position, walk};

const MAX_NESTED_CALL_DEPTH: usize = 4;

pub fn check_source(path: &Path, source: &str, config: &Config) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    let tree = parse(source);
    check_line_width(path, source, config.line_width, &mut diagnostics);
    if let Some(tree) = &tree {
        check_mixed_chains(path, tree, &mut diagnostics);
        check_nested_call_depth(path, tree, &mut diagnostics);
        check_wildcard_imports(path, tree, source, &mut diagnostics);
        check_import_order(path, tree, source, config, &mut diagnostics);
        check_names(path, tree, source, &mut diagnostics);
        check_javadocs(path, tree, source, &mut diagnostics);
    }
    diagnostics
}

fn check_mixed_chains(path: &Path, tree: &tree_sitter::Tree, diagnostics: &mut Vec<Diagnostic>) {
    walk(tree.root_node(), &mut |node| {
        if !matches!(node.kind(), "binary_expression" | "ternary_expression")
            || node.parent().is_some_and(|parent| {
                matches!(parent.kind(), "binary_expression" | "ternary_expression")
            })
        {
            return;
        }
        let mut chains = Vec::new();
        collect_chain_operands(node, &mut chains);
        if chains.len() < 2 {
            return;
        }
        let operator = node
            .child_by_field_name("operator")
            .unwrap_or(node)
            .start_position();
        diagnostics.push(
            Diagnostic::error(
                path,
                "format.chain-mixed-expression",
                "multiple chained-call expressions occur at the same expression level; extract intermediate results",
            )
            .at(operator.row + 1, operator.column + 1),
        );
    });
}

fn collect_chain_operands<'a>(node: Node<'a>, chains: &mut Vec<Node<'a>>) {
    match node.kind() {
        "binary_expression" => {
            for child in named_children(node) {
                if child.kind() == "binary_expression" {
                    collect_chain_operands(child, chains);
                } else if chain_call_count(child) >= 2 {
                    chains.push(child);
                }
            }
        }
        "ternary_expression" => {
            for child in named_children(node) {
                if chain_call_count(child) >= 2 {
                    chains.push(child);
                }
            }
        }
        _ if chain_call_count(node) >= 2 => chains.push(node),
        _ => {}
    }
}

fn chain_call_count(node: Node<'_>) -> usize {
    if node.kind() != "method_invocation" {
        return 0;
    }
    let object_count = node
        .child_by_field_name("object")
        .map_or(0, chain_call_count);
    object_count + usize::from(node.child_by_field_name("object").is_some())
}

fn check_nested_call_depth(
    path: &Path,
    tree: &tree_sitter::Tree,
    diagnostics: &mut Vec<Diagnostic>,
) {
    walk(tree.root_node(), &mut |node| {
        if !is_call_node(node.kind())
            || node
                .parent()
                .is_some_and(|parent| is_call_node(parent.kind()))
        {
            return;
        }
        let depth = nested_call_depth(node);
        if depth > MAX_NESTED_CALL_DEPTH {
            diagnostics.push(
                Diagnostic::error(
                    path,
                    "format.nested-call-depth",
                    format!(
                        "expanded nested call depth is {depth}; maximum is {MAX_NESTED_CALL_DEPTH}"
                    ),
                )
                .at(
                    node.start_position().row + 1,
                    node.start_position().column + 1,
                ),
            );
        }
    });
}

fn nested_call_depth(node: Node<'_>) -> usize {
    if is_call_node(node.kind()) {
        let own_depth = node
            .child_by_field_name("arguments")
            .filter(|arguments| is_multiline(*arguments))
            .map_or(0, |_| 1);
        let nested_depth = node
            .child_by_field_name("arguments")
            .map_or(0, max_nested_call_depth);
        return own_depth + nested_depth;
    }
    max_nested_call_depth(node)
}

fn max_nested_call_depth(node: Node<'_>) -> usize {
    let mut maximum = 0;
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        maximum = maximum.max(nested_call_depth(child));
    }
    maximum
}

fn is_call_node(kind: &str) -> bool {
    matches!(
        kind,
        "method_invocation" | "object_creation_expression" | "explicit_constructor_invocation"
    )
}

fn is_multiline(node: Node<'_>) -> bool {
    node.start_position().row < node.end_position().row
}

fn check_line_width(
    path: &Path,
    source: &str,
    line_width: usize,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for (line_index, line) in source.lines().enumerate() {
        let mut width = 0;
        let mut column = 1;
        for character in line.chars() {
            width += if character == '\t' { 4 } else { 1 };
            if width > line_width {
                break;
            }
            column += 1;
        }
        if width > line_width {
            diagnostics.push(
                Diagnostic::error(
                    path,
                    "format.line-width",
                    format!("line has {width} characters; maximum is {line_width}"),
                )
                .at(line_index + 1, column),
            );
        }
    }
}

fn check_wildcard_imports(
    path: &Path,
    tree: &tree_sitter::Tree,
    source: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for (node, text) in import_declarations(tree, source) {
        if import_path(text).ends_with(".*") {
            let position = node.start_position();
            diagnostics.push(
                Diagnostic::error(path, "import.wildcard", "wildcard imports are not allowed")
                    .at(position.row + 1, position.column + 1),
            );
        }
    }
}

fn check_import_order(
    path: &Path,
    tree: &tree_sitter::Tree,
    source: &str,
    config: &Config,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut imports = Vec::new();
    for (node, text) in import_declarations(tree, source) {
        let value = import_path(text);
        let (is_static, path_value) = value
            .strip_prefix("static ")
            .map_or((false, value), |value| (true, value.trim()));
        imports.push((node.start_position().row, is_static, path_value.to_owned()));
    }
    let mut expected = imports.clone();
    expected.sort_by(|left, right| {
        group_import(&left.2, &config.project_packages, left.1)
            .cmp(&group_import(&right.2, &config.project_packages, right.1))
            .then(left.2.cmp(&right.2))
    });
    if imports
        .iter()
        .map(|(_, static_import, value)| (*static_import, value))
        .ne(expected
            .iter()
            .map(|(_, static_import, value)| (*static_import, value)))
    {
        let line = imports.first().map_or(1, |value| value.0 + 1);
        diagnostics.push(
            Diagnostic::error(
                path,
                "import.order",
                "imports are not sorted according to the configured groups",
            )
            .at(line, 1),
        );
    }
}

/// 收集所有 `import_declaration` 节点及其源码文本，仅识别真实 import，避免误报字符串/text block 中的内容。
fn import_declarations<'a>(
    tree: &'a tree_sitter::Tree,
    source: &'a str,
) -> Vec<(Node<'a>, &'a str)> {
    let mut declarations = Vec::new();
    walk(tree.root_node(), &mut |node| {
        if node.kind() != "import_declaration" {
            return;
        }
        if let Ok(text) = node.utf8_text(source.as_bytes()) {
            declarations.push((node, text));
        }
    });
    declarations
}

/// 从 `import_declaration` 节点的文本提取导入路径（去掉 `import`/`static` 前缀与尾部 `;`）。
fn import_path(text: &str) -> &str {
    text.trim()
        .strip_prefix("import")
        .unwrap_or(text.trim())
        .trim()
        .trim_end_matches(';')
        .trim()
}

fn check_names(
    path: &Path,
    tree: &tree_sitter::Tree,
    source: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    walk(tree.root_node(), &mut |node| match node.kind() {
        "class_declaration" | "interface_declaration" | "record_declaration" => {
            report_name(node, source, path, "naming.type", is_pascal, diagnostics);
        }
        "enum_declaration" => {
            report_name(node, source, path, "naming.type", is_pascal, diagnostics);
            report_name(
                node,
                source,
                path,
                "naming.enum",
                is_business_enum,
                diagnostics,
            );
        }
        "method_declaration" => {
            report_name(node, source, path, "naming.method", is_camel, diagnostics);
        }
        "field_declaration" => {
            let (rule, predicate) = if is_constant_field(node) {
                ("naming.constant", is_upper_snake as fn(&str) -> bool)
            } else {
                ("naming.field", is_camel as fn(&str) -> bool)
            };
            for declarator in declarators(node) {
                report_name(declarator, source, path, rule, predicate, diagnostics);
            }
        }
        "local_variable_declaration" => {
            for declarator in declarators(node) {
                report_name(
                    declarator,
                    source,
                    path,
                    "naming.local",
                    is_camel,
                    diagnostics,
                );
            }
        }
        "formal_parameter" | "spread_parameter" => {
            let names = if node.kind() == "spread_parameter" {
                declarators(node)
            } else {
                vec![node]
            };
            for name in names {
                report_name(name, source, path, "naming.param", is_camel, diagnostics);
            }
        }
        _ => {}
    });
}

fn report_name(
    node: Node<'_>,
    source: &str,
    path: &Path,
    rule: &str,
    predicate: fn(&str) -> bool,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(name_node) = node.child_by_field_name("name") else {
        return;
    };
    let Ok(name) = name_node.utf8_text(source.as_bytes()) else {
        return;
    };
    if !predicate(name) {
        diagnostics.push(
            Diagnostic::error(
                path,
                rule,
                format!("name `{name}` does not follow the project convention"),
            )
            .at(
                name_node.start_position().row + 1,
                name_node.start_position().column + 1,
            ),
        );
    }
}

/// 声明节点下的所有变量声明器（字段/局部变量）。
fn declarators(node: Node<'_>) -> Vec<Node<'_>> {
    let mut result = Vec::new();
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        if child.kind() == "variable_declarator" {
            result.push(child);
        }
    }
    result
}

/// `static final` 修饰的类级常量。
fn is_constant_field(node: Node<'_>) -> bool {
    let mut has_static = false;
    let mut has_final = false;
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.kind() != "modifiers" {
            continue;
        }
        let mut inner = child.walk();
        for token in child.children(&mut inner) {
            match token.kind() {
                "static" => has_static = true,
                "final" => has_final = true,
                _ => {}
            }
        }
    }
    has_static && has_final
}

fn check_javadocs(
    path: &Path,
    tree: &tree_sitter::Tree,
    source: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for method in javadoc::methods_from_tree(tree, source) {
        if method.is_constructor || method.is_override {
            continue;
        }
        let method_label = format!("{}({})", method.name, method.parameter_types.join(", "));
        let mut problems = Vec::new();
        let Some(ref doc) = method.doc else {
            problems.push("missing Javadoc".to_owned());
            push_javadoc_diagnostic(path, source, &method, &method_label, problems, diagnostics);
            continue;
        };
        let parsed = javadoc::parse_javadoc(&doc.raw);
        if !parsed.standard {
            problems.push("Javadoc must use standard multiline `/**` layout".to_owned());
        }
        if parsed.summary.trim().is_empty() {
            problems.push("missing summary".to_owned());
        }
        check_param_tags(&method, &parsed.tags, &mut problems);
        check_return_tag(&method, &parsed.tags, &mut problems);
        check_throws_tags(&method, &parsed.tags, &mut problems);
        if !problems.is_empty() {
            push_javadoc_diagnostic(path, source, &method, &method_label, problems, diagnostics);
        }
    }
}

fn check_param_tags(method: &MethodInfo, tags: &[Tag], problems: &mut Vec<String>) {
    let mut expected = method.type_parameters.clone();
    expected.extend(method.parameters.iter().cloned());
    let actual = tags
        .iter()
        .filter(|tag| tag.name == "param")
        .collect::<Vec<_>>();
    for name in &expected {
        let matches = actual.iter().filter(|tag| tag.subject == *name).count();
        if matches == 0 {
            problems.push(format!("missing @param `{name}`"));
        } else if matches > 1 {
            problems.push(format!("duplicate @param `{name}`"));
        }
    }
    for tag in actual {
        if !expected.iter().any(|name| name == &tag.subject) {
            problems.push(format!("extra @param `{}`", tag.subject));
        }
        if tag.description.trim().is_empty() {
            problems.push(format!("empty @param `{}` description", tag.subject));
        }
    }
}

fn check_return_tag(method: &MethodInfo, tags: &[Tag], problems: &mut Vec<String>) {
    let returns = tags
        .iter()
        .filter(|tag| tag.name == "return")
        .collect::<Vec<_>>();
    let is_void = method.return_type == "void" || method.return_type == "void_type";
    if is_void {
        if !returns.is_empty() {
            problems.push("@return is not allowed for void methods".to_owned());
        }
    } else if returns.is_empty() {
        problems.push("missing @return".to_owned());
    } else {
        if returns.len() > 1 {
            problems.push("duplicate @return".to_owned());
        }
        if returns.iter().any(|tag| tag.description.trim().is_empty()) {
            problems.push("empty @return description".to_owned());
        }
    }
}

fn check_throws_tags(method: &MethodInfo, tags: &[Tag], problems: &mut Vec<String>) {
    let actual = tags
        .iter()
        .filter(|tag| tag.name == "throws")
        .collect::<Vec<_>>();
    for declared in &method.throws {
        let expected = javadoc::simple_type_name(declared);
        let matches = actual
            .iter()
            .filter(|tag| javadoc::simple_type_name(&tag.subject) == expected)
            .count();
        if matches == 0 {
            problems.push(format!("missing @throws `{expected}`"));
        } else if matches > 1 {
            problems.push(format!("duplicate @throws `{expected}`"));
        }
    }
    for tag in actual {
        let matches = method.throws.iter().any(|declared| {
            javadoc::simple_type_name(declared) == javadoc::simple_type_name(&tag.subject)
        });
        if !matches {
            problems.push(format!("extra @throws `{}`", tag.subject));
        }
        if tag.description.trim().is_empty() {
            problems.push(format!("empty @throws `{}` description", tag.subject));
        }
    }
}

fn push_javadoc_diagnostic(
    path: &Path,
    source: &str,
    method: &MethodInfo,
    method_label: &str,
    problems: Vec<String>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let (line, column) = source_position(source, method.start);
    diagnostics.push(
        Diagnostic::error(
            path,
            "javadoc.contract",
            format!(
                "method `{method_label}` Javadoc is incomplete: {}",
                problems.join("; ")
            ),
        )
        .at(line, column),
    );
}

fn parse(source: &str) -> Option<tree_sitter::Tree> {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_java::LANGUAGE.into())
        .ok()?;
    parser.parse(source.as_bytes(), None)
}

fn is_pascal(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|ch| ch.is_ascii_uppercase())
        && name.chars().all(|ch| ch.is_ascii_alphanumeric())
}

fn is_camel(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|ch| ch.is_ascii_lowercase())
        && name.chars().all(|ch| ch.is_ascii_alphanumeric())
}

fn is_upper_snake(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|ch| ch.is_ascii_uppercase())
        && name
            .chars()
            .all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_')
}

fn is_business_enum(name: &str) -> bool {
    name.ends_with("Enum")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_width_reports_actual_overflow_column() {
        // 第 2 行：96 个 x + 'a'（97 列）后是 tab，tab 使宽度跳到 101，超限发生在第 98 列。
        let source = format!("class A {{}}\n{}a\tb\n", "x".repeat(96));
        let diagnostics = check_source(Path::new("A.java"), &source, &Config::defaults());
        let line_width = diagnostics
            .iter()
            .find(|diagnostic| diagnostic.rule == "format.line-width")
            .expect("line width diagnostic");
        assert_eq!(line_width.line, 2);
        assert_eq!(line_width.column, 98);
    }
}
