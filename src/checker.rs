use std::path::Path;

use tree_sitter::{Node, Parser};

use crate::config::Config;
use crate::diagnostic::Diagnostic;
use crate::javadoc::{self, MethodInfo, Tag};

const MAX_NESTED_CALL_DEPTH: usize = 4;

pub fn check_source(path: &Path, source: &str, config: &Config) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    check_line_width(path, source, config.line_width, &mut diagnostics);
    check_mixed_chains(path, source, &mut diagnostics);
    check_nested_call_depth(path, source, &mut diagnostics);
    check_wildcard_imports(path, source, &mut diagnostics);
    check_import_order(path, source, config, &mut diagnostics);
    check_names(path, source, &mut diagnostics);
    check_javadocs(path, source, &mut diagnostics);
    diagnostics
}

fn check_mixed_chains(path: &Path, source: &str, diagnostics: &mut Vec<Diagnostic>) {
    let Some(tree) = parse(source) else {
        return;
    };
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

fn named_children<'a>(node: Node<'a>) -> Vec<Node<'a>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).collect()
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

fn check_nested_call_depth(path: &Path, source: &str, diagnostics: &mut Vec<Diagnostic>) {
    let Some(tree) = parse(source) else {
        return;
    };
    walk(tree.root_node(), &mut |node| {
        if !is_call_node(node.kind())
            || node
                .parent()
                .is_some_and(|parent| is_call_node(parent.kind()))
        {
            return;
        }
        let depth = nested_call_depth(node, source);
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

fn nested_call_depth(node: Node<'_>, source: &str) -> usize {
    if is_call_node(node.kind()) {
        let own_depth = node
            .child_by_field_name("arguments")
            .filter(|arguments| is_multiline(*arguments))
            .map_or(0, |_| 1);
        let nested_depth = node
            .child_by_field_name("arguments")
            .map_or(0, |arguments| max_nested_call_depth(arguments, source));
        return own_depth + nested_depth;
    }
    max_nested_call_depth(node, source)
}

fn max_nested_call_depth(node: Node<'_>, source: &str) -> usize {
    let mut maximum = 0;
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        maximum = maximum.max(nested_call_depth(child, source));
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
        let width = line.chars().fold(0, |width, character| {
            width + if character == '\t' { 4 } else { 1 }
        });
        if width > line_width {
            diagnostics.push(
                Diagnostic::error(
                    path,
                    "format.line-width",
                    format!("line has {width} characters; maximum is {line_width}"),
                )
                .at(line_index + 1, line_width + 1),
            );
        }
    }
}

fn check_wildcard_imports(path: &Path, source: &str, diagnostics: &mut Vec<Diagnostic>) {
    for (line_index, line) in source.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with("import ") && trimmed.ends_with(".*;") {
            diagnostics.push(
                Diagnostic::error(path, "import.wildcard", "wildcard imports are not allowed")
                    .at(line_index + 1, line.find("import").unwrap_or(0) + 1),
            );
        }
    }
}

fn check_import_order(
    path: &Path,
    source: &str,
    config: &Config,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut imports = Vec::new();
    for (line_index, line) in source.lines().enumerate() {
        let trimmed = line.trim();
        if let Some(value) = trimmed.strip_prefix("import ")
            && let Some(value) = value.strip_suffix(';')
        {
            let (is_static, path_value) = value
                .trim()
                .strip_prefix("static ")
                .map_or((false, value.trim()), |value| (true, value));
            imports.push((line_index, is_static, path_value.to_owned()));
        }
    }
    let mut expected = imports.clone();
    expected.sort_by(|left, right| {
        import_group(&left.2, &config.project_packages, left.1)
            .cmp(&import_group(&right.2, &config.project_packages, right.1))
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

fn import_group(path: &str, project_packages: &[String], is_static: bool) -> (bool, u8, usize) {
    if path.starts_with("java.") || path.starts_with("javax.") {
        (is_static, 0, 0)
    } else if let Some(project_index) = project_packages
        .iter()
        .position(|package| path == package || path.starts_with(&format!("{package}.")))
    {
        (is_static, 2, project_index)
    } else {
        (is_static, 1, 0)
    }
}

fn check_names(path: &Path, source: &str, diagnostics: &mut Vec<Diagnostic>) {
    let Some(tree) = parse(source) else { return };
    walk(tree.root_node(), &mut |node| {
        let (rule, predicate): (&str, fn(&str) -> bool) = match node.kind() {
            "class_declaration"
            | "interface_declaration"
            | "enum_declaration"
            | "record_declaration" => ("naming.type", is_pascal),
            "method_declaration" => ("naming.method", is_camel),
            _ => return,
        };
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
    });
}

fn check_javadocs(path: &Path, source: &str, diagnostics: &mut Vec<Diagnostic>) {
    let Some(methods) = javadoc::methods(source) else {
        return;
    };
    for method in methods {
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

fn source_position(source: &str, byte: usize) -> (usize, usize) {
    let byte = byte.min(source.len());
    let line = source[..byte]
        .bytes()
        .filter(|value| *value == b'\n')
        .count()
        + 1;
    let line_start = source[..byte].rfind('\n').map_or(0, |index| index + 1);
    (line, source[line_start..byte].chars().count() + 1)
}

fn parse(source: &str) -> Option<tree_sitter::Tree> {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_java::LANGUAGE.into())
        .ok()?;
    parser.parse(source.as_bytes(), None)
}

fn walk<'a>(node: Node<'a>, callback: &mut impl FnMut(Node<'a>)) {
    callback(node);
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk(child, callback);
    }
}

fn is_pascal(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|ch| ch.is_uppercase())
        && name.chars().all(|ch| ch.is_alphanumeric() || ch == '_')
}

fn is_camel(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|ch| ch.is_lowercase())
        && name.chars().all(|ch| ch.is_alphanumeric() || ch == '_')
}
