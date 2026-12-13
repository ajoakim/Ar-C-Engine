# 70-01 summary

Done (PVW-01..04, GAT-06, ADR-0086).

- The window asks the predictor each frame while aiming (`SLICE_STEPS` steps a frame, restart on any change of shot, depth or game) and draws the legs, the ghost ring and the markers; `F` toggles, `X` switches depth 1 and 2, `--predict <0|1|2>` sets the start.
- Pictures (offscreen, software adapter, 960x540) looked at: straight hit, cut, bank, cut with draw and side spin.
- First version flaws seen and fixed: the lines were 8 mm wide, about 1.5 px, and showed colour fringes where the line met the felt (looked dotted) - 14 mm fixed it; the "cut" picture was not a cut (the aim point was the object ball's centre, a full hit; the test now aims at a point 3 cm beside the centre); the "bank" aimed into the side pocket jaw (now at a cushion between the pockets); the rest dot and contact marker were too small to see (radius 5 and 7 mm, now 9 and 10 mm). No z-fighting seen between crossing legs (each leg has its own height) or between a leg and the cloth; the lines go under balls and the cue ball's own path starts under it, which reads fine; no clutter with two object balls.
- What the pictures show now: white path to the ghost ring, orange path of the struck ball to its next contact, blue path of the deflected cue ball to its next contact (a red ball in the cut picture), the bank path coming off the cushion and curving on to the next ball.
- Tests: `the_prediction_in_the_window_is_the_shot_that_is_then_played` (keys, depth change restarts, same shot same prediction, every point bit for bit against the real balls) and `predicted_paths_are_drawn_...` (four pictures, each with a first interaction and at least two legs).
