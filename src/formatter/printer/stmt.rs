//! 语句。

use tree_sitter::Node;

use super::Printer;
use super::decl::join_parts;
use super::layout::{Doc, is_single_operation_binary};
use super::print::{brace_block, children, node_text, print_node, push_spaced};

pub(super) fn print_stmt(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    match node.kind() {
        "expression_statement" => expression_statement_doc(node, ctx),
        "local_variable_declaration" => local_variable_doc(node, ctx),
        "if_statement" => if_doc(node, ctx),
        "for_statement" => for_doc(node, ctx),
        "enhanced_for_statement" => enhanced_for_doc(node, ctx),
        "while_statement" => while_doc(node, ctx),
        "do_statement" => do_doc(node, ctx),
        "switch_statement" | "switch_expression" => switch_doc(node, ctx),
        "switch_block" => brace_block("{", node, ctx, "}"),
        "switch_block_statement_group" => switch_group_doc(node, ctx),
        "switch_rule" => switch_rule_doc(node, ctx),
        "switch_label" => switch_label_doc(node, ctx),
        "try_statement" => try_doc(node, ctx),
        "try_with_resources_statement" => try_with_resources_doc(node, ctx),
        "catch_clause" => catch_clause_doc(node, ctx),
        "finally_clause" => finally_clause_doc(node, ctx),
        "throw_statement" => keyword_expr_doc(node, ctx, "throw"),
        "yield_statement" => keyword_expr_doc(node, ctx, "yield"),
        "return_statement" => return_doc(node, ctx),
        "explicit_constructor_invocation" => explicit_constructor_invocation_doc(node, ctx),
        "break_statement" => keyword_label_doc(node, ctx, "break"),
        "continue_statement" => keyword_label_doc(node, ctx, "continue"),
        "empty_statement" => Some(Doc::Text(";".to_owned())),
        "labeled_statement" => labeled_doc(node, ctx),
        "assert_statement" => assert_doc(node, ctx),
        "synchronized_statement" => synchronized_doc(node, ctx),
        "block" => brace_block("{", node, ctx, "}"),
        "for_update" => for_update_doc(node, ctx),
        _ => None,
    }
}

fn expression_statement_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    for child in children(node, ctx) {
        match child.kind() {
            ";" => docs.push(Doc::Text(";".to_owned())),
            _ => docs.push(print_node(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

fn local_variable_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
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
                    push_spaced(&mut docs, part);
                }
                first = false;
            }
        }
    }
    Some(Doc::Concat(docs))
}

fn if_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = vec![Doc::Text("if ".to_owned())];
    for child in children(node, ctx) {
        match child.kind() {
            "if" => {}
            "else" => docs.push(Doc::Text(" else ".to_owned())),
            "parenthesized_expression" => docs.push(if_condition_doc(child, ctx)?),
            _ => push_spaced(&mut docs, print_node(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

/// if 条件：复合二元条件超宽时 `(` 后换行、条件置于 `()` 之内，`)` 换行与语句对齐
/// （与 `}`/`i` 同列）；单一运算或非二元条件保持 `(cond)` 原样不拆行
/// （例如 `if (matched == null)`）。
fn if_condition_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut cond: Option<Doc> = None;
    for child in children(node, ctx) {
        if matches!(child.kind(), "(" | ")") {
            continue;
        }
        cond = Some(print_node(child, ctx)?);
    }
    let cond = cond?;
    if matches!(&cond, Doc::BinaryOp { .. }) && !is_single_operation_binary(&cond) {
        return Some(Doc::IfCondition {
            cond: Box::new(cond),
        });
    }
    Some(Doc::Concat(vec![
        Doc::Text("(".to_owned()),
        cond,
        Doc::Text(")".to_owned()),
    ]))
}

fn for_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = vec![Doc::Text("for (".to_owned())];
    let mut pending_comma = false;
    let mut init_done = false;
    for child in children(node, ctx) {
        match child.kind() {
            "for" => {}
            "(" => {}
            ")" => docs.push(Doc::Text(") ".to_owned())),
            ";" => docs.push(Doc::Text("; ".to_owned())),
            "," => pending_comma = true,
            _ => {
                if pending_comma {
                    docs.push(Doc::Text(", ".to_owned()));
                    pending_comma = false;
                }
                docs.push(print_node(child, ctx)?);
                // for 初始化子句（local_variable_declaration / expression_statement）
                // 自带 `;`，需在其后补空格再连接条件。
                if !init_done
                    && matches!(
                        child.kind(),
                        "local_variable_declaration" | "expression_statement"
                    )
                {
                    docs.push(Doc::Text(" ".to_owned()));
                }
                init_done = true;
            }
        }
    }
    Some(Doc::Concat(docs))
}

fn enhanced_for_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = vec![Doc::Text("for (".to_owned())];
    let mut declaration = Vec::new();
    let mut in_declaration = true;
    for child in children(node, ctx) {
        match child.kind() {
            "for" | "(" => {}
            ":" => {
                if !declaration.is_empty() {
                    docs.push(join_parts(std::mem::take(&mut declaration)));
                }
                docs.push(Doc::Text(" : ".to_owned()));
                in_declaration = false;
            }
            ")" => docs.push(Doc::Text(") ".to_owned())),
            _ if in_declaration => declaration.push(print_node(child, ctx)?),
            _ => docs.push(print_node(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

fn while_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = vec![Doc::Text("while ".to_owned())];
    for child in children(node, ctx) {
        match child.kind() {
            "while" => {}
            _ => push_spaced(&mut docs, print_node(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

fn do_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = vec![Doc::Text("do ".to_owned())];
    for child in children(node, ctx) {
        match child.kind() {
            "do" => {}
            "while" => docs.push(Doc::Text(" while ".to_owned())),
            ";" => docs.push(Doc::Text(";".to_owned())),
            _ => docs.push(print_node(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

pub(super) fn switch_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = vec![Doc::Text("switch ".to_owned())];
    for child in children(node, ctx) {
        match child.kind() {
            "switch" => {}
            _ => push_spaced(&mut docs, print_node(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

fn switch_group_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let all = children(node, ctx);
    let mut docs = Vec::new();
    let mut statements = Vec::new();
    for child in all {
        match child.kind() {
            "switch_label" => docs.push(switch_label_doc(child, ctx)?),
            ":" => docs.push(Doc::Text(":".to_owned())),
            _ => statements.push(print_node(child, ctx)?),
        }
    }
    if !statements.is_empty() {
        let mut inner = vec![Doc::Hardline];
        for (index, statement) in statements.into_iter().enumerate() {
            if index > 0 {
                inner.push(Doc::Hardline);
            }
            inner.push(statement);
        }
        docs.push(Doc::Indent(Box::new(Doc::Concat(inner))));
    }
    Some(Doc::Concat(docs))
}

fn switch_rule_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    for child in children(node, ctx) {
        match child.kind() {
            "switch_label" => docs.push(switch_label_doc(child, ctx)?),
            "->" => docs.push(Doc::Text(" -> ".to_owned())),
            _ => docs.push(print_node(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

fn switch_label_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    let mut pending_comma = false;
    for child in children(node, ctx) {
        match child.kind() {
            "case" => docs.push(Doc::Text("case ".to_owned())),
            "default" => docs.push(Doc::Text("default".to_owned())),
            "," => pending_comma = true,
            ":" | "->" => {}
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

fn try_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = vec![Doc::Text("try ".to_owned())];
    for child in children(node, ctx) {
        match child.kind() {
            "try" => {}
            _ => push_spaced(&mut docs, print_node(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

fn try_with_resources_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = vec![Doc::Text("try (".to_owned())];
    let mut pending_semicolon = false;
    for child in children(node, ctx) {
        match child.kind() {
            "try" | "(" => {}
            ")" => docs.push(Doc::Text(") ".to_owned())),
            ";" => pending_semicolon = true,
            "block" | "catch_clause" | "finally_clause" => {
                push_spaced(&mut docs, print_node(child, ctx)?);
            }
            "resource_specification" => {
                for inner in children(child, ctx) {
                    match inner.kind() {
                        "(" => {}
                        ")" => docs.push(Doc::Text(") ".to_owned())),
                        ";" => pending_semicolon = true,
                        _ => {
                            if pending_semicolon {
                                docs.push(Doc::Text("; ".to_owned()));
                                pending_semicolon = false;
                            }
                            docs.push(resource_doc(inner, ctx)?);
                        }
                    }
                }
            }
            _ => {
                if pending_semicolon {
                    docs.push(Doc::Text("; ".to_owned()));
                    pending_semicolon = false;
                }
                docs.push(print_node(child, ctx)?);
            }
        }
    }
    Some(Doc::Concat(docs))
}

fn resource_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    let mut pending_equals = false;
    for child in children(node, ctx) {
        match child.kind() {
            "=" => pending_equals = true,
            _ => {
                if pending_equals {
                    docs.push(Doc::Text(" = ".to_owned()));
                    pending_equals = false;
                }
                push_spaced(&mut docs, print_node(child, ctx)?);
            }
        }
    }
    Some(Doc::Concat(docs))
}

fn catch_clause_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = vec![Doc::Text("catch ".to_owned())];
    let mut after_open_paren = false;
    for child in children(node, ctx) {
        match child.kind() {
            "catch" => {}
            "(" => {
                docs.push(Doc::Text("(".to_owned()));
                after_open_paren = true;
            }
            ")" => {
                docs.push(Doc::Text(")".to_owned()));
                after_open_paren = false;
            }
            _ => {
                if after_open_paren {
                    docs.push(print_node(child, ctx)?);
                } else {
                    push_spaced(&mut docs, print_node(child, ctx)?);
                }
            }
        }
    }
    Some(Doc::Concat(docs))
}

fn finally_clause_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = vec![Doc::Text("finally ".to_owned())];
    for child in children(node, ctx) {
        match child.kind() {
            "finally" => {}
            _ => push_spaced(&mut docs, print_node(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

fn keyword_expr_doc(node: Node<'_>, ctx: &Printer<'_>, keyword: &str) -> Option<Doc> {
    let mut docs = vec![Doc::Text(format!("{keyword} "))];
    for child in children(node, ctx) {
        match child.kind() {
            ";" => docs.push(Doc::Text(";".to_owned())),
            _ if child.kind() == keyword => {}
            _ => docs.push(print_node(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

fn explicit_constructor_invocation_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    for child in children(node, ctx) {
        match child.kind() {
            "(" | ")" => docs.push(Doc::Text(node_text(child, ctx))),
            ";" => docs.push(Doc::Text(";".to_owned())),
            // super(...)/this(...) 参数列表紧贴关键字
            "argument_list" => docs.push(super::expr::argument_list_doc(child, ctx, 2)?),
            _ => push_spaced(&mut docs, print_node(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

fn return_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = vec![Doc::Text("return".to_owned())];
    let mut has_expr = false;
    for child in children(node, ctx) {
        match child.kind() {
            "return" => {}
            ";" => docs.push(Doc::Text(";".to_owned())),
            _ => {
                if !has_expr {
                    docs.push(Doc::Text(" ".to_owned()));
                    has_expr = true;
                }
                docs.push(print_node(child, ctx)?);
            }
        }
    }
    Some(Doc::Concat(docs))
}

fn keyword_label_doc(node: Node<'_>, ctx: &Printer<'_>, keyword: &str) -> Option<Doc> {
    let mut docs = vec![Doc::Text(keyword.to_string())];
    for child in children(node, ctx) {
        match child.kind() {
            ";" => docs.push(Doc::Text(";".to_owned())),
            _ if child.kind() == keyword => {}
            _ => docs.push(Doc::Concat(vec![
                Doc::Text(" ".to_owned()),
                print_node(child, ctx)?,
            ])),
        }
    }
    Some(Doc::Concat(docs))
}

fn labeled_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = Vec::new();
    for child in children(node, ctx) {
        match child.kind() {
            ":" => docs.push(Doc::Text(": ".to_owned())),
            _ => docs.push(print_node(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

fn assert_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = vec![Doc::Text("assert ".to_owned())];
    for child in children(node, ctx) {
        match child.kind() {
            "assert" => {}
            ";" => docs.push(Doc::Text(";".to_owned())),
            ":" => docs.push(Doc::Text(" : ".to_owned())),
            _ => docs.push(print_node(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

fn synchronized_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
    let mut docs = vec![Doc::Text("synchronized ".to_owned())];
    for child in children(node, ctx) {
        match child.kind() {
            "synchronized" => {}
            _ => push_spaced(&mut docs, print_node(child, ctx)?),
        }
    }
    Some(Doc::Concat(docs))
}

fn for_update_doc(node: Node<'_>, ctx: &Printer<'_>) -> Option<Doc> {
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
