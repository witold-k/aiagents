// SPDX-License-Identifier: Apache-2.0
use super::*;

#[test]
fn shared_dependency_chains_are_deduplicated_and_never_promoted_to_direct_citations() {
    let rows = json!({"local":{},"syntax":{"requires":["local"]},"one":{"requires":["syntax","local"]},"other":{"requires":["one"]},"unrelated":{"requires":["unrelated"]}});
    let direct = BTreeSet::from(["local"]);
    assert_eq!(
        dependencies(&rows, &direct),
        BTreeSet::from(["one", "other", "syntax"])
    );
    assert_eq!(intersect([10, 14], [14, 20]), None);
    assert_eq!(intersect([10, 14], [12, 20]), Some([12, 14]));
}
