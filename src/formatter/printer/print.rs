//! 节点分发与公共工具。

use tree_sitter::Node;

use super::Printer;
use super::comment::comment_doc;
use super::layout::Doc;

pub(super) fn node_text(node: Node<'_>, ctx: &Printer<'_>) -> String {
    ctx.source[node.start_byte()..node.end_byte()].to_owned()
}

pub(super) fn children<'a>(node: Node<'a>, _ctx: &Printer<'_>) -> Vec<Node<'a>> {
    let mut cursor = node.walk();
    node.children(&mut cursor).collect()
}

pub(super) fn named_children<'a>(node: Node<'a>, _ctx: &Printer<'_>) -> Vec<Node<'a>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).collect()
}

/// 通用分发：注释、表达式/类型、语句、声明。
pub(super) fn print_node(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let kind = node.kind();
    if matches!(kind, "line_comment" | "block_comment") {
        return Some(comment_doc(kind, &node_text(node, ctx)));
    }
    // 子树含行注释的语句/字段按原文输出，防止注释边界被重排破坏。
    if (is_statement_kind(kind) || matches!(kind, "field_declaration" | "enum_constant"))
        && ctx.line_comment_nodes.contains(&node.id())
    {
        return Some(raw_statement_doc(node, ctx));
    }
    if is_expression_kind(kind) {
        return super::expr::print_expr(node, ctx);
    }
    if is_statement_kind(kind) {
        return super::stmt::print_stmt(node, ctx);
    }
    if is_declaration_kind(kind) {
        return super::decl::print_decl(node, ctx);
    }
    None
}

/// 含行注释的语句/字段按原文输出，仅做缩进归一化：
/// 首行缩进交给外层缩进系统，后续行保持与“最小非空行缩进”的相对差。
/// 每行减去相同基准，文本块等内容的相对缩进不变，语义不受影响。
fn raw_statement_doc(node: Node<'_>, ctx: &Printer<'_>) -> Doc {
    let end = ctx
        .line_comment_ends
        .get(&node.id())
        .copied()
        .unwrap_or(node.end_byte());
    let text = &ctx.source[node.start_byte()..end];
    let lines: Vec<&str> = text.split('\n').collect();
    // tree-sitter 节点的首行不含行首缩进，需从源码行首补算。
    let line_start = ctx.source[..node.start_byte()]
        .rfind('\n')
        .map_or(0, |index| index + 1);
    let first_indent = ctx.source[line_start..node.start_byte()]
        .chars()
        .take_while(|character| matches!(character, ' ' | '\t'))
        .count();
    let mut common = usize::MAX;
    for (index, line) in lines.iter().enumerate() {
        if !line.trim().is_empty() {
            common = common.min(if index == 0 {
                first_indent
            } else {
                leading_indent(line)
            });
        }
    }
    if common == usize::MAX {
        common = 0;
    }
    // 有内容的 `{}` 花括号按环境感知对齐：行缩进至少为“所属花括号深度 × 缩进宽度”，
    // 与源码相对差取较大者，既修正块内欠缩进，又不破坏链式/实参的既有对齐。
    let depths = brace_depths(text);
    let mut docs = Vec::with_capacity(lines.len().saturating_mul(2).saturating_sub(1));
    for (index, line) in lines.iter().enumerate() {
        if index == 0 {
            docs.push(Doc::Text(trim_indent(line).to_owned()));
        } else {
            docs.push(Doc::Hardline);
            if line.trim().is_empty() {
                continue;
            }
            let relative = leading_indent(line).saturating_sub(common);
            let depth_based = depths[index] * ctx.config.indent_size;
            let mut continuation = " ".repeat(relative.max(depth_based));
            continuation.push_str(trim_indent(line));
            docs.push(Doc::Text(continuation));
        }
    }
    Doc::Concat(docs)
}

/// 逐行计算行“所属”的花括号深度：先减去行首连续右花括号，使 `};` 归属外层。
/// 在整段原文上做一次扫描，文本块/块注释的状态跨行保持，
/// 从而跳过字符串、字符、文本块、行注释与块注释内的花括号，避免把字面量当结构。
fn brace_depths(text: &str) -> Vec<usize> {
    let mut depths = Vec::new();
    let mut depth: usize = 0;
    let mut in_text_block = false;
    let mut in_block_comment = false;
    for line in text.split('\n') {
        let bytes = line.as_bytes();
        let mut index = 0;
        // 行首连续右花括号让本行归属外层；文本块/块注释内容行不参与。
        let close_lead = if in_text_block || in_block_comment {
            0
        } else {
            while index < bytes.len() && matches!(bytes[index], b' ' | b'\t') {
                index += 1;
            }
            let mut count = 0;
            while index < bytes.len() && bytes[index] == b'}' {
                count += 1;
                index += 1;
            }
            count
        };
        depths.push(depth.saturating_sub(close_lead));
        // 整行从行首重新扫描，行首右花括号同样计入深度更新。
        index = 0;
        while index < bytes.len() {
            if in_text_block {
                if bytes.get(index..index + 3) == Some(b"\"\"\"") {
                    let mut backslashes = 0;
                    let mut cursor = index;
                    while cursor > 0 && bytes[cursor - 1] == b'\\' {
                        backslashes += 1;
                        cursor -= 1;
                    }
                    index += 3;
                    // `\"\"\"` 是文本块内的转义分隔符，不算结束。
                    if backslashes % 2 == 0 {
                        in_text_block = false;
                    }
                } else {
                    index += 1;
                }
                continue;
            }
            if in_block_comment {
                if bytes.get(index..index + 2) == Some(b"*/") {
                    in_block_comment = false;
                    index += 2;
                } else {
                    index += 1;
                }
                continue;
            }
            match bytes[index] {
                b'"' => {
                    if bytes.get(index..index + 3) == Some(b"\"\"\"") {
                        in_text_block = true;
                        index += 3;
                    } else {
                        index += 1;
                        while index < bytes.len() && bytes[index] != b'"' {
                            if bytes[index] == b'\\' {
                                index += 1;
                            }
                            index += 1;
                        }
                        if index < bytes.len() {
                            index += 1;
                        }
                    }
                }
                b'\'' => {
                    index += 1;
                    while index < bytes.len() && bytes[index] != b'\'' {
                        if bytes[index] == b'\\' {
                            index += 1;
                        }
                        index += 1;
                    }
                    if index < bytes.len() {
                        index += 1;
                    }
                }
                b'/' if bytes.get(index..index + 2) == Some(b"//") => break,
                b'/' if bytes.get(index..index + 2) == Some(b"/*") => {
                    in_block_comment = true;
                    index += 2;
                }
                b'{' => {
                    depth += 1;
                    index += 1;
                }
                b'}' => {
                    depth = depth.saturating_sub(1);
                    index += 1;
                }
                _ => {
                    index += 1;
                    while index < bytes.len() && bytes[index] & 0b1100_0000 == 0b1000_0000 {
                        index += 1;
                    }
                }
            }
        }
    }
    depths
}

fn leading_indent(line: &str) -> usize {
    line.chars()
        .take_while(|character| matches!(character, ' ' | '\t'))
        .count()
}

fn trim_indent(line: &str) -> &str {
    line.trim_start_matches([' ', '\t'])
}

pub(super) fn is_expression_kind(kind: &str) -> bool {
    matches!(
        kind,
        "identifier"
            | "true"
            | "false"
            | "null_literal"
            | "decimal_integer_literal"
            | "decimal_floating_point_literal"
            | "hex_integer_literal"
            | "octal_integer_literal"
            | "binary_integer_literal"
            | "hex_floating_point_literal"
            | "string_literal"
            | "character_literal"
            | "this"
            | "super"
            | "scoped_identifier"
            | "field_access"
            | "method_invocation"
            | "object_creation_expression"
            | "argument_list"
            | "array_creation_expression"
            | "array_access"
            | "array_initializer"
            | "cast_expression"
            | "binary_expression"
            | "unary_expression"
            | "update_expression"
            | "ternary_expression"
            | "assignment_expression"
            | "parenthesized_expression"
            | "lambda_expression"
            | "method_reference"
            | "instanceof_expression"
            | "switch_expression"
            | "class_literal"
            | "type_identifier"
            | "integral_type"
            | "floating_point_type"
            | "boolean_type"
            | "void_type"
            | "inferred_type"
            | "generic_type"
            | "type_arguments"
            | "type_parameters"
            | "type_parameter"
            | "wildcard"
            | "array_type"
            | "dimensions"
            | "scoped_type_identifier"
    )
}

pub(super) fn is_statement_kind(kind: &str) -> bool {
    matches!(
        kind,
        "expression_statement"
            | "local_variable_declaration"
            | "if_statement"
            | "for_statement"
            | "enhanced_for_statement"
            | "while_statement"
            | "do_statement"
            | "switch_statement"
            | "switch_block"
            | "switch_block_statement_group"
            | "switch_rule"
            | "switch_label"
            | "try_statement"
            | "try_with_resources_statement"
            | "throw_statement"
            | "yield_statement"
            | "return_statement"
            | "explicit_constructor_invocation"
            | "break_statement"
            | "continue_statement"
            | "empty_statement"
            | "labeled_statement"
            | "assert_statement"
            | "synchronized_statement"
            | "block"
            | "catch_clause"
            | "finally_clause"
            | "for_update"
    )
}

pub(super) fn is_declaration_kind(kind: &str) -> bool {
    matches!(
        kind,
        "class_declaration"
            | "interface_declaration"
            | "enum_declaration"
            | "record_declaration"
            | "annotation_type_declaration"
            | "module_declaration"
            | "module_body"
            | "requires_module_directive"
            | "exports_module_directive"
            | "opens_module_directive"
            | "uses_module_directive"
            | "provides_module_directive"
            | "requires_modifier"
            | "method_declaration"
            | "constructor_declaration"
            | "field_declaration"
            | "enum_constant"
            | "enum_body_declarations"
            | "class_body"
            | "interface_body"
            | "annotation_type_body"
            | "annotation_type_element_declaration"
            | "formal_parameters"
            | "formal_parameter"
            | "spread_parameter"
            | "modifiers"
            | "marker_annotation"
            | "annotation"
            | "package_declaration"
            | "import_declaration"
            | "superclass"
            | "super_interfaces"
            | "permits"
            | "throws"
            | "exception_list"
            | "type_list"
            | "variable_declarator"
            | "local_variable_declaration"
            | "receiver_parameter"
            | "constructor_body"
            | "static_initializer"
            | "catch_formal_parameter"
            | "catch_type"
            | "annotation_argument_list"
            | "element_value_pair"
            | "element_value_array_initializer"
    )
}

/// 追加一个文档片段；若上一片段不是以换行/空格结尾，则先补一个空格。
pub(super) fn push_spaced(docs: &mut Vec<Doc>, doc: Doc) {
    if !docs.is_empty()
        && !ends_with_newline(docs.last().expect("non-empty"))
        && !ends_with_space(docs.last().expect("non-empty"))
    {
        docs.push(Doc::Text(" ".to_owned()));
    }
    docs.push(doc);
}

pub(super) fn ends_with_newline(doc: &Doc) -> bool {
    match doc {
        Doc::Hardline => true,
        Doc::Concat(docs) => docs.last().map_or(false, ends_with_newline),
        Doc::Text(text) => text.ends_with('\n'),
        _ => false,
    }
}

pub(super) fn ends_with_space(doc: &Doc) -> bool {
    match doc {
        Doc::Text(text) => text.ends_with(' '),
        Doc::Concat(docs) => docs.last().map_or(false, ends_with_space),
        _ => false,
    }
}

/// 方法/构造器实现体：空实现（无内容，注释不算）折叠为单行 `{}`。
/// 仅含单行块注释（含 `/** ... */`）时折叠为 `{ /* ... */ }`；
/// 含行注释或多行注释时保持多行，避免行注释吞掉闭合括号。
pub(super) fn implementation_body_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let all = children(node, ctx);
    let items = &all[1..all.len().saturating_sub(1)];
    if items.is_empty() {
        return Some(Doc::Text("{}".to_owned()));
    }
    if items
        .iter()
        .all(|item| item.kind() == "block_comment" && !node_text(*item, ctx).contains('\n'))
    {
        // BlockComment 布局自带前导空格，注释之间无需额外分隔。
        let mut docs = vec![Doc::Text("{".to_owned())];
        for item in items {
            docs.push(comment_doc("block_comment", &node_text(*item, ctx)));
        }
        docs.push(Doc::Text(" }".to_owned()));
        return Some(Doc::Concat(docs));
    }
    brace_block("{", node, ctx, "}")
}

/// 通用“大括号块”：`{` + 缩进项 + `}`，保留源中空行。
pub(super) fn brace_block(
    open_text: &str,
    node: Node<'_>,
    ctx: &Printer<'_>,
    close_text: &str,
) -> Option<Doc> {
    let all = children(node, ctx);
    let open = *all.first()?;
    let close = *all.last()?;
    let items = &all[1..all.len().saturating_sub(1)];
    if items.is_empty() {
        let mut docs = vec![Doc::Text(open_text.to_owned()), Doc::Hardline];
        if has_blank(ctx, open.end_byte(), close.start_byte()) {
            docs.push(Doc::Hardline);
        }
        docs.push(Doc::Text(close_text.to_owned()));
        return Some(Doc::Concat(docs));
    }
    let mut inner = vec![Doc::Hardline];
    let mut prev_end = open.end_byte();
    let mut first = true;
    for item in items {
        let doc = print_node(*item, ctx)?;
        // 已被前一项原文（pass-through 语句）覆盖的注释不再输出。
        if matches!(item.kind(), "line_comment" | "block_comment")
            && (item.start_byte() < prev_end || ctx.absorbed_comments.contains(&item.id()))
        {
            prev_end = prev_end.max(item.end_byte());
            continue;
        }
        let blank = has_blank(ctx, prev_end, item.start_byte());
        // 行尾注释（与上一项同行的行注释）直接附在上一行末尾，不另起一行。
        // 块注释/javadoc 保持独立一行。
        if !first
            && item.kind() == "line_comment"
            && !super::comment::has_newline(ctx.source, prev_end, item.start_byte())
        {
            inner.push(doc);
            prev_end = item.end_byte();
            continue;
        }
        if first {
            if blank {
                inner.push(Doc::Hardline);
            }
        } else {
            if blank {
                inner.push(Doc::Hardline);
            }
            inner.push(Doc::Hardline);
        }
        inner.push(doc);
        prev_end = item.end_byte();
        first = false;
    }
    if has_blank(ctx, prev_end, close.start_byte()) {
        inner.push(Doc::Hardline);
    }
    Some(Doc::Concat(vec![
        Doc::Text(open_text.to_owned()),
        Doc::Indent(Box::new(Doc::Concat(inner))),
        Doc::Hardline,
        Doc::Text(close_text.to_owned()),
    ]))
}

fn has_blank(ctx: &Printer<'_>, prev_end: usize, next_start: usize) -> bool {
    super::comment::has_blank_line(ctx.source, prev_end, next_start)
}
