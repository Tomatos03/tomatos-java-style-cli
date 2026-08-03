# Architecture

## Pipeline

The processing pipeline for each Java file (`formatter::format_source`) is:

```
source → UTF-8 boundary check → normalize_newlines → parse → validate_tree
       → normalize_javadocs        (rewrite method/constructor Javadocs)
       → collect_usage             (identifiers + comment text)
       → normalize_imports         (drop unused, group, sort)
       → re-parse → validate_tree  (import rewriting is textual)
       → printer::print_source     (CST → Doc → layout)
       → ensure_one_final_newline
       → atomic_replace (format) or diff + check_source (check)
```

The source is parsed **twice**: once on the newline-normalized input, and again
after Javadoc and import normalization, because those two passes rewrite text
rather than the tree. Both parses are validated; a tree with errors aborts
formatting and never overwrites the file.

## Module Map

### `lib.rs` — Public API
Public modules: `checker`, `config`, `diagnostic`, `formatter`, `javadoc`, `project`.
`util` is crate-private. Re-exports `Config`, `FormatError`, `FormatOutput`, `format_source`.

### `main.rs` — CLI
Parses args via `clap` derive. Two subcommands sharing one `Options` struct
(`paths`, `--project_package`, `--indent_size`, `--jobs`, `--message-format`):

- **Format** (`jstyle format`): formats in place via atomic replace; prints a
  summary to stderr (or a JSON line with `--message-format json`).
- **Check** (`jstyle check`): formats in memory, reports a `format.diff`
  violation when output differs, then runs `check_source`.

`-` as the sole path reads stdin; in format mode the result goes to stdout with
no summary. Exit codes: `0` clean, `1` violations/changes, `2` error.

### `config.rs` — Configuration
- `Config` is the runtime struct; `FileConfig` mirrors the TOML schema with
  serde defaults and `deny_unknown_fields`.
- `find_nearest_config()` canonicalizes the start path so `pop()` ascends
  correctly, then walks up the directory tree looking for `jstyle.toml`
  (works from any subdirectory).
- Builders: `with_project_package()`, `with_project_packages()`,
  `with_indent_size()`, `with_line_width()`.
- `normalize_package_prefix()` strips a trailing `.*` so `"com.foo.*"` and
  `"com.foo"` are equivalent in config.
- `validate(require_source_dirs)` checks all constraints.

### `project.rs` — File Discovery & Batch Processing
- `discover_inputs()`: recursively collects `.java` files, skipping symlinks;
  sorted and deduplicated.
- `resolve_source_dirs()`: expands `*`-wildcard `source-dirs` entries (one
  directory level per `*`) or auto-discovers all `src/main/java` roots under
  the config directory when `source-dirs` is empty.
- `process_files()`: Rayon parallel iterator on a pool sized by `--jobs`;
  results are re-sorted by path so diagnostic output stays deterministic.
- `resolve_config_for_path()`: each file resolves its own nearest config, so
  nested module `jstyle.toml` files work.
- `atomic_replace()`: writes a temp file (`.<name>.jstyle-<nonce>.tmp`), syncs,
  copies permissions, renames; removes the temp file if the rename fails.
- `RunSummary` tracks total/changed/unchanged/skipped/violations/errors and
  computes the exit code.

### `diagnostic.rs` — Diagnostic Output
- `Diagnostic`: path, line, column, severity, rule ID, message. `Severity` has
  only `Error` today.
- `Display`: GCC-style `file:line:col: error[rule]:\n  message`.
- `to_json()`: single-line JSON with full control-character escaping.
- `print_diagnostic()`: JSON goes to **stdout**, text to **stderr**.

### `util.rs` — Shared Helpers (crate-private)
`source_position()` (byte → 1-based line/column, snapping to a char boundary),
`walk()` / `walk_named()` (DFS over the CST), `named_children()`, and
`group_import()` / `ImportGroup` — the single source of truth for import
ordering, shared by the formatter and the checker.

### `formatter/mod.rs` — Pipeline Entry
`format_source()`, the `FormatError` enum (`Language`, `Parse`, `Unsupported`,
`Utf8`), and Javadoc normalization. `brace_depths_at()` computes brace nesting
for a sorted list of byte positions in one linear scan (skipping strings,
chars, and comments) so Javadoc indentation doesn't rescan the file per method.

### `formatter/import.rs` — Import Sorting & Unused Removal
- `collect_usage()` gathers every identifier and comment body in the file,
  skipping `import`/`package` declarations themselves.
- `normalize_imports()` drops an import when its simple name never appears as a
  standalone word in code or comments, then regroups and sorts the survivors,
  emitting a blank line between groups.
- Wildcard imports are always kept (the checker flags them separately).
- If a comment sits between the first and last import, the block is left
  untouched — reordering would detach the comment from its import.

### `formatter/printer/` — CST → Doc Printer
- `mod.rs` — `print_source()` entry, the `Printer` context, `line_comment_analysis()`
  (statements whose subtree contains a line comment are emitted verbatim),
  `mixed_chain_heads()`, and `first_unhandled()` for error reporting.
- `layout.rs` — the `Doc` model and the layout engine.
- `print.rs` — node dispatch, kind predicates (`is_expression_kind`,
  `is_statement_kind`, `is_declaration_kind`), `brace_block()`,
  `implementation_body_doc()`, and verbatim statement output.
- `decl.rs` — type and member declarations, modifiers, annotations, parameters.
- `expr.rs` — expressions, types, chains, argument lists.
- `stmt.rs` — statements and control flow.
- `comment.rs` — comment docs and blank-line detection.

See `formatting-algorithm.md` for the Doc model and layout rules.

### `checker.rs` — Static Rule Checker
Validates what formatting doesn't fix. Rule IDs:

| Rule | Check |
|------|-------|
| `format.line-width` | per-line width, tab = 4; column points at the first overflowing character |
| `format.chain-mixed-expression` | ≥2 chained-call operands at one binary/ternary level |
| `format.nested-call-depth` | more than 4 levels of multiline nested calls |
| `import.wildcard` | bans `import *` |
| `import.order` | group ordering matches config |
| `naming.type` | PascalCase for classes/interfaces/enums/records |
| `naming.enum` | enum names must end with `Enum` |
| `naming.method` | camelCase |
| `naming.constant` | UPPER_SNAKE_CASE for `static final` fields |
| `naming.field` | camelCase for other fields |
| `naming.local` | camelCase for local variables |
| `naming.param` | camelCase for parameters |
| `javadoc.contract` | `@param`/`@return`/`@throws` completeness; skips constructors and `@Override` |

Import declarations are located through the CST, so `import`-looking text
inside strings and text blocks is not flagged.

Other rule IDs emitted outside the checker: `format.diff`, `format.parse`,
`config.error`, `config.source-dirs`, `io.read`, `io.write`, `input.empty`,
`input.error`, `cli.stdin`.

### `javadoc.rs` — Javadoc Extraction & Formatting
- `methods_from_tree()` extracts `MethodInfo` from method/constructor
  declarations (name, parameters, type parameters, return type, throws,
  `@Override` flag, constructor flag, preceding Javadoc span).
- `parse_javadoc()` parses raw text into a `Javadoc` with `standard`, summary,
  and tags — tree-sitter treats a Javadoc as one opaque comment token, so the
  body is parsed by hand.
- `format_javadoc()` rewrites with proper indentation, `*` prefixes, paragraph
  normalization, and wrapping. `{@link ...}` inline tags are treated as single
  unbreakable words.
- `preceding_javadoc()` only attaches a comment when the gap to the declaration
  is pure whitespace, so annotations between the two don't detach it.

## Key Dependencies

| Dependency | Purpose |
|-----------|---------|
| `tree-sitter` + `tree-sitter-java` | Java grammar parsing for formatting and analysis |
| `clap` (derive) | CLI argument parsing |
| `rayon` | Parallel file processing |
| `serde` + `toml` | Configuration deserialization |
| `thiserror` | Error type derivation |

## Processing Constraints

- Input and output are always UTF-8, output always LF, files always end with a newline.
- Syntax parse failures never overwrite the original file.
- Diagnostics use 1-based line and column numbers (characters, not byte offsets).
- Comments, strings, character literals, and text blocks are preserved verbatim.
- The formatter is idempotent — running it twice produces identical output, and
  every golden fixture asserts this.
