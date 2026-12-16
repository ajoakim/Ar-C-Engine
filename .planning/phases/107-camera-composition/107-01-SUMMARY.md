# Phase 107: Camera composition

Done. Every shot audited against the reference photographs and re-aimed (square, street, church, mill, bridge, lane, aerial); the prop positions moved from build.rs into `world::{LAMPS, CAFE, CRATES, pots, props}` so a CPU test can see them; `no_shot_has_a_prop_or_wall_in_front_of_the_lens` fails a prop within 1.5 m of the lens, a prop in the middle of the frame within 8 m, a camera in a wall and a wall within 3 m ahead (close-up shots exempt). The tree clearing follows the tour camera too, so a `--tour` picture is not behind a tree.
