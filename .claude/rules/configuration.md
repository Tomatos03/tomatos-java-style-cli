# Configuration

jstyle uses `jstyle.toml` files placed in project roots or module directories.
A template lives at `jstyle.example.toml`. The repo itself has no `jstyle.toml`
— it formats Java, not its own Rust source.

## Configuration Discovery

- Each Java file uses the **nearest** `jstyle.toml`, found by walking up the
  directory tree from the file (`find_nearest_config`).
- Nested `jstyle.toml` files (e.g. in submodules) therefore override settings
  for files beneath them.
- When no config is found for a path, built-in defaults apply.
- In no-path mode (`jstyle format` with no arguments), a `jstyle.toml` **must**
  exist in the current directory or above. Its `source-dirs` entries may use
  `*` wildcards (one directory level per `*`); when `source-dirs` is empty or
  absent, all `src/main/java` directories under the config directory are
  discovered automatically.

## Configuration Schema

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `project-package` | string | `"com.cloudmall"` | Legacy single project package prefix |
| `project-packages` | string[] | `["com.cloudmall"]` | Multiple project prefixes; takes precedence when non-empty |
| `source-dirs` | path[] | `[]` | Directories to scan when no paths are given; `*` wildcards match one directory level; empty means auto-discover `src/main/java` |
| `indent-size` | usize | `4` | Spaces per indentation level |
| `javadoc-line-width` | usize | `100` | Max line width for formatted Javadocs |
| `line-width` | usize | `100` | Max line width for source code |
| `chain-argument-line-width` | usize | `80` | Flat-width threshold that forces argument lists to expand |

Unknown keys are a **hard error** (`deny_unknown_fields`) — a typo fails loudly
rather than being silently ignored.

Relative `source-dirs` resolve against the directory holding the `jstyle.toml`,
not the process working directory.

A trailing `.*` on a package prefix is stripped, so `"com.foo.*"` and
`"com.foo"` are equivalent.

## CLI Overrides

| Flag | Effect |
|------|--------|
| `--project-package <pkg>` | Replaces only the **first** entry of `project-packages`, leaving the rest |
| `--indent-size <n>` | Overrides `indent-size` |
| `--jobs <n>` | Files processed concurrently (default: available parallelism) |
| `--message-format <text\|json>` | Diagnostic and summary serialization |

There is no CLI flag for `line-width`, `javadoc-line-width`, or
`chain-argument-line-width`; set those in `jstyle.toml`.
(`Config::with_line_width` exists for tests and library callers.)

## Import Grouping

`project-packages` drives both formatting and the `import.order` check, through
the shared `group_import()` in `util.rs`. Ordering keys, in priority order:

1. **Non-static before static** — static imports form their own trailing block.
2. **Category**: JDK (`java.*`, `javax.*`) → third-party (everything else) →
   project.
3. **Project prefix index** — each configured prefix is its own group, in the
   order it appears in the config.
4. **Full import path**, lexicographically.

The formatter emits a blank line between adjacent groups.

## Unused Import Removal

`format` also drops imports whose simple name never appears anywhere in the
file — code identifiers, comments, and Javadoc all count as usage. This is a
conservative, classpath-free heuristic:

- Wildcard imports are never removed.
- A name appearing in any form keeps its import, so nothing in use is dropped.
- Occurrences only inside string literals or text blocks do **not** count.
- If a comment sits between the first and last import, the whole block is left
  untouched to avoid detaching a comment from its import.

This behavior is unconditional — there is no config switch for it.

## Validation

`Config::validate(require_source_dirs)` enforces:

- `project-packages` is non-empty and every entry is a valid dotted Java
  identifier sequence.
- `indent-size`, `javadoc-line-width`, `line-width`, and
  `chain-argument-line-width` are all greater than zero.
- Only when `require_source_dirs` (no-path mode): every literal `source-dirs`
  entry exists as a directory; wildcard entries are expanded during input
  discovery and error when they match no directory.
