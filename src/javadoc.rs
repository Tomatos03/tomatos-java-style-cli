use tree_sitter::{Node, Parser};

use crate::util::walk;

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
    Some(methods_from_tree(&tree, source))
}

/// 使用调用方已解析的 tree 提取方法信息，避免对同一份源码重复解析。
pub fn methods_from_tree(tree: &tree_sitter::Tree, source: &str) -> Vec<MethodInfo> {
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
    result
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
    for (index, paragraph) in summary_lines.iter().enumerate() {
        if paragraph.is_empty() {
            if !lines.is_empty() && lines.last().is_some_and(|line: &String| !line.is_empty()) {
                lines.push(String::new());
            }
        } else {
            lines.extend(wrap_paragraph(
                paragraph,
                width,
                index + 1 == summary_lines.len(),
            ));
        }
    }
    if !parsed.tags.is_empty() {
        if !lines.is_empty() && !lines.last().is_some_and(String::is_empty) {
            lines.push(String::new());
        }
        for tag in parsed.tags {
            lines.extend(format_tag(&tag, width));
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

/// 段落折行：内容先折行，再处理阅读器分段标记 `<p>`。
/// 非末段的单行段落末尾追加一个 `<p>`；摘要末行/唯一一行不追加，已有尾部 `<p>` 一并移除
/// （后面没有内容需要分段）；多行段落已有的尾部 `<p>` 追加到折行后的最后一行。
fn wrap_paragraph(paragraph: &str, width: usize, is_last: bool) -> Vec<String> {
    let trimmed = paragraph.trim_end();
    let mut content = trimmed;
    let mut trailing_p = false;
    while let Some(rest) = content.strip_suffix("<p>") {
        content = rest.trim_end();
        trailing_p = true;
    }
    if content.is_empty() {
        return vec!["<p>".to_owned()];
    }
    let mut wrapped = wrap_text(content, width);
    if !is_last && (trailing_p || wrapped.len() == 1) {
        wrapped
            .last_mut()
            .expect("wrap_text 至少返回一行")
            .push_str(" <p>");
    }
    wrapped
}

fn format_tag(tag: &Tag, width: usize) -> Vec<String> {
    let label = if tag.subject.is_empty() {
        format!("@{}", tag.name)
    } else {
        format!("@{} {}", tag.name, tag.subject)
    };
    if tag.description.is_empty() {
        return vec![label];
    }
    let description_width = width.saturating_sub(label.chars().count() + 1);
    let mut wrapped = wrap_text(&tag.description, description_width);
    if wrapped.len() > 1 {
        let continuation = " ".repeat(label.chars().count() + 1);
        for line in wrapped.iter_mut().skip(1) {
            if line.chars().count() > description_width {
                // wrap_text 已遵守宽度；长 token 保持整行不拆，不补续行缩进。
                continue;
            }
            *line = format!("{continuation}{line}");
        }
    }
    wrapped.insert(0, label);
    let first_description = wrapped.remove(1);
    wrapped[0].push(' ');
    wrapped[0].push_str(&first_description);
    wrapped
}

/// 按“内容最大字符数”折行：`width` 指 ` * ` 之后的注释内容长度。
///
/// 默认在空白与中日韩字符边界折行；以下内容整体保持不拆开：
/// - 英文单词/标识符（含驼峰与下划线）
/// - 内联标签与引用（`{@link ...}`、`{@code ...}`、`{@value ...}` 等）
/// - URL、限定名/泛型、方法引用（`Foo#bar(int)`）、数字与版本号、邮箱
/// - 带空格的字符串字面量（`"..."`）
fn wrap_text(text: &str, width: usize) -> Vec<String> {
    if text.is_empty() {
        return vec![String::new()];
    }
    let atoms = javadoc_atoms(text);
    let mut result = Vec::new();
    let mut current = String::new();
    let mut current_width = 0usize;
    for atom in atoms {
        let (piece, spaced) = match atom {
            Atom::Cjk(ch, spaced) => (ch.to_string(), spaced),
            Atom::Word(word, spaced) => (word, spaced),
        };
        let piece_width = piece.chars().count();
        if current.is_empty() {
            current.push_str(&piece);
            current_width = piece_width;
        } else {
            let space = usize::from(spaced);
            if current_width + space + piece_width <= width {
                if spaced {
                    current.push(' ');
                }
                current.push_str(&piece);
                current_width += space + piece_width;
            } else {
                result.push(current);
                current = piece;
                current_width = piece_width;
            }
        }
    }
    if !current.is_empty() {
        result.push(current);
    }
    result
}

/// 折行单元：`Cjk` 为可逐字折行的中日韩字符，`Word` 为内部不可拆分的整体 token。
enum Atom {
    Cjk(char, bool),
    Word(String, bool),
}

fn javadoc_atoms(text: &str) -> Vec<Atom> {
    let chars: Vec<char> = text.chars().collect();
    let mut atoms = Vec::new();
    let mut index = 0;
    let mut spaced = false;
    while index < chars.len() {
        if chars[index].is_whitespace() {
            spaced = true;
            index += 1;
            continue;
        }
        // 内联标签 { @... }：整体作为一个原子，尾随的非空白/非中日韩字符一并保留。
        if inline_tag_at(&chars, index) {
            let start = index;
            let mut depth: usize = 0;
            while index < chars.len() {
                match chars[index] {
                    '{' => depth += 1,
                    '}' => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            index += 1;
                            break;
                        }
                    }
                    _ => {}
                }
                index += 1;
            }
            while index < chars.len() && !chars[index].is_whitespace() && !is_cjk(chars[index]) {
                index += 1;
            }
            atoms.push(Atom::Word(chars[start..index].iter().collect(), spaced));
            spaced = false;
            continue;
        }
        // 带空格的字符串字面量："..." 整体不拆。
        if chars[index] == '"' {
            let start = index;
            index += 1;
            while index < chars.len() && chars[index] != '"' {
                index += 1;
            }
            if index < chars.len() {
                index += 1;
            }
            atoms.push(Atom::Word(chars[start..index].iter().collect(), spaced));
            spaced = false;
            continue;
        }
        // 中日韩字符：每个字符都是独立可折行单元。
        if is_cjk(chars[index]) {
            // CJK 标点前不插入空格（中文排版规范），避免出现“文本 。”这种写法。
            atoms.push(Atom::Cjk(
                chars[index],
                spaced && !is_cjk_punctuation(chars[index]),
            ));
            spaced = false;
            index += 1;
            continue;
        }
        // 普通连续串（英文单词、URL、限定名、数字、版本号等）整体不拆。
        let start = index;
        while index < chars.len()
            && !chars[index].is_whitespace()
            && !is_cjk(chars[index])
            && !inline_tag_at(&chars, index)
            && chars[index] != '"'
        {
            index += 1;
        }
        atoms.push(Atom::Word(chars[start..index].iter().collect(), spaced));
        spaced = false;
    }
    atoms
}

fn inline_tag_at(chars: &[char], index: usize) -> bool {
    chars[index] == '{' && chars.get(index + 1) == Some(&'@')
}

/// 中日韩字符：表意文字（含扩展区）、假名、谚文，以及 CJK/全角标点。
fn is_cjk(ch: char) -> bool {
    matches!(ch as u32,
        0x3000..=0x303F // CJK 标点（全角空格、顿号、句号等）
            | 0x3040..=0x30FF // 平假名/片假名
            | 0x31F0..=0x31FF // 片假名扩展
            | 0x3400..=0x4DBF // 扩展 A
            | 0x4E00..=0x9FFF // 基本区
            | 0xAC00..=0xD7AF // 谚文音节
            | 0xF900..=0xFAFF // 兼容表意文字
            | 0xFF00..=0xFFEF // 全角形式（全角逗号、句号、括号等）
            | 0x20000..=0x2A6DF // 扩展 B
            | 0x2A700..=0x2B73F // 扩展 C
            | 0x2B740..=0x2B81F // 扩展 D
            | 0x2B820..=0x2CEAF // 扩展 E
            | 0x2CEB0..=0x2EBEF // 扩展 F
            | 0x30000..=0x3134F // 扩展 G
    )
}

fn normalize_paragraphs(summary: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut paragraph = Vec::new();
    for line in summary.lines() {
        let line = line.trim();
        if line.is_empty() {
            if !paragraph.is_empty() {
                result.push(join_paragraph(&paragraph));
                paragraph.clear();
            }
            if result.last().is_some_and(|line: &String| !line.is_empty()) {
                result.push(String::new());
            }
        } else {
            // 阅读器分段标记 <p>：删除原标记并结束当前段落，之后由 wrap_paragraph
            // 在段落末尾追加 <p>。兼容独立成行、行尾与行中三种写法，保证重排后幂等。
            let segments: Vec<&str> = line.split("<p>").collect();
            for (index, segment) in segments.iter().enumerate() {
                let segment = segment.trim();
                if !segment.is_empty() {
                    paragraph.push(segment.to_owned());
                }
                if index + 1 < segments.len() && !paragraph.is_empty() {
                    result.push(format!("{} <p>", join_paragraph(&paragraph)));
                    paragraph.clear();
                }
            }
        }
    }
    if !paragraph.is_empty() {
        result.push(join_paragraph(&paragraph));
    }
    while result.first().is_some_and(String::is_empty) {
        result.remove(0);
    }
    while result.last().is_some_and(String::is_empty) {
        result.pop();
    }
    result
}

/// 将段落各行合并为一段：行首为 CJK 标点时不再插入空格，
/// 避免断行后的句号、逗号等与正文之间出现多余空格。
fn join_paragraph(paragraph: &[String]) -> String {
    let mut text = String::new();
    for (index, part) in paragraph.iter().enumerate() {
        if index > 0 && !part.chars().next().is_some_and(is_cjk_punctuation) {
            text.push(' ');
        }
        text.push_str(part);
    }
    text
}

fn is_cjk_punctuation(ch: char) -> bool {
    matches!(ch as u32,
        0x3000..=0x303F // CJK 符号与标点
            | 0xFF01..=0xFF0F // 全角标点：！＂＃＄％＆＇（）＊＋，－．／
            | 0xFF1A..=0xFF1F // ：；＜＝＞？＠
            | 0xFF5B..=0xFF65 // ［＼］＾＿｀｛｜｝～・
    )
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

pub fn simple_type_name(value: &str) -> &str {
    let value = value.trim();
    let value = value.split('<').next().unwrap_or(value);
    value.rsplit('.').next().unwrap_or(value).trim()
}
