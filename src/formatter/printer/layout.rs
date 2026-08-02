//! 文档模型与布局引擎（doc-model layout，类似 rustfmt 的 group/softline/indent 思路）。

#[derive(Debug, Clone)]
pub(super) enum Doc {
    Nil,
    Text(String),
    Concat(Vec<Doc>),
    /// 平排时输出一个空格；断行时换行到当前缩进。
    Line,
    /// 平排时无输出；断行时换行到当前缩进。
    Softline,
    /// 始终换行到当前缩进。
    Hardline,
    /// 内部换行时缩进增加 indent_size。
    Indent(Box<Doc>),
    /// force_break 为 true 时无视“能放下”直接断行；否则按 fits 判断。
    Group {
        doc: Box<Doc>,
        force_break: bool,
    },
    /// 链式调用专用布局。
    Chain(Box<ChainDoc>),
    /// 二元表达式：操作符前置断行（超宽时），续行平铺到表达式起始列 + 2×indent。
    BinaryOp {
        left: Box<Doc>,
        op: String,
        right: Box<Doc>,
    },
    /// `.name` 前的换行兜底（行超宽时断开），rest 随其后。
    Dot {
        name: String,
        rest: Box<Doc>,
    },
    LineComment(String),
    BlockComment(String),
}

#[derive(Debug, Clone)]
pub(super) struct ChainDoc {
    pub head: Box<Doc>,
    pub links: Vec<ChainLink>,
    pub mixed: bool,
}

#[derive(Debug, Clone)]
pub(super) struct ChainLink {
    pub name: String,
    pub rest: Box<Doc>,
}

pub(super) fn layout(root: &Doc, width: usize, indent_size: usize) -> String {
    let mut layout = Layout {
        out: String::new(),
        col: 0,
        indent: 0,
        width,
        indent_size,
        pending: false,
        binary_base: None,
    };
    layout.render(root, false);
    layout.out
}

struct Layout {
    out: String,
    /// 下一个文本将落到的列（含尚未写入的缩进）。
    col: usize,
    /// 换行时使用的缩进列。
    indent: usize,
    width: usize,
    indent_size: usize,
    /// 换行后缩进尚未写入（行首仅“预期缩进”）。
    pending: bool,
    /// 当前正在排版的二元表达式的起始列（嵌套二元操作数沿用同一基准，保证平铺）。
    binary_base: Option<usize>,
}

impl Layout {
    fn render(&mut self, doc: &Doc, flat: bool) {
        match doc {
            Doc::Nil => {}
            Doc::Text(text) => self.push_text(text),
            Doc::Concat(docs) => {
                for child in docs {
                    self.render(child, flat);
                }
            }
            Doc::Line => {
                if flat {
                    self.push_text(" ");
                } else {
                    self.newline();
                }
            }
            Doc::Softline => {
                if !flat {
                    self.newline();
                }
            }
            Doc::Hardline => self.newline(),
            Doc::Indent(inner) => {
                self.indent += self.indent_size;
                self.render(inner, flat);
                self.indent -= self.indent_size;
            }
            Doc::Group { doc, force_break } => {
                if !force_break && (flat || fits(doc, self.width.saturating_sub(self.col))) {
                    self.render(doc, true);
                } else {
                    self.render(doc, false);
                }
            }
            Doc::Chain(chain) => self.render_chain(chain),
            Doc::BinaryOp { .. } => {
                if flat {
                    self.render_binary_inline(doc);
                } else {
                    self.render_binary(doc);
                }
            }
            Doc::Dot { name, rest } => {
                let name_width = 1 + name.chars().count();
                // 仅当接收者本身能放下、加上 `.成员` 才超宽时拆行；
                // 接收者已超宽时拆 `.成员` 无收益，保持整体并允许超限。
                if self.col + name_width > self.width
                    && self.col > self.indent
                    && self.col <= self.width
                {
                    self.newline();
                }
                self.push_text(".");
                self.push_text(name);
                self.render(rest, flat);
            }
            Doc::LineComment(text) => {
                if self.col > self.indent {
                    self.push_text(" ");
                }
                self.push_text(text);
            }
            Doc::BlockComment(text) => {
                if text.contains('\n') {
                    if self.col > self.indent {
                        self.newline();
                    }
                    self.push_text(text);
                } else if self.col > self.indent {
                    self.push_text(" ");
                    self.push_text(text);
                } else {
                    self.push_text(text);
                }
            }
        }
    }

    fn render_chain(&mut self, chain: &ChainDoc) {
        if chain.mixed {
            self.render(&chain.head, true);
            for link in &chain.links {
                let name_width = 1 + link.name.chars().count();
                if self.col + name_width > self.width && self.col > self.indent {
                    self.newline();
                }
                self.push_text(".");
                self.push_text(&link.name);
                self.render(&link.rest, true);
            }
            return;
        }
        let head_width = flat_width(&chain.head);
        let links_width: Vec<usize> = chain
            .links
            .iter()
            .map(|link| 1 + link.name.chars().count() + flat_width(&link.rest))
            .collect();
        let first_dot_col = self.col + head_width;
        let remaining = self.width.saturating_sub(self.col);
        let first_line_overflows = head_width + links_width[0] > remaining;
        let link_lines_overflow = links_width
            .iter()
            .enumerate()
            .skip(1)
            .any(|(_index, width)| first_dot_col + *width > self.width);
        let saved_indent = self.indent;
        if first_line_overflows || link_lines_overflow {
            // 每次调用独立风格：接收者留在首行，链调用从下一行起，列 = 语句起始列 + 2*indent，
            // 且不超过 链首点列 - 1。
            let column = (saved_indent + self.indent_size * 2).min(first_dot_col.saturating_sub(1));
            self.render(&chain.head, true);
            self.indent = column;
            for link in &chain.links {
                self.newline();
                self.render_link(link, true);
            }
        } else {
            // 对齐风格：链首调用与接收者同行，其余调用对齐链首点的列。
            self.render(&chain.head, true);
            self.indent = first_dot_col;
            for (index, link) in chain.links.iter().enumerate() {
                if index > 0 {
                    self.newline();
                }
                self.render_link(link, true);
            }
        }
        self.indent = saved_indent;
    }

    fn render_link(&mut self, link: &ChainLink, flat: bool) {
        self.push_text(".");
        self.push_text(&link.name);
        self.render(&link.rest, flat);
    }

    fn newline(&mut self) {
        self.out.push('\n');
        self.pending = true;
        self.col = self.indent;
    }

    fn render_binary_inline(&mut self, doc: &Doc) {
        if let Doc::BinaryOp { left, op, right } = doc {
            self.render(left, true);
            self.push_text(" ");
            self.push_text(op);
            self.push_text(" ");
            self.render(right, true);
        }
    }

    fn render_binary(&mut self, doc: &Doc) {
        let remaining = self.width.saturating_sub(self.col);
        if flat_width(doc) <= remaining {
            self.render_binary_inline(doc);
            return;
        }
        let base = self.binary_base.unwrap_or(self.col);
        let cont = base + self.indent_size * 2;
        let saved_base = self.binary_base;
        let saved_indent = self.indent;
        self.binary_base = Some(base);
        self.indent = cont;
        let (operands, ops) = collect_binary_spine(doc);
        for (index, operand) in operands.iter().enumerate() {
            if index == 0 {
                self.render_binary_operand(operand);
                continue;
            }
            let op = ops[index - 1];
            let segment_flat = 1 + op.chars().count() + 1 + flat_width(operand);
            if self.col + segment_flat <= self.width {
                self.push_text(" ");
                self.push_text(op);
                self.push_text(" ");
                self.render_binary_operand(operand);
            } else {
                self.newline();
                self.push_text(op);
                self.push_text(" ");
                self.render_binary_operand(operand);
            }
        }
        self.indent = saved_indent;
        self.binary_base = saved_base;
    }

    fn render_binary_operand(&mut self, operand: &Doc) {
        match operand {
            Doc::BinaryOp { .. } => self.render_binary(operand),
            _ => self.render(operand, false),
        }
    }

    fn push_text(&mut self, text: &str) {
        if self.pending {
            // 行首缩进以换行时记录的列为准（self.col），避免换行后 indent 变化造成输出与列追踪不一致。
            self.out.push_str(&" ".repeat(self.col));
            self.pending = false;
        }
        self.out.push_str(text);
        if let Some(index) = text.rfind('\n') {
            self.col = text[index + 1..].chars().count();
        } else {
            self.col += text.chars().count();
        }
    }
}

/// 判定 doc 的平排形态能否在剩余 remaining 列内放下。
fn fits(doc: &Doc, remaining: usize) -> bool {
    match doc {
        Doc::Nil => true,
        Doc::Text(text) => text.chars().count() <= remaining,
        Doc::Concat(docs) => {
            let mut rest = remaining;
            for child in docs {
                if matches!(child, Doc::Hardline) {
                    return false;
                }
                if !fits(child, rest) {
                    return false;
                }
                rest = rest.saturating_sub(flat_width(child));
            }
            true
        }
        Doc::Line => 1 <= remaining,
        Doc::Softline => true,
        Doc::Hardline => false,
        Doc::Indent(inner) => fits(inner, remaining),
        Doc::Group { doc, .. } => fits(doc, remaining),
        Doc::Chain(chain) => chain_flat_width(chain) <= remaining,
        Doc::BinaryOp { .. } => flat_width(doc) <= remaining,
        Doc::Dot { name, rest } => 1 + name.chars().count() + flat_width(rest) <= remaining,
        Doc::LineComment(text) | Doc::BlockComment(text) => text.chars().count() <= remaining,
    }
}

pub(super) fn flat_width(doc: &Doc) -> usize {
    match doc {
        Doc::Nil => 0,
        Doc::Text(text) => text.chars().count(),
        Doc::Concat(docs) => docs.iter().map(flat_width).sum(),
        Doc::Line => 1,
        Doc::Softline | Doc::Hardline => 0,
        Doc::Indent(inner) => flat_width(inner),
        Doc::Group { doc, .. } => flat_width(doc),
        Doc::Chain(chain) => chain_flat_width(chain),
        Doc::BinaryOp { left, op, right } => {
            flat_width(left) + 1 + op.chars().count() + 1 + flat_width(right)
        }
        Doc::Dot { name, rest } => 1 + name.chars().count() + flat_width(rest),
        Doc::LineComment(text) | Doc::BlockComment(text) => text.chars().count(),
    }
}

/// 收集二元表达式的最外层同运算符左结合链，返回 (操作数, 操作符)。
/// ops[i] 是 operands[i] 与 operands[i+1] 之间的操作符。
fn collect_binary_spine(node: &Doc) -> (Vec<&Doc>, Vec<&str>) {
    let mut operands: Vec<&Doc> = Vec::new();
    let mut ops: Vec<&str> = Vec::new();
    let mut saved: Vec<(&str, &Doc)> = Vec::new();
    let mut cur = node;
    loop {
        if let Doc::BinaryOp { left, op, right } = cur {
            if let Doc::BinaryOp { op: left_op, .. } = &**left
                && left_op == op
            {
                saved.push((op, &**right));
                cur = left;
                continue;
            }
            operands.push(&**left);
            ops.push(op);
            operands.push(&**right);
            for (saved_op, saved_right) in saved.iter().rev() {
                ops.push(saved_op);
                operands.push(saved_right);
            }
            break;
        } else {
            operands.push(cur);
            break;
        }
    }
    (operands, ops)
}

fn chain_flat_width(chain: &ChainDoc) -> usize {
    flat_width(&chain.head)
        + chain
            .links
            .iter()
            .map(|link| 1 + link.name.chars().count() + flat_width(&link.rest))
            .sum::<usize>()
}
