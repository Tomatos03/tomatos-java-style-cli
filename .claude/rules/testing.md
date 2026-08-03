---
paths:
  - "**/*.rs"
---

# Testing

## Test Structure

- **`tests/golden.rs`** — 89 tests driving `format_source()` and `check_source()`
  directly (no subprocess). Java sources live in `tests/cases/`, not inline.
- **`tests/cases/<case>/`** — one directory per case, named after the test
  function. 85 cases today.
- **`tests/cli.rs`** — 2 integration tests invoking the `jstyle` binary via
  `CARGO_BIN_EXE_jstyle`, asserting stdout, stderr, and exit codes.
- **Unit tests** live beside the code in `#[cfg(test)] mod tests`:
  `config.rs` (2), `diagnostic.rs` (2), `checker.rs` (1), `formatter/mod.rs` (3).

## Fixture Layout

| File | Purpose |
|------|---------|
| `input.java` | source fed to the formatter (all cases) |
| `expected.java` | exact expected output (formatting cases) |
| `valid.java` / `invalid.java` | checker-only cases with no expected output |

Cases needing several inputs use one file per input (e.g.
`reports_mixed_chains_but_not_nested_chains/` has `mixed.java` and
`nested.java`). Five cases have no `expected.java` because they only assert
checker diagnostics.

## Golden Test Helpers

```rust
fixture(case, file)                  // path under tests/cases/
read_fixture(case, file)             // read, panicking with the path if missing
input(case) / expected(case)         // read input.java / expected.java
format_case(case, &config)           // format input.java, assert == expected.java
assert_formats_and_idempotent(case, &config)  // format_case + idempotency
```

**Prefer `assert_formats_and_idempotent`.** Use bare `format_case` only when the
case is deliberately not idempotent or the test adds its own assertions.

A typical test is one line:

```rust
#[test]
fn wraps_string_concat_operators() {
    assert_formats_and_idempotent("wraps_string_concat_operators", &config());
}
```

Cases needing non-default settings build a `Config` first — `with_indent_size`,
`with_project_packages`, or direct field assignment for `line_width` /
`javadoc_line_width`. Several chain tests set a deliberately small
`line_width` (5, 40) to force a specific layout branch.

## Adding a Test

1. Create `tests/cases/<case>/input.java`.
2. Add the test function to `tests/golden.rs`, named exactly like the directory.
3. Run it once to see the output, then write `expected.java` — **after**
   verifying the output is actually correct, not just to make the test pass.
4. Re-run; `assert_formats_and_idempotent` also proves the output is a fixed point.

For checker behavior, use `valid.java` / `invalid.java` and assert on rule IDs
and line numbers from `check_source`, rather than on formatted text.

## Conventions

- Every formatter and checker change needs a fixture; all tests must pass.
- Idempotency is asserted for formatting cases — it's a correctness property of
  the formatter, not an optional extra.
- Chain and wrapping tests assert exact whitespace, including column alignment.
- Checker tests assert on `diagnostic.rule` and `diagnostic.line`, so rule IDs
  are effectively public API — renaming one means updating its tests.
- No `#[cfg]` or feature gating in tests.
- CLI tests create nanosecond-stamped temp directories and remove them with
  `fs::remove_dir_all()`.
