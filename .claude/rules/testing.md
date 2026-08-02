---
paths:
  - "**/*.rs"
---

# Testing

## Test Structure

- **`tests/golden.rs`**: 351 lines of unit tests exercising `format_source()` and `check_source()` directly (no shell subprocess). Each test verifies specific formatting/checking behaviors and idempotency.
- **`tests/cli.rs`**: 72 lines of integration tests that invoke the `jstyle` binary and check stdout, stderr, and exit codes.

## Golden Test Patterns

Each golden test follows a consistent pattern:
1. Create a `Config` (usually defaults, sometimes with overrides like `indent_size`, `line_width`, `project_packages`)
2. Call `format_source(input, &config)`
3. Assert the output matches the expected string
4. Assert the output is idempotent: `format_source(&output, &config).source == output`

## Key Conventions

- Tests use Java snippets as inline strings — no external test fixture files
- All formatting tests verify idempotency (running formatter on output produces identical output)
- Javadoc tests verify both format and check behavior
- Chain formatting tests verify exact whitespace alignment (including specific column positions)
- No test uses `#[cfg]` or feature gating

## Temporary Directories in CLI Tests

CLI tests create unique temp directories using nanosecond timestamps to avoid collisions and clean them up with `fs::remove_dir_all()`.
