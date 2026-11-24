//! The coin host's software rasterizer and screen
//! layout: everything the player sees, drawn into a
//! softbuffer pixel buffer (0x00RRGGBB words) with the
//! crate's own 5x7 font.
//!
//! Layout is computed from the window size in fixed
//! fractions, so the same layout function serves the
//! renderer and the touch hit-test — one source of
//! truth, and a screenshot's geometry can be recomputed
//! by any reader of this file. All drawing clips to the
//! buffer; a degenerate window draws the background and
//! nothing else rather than panicking.

use crate::font::{GLYPH_ADVANCE, GLYPH_LEADING, GLYPH_ROWS, glyph};
use crate::host::{GameHost, clock_text};

/// World-x range the swing track's half-width maps to.
/// The measured bonus threshold is a displacement of 8
/// and the canonical fixture swings at amplitude 10, so
/// +/-12 puts full, bonus-worthy strokes inside a
/// comfortable drag and small strokes near the centre.
pub const TRACK_WORLD_HALF: f64 = 12.0;

const COL_BG: u32 = 0x001a_1410;
const COL_PANEL: u32 = 0x002a_211a;
const COL_PANEL_DIM: u32 = 0x0022_1a12;
const COL_BORDER: u32 = 0x008a_6d2f;
const COL_AMBER: u32 = 0x00e0_a92e;
const COL_TEXT: u32 = 0x00f0_e6d2;
const COL_DIM: u32 = 0x009a_8c74;
const COL_GREEN: u32 = 0x0022_cc66;
const COL_RED: u32 = 0x00d8_4a3a;
const COL_CYAN: u32 = 0x005a_b4dc;

/// An axis-aligned rectangle in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
    fn cx(&self) -> i32 {
        self.x + self.w / 2
    }
    fn cy(&self) -> i32 {
        self.y + self.h / 2
    }
}

/// What a tap landed on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// A preparation action button (table index).
    Prep(usize),
    /// A message stepper: (stat 0=hp/1=mp/2=sp, direction).
    MessageStep(usize, i32),
    /// The message APPLY button.
    ApplyMessage,
    /// The SAVE button.
    Save,
    /// The CANCEL button (open attempt).
    Cancel,
    /// The NEW DAY button.
    NewDay,
    /// The swing track (a drag, not a tap).
    Track,
}

/// The whole screen, as rectangles. Built by `layout`
/// from the window size; the renderer and `hit_test`
/// both consume it.
pub struct Layout {
    pub title: Rect,
    pub status: Rect,
    pub stats: Rect,
    pub gauge: Rect,
    pub time: Rect,
    pub message: Rect,
    pub track: Rect,
    pub prep: Vec<Rect>,
    pub msg_steps: [(Rect, Rect); 3],
    pub msg_apply: Rect,
    pub save: Rect,
    pub cancel: Rect,
    pub new_day: Rect,
    /// Text scale for body text (title uses scale + 1).
    pub scale: i32,
}

fn frac_rect(w: i32, h: i32, fx: f64, fy: f64, fw: f64, fh: f64) -> Rect {
    Rect {
        x: (f64::from(w) * fx) as i32,
        y: (f64::from(h) * fy) as i32,
        w: (f64::from(w) * fw) as i32,
        h: (f64::from(h) * fh) as i32,
    }
}

/// Compute the layout for a `width` x `height` window.
/// Pure and deterministic: the same size yields the
/// same rectangles on every platform.
pub fn layout(width: u32, height: u32, prep_count: usize) -> Layout {
    let (w, h) = (width as i32, height as i32);
    let scale = (w / 220).clamp(2, 6);
    let title = frac_rect(w, h, 0.03, 0.012, 0.94, 0.05);
    let status = frac_rect(w, h, 0.03, 0.068, 0.94, 0.032);
    let stats = frac_rect(w, h, 0.03, 0.102, 0.94, 0.032);
    let gauge = frac_rect(w, h, 0.03, 0.142, 0.94, 0.036);
    let time = frac_rect(w, h, 0.03, 0.184, 0.94, 0.03);
    let message = frac_rect(w, h, 0.03, 0.222, 0.94, 0.04);
    let track = frac_rect(w, h, 0.03, 0.278, 0.94, 0.185);
    // Preparation grid: 3 columns, rows of the measured
    // table (15 actions -> 5 rows) under the track.
    let grid = frac_rect(w, h, 0.03, 0.50, 0.94, 0.27);
    let cols = 3_i32;
    let rows = ((prep_count as i32) + cols - 1) / cols.max(1);
    let gap = (f64::from(w) * 0.012) as i32;
    let cell_w = (grid.w - gap * (cols - 1)) / cols.max(1);
    let cell_h = (grid.h - gap * (rows - 1)) / rows.max(1);
    let mut prep = Vec::with_capacity(prep_count);
    for i in 0..prep_count {
        let (row, col) = ((i as i32) / cols, (i as i32) % cols);
        prep.push(Rect {
            x: grid.x + col * (cell_w + gap),
            y: grid.y + row * (cell_h + gap),
            w: cell_w,
            h: cell_h,
        });
    }
    // Message row: three stepper groups (minus, value,
    // plus) and APPLY.
    let msg_row = frac_rect(w, h, 0.03, 0.79, 0.94, 0.075);
    let group_w = (msg_row.w - gap * 3) / 4;
    let mut msg_steps = [(msg_row, msg_row); 3];
    for (stat, slot) in msg_steps.iter_mut().enumerate() {
        let gx = msg_row.x + (stat as i32) * (group_w + gap);
        let btn = group_w / 4;
        *slot = (
            Rect {
                x: gx,
                y: msg_row.y,
                w: btn,
                h: msg_row.h,
            },
            Rect {
                x: gx + group_w - btn,
                y: msg_row.y,
                w: btn,
                h: msg_row.h,
            },
        );
    }
    let msg_apply = Rect {
        x: msg_row.x + 3 * (group_w + gap),
        y: msg_row.y,
        w: group_w,
        h: msg_row.h,
    };
    let bottom = frac_rect(w, h, 0.03, 0.885, 0.94, 0.085);
    let btn_w = (bottom.w - gap * 2) / 3;
    let save = Rect {
        x: bottom.x,
        y: bottom.y,
        w: btn_w,
        h: bottom.h,
    };
    let cancel = Rect {
        x: bottom.x + btn_w + gap,
        y: bottom.y,
        w: btn_w,
        h: bottom.h,
    };
    let new_day = Rect {
        x: bottom.x + 2 * (btn_w + gap),
        y: bottom.y,
        w: btn_w,
        h: bottom.h,
    };
    Layout {
        title,
        status,
        stats,
        gauge,
        time,
        message,
        track,
        prep,
        msg_steps,
        msg_apply,
        save,
        cancel,
        new_day,
        scale,
    }
}

/// Map a pixel x inside the track to world x, clamped
/// to the track's span.
pub fn track_world_x(track: &Rect, px: i32) -> f64 {
    let half = f64::from(track.w) / 2.0;
    if half <= 0.0 {
        return 0.0;
    }
    let rel = (f64::from(px - track.cx()) / half).clamp(-1.0, 1.0);
    rel * TRACK_WORLD_HALF
}

/// Map a world x back to a pixel x in the track (the
/// origin tick and the pointer dot).
fn track_pixel_x(track: &Rect, world_x: f64) -> i32 {
    let half = f64::from(track.w) / 2.0;
    track.cx() + ((world_x / TRACK_WORLD_HALF) * half) as i32
}

/// What a touch at (`px`, `py`) hits, if anything.
pub fn hit_test(lay: &Layout, px: i32, py: i32) -> Option<Hit> {
    if lay.track.contains(px, py) {
        return Some(Hit::Track);
    }
    for (i, rect) in lay.prep.iter().enumerate() {
        if rect.contains(px, py) {
            return Some(Hit::Prep(i));
        }
    }
    for (stat, (minus, plus)) in lay.msg_steps.iter().enumerate() {
        if minus.contains(px, py) {
            return Some(Hit::MessageStep(stat, -1));
        }
        if plus.contains(px, py) {
            return Some(Hit::MessageStep(stat, 1));
        }
    }
    if lay.msg_apply.contains(px, py) {
        return Some(Hit::ApplyMessage);
    }
    if lay.save.contains(px, py) {
        return Some(Hit::Save);
    }
    if lay.cancel.contains(px, py) {
        return Some(Hit::Cancel);
    }
    if lay.new_day.contains(px, py) {
        return Some(Hit::NewDay);
    }
    None
}

// -- Rasterizer (all clipped, all total) --

fn fill_rect(buf: &mut [u32], w: i32, h: i32, rect: Rect, colour: u32) {
    let x0 = rect.x.max(0);
    let y0 = rect.y.max(0);
    let x1 = (rect.x + rect.w).min(w);
    let y1 = (rect.y + rect.h).min(h);
    for y in y0..y1 {
        let row = (y * w) as usize;
        for x in x0..x1 {
            buf[row + x as usize] = colour;
        }
    }
}

fn border_rect(buf: &mut [u32], w: i32, h: i32, rect: Rect, colour: u32) {
    fill_rect(buf, w, h, Rect { h: 1, ..rect }, colour);
    fill_rect(
        buf,
        w,
        h,
        Rect {
            y: rect.y + rect.h - 1,
            h: 1,
            ..rect
        },
        colour,
    );
    fill_rect(buf, w, h, Rect { w: 1, ..rect }, colour);
    fill_rect(
        buf,
        w,
        h,
        Rect {
            x: rect.x + rect.w - 1,
            w: 1,
            ..rect
        },
        colour,
    );
}

fn fill_disc(buf: &mut [u32], w: i32, h: i32, cx: i32, cy: i32, radius: i32, colour: u32) {
    for y in (cy - radius)..=(cy + radius) {
        for x in (cx - radius)..=(cx + radius) {
            let (dx, dy) = (x - cx, y - cy);
            if dx * dx + dy * dy <= radius * radius && x >= 0 && x < w && y >= 0 && y < h {
                buf[(y * w + x) as usize] = colour;
            }
        }
    }
}

/// Pixel width of `text` at `scale`.
pub fn text_width(text: &str, scale: i32) -> i32 {
    text.chars().count() as i32 * (GLYPH_ADVANCE as i32) * scale
}

/// How one text run is drawn: integer glyph scale and
/// the 0x00RRGGBB colour.
#[derive(Clone, Copy)]
pub struct TextStyle {
    pub scale: i32,
    pub colour: u32,
}

/// Draw `text` at (`x`, `y`) (top-left), uppercased, in
/// `style`. Clips per pixel; never panics.
pub fn draw_text(buf: &mut [u32], w: i32, h: i32, x: i32, y: i32, style: TextStyle, text: &str) {
    let scale = style.scale.max(1);
    let colour = style.colour;
    let mut pen_x = x;
    for ch in text.chars() {
        let rows = glyph(ch.to_ascii_uppercase());
        for (row_i, row) in rows.iter().enumerate() {
            for (col_i, cell) in row.bytes().enumerate() {
                if cell != b'#' {
                    continue;
                }
                fill_rect(
                    buf,
                    w,
                    h,
                    Rect {
                        x: pen_x + (col_i as i32) * scale,
                        y: y + (row_i as i32) * scale,
                        w: scale,
                        h: scale,
                    },
                    colour,
                );
            }
        }
        pen_x += (GLYPH_ADVANCE as i32) * scale;
    }
}

fn draw_text_centred(buf: &mut [u32], w: i32, h: i32, rect: Rect, style: TextStyle, text: &str) {
    let tw = text_width(text, style.scale);
    let th = (GLYPH_ROWS as i32) * style.scale;
    draw_text(
        buf,
        w,
        h,
        rect.cx() - tw / 2,
        rect.cy() - th / 2,
        style,
        text,
    );
}

/// One bar's full specification: the centred label, the
/// filled fraction (clamped to 0..=1 when drawn), the
/// fill colour, and the label's text scale.
pub struct BarSpec<'a> {
    pub label: &'a str,
    pub frac: f64,
    pub fill: u32,
    pub scale: i32,
}

fn draw_bar(buf: &mut [u32], w: i32, h: i32, rect: Rect, spec: BarSpec<'_>) {
    fill_rect(buf, w, h, rect, COL_PANEL_DIM);
    border_rect(buf, w, h, rect, COL_BORDER);
    let inner_w = ((f64::from(rect.w - 2)) * spec.frac.clamp(0.0, 1.0)) as i32;
    if inner_w > 0 {
        fill_rect(
            buf,
            w,
            h,
            Rect {
                x: rect.x + 1,
                y: rect.y + 1,
                w: inner_w,
                h: rect.h - 2,
            },
            spec.fill,
        );
    }
    draw_text_centred(
        buf,
        w,
        h,
        rect,
        TextStyle {
            scale: spec.scale,
            colour: COL_TEXT,
        },
        spec.label,
    );
}

fn draw_button(
    buf: &mut [u32],
    w: i32,
    h: i32,
    rect: Rect,
    lines: &[&str],
    scale: i32,
    enabled: bool,
) {
    fill_rect(
        buf,
        w,
        h,
        rect,
        if enabled { COL_PANEL } else { COL_PANEL_DIM },
    );
    border_rect(
        buf,
        w,
        h,
        rect,
        if enabled { COL_AMBER } else { COL_BORDER },
    );
    let colour = if enabled { COL_TEXT } else { COL_DIM };
    let line_h = (GLYPH_LEADING as i32) * scale;
    let total_h = line_h * (lines.len() as i32);
    let mut y = rect.cy() - total_h / 2;
    for line in lines {
        draw_text_centred(
            buf,
            w,
            h,
            Rect {
                x: rect.x,
                y,
                w: rect.w,
                h: line_h,
            },
            TextStyle { scale, colour },
            line,
        );
        y += line_h;
    }
}

// -- The screen --

/// Render the whole game screen for `host` into `buf`
/// (`width` x `height`, 0x00RRGGBB words).
pub fn render(host: &GameHost, buf: &mut [u32], width: u32, height: u32) {
    let (w, h) = (width as i32, height as i32);
    if buf.len() < (width as usize) * (height as usize) || w <= 0 || h <= 0 {
        return;
    }
    fill_rect(buf, w, h, Rect { x: 0, y: 0, w, h }, COL_BG);
    let lay = layout(width, height, host.prep_action_count());
    let s = lay.scale;

    // Title + status + stats (the HUD: protocol `status`).
    draw_text(
        buf,
        w,
        h,
        lay.title.x,
        lay.title.y,
        TextStyle {
            scale: s + 1,
            colour: COL_AMBER,
        },
        "MAGIC COIN",
    );
    let save_word = if host.can_save() {
        "SAVE OK"
    } else {
        "SAVE NO"
    };
    draw_text(
        buf,
        w,
        h,
        lay.status.x,
        lay.status.y,
        TextStyle {
            scale: s,
            colour: COL_TEXT,
        },
        &format!(
            "LEVEL {}  CLOCK {}  {}  WINS {}/{}",
            host.level(),
            clock_text(host.clock_minute()),
            save_word,
            host.wins(),
            host.attempts()
        ),
    );
    let prep = host.prep();
    draw_text(
        buf,
        w,
        h,
        lay.stats.x,
        lay.stats.y,
        TextStyle {
            scale: s,
            colour: COL_TEXT,
        },
        &format!(
            "HP {:.2}  MP {:.2}  SP {:.2}  MULT {:.2}  #{:08X}",
            prep.hp,
            prep.mp,
            prep.sp,
            host.gauge_multiplier(),
            (host.state_hash() >> 32) as u32
        ),
    );

    // Gauge + timer bars.
    let (gauge, target) = (host.attempt_gauge().unwrap_or(0.0), host.gauge_target());
    let gauge_label = format!("GAUGE {gauge:.2} / {target:.2}");
    draw_bar(
        buf,
        w,
        h,
        lay.gauge,
        BarSpec {
            label: &gauge_label,
            frac: if target > 0.0 { gauge / target } else { 0.0 },
            fill: COL_AMBER,
            scale: s,
        },
    );
    let time_left = host.attempt_time_left_seconds();
    let time_label = match time_left {
        Some(seconds) => format!("TIME {seconds:.1}"),
        None => "TIME --".to_string(),
    };
    draw_bar(
        buf,
        w,
        h,
        lay.time,
        BarSpec {
            label: &time_label,
            frac: time_left
                .map(|seconds| seconds / host.attempt_window_seconds())
                .unwrap_or(0.0),
            fill: COL_CYAN,
            scale: s,
        },
    );

    // Message line: green after a win, red after a
    // timeout, amber for refusals, plain otherwise.
    let msg_colour = if host.last_message().starts_with("WIN") {
        COL_GREEN
    } else if host.last_message().starts_with("TIME UP") || host.last_message().starts_with("ERROR")
    {
        COL_RED
    } else {
        COL_TEXT
    };
    draw_text(
        buf,
        w,
        h,
        lay.message.x,
        lay.message.y,
        TextStyle {
            scale: s,
            colour: msg_colour,
        },
        host.last_message(),
    );

    // Swing track.
    fill_rect(buf, w, h, lay.track, COL_PANEL_DIM);
    border_rect(buf, w, h, lay.track, COL_AMBER);
    fill_rect(
        buf,
        w,
        h,
        Rect {
            x: lay.track.x,
            y: lay.track.cy(),
            w: lay.track.w,
            h: 1,
        },
        COL_BORDER,
    );
    // Centre tick (world 0) and, during an attempt, the
    // anchor tick (the attempt's first sample).
    fill_rect(
        buf,
        w,
        h,
        Rect {
            x: lay.track.cx(),
            y: lay.track.y + 2,
            w: 1,
            h: lay.track.h - 4,
        },
        COL_DIM,
    );
    if let Some(origin) = host.attempt_origin_world_x() {
        fill_rect(
            buf,
            w,
            h,
            Rect {
                x: track_pixel_x(&lay.track, origin),
                y: lay.track.y + 2,
                w: 2,
                h: lay.track.h - 4,
            },
            COL_TEXT,
        );
    }
    if host.pointer_down() {
        fill_disc(
            buf,
            w,
            h,
            track_pixel_x(&lay.track, host.pointer_world_x()),
            lay.track.cy(),
            (lay.track.h / 10).max(4),
            COL_AMBER,
        );
    }
    let track_text = if host.attempt_active() {
        "SWING"
    } else if host.last_verdict().is_some_and(|v| v.win) && host.last_message().starts_with("WIN") {
        "WIN"
    } else {
        "DRAG HERE TO SWING"
    };
    draw_text_centred(
        buf,
        w,
        h,
        Rect {
            x: lay.track.x,
            y: lay.track.y + lay.track.h / 6,
            w: lay.track.w,
            h: lay.track.h / 4,
        },
        TextStyle {
            scale: s,
            colour: COL_DIM,
        },
        track_text,
    );

    // Preparation grid.
    let attempt = host.attempt_active();
    for (i, rect) in lay.prep.iter().enumerate() {
        let Some((delta, minutes)) = host.prep_action(i) else {
            continue;
        };
        let head = format!("ACT {i} - {minutes}M");
        let deltas = format!("+{:.2} +{:.2} +{:.2}", delta.hp, delta.mp, delta.sp);
        draw_button(
            buf,
            w,
            h,
            *rect,
            &[&head, &deltas],
            (s - 1).max(1),
            !attempt,
        );
    }

    // Message steppers + APPLY.
    let stat_names = ["HP", "MP", "SP"];
    for (stat, (minus, plus)) in lay.msg_steps.iter().enumerate() {
        draw_button(buf, w, h, *minus, &["-"], s, !attempt);
        draw_button(buf, w, h, *plus, &["+"], s, !attempt);
        let group = Rect {
            x: minus.x + minus.w,
            y: minus.y,
            w: plus.x - (minus.x + minus.w),
            h: minus.h,
        };
        draw_text_centred(
            buf,
            w,
            h,
            group,
            TextStyle {
                scale: s,
                colour: COL_TEXT,
            },
            &format!("{} {:.0}", stat_names[stat], host.message_raw(stat)),
        );
    }
    draw_button(buf, w, h, lay.msg_apply, &["APPLY"], s, !attempt);

    // Bottom row.
    let save_label = if host.saved() { "SAVED" } else { "SAVE" };
    draw_button(buf, w, h, lay.save, &[save_label], s, host.can_save());
    draw_button(buf, w, h, lay.cancel, &["CANCEL"], s, attempt);
    draw_button(buf, w, h, lay.new_day, &["NEW DAY"], s, true);
}

#[cfg(test)]
mod tests {
    use super::{Hit, hit_test, layout, render, track_world_x};
    use crate::host::GameHost;
    use torogao_coin::trajectory::FIXTURE_DT_SECONDS;

    #[test]
    fn layout_hit_testing_finds_the_controls() {
        let lay = layout(1080, 2400, 15);
        assert_eq!(lay.prep.len(), 15);
        // Centre of prep button 8 -> Prep(8).
        let b = lay.prep[8];
        assert_eq!(
            hit_test(&lay, b.x + b.w / 2, b.y + b.h / 2),
            Some(Hit::Prep(8))
        );
        // Centre of the track -> Track.
        assert_eq!(
            hit_test(
                &lay,
                lay.track.x + lay.track.w / 2,
                lay.track.y + lay.track.h / 2
            ),
            Some(Hit::Track)
        );
        // Bottom row.
        assert_eq!(
            hit_test(&lay, lay.save.x + 4, lay.save.y + 4),
            Some(Hit::Save)
        );
        assert_eq!(
            hit_test(&lay, lay.new_day.x + 4, lay.new_day.y + 4),
            Some(Hit::NewDay)
        );
        // Track mapping: centre is world 0, edges clamp.
        assert_eq!(
            track_world_x(&lay.track, lay.track.x + lay.track.w / 2),
            0.0
        );
        assert!(track_world_x(&lay.track, lay.track.x + lay.track.w) > 11.0);
        assert!(track_world_x(&lay.track, lay.track.x) < -11.0);
    }

    #[test]
    fn render_draws_a_real_screen() {
        let host = GameHost::new().expect("host builds");
        let (w, h) = (480_u32, 800_u32);
        let mut buf = vec![0_u32; (w * h) as usize];
        render(&host, &mut buf, w, h);
        // Not a colour fill: many distinct words, and the
        // amber accent is on screen (title, track border).
        let distinct: std::collections::HashSet<u32> = buf.iter().copied().collect();
        assert!(distinct.len() > 4, "screen uses {} colours", distinct.len());
        assert!(buf.contains(&super::COL_AMBER), "accent drawn");
        assert!(buf.contains(&super::COL_TEXT), "text drawn");
    }

    #[test]
    fn render_changes_with_the_game_state() {
        let mut host = GameHost::new().expect("host builds");
        let (w, h) = (480_u32, 800_u32);
        let mut before = vec![0_u32; (w * h) as usize];
        render(&host, &mut before, w, h);
        assert!(host.tap_prep(8).starts_with("PREP"));
        host.touch_down(0.0);
        for x in torogao_coin::trajectory::fixture_samples() {
            host.touch_move(x);
            if host.tick(FIXTURE_DT_SECONDS).is_some() {
                break;
            }
        }
        host.touch_up();
        let mut after = vec![0_u32; (w * h) as usize];
        render(&host, &mut after, w, h);
        assert_ne!(before, after, "a won swing redraws the screen");
        assert_eq!(host.level(), 1);
    }
}
