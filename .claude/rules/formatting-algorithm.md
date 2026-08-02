
# Formatting Algorithm

## Two-Pass Rendering

`format_source()` in `formatter.rs` performs two-pass rendering to handle the chain layout decision:

### Pass 1: Tokenization & Analysis

1. **Normalize** newlines and validate syntax via tree-sitter
2. **Format Javadocs** (`normalize_javadocs`): replaces raw method Javadocs with formatted versions
3. **Sort imports** (`normalize_imports`): groups and sorts by JDK → 3rd-party → project (per `project-packages`)
4. **Lex** (`Lexer::lex`): tokenizes the source into a flat `Vec<Token>` with kinds: Word, Number, String, Character, TextBlock, LineComment, BlockComment, Symbol, BlankLine, AnnotationBreak
5. **Normalize annotations** (`normalize_annotations`): sorts annotations by text length, then lexicographically; each annotation on its own line
6. **Chain analysis**: builds `ChainInfo` (dot positions, chain ID) for method invocation chains; computes `mixed_chain_ids` (chains in binary/ternary expressions), `chain_groups` (per assignment grouping), `call_groups`
7. **Detect**: multiline calls, method declaration parens
8. **First render** (`Renderer::render`): produces layout with chains using aligned style by default

### Pass 2: Adaptive Chain Layout

If a chain exceeds `line_width` in the first render AND has ≥ 2 dots:
- The chain is re-rendered using the "each call independent" (`second`) layout
- The column for second-layout dots is: `min(statement_indent + 2*indent, receiver_line_column - 1)`
- If chain breaks don't change, the first render result is used directly

## Token Kinds

The `Lexer` produces a flat token stream from Java source:
- **Word**: identifiers, keywords (distinction not needed for formatting)
- **Number**: numeric literals
- **String**: `"..."` with escape handling, including multi-line `"..." +` continuations
- **Character**: `'...'` literals with escapes
- **TextBlock**: `"""..."""` — triple-quoted strings
- **LineComment**: `// ...` — runs to end of line
- **BlockComment**: `/* ... */` — can span multiple lines
- **Symbol**: everything else (operators, parens, braces, dots, commas, semicolons, etc.)
- **BlankLine**: consecutive blank lines (collapsed to one)
- **AnnotationBreak**: synthetic token marking annotation separators

## Renderer State Machine

The `Renderer` processes tokens maintaining:
- `indent`: current indentation level (in space count)
- `brace_depth`: brace nesting depth
- `bracket_depth`: array bracket nesting
- `paren_depth`: parenthesis nesting (for method call args)
- `generic_depth` + `generic_opens`: generic type parameter nesting (to normalize `<X>` spacing)
- `paren_modes`, `paren_indents`, `paren_argument_columns`: per-paren-call state stacks

## Chain Layout Decisions

Chains are detected by tracking `.` tokens in method invocations:
- `chain_infos()` builds chain structures from the token stream
- `chain_breaks()` determines which dots should force a new line
- `chain_groups()` groups chains that share an assignment expression
- For chains within binary/ternary expressions ("mixed chains"): kept compact (not expanded) as the checker will flag them for manual refactoring

## Independence of Chain Style Selection

Each assignment expression's chains independently choose between aligned and second style — one expression using second layout doesn't force others.
