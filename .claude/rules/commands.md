---
paths:
  - "**/*.rs"
  - "**/Cargo.toml"
---

# Build and Test Commands

## Build

```bash
cargo check              # fast compile check, no binary
cargo build              # debug build
cargo build --release    # release build
```

## Testing

```bash
cargo test                    # everything
cargo test golden             # golden fixtures only
cargo test cli                # CLI integration tests only
cargo test <test_name>        # a single test
cargo test -- --nocapture     # show stdout
```

## Code Quality

Both must be clean before finishing a change:

```bash
cargo fmt --all -- --check    # verify Rust formatting
cargo fmt --all               # apply it
cargo clippy --all-targets    # must pass with zero warnings
```

## Running the CLI

```bash
# Format files in place
cargo run -- format src/main/java
cargo run -- format SomeFile.java SomeDir/

# No paths: use source-dirs from the nearest jstyle.toml
cargo run -- format

# stdin → stdout (no summary written)
cat Example.java | cargo run -- format -- -

# Check formatting and rules (never writes files)
cargo run -- check src/main/java
cargo run -- check --message-format json src/main/java

# Overrides
cargo run -- format --indent-size 2 --jobs 4 src/main/java

# Install globally
cargo install --path .
jstyle format src/main/java
```

## Output and Exit Codes

| Code | Meaning |
|------|---------|
| `0` | clean |
| `1` | violations found, or files would change in `check` |
| `2` | error (bad config, unreadable input, syntax error, no inputs found) |

`format` prints a summary like `formatted 3, unchanged 1, skipped 1` to
**stderr**; with `--message-format json` it prints a JSON line to **stdout**
instead. Text diagnostics go to stderr, JSON diagnostics to stdout.

A file that fails to parse is skipped and left untouched; the batch continues
and the run still exits non-zero.

## Environment Note

If crates.io is inaccessible, prepare a Cargo cache before running
`cargo check` or `cargo test`.
