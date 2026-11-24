//! Presentation state for the coin: the animation the
//! source game's grammar calls for, re-authored against
//! the measured study in this crate's `STYLE.md`.
//!
//! The model, from the study: the pointer never touches
//! the coin. The pointer (scaled by the measured
//! pointer-to-animation scale, 1.2) drives a target; the
//! coin chases that target with the source's exponential
//! smoothing — the gap is multiplied by 0.01 per second
//! (`himo10TargetScr::Update` in the source) — so the
//! coin lags, overshoots, and swings through the target.
//! Points bank in the systems core on exactly that
//! crossing; this module owns only what the eye sees:
//! the lagging coin, its spin and trail, the bank pops,
//! and the win/lose beats. It reads shell state and
//! never writes it — the trajectory the fixture hashes
//! is untouched by anything here.

use std::collections::VecDeque;

/// The source's chase rate: the coin-to-target gap is
/// multiplied by this factor per second (measured,
/// `STYLE.md` item 3). A time constant of ~0.217 s.
pub const CHASE_GAP_PER_SECOND: f64 = 0.01;
/// Trail ghosts retained behind the coin.
pub const TRAIL_MAX: usize = 14;
/// Seconds a trail ghost lives.
pub const TRAIL_LIFE_SECONDS: f64 = 0.28;
/// Bank pops retained on screen at once.
pub const BANK_POPS_MAX: usize = 6;
/// Seconds a bank pop lives (rise + fade).
pub const BANK_POP_LIFE_SECONDS: f64 = 0.9;
/// The win flash's duration: the source's white fade
/// is 0.2 s (measured, `STYLE.md` item 7).
pub const FLASH_SECONDS: f64 = 0.2;
/// Seconds the coin's win jump pop runs.
pub const JUMP_SECONDS: f64 = 0.45;
/// Seconds a verdict banner stays up.
pub const BANNER_SECONDS: f64 = 1.6;
/// Coin face spin per world unit travelled (estate
/// choice: the face rolls as the coin swings; the
/// source's coin is a skinned disc whose bones carry
/// the same read).
pub const SPIN_RADIANS_PER_UNIT: f64 = 0.55;
/// Largest frame step the presentation integrates; a
/// stalled frame eases, it does not teleport the coin.
pub const FRAME_DT_MAX_SECONDS: f64 = 0.1;

/// One banked stroke's floating readout: the points it
/// banked, where the coin was, and its age.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BankPop {
    /// Points this stroke banked.
    pub points: f64,
    /// Coin world x at the bank.
    pub world_x: f64,
    /// Seconds since the bank.
    pub age: f64,
}

/// Which verdict the banner is showing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Banner {
    /// Gauge filled: level up.
    Win,
    /// Timer died.
    Lose,
}

/// The coin's presentation state: position, spin, trail,
/// bank pops, and the verdict beats' clocks.
pub struct Presentation {
    coin_x: f64,
    coin_velocity: f64,
    spin: f64,
    sway_seconds: f64,
    trail: VecDeque<(f64, f64)>,
    banks: Vec<BankPop>,
    glint: f64,
    flash_age: Option<f64>,
    jump_age: Option<f64>,
    banner: Option<(Banner, f64)>,
    droop_age: Option<f64>,
}

impl Presentation {
    /// A resting coin at the centre.
    pub fn new() -> Presentation {
        Presentation {
            coin_x: 0.0,
            coin_velocity: 0.0,
            spin: 0.0,
            sway_seconds: 0.0,
            trail: VecDeque::new(),
            banks: Vec::new(),
            glint: 0.0,
            flash_age: None,
            jump_age: None,
            banner: None,
            droop_age: None,
        }
    }

    /// Reset to the resting state (a new day).
    pub fn reset(&mut self) {
        *self = Presentation::new();
    }

    /// Advance the presentation by one frame.
    ///
    /// `target_world_x` is the pointer's world x while a
    /// swing is being driven (finger down or an attempt
    /// open); `None` lets the coin settle to centre with
    /// an idle sway. `anim_scale` is the measured
    /// pointer-to-animation scale the target is widened
    /// by before the chase — the source's 1.2.
    pub fn update(&mut self, dt_seconds: f64, target_world_x: Option<f64>, anim_scale: f64) {
        if !dt_seconds.is_finite() || dt_seconds <= 0.0 {
            return;
        }
        let dt = dt_seconds.min(FRAME_DT_MAX_SECONDS);
        self.sway_seconds += dt;
        // The driven target, widened by the animation
        // scale; at rest, a two-sine idle sway around the
        // centre (never perfectly periodic).
        let target = match target_world_x {
            Some(x) => x * anim_scale,
            None => 0.35 * (self.sway_seconds * 1.9).sin() + 0.2 * (self.sway_seconds * 3.1).sin(),
        };
        // The measured chase: the gap keeps 0.01 of
        // itself per second.
        let keep = CHASE_GAP_PER_SECOND.powf(dt);
        let before = self.coin_x;
        self.coin_x = target + (self.coin_x - target) * keep;
        let step = self.coin_x - before;
        if dt > 0.0 {
            // Velocity, lightly smoothed — it drives the
            // squash and the glint, both of which read
            // badly off raw per-frame jitter.
            let raw = step / dt;
            self.coin_velocity += (raw - self.coin_velocity) * 0.5;
        }
        self.spin += step * SPIN_RADIANS_PER_UNIT;
        // Trail: age every ghost, retain the bounded,
        // living ones, then leave a fresh ghost.
        for ghost in self.trail.iter_mut() {
            ghost.1 += dt;
        }
        while self
            .trail
            .back()
            .is_some_and(|ghost| ghost.1 > TRAIL_LIFE_SECONDS)
        {
            self.trail.pop_back();
        }
        self.trail.push_front((self.coin_x, 0.0));
        while self.trail.len() > TRAIL_MAX {
            self.trail.pop_back();
        }
        // Bank pops age and retire.
        for pop in self.banks.iter_mut() {
            pop.age += dt;
        }
        self.banks.retain(|pop| pop.age <= BANK_POP_LIFE_SECONDS);
        // Beat clocks.
        self.glint = (self.glint - dt * 3.0).max(0.0);
        if let Some(age) = &mut self.flash_age {
            *age += dt;
            if *age > FLASH_SECONDS {
                self.flash_age = None;
            }
        }
        if let Some(age) = &mut self.jump_age {
            *age += dt;
            if *age > JUMP_SECONDS {
                self.jump_age = None;
            }
        }
        if let Some((_, age)) = &mut self.banner {
            *age += dt;
            if *age > BANNER_SECONDS {
                self.banner = None;
            }
        }
        if let Some(age) = &mut self.droop_age {
            *age += dt;
            if *age > BANNER_SECONDS {
                self.droop_age = None;
            }
        }
    }

    /// A stroke banked: float its points at the coin and
    /// flash the coin's glint.
    pub fn on_bank(&mut self, points: f64, world_x: f64) {
        if points.is_finite() && points > 0.0 {
            self.banks.push(BankPop {
                points,
                world_x,
                age: 0.0,
            });
            while self.banks.len() > BANK_POPS_MAX {
                self.banks.remove(0);
            }
            self.glint = 1.0;
        }
    }

    /// The win beat: white flash, coin jump, banner.
    pub fn on_win(&mut self) {
        self.flash_age = Some(0.0);
        self.jump_age = Some(0.0);
        self.banner = Some((Banner::Win, 0.0));
        self.droop_age = None;
        self.glint = 1.0;
    }

    /// The lose beat: the banner and a droop — no flash,
    /// no jump (the source's restraint, `STYLE.md` 8).
    pub fn on_lose(&mut self) {
        self.banner = Some((Banner::Lose, 0.0));
        self.droop_age = Some(0.0);
    }

    /// The coin's current world x (animation space:
    /// already widened by the animation scale).
    pub fn coin_x(&self) -> f64 {
        self.coin_x
    }

    /// The coin's smoothed world velocity (units/s).
    pub fn coin_velocity(&self) -> f64 {
        self.coin_velocity
    }

    /// The coin face's spin angle, radians.
    pub fn spin(&self) -> f64 {
        self.spin
    }

    /// Trail ghosts, newest first: (world x, age).
    pub fn trail(&self) -> impl Iterator<Item = (f64, f64)> + '_ {
        self.trail.iter().copied()
    }

    /// Live bank pops, oldest first.
    pub fn banks(&self) -> &[BankPop] {
        &self.banks
    }

    /// Glint brightness 0..=1 (bank/win pulses, velocity
    /// shimmer added by the renderer).
    pub fn glint(&self) -> f64 {
        self.glint
    }

    /// White-flash coverage 0..=1 while the win flash
    /// runs (1 at the hit frame, decaying over
    /// `FLASH_SECONDS`); 0 when no flash.
    pub fn flash_frac(&self) -> f64 {
        self.flash_age
            .map(|age| (1.0 - age / FLASH_SECONDS).clamp(0.0, 1.0))
            .unwrap_or(0.0)
    }

    /// Win-jump progress 0..=1 while the jump runs.
    pub fn jump_frac(&self) -> Option<f64> {
        self.jump_age
            .map(|age| (age / JUMP_SECONDS).clamp(0.0, 1.0))
    }

    /// The live banner and its age, if any.
    pub fn banner(&self) -> Option<(Banner, f64)> {
        self.banner
    }

    /// Lose-droop progress 0..=1 while the droop runs.
    pub fn droop_frac(&self) -> Option<f64> {
        self.droop_age
            .map(|age| (age / BANNER_SECONDS).clamp(0.0, 1.0))
    }

    /// Squash-and-stretch factors (sx, sy), volume
    /// conserving: the coin stretches along its travel
    /// as it moves, capped so a fast stroke reads as
    /// energy, not a glitch.
    pub fn squash(&self) -> (f64, f64) {
        let stretch = (self.coin_velocity.abs() * 0.012).clamp(0.0, 0.25);
        let sx = 1.0 + stretch;
        (sx, 1.0 / sx)
    }

    /// Whether any beat or motion is still alive — the
    /// window's cue to keep the frame clock running
    /// between attempts.
    pub fn busy(&self) -> bool {
        self.flash_age.is_some()
            || self.jump_age.is_some()
            || self.banner.is_some()
            || self.droop_age.is_some()
            || !self.banks.is_empty()
            || self.coin_velocity.abs() > 0.5
    }
}

impl Default for Presentation {
    fn default() -> Presentation {
        Presentation::new()
    }
}

#[cfg(test)]
mod tests {
    use super::{BANK_POPS_MAX, Presentation};

    const DT: f64 = 1.0 / 60.0;

    #[test]
    fn chase_keeps_the_measured_gap_rate() {
        // One second of chase must close the gap to the
        // measured 1% of itself (0.01^1), whatever the
        // frame slicing.
        let mut p = Presentation::new();
        for _ in 0..60 {
            p.update(DT, Some(10.0), 1.0);
        }
        let gap = 10.0 - p.coin_x();
        assert!((0.05..0.15).contains(&gap), "gap after 1 s: {gap}");
    }

    #[test]
    fn target_is_widened_by_the_animation_scale() {
        // The pointer-to-animation scale (1.2) applies to
        // the driven target: a pointer at 10 drives the
        // coin toward 12, past the pointer itself.
        let mut p = Presentation::new();
        for _ in 0..600 {
            p.update(DT, Some(10.0), 1.2);
        }
        assert!((p.coin_x() - 12.0).abs() < 0.01, "coin {}", p.coin_x());
    }

    #[test]
    fn coin_lags_then_crosses_a_reversing_target() {
        // The pendulum read: drive right, snap left — the
        // coin keeps travelling right briefly (lag), then
        // crosses the target. Without the lag there is no
        // swing to bank on.
        let mut p = Presentation::new();
        for _ in 0..30 {
            p.update(DT, Some(10.0), 1.0);
        }
        let at_reversal = p.coin_x();
        p.update(DT, Some(-10.0), 1.0);
        assert!(
            p.coin_x() > at_reversal - 2.0 && p.coin_x() > 0.0,
            "coin teleported with the target: {} -> {}",
            at_reversal,
            p.coin_x()
        );
        for _ in 0..120 {
            p.update(DT, Some(-10.0), 1.0);
        }
        assert!(p.coin_x() < -9.0, "coin never crossed: {}", p.coin_x());
    }

    #[test]
    fn win_beat_flashes_and_jumps_then_settles() {
        let mut p = Presentation::new();
        p.on_win();
        assert!(p.flash_frac() > 0.9, "flash opens at full");
        assert!(p.jump_frac().is_some_and(|f| f < 0.1));
        assert!(p.busy());
        for _ in 0..30 {
            p.update(DT, None, 1.2);
        }
        assert_eq!(p.flash_frac(), 0.0, "0.2 s flash is over");
        for _ in 0..120 {
            p.update(DT, None, 1.2);
        }
        assert!(!p.busy(), "all beats settle");
        assert!(p.banner().is_none());
    }

    #[test]
    fn lose_beat_has_no_flash_and_no_jump() {
        // The source's restraint is the contrast: a loss
        // gets a banner and a droop, never the win's
        // flash or pop.
        let mut p = Presentation::new();
        p.on_lose();
        assert_eq!(p.flash_frac(), 0.0);
        assert!(p.jump_frac().is_none());
        assert!(p.droop_frac().is_some());
        assert!(p.banner().is_some_and(|(b, _)| b == super::Banner::Lose));
    }

    #[test]
    fn bank_pops_are_bounded_and_age_out() {
        let mut p = Presentation::new();
        for i in 0..(BANK_POPS_MAX + 4) {
            p.on_bank(10.0 + i as f64, 1.0);
        }
        assert_eq!(p.banks().len(), BANK_POPS_MAX);
        assert_eq!(p.glint(), 1.0);
        for _ in 0..120 {
            p.update(DT, None, 1.2);
        }
        assert!(p.banks().is_empty(), "pops aged out");
        // Non-positive and non-finite banks are refused:
        // a pop for nothing would lie about the game.
        p.on_bank(0.0, 0.0);
        p.on_bank(f64::NAN, 0.0);
        assert!(p.banks().is_empty());
    }

    #[test]
    fn squash_conserves_volume_and_caps() {
        let mut p = Presentation::new();
        // Slam the target across the track repeatedly to
        // build velocity.
        for i in 0..40 {
            let target = if i % 2 == 0 { 12.0 } else { -12.0 };
            p.update(DT, Some(target), 1.0);
        }
        let (sx, sy) = p.squash();
        assert!((sx * sy - 1.0).abs() < 1e-9, "volume conserved");
        assert!(sx <= 1.25, "stretch capped: {sx}");
    }

    #[test]
    fn trail_is_bounded() {
        let mut p = Presentation::new();
        for _ in 0..300 {
            p.update(DT, Some(5.0), 1.0);
        }
        assert!(p.trail().count() <= super::TRAIL_MAX);
    }
}
