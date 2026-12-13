//! SOL-02: the ron-loadable `MaterialTable`.

use physics_core::{MaterialId, MaterialTable, PhysicsError};

const TABLE: &str = r#"(
    materials: ["cloth", "ball", "rubber"],
    default: (static_friction: 0.5, kinetic_friction: 0.4, restitution: 0.2, restitution_fast: 0.2),
    pairs: [
        (a: "ball", b: "cloth", props: (static_friction: 0.3, kinetic_friction: 0.2, restitution: 0.1, restitution_fast: 0.1, rolling_resistance: 0.01, spin_friction: 0.02)),
        (a: "rubber", b: "ball", props: (static_friction: 0.2, kinetic_friction: 0.15, restitution: 0.95, restitution_fast: 0.7, restitution_speed: 3.0)),
    ],
)"#;

#[test]
fn a_table_loads_from_ron_and_lookup_is_symmetric() {
    let t = MaterialTable::from_ron(TABLE).unwrap();
    let (cloth, ball, rubber) = (
        t.id("cloth").unwrap(),
        t.id("ball").unwrap(),
        t.id("rubber").unwrap(),
    );
    assert_eq!(
        (cloth, ball, rubber),
        (MaterialId(0), MaterialId(1), MaterialId(2))
    );
    assert_eq!(t.pair(ball, cloth), t.pair(cloth, ball));
    assert_eq!(t.pair(ball, cloth).kinetic_friction, 0.2);
    assert_eq!(t.pair(ball, cloth).rolling_resistance, 0.01);
    assert_eq!(t.pair(rubber, ball).restitution_speed, 3.0);
    // Unlisted pairs use the default, and an unknown id does too.
    assert_eq!(t.pair(cloth, rubber).kinetic_friction, 0.4);
    assert_eq!(t.pair(MaterialId(9), cloth), t.default);
    assert_eq!(t.id("wood"), None);
}

#[test]
fn restitution_runs_from_the_slow_to_the_fast_value() {
    let t = MaterialTable::from_ron(TABLE).unwrap();
    let p = t.pair(t.id("rubber").unwrap(), t.id("ball").unwrap());
    assert!((p.restitution_at(0.0) - 0.95).abs() < 1e-12);
    assert!(
        (p.restitution_at(3.0) - 0.825).abs() < 1e-12,
        "half way at the speed scale"
    );
    assert!((p.restitution_at(1e9) - 0.7).abs() < 1e-6);
    let mut last = 1.0;
    for v in [0.0, 0.5, 1.0, 2.0, 5.0, 20.0] {
        let e = p.restitution_at(v);
        assert!(e <= last && (0.7..=0.95).contains(&e));
        last = e;
    }
}

#[test]
fn bad_tables_are_rejected_with_a_reason() {
    let bad = |s: &str| matches!(MaterialTable::from_ron(s), Err(PhysicsError::Material(_)));
    assert!(bad("not ron"));
    assert!(bad(r#"(materials: [])"#));
    assert!(bad(r#"(materials: ["a", "a"])"#));
    assert!(bad(
        r#"(materials: ["a"], pairs: [(a: "a", b: "z", props: ())])"#
    ));
    assert!(bad(
        r#"(materials: ["a", "b"], pairs: [(a: "a", b: "b", props: ()), (a: "b", b: "a", props: ())])"#
    ));
    assert!(bad(r#"(materials: ["a"], default: (restitution: 1.5))"#));
    assert!(bad(
        r#"(materials: ["a"], default: (static_friction: 0.1, kinetic_friction: 0.5))"#
    ));
    assert!(bad(
        r#"(materials: ["a"], default: (restitution_speed: 0.0))"#
    ));
    assert!(MaterialTable::from_ron("()").is_ok(), "all defaults");
}
