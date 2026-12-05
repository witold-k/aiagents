use super::super::assertion_staging::stage_window_assertions;
use super::*;

#[test]
fn fenced_examples_supply_no_ownership_even_with_legacy_declaration_syntax() {
    let source = concat!(
        "## Messages from Controller\n",
        "```text\n",
        "B 100 200 # frequency\n",
        "parameter=400 # additional frequency\n",
        "Type: Controller\n",
        "実例 ⇢ Órbita\n",
        "```\n",
        "Type: Mixer\n",
        "Mix only when warm.\n",
    );
    for quote in [
        "B 100 200 # frequency\n",
        "parameter=400 # additional frequency\n",
        "Type: Controller\n",
        "実例 ⇢ Órbita\n",
    ] {
        let at = source.find(quote).unwrap();
        let fact = CandidateFact {
            statement: quote.trim().into(),
            segment_id: "S1".into(),
            evidence_quote: Some(quote.into()),
            source_byte_offset: Some(at),
            source_locator_ambiguous: false,
            entity: Default::default(),
            statement_byte_offset: None,
        };
        assert_eq!(
            resolve_fact_type_in_document(source, 0, source, &fact),
            Err(ResolutionFailure::NoSourceType)
        );
    }
    let (candidates, rejected) = stage_window_assertions(
        r#"{"facts":[{"statement":"Mix only when warm.","segment_id":"S9"}]}"#,
        source,
        0..source.len(),
        "window-0-candidate-",
        0,
    )
    .unwrap();
    assert_eq!(rejected.len(), 0);
    assert_eq!(
        resolve_fact_type_in_document(source, 0, source, &candidates[0].facts[0]),
        Ok("Mixer".into())
    );
}
