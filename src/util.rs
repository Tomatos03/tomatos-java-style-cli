//! 跨模块共享的小工具：tree-sitter 遍历、源码位置换算、import 分组。

use tree_sitter::Node;

/// 将 byte 偏移转换为 1-based (line, column)，自动回退到最近的字符边界。
pub(crate) fn source_position(source: &str, byte: usize) -> (usize, usize) {
    let byte = byte.min(source.len());
    let byte = (0..=byte)
        .rev()
        .find(|candidate| source.is_char_boundary(*candidate))
        .unwrap_or(0);
    let line = source[..byte]
        .bytes()
        .filter(|value| *value == b'\n')
        .count()
        + 1;
    let line_start = source[..byte].rfind('\n').map_or(0, |index| index + 1);
    let column = source[line_start..byte].chars().count() + 1;
    (line, column)
}

/// 深度优先遍历（含匿名节点），按文档顺序回调每个节点。
pub(crate) fn walk<'a>(node: Node<'a>, callback: &mut impl FnMut(Node<'a>)) {
    callback(node);
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk(child, callback);
    }
}

/// 深度优先遍历命名节点。
pub(crate) fn walk_named<'a>(node: Node<'a>, callback: &mut impl FnMut(Node<'a>)) {
    callback(node);
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        walk_named(child, callback);
    }
}

/// 返回节点的命名子节点。
pub(crate) fn named_children<'a>(node: Node<'a>) -> Vec<Node<'a>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).collect()
}

/// import 分组：JDK → 第三方 → 项目（多个项目前缀各自独立成组）；静态导入整体排在普通导入之后。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ImportGroup {
    pub(crate) is_static: bool,
    category: u8,
    project_index: usize,
}

pub(crate) fn group_import(
    path: &str,
    project_packages: &[String],
    is_static: bool,
) -> ImportGroup {
    if path.starts_with("java.") || path.starts_with("javax.") {
        ImportGroup {
            is_static,
            category: 0,
            project_index: 0,
        }
    } else if let Some(project_index) = project_packages
        .iter()
        .position(|package| path == *package || path.starts_with(&format!("{package}.")))
    {
        ImportGroup {
            is_static,
            category: 2,
            project_index,
        }
    } else {
        ImportGroup {
            is_static,
            category: 1,
            project_index: 0,
        }
    }
}
