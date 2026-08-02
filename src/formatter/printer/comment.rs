//! 注释与空行处理。

use super::layout::Doc;

/// 两个字节区间之间是否存在“空行”（≥2 个换行）。
pub(super) fn has_blank_line(source: &str, prev_end: usize, next_start: usize) -> bool {
    if prev_end > next_start || next_start > source.len() {
        return false;
    }
    source[prev_end..next_start]
        .bytes()
        .filter(|byte| *byte == b'\n')
        .count()
        >= 2
}

/// 两个字节区间之间是否存在换行。
pub(super) fn has_newline(source: &str, prev_end: usize, next_start: usize) -> bool {
    if prev_end > next_start || next_start > source.len() {
        return false;
    }
    source[prev_end..next_start].contains('\n')
}

pub(super) fn comment_doc(kind: &str, text: &str) -> Doc {
    if kind == "line_comment" {
        Doc::LineComment(text.to_owned())
    } else {
        Doc::BlockComment(text.to_owned())
    }
}
