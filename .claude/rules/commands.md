---
paths:
  - "**/*.rs"
  - "**/Cargo.toml"
---

# Build and Test Commands

## Build

```bash
# Check compilation (fast, no binary)
cargo check

# Debug build
cargo build

# Release build
cargo build --release
```

## Testing

```bash
# Run all tests
cargo test

# Run a single test
cargo test <test_name>

# Run tests with output
cargo test -- --nocapture

# Run golden tests only
cargo test golden

# Run CLI integration tests only
cargo test cli
```

## Running the CLI

```bash
# Format files in a directory
cargo run -- format src/main/java

# Format specific files/directories
cargo run -- format SomeFile.java SomeDir/

# Format from stdin
cat Example.java | cargo run -- format -- -

# Check formatting and rules
cargo run -- check src/main/java

# Check with JSON diagnostics
cargo run -- check --message-format json src/main/java

# Install as global command
cargo install --path .
jstyle format src/main/java
```

## Code Quality

```bash
# Check formatting of Rust source
cargo fmt --all -- --check

# Auto-format Rust source
cargo fmt --all
```

## Environment Note

If crates.io is inaccessible, prepare a Cargo cache beforehand before running `cargo check` or `cargo test`.
