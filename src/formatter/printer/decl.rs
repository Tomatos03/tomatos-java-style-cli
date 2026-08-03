//! 类型与成员声明。

use tree_sitter::Node;

use super::Printer;
use super::layout::Doc;
use super::print::{
    brace_block, children, implementation_body_doc, node_text, print_node, push_spaced,
};
use crate::util::named_children;

pub(super) fn print_decl(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    match node.kind() {
        "class_declaration" => type_declaration_doc(node, ctx, "class"),
        "interface_declaration" => type_declaration_doc(node, ctx, "interface"),
        "enum_declaration" => enum_declaration_doc(node, ctx),
        "record_declaration" => record_declaration_doc(node, ctx),
        "annotation_type_declaration" => annotation_type_doc(node, ctx),
        "module_declaration" => module_declaration_doc(node, ctx),
        "module_body" => brace_block("{", node, ctx, "}"),
        "requires_module_directive"
        | "exports_module_directive"
        | "opens_module_directive"
        | "uses_module_directive"
        | "provides_module_directive" => module_directive_doc(node, ctx),
        "requires_modifier" => Some(Doc::Text(node_text(node, ctx))),
        "method_declaration" => member_declaration_doc(node, ctx, "block"),
        "constructor_declaration" => member_declaration_doc(node, ctx, "constructor_body"),
        "static_initializer" => static_initializer_doc(node, ctx),
        "annotation_type_element_declaration" => annotation_type_element_declaration_doc(node, ctx),
        "field_declaration" => field_declaration_doc(node, ctx),
        "constant_declaration" => field_declaration_doc(node, ctx),
        "enum_constant" => enum_constant_doc(node, ctx),
        "enum_body_declarations" => enum_body_declarations_doc(node, ctx),
        "class_body" | "interface_body" | "annotation_type_body" => {
            brace_block("{", node, ctx, "}")
        }
        "constructor_body" => brace_block("{", node, ctx, "}"),
        "catch_formal_parameter" => catch_formal_parameter_doc(node, ctx),
        "catch_type" => catch_type_doc(node, ctx),
        "annotation_argument_list" => super::expr::argument_list_doc(node, ctx, 2),
        "element_value_pair" => element_value_pair_doc(node, ctx),
        "element_value_array_initializer" => super::expr::array_initializer_doc(node, ctx),
        "formal_parameters" => formal_parameters_doc(node, ctx),
        "formal_parameter" => formal_parameter_doc(node, ctx, false),
        "spread_parameter" => spread_parameter_doc(node, ctx),
        "modifiers" => modifiers_doc(node, ctx),
        "marker_annotation" | "annotation" => annotation_doc(node, ctx),
        "package_declaration" | "import_declaration" => Some(Doc::Text(node_text(node, ctx))),
        "superclass" => superclass_doc(node, ctx),
        "super_interfaces" => super_interfaces_doc(node, ctx),
        "extends_interfaces" => extends_interfaces_doc(node, ctx),
        "permits" => permits_doc(node, ctx),
        "throws" => throws_doc(node, ctx),
        "exception_list" | "type_list" => type_list_doc(node, ctx),
        "variable_declarator" => variable_declarator_doc(node, ctx),
        "receiver_parameter" => receiver_parameter_doc(node, ctx),
        _ => None,
    }
}

fn module_declaration_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    for child in children(node, ctx) {
        match child.kind() {
            "module_body" => push_spaced(&mut docs, brace_block("{", child, ctx, "}")?),
            _ if child.is_named() => push_spaced(&mut docs, print_node(child, ctx)?),
            _ => push_spaced(&mut docs, Doc::Text(node_text(child, ctx))),
        }
    }
    Some(Doc::Concat(docs))
}

/// module 指令：requires/exports/opens/uses/provides + 名称 + 可选的 to/with 子句 + `;`。
fn module_directive_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    for child in children(node, ctx) {
        match child.kind() {
            ";" => docs.push(Doc::Text(";".to_owned())),
            "," => docs.push(Doc::Text(", ".to_owned())),
            _ if child.is_named() => push_spaced(&mut docs, print_node(child, ctx)?),
            _ => push_spaced(&mut docs, Doc::Text(node_text(child, ctx))),
        }
    }
    Some(Doc::Concat(docs))
}

fn type_declaration_doc(node: Node<'_>, ctx: &Printer<'_>, keyword: &str) -> Option<Doc> {
    let mut docs = Vec::new();
    for child in children(node, ctx) {
        match child.kind() {
            kind if kind == keyword => push_spaced(&mut docs, Doc::Text(keyword.to_owned())),
            "class_body" | "interface_body" => push_spaced(&mut docs, print_node(child, ctx)?),
            "modifiers" => push_spaced(&mut docs, modifiers_doc(child, ctx)?),
            // 类型参数紧贴类名：Stress<T> 而非 Stress <T>
            "type_parameters" => docs.push(print_node(child, ctx)?),
            _ => push_spaced(&mut docs, print_node(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

fn enum_declaration_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut parts = Vec::new();
    for child in children(node, ctx) {
        match child.kind() {
            "enum" => parts.push(Doc::Text("enum".to_owned())),
            "enum_body" => parts.push(enum_body_doc(child, ctx)?),
            "modifiers" => parts.push(modifiers_doc(child, ctx)?),
            _ => parts.push(print_node(child, ctx)?),
        }
    }
    Some(join_parts(parts))
}

fn enum_body_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let all = children(node, ctx);
    let open = *all.first()?;
    let close = *all.last()?;
    let items = &all[1..all.len().saturating_sub(1)];
    if items.is_empty() {
        return Some(Doc::Concat(vec![
            Doc::Text("{".to_owned()),
            Doc::Hardline,
            Doc::Text("}".to_owned()),
        ]));
    }
    // 简单枚举（常量无参数/类体、无成员声明）允许内联：{ A, B, C }
    let simple = items.iter().all(|item| {
        item.kind() == ","
            || item.kind() == "enum_constant"
                && item
                    .children(&mut item.walk())
                    .all(|child| matches!(child.kind(), "modifiers" | "identifier"))
    });
    if simple {
        let mut joined = Vec::new();
        let mut first = true;
        for item in items {
            if item.kind() == "enum_constant" {
                if !first {
                    joined.push(Doc::Text(",".to_owned()));
                    joined.push(Doc::Line);
                }
                joined.push(print_node(*item, ctx)?);
                first = false;
            }
        }
        return Some(Doc::Group {
            doc: Box::new(Doc::Concat(vec![
                Doc::Text("{".to_owned()),
                Doc::Indent(Box::new(Doc::Concat(vec![Doc::Line, Doc::Concat(joined)]))),
                Doc::Line,
                Doc::Text("}".to_owned()),
            ])),
            force_break: false,
        });
    }
    let mut docs = Vec::new();
    let mut prev_end = open.end_byte();
    let mut first = true;
    let mut last_constant = false;
    let mut appended_comma = false;
    for item in items {
        // 已被前一项原文（pass-through 语句）吸收的注释不再输出。
        if matches!(item.kind(), "line_comment" | "block_comment")
            && (item.start_byte() < prev_end || ctx.absorbed_comments.contains(&item.id()))
        {
            prev_end = prev_end.max(item.end_byte());
            continue;
        }
        match item.kind() {
            "," => continue,
            "enum_body_declarations" => {
                // 常量列表由 `;` 收尾：去掉上一个常量后的逗号。
                if last_constant && appended_comma {
                    docs.pop();
                }
                docs.push(enum_body_declarations_doc(*item, ctx)?);
                last_constant = false;
                appended_comma = false;
                prev_end = item.end_byte();
                continue;
            }
            _ => {}
        }
        docs.push(Doc::Hardline);
        if !first && super::comment::has_blank_line(ctx.source, prev_end, item.start_byte()) {
            docs.push(Doc::Hardline);
        }
        let doc = print_node(*item, ctx)?;
        if item.kind() == "enum_constant" {
            docs.push(doc);
            // 行尾注释被吸收时已包含逗号（`A(1),  // note`），避免重复追加。
            if !raw_absorbs_comma(*item, ctx) {
                docs.push(Doc::Text(",".to_owned()));
                appended_comma = true;
            } else {
                appended_comma = false;
            }
            last_constant = true;
        } else {
            docs.push(doc);
            last_constant = false;
            appended_comma = false;
        }
        prev_end = item.end_byte();
        first = false;
    }
    // 去除最后一个常量后的逗号（A, B }），保留源中的结尾逗号。
    if last_constant
        && appended_comma
        && !source_has_trailing_comma(ctx.source, prev_end, close.start_byte())
    {
        docs.pop();
    }
    Some(Doc::Concat(vec![
        Doc::Text("{".to_owned()),
        Doc::Indent(Box::new(Doc::Concat(docs))),
        Doc::Hardline,
        Doc::Text("}".to_owned()),
    ]))
}

/// 枚举常量被行尾注释吸收时，吸收文本是否已包含尾随逗号（如 `A(1),  // note`）。
fn raw_absorbs_comma(node: Node<'_>, ctx: &Printer<'_>) -> bool {
    let Some(&end) = ctx.line_comment_ends.get(&node.id()) else {
        return false;
    };
    ctx.source[node.end_byte()..end]
        .trim_start()
        .starts_with(',')
}

fn enum_body_declarations_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    let mut first = true;
    for child in children(node, ctx) {
        if child.kind() == ";" {
            docs.push(Doc::Text(";".to_owned()));
            first = false;
            continue;
        }
        if !first {
            docs.push(Doc::Hardline);
        }
        docs.push(print_node(child, ctx)?);
        first = false;
    }
    Some(Doc::Concat(docs))
}

fn source_has_trailing_comma(source: &str, prev_end: usize, close_start: usize) -> bool {
    source[prev_end..close_start]
        .trim()
        .strip_prefix(',')
        .is_some()
}

fn record_declaration_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    for child in children(node, ctx) {
        match child.kind() {
            "record" => push_spaced(&mut docs, Doc::Text("record".to_owned())),
            "record_body" => docs.push(brace_block("{", child, ctx, "}")?),
            "modifiers" => push_spaced(&mut docs, modifiers_doc(child, ctx)?),
            "formal_parameters" => docs.push(print_node(child, ctx)?),
            _ => push_spaced(&mut docs, print_node(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

fn annotation_type_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut parts = Vec::new();
    for child in children(node, ctx) {
        match child.kind() {
            "@interface" | "interface" => parts.push(Doc::Text("@interface".to_owned())),
            "class_body" | "annotation_type_body" => parts.push(print_node(child, ctx)?),
            "modifiers" => parts.push(modifiers_doc(child, ctx)?),
            _ => parts.push(print_node(child, ctx)?),
        }
    }
    Some(join_parts(parts))
}

fn member_declaration_doc(node: Node<'_>, ctx: &Printer<'_>, body_kind: &str) -> Option<Doc> {
    let mut parts = Vec::new();
    let mut params: Option<Doc> = None;
    let mut body: Option<Doc> = None;
    let mut throws: Option<Doc> = None;
    let mut semicolon = false;
    for child in children(node, ctx) {
        match child.kind() {
            kind if kind == body_kind => body = Some(implementation_body_doc(child, ctx)?),
            ";" => semicolon = true,
            "modifiers" => parts.push(modifiers_doc(child, ctx)?),
            "formal_parameters" => {
                let param_nodes = named_children(child);
                let any_stacked = param_nodes
                    .iter()
                    .any(|param| parameter_annotation_stacked(*param, ctx));
                let items = param_nodes
                    .into_iter()
                    .map(|param| {
                        if param.kind() == "formal_parameter" {
                            formal_parameter_doc(param, ctx, any_stacked)
                        } else {
                            print_node(param, ctx)
                        }
                    })
                    .collect::<Option<Vec<_>>>()?;
                params = Some(super::expr::parens_group_declaration(items, ctx, 2));
            }
            "throws" => throws = Some(print_node(child, ctx)?),
            _ => parts.push(print_node(child, ctx)?),
        }
    }
    let mut docs = Vec::new();
    for part in parts {
        super::print::push_spaced(&mut docs, part);
    }
    if let Some(params) = params {
        docs.push(params);
    }
    if let Some(throws) = throws {
        docs.push(Doc::Text(" ".to_owned()));
        docs.push(throws);
    }
    if semicolon {
        docs.push(Doc::Text(";".to_owned()));
    }
    if let Some(body) = body {
        docs.push(Doc::Text(" ".to_owned()));
        docs.push(body);
    }
    Some(Doc::Concat(docs))
}

fn field_declaration_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    let mut pending_comma = false;
    let mut first = true;
    for child in children(node, ctx) {
        match child.kind() {
            "," => pending_comma = true,
            ";" => docs.push(Doc::Text(";".to_owned())),
            _ => {
                let part = print_node(child, ctx)?;
                if pending_comma {
                    docs.push(Doc::Text(", ".to_owned()));
                    pending_comma = false;
                    docs.push(part);
                } else if first {
                    docs.push(part);
                } else {
                    super::print::push_spaced(&mut docs, part);
                }
                first = false;
            }
        }
    }
    Some(Doc::Concat(docs))
}

fn enum_constant_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    for child in children(node, ctx) {
        match child.kind() {
            "modifiers" => push_spaced(&mut docs, modifiers_doc(child, ctx)?),
            "argument_list" => docs.push(super::expr::argument_list_doc(child, ctx, 2)?),
            "class_body" => push_spaced(&mut docs, brace_block("{", child, ctx, "}")?),
            _ => push_spaced(&mut docs, print_node(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

fn formal_parameters_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let param_nodes = named_children(node);
    let any_stacked = param_nodes
        .iter()
        .any(|param| parameter_annotation_stacked(*param, ctx));
    let items = param_nodes
        .into_iter()
        .map(|param| {
            if param.kind() == "formal_parameter" {
                formal_parameter_doc(param, ctx, any_stacked)
            } else {
                print_node(param, ctx)
            }
        })
        .collect::<Option<Vec<_>>>()?;
    Some(super::expr::parens_group_declaration(items, ctx, 2))
}

/// 参数在源码中是否已将注解与变量声明分两行（注解在上、声明在下）。
fn parameter_annotation_stacked(node: Node<'_>, ctx: &Printer<'_>) -> bool {
    let mut last_annotation: Option<Node<'_>> = None;
    let mut first_rest: Option<Node<'_>> = None;
    for child in children(node, ctx) {
        if child.kind() == "modifiers" {
            for modifier in children(child, ctx) {
                if matches!(modifier.kind(), "marker_annotation" | "annotation") {
                    last_annotation = Some(modifier);
                }
            }
        } else if first_rest.is_none() {
            first_rest = Some(child);
        }
    }
    if let (Some(annotation), Some(rest)) = (last_annotation, first_rest) {
        return ctx.source[annotation.end_byte()..rest.start_byte()].contains('\n');
    }
    false
}

fn formal_parameter_doc(node: Node<'_>, ctx: &Printer<'_>, force_stack: bool) -> Option<Doc> {
    let mut annotations = Vec::new();
    let mut rest = Vec::new();
    for child in children(node, ctx) {
        match child.kind() {
            "modifiers" => {
                for modifier in children(child, ctx) {
                    if matches!(modifier.kind(), "marker_annotation" | "annotation") {
                        annotations.push(annotation_doc(modifier, ctx)?);
                    } else {
                        rest.push(Doc::Text(node_text(modifier, ctx)));
                    }
                }
            }
            _ => rest.push(print_node(child, ctx)?),
        }
    }
    if annotations.is_empty() {
        return Some(join_parts(rest));
    }
    // 参数行超宽时：注解单独一行、变量声明换行跟在下面；
    // 注解行本身超宽时由其参数组自行展开（再超宽则不再处理）。
    let mut parts = Vec::new();
    for (index, annotation) in annotations.into_iter().enumerate() {
        if index > 0 {
            parts.push(Doc::Line);
        }
        parts.push(annotation);
    }
    // 平排时输出空格，断行时换到下一行。
    parts.push(Doc::Line);
    parts.push(join_parts(rest));
    Some(Doc::Group {
        doc: Box::new(Doc::Concat(parts)),
        force_break: force_stack,
    })
}

fn spread_parameter_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    let mut after_dots = false;
    for child in children(node, ctx) {
        match child.kind() {
            "..." => {
                docs.push(Doc::Text("...".to_owned()));
                after_dots = true;
            }
            _ => {
                if after_dots {
                    docs.push(Doc::Text(" ".to_owned()));
                    after_dots = false;
                }
                docs.push(print_node(child, ctx)?);
            }
        }
    }
    Some(Doc::Concat(docs))
}

fn receiver_parameter_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut parts = Vec::new();
    for child in children(node, ctx) {
        match child.kind() {
            "this" => parts.push(Doc::Text("this".to_owned())),
            _ => parts.push(print_node(child, ctx)?),
        }
    }
    Some(join_parts(parts))
}

/// modifiers：注解各自独占一行并按（长度, 字典序）排序，关键字保持原顺序。
fn modifiers_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut annotations = Vec::new();
    let mut keywords = Vec::new();
    for child in children(node, ctx) {
        if matches!(child.kind(), "marker_annotation" | "annotation") {
            annotations.push(child);
        } else {
            keywords.push(node_text(child, ctx));
        }
    }
    annotations.sort_by(|left, right| {
        annotation_sort_key(*left, ctx).cmp(&annotation_sort_key(*right, ctx))
    });
    let mut docs = Vec::new();
    for annotation in annotations {
        docs.push(annotation_doc(annotation, ctx)?);
        docs.push(Doc::Hardline);
    }
    if !keywords.is_empty() {
        docs.push(Doc::Text(keywords.join(" ")));
    }
    Some(Doc::Concat(docs))
}

fn annotation_sort_key(node: Node<'_>, ctx: &Printer<'_>) -> (usize, String) {
    let compact: String = node_text(node, ctx)
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    (compact.chars().count(), compact)
}

fn annotation_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = vec![Doc::Text("@".to_owned())];
    let mut pending_comma = false;
    for child in children(node, ctx) {
        match child.kind() {
            "@" => {}
            "(" | ")" => docs.push(Doc::Text(node_text(child, ctx))),
            "," => pending_comma = true,
            _ => {
                if pending_comma {
                    docs.push(Doc::Text(", ".to_owned()));
                    pending_comma = false;
                }
                docs.push(print_node(child, ctx)?);
            }
        }
    }
    Some(Doc::Concat(docs))
}

fn annotation_type_element_declaration_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    let mut pending_default = false;
    for child in children(node, ctx) {
        match child.kind() {
            "(" | ")" | ";" => docs.push(Doc::Text(node_text(child, ctx))),
            "default" => pending_default = true,
            _ => {
                if pending_default {
                    docs.push(Doc::Text(" default ".to_owned()));
                    pending_default = false;
                    docs.push(print_node(child, ctx)?);
                } else {
                    push_spaced(&mut docs, print_node(child, ctx)?);
                }
            }
        }
    }
    Some(Doc::Concat(docs))
}

/// modifiers 的行内版本：注解与关键字以空格连接，不换行（用于参数等场景）。
fn modifiers_doc_inline(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut parts = Vec::new();
    for child in children(node, ctx) {
        if matches!(child.kind(), "marker_annotation" | "annotation") {
            parts.push(annotation_doc(child, ctx)?);
        } else {
            parts.push(Doc::Text(node_text(child, ctx)));
        }
    }
    Some(join_parts(parts))
}

fn static_initializer_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = vec![Doc::Text("static ".to_owned())];
    for child in children(node, ctx) {
        match child.kind() {
            "static" => {}
            "block" => docs.push(brace_block("{", child, ctx, "}")?),
            _ => docs.push(print_node(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

fn catch_formal_parameter_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut parts = Vec::new();
    for child in children(node, ctx) {
        match child.kind() {
            "modifiers" => parts.push(modifiers_doc_inline(child, ctx)?),
            _ => parts.push(print_node(child, ctx)?),
        }
    }
    Some(join_parts(parts))
}

fn catch_type_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    for child in children(node, ctx) {
        match child.kind() {
            "|" => docs.push(Doc::Text(" | ".to_owned())),
            _ => docs.push(print_node(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

fn element_value_pair_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    for child in children(node, ctx) {
        match child.kind() {
            "=" => docs.push(Doc::Text(" = ".to_owned())),
            _ => docs.push(print_node(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

fn variable_declarator_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    let mut needs_space = false;
    for child in children(node, ctx) {
        match child.kind() {
            "[" | "]" => {
                docs.push(Doc::Text(node_text(child, ctx)));
                needs_space = false;
            }
            "=" => {
                docs.push(Doc::Text(" = ".to_owned()));
                needs_space = false;
            }
            _ => {
                if needs_space {
                    docs.push(Doc::Text(" ".to_owned()));
                }
                docs.push(print_node(child, ctx)?);
                needs_space = true;
            }
        }
    }
    Some(Doc::Concat(docs))
}

fn superclass_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = vec![Doc::Text("extends ".to_owned())];
    for child in children(node, ctx) {
        if child.kind() != "extends" {
            docs.push(print_node(child, ctx)?);
        }
    }
    Some(Doc::Concat(docs))
}

fn super_interfaces_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = vec![Doc::Text("implements ".to_owned())];
    for child in children(node, ctx) {
        if child.kind() != "implements" {
            docs.push(print_node(child, ctx)?);
        }
    }
    Some(Doc::Concat(docs))
}

fn extends_interfaces_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = vec![Doc::Text("extends ".to_owned())];
    for child in children(node, ctx) {
        if child.kind() != "extends" {
            docs.push(print_node(child, ctx)?);
        }
    }
    Some(Doc::Concat(docs))
}

fn permits_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = vec![Doc::Text("permits ".to_owned())];
    for child in children(node, ctx) {
        if child.kind() != "permits" {
            docs.push(print_node(child, ctx)?);
        }
    }
    Some(Doc::Concat(docs))
}

fn throws_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = vec![Doc::Text("throws ".to_owned())];
    let mut pending_comma = false;
    for child in children(node, ctx) {
        match child.kind() {
            "throws" => {}
            "," => pending_comma = true,
            _ => {
                if pending_comma {
                    docs.push(Doc::Text(", ".to_owned()));
                    pending_comma = false;
                }
                docs.push(print_node(child, ctx)?);
            }
        }
    }
    Some(Doc::Concat(docs))
}

fn type_list_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    let mut pending_comma = false;
    for child in children(node, ctx) {
        match child.kind() {
            "," => pending_comma = true,
            _ => {
                if pending_comma {
                    docs.push(Doc::Text(", ".to_owned()));
                    pending_comma = false;
                }
                docs.push(print_node(child, ctx)?);
            }
        }
    }
    Some(Doc::Concat(docs))
}

/// 用空格连接各部分；前一部分以换行结尾时不补空格。
pub(super) fn join_parts(parts: Vec<Doc>) -> Doc {
    let mut docs = Vec::new();
    for part in parts {
        if !docs.is_empty() && !ends_with_newline(docs.last().expect("non-empty")) {
            docs.push(Doc::Text(" ".to_owned()));
        }
        docs.push(part);
    }
    Doc::Concat(docs)
}

pub(super) fn ends_with_newline(doc: &Doc) -> bool {
    match doc {
        Doc::Hardline => true,
        Doc::Concat(docs) => docs.last().is_some_and(ends_with_newline),
        Doc::Text(text) => text.ends_with('\n'),
        _ => false,
    }
}
