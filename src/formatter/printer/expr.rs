//! 表达式、类型、链式调用与参数列表。

use tree_sitter::Node;

use super::Printer;
use super::comment::comment_doc;
use super::decl::join_parts;
use super::layout::{ChainDoc, ChainLink, Doc, flat_width, has_forced_break};
use super::print::{brace_block, node_text, push_spaced};
use crate::util::named_children;

pub(super) fn print_expr(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    match node.kind() {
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
        | "super" => Some(Doc::Text(node_text(node, ctx))),

        "scoped_identifier" => scoped_identifier_doc(node, ctx),
        "field_access" => field_access_doc(node, ctx),
        "method_invocation" => method_invocation_doc(node, ctx),
        "object_creation_expression" => object_creation_doc(node, ctx),
        "argument_list" => argument_list_doc(node, ctx, 2),
        "array_creation_expression" => array_creation_doc(node, ctx),
        "array_access" => array_access_doc(node, ctx),
        "array_initializer" => array_initializer_doc(node, ctx),
        "cast_expression" => cast_doc(node, ctx),
        "binary_expression" => binary_doc(node, ctx),
        "unary_expression" => unary_doc(node, ctx),
        "update_expression" => update_doc(node, ctx),
        "ternary_expression" => ternary_doc(node, ctx),
        "assignment_expression" => assignment_doc(node, ctx),
        "parenthesized_expression" => parenthesized_doc(node, ctx),
        "lambda_expression" => lambda_doc(node, ctx),
        "method_reference" => method_reference_doc(node, ctx),
        "instanceof_expression" => instanceof_doc(node, ctx),
        "switch_expression" => super::stmt::switch_doc(node, ctx),
        "class_literal" => class_literal_doc(node, ctx),

        // 类型
        "type_identifier"
        | "integral_type"
        | "floating_point_type"
        | "boolean_type"
        | "void_type"
        | "inferred_type" => Some(Doc::Text(node_text(node, ctx))),
        "generic_type" => generic_type_doc(node, ctx),
        "type_arguments" => Some(type_arguments_doc(node, ctx)),
        "type_parameters" => Some(type_parameters_doc(node, ctx)),
        "type_parameter" => Some(type_parameter_doc(node, ctx)),
        "wildcard" => wildcard_doc(node, ctx),
        "array_type" => array_type_doc(node, ctx),
        "dimensions" => Some(dimensions_doc(node, ctx)),
        "scoped_type_identifier" => scoped_identifier_doc(node, ctx),

        "line_comment" | "block_comment" => Some(comment_doc(node.kind(), &node_text(node, ctx))),

        _ => None,
    }
}

fn scoped_identifier_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let parts = named_children(node)
        .into_iter()
        .map(|child| print_expr(child, ctx))
        .collect::<Option<Vec<_>>>()?;
    let mut docs = Vec::new();
    for (index, part) in parts.into_iter().enumerate() {
        if index > 0 {
            docs.push(Doc::Text(".".to_owned()));
        }
        docs.push(part);
    }
    Some(Doc::Concat(docs))
}

fn field_access_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let object = node.child_by_field_name("object")?;
    let field = node.child_by_field_name("field")?;
    Some(Doc::Concat(vec![
        print_expr(object, ctx)?,
        Doc::Dot {
            name: node_text(field, ctx),
            rest: Box::new(Doc::Nil),
        },
    ]))
}

fn method_invocation_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    if let Some((head, links, compact)) = chain_from_node(node, ctx) {
        return Some(Doc::Chain(Box::new(ChainDoc {
            head: Box::new(head),
            links,
            compact,
            mixed: ctx.mixed_heads.contains(&node.id()),
        })));
    }
    plain_invocation_doc(node, ctx)
}

fn plain_invocation_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let name = node.child_by_field_name("name")?;
    let name_text = node_text(name, ctx);
    let mut args: Option<Doc> = None;
    let mut type_args: Option<Doc> = None;
    let mut has_arg_list = false;
    for child in children(node, ctx) {
        match child.kind() {
            "argument_list" => {
                has_arg_list = true;
                args = argument_list_doc(child, ctx, 2);
            }
            "type_arguments" => type_args = Some(type_arguments_doc(child, ctx)),
            _ => {}
        }
    }
    // 参数列表存在但无法打印时必须向上报错（Unsupported），
    // 绝不能静默替换为空 `()` 导致参数内容丢失。
    let args = match (has_arg_list, args) {
        (true, Some(doc)) => doc,
        (true, None) => return None,
        (false, _) => empty_args_doc(ctx),
    };
    let mut parts = Vec::new();
    if let Some(object) = node.child_by_field_name("object") {
        parts.push(print_expr(object, ctx)?);
        if let Some(type_args) = type_args {
            parts.push(Doc::Text(".".to_owned()));
            parts.push(type_args);
            parts.push(Doc::Text(name_text));
            parts.push(args);
        } else {
            parts.push(Doc::Dot {
                name: name_text,
                rest: Box::new(args),
            });
        }
    } else {
        parts.push(Doc::Text(name_text));
        parts.push(args);
    }
    Some(Doc::Concat(parts))
}

fn empty_args_doc(_ctx: &Printer<'_>) -> Doc {
    Doc::Text("()".to_owned())
}

fn object_creation_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = vec![Doc::Text("new ".to_owned())];
    for child in children(node, ctx) {
        match child.kind() {
            "new" => {}
            "class_body" => push_spaced(&mut docs, brace_block("{", child, ctx, "}")?),
            "argument_list" => docs.push(argument_list_doc(child, ctx, 2)?),
            _ => docs.push(print_expr(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

fn array_creation_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = vec![Doc::Text("new ".to_owned())];
    for child in children(node, ctx) {
        match child.kind() {
            "new" => {}
            "dimensions_expr" => {
                let mut inner = Vec::new();
                for part in children(child, ctx) {
                    match part.kind() {
                        "[" | "]" => inner.push(Doc::Text(node_text(part, ctx))),
                        _ => inner.push(print_expr(part, ctx)?),
                    }
                }
                docs.push(Doc::Concat(inner));
            }
            "array_initializer" => docs.push(array_initializer_doc(child, ctx)?),
            _ => docs.push(print_expr(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

fn array_access_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    for child in children(node, ctx) {
        match child.kind() {
            "[" | "]" => docs.push(Doc::Text(node_text(child, ctx))),
            _ => docs.push(print_expr(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

pub(super) fn array_initializer_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let items = named_children(node)
        .into_iter()
        // 注解数组元素可能是 annotation 等声明类节点，统一走 print_node。
        .map(|child| super::print::print_node(child, ctx))
        .collect::<Option<Vec<_>>>()?;
    let mut joined = Vec::new();
    for (index, item) in items.into_iter().enumerate() {
        if index > 0 {
            joined.push(Doc::Text(",".to_owned()));
            joined.push(Doc::Line);
        }
        joined.push(item);
    }
    Some(if joined.is_empty() {
        Doc::Concat(vec![
            Doc::Text("{".to_owned()),
            Doc::Softline,
            Doc::Text("}".to_owned()),
        ])
    } else {
        Doc::Group {
            doc: Box::new(Doc::Concat(vec![
                Doc::Text("{".to_owned()),
                Doc::Indent(Box::new(Doc::Concat(vec![
                    Doc::Softline,
                    Doc::Concat(joined),
                ]))),
                Doc::Softline,
                Doc::Text("}".to_owned()),
            ])),
            force_break: false,
        }
    })
}

fn cast_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    let mut after_close = false;
    for child in children(node, ctx) {
        match child.kind() {
            "(" | ")" => {
                docs.push(Doc::Text(node_text(child, ctx)));
                after_close = child.kind() == ")";
            }
            _ => {
                if after_close {
                    docs.push(Doc::Text(" ".to_owned()));
                    after_close = false;
                }
                docs.push(print_expr(child, ctx)?);
            }
        }
    }
    Some(Doc::Concat(docs))
}

fn binary_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let kids = children(node, ctx);
    if kids
        .iter()
        .any(|child| matches!(child.kind(), "line_comment" | "block_comment"))
    {
        return binary_doc_plain(node, ctx);
    }
    let mut exprs = Vec::new();
    let mut ops = Vec::new();
    for child in kids {
        if is_binary_operator(child.kind()) {
            ops.push(node_text(child, ctx));
        } else {
            exprs.push(print_expr(child, ctx)?);
        }
    }
    if exprs.len() == 2 && ops.len() == 1 {
        let mut exprs = exprs.into_iter();
        return Some(Doc::BinaryOp {
            left: Box::new(exprs.next().unwrap()),
            op: ops.remove(0),
            right: Box::new(exprs.next().unwrap()),
        });
    }
    binary_doc_plain(node, ctx)
}

fn binary_doc_plain(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    for child in children(node, ctx) {
        if matches!(child.kind(), "line_comment" | "block_comment") {
            // BlockComment 布局时自带前导空格，无需再补。
            docs.push(comment_doc(child.kind(), &node_text(child, ctx)));
            docs.push(Doc::Text(" ".to_owned()));
        } else if is_binary_operator(child.kind()) {
            docs.push(Doc::Text(format!(" {} ", node_text(child, ctx))));
        } else {
            docs.push(print_expr(child, ctx)?);
        }
    }
    Some(Doc::Concat(docs))
}

fn is_binary_operator(kind: &str) -> bool {
    matches!(
        kind,
        "&&" | "||"
            | "=="
            | "!="
            | "<"
            | ">"
            | "<="
            | ">="
            | "<<"
            | ">>"
            | ">>>"
            | "+"
            | "-"
            | "*"
            | "/"
            | "%"
            | "&"
            | "|"
            | "^"
            | "instanceof"
    )
}

fn unary_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    for child in children(node, ctx) {
        match child.kind() {
            "!" | "~" | "-" | "+" => docs.push(Doc::Text(node_text(child, ctx))),
            _ => docs.push(print_expr(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

fn update_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    for child in children(node, ctx) {
        match child.kind() {
            "++" | "--" => docs.push(Doc::Text(node_text(child, ctx))),
            _ => docs.push(print_expr(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

fn ternary_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut exprs = Vec::new();
    let mut ops = Vec::new();
    for child in children(node, ctx) {
        match child.kind() {
            "?" => ops.push("?"),
            ":" => ops.push(":"),
            _ => exprs.push(print_expr(child, ctx)?),
        }
    }
    if exprs.len() == 3 && ops.len() == 2 {
        let mut exprs = exprs.into_iter();
        return Some(Doc::TernaryOp {
            condition: Box::new(exprs.next().unwrap()),
            then: Box::new(exprs.next().unwrap()),
            else_: Box::new(exprs.next().unwrap()),
        });
    }
    let mut docs = Vec::new();
    for (index, part) in exprs.into_iter().enumerate() {
        if index > 0 {
            docs.push(Doc::Text(format!(" {} ", ops[index - 1])));
        }
        docs.push(part);
    }
    Some(Doc::Concat(docs))
}

fn assignment_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    for child in children(node, ctx) {
        if matches!(
            child.kind(),
            "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" | "<<=" | ">>=" | ">>>="
        ) {
            docs.push(Doc::Text(format!(" {} ", node_text(child, ctx))));
        } else {
            docs.push(print_expr(child, ctx)?);
        }
    }
    Some(Doc::Concat(docs))
}

fn parenthesized_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    for child in children(node, ctx) {
        match child.kind() {
            "(" | ")" => docs.push(Doc::Text(node_text(child, ctx))),
            _ => docs.push(print_expr(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

fn lambda_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    for child in children(node, ctx) {
        match child.kind() {
            "->" => docs.push(Doc::Text(" -> ".to_owned())),
            "inferred_parameters" => docs.push(inferred_parameters_doc(child, ctx)?),
            _ => docs.push(super::print::print_node(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

/// 无类型标注的 lambda 参数列表，如 `(a, b) -> ...`。
fn inferred_parameters_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let parts = named_children(node)
        .into_iter()
        .map(|child| print_expr(child, ctx))
        .collect::<Option<Vec<_>>>()?;
    let mut docs = vec![Doc::Text("(".to_owned())];
    for (index, part) in parts.into_iter().enumerate() {
        if index > 0 {
            docs.push(Doc::Text(", ".to_owned()));
        }
        docs.push(part);
    }
    docs.push(Doc::Text(")".to_owned()));
    Some(Doc::Concat(docs))
}

fn method_reference_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    for child in children(node, ctx) {
        match child.kind() {
            "::" => docs.push(Doc::Text("::".to_owned())),
            "type_arguments" => docs.push(type_arguments_doc(child, ctx)),
            // 构造器引用 `Foo::new`：`new` 是匿名关键字节点，print_expr 不认识。
            "new" => docs.push(Doc::Text("new".to_owned())),
            _ => docs.push(print_expr(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

fn instanceof_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let kids = children(node, ctx);
    if kids
        .iter()
        .any(|child| matches!(child.kind(), "line_comment" | "block_comment"))
    {
        return instanceof_doc_plain(node, ctx);
    }
    let mut left: Option<Doc> = None;
    let mut after_keyword = false;
    let mut pattern = Vec::new();
    for child in kids {
        match child.kind() {
            "instanceof" => after_keyword = true,
            _ if after_keyword => pattern.push(print_expr(child, ctx)?),
            _ => left = Some(print_expr(child, ctx)?),
        }
    }
    if let (Some(left), false) = (left, pattern.is_empty()) {
        return Some(Doc::BinaryOp {
            left: Box::new(left),
            op: "instanceof".to_owned(),
            right: Box::new(join_parts(pattern)),
        });
    }
    instanceof_doc_plain(node, ctx)
}

fn instanceof_doc_plain(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    let mut after_keyword = false;
    let mut pattern = Vec::new();
    for child in children(node, ctx) {
        match child.kind() {
            "instanceof" => {
                docs.push(Doc::Text(" instanceof ".to_owned()));
                after_keyword = true;
            }
            _ if after_keyword => pattern.push(print_expr(child, ctx)?),
            _ => docs.push(print_expr(child, ctx)?),
        }
    }
    if !pattern.is_empty() {
        docs.push(join_parts(pattern));
    }
    Some(Doc::Concat(docs))
}

fn class_literal_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    for child in children(node, ctx) {
        match child.kind() {
            "class" => docs.push(Doc::Text(".class".to_owned())),
            "." => {}
            _ => docs.push(print_expr(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

// ---- 链式调用 ----

/// 链式调用收集：自最外层调用沿 object 链向下，收集“直接 `.name(`” 点。
/// 直接点要求 `.` 之后紧跟方法名（`.<T>name(` 不算）。
/// 返回 (接收者/首调用 doc, 链点, 是否调用数 ≤ 2 的紧凑链)。
fn chain_from_node(node: Node<'_>, ctx: &Printer<'_>) -> Option<(Doc, Vec<ChainLink>, bool)> {
    let mut cursor = node;
    // 先沿 object 链收集“直接 `.name(`” 链点对应的调用节点与方法名；调用数只有在
    // 收集完成后才确定（决定是否紧凑排版）。
    let mut dots: Vec<(Node<'_>, String)> = Vec::new();
    // head_is_call：head 本身是完整调用（如 `Wrappers.<T>lambdaQuery()` / `foo()`）时为 true；
    // 仅接收者（如 `receiver`）时为 false。
    let (head, head_is_call) = loop {
        if let Some(name) = direct_dot(cursor, ctx) {
            dots.push((cursor, name));
        }
        // 泛型方法调用 `.<T>name(` 不算直接链点，但调用本身必须保留：
        // 将整个调用（含接收者与类型参数）并入 head，避免调用被丢弃。
        if has_type_arguments(cursor) {
            break (plain_invocation_doc(cursor, ctx)?, true);
        }
        match cursor.child_by_field_name("object") {
            Some(object) if object.kind() == "method_invocation" => cursor = object,
            Some(object) => break (print_expr(object, ctx)?, false),
            None => break (plain_invocation_doc(cursor, ctx)?, true),
        }
    };
    dots.reverse();
    // 进入链式排版的最低链点数：head 是完整调用时链点数 ≥ 1（调用数 ≥ 2），
    // 仅接收者时链点数 ≥ 2（调用数 ≥ 2）。
    let min_links = if head_is_call { 1 } else { 2 };
    if dots.len() < min_links {
        return None;
    }
    let compact = dots.len() == min_links;
    let mut links = Vec::with_capacity(dots.len());
    for (link_node, name) in dots.into_iter() {
        let mut rest = Vec::new();
        for child in children(link_node, ctx) {
            match child.kind() {
                "type_arguments" => rest.push(type_arguments_doc(child, ctx)),
                "argument_list" => rest.push(argument_list_doc_chain(child, ctx, 2)?),
                _ => {}
            }
        }
        links.push(ChainLink {
            name,
            rest: Box::new(Doc::Concat(rest)),
        });
    }
    Some((head, links, compact))
}

fn has_type_arguments(node: Node<'_>) -> bool {
    node.child_by_field_name("type_arguments").is_some()
}

fn direct_dot(node: Node<'_>, ctx: &Printer<'_>) -> Option<String> {
    let object = node.child_by_field_name("object")?;
    let name = node.child_by_field_name("name")?;
    let mut byte = object.end_byte();
    while byte < ctx.source.len() {
        let ch = ctx.source[byte..].chars().next()?;
        if !ch.is_whitespace() {
            break;
        }
        byte += ch.len_utf8();
    }
    if ctx.source.as_bytes().get(byte) != Some(&b'.') {
        return None;
    }
    if name.start_byte() != byte + 1 {
        return None;
    }
    Some(node_text(name, ctx))
}

// ---- 参数列表 / 类型 ----

/// 参数列表（调用或声明）。levels 表示参数相对基准列的额外缩进层级（调用 = 2，方法声明 = 1）。
pub(super) fn argument_list_doc(node: Node<'_>, ctx: &Printer<'_>, levels: usize) -> Option<Doc> {
    let items = named_children(node)
        .into_iter()
        .map(|child| super::print::print_node(child, ctx))
        .collect::<Option<Vec<_>>>()?;
    Some(parens_group(items, ctx, levels))
}

/// 链式调用参数列表：多参数与普通调用一致（放不下时展开，`）` 对齐链点列）；
/// 空参数列表恒为 `()`；单参数与多参数一致，放不下时展开参数列表。
pub(super) fn argument_list_doc_chain(
    node: Node<'_>,
    ctx: &Printer<'_>,
    levels: usize,
) -> Option<Doc> {
    let items = named_children(node)
        .into_iter()
        .map(|child| super::print::print_node(child, ctx))
        .collect::<Option<Vec<_>>>()?;
    if items.is_empty() {
        return Some(Doc::Concat(vec![
            Doc::Text("(".to_owned()),
            Doc::Text(")".to_owned()),
        ]));
    }
    Some(parens_group(items, ctx, levels))
}

pub(super) fn parens_group(items: Vec<Doc>, ctx: &Printer<'_>, levels: usize) -> Doc {
    parens_group_inner(items, ctx, levels)
}

/// 方法/构造器声明参数：chain_argument_line_width 超限或整行放不下时展开；
/// 展开后每个参数内部按需堆叠（注解单独一行、变量声明换行）。
pub(super) fn parens_group_declaration(items: Vec<Doc>, ctx: &Printer<'_>, levels: usize) -> Doc {
    parens_group_inner(items, ctx, levels)
}

fn parens_group_inner(items: Vec<Doc>, ctx: &Printer<'_>, levels: usize) -> Doc {
    // 空参数列表恒为 `()`，绝不展开（即使行超宽也保持不变）。
    if items.is_empty() {
        return Doc::Text("()".to_owned());
    }
    let args_doc = {
        let mut docs = Vec::new();
        for (index, item) in items.iter().enumerate() {
            if index > 0 {
                docs.push(Doc::Text(",".to_owned()));
                docs.push(Doc::Line);
            }
            docs.push(item.clone());
        }
        Doc::Concat(docs)
    };
    let args_flat = flat_width(&args_doc);
    let force_break = args_flat > ctx.config.chain_argument_line_width;
    // 声明参数内部存在强制堆叠的注解组时，参数列表也必须展开。
    let nested_forced_break = has_forced_break(&args_doc);
    let mut indented: Doc = Doc::Concat(vec![Doc::Softline, args_doc]);
    for _ in 0..levels {
        indented = Doc::Indent(Box::new(indented));
    }
    let body = Doc::Concat(vec![
        Doc::Text("(".to_owned()),
        indented,
        Doc::Softline,
        Doc::Text(")".to_owned()),
    ]);
    Doc::Group {
        doc: Box::new(body),
        force_break: force_break || nested_forced_break,
    }
}

fn generic_type_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    for child in children(node, ctx) {
        docs.push(print_expr(child, ctx)?);
    }
    Some(Doc::Concat(docs))
}

pub(super) fn type_arguments_doc(node: Node<'_>, ctx: &Printer<'_>) -> Doc {
    let mut docs = Vec::new();
    let mut pending_comma = false;
    for child in children(node, ctx) {
        match child.kind() {
            "<" => {
                docs.push(Doc::Text("<".to_owned()));
                pending_comma = false;
            }
            "," => pending_comma = true,
            ">" | ">>" | ">>>" => docs.push(Doc::Text(node_text(child, ctx))),
            _ => {
                if pending_comma {
                    docs.push(Doc::Text(", ".to_owned()));
                    pending_comma = false;
                }
                docs.push(
                    print_expr(child, ctx).unwrap_or_else(|| Doc::Text(node_text(child, ctx))),
                );
            }
        }
    }
    Doc::Concat(docs)
}

fn type_parameters_doc(node: Node<'_>, ctx: &Printer<'_>) -> Doc {
    let mut docs = Vec::new();
    let mut pending_comma = false;
    for child in children(node, ctx) {
        match child.kind() {
            "<" => {
                docs.push(Doc::Text("<".to_owned()));
                pending_comma = false;
            }
            "," => pending_comma = true,
            ">" | ">>" | ">>>" => docs.push(Doc::Text(node_text(child, ctx))),
            _ => {
                if pending_comma {
                    docs.push(Doc::Text(", ".to_owned()));
                    pending_comma = false;
                }
                docs.push(type_parameter_doc(child, ctx));
            }
        }
    }
    Doc::Concat(docs)
}

fn type_parameter_doc(node: Node<'_>, ctx: &Printer<'_>) -> Doc {
    let mut docs = Vec::new();
    for child in children(node, ctx) {
        match child.kind() {
            "type_bound" => {
                docs.push(Doc::Text(" ".to_owned()));
                docs.push(Doc::Text(node_text(child, ctx)));
            }
            _ => docs.push(Doc::Text(node_text(child, ctx))),
        }
    }
    Doc::Concat(docs)
}

fn wildcard_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    for child in children(node, ctx) {
        match child.kind() {
            "extends" | "super" => docs.push(Doc::Text(format!(" {} ", node_text(child, ctx)))),
            _ => docs.push(print_expr(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

fn array_type_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    for child in children(node, ctx) {
        docs.push(print_expr(child, ctx)?);
    }
    Some(Doc::Concat(docs))
}

fn dimensions_doc(node: Node<'_>, ctx: &Printer<'_>) -> Doc {
    let mut text = String::new();
    for child in children(node, ctx) {
        text.push_str(&node_text(child, ctx));
    }
    Doc::Text(text)
}

fn children<'a>(node: Node<'a>, _ctx: &Printer<'_>) -> Vec<Node<'a>> {
    let mut cursor = node.walk();
    node.children(&mut cursor).collect()
}
