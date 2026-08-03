# Repository Guidelines

`tomatos-java-style-cli` is a deterministic Java formatter and style checker written in Rust on top of `tree-sitter-java`. The Cargo package is `tomatos-java-style`; the CLI binary is `jstyle`.

## Project Structure & Module Organization

- `src/main.rs` — CLI entry (`jstyle format` / `jstyle check`) via clap.
- `src/lib.rs` — public API: re-exports `Config`, `FormatOutput`, `format_source`.
- `src/config.rs` — `jstyle.toml` parsing, defaults, validation.
- `src/project.rs` — Java file discovery, Rayon batch processing, atomic write-back.
- `src/checker.rs` — style checks (imports, naming, Javadoc, line width, nested call depth).
- `src/formatter/` — format pipeline; `printer/` holds the Doc-model printer (`decl`, `expr`, `stmt`, `layout`, `print`, `comment`).
- `src/javadoc.rs`, `src/diagnostic.rs`, `src/util.rs` — shared helpers.
- `tests/golden.rs` + `tests/cases/<case>/{input,expected}.java` — golden fixtures.
- `tests/cli.rs` — CLI integration tests. Rules are compiled into the binary.

## Build, Test, and Development Commands

```bash
cargo build --release          # build the jstyle binary
cargo test                     # run all tests
cargo test golden              # golden fixtures only
cargo test cli                 # CLI integration tests
cargo run -- format <path>     # format files in place
cargo run -- check <path>      # check formatting and rules
cargo fmt --all -- --check     # verify Rust formatting
cargo clippy --all-targets     # must pass with zero warnings
```

If crates.io is unreachable, prepare a Cargo cache before `cargo check`/`cargo test`.

## Coding Style & Naming Conventions

- Rust code: `rustfmt` formatting (`cargo fmt --all`); keep `cargo clippy` warning-free.
- Functions in `snake_case`, types in `PascalCase`; prefer descriptive names, no one-letter variables.
- Match the surrounding style; formatter internals use concise Chinese doc comments.
- Formatting output must be deterministic and idempotent — never change comment/string literal contents.

## Testing Guidelines

- Golden tests: create `tests/cases/<case>/input.java` (+ `expected.java`) and a test function in `tests/golden.rs` using `assert_formats_and_idempotent`.
- Checker-only cases use `valid.java` / `invalid.java`.
- New formatter or checker behavior requires a fixture; all tests must pass before finishing.

## Commit & Pull Request Guidelines

- The repo is not yet under version control; when committing, use `type(module): 描述` (e.g., `fix(formatter): ...`).
- PRs: describe the change and rationale, link related issues, and include before/after output for formatter changes.

## Agent-Specific Notes

- Follow `.claude/CLAUDE.md` and `.claude/rules/` for agent guidance.
