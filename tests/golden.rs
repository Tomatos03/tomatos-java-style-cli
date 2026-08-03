use std::path::{Path, PathBuf};

use tomatos_java_style::checker::check_source;
use tomatos_java_style::{Config, format_source};

fn config() -> Config {
    Config::defaults()
}

/// Path of a fixture file stored under `tests/cases/<case>/<file>`.
///
/// Each case lives in its own directory. A formatting case has an
/// `input.java` and usually an `expected.java`; cases without an expected
/// output (e.g. checker-only cases) only carry input files. Cases with
/// multiple inputs use one file per input, e.g. `valid.java`/`invalid.java`.
fn fixture(case: &str, file: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/cases")
        .join(case)
        .join(file)
}

/// Reads a fixture file, panicking with its path when missing.
fn read_fixture(case: &str, file: &str) -> String {
    let path = fixture(case, file);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("failed to read fixture `{}`: {error}", path.display()))
}

fn input(case: &str) -> String {
    read_fixture(case, "input.java")
}

fn expected(case: &str) -> String {
    read_fixture(case, "expected.java")
}

/// Formats `input.java` and asserts the output matches `expected.java`.
fn format_case(case: &str, config: &Config) -> String {
    let output = format_source(&input(case), config)
        .expect("valid Java")
        .source;
    assert_eq!(
        output,
        expected(case),
        "case `{case}` produced unexpected output"
    );
    output
}

/// Formats `input.java` and asserts formatting the output again is a no-op.
fn assert_formats_and_idempotent(case: &str, config: &Config) -> String {
    let output = format_case(case, config);
    assert_eq!(
        format_source(&output, config)
            .expect("formatted Java")
            .source,
        output,
        "case `{case}` is not idempotent"
    );
    output
}

#[test]
fn uses_configured_indent_size() {
    assert_formats_and_idempotent(
        "uses_configured_indent_size",
        &Config::defaults().with_indent_size(Some(2)),
    );
}

#[test]
fn sorts_jdk_third_party_and_multiple_project_imports() {
    let config = Config::defaults().with_project_packages(vec![
        "com.cloudmall.*".to_owned(),
        "com.custom.*".to_owned(),
        "com.myJavaTeam.*".to_owned(),
    ]);
    assert_formats_and_idempotent(
        "sorts_jdk_third_party_and_multiple_project_imports",
        &config,
    );
}

#[test]
fn preserves_single_blank_line_after_package_without_imports() {
    assert_formats_and_idempotent(
        "preserves_single_blank_line_after_package_without_imports",
        &config(),
    );
}

#[test]
fn formats_target_method_javadocs() {
    format_case("formats_target_method_javadocs", &config());
}

#[test]
fn wraps_javadocs_using_configured_width() {
    let mut config = Config::defaults();
    config.javadoc_content_width = 50;
    let output = format_case("wraps_javadocs_using_configured_width", &config);
    let summary_lines = output
        .lines()
        .filter(|line| line.trim_start().starts_with("* "))
        .count();
    assert!(summary_lines >= 2);
}

#[test]
fn wraps_javadocs_by_content_width_with_cjk_and_protected_tokens() {
    let mut config = Config::defaults();
    config.javadoc_content_width = 40;
    let output = assert_formats_and_idempotent(
        "wraps_javadocs_by_content_width_with_cjk_and_protected_tokens",
        &config,
    );
    // javadoc-content-width 是“内容最大字符数”：除受保护的整体 token 外，每行内容不得超过宽度。
    for line in output.lines() {
        let Some(content) = line.trim_start().strip_prefix("* ") else {
            continue;
        };
        if content.is_empty() {
            continue;
        }
        let protected = !content.contains(' ') || content.starts_with("{@");
        assert!(
            content.chars().count() <= 40 || protected,
            "javadoc content line exceeds width: {line}"
        );
    }
    // 受保护 token 必须原样保留、不被拆开。
    for token in [
        "Supercalifragilisticexpialidocious",
        "{@link com.cloudmall.product.mapper.ProductSkuMapper#findAll}",
        "https://very.long.domain.example.com/path/to/page?query=someValue",
        "1.2.3-SNAPSHOT",
        "Map<String,List<Integer>>",
        "dev@example.com",
        "\"a long literal with spaces\"",
    ] {
        assert!(output.contains(token), "protected token was split: {token}");
    }
}

#[test]
fn removes_blank_lines_between_javadoc_and_method_annotations() {
    format_case(
        "removes_blank_lines_between_javadoc_and_method_annotations",
        &config(),
    );
}

#[test]
fn formats_javadocs_for_override_and_constructor_without_enforcing_them() {
    let config = config();
    let output = format_case(
        "formats_javadocs_for_override_and_constructor_without_enforcing_them",
        &config,
    );
    assert!(
        check_source(Path::new("A.java"), &output, &config)
            .iter()
            .all(|diagnostic| diagnostic.rule != "javadoc.contract")
    );
}

#[test]
fn checks_javadoc_contract() {
    let valid = read_fixture("checks_javadoc_contract", "valid.java");
    assert!(
        check_source(Path::new("A.java"), &valid, &config())
            .iter()
            .all(|diagnostic| diagnostic.rule != "javadoc.contract")
    );

    let invalid = read_fixture("checks_javadoc_contract", "invalid.java");
    let diagnostic = check_source(Path::new("A.java"), &invalid, &config())
        .into_iter()
        .find(|diagnostic| diagnostic.rule == "javadoc.contract")
        .expect("Javadoc contract diagnostic");
    assert_eq!(diagnostic.line, 6);
    assert!(diagnostic.message.contains("find(String)"));
    assert!(diagnostic.message.contains("missing @return"));
}

#[test]
fn checks_naming_conventions() {
    let valid = read_fixture("checks_naming_conventions", "valid.java");
    assert!(
        check_source(Path::new("A.java"), &valid, &config())
            .iter()
            .all(|diagnostic| !diagnostic.rule.starts_with("naming."))
    );

    let invalid = read_fixture("checks_naming_conventions", "invalid.java");
    let diagnostics = check_source(Path::new("A.java"), &invalid, &config());
    let rules = diagnostics
        .iter()
        .map(|diagnostic| diagnostic.rule.as_str())
        .collect::<Vec<_>>();
    for rule in [
        "naming.type",
        "naming.constant",
        "naming.field",
        "naming.method",
        "naming.param",
        "naming.local",
        "naming.enum",
    ] {
        assert!(rules.contains(&rule), "missing {rule}: {rules:?}");
    }
    let enum_diagnostic = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.rule == "naming.enum")
        .expect("enum suffix diagnostic");
    assert!(enum_diagnostic.message.contains("`Status`"));
    assert_eq!(enum_diagnostic.line, 14);
}

#[test]
fn does_not_flag_import_lookalikes_inside_text_blocks() {
    let source = r#"
class Example {
    String sql = """
        import java.util.*;
        import java.util.List;
        """;
}
"#;
    let rules = check_source(Path::new("A.java"), source, &config())
        .into_iter()
        .map(|diagnostic| diagnostic.rule)
        .collect::<Vec<_>>();
    assert!(
        !rules.iter().any(|rule| rule.starts_with("import.")),
        "text-block import lookalikes were flagged: {rules:?}"
    );
}

#[test]
fn flags_wildcard_imports() {
    let source = "import java.util.*;\nimport static java.util.Map.*;\n\nclass Example {}\n";
    let wildcards = check_source(Path::new("A.java"), source, &config())
        .into_iter()
        .filter(|diagnostic| diagnostic.rule == "import.wildcard")
        .collect::<Vec<_>>();
    assert_eq!(wildcards.len(), 2);
    assert_eq!(wildcards[0].line, 1);
}

#[test]
fn reports_unsorted_imports() {
    let source = "import java.util.List;\nimport java.io.File;\nimport static org.junit.Assert.assertTrue;\nimport com.cloudmall.Example;\n\nclass Example {}\n";
    let diagnostic = check_source(Path::new("A.java"), source, &config())
        .into_iter()
        .find(|diagnostic| diagnostic.rule == "import.order")
        .expect("import order diagnostic");
    assert_eq!(diagnostic.line, 1);
}

#[test]
fn accepts_sorted_imports() {
    let source = "import java.io.File;\nimport java.util.List;\nimport com.cloudmall.Example;\nimport static org.junit.Assert.assertTrue;\n\nclass Example {}\n";
    let diagnostics = check_source(Path::new("A.java"), source, &config());
    assert!(
        diagnostics
            .iter()
            .all(|diagnostic| diagnostic.rule != "import.order"
                && diagnostic.rule != "import.wildcard"),
        "sorted imports were flagged: {diagnostics:?}"
    );
}

#[test]
fn removes_unused_imports() {
    assert_formats_and_idempotent("removes_unused_imports", &config());
}

#[test]
fn keeps_import_mentioned_in_javadoc() {
    assert_formats_and_idempotent("keeps_import_mentioned_in_javadoc", &config());
}

#[test]
fn keeps_wildcard_imports() {
    assert_formats_and_idempotent("keeps_wildcard_imports", &config());
}

#[test]
fn removes_import_mentioned_only_in_strings() {
    assert_formats_and_idempotent("removes_import_mentioned_only_in_strings", &config());
}

#[test]
fn removes_all_unused_imports() {
    assert_formats_and_idempotent("removes_all_unused_imports", &config());
}

#[test]
fn formats_imports_and_basic_blocks() {
    assert_formats_and_idempotent("formats_imports_and_basic_blocks", &config());
}

#[test]
fn puts_annotations_on_sorted_separate_lines() {
    assert_formats_and_idempotent("puts_annotations_on_sorted_separate_lines", &config());
}

#[test]
fn removes_blank_lines_between_method_annotations_and_declaration() {
    format_case(
        "removes_blank_lines_between_method_annotations_and_declaration",
        &config(),
    );
}

#[test]
fn indents_members_after_blank_lines() {
    format_case("indents_members_after_blank_lines", &config());
}

#[test]
fn preserves_literal_contents_and_is_idempotent() {
    let output =
        assert_formats_and_idempotent("preserves_literal_contents_and_is_idempotent", &config());
    assert!(output.contains("a  b"));
    assert!(output.contains("line"));
}

#[test]
fn keeps_first_dot_on_receiver_for_aligned_chains() {
    format_case("keeps_first_dot_on_receiver_for_aligned_chains", &config());
}

#[test]
fn expands_long_method_chains() {
    format_case("expands_long_method_chains", &config());
}

#[test]
fn prefers_chain_alignment_over_argument_breaking() {
    assert_formats_and_idempotent("prefers_chain_alignment_over_argument_breaking", &config());
}

#[test]
fn uses_second_chain_layout_after_configured_width_is_exceeded() {
    let mut config = Config::defaults();
    config.line_width = 40;
    format_case(
        "uses_second_chain_layout_after_configured_width_is_exceeded",
        &config,
    );
}

#[test]
fn clamps_second_chain_alignment_for_short_chain_bases() {
    let mut config = Config::defaults();
    config.line_width = 5;
    format_case(
        "clamps_second_chain_alignment_for_short_chain_bases",
        &config,
    );
}

#[test]
fn aligns_chain_call_arguments_and_closing_parentheses() {
    let mut config = Config::defaults();
    config.line_width = 200;
    format_case(
        "aligns_chain_call_arguments_and_closing_parentheses",
        &config,
    );
}

#[test]
fn breaks_chain_link_arguments_aligned_with_dot_column() {
    let mut config = Config::defaults();
    config.line_width = 90;
    assert_formats_and_idempotent(
        "breaks_chain_link_arguments_aligned_with_dot_column",
        &config,
    );
}

#[test]
fn keeps_overlong_chain_argument_inline() {
    let mut config = Config::defaults();
    config.line_width = 90;
    assert_formats_and_idempotent("keeps_overlong_chain_argument_inline", &config);
}

#[test]
fn keeps_constructor_method_references() {
    assert_formats_and_idempotent("keeps_constructor_method_references", &config());
}

#[test]
fn keeps_grouping_by_arguments_in_chains() {
    let mut config = Config::defaults();
    config.line_width = 50;
    config.chain_argument_line_width = 90;
    assert_formats_and_idempotent("keeps_grouping_by_arguments_in_chains", &config);
}

#[test]
fn breaks_ternary_operators_and_keeps_empty_args() {
    assert_formats_and_idempotent("breaks_ternary_operators_and_keeps_empty_args", &config());
}

#[test]
fn keeps_receiver_dot_attached_in_binary() {
    let mut config = Config::defaults();
    config.line_width = 70;
    assert_formats_and_idempotent("keeps_receiver_dot_attached_in_binary", &config);
}

#[test]
fn stacks_annotated_parameter_lines() {
    let mut config = Config::defaults();
    config.line_width = 20;
    config.chain_argument_line_width = 40;
    assert_formats_and_idempotent("stacks_annotated_parameter_lines", &config);
}

#[test]
fn uniformly_stacks_annotated_parameters() {
    let mut config = Config::defaults();
    config.line_width = 50;
    config.chain_argument_line_width = 90;
    assert_formats_and_idempotent("uniformly_stacks_annotated_parameters", &config);
}

#[test]
fn stacks_parameter_annotations_deepest_fallback() {
    let mut config = Config::defaults();
    config.line_width = 8;
    config.chain_argument_line_width = 90;
    assert_formats_and_idempotent("stacks_parameter_annotations_deepest_fallback", &config);
}

#[test]
fn reports_mixed_chains_but_not_nested_chains() {
    let config = config();
    let mixed = read_fixture("reports_mixed_chains_but_not_nested_chains", "mixed.java");
    assert_eq!(
        check_source(Path::new("A.java"), &mixed, &config)
            .iter()
            .filter(|diagnostic| diagnostic.rule == "format.chain-mixed-expression")
            .count(),
        1
    );

    let nested = read_fixture("reports_mixed_chains_but_not_nested_chains", "nested.java");
    assert!(
        check_source(Path::new("A.java"), &nested, &config)
            .iter()
            .all(|diagnostic| diagnostic.rule != "format.chain-mixed-expression")
    );
}

#[test]
fn formats_builder_chains_by_general_chain_rules() {
    assert_formats_and_idempotent("formats_builder_chains_by_general_chain_rules", &config());
}

#[test]
fn keeps_ternary_mixed_chains_compact_like_checker() {
    let config = config();
    format_case("keeps_ternary_mixed_chains_compact_like_checker", &config);
    assert_eq!(
        check_source(
            Path::new("A.java"),
            &read_fixture(
                "keeps_ternary_mixed_chains_compact_like_checker",
                "input.java"
            ),
            &config,
        )
        .iter()
        .filter(|diagnostic| diagnostic.rule == "format.chain-mixed-expression")
        .count(),
        1
    );
}

#[test]
fn keeps_ternary_colon_spacing() {
    assert_formats_and_idempotent("keeps_ternary_colon_spacing", &config());
}

#[test]
fn attaches_javadoc_across_annotations_with_arbitrary_args() {
    format_case(
        "attaches_javadoc_across_annotations_with_arbitrary_args",
        &config(),
    );
}

#[test]
fn joins_else_catch_finally_to_closing_brace() {
    assert_formats_and_idempotent("joins_else_catch_finally_to_closing_brace", &config());
}

#[test]
fn normalizes_generic_spacing() {
    format_case("normalizes_generic_spacing", &config());
}

#[test]
fn normalizes_generic_method_type_arguments() {
    format_case("normalizes_generic_method_type_arguments", &config());
}

#[test]
fn keeps_wildcard_generics_and_binary_comparisons() {
    format_case("keeps_wildcard_generics_and_binary_comparisons", &config());
}

#[test]
fn separates_chains_across_statements_despite_assignment() {
    format_case(
        "separates_chains_across_statements_despite_assignment",
        &config(),
    );
}

#[test]
fn keeps_mixed_chains_compact_for_manual_refactor() {
    format_case("keeps_mixed_chains_compact_for_manual_refactor", &config());
}

#[test]
fn aligns_nested_multiline_calls() {
    assert_formats_and_idempotent("aligns_nested_multiline_calls", &config());
}

#[test]
fn removes_spaces_before_generic_closing_angles() {
    format_case("removes_spaces_before_generic_closing_angles", &config());
}

#[test]
fn formats_long_method_declarations_at_fixed_argument_indent() {
    assert_formats_and_idempotent(
        "formats_long_method_declarations_at_fixed_argument_indent",
        &config(),
    );
}

#[test]
fn reports_nested_call_depth_above_four() {
    let diagnostics = check_source(
        Path::new("A.java"),
        &read_fixture("reports_nested_call_depth_above_four", "input.java"),
        &config(),
    );
    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.rule == "format.nested-call-depth" && diagnostic.message.contains("maximum is 4")
    }));
}

#[test]
fn accepts_crlf_and_writes_lf() {
    let output = format_source(
        &read_fixture("accepts_crlf_and_writes_lf", "input.java"),
        &config(),
    )
    .expect("valid Java")
    .source;
    assert!(!output.contains('\r'));
    assert!(output.ends_with("}\n"));
}

#[test]
fn preserves_inline_line_comment_statements() {
    assert_formats_and_idempotent("preserves_inline_line_comment_statements", &config());
}

#[test]
fn aligns_preserved_line_comment_statements() {
    assert_formats_and_idempotent("aligns_preserved_line_comment_statements", &config());
}

#[test]
fn aligns_braces_in_preserved_line_comment_statements() {
    assert_formats_and_idempotent(
        "aligns_braces_in_preserved_line_comment_statements",
        &config(),
    );
}

#[test]
fn aligns_nested_braces_with_if_else() {
    assert_formats_and_idempotent("aligns_nested_braces_with_if_else", &config());
}

#[test]
fn aligns_nested_braces_with_anonymous_class() {
    assert_formats_and_idempotent("aligns_nested_braces_with_anonymous_class", &config());
}

#[test]
fn aligns_deeply_nested_braces() {
    assert_formats_and_idempotent("aligns_deeply_nested_braces", &config());
}

#[test]
fn aligns_nested_braces_with_try_catch() {
    assert_formats_and_idempotent("aligns_nested_braces_with_try_catch", &config());
}

#[test]
fn aligns_nested_braces_with_switch() {
    assert_formats_and_idempotent("aligns_nested_braces_with_switch", &config());
}

#[test]
fn preserves_text_block_braces_in_raw_statements() {
    assert_formats_and_idempotent("preserves_text_block_braces_in_raw_statements", &config());
}

#[test]
fn collapses_empty_method_bodies() {
    assert_formats_and_idempotent("collapses_empty_method_bodies", &config());
}

#[test]
fn collapses_comment_only_method_bodies() {
    assert_formats_and_idempotent("collapses_comment_only_method_bodies", &config());
}

#[test]
fn keeps_method_bodies_with_content_multiline() {
    assert_formats_and_idempotent("keeps_method_bodies_with_content_multiline", &config());
}

#[test]
fn keeps_empty_nested_blocks_inside_methods() {
    assert_formats_and_idempotent("keeps_empty_nested_blocks_inside_methods", &config());
}

#[test]
fn keeps_overlong_field_access_inline() {
    assert_formats_and_idempotent("keeps_overlong_field_access_inline", &config());
}

#[test]
fn wraps_assert_conditions_at_operators() {
    assert_formats_and_idempotent("wraps_assert_conditions_at_operators", &config());
}

#[test]
fn wraps_long_if_conditions_at_operators() {
    assert_formats_and_idempotent("wraps_long_if_conditions_at_operators", &config());
}

#[test]
fn wraps_mixed_precedence_binary_at_top_level() {
    assert_formats_and_idempotent("wraps_mixed_precedence_binary_at_top_level", &config());
}

#[test]
fn wraps_parenthesized_binary_flat() {
    assert_formats_and_idempotent("wraps_parenthesized_binary_flat", &config());
}

#[test]
fn wraps_binary_return_with_arithmetic() {
    assert_formats_and_idempotent("wraps_binary_return_with_arithmetic", &config());
}

#[test]
fn wraps_comparison_and_bitwise_operators() {
    assert_formats_and_idempotent("wraps_comparison_and_bitwise_operators", &config());
}

#[test]
fn keeps_binary_operators_inline_within_width() {
    assert_formats_and_idempotent("keeps_binary_operators_inline_within_width", &config());
}

#[test]
fn keeps_single_operation_binaries_inline() {
    let mut config = Config::defaults();
    config.line_width = 10;
    config.chain_argument_line_width = 90;
    assert_formats_and_idempotent("keeps_single_operation_binaries_inline", &config);
}

#[test]
fn breaks_else_if_conditions_inside_parentheses() {
    assert_formats_and_idempotent("breaks_else_if_conditions_inside_parentheses", &config());
}

#[test]
fn keeps_generic_method_calls_in_chains() {
    assert_formats_and_idempotent("keeps_generic_method_calls_in_chains", &config());
}

#[test]
fn aligns_generic_chain_dots_from_internal_first_dot() {
    assert_formats_and_idempotent(
        "aligns_generic_chain_dots_from_internal_first_dot",
        &config(),
    );
}

#[test]
fn keeps_lambda_inferred_parameters() {
    assert_formats_and_idempotent("keeps_lambda_inferred_parameters", &config());
}

#[test]
fn wraps_mixed_precedence_chain() {
    assert_formats_and_idempotent("wraps_mixed_precedence_chain", &config());
}

#[test]
fn wraps_ternary_binary_operands() {
    assert_formats_and_idempotent("wraps_ternary_binary_operands", &config());
}

#[test]
fn wraps_while_condition_at_operators() {
    assert_formats_and_idempotent("wraps_while_condition_at_operators", &config());
}

#[test]
fn wraps_for_condition_at_operators() {
    assert_formats_and_idempotent("wraps_for_condition_at_operators", &config());
}

#[test]
fn wraps_dowhile_condition_at_operators() {
    assert_formats_and_idempotent("wraps_dowhile_condition_at_operators", &config());
}

#[test]
fn wraps_lambda_binary_body() {
    assert_formats_and_idempotent("wraps_lambda_binary_body", &config());
}

#[test]
fn wraps_assignment_binary_operators() {
    assert_formats_and_idempotent("wraps_assignment_binary_operators", &config());
}

#[test]
fn wraps_binary_with_chain_operands() {
    assert_formats_and_idempotent("wraps_binary_with_chain_operands", &config());
}

#[test]
fn wraps_instanceof_pattern_binary() {
    assert_formats_and_idempotent("wraps_instanceof_pattern_binary", &config());
}

#[test]
fn keeps_binary_expression_within_boundary() {
    assert_formats_and_idempotent("keeps_binary_expression_within_boundary", &config());
}

#[test]
fn wraps_string_concat_operators() {
    assert_formats_and_idempotent("wraps_string_concat_operators", &config());
}

#[test]
fn formats_switch_expression_yield() {
    assert_formats_and_idempotent("formats_switch_expression_yield", &config());
}

#[test]
fn formats_records_and_sealed_interfaces() {
    assert_formats_and_idempotent("formats_records_and_sealed_interfaces", &config());
}

#[test]
fn formats_interfaces_extends_clause() {
    assert_formats_and_idempotent("formats_interfaces_extends_clause", &config());
}

#[test]
fn formats_annotation_arrays_with_nested_annotations() {
    assert_formats_and_idempotent(
        "formats_annotation_arrays_with_nested_annotations",
        &config(),
    );
}

#[test]
fn formats_interface_constants_with_text_blocks() {
    assert_formats_and_idempotent("formats_interface_constants_with_text_blocks", &config());
}

#[test]
fn keeps_paragraph_p_markers_idempotent() {
    assert_formats_and_idempotent("keeps_paragraph_p_markers_idempotent", &config());
}

#[test]
fn keeps_trailing_line_comments_on_enum_constants() {
    assert_formats_and_idempotent("keeps_trailing_line_comments_on_enum_constants", &config());
}

#[test]
fn formats_nested_generic_types() {
    assert_formats_and_idempotent("formats_nested_generic_types", &config());
}

#[test]
fn normalizes_generic_angle_spacing() {
    assert_formats_and_idempotent("normalizes_generic_angle_spacing", &config());
}

#[test]
fn keeps_line_comments_in_chains() {
    assert_formats_and_idempotent("keeps_line_comments_in_chains", &config());
}

#[test]
fn formats_comprehensive_stress() {
    assert_formats_and_idempotent("formats_comprehensive_stress", &config());
}

#[test]
fn wraps_bitwise_operator_variants() {
    assert_formats_and_idempotent("wraps_bitwise_operator_variants", &config());
}

#[test]
fn wraps_shift_operator_variants() {
    assert_formats_and_idempotent("wraps_shift_operator_variants", &config());
}

#[test]
fn wraps_relational_operator_variants() {
    assert_formats_and_idempotent("wraps_relational_operator_variants", &config());
}

#[test]
fn wraps_arithmetic_operator_variants() {
    assert_formats_and_idempotent("wraps_arithmetic_operator_variants", &config());
}
