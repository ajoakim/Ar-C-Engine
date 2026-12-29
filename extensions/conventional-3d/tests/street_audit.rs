//! The street-kit audit (village redesign, step 0): every check of `kit::audit::registry()` over
//! every subject the work packages register. Each package adds its checks and subjects in its own
//! module, never here, so this file does not change after step 0.

use conventional_3d::kit::audit::{registry, run, subjects};

#[test]
fn every_registered_subject_passes_every_registered_check() {
    let findings = run(&subjects(), &registry());
    assert!(
        findings.is_empty(),
        "street audit:\n{}",
        findings
            .iter()
            .map(|(who, f)| format!("{who}: {} {}", f.rule, f.what))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn the_generic_rules_are_registered() {
    let rules: Vec<_> = registry().iter().map(|c| c.rule).collect();
    for r in ["COPLANAR", "R4", "R5", "R16", "R32", "F", "R1"] {
        assert!(rules.contains(&r), "{r} missing from the registry");
    }
}
