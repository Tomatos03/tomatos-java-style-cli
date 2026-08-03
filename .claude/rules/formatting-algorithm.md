# Formatting Algorithm

The formatter is a **Doc-model printer** over the tree-sitter CST, in the style
of Wadler/Prettier/rustfmt: each node is converted to a `Doc` tree describing
possible layouts, then a layout engine picks line breaks based on the available
width. There is no token stream and no second render pass — chain layout is
decided inside the layout engine from measured widths.

## Stages

1. **Normalize newlines** (CRLF/CR → LF) and parse; a tree with errors aborts.
2. **Normalize Javadocs** (`normalize_javadocs`): each method/constructor
   Javadoc is reformatted at its brace depth × `indent-size`, and blank lines
   between the Javadoc and the declaration are removed.
3. **Normalize imports** (`normalize_imports`): drop unused, group, sort.
4. **Re-parse** the rewritten source (stages 2–3 are textual).
5. **Print** (`printer::print_source`): build a `Doc`, then lay it out at
   `line-width` and `indent-size`.
6. **Ensure exactly one final newline.**

Before printing, `print_source` runs `line_comment_analysis` and
`mixed_chain_heads` once and stores the results on the `Printer` context.

## The Doc Model

`Doc` (in `printer/layout.rs`) is the intermediate layout representation:

| Variant | Flat | Broken |
|---------|------|--------|
| `Nil` | nothing | nothing |
| `Text(s)` | `s` | `s` |
| `Concat(docs)` | children in order | children in order |
| `Line` | one space | newline + indent |
| `Softline` | nothing | newline + indent |
| `Hardline` | newline + indent | newline + indent |
| `Indent(doc)` | — | inner breaks indent by `indent-size` |
| `Group { doc, force_break }` | picked by `fits`, unless `force_break` | — |
| `Chain(ChainDoc)` | method-chain layout (see below) | |
| `BinaryOp { left, op, right }` | binary-operator layout (see below) | |
| `Dot { name, rest }` | `.name` with a break fallback | |
| `LineComment` / `BlockComment` | comment text with spacing rules | |

`fits()` measures a doc's flat form against the remaining columns; `flat_width()`
computes flat width. A `Hardline` anywhere makes a group not fit, which is what
propagates forced breaks outward.

The layout engine tracks `col` (next output column), `indent` (column used on
break), and `pending` (indentation not yet written). Indentation is written from
the column recorded at break time, so a mid-render `indent` change can't
desynchronize output from column tracking.

## Chain Layout

A chain is collected in `chain_from_node` by walking down the `object` field of
nested `method_invocation` nodes. Only **direct dots** count: `.` immediately
followed by the method name, so `.<T>name(` is not a chain link (that call is
folded into the head instead).

Chain layout only engages at **≥3 calls** when the receiver is not itself a
call, or **≥2 links** when it is (`foo().bar().baz()`). Shorter chains render
as plain nested invocations.

Given the receiver on the current line, the engine measures the head and each
link, then picks one of two styles:

- **Aligned** — first link stays on the receiver's line; the remaining links
  align to the column of the first dot. Used when everything fits.
- **Each call independent** — the receiver stays on the first line and *every*
  link starts on its own line at column
  `min(statement_indent + 2 × indent-size, first_dot_col - 1)`. Used when the
  first line overflows or any link would overflow at the aligned column.

The clamp to `first_dot_col - 1` keeps the dots left of where they'd be in the
aligned style, which matters when the receiver is very short.

Each chain measures itself independently, so one statement breaking does not
force neighbouring statements to break.

### Mixed Chains

`mixed_chain_heads()` marks chains that appear as operands of a top-level
binary or ternary expression when **≥2** such operands are chains. These render
compact (flat, breaking only when a `.name` would overflow) rather than
expanding, because `check_mixed_chains` reports them for manual extraction —
expanding them would hide the smell the checker is pointing at.

## Binary Operator Layout

`BinaryOp` breaks **before** the operator. `collect_binary_spine()` flattens a
left-associative run of the *same* operator into one operand list, so
`a + b + c + d` wraps as a single flat sequence rather than nesting deeper per
operator.

Continuation lines indent to `base + 2 × indent-size`, where `base` is the
column where the outermost binary expression started. Nested operands inherit
that same base (`binary_base`), keeping the whole expression on one continuation
column instead of a staircase.

Operands are packed greedily: an operand joins the current line if
` op operand` fits, otherwise it starts a new line beginning with the operator.

## Argument Lists

`parens_group()` handles call arguments (indent level 2) and
`parens_group_declaration()` handles method/constructor parameters (level 1).

Both force a break when the flat argument width exceeds
`chain-argument-line-width`. The difference is the fallback: call arguments also
break when they simply don't fit the remaining width (`fits`), while declaration
parameters break **only** on the `chain-argument-line-width` threshold — so a
long signature wraps at a stable, configured column rather than wherever the
line happens to end.

## Annotations

`modifiers_doc()` puts each annotation on its own line, sorted by
(whitespace-stripped length, then lexicographically); keyword modifiers keep
source order and stay on the declaration line. `modifiers_doc_inline()` is the
non-breaking variant used for parameters and catch clauses.

## Comment Handling

Line comments consume the rest of their line, so re-wrapping around them can
change what the comment covers. `line_comment_analysis()` therefore finds every
statement / field declaration / enum constant whose subtree contains a line
comment and marks it for **verbatim output**:

- A comment on the same line *after* a leaf statement is absorbed as a trailing
  comment by that statement (and recorded in `absorbed_comments` so the
  enclosing block doesn't emit it twice).
- Otherwise the smallest enclosing leaf statement is marked.
- Container statements (`block`, `if_statement`, `try_statement`, …) are
  excluded — block-level comments are handled by `brace_block`.

Verbatim statements are re-indented, not reflowed: `raw_statement_doc()` strips
the common leading indentation and re-indents each line to
`max(relative_indent, brace_depth × indent-size)`. The `brace_depths()` scan
skips braces inside strings, char literals, text blocks, and comments, with
text-block and block-comment state carried across lines.

Blank lines in the source are preserved (collapsed to at most one) by
`has_blank_line` checks in `brace_block` and `print_program`.

## Other Layout Rules

- **Empty bodies** collapse to `{}`; bodies containing only single-line block
  comments collapse to `{ /* ... */ }`. A body with a line comment stays
  multiline so the comment can't swallow the closing brace.
- **Simple enums** (constants with no arguments, class body, or member
  declarations) may inline as `{ A, B, C }`. A trailing comma is emitted only
  if the source had one.
- **`Dot`** breaks before `.name` only when the receiver itself fits but the
  member push it over the limit — breaking an already-overlong receiver gains
  nothing, so the line is allowed to overflow instead.

## Unsupported Constructs

Every print function returns `Option<Doc>`; `None` propagates up and aborts
formatting. `first_unhandled()` then re-parses to locate the first node whose
kind isn't in `is_handled_kind`, reporting it as
`FormatError::Unsupported { line, column, kind }`. When adding grammar support,
add the kind to the matching `is_*_kind` predicate *and* to the dispatch in
`print_node`.
