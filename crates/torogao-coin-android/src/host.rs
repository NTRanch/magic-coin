//! The platform-independent game host: one `CoinShell`
//! day session plus the input state a windowed shell
//! drives it with.
//!
//! The systems crate documents this exact contract in
//! `torogao_coin::shell`: a shell speaks in single pointer
//! events — one sample per step, preparation as a menu
//! selection between attempts, the attempt resolving on
//! the sample the gauge fills or the timer dies. The
//! desktop `coin-play` binary reaches the same shell
//! through a line protocol (`PlaySession`); this host is
//! the touch host over the identical shell, so both play
//! the same game: prepare on the day clock, swing the
//! coin, raise the level, reach the leaving minute, save.
//!
//! Input mapping (desktop -> touch): a typed `prep <i>`
//! line is a tap on preparation action `i`; a `swing
//! <x>...` line is a finger drag in the swing track, one
//! world-x sample per fixed step while the finger is
//! down; `message <hp> <mp> <sp>` is the stepper row plus
//! APPLY; `status` is the always-visible HUD; `save` and
//! `quit` are the SAVE and NEW DAY buttons.
//!
//! Timing: steps run at the fixture step
//! (`FIXTURE_DT_SECONDS`). The host accumulates real
//! elapsed time and feeds whole steps of the current
//! pointer position, so the attempt timer tracks wall
//! time. While the finger is up no samples exist and the
//! attempt waits — the line protocol's own behaviour (an
//! unresolved attempt stays open for the next `swing`
//! line), not a host invention.

use crate::anim::Presentation;
use torogao_coin::dynamics::{CoinError, Dynamics, StatTriple};
use torogao_coin::measured_dynamics;
use torogao_coin::play::PLAY_DAY_START_MINUTE;
use torogao_coin::shell::{AttemptVerdict, CoinShell};
use torogao_coin::trajectory::FIXTURE_DT_SECONDS;

/// Most steps one `tick` may feed. At the fixture step
/// this is ~0.27 s of input per frame — far past a real
/// frame hitch; the bound keeps a stalled caller from
/// dumping unbounded work into the shell.
pub const FEED_STEPS_PER_TICK_MAX: u64 = 16;
/// Message stepper range: raw stat values 0..=100 in
/// steps of 10 (the protocol's `message` numbers are
/// free-form; the stepper bounds the touch surface).
pub const MESSAGE_STEP_MAX: u32 = 10;
/// One stepper step's raw stat value.
pub const MESSAGE_STEP_VALUE: f64 = 10.0;

/// One playable day on a phone screen: the bound shell
/// plus the host's own bookkeeping (pointer state, the
/// message steppers, the last event line, the save flag).
pub struct GameHost {
    dynamics: Dynamics,
    shell: CoinShell,
    message_steps: [u32; 3],
    last_message: String,
    saved: bool,
    pointer_down: bool,
    pointer_world_x: f64,
    stroke_armed: bool,
    steps_fed: u64,
    step_accumulator_seconds: f64,
    attempt_origin_world_x: Option<f64>,
    last_verdict: Option<AttemptVerdict>,
    attempts: u32,
    wins: u32,
    presentation: Presentation,
    setup_elapsed_seconds: f64,
    setup_complete: bool,
    last_attempt_gauge: f64,
}

impl GameHost {
    /// A fresh host on the measured dynamics table, at
    /// the play session's day start (09:00).
    pub fn new() -> Result<GameHost, CoinError> {
        let dynamics = measured_dynamics()?;
        let shell = CoinShell::new(dynamics.clone(), PLAY_DAY_START_MINUTE)?;
        Ok(GameHost {
            dynamics,
            shell,
            message_steps: [0; 3],
            last_message: "PREPARE, THEN DRAG IN THE TRACK TO SWING".to_string(),
            saved: false,
            pointer_down: false,
            pointer_world_x: 0.0,
            stroke_armed: false,
            steps_fed: 0,
            step_accumulator_seconds: 0.0,
            attempt_origin_world_x: None,
            last_verdict: None,
            attempts: 0,
            wins: 0,
            presentation: Presentation::new(),
            setup_elapsed_seconds: 0.0,
            setup_complete: false,
            last_attempt_gauge: 0.0,
        })
    }

    /// Start a fresh day (the desktop session's restart:
    /// `coin-play` run again). All host state resets.
    pub fn new_day(&mut self) {
        if let Ok(shell) = CoinShell::new(self.dynamics.clone(), PLAY_DAY_START_MINUTE) {
            self.shell = shell;
        }
        self.message_steps = [0; 3];
        self.last_message = "NEW DAY - CLOCK 09:00".to_string();
        self.saved = false;
        self.pointer_down = false;
        self.stroke_armed = false;
        self.steps_fed = 0;
        self.step_accumulator_seconds = 0.0;
        self.attempt_origin_world_x = None;
        self.last_verdict = None;
        self.attempts = 0;
        self.wins = 0;
        self.presentation.reset();
        self.setup_elapsed_seconds = 0.0;
        self.setup_complete = false;
        self.last_attempt_gauge = 0.0;
    }

    // -- HUD reads (the protocol's `status`, always on) --

    /// Current level.
    pub fn level(&self) -> usize {
        self.shell.level()
    }

    /// Day clock, minutes since midnight.
    pub fn clock_minute(&self) -> u32 {
        self.shell.clock_minute()
    }

    /// Preparation stats (hp, mp, sp).
    pub fn prep(&self) -> StatTriple {
        self.shell.prep()
    }

    /// The gauge multiplier the preparation product makes:
    /// (hp + 1)(mp + 1)(sp + 1) x gauge_coefficient — the
    /// composition `session` documents, recomputed from
    /// the shell's public reads.
    pub fn gauge_multiplier(&self) -> f64 {
        let prep = self.shell.prep();
        (prep.hp + 1.0) * (prep.mp + 1.0) * (prep.sp + 1.0) * self.dynamics.gauge_coefficient()
    }

    /// The measured pointer-to-animation scale the
    /// presentation widens the pointer by (the source's
    /// 1.2; the renderer's animation-space mapping).
    pub fn pointer_animation_scale(&self) -> f64 {
        self.dynamics.pointer_animation_scale()
    }

    /// The open attempt's gauge target (the level's
    /// measured maximum).
    pub fn gauge_target(&self) -> f64 {
        self.dynamics
            .gauge_maximum(self.shell.level())
            .unwrap_or(0.0)
    }

    /// Whether the day has reached the leaving minute.
    pub fn can_save(&self) -> bool {
        self.shell.can_save()
    }

    /// Whether the save button has completed a save at
    /// the current state.
    pub fn saved(&self) -> bool {
        self.saved
    }

    /// Whether an attempt window is open.
    pub fn attempt_active(&self) -> bool {
        self.shell.attempt_active()
    }

    /// The open attempt's gauge, or `None` between
    /// attempts (the shell's per-frame HUD read).
    pub fn attempt_gauge(&self) -> Option<f64> {
        self.shell.attempt_gauge()
    }

    /// Seconds left in the open attempt, derived from the
    /// steps this host has fed: the shell's driver starts
    /// its timer at `timer_start` and decrements it by
    /// dt / `timer_divisor` per step, so the remaining
    /// span is (timer_start - fed x dt / divisor) x
    /// divisor. `None` between attempts.
    pub fn attempt_time_left_seconds(&self) -> Option<f64> {
        if !self.shell.attempt_active() {
            return None;
        }
        let timer = self.dynamics.timer_start()
            - (self.steps_fed as f64) * FIXTURE_DT_SECONDS / self.dynamics.timer_divisor();
        Some((timer * self.dynamics.timer_divisor()).max(0.0))
    }

    /// The attempt window's full span in seconds
    /// (`timer_start` x `timer_divisor` — the measured
    /// nominal 20 s), for the timer bar's scale.
    pub fn attempt_window_seconds(&self) -> f64 {
        self.dynamics.timer_start() * self.dynamics.timer_divisor()
    }

    /// The world x of the open attempt's first fed sample
    /// (the swing accumulator's anchor), for the track's
    /// origin tick. `None` until the first sample lands.
    pub fn attempt_origin_world_x(&self) -> Option<f64> {
        self.attempt_origin_world_x
    }

    /// The most recent attempt's verdict, for the banner.
    pub fn last_verdict(&self) -> Option<AttemptVerdict> {
        self.last_verdict
    }

    /// The last event line (a reply, a verdict, a
    /// refusal) — the protocol's one-line reply, kept.
    pub fn last_message(&self) -> &str {
        &self.last_message
    }

    /// The coin's presentation state (the renderer
    /// reads it; only `tick` advances it).
    pub fn presentation(&self) -> &Presentation {
        &self.presentation
    }

    /// Whether the open attempt is still in its setup
    /// beat — the source's measured 2 s wait before the
    /// timer runs (`STYLE.md` item 4). During setup the
    /// coin is live under the finger but no samples feed
    /// and the timer does not move.
    pub fn in_setup(&self) -> bool {
        self.shell.attempt_active() && !self.setup_complete
    }

    /// Setup progress 0..=1 for the setup readout.
    pub fn setup_fraction(&self) -> f64 {
        let wait = self.dynamics.setup_wait_seconds();
        if wait <= 0.0 {
            return 1.0;
        }
        (self.setup_elapsed_seconds / wait).clamp(0.0, 1.0)
    }

    /// Whether the presentation still has a beat or
    /// motion alive — the window's cue to keep the frame
    /// clock running between attempts.
    pub fn presentation_busy(&self) -> bool {
        self.presentation.busy()
    }

    /// Attempts resolved this day.
    pub fn attempts(&self) -> u32 {
        self.attempts
    }

    /// Attempts won this day.
    pub fn wins(&self) -> u32 {
        self.wins
    }

    /// The bound state hash (the protocol's status/save
    /// digest) — shown in the HUD so a screenshot carries
    /// the same evidence a `status` line would.
    pub fn state_hash(&self) -> u64 {
        self.shell.state_hash()
    }

    /// Number of preparation actions in the measured
    /// table (the prep menu's size).
    pub fn prep_action_count(&self) -> usize {
        self.dynamics.prep_action_count()
    }

    /// One preparation action's (delta, minutes), for the
    /// prep menu's labels.
    pub fn prep_action(&self, index: usize) -> Option<(StatTriple, u32)> {
        self.dynamics
            .prep_action(index)
            .ok()
            .map(|action| (action.delta, action.minutes))
    }

    /// The message stepper's current raw value for one
    /// stat (0 = hp, 1 = mp, 2 = sp).
    pub fn message_raw(&self, stat: usize) -> f64 {
        f64::from(self.message_steps[stat]) * MESSAGE_STEP_VALUE
    }

    // -- Inputs --

    /// Tap on preparation action `index` (the protocol's
    /// `prep <index>`). Returns the reply line.
    pub fn tap_prep(&mut self, index: usize) -> String {
        let reply = match self.shell.prepare(index) {
            Ok(minutes) => {
                self.saved = false;
                format!(
                    "PREP {index} +{minutes}M - CLOCK {}",
                    clock_text(self.shell.clock_minute())
                )
            }
            Err(e) => format!("ERROR {e}"),
        };
        self.last_message = reply.clone();
        reply
    }

    /// One stepper step on a message stat. Out-of-range
    /// stats and steps past the bounds clamp silently —
    /// a stepper is a bounded control by construction.
    pub fn message_step(&mut self, stat: usize, delta: i32) {
        if stat >= self.message_steps.len() {
            return;
        }
        let next = i64::from(self.message_steps[stat]) + i64::from(delta);
        self.message_steps[stat] = next.clamp(0, i64::from(MESSAGE_STEP_MAX)) as u32;
    }

    /// APPLY on the message row (the protocol's
    /// `message <hp> <mp> <sp>`). Returns the reply line.
    pub fn apply_message(&mut self) -> String {
        let raw = StatTriple {
            hp: self.message_raw(0),
            mp: self.message_raw(1),
            sp: self.message_raw(2),
        };
        let reply = match self.shell.message_stats(raw) {
            Ok(()) => {
                self.saved = false;
                format!("MESSAGE {:.0}/{:.0}/{:.0} APPLIED", raw.hp, raw.mp, raw.sp)
            }
            Err(e) => format!("ERROR {e}"),
        };
        self.last_message = reply.clone();
        reply
    }

    /// Finger down in the swing track at world x. Opens
    /// an attempt if none is open (the protocol opens one
    /// on the first `swing` line); a touch during an open
    /// attempt resumes feeding it.
    pub fn touch_down(&mut self, world_x: f64) {
        self.pointer_down = true;
        self.pointer_world_x = world_x;
        if !self.shell.attempt_active() {
            match self.shell.begin_attempt(FIXTURE_DT_SECONDS) {
                Ok(()) => {
                    self.steps_fed = 0;
                    self.step_accumulator_seconds = 0.0;
                    self.attempt_origin_world_x = None;
                    self.stroke_armed = true;
                    self.setup_elapsed_seconds = 0.0;
                    self.setup_complete = false;
                    self.last_attempt_gauge = 0.0;
                }
                Err(e) => {
                    self.last_message = format!("ERROR {e}");
                    self.stroke_armed = false;
                }
            }
        } else {
            self.stroke_armed = true;
        }
    }

    /// Finger moved: the pointer's current world x. The
    /// next fed steps sample this position.
    pub fn touch_move(&mut self, world_x: f64) {
        if world_x.is_finite() {
            self.pointer_world_x = world_x;
        }
    }

    /// Finger up. Feeding pauses; an open attempt stays
    /// open for the next touch (the protocol's rule).
    pub fn touch_up(&mut self) {
        self.pointer_down = false;
        self.step_accumulator_seconds = 0.0;
    }

    /// Whether the pointer is currently down.
    pub fn pointer_down(&self) -> bool {
        self.pointer_down
    }

    /// The pointer's current world x (the track dot).
    pub fn pointer_world_x(&self) -> f64 {
        self.pointer_world_x
    }

    /// Advance the game by `real_dt_seconds` of wall
    /// time. The presentation advances on every tick —
    /// the coin must lag, settle, and play its beats
    /// whether or not samples are feeding — then, while
    /// the finger is down, whole fixture steps of the
    /// current pointer position feed the open attempt.
    /// Returns the verdict when a fed step resolves the
    /// attempt.
    pub fn tick(&mut self, real_dt_seconds: f64) -> Option<AttemptVerdict> {
        if !real_dt_seconds.is_finite() || real_dt_seconds <= 0.0 {
            return None;
        }
        // Presentation first: the driven target is the
        // pointer while a swing is being driven, else the
        // coin settles. The shell never sees this state.
        let target = if self.pointer_down || self.shell.attempt_active() {
            Some(self.pointer_world_x)
        } else {
            None
        };
        self.presentation.update(
            real_dt_seconds,
            target,
            self.dynamics.pointer_animation_scale(),
        );
        if !self.pointer_down || !self.stroke_armed || !self.shell.attempt_active() {
            return None;
        }
        // The setup beat: the source waits its measured
        // setup span before the timer runs. The coin is
        // live (above) but nothing feeds and the timer —
        // derived from fed steps — does not move.
        if !self.setup_complete {
            self.setup_elapsed_seconds += real_dt_seconds;
            if self.setup_elapsed_seconds < self.dynamics.setup_wait_seconds() {
                return None;
            }
            self.setup_complete = true;
            self.step_accumulator_seconds = 0.0;
            return None;
        }
        self.step_accumulator_seconds += real_dt_seconds;
        let due = (self.step_accumulator_seconds / FIXTURE_DT_SECONDS) as u64;
        if due == 0 {
            return None;
        }
        // Keep only the fractional remainder; steps past
        // the per-tick bound are dropped, never banked —
        // a stalled frame slows the attempt, it does not
        // fast-forward it.
        self.step_accumulator_seconds -= (due as f64) * FIXTURE_DT_SECONDS;
        let feed = due.min(FEED_STEPS_PER_TICK_MAX);
        for _ in 0..feed {
            if self.attempt_origin_world_x.is_none() {
                self.attempt_origin_world_x = Some(self.pointer_world_x);
            }
            self.steps_fed += 1;
            match self.shell.pointer_sample(self.pointer_world_x) {
                Ok(Some(verdict)) => {
                    self.resolve(verdict);
                    return Some(verdict);
                }
                Ok(None) => {
                    // A banked stroke raises the gauge by
                    // exactly its points x the multiplier:
                    // float the pop at the coin.
                    let gauge = self.shell.attempt_gauge().unwrap_or(0.0);
                    if gauge > self.last_attempt_gauge {
                        let points =
                            (gauge - self.last_attempt_gauge) / self.gauge_multiplier().max(1.0);
                        self.presentation
                            .on_bank(points, self.presentation.coin_x());
                    }
                    self.last_attempt_gauge = gauge;
                }
                Err(e) => {
                    self.last_message = format!("ERROR {e}");
                    self.stroke_armed = false;
                    return None;
                }
            }
        }
        None
    }

    fn resolve(&mut self, verdict: AttemptVerdict) {
        self.attempts += 1;
        if verdict.win {
            self.wins += 1;
        }
        self.saved = false;
        self.stroke_armed = false;
        self.attempt_origin_world_x = None;
        if verdict.win {
            self.presentation.on_win();
        } else {
            self.presentation.on_lose();
        }
        self.last_verdict = Some(verdict);
        let outcome = verdict.outcome;
        self.last_message = if verdict.win {
            format!(
                "WIN - GAUGE {:.2} POINTS {:.2} LEVEL {}",
                outcome.gauge, outcome.points, outcome.level_after
            )
        } else {
            format!(
                "TIME UP - GAUGE {:.2} OF {:.2}",
                outcome.gauge,
                self.gauge_target()
            )
        };
    }

    /// CANCEL on an open attempt (the shell's cancel: an
    /// attempt has no side effects before resolution, so
    /// the session returns exactly as it was). Returns
    /// the reply line.
    pub fn cancel_attempt(&mut self) -> String {
        let reply = if self.shell.cancel_attempt() {
            self.stroke_armed = false;
            self.attempt_origin_world_x = None;
            self.setup_elapsed_seconds = 0.0;
            self.setup_complete = false;
            self.last_attempt_gauge = 0.0;
            "SWING CANCELLED".to_string()
        } else {
            "NO SWING TO CANCEL".to_string()
        };
        self.last_message = reply.clone();
        reply
    }

    /// The SAVE button (the protocol's `save`): completes
    /// only at or past the leaving minute. Returns the
    /// reply line.
    pub fn save(&mut self) -> String {
        let reply = if self.shell.can_save() {
            self.saved = true;
            format!(
                "SAVED - CLOCK {} STATE {:016X}",
                clock_text(self.shell.clock_minute()),
                self.shell.state_hash()
            )
        } else {
            format!(
                "DAY NOT ENDED - CLOCK {}",
                clock_text(self.shell.clock_minute())
            )
        };
        self.last_message = reply.clone();
        reply
    }
}

/// Format minutes-since-midnight as `HH:MM`.
pub fn clock_text(clock_minute: u32) -> String {
    format!("{:02}:{:02}", clock_minute / 60, clock_minute % 60)
}

#[cfg(test)]
mod tests {
    use super::{GameHost, clock_text};
    use torogao_coin::trajectory::{FIXTURE_DT_SECONDS, fixture_samples};

    /// Feed one fixture step per tick, moving the pointer
    /// through the canonical triangle-wave stream — the
    /// touch form of the fixture's swing.
    fn swing_fixture(host: &mut GameHost) -> bool {
        host.touch_down(fixture_samples()[0]);
        for x in fixture_samples() {
            host.touch_move(x);
            if host.tick(FIXTURE_DT_SECONDS).is_some() {
                host.touch_up();
                return true;
            }
        }
        host.touch_up();
        false
    }

    #[test]
    fn fixture_swing_wins_and_raises_the_level() {
        let mut host = GameHost::new().expect("host builds");
        assert_eq!(host.level(), 0);
        assert!(swing_fixture(&mut host), "fixture stream resolves");
        let verdict = host.last_verdict().expect("verdict recorded");
        assert!(verdict.win, "the fixture swing wins at level 0");
        assert_eq!(host.level(), 1, "a win raises the level");
        assert_eq!(host.wins(), 1);
        assert_eq!(host.attempts(), 1);
        assert!(!host.attempt_active(), "resolution closes the attempt");
    }

    #[test]
    fn attempt_waits_while_the_finger_is_up() {
        let mut host = GameHost::new().expect("host builds");
        host.touch_down(0.0);
        // Anchor at the origin, then drift one-sidedly:
        // displacement never crosses back, so nothing
        // banks and the attempt cannot resolve.
        assert!(host.tick(FIXTURE_DT_SECONDS).is_none());
        for i in 0..30 {
            host.touch_move(if i % 2 == 0 { 0.1 } else { 0.2 });
            assert!(host.tick(FIXTURE_DT_SECONDS).is_none());
        }
        host.touch_up();
        // A long wall-clock gap with the finger up feeds
        // nothing: the attempt is still open, unresolved.
        assert!(host.tick(5.0).is_none());
        assert!(host.attempt_active(), "attempt waits for the finger");
        // Resume and finish the day-one swing with wide
        // strokes across the anchor. (The fixture stream
        // cannot be reused here: its opening ticks are
        // spent in the setup beat, and the stream's phase
        // at the first fed sample would anchor the swing
        // at the wave's peak, where no crossing can bank
        // — the accumulator's own rule, not a host one.)
        host.touch_down(0.0);
        let mut resolved = false;
        for i in 0..1200 {
            // A triangle wave, the fixture stream's own
            // shape: it sweeps fully across wherever the
            // anchor landed, so strokes bank on crossings
            // (a two-point alternation would anchor at one
            // extreme and never cross past it).
            let phase = i % 40;
            let x = if phase < 20 {
                -12.0 + f64::from(phase) * 1.2
            } else {
                12.0 - f64::from(phase - 20) * 1.2
            };
            host.touch_move(x);
            if host.tick(FIXTURE_DT_SECONDS).is_some() {
                resolved = true;
                break;
            }
        }
        host.touch_up();
        assert!(resolved, "the resumed swing resolves");
        assert_eq!(host.level(), 1);
    }

    #[test]
    fn prep_refused_during_an_attempt() {
        let mut host = GameHost::new().expect("host builds");
        host.touch_down(0.0);
        host.tick(FIXTURE_DT_SECONDS);
        let reply = host.tap_prep(8);
        assert!(reply.starts_with("ERROR"), "{reply}");
        assert_eq!(host.clock_minute(), 540, "a refusal changes nothing");
        host.cancel_attempt();
        let reply = host.tap_prep(8);
        assert!(reply.starts_with("PREP 8 +35M"), "{reply}");
        assert_eq!(host.clock_minute(), 575);
    }

    #[test]
    fn full_day_prep_save_cycle() {
        let mut host = GameHost::new().expect("host builds");
        let reply = host.save();
        assert!(reply.starts_with("DAY NOT ENDED"), "{reply}");
        assert!(!host.saved());
        // Action 8 costs 35 minutes; 16 of them carry the
        // 09:00 start past the 18:00 leaving minute.
        for _ in 0..16 {
            host.tap_prep(8);
        }
        assert!(host.can_save());
        let reply = host.save();
        assert!(reply.starts_with("SAVED"), "{reply}");
        assert!(host.saved());
        assert!(host.state_hash() != 0);
    }

    #[test]
    fn message_steppers_are_bounded_and_apply() {
        let mut host = GameHost::new().expect("host builds");
        for _ in 0..25 {
            host.message_step(0, 1);
        }
        assert_eq!(host.message_raw(0), 100.0, "stepper clamps at 100");
        host.message_step(1, -3);
        assert_eq!(host.message_raw(1), 0.0, "stepper clamps at 0");
        let before = host.gauge_multiplier();
        let reply = host.apply_message();
        assert!(reply.starts_with("MESSAGE 100/0/0 APPLIED"), "{reply}");
        assert!(host.gauge_multiplier() > before);
    }

    #[test]
    fn setup_beat_runs_before_the_timer() {
        // The source's measured setup wait: after the
        // attempt opens, the setup span must elapse
        // before any sample feeds — the timer (derived
        // from fed steps) stands still through it, and
        // the attempt cannot resolve inside it.
        let mut host = GameHost::new().expect("host builds");
        host.touch_down(10.0);
        assert!(host.in_setup());
        let wait = host.dynamics.setup_wait_seconds();
        let mut elapsed = 0.0;
        while elapsed < wait - FIXTURE_DT_SECONDS {
            assert!(host.tick(FIXTURE_DT_SECONDS).is_none());
            assert!(host.in_setup(), "still setting up at {elapsed}");
            elapsed += FIXTURE_DT_SECONDS;
        }
        assert_eq!(
            host.attempt_time_left_seconds(),
            Some(host.attempt_window_seconds()),
            "the timer has not moved during setup"
        );
        // One more tick completes the beat (that tick
        // itself feeds nothing — it only opens the gate).
        assert!(host.tick(FIXTURE_DT_SECONDS).is_none());
        assert!(!host.in_setup());
    }

    #[test]
    fn coin_lags_the_pointer_instead_of_gluing_to_it() {
        // The presentation's core claim: after one frame
        // at a slammed pointer, the coin has moved only
        // the chase's fraction of the way — it is a
        // pendulum on a string, not a cursor.
        let mut host = GameHost::new().expect("host builds");
        host.touch_down(12.0);
        host.tick(FIXTURE_DT_SECONDS);
        let coin = host.presentation().coin_x();
        assert!(coin > 0.0, "coin moves toward the pointer");
        assert!(
            coin < 12.0 * host.dynamics.pointer_animation_scale() * 0.5,
            "coin must lag far behind the driven target, at {coin}"
        );
    }

    #[test]
    fn clock_text_formats_the_day() {
        assert_eq!(clock_text(540), "09:00");
        assert_eq!(clock_text(1080), "18:00");
        assert_eq!(clock_text(65), "01:05");
    }
}
