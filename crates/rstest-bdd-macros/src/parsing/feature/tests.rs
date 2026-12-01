//! Tests for feature parsing utilities.

#[path = "missing_examples_tests.rs"]
mod missing_examples_tests;
#[path = "step_extraction_tests.rs"]
mod step_extraction_tests;
#[path = "support.rs"]
mod support;

use gherkin::StepType;
use rstest::rstest;
use support::{FeatureBuilder, RuleBuilder, StepBuilder};

use super::*;

#[rstest]
#[case(
    "../rstest-bdd/tests/features/macros/does_not_exist.feature",
    "feature file not found"
)]
#[case(
    "../rstest-bdd/tests/features/macros/empty.feature",
    "failed to parse feature file"
)]
#[case("../rstest-bdd/tests/features/macros", "feature path is not a file")]
fn errors_when_feature_fails(#[case] rel_path: &str, #[case] expected_snippet: &str) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(rel_path);
    let Err(err) = parse_and_load_feature(&path) else {
        panic!("expected failure for feature path: {rel_path}");
    };
    assert!(err.to_string().contains(expected_snippet));
}

#[test]
fn reports_requested_index_and_available_count_on_oob() {
    let feature = FeatureBuilder::new("demo").with_scenario(
        "only",
        vec![StepBuilder::new(StepType::Given, "step").build()],
    );

    let Err(err) = extract_scenario_steps(&feature.build(), Some(2)) else {
        panic!("expected scenario extraction to fail for out of range index");
    };

    let err = err.to_string();
    assert!(
        err.contains("scenario index out of range: 2 (available: 1)"),
        "error should report index and count, got: {err}",
    );
}

#[test]
fn caches_features_by_path() {
    use std::io::Write;

    use tempfile::NamedTempFile;
    super::clear_feature_cache();
    let mut tf = NamedTempFile::new().expect("create temp feature");
    write!(
        tf,
        "Feature: cache
Scenario: demo
  Given step
"
    )
    .expect("write feature");
    let path = tf.path().to_path_buf();
    let first = parse_and_load_feature(&path).expect("first parse");
    // Close deletes the file; cached read must still succeed
    tf.close().expect("close temp feature");
    let second = parse_and_load_feature(&path).expect("cached parse");
    assert_eq!(first.name, second.name, "cached feature name differs");
    assert_eq!(
        first.scenarios.len(),
        second.scenarios.len(),
        "cached feature scenarios differ",
    );
    assert_eq!(
        first.scenarios.iter().map(|s| &s.name).collect::<Vec<_>>(),
        second.scenarios.iter().map(|s| &s.name).collect::<Vec<_>>(),
        "cached feature scenario names differ",
    );
}

#[test]
fn merges_rule_tags_into_base_tags() {
    let rule = RuleBuilder::new("rule", 10)
        .with_tags(&["@rule"])
        .with_scenario(
            "run",
            vec![StepBuilder::new(StepType::Given, "step").build()],
            20,
        )
        .build();

    let feature = FeatureBuilder::new("demo")
        .with_tags(&["@feature"])
        .with_rule(rule)
        .build();

    let data = extract_scenario_steps(&feature, None).expect("rule scenario should extract");
    assert_eq!(data.tags, vec!["@feature", "@rule"]);
}

#[test]
fn rule_background_and_tags_from_parsed_feature() {
    let input = r#"@feature
Feature: rule background
  Background:
    Given feature setup

  @rule
  Rule: rule
    Background:
      Given rule setup

    @scenario
    Scenario: run
      When action
"#;

    let feature = Feature::parse(input, GherkinEnv::default()).expect("feature should parse");
    let data = extract_scenario_steps(&feature, None).expect("rule scenario should extract");

    assert_eq!(
        data.steps
            .iter()
            .map(|step| step.text.as_str())
            .collect::<Vec<_>>(),
        vec!["feature setup", "rule setup", "action"],
    );
    assert_eq!(data.tags, vec!["@feature", "@rule", "@scenario"]);
}

#[test]
fn top_level_scenario_does_not_inherit_rule_background() {
    let input = r#"@feature
Feature: mixed
  Scenario: top
    Given top step

  @rule
  Rule: rule
    Background:
      Given rule setup

    @scenario
    Scenario: nested
      When rule action
"#;

    let feature = Feature::parse(input, GherkinEnv::default()).expect("feature should parse");

    let top = extract_scenario_steps(&feature, Some(0)).expect("top-level scenario should extract");
    assert_eq!(
        top.steps
            .iter()
            .map(|step| step.text.as_str())
            .collect::<Vec<_>>(),
        vec!["top step"],
    );
    assert_eq!(top.tags, vec!["@feature"]);

    let nested = extract_scenario_steps(&feature, Some(1)).expect("rule scenario should extract");
    assert_eq!(
        nested
            .steps
            .iter()
            .map(|step| step.text.as_str())
            .collect::<Vec<_>>(),
        vec!["rule setup", "rule action"],
    );
    assert_eq!(nested.tags, vec!["@feature", "@rule", "@scenario"]);
}

#[cfg(feature = "compile-time-validation")]
#[test]
/// `ParsedStep` equality ignores span differences.
fn parsed_step_equality_ignores_span() {
    let a = ParsedStep {
        keyword: crate::StepKeyword::Given,
        text: "step".into(),
        docstring: None,
        table: None,
        #[cfg(feature = "compile-time-validation")]
        span: proc_macro2::Span::call_site(),
    };
    let mut b = a.clone();
    b.span = proc_macro2::Span::mixed_site();
    assert_eq!(a, b, "spans differ but equality should ignore them");

    let c = ParsedStep {
        keyword: crate::StepKeyword::When,
        ..a
    };
    assert_ne!(b, c, "different keywords must not be equal");
}
