# Configuration

jstyle uses `jstyle.toml` files placed in project roots or module directories.

## Configuration Discovery

- Each Java file uses the **nearest** `jstyle.toml` found by walking up the directory tree
- In no-path mode (`jstyle format` without arguments), a `jstyle.toml` must exist in the current directory or above, and `source-dirs` must be non-empty
- Nested `jstyle.toml` files (e.g., in submodules) override settings for files under that directory

## Configuration Schema

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `project-package` | string | `"com.cloudmall"` | Legacy single project package prefix |
| `project-packages` | string[] | `["com.cloudmall"]` | Multiple project package prefixes (takes precedence when set) |
| `source-dirs` | string[] | `[]` | Directories to scan when no paths are given |
| `indent-size` | usize | `4` | Spaces per indentation level |
| `javadoc-line-width` | usize | `100` | Max line width for formatted Javadocs |
| `line-width` | usize | `100` | Maximum line width for source code |
| `chain-argument-line-width` | usize | `80` | Threshold for expanding method chain arguments |

## Import Grouping

`project-packages` determines import grouping order:
1. JDK (`java.*`, `javax.*`)
2. Third-party (everything else)
3. Project (each configured prefix gets its own group, in config order)
4. Static imports repeat the same grouping

## Validation

All numeric config values (indent-size, javadoc-line-width, line-width, chain-argument-line-width) must be greater than zero. `project-packages` entries must be valid Java package identifiers.
