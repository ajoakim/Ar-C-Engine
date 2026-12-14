//! A played pool session without a window (Phase 66, AIM-04 and AIM-05; ADR-0082).
//!
//! `PlaySession` owns the game, the cue and the record of what was played. Every strike is
//! appended to a `SceneDesc` as `Shot` data and every step of a rolling shot adds a state hash, so
//! at any moment between shots `replay()` is a trace that `Replay::verify` reproduces bit for bit,
//! with the same code path the scripted scenes use. The window (`live.rs`) only turns input into
//! calls on this type and draws it.

use crate::cue::{CueState, Phase};
use crate::pool::{PoolError, PoolGame, SceneDesc, Shot};
use crate::replay::{REPLAY_VERSION, Replay};

pub struct PlaySession {
    pub game: PoolGame,
    pub cue: CueState,
    desc: SceneDesc,
    order: Vec<u8>,
    session: Vec<Shot>,
    hashes: Vec<u64>,
    steps_since: u32,
    /// A ball-in-hand position confirmed since the last strike; it rides with the next shot.
    placed: Option<(f64, f64)>,
    settle: u32,
    committed: Replay,
    /// The rules are somebody else's (a script, ADR-0090): a shot that comes to rest leaves the
    /// session aiming whatever happened, and the owner decides about ball in hand.
    external_rules: bool,
}

impl PlaySession {
    /// A session on `desc`'s table and layout; its scripted shots are ignored.
    pub fn new(desc: &SceneDesc) -> Result<Self, PoolError> {
        let mut desc = desc.clone();
        desc.shots.clear();
        let mut game = PoolGame::new(&desc)?;
        game.world.set_first_contact(true);
        let order: Vec<u8> = game.balls.iter().map(|b| b.0).collect();
        let committed = Replay {
            version: REPLAY_VERSION,
            scene: desc.clone(),
            order: order.clone(),
            hashes: Vec::new(),
            pocketed: Vec::new(),
        };
        Ok(Self {
            game,
            cue: CueState::new(0),
            desc,
            order,
            session: Vec::new(),
            hashes: Vec::new(),
            steps_since: 0,
            placed: None,
            settle: 0,
            committed,
            external_rules: false,
        })
    }

    pub fn phase(&self) -> Phase {
        self.cue.phase
    }

    /// Shots struck so far (the last may still be rolling).
    pub fn shots(&self) -> &[Shot] {
        &self.session
    }

    /// Position of the cue ball (the struck ball) on the cloth, or its ghost while in hand.
    pub fn cue_position(&self) -> (f64, f64) {
        if self.cue.phase == Phase::InHand {
            return self.cue.hand;
        }
        let p = self.game.world.bodies()[self.game.balls[self.cue.ball].1.0 as usize].position;
        (p.x, p.z)
    }

    /// Strike with the current cue state while aiming, or put the cue ball down while it is in
    /// hand. Errors (a placement that is not allowed, a strike the physics refuses) leave the
    /// session as it was.
    pub fn fire(&mut self) -> Result<(), PoolError> {
        match self.cue.phase {
            Phase::Rolling => Ok(()),
            Phase::InHand => {
                let (x, z) = self.cue.hand;
                self.game.place_ball(self.cue.ball, x, z)?;
                self.placed = Some((x, z));
                self.cue.phase = Phase::Aiming;
                Ok(())
            }
            Phase::Aiming => {
                // A pocketed cue ball has nothing to strike with until it is put back in hand.
                if self.game.pocketed[self.cue.ball].is_some() {
                    return Ok(());
                }
                let shot = self.cue.shot(self.placed);
                self.game.strike(&shot)?;
                self.game.world.clear_first_contacts();
                self.settle = shot.settle_steps;
                self.session.push(shot);
                self.placed = None;
                self.steps_since = 0;
                self.cue.phase = Phase::Rolling;
                Ok(())
            }
        }
    }

    /// Index (into `game.balls`) of the first ball the cue ball touched since the last strike, or
    /// `None` when it touched none (a rule's "hit a ball first", ADR-0095; the record is
    /// observation only and not part of the trace).
    pub fn first_hit(&self) -> Option<usize> {
        let cue = self.game.balls[self.cue.ball].1;
        let hit = self.game.world.first_contact(cue)?;
        self.game.balls.iter().position(|b| b.1 == hit)
    }

    /// The shot `fire` would strike now: the cue state with the pending ball-in-hand placement.
    pub fn next_shot(&self) -> Shot {
        self.cue.shot(self.placed)
    }

    /// Take the cue ball in hand (while aiming): it can then be moved with `move_hand`.
    pub fn take_in_hand(&mut self) {
        if self.cue.phase == Phase::Aiming {
            self.cue.hand = self.cue_position();
            self.cue.phase = Phase::InHand;
        }
    }

    /// Move the ghost of the cue ball in hand; false when the spot is not allowed (the ghost still
    /// goes there so the player sees where it is refused).
    pub fn move_hand(&mut self, x: f64, z: f64) -> bool {
        self.cue.hand = (x, z);
        self.game.placeable(x, z, self.cue.ball)
    }

    /// One physics step while the balls roll (nothing otherwise). Stops exactly where
    /// `PoolGame::play_shot` stops, so the trace verifies: after the step in which every ball is
    /// asleep or pocketed, or after `settle_steps`.
    pub fn tick(&mut self) {
        if self.cue.phase != Phase::Rolling {
            return;
        }
        self.game.step();
        self.hashes.push(self.game.world.state_hash());
        self.steps_since += 1;
        if self.game.at_rest() || self.steps_since >= self.settle {
            self.committed = self.snapshot();
            if self.external_rules {
                self.cue.phase = Phase::Aiming;
            } else if self.game.pocketed[self.cue.ball].is_some() {
                self.cue.hand = self.head_spot();
                self.cue.phase = Phase::InHand;
            } else {
                self.cue.phase = Phase::Aiming;
            }
        }
    }

    /// The head spot if it is free, else the nearest free spot on the head string.
    fn head_spot(&self) -> (f64, f64) {
        let x = -0.5 * self.game.table.half_length;
        for k in 0..40 {
            let z = f64::from(k) * 0.06;
            for s in [z, -z] {
                if self.game.placeable(x, s, self.cue.ball) {
                    return (x, s);
                }
            }
        }
        (x, 0.0)
    }

    fn snapshot(&self) -> Replay {
        Replay {
            version: REPLAY_VERSION,
            scene: SceneDesc {
                shots: self.session.clone(),
                ..self.desc.clone()
            },
            order: self.order.clone(),
            hashes: self.hashes.clone(),
            pocketed: self
                .game
                .balls
                .iter()
                .zip(&self.game.pocketed)
                .filter_map(|(b, p)| p.map(|p| (b.0, p.pocket, p.step)))
                .collect(),
        }
    }

    /// The trace of every shot that has come to rest (a shot still rolling is not in it).
    pub fn replay(&self) -> &Replay {
        &self.committed
    }

    /// A new rack: the game, the record and the cue start again.
    pub fn reset(&mut self) -> Result<(), PoolError> {
        let external = self.external_rules;
        *self = Self::new(&self.desc)?;
        self.external_rules = external;
        Ok(())
    }

    /// A new rack drawn from `seed` (the record starts again).
    pub fn reseed(&mut self, seed: u64) -> Result<(), PoolError> {
        self.desc.seed = seed;
        self.reset()
    }

    /// Hand the rules over (or take them back): with external rules a shot that comes to rest
    /// never puts the cue ball in hand by itself; `give_ball_in_hand` does it when the owner of
    /// the rules decides on a foul.
    pub fn set_external_rules(&mut self, on: bool) {
        self.external_rules = on;
    }

    pub fn external_rules(&self) -> bool {
        self.external_rules
    }

    /// Take the cue ball in hand while aiming: from where it lies, or from the head spot when it
    /// was pocketed. Does nothing in another phase.
    pub fn give_ball_in_hand(&mut self) {
        if self.cue.phase != Phase::Aiming {
            return;
        }
        if self.game.pocketed[self.cue.ball].is_some() {
            self.cue.hand = self.head_spot();
            self.cue.phase = Phase::InHand;
        } else {
            self.take_in_hand();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pool::{BallSpec, Layout};

    fn finish(s: &mut PlaySession) -> u32 {
        let mut n = 0;
        while s.phase() == Phase::Rolling {
            s.tick();
            n += 1;
            assert!(n < 100_000);
        }
        n
    }

    #[test]
    fn a_session_is_a_replay_that_verifies_bit_for_bit() {
        let desc = SceneDesc {
            seed: 5,
            squirt: 0.03,
            ..SceneDesc::default()
        };
        let mut s = PlaySession::new(&desc).unwrap();
        assert!(s.replay().hashes.is_empty());
        s.replay().verify().unwrap();
        // A break with some side spin, then a gentle follow-up.
        assert!(s.cue.aim_at(s.cue_position(), (0.65, 0.0)));
        s.cue.power = 0.45;
        s.cue.move_offset(0.2, 0.1);
        s.fire().unwrap();
        assert_eq!(s.phase(), Phase::Rolling);
        // A second fire while rolling does nothing.
        s.fire().unwrap();
        assert_eq!(s.shots().len(), 1);
        let steps = finish(&mut s);
        assert_eq!(s.replay().hashes.len(), steps as usize);
        s.replay().verify().unwrap();
        // Another shot at an angle (the cue ball goes back in hand first if the break lost it),
        // through the text format too.
        if s.phase() == Phase::InHand {
            s.fire().unwrap();
        }
        s.cue.rotate(0.2);
        s.cue.centre();
        s.cue.power = 0.3;
        s.fire().unwrap();
        finish(&mut s);
        assert_eq!(s.replay().scene.shots.len(), 2);
        let text = s.replay().to_ron();
        let back = Replay::from_ron(&text).unwrap();
        back.verify().unwrap();
        assert_eq!(&back, s.replay());
        // Changing one recorded input breaks it at a step, like every other trace.
        let mut bad = back.clone();
        bad.scene.shots[1].speed += 1e-9;
        assert!(bad.verify().is_err());
    }

    #[test]
    fn a_shot_in_progress_is_not_in_the_trace_and_the_trace_still_verifies() {
        let mut s = PlaySession::new(&SceneDesc::default()).unwrap();
        s.cue.aim_at(s.cue_position(), (0.65, 0.0));
        s.cue.power = 0.8;
        s.fire().unwrap();
        for _ in 0..50 {
            s.tick();
        }
        assert_eq!(s.phase(), Phase::Rolling);
        assert!(s.replay().scene.shots.is_empty());
        s.replay().verify().unwrap();
    }

    #[test]
    fn a_scratch_puts_the_cue_ball_in_hand_and_the_placement_rides_with_the_next_shot() {
        // The cue ball goes down the side pocket; one other ball far away.
        let desc = SceneDesc {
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
        };
        let mut s = PlaySession::new(&desc).unwrap();
        s.cue.aim = (0.0, 1.0);
        s.cue.power = 0.5;
        s.fire().unwrap();
        finish(&mut s);
        assert!(s.game.pocketed[0].is_some(), "the ball went in");
        assert_eq!(s.phase(), Phase::InHand);
        assert_eq!(s.cue.hand, (-0.5 * s.game.table.half_length, 0.0));
        // The ghost refuses a spot on another ball, then takes a free one.
        assert!(!s.move_hand(-0.9, -0.3));
        assert!(s.fire().is_err(), "placing on a ball is refused");
        assert_eq!(s.phase(), Phase::InHand);
        assert!(s.move_hand(-0.3, 0.2));
        s.fire().unwrap();
        assert_eq!(s.phase(), Phase::Aiming);
        assert!(s.game.pocketed[0].is_none());
        assert_eq!(s.cue_position(), (-0.3, 0.2));
        assert!(s.cue.aim_at((-0.3, 0.2), (-0.9, -0.3)));
        s.cue.power = 0.4;
        s.fire().unwrap();
        assert_eq!(s.shots()[1].place, Some((-0.3, 0.2)));
        finish(&mut s);
        assert_eq!(s.replay().scene.shots.len(), 2);
        s.replay().verify().unwrap();
        // The placement survives the file.
        Replay::from_ron(&s.replay().to_ron())
            .unwrap()
            .verify()
            .unwrap();
    }

    #[test]
    fn taking_the_ball_in_hand_by_choice_and_starting_again() {
        let mut s = PlaySession::new(&SceneDesc::default()).unwrap();
        s.take_in_hand();
        assert_eq!(s.phase(), Phase::InHand);
        assert!(s.move_hand(-0.2, 0.1));
        s.fire().unwrap();
        s.cue.aim_at(s.cue_position(), (0.65, 0.0));
        s.fire().unwrap();
        finish(&mut s);
        s.replay().verify().unwrap();
        assert_eq!(s.replay().scene.shots[0].place, Some((-0.2, 0.1)));
        s.reset().unwrap();
        assert!(s.shots().is_empty() && s.replay().hashes.is_empty());
        assert_eq!(s.phase(), Phase::Aiming);
    }
}
