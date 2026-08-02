//! 基于 tree-sitter CST 的格式化器（doc-model 布局）。
//!
//! 入口 [`print_source`]：解析源码 → 构建 Doc → 布局输出。
//! 任一节点无法处理时返回 `None`，由上层报告为不支持的语法。

mod comment;
mod decl;
mod expr;
mod layout;
mod print;
mod stmt;

use std::collections::{HashMap, HashSet};

use tree_sitter::{Node, Parser};

use crate::config::Config;

use layout::Doc;
use print::{children, print_node};

pub(super) struct Printer<'a> {
    pub source: &'a str,
    pub config: &'a Config,
    pub mixed_heads: HashSet<usize>,
    /// 子树内包含行注释的语句/字段声明节点 id：整句保留原文，避免破坏注释边界。
    pub line_comment_nodes: HashSet<usize>,
    /// 语句节点 id → 吸收行尾注释后的结束字节（含同一行的尾随注释）。
    pub line_comment_ends: HashMap<usize, usize>,
    /// 已被语句原文吸收的行注释节点 id（避免大括号块重复输出）。
    pub absorbed_comments: HashSet<usize>,
}

pub(super) fn print_source(source: &str, config: &Config) -> Option<String> {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_java::LANGUAGE.into())
        .ok()?;
    let tree = parser.parse(source.as_bytes(), None)?;
    let root = tree.root_node();
    if root.has_error() {
        return None;
    }
    let (line_comment_nodes, line_comment_ends, absorbed_comments) =
        line_comment_analysis(source, root);
    let ctx = Printer {
        source,
        config,
        mixed_heads: mixed_chain_heads(root),
        line_comment_nodes,
        line_comment_ends,
        absorbed_comments,
    };
    let doc = print_program(root, &ctx)?;
    let rendered = layout::layout(&doc, config.line_width, config.indent_size.max(1));
    Some(ensure_one_final_newline(&rendered))
}

/// 找出包含行注释的语句/字段声明节点，并吸收行尾尾随注释。
/// 行注释会“吃掉”行尾剩余内容，重排版可能改变代码语义，因此整句按原文输出。
fn line_comment_analysis(
    source: &str,
    root: Node<'_>,
) -> (HashSet<usize>, HashMap<usize, usize>, HashSet<usize>) {
    let mut comments = Vec::new();
    let mut candidates = Vec::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node.kind() == "line_comment" {
            comments.push(node);
            continue;
        }
        if (print::is_statement_kind(node.kind())
            || matches!(node.kind(), "field_declaration" | "enum_constant"))
            && !is_container_kind(node.kind())
        {
            candidates.push(node);
        }
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            stack.push(child);
        }
    }
    let mut nodes = HashSet::new();
    let mut ends = HashMap::new();
    let mut absorbed = HashSet::new();
    for comment in comments {
        let start = comment.start_byte();
        let end = comment.end_byte();
        // 优先选同一行内紧随其后的叶子语句（行尾尾随注释，由该语句原文吸收）；
        // 否则选“字节区间包含注释”的最小叶子语句。
        let best = candidates
            .iter()
            .filter(|candidate| {
                candidate.end_byte() <= start && same_line(source, candidate.end_byte(), start)
            })
            .min_by_key(|candidate| candidate.end_byte() - candidate.start_byte())
            .or_else(|| {
                candidates
                    .iter()
                    .filter(|candidate| {
                        candidate.start_byte() <= start && candidate.end_byte() >= end
                    })
                    .min_by_key(|candidate| candidate.end_byte() - candidate.start_byte())
            });
        if let Some(best) = best {
            nodes.insert(best.id());
            let absorb_end = absorb_trailing_comment(source, best.end_byte());
            if absorb_end > best.end_byte() {
                ends.insert(best.id(), absorb_end);
                absorbed.insert(comment.id());
            }
        }
    }
    (nodes, ends, absorbed)
}

/// 容器类语句：注释归属不应落在它们身上（块级注释由 brace_block 处理）。
fn is_container_kind(kind: &str) -> bool {
    matches!(
        kind,
        "block"
            | "if_statement"
            | "for_statement"
            | "enhanced_for_statement"
            | "while_statement"
            | "do_statement"
            | "switch_statement"
            | "switch_expression"
            | "switch_block"
            | "switch_block_statement_group"
            | "try_statement"
            | "try_with_resources_statement"
            | "synchronized_statement"
            | "labeled_statement"
    )
}

fn same_line(source: &str, byte: usize, other: usize) -> bool {
    let line = |mut position: usize| {
        position = position.min(source.len());
        source[..position]
            .bytes()
            .filter(|value| *value == b'\n')
            .count()
    };
    line(byte) == line(other)
}

fn absorb_trailing_comment(source: &str, from: usize) -> usize {
    let mut byte = from.min(source.len());
    loop {
        while byte < source.len()
            && source.as_bytes()[byte].is_ascii_whitespace()
            && source.as_bytes()[byte] != b'\n'
        {
            byte += 1;
        }
        if source[byte..].starts_with("//") {
            return source[byte..]
                .find('\n')
                .map_or(source.len(), |index| byte + index);
        }
        return byte;
    }
}

/// 定位第一个无法由 CST printer 处理的节点，用于错误报告。
pub(super) fn first_unhandled(source: &str) -> (usize, usize, String) {
    let mut parser = Parser::new();
    if parser
        .set_language(&tree_sitter_java::LANGUAGE.into())
        .is_err()
    {
        return (1, 1, "unknown".to_owned());
    }
    let Some(tree) = parser.parse(source.as_bytes(), None) else {
        return (1, 1, "unknown".to_owned());
    };
    let root = tree.root_node();
    let mut node = root;
    let mut cursor = root.walk();
    for child in root.named_children(&mut cursor) {
        if let Some(found) = walk_unhandled(child) {
            node = found;
            break;
        }
    }
    let byte = node.start_byte().min(source.len());
    let line = source[..byte]
        .bytes()
        .filter(|value| *value == b'\n')
        .count()
        + 1;
    let line_start = source[..byte].rfind('\n').map_or(0, |index| index + 1);
    let column = source[line_start..byte].chars().count() + 1;
    (line, column, node.kind().to_owned())
}

fn walk_unhandled(node: Node<'_>) -> Option<Node<'_>> {
    if !is_handled_kind(node.kind()) {
        return Some(node);
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        if let Some(found) = walk_unhandled(child) {
            return Some(found);
        }
    }
    None
}

fn is_handled_kind(kind: &str) -> bool {
    matches!(kind, "line_comment" | "block_comment")
        || print::is_expression_kind(kind)
        || print::is_statement_kind(kind)
        || print::is_declaration_kind(kind)
        || matches!(
            kind,
            "enum_body"
                | "record_body"
                | "type_bound"
                | "dimensions_expr"
                | "resource_specification"
                | "resource"
        )
}

fn print_program(root: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let nodes = children(root, ctx);
    let mut docs = Vec::new();
    let mut prev_end: Option<usize> = None;
    for node in nodes {
        let doc = print_node(node, ctx)?;
        if let Some(end) = prev_end {
            if comment::has_blank_line(ctx.source, end, node.start_byte()) {
                docs.push(Doc::Hardline);
            }
            docs.push(Doc::Hardline);
        }
        docs.push(doc);
        prev_end = Some(node.end_byte());
    }
    Some(Doc::Concat(docs))
}

fn ensure_one_final_newline(source: &str) -> String {
    let trimmed = source.trim_end_matches('\n');
    format!("{trimmed}\n")
}

/// 顶层二元/三元表达式中含 ≥2 个链式操作数时，这些链不参与链式排版（保持紧凑）。
fn mixed_chain_heads(root: Node<'_>) -> HashSet<usize> {
    let mut heads = HashSet::new();
    walk(root, &mut |node| {
        if !matches!(node.kind(), "binary_expression" | "ternary_expression")
            || node.parent().is_some_and(|parent| {
                matches!(parent.kind(), "binary_expression" | "ternary_expression")
            })
        {
            return;
        }
        let mut operands = Vec::new();
        collect_chain_operands(node, &mut operands);
        if operands.len() >= 2 {
            for operand in operands {
                heads.insert(operand.id());
            }
        }
    });
    heads
}

fn collect_chain_operands<'a>(node: Node<'a>, operands: &mut Vec<Node<'a>>) {
    match node.kind() {
        "binary_expression" => {
            for child in named_children_of(node) {
                if child.kind() == "binary_expression" {
                    collect_chain_operands(child, operands);
                } else if chain_call_count(child) >= 2 {
                    operands.push(child);
                }
            }
        }
        "ternary_expression" => {
            for child in named_children_of(node) {
                if chain_call_count(child) >= 2 {
                    operands.push(child);
                }
            }
        }
        _ if chain_call_count(node) >= 2 => operands.push(node),
        _ => {}
    }
}

fn chain_call_count(node: Node<'_>) -> usize {
    if node.kind() != "method_invocation" {
        return 0;
    }
    let object = node.child_by_field_name("object");
    object.map_or(0, chain_call_count) + usize::from(object.is_some())
}

fn named_children_of<'a>(node: Node<'a>) -> Vec<Node<'a>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).collect()
}

fn walk<'a>(node: Node<'a>, callback: &mut impl FnMut(Node<'a>)) {
    callback(node);
    let mut cursor = node.walk();
    let mut children = node.named_children(&mut cursor);
    while let Some(child) = children.next() {
        walk(child, callback);
    }
}
