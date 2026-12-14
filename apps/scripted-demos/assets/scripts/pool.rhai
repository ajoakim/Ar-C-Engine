// The rules of a two-player pool game, and an optional autoplayer, as a script (ADR-0090).
//
// The window or the headless driver plays the physics; this file decides what a shot meant:
//   on_init()          rack the balls
//   on_shot_end(r)     a shot came to rest: scratch detection, groups, whose turn it is
//   on_ready()         only with autoplay: aim, set the power and shoot (or place the cue ball)
// `r` is #{ pocketed: [ball numbers], cue_pocketed: bool, first_hit: ball number or -1, shot: n }. Only `+ - * /` and `sqrt`
// are used, so a scripted session replays bit for bit.

fn on_init() {
    rack(7);
    this.player = 0;
    this.group = ["", ""];
    this.potted = [0, 0];
    this.fouls = 0;
    this.over = false;
    this.winner = -1;
    status("player 1 to play");
}

fn other(p) { 1 - p }

fn group_of(n) { if n < 8 { "solids" } else { "stripes" } }

fn on_shot_end(r) {
    let me = this.player;
    let you = 1 - me;
    if r.cue_pocketed {
        // Scratch: a foul. The other player takes over with the cue ball in hand.
        this.fouls += 1;
        this.player = you;
        ball_in_hand();
        status("scratch: player " + (you + 1) + " has ball in hand");
        return;
    }
    // Wrong ball first is a foul too: the cue ball touched nothing, or a ball that is not the
    // shooter's (the eight only once the own group is cleared). Before the groups are known any
    // ball but the eight is right.
    let g = this.group[me];
    let f = r.first_hit;
    let wrong = if f < 0 {
        true
    } else if f == 8 {
        g == "" || this.potted[me] < 7
    } else {
        g != "" && group_of(f) != g
    };
    if wrong {
        this.fouls += 1;
        this.player = you;
        ball_in_hand();
        status("foul: wrong ball first, player " + (you + 1) + " has ball in hand");
        return;
    }
    let keep_turn = false;
    for n in r.pocketed {
        if n == 8 {
            // The eight ball ends the game: a win only after clearing the own group.
            this.over = true;
            this.winner = if this.potted[me] >= 7 { me } else { you };
        } else {
            let g = group_of(n);
            if this.group[me] == "" {
                this.group[me] = g;
                this.group[you] = if g == "solids" { "stripes" } else { "solids" };
            }
            if this.group[me] == g {
                this.potted[me] += 1;
                keep_turn = true;
            } else {
                this.potted[you] += 1;
            }
        }
    }
    if this.over {
        status("game over: player " + (this.winner + 1) + " wins");
        return;
    }
    if !keep_turn {
        this.player = you;
    }
    status("player " + (this.player + 1) + " to play (" + this.potted[0] + " - " + this.potted[1] + ")");
}

fn on_ready() {
    if this.over {
        autoplay(false);
        return;
    }
    if phase() == "in_hand" {
        // Put the cue ball on the head string, the first free spot.
        let x = -0.5 * table_half()[0];
        for z in [0.0, 0.1, -0.1, 0.2, -0.2, 0.3, -0.3] {
            if placeable(x, z) {
                place_cue(x, z);
                return;
            }
        }
        return;
    }
    // Aim at the nearest ball of the own group (any ball before the groups are known).
    let cue = cue_pos();
    let want = this.group[this.player];
    let best = -1;
    let best_d = 1.0e9;
    for i in 0..ball_count() {
        let n = ball_number(i);
        if n == 0 || ball_pocketed(i) { continue; }
        if want != "" && n != 8 && group_of(n) != want { continue; }
        let p = ball_pos(i);
        let dx = p[0] - cue[0];
        let dz = p[1] - cue[1];
        let d = dx * dx + dz * dz;
        if d < best_d {
            best_d = d;
            best = i;
        }
    }
    if best < 0 {
        autoplay(false);
        return;
    }
    let p = ball_pos(best);
    aim_at(p[0], p[1]);
    set_power(if shots() == 0 { 0.9 } else { 0.5 });
    shoot();
}
