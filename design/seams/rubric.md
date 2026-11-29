# The rubric seam

**Question.** What is the undertaking's self-description?

**Answer.** The rubric is one declaration: the pillars the undertaking holds itself to, their
weights and bars, the rules and roles it defines, and the words a person reads about them. A
template is checked as it loads, every user-visible word is a message key resolved by the template's
own catalog, the JSON Schema comes from the same Rust type, and the TypeScript comes from it too.
The person's chosen template is one setting in the store, not an entry.

There is no spec for this part. Its requirements are the design's own: ADR 0009 names it, and the
code's module documentation states what it refuses (`crates/rubric/src/lib.rs`). The consumer is
the Settings screen, which draws a form from the schema.

## Invariants

1. **One shape, three readers.** `Template` is the only shape; the JSON Schema comes from
   `schemars`, the TypeScript from `ts_rs`, and the reviewer's question from `Pillar::question`.
   Held by `the_shape_of_the_schema_is_kept` and
   `c_generated_types_the_typescript_in_the_repo_matches_the_cores_types`
   (`crates/rubric/tests/generated_types.rs`).
2. **A template loads only if each pillar's weight is 0 to 100, every pillar, rule, and role id is
   distinct, every role serves a pillar the template has, and every field is one the shape names.**
   Held by `a_weight_over_the_bar_is_refused_with_the_pillar`, `a_pillar_named_twice_is_refused`,
   `a_role_serving_no_pillar_is_refused`, `a_rule_named_twice_is_refused`, and
   `a_field_the_shape_does_not_name_is_refused` (`crates/rubric/tests/rubric.rs`).
3. **Every word a person reads is a key, and every key resolves in the template's catalog.** Held by
   `every_word_the_schema_shows_is_a_key_and_not_english`,
   `a_key_resolves_to_its_word_and_a_missing_key_shows_itself`, and
   `a_template_with_no_word_for_its_key_is_refused_with_the_key`.
4. **A missing key shows as the key itself, never as English.** `Catalog::resolve` returns the key;
   held by `a_key_resolves_to_its_word_and_a_missing_key_shows_itself`.
5. **A catalog is an object of lines, and a counted phrase resolves to its `other` form.** Held by
   `a_catalog_that_is_not_an_object_of_lines_is_refused`,
   `the_catalog_dots_its_nested_keys_and_keeps_every_leaf`, and
   `a_counted_phrase_resolves_to_its_other_form`.
6. **The shipped template loads, its weights sum to one hundred, and ISO/IEC 25010 keeps its nine
   characteristics.** Held by `the_shipped_template_loads_with_its_catalog`,
   `the_weights_sum_to_a_hundred`, and `iso_25010_has_the_nine_characteristics_it_names`.
7. **The person's template is a setting, not an entry.** Held by `the_row_is_a_setting_and_not_an_entry`,
   `the_template_id_comes_back_equal_to_the_one_kept_and_a_later_one_replaces_it`, and
   `a_store_that_never_kept_a_template_answers_none`.
8. **A direction outside `ltr` and `rtl` is not known, and is reported rather than thrown.** Held by
   `a_direction_outside_ltr_and_rtl_is_not_known`.

## Illegal states and their mechanism

| illegal state | the mechanism that makes it unrepresentable or refused |
|---|---|
| a weight over 100 | `Template`'s loader returns `Refused::Weight` with the pillar's id |
| a pillar, rule, or role named twice | the loader returns `Refused::Twice`; the set is built as it checks |
| a role that serves no pillar in the template | the loader returns `Refused::Role` |
| a field the shape does not name | `serde(deny_unknown_fields)` and `schemars(deny_unknown_fields)` |
| a visible word written as English | the schema's descriptions and titles are keys; `every_word_the_schema_shows_is_a_key_and_not_english` |
| a key the catalog does not resolve | `Catalog::resolve` answers the key itself; loading a template with a catalog refuses it |
| a catalog that is not an object of lines | `Catalog::from_json` returns `Refused::Shape` |
| a template kept as history | it is a setting (`rubric::keep`), so it holds now and leaves no entry |
| a schema that drifts from the Rust shape | `the_shape_of_the_schema_is_kept` |

## Failure classes and their oracle

| failure class | oracle |
|---|---|
| a template breaks its shape | the `Refused` cases in `crates/rubric/tests/rubric.rs`, each naming the place |
| a key has no word | the loader's refusal, and `resolve` returning the key |
| the schema changes | the kept schema snapshot |
| the TypeScript changes | the generated-types check, rewritten with `THREAD_FLOW_WRITE_TYPES=1` |
| a kept template id is blank or holds a space | `an_id_the_shape_refuses_is_not_kept` |
| a store that keeps no setting | the port's default; `a_store_that_never_kept_a_template_answers_none` |

## Non-goals

- No scoring, no verdict, and no gate in the core. The rubric describes the undertaking; it does not
  judge a card.
- No model call and no prompt text. A reviewer's prompt asks the pillar's question; the wording
  belongs to the template.
- No English in the schema. Every word a person reads is a key, and the catalog holds the words.
- No screen. The Settings screen draws the form from the schema; `screens` owns what a person sees.
- No persistence shape. A template is a setting, so the shape does not change when one is added.

## Checks

| check | what it holds |
|---|---|
| `cargo xtask test rubric` | the template loader, the catalog, the shipped ISO/IEC 25010 template, and the store setting |
| the kept schema snapshot | the shape the Settings screen draws |
| `c_generated_types_the_typescript_in_the_repo_matches_the_cores_types` | the TypeScript copy of the shape |
| `cargo xtask check` | the full run, including coverage and the mutation check |

No check holds that the service and the domain stay free of a quality model: that a card's finding
names a pillar only as an opaque id. Proposal: a lint that refuses the word `pillar` and the rubric
crate in `crates/service` and `crates/domain`, or a test that the service's finding type has no
rubric field.
