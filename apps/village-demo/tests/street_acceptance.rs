//! The street acceptance gates of the village redesign (ADR-0172): the street audit over the
//! placed town finds nothing, and the acceptance walk file keeps its shape.

use village_demo::tour::Tour;

#[test]
fn the_placed_town_passes_the_street_audit() {
    let (text, n) = village_demo::qa::street_audit();
    assert_eq!(n, 0, "{text}");
}

#[test]
fn the_acceptance_walk_is_a_long_ground_walk_at_eye_height() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/tour_street.ron");
    let tour = Tour::load(&path).expect("tour_street.ron loads");
    assert!(tour.keys.len() >= 140, "{} keys", tour.keys.len());
    let ground = tour.keys.iter().filter(|k| k.ground).count();
    assert!(ground * 100 >= tour.keys.len() * 85, "{ground} ground keys");
    assert!(
        tour.keys
            .iter()
            .filter(|k| k.ground)
            .all(|k| (k.eye[1] - 1.7).abs() < 1e-3)
    );
}
