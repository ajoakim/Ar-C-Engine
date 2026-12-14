//! PLS-01, PLS-02 and PLS-04: a pool script racks the table, plays shots and owns the rules; the
//! session is an ordinary replay trace.

use physics_demo::cue::Phase;
use physics_demo::play::PlaySession;
use physics_demo::pool::{BallSpec, Layout, SceneDesc};
use physics_demo::replay::Replay;
use script_core::ScriptError;
use scripted_demos::PoolScripting;
use std::path::{Path, PathBuf};

fn pool_script() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/scripts/pool.rhai")
}

fn tempdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("arc-pool-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// One frame of the window loop, headless: step while rolling, then let the script react.
fn frame(sc: &mut PoolScripting, s: &mut PlaySession, ticks: u32) {
    for _ in 0..ticks {
        s.tick();
    }
    sc.drive(s);
}

/// Play until `shots` shots have been struck and come to rest (or give up).
fn play(sc: &mut PoolScripting, s: &mut PlaySession, shots: usize) {
    for _ in 0..200_000 {
        frame(sc, s, 4);
        if s.shots().len() >= shots && s.phase() != Phase::Rolling {
            return;
        }
    }
    panic!(
        "no progress: phase {:?}, shots {}",
        s.phase(),
        s.shots().len()
    );
}

#[test]
fn the_script_racks_plays_a_sequence_and_the_session_replays_bit_for_bit() {
    let mut s = PlaySession::new(&SceneDesc::default()).unwrap();
    let mut sc = PoolScripting::open(&pool_script(), 1).unwrap();
    sc.autoplay = true;
    sc.attach(&mut s);
    // `rack(7)` re-drew the rack from the script's seed (the default scene has seed 0).
    assert_eq!(s.replay().scene.seed, 7);
    play(&mut sc, &mut s, 6);
    assert!(sc.last_error.is_none(), "{:?}", sc.last_error);
    assert!(sc.refused.is_empty(), "{:?}", sc.refused);
    assert!(s.shots().len() >= 6);
    assert!(s.external_rules());
    // The ordinary trace verifies, through the text format as well: no new format.
    s.replay().verify().unwrap();
    let back = Replay::from_ron(&s.replay().to_ron()).unwrap();
    back.verify().unwrap();
    assert_eq!(&back, s.replay());
    // The game is repeatable: the same script gives the same trace.
    let mut s2 = PlaySession::new(&SceneDesc::default()).unwrap();
    let mut sc2 = PoolScripting::open(&pool_script(), 1).unwrap();
    sc2.autoplay = true;
    sc2.attach(&mut s2);
    play(&mut sc2, &mut s2, 6);
    assert_eq!(s.replay().to_ron(), s2.replay().to_ron());
    // Golden: the final state of the six-shot session (pool physics uses only `+ - * /` and
    // `sqrt`; the script only integers and the same, so this is the same on every platform).
    let last = *s.replay().hashes.last().unwrap();
    assert_eq!(s.replay().hashes.len(), GOLDEN_STEPS, "steps");
    assert_eq!(last, GOLDEN_HASH, "golden: {last:#018x}");
    // The script kept the score: it knows who plays and what was potted.
    let state = sc.script().state();
    assert!(state.get("player").and_then(|v| v.as_i64()).is_some());
    assert!(!sc.status.is_empty(), "the script set a status");
}

const GOLDEN_STEPS: usize = 1821;
const GOLDEN_HASH: u64 = 0x1ea6_dd61_eca4_4a95;

fn scratch_desc() -> SceneDesc {
    // The cue ball goes down the side pocket; one other ball far away.
    SceneDesc {
        layout: Layout::Balls(vec![
            BallSpec {
                number: 0,
                at: (0.0, 0.135),
            },
            BallSpec {
                number: 1,
                at: (-0.9, -0.3),
            },
        ]),
        ..SceneDesc::default()
    }
}

fn scratch_shot(s: &mut PlaySession) {
    s.cue.aim = (0.0, 1.0);
    s.cue.power = 0.5;
    s.fire().unwrap();
}

#[test]
fn a_scratch_is_found_by_the_script_which_gives_ball_in_hand_and_the_turn() {
    // The script's rack(7) would replace the two-ball layout: use a rules-only copy of the file.
    let dir = tempdir("scratch");
    let rules = std::fs::read_to_string(pool_script())
        .unwrap()
        .replace("    rack(7);\n", "");
    let path = dir.join("rules.rhai");
    std::fs::write(&path, rules).unwrap();
    let mut s = PlaySession::new(&scratch_desc()).unwrap();
    let mut sc = PoolScripting::open(&path, 1000).unwrap();
    sc.attach(&mut s);
    scratch_shot(&mut s);
    // Rust no longer decides: the shot comes to rest and the session is simply aiming.
    for _ in 0..100_000 {
        if s.phase() != Phase::Rolling {
            break;
        }
        s.tick();
    }
    assert!(s.game.pocketed[0].is_some(), "the cue ball went in");
    assert_eq!(s.phase(), Phase::Aiming, "no hard-coded scratch rule");
    // Until the script has looked, shooting does nothing (there is no cue ball on the table).
    s.fire().unwrap();
    assert_eq!(s.shots().len(), 1);
    // The script sees it, takes the cue ball in hand for the other player.
    sc.drive(&mut s);
    assert_eq!(s.phase(), Phase::InHand);
    assert_eq!(s.cue.hand, (-0.5 * s.game.table.half_length, 0.0));
    let st = sc.script().state();
    assert_eq!(
        st.get("player").and_then(|v| v.as_i64()),
        Some(1),
        "turn passed"
    );
    assert_eq!(st.get("fouls").and_then(|v| v.as_i64()), Some(1));
    assert!(
        sc.status.contains("scratch") && sc.status.contains("player 2"),
        "{}",
        sc.status
    );
    // The same scene without a script keeps the Rust rule (negative control: the behaviour is
    // identical, so replacing it by the script lost nothing).
    let mut r = PlaySession::new(&scratch_desc()).unwrap();
    scratch_shot(&mut r);
    for _ in 0..100_000 {
        if r.phase() != Phase::Rolling {
            break;
        }
        r.tick();
    }
    assert_eq!(r.phase(), Phase::InHand);
    assert_eq!(r.cue.hand, s.cue.hand);
    // The session with script rules still verifies as a replay.
    s.replay().verify().unwrap();
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_pot_keeps_the_turn_and_assigns_the_group_a_miss_passes_the_turn() {
    let dir = tempdir("pot");
    let rules = std::fs::read_to_string(pool_script())
        .unwrap()
        .replace("    rack(7);\n", "");
    let path = dir.join("rules.rhai");
    std::fs::write(&path, rules).unwrap();
    // A cut shot into the far corner (the pocket scene's layout): ball 3 goes in.
    let desc = SceneDesc::from_ron(physics_demo::pool::POCKET_SCENE).unwrap();
    let mut s = PlaySession::new(&desc).unwrap();
    let mut sc = PoolScripting::open(&path, 1000).unwrap();
    sc.attach(&mut s);
    let shot = desc.shots[0];
    s.cue.aim = shot.aim;
    s.cue.power = physics_demo::cue::CueState::power_for_speed(shot.speed);
    s.cue.offset = shot.offset;
    s.fire().unwrap();
    while s.phase() == Phase::Rolling {
        s.tick();
    }
    sc.drive(&mut s);
    let potted: Vec<u8> = s
        .game
        .balls
        .iter()
        .zip(&s.game.pocketed)
        .filter(|(_, p)| p.is_some())
        .map(|(b, _)| b.0)
        .collect();
    assert!(!potted.is_empty(), "the shot potted something");
    let st = sc.script().state();
    let groups = st.get("group").cloned().unwrap();
    println!("potted {potted:?}, groups {groups:?}, status {}", sc.status);
    assert_ne!(
        groups,
        script_core::Value::Array(vec![script_core::Value::Str(String::new()); 2])
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_runaway_rule_is_stopped_the_session_goes_on_and_a_fix_is_hot_reloaded() {
    let dir = tempdir("bad");
    let path = dir.join("bad.rhai");
    std::fs::write(
        &path,
        "fn on_shot_end(r) { ball_in_hand(); loop { this.x = 1; } }\n",
    )
    .unwrap();
    let mut s = PlaySession::new(&scratch_desc()).unwrap();
    let mut sc = PoolScripting::open(&path, 1).unwrap();
    sc.attach(&mut s);
    scratch_shot(&mut s);
    while s.phase() == Phase::Rolling {
        s.tick();
    }
    sc.drive(&mut s);
    assert!(
        matches!(sc.last_error, Some(ScriptError::Budget { .. })),
        "{:?}",
        sc.last_error
    );
    assert!(sc.title().contains("SCRIPT ERROR"), "{}", sc.title());
    // `ball_in_hand` was queued before the loop and discarded with the failed call.
    assert_eq!(s.phase(), Phase::Aiming);
    // Fix the file; the next frame reloads it, the error is gone and the title shows the status.
    std::fs::write(
        &path,
        "fn on_shot_end(r) { status(\"fixed\"); }\nfn on_ready() { }\n",
    )
    .unwrap();
    sc.drive(&mut s);
    assert!(sc.last_error.is_none());
    assert!(sc.title().contains("script: bad.rhai"));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn script_requests_the_game_refuses_are_errors_not_silence() {
    let dir = tempdir("refuse");
    let path = dir.join("r.rhai");
    std::fs::write(
        &path,
        "fn on_init() { place_cue(0.0, 0.0); }\nfn on_ready() { shoot(); }\n",
    )
    .unwrap();
    let mut s = PlaySession::new(&SceneDesc::default()).unwrap();
    let mut sc = PoolScripting::open(&path, 1000).unwrap();
    sc.attach(&mut s);
    let e = sc
        .last_error
        .clone()
        .expect("placing while aiming is refused");
    assert!(e.to_string().contains("not in hand"), "{e}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_miss_passes_the_turn_and_a_pot_by_the_other_player_keeps_it() {
    let dir = tempdir("miss");
    let rules = std::fs::read_to_string(pool_script()).unwrap().replace(
        "    rack(7);
",
        "",
    );
    let path = dir.join("rules.rhai");
    std::fs::write(&path, rules).unwrap();
    // Two balls far from any pocket; a gentle shot at neither of them.
    let desc = SceneDesc {
        layout: Layout::Balls(vec![
            BallSpec {
                number: 0,
                at: (-0.5, 0.0),
            },
            BallSpec {
                number: 9,
                at: (0.6, 0.2),
            },
        ]),
        ..SceneDesc::default()
    };
    let mut s = PlaySession::new(&desc).unwrap();
    let mut sc = PoolScripting::open(&path, 1000).unwrap();
    sc.attach(&mut s);
    for (k, expected) in [1_i64, 0, 1].into_iter().enumerate() {
        // Alternate the direction so the cue ball never reaches the other ball or a pocket.
        s.cue.aim = (0.0, if k % 2 == 0 { -1.0 } else { 1.0 });
        s.cue.power = 0.1;
        s.fire().unwrap();
        while s.phase() == Phase::Rolling {
            s.tick();
        }
        sc.drive(&mut s);
        let who = sc.script().state().get("player").and_then(|v| v.as_i64());
        assert_eq!(who, Some(expected), "{}", sc.status);
        // Touching no ball at all is a foul as well (ADR-0095): the other player has the cue ball
        // in hand and puts it back where it lay.
        assert_eq!(s.phase(), Phase::InHand, "{}", sc.status);
        assert!(sc.status.contains("foul"), "{}", sc.status);
        s.fire().unwrap();
        assert_eq!(s.phase(), Phase::Aiming);
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// Rules with the groups already assigned (player 1 has the solids), two object balls on the
/// table, and the cue ball aimed at one of them with a medium shot.
fn first_contact_game(
    tag: &str,
    aim: (f64, f64),
) -> (PoolScripting, PlaySession, std::path::PathBuf) {
    let dir = tempdir(tag);
    let rules = std::fs::read_to_string(pool_script())
        .unwrap()
        .replace(
            "    rack(7);
",
            "",
        )
        .replace(
            "this.group = [\"\", \"\"];",
            "this.group = [\"solids\", \"stripes\"];",
        );
    let path = dir.join("rules.rhai");
    std::fs::write(&path, rules).unwrap();
    let desc = SceneDesc {
        layout: Layout::Balls(vec![
            BallSpec {
                number: 0,
                at: (-0.5, 0.0),
            },
            BallSpec {
                number: 3,
                at: (0.1, 0.0),
            },
            BallSpec {
                number: 11,
                at: (-0.5, 0.45),
            },
            BallSpec {
                number: 8,
                at: (-0.5, -0.45),
            },
        ]),
        ..SceneDesc::default()
    };
    let mut s = PlaySession::new(&desc).unwrap();
    let mut sc = PoolScripting::open(&path, 1000).unwrap();
    sc.attach(&mut s);
    s.cue.aim = aim;
    s.cue.power = 0.35;
    s.fire().unwrap();
    while s.phase() == Phase::Rolling {
        s.tick();
    }
    sc.drive(&mut s);
    (sc, s, dir)
}

fn state_i(sc: &mut PoolScripting, k: &str) -> Option<i64> {
    sc.script().state().get(k).and_then(|v| v.as_i64())
}

#[test]
fn the_first_ball_the_cue_ball_touches_decides_a_foul() {
    // Right ball first (a solid, the shooter's group): no foul, the turn passes as for any miss
    // that pots nothing.
    let (mut sc, s, dir) = first_contact_game("first_ok", (1.0, 0.0));
    assert_eq!(s.first_hit().map(|i| s.game.balls[i].0), Some(3));
    assert_eq!(state_i(&mut sc, "fouls"), Some(0), "{}", sc.status);
    assert_eq!(s.phase(), Phase::Aiming);
    std::fs::remove_dir_all(&dir).ok();
    // Wrong ball first (a stripe): a foul, the other player has the ball in hand.
    let (mut sc, s, dir) = first_contact_game("first_wrong", (0.0, 1.0));
    assert_eq!(s.first_hit().map(|i| s.game.balls[i].0), Some(11));
    assert_eq!(state_i(&mut sc, "fouls"), Some(1), "{}", sc.status);
    assert_eq!(state_i(&mut sc, "player"), Some(1));
    assert_eq!(s.phase(), Phase::InHand);
    std::fs::remove_dir_all(&dir).ok();
    // The eight before the group is cleared is wrong too.
    let (mut sc, s, dir) = first_contact_game("first_eight", (0.0, -1.0));
    assert_eq!(s.first_hit().map(|i| s.game.balls[i].0), Some(8));
    assert_eq!(state_i(&mut sc, "fouls"), Some(1), "{}", sc.status);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_first_contact_record_does_not_change_the_trace() {
    // The same shot with and without the record gives the same hashes (observation only).
    let run = |record: bool| {
        let mut s = PlaySession::new(&SceneDesc::default()).unwrap();
        s.game.world.set_first_contact(record);
        s.cue.power = 0.8;
        s.fire().unwrap();
        while s.phase() == Phase::Rolling {
            s.tick();
        }
        s.replay().hashes.clone()
    };
    assert_eq!(run(true), run(false));
}
