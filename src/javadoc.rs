use tree_sitter::{Node, Parser};

#[derive(Debug, Clone)]
pub struct MethodInfo {
    pub start: usize,
    pub is_constructor: bool,
    pub name: String,
    pub parameter_types: Vec<String>,
    pub parameters: Vec<String>,
    pub type_parameters: Vec<String>,
    pub return_type: String,
    pub throws: Vec<String>,
    pub is_override: bool,
    pub doc: Option<DocSpan>,
}

#[derive(Debug, Clone)]
pub struct DocSpan {
    pub start: usize,
    pub end: usize,
    pub raw: String,
    pub annotations: String,
}

#[derive(Debug, Clone)]
pub struct Javadoc {
    pub standard: bool,
    pub summary: String,
    pub tags: Vec<Tag>,
}

#[derive(Debug, Clone)]
pub struct Tag {
    pub name: String,
    pub subject: String,
    pub description: String,
}

pub fn methods(source: &str) -> Option<Vec<MethodInfo>> {
    let tree = parse(source)?;
    let comments = comment_nodes(tree.root_node());
    let mut result = Vec::new();
    walk(tree.root_node(), &mut |node| {
        let is_constructor = node.kind() == "constructor_declaration";
        if !is_constructor && node.kind() != "method_declaration" {
            return;
        }
        let name_node = node
            .child_by_field_name("name")
            .or_else(|| node.named_child(0));
        let Some(name_node) = name_node else {
            return;
        };
        let name = text(name_node, source);
        let parameters_node = node
            .child_by_field_name("parameters")
            .or_else(|| child_by_kind(node, "formal_parameters"));
        let (parameters, parameter_types) = parameters_node
            .map(|value| method_parameters(value, source))
            .unwrap_or_default();
        let type_parameters = node
            .child_by_field_name("type_parameters")
            .or_else(|| child_by_kind(node, "type_parameters"))
            .map(|value| type_parameters(value, source))
            .unwrap_or_default();
        let return_type = node
            .child_by_field_name("type")
            .map(|value| text(value, source))
            .unwrap_or_else(|| "void".to_owned());
        let throws = node
            .child_by_field_name("throws")
            .or_else(|| child_by_kind(node, "throws"))
            .map(|value| declared_throws(value, source))
            .unwrap_or_default();
        let doc = preceding_javadoc(source, node.start_byte(), &comments);
        let method_prefix =
            &source[node.start_byte().min(source.len())..name_node.start_byte().min(source.len())];
        let is_override = method_prefix
            .split_whitespace()
            .any(|value| value == "@Override")
            || doc.as_ref().is_some_and(|value| {
                value
                    .annotations
                    .split_whitespace()
                    .any(|v| v == "@Override")
            });
        result.push(MethodInfo {
            start: node.start_byte(),
            is_constructor,
            name,
            parameter_types,
            parameters,
            type_parameters,
            return_type,
            throws,
            is_override,
            doc,
        });
    });
    Some(result)
}

pub fn parse_javadoc(raw: &str) -> Javadoc {
    let lines: Vec<&str> = raw.lines().collect();
    let standard = lines.len() >= 3
        && lines.first().is_some_and(|line| line.trim() == "/**")
        && lines.last().is_some_and(|line| line.trim() == "*/")
        && lines[1..lines.len() - 1]
            .iter()
            .all(|line| line.trim_start().starts_with('*'));
    let content = if lines.len() == 1 {
        raw.trim()
            .strip_prefix("/**")
            .and_then(|value| value.strip_suffix("*/"))
            .unwrap_or(raw)
            .trim()
            .to_owned()
    } else {
        let mut content_lines = Vec::new();
        let first = lines
            .first()
            .and_then(|line| line.trim_start().strip_prefix("/**"))
            .map(str::trim)
            .unwrap_or_default();
        if !first.is_empty() {
            content_lines.push(first.to_owned());
        }
        for line in lines.iter().skip(1).take(lines.len().saturating_sub(2)) {
            let value = line.trim_start();
            let value = value.strip_prefix('*').unwrap_or(value);
            content_lines.push(
                value
                    .strip_prefix(' ')
                    .unwrap_or(value)
                    .trim_end()
                    .to_owned(),
            );
        }
        let last = lines
            .last()
            .and_then(|line| line.strip_suffix("*/"))
            .map(str::trim)
            .unwrap_or_default();
        if !last.is_empty() {
            content_lines.push(last.to_owned());
        }
        content_lines.join("\n")
    };
    parse_content(standard, &content)
}

pub fn format_javadoc(raw: &str, indent: usize, width: usize) -> String {
    let parsed = parse_javadoc(raw);
    let mut lines = Vec::new();
    let summary_lines = normalize_paragraphs(&parsed.summary);
    for paragraph in summary_lines {
        if paragraph.is_empty() {
            if !lines.is_empty() && lines.last().is_some_and(|line: &String| !line.is_empty()) {
                lines.push(String::new());
            }
        } else {
            lines.extend(wrap_text(&paragraph, width.saturating_sub(indent + 3)));
        }
    }
    if !parsed.tags.is_empty() {
        if !lines.is_empty() && !lines.last().is_some_and(String::is_empty) {
            lines.push(String::new());
        }
        for tag in parsed.tags {
            lines.extend(format_tag(&tag, width.saturating_sub(indent), indent));
        }
    }
    let prefix = " ".repeat(indent);
    let mut result = format!("{prefix}/**\n");
    for line in lines {
        if line.is_empty() {
            result.push_str(&prefix);
            result.push_str(" *\n");
        } else {
            result.push_str(&prefix);
            result.push_str(" * ");
            result.push_str(&line);
            result.push('\n');
        }
    }
    result.push_str(&prefix);
    result.push_str(" */");
    result
}

fn format_tag(tag: &Tag, width: usize, indent: usize) -> Vec<String> {
    let label = if tag.subject.is_empty() {
        format!("@{}", tag.name)
    } else {
        format!("@{} {}", tag.name, tag.subject)
    };
    if tag.description.is_empty() {
        return vec![label];
    }
    let first_width = width.saturating_sub(3 + label.chars().count() + 1);
    let continuation_width = width.saturating_sub(3 + label.chars().count() + 1);
    let mut wrapped = wrap_text(&tag.description, first_width);
    if wrapped.len() > 1 {
        let continuation = " ".repeat(label.chars().count() + 1);
        for line in wrapped.iter_mut().skip(1) {
            if line.chars().count() > continuation_width {
                // wrap_text already obeys this width; this branch documents the
                // intentional no-token-breaking behavior for long words.
                continue;
            }
            *line = format!("{continuation}{line}");
        }
    }
    let _ = indent;
    wrapped.insert(0, label);
    let first_description = wrapped.remove(1);
    wrapped[0].push(' ');
    wrapped[0].push_str(&first_description);
    wrapped
}

fn wrap_text(text: &str, width: usize) -> Vec<String> {
    if text.is_empty() {
        return vec![String::new()];
    }
    let mut result = Vec::new();
    let mut current = String::new();
    for word in javadoc_words(text) {
        if current.is_empty() {
            current.push_str(&word);
        } else if current.chars().count() + 1 + word.chars().count() <= width {
            current.push(' ');
            current.push_str(&word);
        } else {
            result.push(current);
            current = word;
        }
    }
    if !current.is_empty() {
        result.push(current);
    }
    result
}

fn javadoc_words(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut words = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        while index < chars.len() && chars[index].is_whitespace() {
            index += 1;
        }
        if index == chars.len() {
            break;
        }
        let start = index;
        if chars[index] == '{' && chars.get(index + 1) == Some(&'@') {
            let mut depth = 0;
            while index < chars.len() {
                if chars[index] == '{' {
                    depth += 1;
                } else if chars[index] == '}' {
                    depth -= 1;
                    if depth == 0 {
                        index += 1;
                        break;
                    }
                }
                index += 1;
            }
            while index < chars.len() && !chars[index].is_whitespace() {
                index += 1;
            }
        } else {
            while index < chars.len() && !chars[index].is_whitespace() {
                index += 1;
            }
        }
        words.push(chars[start..index].iter().collect());
    }
    words
}

fn normalize_paragraphs(summary: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut paragraph = Vec::new();
    for line in summary.lines() {
        let line = line.trim();
        if line.is_empty() {
            if !paragraph.is_empty() {
                result.push(paragraph.join(" "));
                paragraph.clear();
            }
            if result.last().is_some_and(|line: &String| !line.is_empty()) {
                result.push(String::new());
            }
        } else {
            paragraph.push(line);
        }
    }
    if !paragraph.is_empty() {
        result.push(paragraph.join(" "));
    }
    while result.first().is_some_and(String::is_empty) {
        result.remove(0);
    }
    while result.last().is_some_and(String::is_empty) {
        result.pop();
    }
    result
}

fn parse_content(standard: bool, content: &str) -> Javadoc {
    let mut summary = Vec::new();
    let mut tags = Vec::new();
    let mut current: Option<Tag> = None;
    for line in content.lines() {
        let line = line.trim_end();
        if let Some(tag_text) = line.trim_start().strip_prefix('@') {
            if let Some(tag) = current.take() {
                tags.push(tag);
            }
            let mut words = tag_text.split_whitespace();
            let name = words.next().unwrap_or_default().to_owned();
            let rest = words.collect::<Vec<_>>();
            let (subject, description) = match name.as_str() {
                "param" | "throws" | "exception" => {
                    if rest.is_empty() {
                        (String::new(), String::new())
                    } else {
                        (rest[0].to_owned(), rest[1..].join(" "))
                    }
                }
                _ => (String::new(), rest.join(" ")),
            };
            current = Some(Tag {
                name,
                subject,
                description,
            });
        } else if let Some(tag) = current.as_mut() {
            if !line.trim().is_empty() {
                if !tag.description.is_empty() {
                    tag.description.push(' ');
                }
                tag.description.push_str(line.trim());
            }
        } else {
            summary.push(line.to_owned());
        }
    }
    if let Some(tag) = current {
        tags.push(tag);
    }
    Javadoc {
        standard,
        summary: summary.join("\n"),
        tags,
    }
}

fn comment_nodes(root: Node<'_>) -> Vec<Node<'_>> {
    let mut comments = Vec::new();
    walk(root, &mut |node| {
        if matches!(node.kind(), "block_comment" | "line_comment") {
            comments.push(node);
        }
    });
    comments.sort_by_key(|node| node.start_byte());
    comments
}

fn preceding_javadoc(source: &str, start: usize, comments: &[Node<'_>]) -> Option<DocSpan> {
    let comment = comments.iter().rev().find(|comment| {
        comment.end_byte() <= start
            && source[comment.start_byte()..comment.end_byte()].starts_with("/**")
    })?;
    // 方法节点已包含其注解(modifiers),间隔必须仅为空白,否则视为不相邻。
    let gap = &source[comment.end_byte()..start];
    if !gap.chars().all(char::is_whitespace) {
        return None;
    }
    Some(DocSpan {
        start: comment.start_byte(),
        end: comment.end_byte(),
        raw: source[comment.start_byte()..comment.end_byte()].to_owned(),
        annotations: gap.to_owned(),
    })
}

fn method_parameters(node: Node<'_>, source: &str) -> (Vec<String>, Vec<String>) {
    let mut parameters = Vec::new();
    let mut types = Vec::new();
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if !matches!(
            child.kind(),
            "formal_parameter" | "spread_parameter" | "receiver_parameter"
        ) {
            continue;
        }
        if let Some(name) = child.child_by_field_name("name") {
            parameters.push(text(name, source));
        }
        if let Some(parameter_type) = child.child_by_field_name("type") {
            types.push(text(parameter_type, source));
        } else {
            types.push(text(child, source));
        }
    }
    (parameters, types)
}

fn type_parameters(node: Node<'_>, source: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.kind() == "type_parameter" {
            let name = child
                .child_by_field_name("name")
                .or_else(|| child.named_child(0));
            if let Some(name) = name {
                result.push(format!("<{}>", text(name, source)));
            }
        }
    }
    result
}

fn declared_throws(node: Node<'_>, source: &str) -> Vec<String> {
    let raw = text(node, source);
    let raw = raw.trim().strip_prefix("throws ").unwrap_or(raw.trim());
    split_top_level(raw, ',')
        .into_iter()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .collect()
}

fn split_top_level(value: &str, separator: char) -> Vec<String> {
    let mut result = Vec::new();
    let mut start = 0;
    let mut depth: usize = 0;
    for (index, character) in value.char_indices() {
        match character {
            '<' | '(' | '[' => depth += 1,
            '>' | ')' | ']' => depth = depth.saturating_sub(1),
            character if character == separator && depth == 0 => {
                result.push(value_to_string(&value[start..index]));
                start = index + character.len_utf8();
            }
            _ => {}
        }
    }
    result.push(value_to_string(&value[start..]));
    result
}

fn value_to_string(value: &str) -> String {
    value.trim().to_owned()
}

fn child_by_kind<'a>(node: Node<'a>, kind: &str) -> Option<Node<'a>> {
    let mut cursor = node.walk();
    node.children(&mut cursor)
        .find(|child| child.kind() == kind)
}

fn text(node: Node<'_>, source: &str) -> String {
    node.utf8_text(source.as_bytes())
        .unwrap_or_default()
        .trim()
        .to_owned()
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

pub fn simple_type_name(value: &str) -> &str {
    let value = value.trim();
    let value = value.split('<').next().unwrap_or(value);
    value.rsplit('.').next().unwrap_or(value).trim()
}
