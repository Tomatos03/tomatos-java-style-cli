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
    /// 三元表达式：整行放不下时 `?`/`:` 前置断行，续行平铺到语句缩进 + 2×indent。
    TernaryOp {
        condition: Box<Doc>,
        then: Box<Doc>,
        else_: Box<Doc>,
    },
    /// `.name` 前的换行兜底（行超宽时断开），rest 随其后。
    Dot {
        name: String,
        rest: Box<Doc>,
    },
    /// if 条件：复合二元条件超宽时 `(` 后换行，条件置于 `()` 之内；
    /// 首个操作数在语句缩进 + 2×indent 列，续行操作符列 = `(` 之后列 + 2×indent，
    /// `)` 与语句（`}`/`i`）同列。
    IfCondition {
        cond: Box<Doc>,
    },
    LineComment(String),
    BlockComment(String),
}

#[derive(Debug, Clone)]
pub(super) struct ChainDoc {
    pub head: Box<Doc>,
    pub links: Vec<ChainLink>,
    /// 调用数 ≤ 2 的链：整链能同行则保持单行，否则优先在链点处换行。
    pub compact: bool,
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
            Doc::TernaryOp {
                condition,
                then,
                else_,
            } => {
                if flat {
                    self.render_ternary_inline(condition, then, else_);
                } else {
                    self.render_ternary(condition, then, else_);
                }
            }
            Doc::Dot { name, rest } => {
                // `.成员` 永不兜底断行：超宽时保持整体（避免把 `接收者.成员` 拆散），
                // 链式调用换行由 Doc::Chain 负责。
                self.push_text(".");
                self.push_text(name);
                self.render(rest, flat);
            }
            Doc::IfCondition { cond } => self.render_if_condition(cond),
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

    /// if 条件排版：`(cond)` 放得下或非复合二元时保持原样；
    /// 复合二元条件超宽时在 `(` 后换行，首个操作数位于语句缩进 + 2×indent 列，
    /// 续行操作符列 = `(` 之后列 + 2×indent，`)` 与语句（`}`/`i`）同列。
    fn render_if_condition(&mut self, cond: &Doc) {
        self.push_text("(");
        let is_compound = matches!(cond, Doc::BinaryOp { .. }) && !is_single_operation_binary(cond);
        let remaining = self.width.saturating_sub(self.col);
        if !is_compound || flat_width(cond) < remaining {
            self.render(cond, true);
            self.push_text(")");
            return;
        }
        let saved_indent = self.indent;
        let saved_base = self.binary_base;
        let base = self.col; // `(` 之后的列，续行操作符列 = base + 2×indent
        self.binary_base = Some(base);
        self.indent = saved_indent + self.indent_size * 2;
        self.newline();
        self.render(cond, false);
        self.indent = saved_indent;
        self.newline();
        self.push_text(")");
        self.binary_base = saved_base;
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
        let saved_indent = self.indent;
        if std::env::var("JSTYLE_DEBUG_CHAIN").is_ok() {
            eprintln!(
                "chain: col={} indent={} head={} links={:?} first_dot_col={} remaining={} compact={}",
                self.col,
                self.indent,
                head_width,
                links_width,
                first_dot_col,
                remaining,
                chain.compact
            );
        }
        if chain.compact {
            self.render_compact_chain(chain, first_dot_col, remaining);
            self.indent = saved_indent;
            return;
        }
        // 泛型调用头（`Wrappers.<T>name(...)` 由 plain_invocation_doc 输出为顶层含
        // 纯文本 `.` 的 Concat）自带接收者点：链调用统一换行，并与该内部首点列对齐
        // （“点对齐从 Wrappers 之后的 `.` 统一推起”）。
        if let Some(offset) = top_level_first_dot_offset(&chain.head) {
            let column = self.col + offset;
            self.render(&chain.head, true);
            self.indent = column;
            for link in &chain.links {
                self.newline();
                self.render_link(link, false);
            }
            self.indent = saved_indent;
            return;
        }
        let first_line_overflows = head_width + links_width[0] > remaining;
        let link_lines_overflow = links_width
            .iter()
            .enumerate()
            .skip(1)
            .any(|(_index, width)| first_dot_col + *width > self.width);
        if first_line_overflows || link_lines_overflow {
            // 每次调用独立风格：接收者留在首行，链调用从下一行起，列 = 语句起始列 + 2*indent，
            // 且不超过 链首点列 - 1。
            let column = (saved_indent + self.indent_size * 2).min(first_dot_col.saturating_sub(1));
            self.render(&chain.head, true);
            self.indent = column;
            for link in &chain.links {
                self.newline();
                self.render_link(link, false);
            }
        } else {
            // 对齐风格：链首调用与接收者同行，其余调用对齐链首点的列。
            self.render(&chain.head, true);
            self.indent = first_dot_col;
            for (index, link) in chain.links.iter().enumerate() {
                if index > 0 {
                    self.newline();
                }
                self.render_link(link, false);
            }
        }
        self.indent = saved_indent;
    }

    /// 调用数 ≤ 2 的链：整链能同行（含参数平排）时保持单行；否则按链式对齐展开——
    /// 接收者为首（链点 == 2）时首调用与接收者同行，参数跨行或后续调用均对齐链首点的列；
    /// 接收者本身是完整调用（链点 == 1，如 `Wrappers.<T>lambdaQuery().eq(...)`）时
    /// 首调用独占首行，链调用从下一行起。
    fn render_compact_chain(&mut self, chain: &ChainDoc, first_dot_col: usize, remaining: usize) {
        if chain_flat_width(chain) <= remaining && !chain_has_forced_break(chain) {
            self.render(&chain.head, true);
            for link in &chain.links {
                self.render_link(link, true);
            }
            return;
        }
        if chain.links.len() == 2 {
            // 接收者 + 首调用同行；参数跨行或后续调用均对齐链首点的列。
            self.render(&chain.head, true);
            self.indent = first_dot_col;
            for (index, link) in chain.links.iter().enumerate() {
                if index > 0 {
                    self.newline();
                }
                self.render_link(link, false);
            }
        } else {
            // 首调用独占首行，链调用列 = 语句起始列 + 2*indent（不超过 链首点列 - 1）。
            let column = (self.indent + self.indent_size * 2).min(first_dot_col.saturating_sub(1));
            self.render(&chain.head, true);
            self.indent = column;
            for link in &chain.links {
                self.newline();
                self.render_link(link, false);
            }
        }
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
        // 单一运算（左右操作数均非二元表达式）永不拆行：即使超过行宽也保持原样，
        // 例如 `if (matched == null)`、`header != null`。
        if is_single_operation_binary(doc) {
            self.render_binary_inline(doc);
            return;
        }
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

    fn render_ternary_inline(&mut self, condition: &Doc, then: &Doc, else_: &Doc) {
        self.render(condition, true);
        self.push_text(" ? ");
        self.render(then, true);
        self.push_text(" : ");
        self.render(else_, true);
    }

    /// 整行放不下时 `?`/`:` 前置断行，续行平铺到语句缩进 + 2×indent。
    fn render_ternary(&mut self, condition: &Doc, then: &Doc, else_: &Doc) {
        let remaining = self.width.saturating_sub(self.col);
        if flat_width(condition) + 3 + flat_width(then) + 3 + flat_width(else_) <= remaining {
            self.render_ternary_inline(condition, then, else_);
            return;
        }
        let cont = self.indent + self.indent_size * 2;
        let saved_indent = self.indent;
        self.indent = cont;
        self.render(condition, false);
        self.newline();
        self.push_text("?");
        self.push_text(" ");
        self.render(then, false);
        self.newline();
        self.push_text(":");
        self.push_text(" ");
        self.render(else_, false);
        self.indent = saved_indent;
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
        Doc::TernaryOp { .. } => flat_width(doc) <= remaining,
        Doc::Dot { name, rest } => 1 + name.chars().count() + flat_width(rest) <= remaining,
        Doc::IfCondition { cond } => flat_width(cond) + 2 <= remaining,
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
        Doc::TernaryOp {
            condition,
            then,
            else_,
        } => flat_width(condition) + 3 + flat_width(then) + 3 + flat_width(else_),
        Doc::Dot { name, rest } => 1 + name.chars().count() + flat_width(rest),
        Doc::IfCondition { cond } => flat_width(cond) + 2,
        Doc::LineComment(text) | Doc::BlockComment(text) => text.chars().count(),
    }
}

/// doc 中是否存在强制展开的 Group（即使平排上下文也会跨行）。
pub(super) fn has_forced_break(doc: &Doc) -> bool {
    match doc {
        Doc::Group { doc, force_break } => *force_break || has_forced_break(doc),
        Doc::Concat(docs) => docs.iter().any(has_forced_break),
        Doc::Indent(inner) => has_forced_break(inner),
        Doc::Chain(chain) => chain_has_forced_break(chain),
        Doc::BinaryOp { left, right, .. } => has_forced_break(left) || has_forced_break(right),
        Doc::TernaryOp {
            condition,
            then,
            else_,
        } => has_forced_break(condition) || has_forced_break(then) || has_forced_break(else_),
        Doc::Dot { rest, .. } => has_forced_break(rest),
        Doc::IfCondition { cond } => has_forced_break(cond),
        _ => false,
    }
}

fn chain_has_forced_break(chain: &ChainDoc) -> bool {
    has_forced_break(&chain.head) || chain.links.iter().any(|link| has_forced_break(&link.rest))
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

/// 泛型调用头（如 `Wrappers.<T>name(...)`）顶层第一个 `.` 的平铺偏移。
/// 仅当 head 顶层 Concat 含纯文本 `.` 时返回 Some（泛型调用由 plain_invocation_doc
/// 以 `Text(".")` 输出）；普通接收者 / `foo()` / `foo.bar` 的 head 结构不含顶层
/// 纯文本 `.`，返回 None，不影响既有链式排版。
fn top_level_first_dot_offset(doc: &Doc) -> Option<usize> {
    let docs = match doc {
        Doc::Concat(docs) => docs,
        _ => return None,
    };
    let mut offset = 0;
    for child in docs {
        if let Doc::Text(text) = child {
            if text == "." {
                return Some(offset);
            }
            offset += text.chars().count();
        } else {
            offset += flat_width(child);
        }
    }
    None
}

/// 二元表达式是否为“单一运算”：左右操作数均不包含二元表达式
/// （含括号包裹的复合子表达式，例如 `a && (b || c)` 不是单一运算）。
/// 单一运算的二元表达式永不拆行（即使超过行宽也保持原样）。
pub(super) fn is_single_operation_binary(doc: &Doc) -> bool {
    if let Doc::BinaryOp { left, right, .. } = doc {
        !contains_binary(left) && !contains_binary(right)
    } else {
        false
    }
}

/// doc 中是否包含二元表达式（递归穿过括号/分组/缩进/链式/三元）。
fn contains_binary(doc: &Doc) -> bool {
    match doc {
        Doc::BinaryOp { .. } => true,
        Doc::Concat(docs) => docs.iter().any(contains_binary),
        Doc::Group { doc, .. } | Doc::Indent(doc) => contains_binary(doc),
        Doc::Chain(chain) => {
            contains_binary(&chain.head)
                || chain.links.iter().any(|link| contains_binary(&link.rest))
        }
        Doc::TernaryOp {
            condition,
            then,
            else_,
        } => contains_binary(condition) || contains_binary(then) || contains_binary(else_),
        Doc::Dot { rest, .. } => contains_binary(rest),
        Doc::IfCondition { cond } => contains_binary(cond),
        _ => false,
    }
}
