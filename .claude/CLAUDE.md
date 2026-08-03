# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

`tomatos-java-style-cli` is a deterministic Java formatter and style checker implemented in Rust using `tree-sitter-java`. The Cargo package name is `tomatos-java-style`, but the installed CLI binary is `jstyle`.

The formatter walks the tree-sitter CST and renders a Doc-model layout (see `formatting-algorithm.md`); the checker validates imports (including unused-import removal in format mode), naming conventions, Javadoc contracts, line width, and structural constraints, all against `code-style.md`.

## Essential Commands

@rules/commands.md

## Configuration

@rules/configuration.md

## Architecture

@rules/architecture.md

## Formatting Algorithm

@rules/formatting-algorithm.md

## Testing

@rules/testing.md

## Cross-Cutting Notes

- **The golden tests are the spec.** A formatter or checker change ships with a
  fixture under `tests/cases/<case>/` plus a test function in `tests/golden.rs`.
  Run the full suite (`cargo test`) before finishing; fixture-based golden tests
  supersede any prose description of expected output.
- **Rule IDs are public API.** `checker.rs` diagnostics and `tests/golden.rs`
  assertions reference rule IDs like `import.wildcard` or `naming.type`;
  renaming one requires updating its tests.
- **Behavior lives in the code, not in these docs.** When behavior and prose
  conflict, the code wins — update the relevant `.claude/rules/*.md` while
  making the change.
