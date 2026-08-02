# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

`tomatos-java-style-cli` is a deterministic Java formatter and style checker implemented in Rust using `tree-sitter-java`. The Cargo package name is `tomatos-java-style`, but the installed CLI binary is `jstyle`.

It enforces rules from `code-style.md` through automated formatting and static checking. The formatter uses a two-pass algorithm for adaptive layout decisions (particularly for method chains), and the checker validates imports, naming conventions, Javadoc contracts, and structural constraints.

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
