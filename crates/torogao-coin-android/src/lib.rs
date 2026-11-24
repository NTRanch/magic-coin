//! torogao-coin-android: the playable Android host for
//! the coin systems.
//!
//! A winit window under `android.app.NativeActivity`
//! (Route 1, Hands-On configuration) running the full
//! coin day loop from `torogao_coin::shell::CoinShell` —
//! the shell binding the systems crate documents for a
//! windowed host: preparation as menu selections on the
//! day clock, the swing as single pointer samples fed
//! per step, the attempt resolving on the exact sample
//! the gauge fills or the timer dies. The desktop
//! `coin-play` binary plays the same shell through a
//! line protocol; this host plays it by touch, rendered
//! with softbuffer and the crate's own 5x7 font (`font`,
//! `host`, `render` modules carry the platform-free
//! game and screen logic, host-tested like the rest of
//! the workspace).
//!
//! The spike evidence is retained, not replaced: on
//! startup the host still runs the canonical fixture
//! and the TF Jam skeleton sessions once and logs their
//! lines (`spike_line`, `bound_line`) beside the game's
//! own reply lines, so the S7 cross-platform comparison
//! the spike existed for stays runnable in the playable
//! build.
//!
//! Safety discipline: `#![deny(unsafe_code)]` holds for
//! everything this crate writes. The single exception
//! point is the `android_main` entry below: the symbol
//! export the android-activity runtime calls by name,
//! written with the edition-2024 `#[unsafe(no_mangle)]`
//! attribute under one item-level `#[allow(unsafe_code)]`.
//! The crate originally carried `forbid` here; the
//! pinned toolchain (nightly-2026-10-30) scopes
//! `forbid(unsafe_code)` over unsafe attributes
//! themselves, which no item may override, so the
//! forbid-plus-no_mangle shape cannot compile for the
//! Android target — `deny` plus the item-level allow is
//! the shape the estate's android crates proved (fall,
//! timestop, milkfactory). No unsafe block, function,
//! or impl exists in this crate.

#![deny(unsafe_code)]

pub mod anim;
pub mod font;
pub mod host;
pub mod render;

use torogao_coin::run_measured_fixture;

/// The spike outcome line, in the exact shape the spike
/// report compares against the Linux `coin-smoke` output:
/// one line, hash first, the fixture's headline values
/// after.
pub fn spike_line() -> String {
    spike_report().0
}

/// The bound-crate line: the TF Jam skeleton sessions run
/// through `torogao_coin::shell` (the S5 shell binding) on
/// this host, summarised as one logcat line. The combined
/// hash is the FNV-1a digest of the sessions' state hashes,
/// in script order — the same values the Linux shell host
/// (`torogao-app --coin-sessions`) prints per session, so
/// the two platforms' bound runs compare directly.
pub fn bound_line() -> String {
    match torogao_coin::measured_dynamics().and_then(torogao_coin::shell::run_skeleton_sessions) {
        Ok(sessions) => {
            // FNV-1a 64 over the sessions' state hashes (the
            // estate's hash discipline; see torogao-coin's
            // trajectory module).
            let mut state: u64 = 0xcbf2_9ce4_8422_2325;
            for session in &sessions {
                for byte in session.state_hash.to_le_bytes() {
                    state ^= u64::from(byte);
                    state = state.wrapping_mul(0x0000_0100_0000_01b3);
                }
            }
            format!(
                "coin-android-bound: sessions={} fixture_win={} timeout_win={} save={} hash={:016x}",
                sessions.len(),
                sessions[0].win.unwrap_or(false),
                sessions[1].win.unwrap_or(true),
                sessions[2].can_save,
                state
            )
        }
        Err(e) => format!("coin-android-bound: error={e}"),
    }
}

/// Run the fixture once and render the report: the logcat
/// line and whether the run succeeded. A refused fixture
/// is an `error=` line — reported, never hidden.
fn spike_report() -> (String, bool) {
    match run_measured_fixture() {
        Ok(run) => {
            let outcome = run.outcome;
            (
                format!(
                    "coin-android-smoke: hash={:016x} success={} gauge={:.4} points={:.4} level={} clock={}",
                    run.trajectory_hash,
                    outcome.success,
                    outcome.gauge,
                    outcome.points,
                    outcome.level_after,
                    run.clock_minute
                ),
                outcome.success,
            )
        }
        Err(e) => (format!("coin-android-smoke: error={e}"), false),
    }
}

#[cfg(target_os = "android")]
use winit::platform::android::activity::AndroidApp;

/// The Android entry point. The android-activity runtime
/// calls this symbol by name; it is the crate's single
/// `#[unsafe(no_mangle)]` point (see the crate docs).
#[cfg(target_os = "android")]
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    use winit::platform::android::EventLoopBuilderExtAndroid;

    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("torogao-coin-android"),
    );
    let event_loop = winit::event_loop::EventLoop::builder()
        .with_android_app(app)
        .build()
        .expect("game event loop builds");
    let mut game = GameApp::default();
    if event_loop.run_app(&mut game).is_err() {
        log::error!("coin-android: event loop exited with an error");
    }
}

/// The playable winit application: one window, one
/// `GameHost` day session, softbuffer presentation. The
/// host (game state) is created once per process and
/// survives suspend/resume; the window and surface are
/// dropped on suspend (the native window is gone) and
/// recreated on resume. Android-only: it is constructed
/// solely by `android_main`, so host builds cfg it out
/// rather than carry it as dead code.
#[cfg(target_os = "android")]
#[derive(Default)]
struct GameApp {
    context: Option<softbuffer::Context<std::rc::Rc<winit::window::Window>>>,
    surface: Option<
        softbuffer::Surface<std::rc::Rc<winit::window::Window>, std::rc::Rc<winit::window::Window>>,
    >,
    window: Option<std::rc::Rc<winit::window::Window>>,
    host: Option<host::GameHost>,
    /// The touch id currently dragging in the track, if
    /// any (the first track touch owns the stroke).
    drag_touch: Option<u64>,
    /// Mouse drag state (pointer hosts without touch).
    mouse_drag: bool,
    mouse_down: bool,
    /// Whether the current mouse press has been routed
    /// (a held button must not re-fire on every move).
    mouse_routed: bool,
    last_frame: Option<std::time::Instant>,
}

#[cfg(target_os = "android")]
impl GameApp {
    /// The current layout for the window, if both exist.
    fn layout(&self) -> Option<render::Layout> {
        let (window, host) = (&self.window, &self.host);
        let (Some(window), Some(host)) = (window, host) else {
            return None;
        };
        let size = window.inner_size();
        Some(render::layout(
            size.width,
            size.height,
            host.prep_action_count(),
        ))
    }

    /// Route one pointer press (touch start or mouse
    /// button) at (`px`, `py`): the track begins/feeds a
    /// swing; every other control acts immediately and
    /// its reply line goes to logcat in the desktop
    /// protocol's shape.
    fn press(&mut self, px: i32, py: i32) {
        let Some(lay) = self.layout() else { return };
        let Some(host) = &mut self.host else { return };
        match render::hit_test(&lay, px, py) {
            Some(render::Hit::Track) => {
                host.touch_down(render::track_world_x(&lay.track, px));
            }
            Some(render::Hit::Prep(index)) => log::info!("coin-play: {}", host.tap_prep(index)),
            Some(render::Hit::MessageStep(stat, delta)) => host.message_step(stat, delta),
            Some(render::Hit::ApplyMessage) => log::info!("coin-play: {}", host.apply_message()),
            Some(render::Hit::Save) => log::info!("coin-play: {}", host.save()),
            Some(render::Hit::Cancel) => log::info!("coin-play: {}", host.cancel_attempt()),
            Some(render::Hit::NewDay) => {
                host.new_day();
                log::info!("coin-play: {}", host.last_message());
            }
            None => {}
        }
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    /// Route a pointer move for an in-progress drag.
    fn drag_to(&mut self, px: i32) {
        let Some(lay) = self.layout() else { return };
        let Some(host) = &mut self.host else { return };
        host.touch_move(render::track_world_x(&lay.track, px));
    }

    /// Route a pointer release.
    fn release(&mut self) {
        if let Some(host) = &mut self.host {
            host.touch_up();
        }
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}

#[cfg(target_os = "android")]
impl winit::application::ApplicationHandler for GameApp {
    fn resumed(&mut self, event_loop: &winit::event_loop::ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let window = std::rc::Rc::new(
            event_loop
                .create_window(winit::window::Window::default_attributes())
                .expect("game window creates"),
        );
        if self.host.is_none() {
            // Startup evidence, once per process: the
            // fixture and skeleton lines the spike shell
            // existed to produce, then the game itself.
            log::info!("{}", spike_line());
            log::info!("{}", bound_line());
            match host::GameHost::new() {
                Ok(host) => self.host = Some(host),
                Err(e) => log::error!("coin-android: game host refused: {e}"),
            }
        }
        let context = softbuffer::Context::new(window.clone()).expect("softbuffer context");
        let surface =
            softbuffer::Surface::new(&context, window.clone()).expect("softbuffer surface");
        self.context = Some(context);
        self.surface = Some(surface);
        self.last_frame = None;
        window.request_redraw();
        self.window = Some(window);
    }

    fn suspended(&mut self, _event_loop: &winit::event_loop::ActiveEventLoop) {
        self.surface = None;
        self.context = None;
        self.window = None;
        self.drag_touch = None;
        self.mouse_drag = false;
        self.mouse_down = false;
        self.mouse_routed = false;
    }

    fn about_to_wait(&mut self, event_loop: &winit::event_loop::ActiveEventLoop) {
        // While an attempt is open the game runs on a
        // frame clock (the shell's per-step contract);
        // it also runs while a presentation beat is
        // alive (the win flash, the banner, a settling
        // coin) so those play out between attempts.
        // Otherwise it sleeps in the event loop.
        let attempt_open = self
            .host
            .as_ref()
            .is_some_and(|h| h.attempt_active() || h.presentation_busy());
        if attempt_open {
            event_loop.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(
                std::time::Instant::now() + std::time::Duration::from_millis(16),
            ));
            if let Some(window) = &self.window {
                window.request_redraw();
            }
        } else {
            event_loop.set_control_flow(winit::event_loop::ControlFlow::Wait);
        }
    }

    fn window_event(
        &mut self,
        event_loop: &winit::event_loop::ActiveEventLoop,
        _window_id: winit::window::WindowId,
        event: winit::event::WindowEvent,
    ) {
        use winit::event::{ElementState, MouseButton, TouchPhase, WindowEvent};
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Touch(touch) => {
                let (px, py) = (touch.location.x as i32, touch.location.y as i32);
                match touch.phase {
                    TouchPhase::Started => {
                        let is_track = self
                            .layout()
                            .map(|lay| render::hit_test(&lay, px, py) == Some(render::Hit::Track))
                            .unwrap_or(false);
                        if is_track && self.drag_touch.is_none() {
                            self.drag_touch = Some(touch.id);
                        }
                        self.press(px, py);
                    }
                    TouchPhase::Moved => {
                        if self.drag_touch == Some(touch.id) {
                            self.drag_to(px);
                        }
                    }
                    TouchPhase::Ended | TouchPhase::Cancelled => {
                        if self.drag_touch == Some(touch.id) {
                            self.drag_touch = None;
                            self.release();
                        }
                    }
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                self.mouse_down = true;
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                if self.mouse_drag {
                    self.mouse_drag = false;
                    self.release();
                }
                self.mouse_down = false;
                self.mouse_routed = false;
            }
            WindowEvent::CursorMoved { position, .. } => {
                if self.mouse_down && !self.mouse_routed {
                    // First move with the button down: this
                    // press lands wherever the cursor is.
                    let (px, py) = (position.x as i32, position.y as i32);
                    let is_track = self
                        .layout()
                        .map(|lay| render::hit_test(&lay, px, py) == Some(render::Hit::Track))
                        .unwrap_or(false);
                    self.press(px, py);
                    self.mouse_drag = is_track;
                    self.mouse_routed = true;
                } else if self.mouse_drag {
                    self.drag_to(position.x as i32);
                }
            }
            WindowEvent::RedrawRequested => {
                let (Some(window), Some(surface), Some(host)) =
                    (&self.window, &mut self.surface, &mut self.host)
                else {
                    return;
                };
                let now = std::time::Instant::now();
                let dt = self
                    .last_frame
                    .map(|last| now.duration_since(last).as_secs_f64())
                    .unwrap_or(torogao_coin::trajectory::FIXTURE_DT_SECONDS);
                self.last_frame = Some(now);
                if let Some(verdict) = host.tick(dt) {
                    let outcome = verdict.outcome;
                    log::info!(
                        "coin-play: swing win={} gauge={:.4} points={:.4} level={} trajectory_hash={:016x}",
                        verdict.win,
                        outcome.gauge,
                        outcome.points,
                        outcome.level_after,
                        verdict.trajectory_hash
                    );
                }
                let size = window.inner_size();
                let (Some(width), Some(height)) = (
                    std::num::NonZeroU32::new(size.width),
                    std::num::NonZeroU32::new(size.height),
                ) else {
                    return;
                };
                if surface.resize(width, height).is_err() {
                    return;
                }
                if let Ok(mut buffer) = surface.buffer_mut() {
                    render::render(host, &mut buffer, size.width, size.height);
                    let _ = buffer.present();
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn spike_line_names_the_fixture_result() {
        // Host-side proof of the line the Android run will
        // emit: same fixture, same format, recorded values.
        let line = super::spike_line();
        assert!(line.starts_with("coin-android-smoke: hash="), "{line}");
        assert!(line.contains("success=true"), "{line}");
        assert!(line.contains("gauge=219.5479"), "{line}");
        assert!(line.contains("points=172.5000"), "{line}");
        assert!(line.contains("level=1"), "{line}");
        assert!(line.contains("clock=595"), "{line}");
    }

    #[test]
    fn spike_line_hash_equals_the_linux_fixture_hash() {
        // The runnable host-side half of obligation
        // coin.trajectory-hash-cross-platform: the line this
        // crate logs on Android carries exactly the hash the
        // Linux coin-smoke fixture run produces, because both
        // execute torogao_coin::trajectory::run_measured_fixture.
        // The on-device half closed on 2026-11-23: the
        // playable build's logcat on the primo emulator
        // carried hash=f1a2755750f2396b, identical to this
        // host-side value.
        let run = torogao_coin::run_measured_fixture().expect("fixture runs");
        let expected = format!("hash={:016x}", run.trajectory_hash);
        let line = super::spike_line();
        assert!(line.contains(&expected), "{line} vs {expected}");
    }

    #[test]
    fn bound_line_names_the_skeleton_sessions() {
        // Host-side proof of the bound run the Android shell
        // logs on startup: the three skeleton sessions
        // through torogao-coin's shell binding.
        let line = super::bound_line();
        assert!(line.starts_with("coin-android-bound: sessions=3"), "{line}");
        assert!(line.contains("fixture_win=true"), "{line}");
        assert!(line.contains("timeout_win=false"), "{line}");
        assert!(line.contains("save=true"), "{line}");
    }
}
