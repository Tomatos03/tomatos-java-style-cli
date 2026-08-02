
# Architecture

## Pipeline

The processing pipeline for each Java file is:

```
Source → normalize_newlines → validate_java → normalize_javadocs → normalize_imports
       → Lexer::lex → normalize_annotations → chain analysis → Renderer (two-pass)
       → ensure_one_final_newline → atomic_replace (format) or diagnostics (check)
```

## Module Map

### `lib.rs` — Public API
Re-exports: `Config`, `FormatError`, `FormatOutput`, `format_source`.
Exposes modules: `checker`, `config`, `diagnostic`, `formatter`, `javadoc`, `project`.

### `main.rs` — CLI (250 lines)
Parses CLI args via `clap` derive. Dispatches to two modes:
- **Format** (`jstyle format`): formats files in-place via atomic replace with temp files
- **Check** (`jstyle check`): reads files, formats in-memory, runs rule checks, reports diff + diagnostic violations

Exit codes: `0` = clean, `1` = violations/changes found, `2` = error

### `config.rs` — Configuration (266 lines)
- `Config` is the runtime configuration struct (cloned from `FileConfig` deserialized from TOML)
- `FileConfig` mirrors the TOML schema with serde defaults
- `find_nearest_config()` walks up the directory tree looking for `jstyle.toml`
- Builder methods: `with_project_package()`, `with_indent_size()`, `with_project_packages()`
- `validate()` checks all constraints, optionally requiring non-empty `source_dirs`

### `project.rs` — File Discovery & Batch Processing (254 lines)
- `discover_inputs()`: recursively collects `.java` files from roots, skipping symlinks
- `process_files()`: uses Rayon parallel iterator with configurable thread pool; processes files concurrently
- `process_file()`: reads, formats, optionally writes back via `atomic_replace()`
- `atomic_replace()`: writes to temp file (`.<name>.jstyle-<nonce>.tmp`), syncs, sets permissions, renames
- `RunSummary` tracks changed/unchanged/skipped/violations/errors counts
- Each file resolves its own nearest config (supports nested `jstyle.toml`)

### `diagnostic.rs` — Diagnostic Output (80 lines)
- `Diagnostic` struct: path, line, column, severity, rule ID string, message
- `Display` impl: GCC-style `file:line:col: error[rule]:\n  message`
- `to_json()`: single-line JSON with basic string escaping

### `formatter.rs` — Main Formatter (1396 lines)
The core formatting engine. See `formatting-algorithm.md` for details.

### `checker.rs` — Static Rule Checker (450 lines)
Validates rules that formatting doesn't fix:
- **Line width** (`check_line_width`): per-line char count with tab = 4
- **Mixed chains** (`check_mixed_chains`): chained calls at same level within binary/ternary expressions
- **Nested call depth** (`check_nested_call_depth`): max 4 levels of multiline nested calls
- **Wildcard imports** (`check_wildcard_imports`): bans `import *`
- **Import order** (`check_import_order`): validates group sorting matches config
- **Naming** (`check_names`): PascalCase for classes/interfaces/enums/records, camelCase for methods
- **Javadoc contract** (`check_javadocs`): validates `@param`, `@return`, `@throws` completeness (skips constructors and `@Override` methods)

### `javadoc.rs` — Javadoc Extraction & Formatting (530 lines)
- `methods()`: walks tree-sitter AST to extract `MethodInfo` from method/constructor declarations
- `parse_javadoc()`: parses raw Javadoc text into structured `Javadoc` with tags
- `format_javadoc()`: rewrites Javadoc with proper indentation, `*` prefixes, line wrapping
- `MethodInfo` captures: name, parameters, type parameters, return type, throws, `@Override` flag, constructor flag, preceding Javadoc
- Uses `tree-sitter` for method detection and raw text parsing for Javadoc content (since tree-sitter doesn't parse Javadoc bodies)

## Key Dependencies

| Dependency | Purpose |
|-----------|---------|
| `tree-sitter` + `tree-sitter-java` | Java grammar parsing for formatting and analysis |
| `clap` (derive) | CLI argument parsing |
| `rayon` | Parallel file processing |
| `serde` + `toml` | Configuration deserialization |
| `thiserror` | Error type derivation |

## Processing Constraints

- Input and output are always UTF-8, output always LF, files always end with a newline
- Syntax parse failures never overwrite the original file
- Diagnostics use 1-based line and column numbers (characters, not UTF-8 byte offsets)
- Comments, strings, character literals, and text blocks are preserved verbatim
- Formatter is idempotent (running twice produces identical output)
