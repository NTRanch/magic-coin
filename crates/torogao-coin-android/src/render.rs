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
    fill_ellipse(
        buf,
        w,
        h,
        Rect {
            x: cx - radius,
            y: cy - radius,
            w: radius * 2,
            h: radius * 2,
        },
        colour,
    );
}

/// Fill the ellipse inscribed in `rect` (the coin's
/// squash-and-stretch shape: the rect's aspect is the
/// stretch).
fn fill_ellipse(buf: &mut [u32], w: i32, h: i32, rect: Rect, colour: u32) {
    let (cx, cy) = (rect.cx(), rect.cy());
    let (rx, ry) = ((rect.w / 2).max(1), (rect.h / 2).max(1));
    for y in (cy - ry)..=(cy + ry) {
        for x in (cx - rx)..=(cx + rx) {
            let (dx, dy) = (x - cx, y - cy);
            let inside = (dx * dx) * (ry * ry) + (dy * dy) * (rx * rx) <= (rx * rx) * (ry * ry);
            if inside && x >= 0 && x < w && y >= 0 && y < h {
                buf[(y * w + x) as usize] = colour;
            }
        }
    }
}

/// Blend two 0x00RRGGBB colours: `a` at weight `t`,
/// `b` at 1 - t (t clamped). The rasterizer has no
/// alpha; fades are colour mixes, computed per pixel.
fn mix(a: u32, b: u32, t: f64) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |shift: u32| {
        let (ca, cb) = ((a >> shift) & 0xff, (b >> shift) & 0xff);
        (f64::from(ca) * t + f64::from(cb) * (1.0 - t)) as u32
    };
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

/// A 2 px line from `from` to `to` by fixed-step
/// interpolation — the coin's string.
fn draw_line(buf: &mut [u32], w: i32, h: i32, from: (i32, i32), to: (i32, i32), colour: u32) {
    let (x0, y0) = from;
    let (x1, y1) = to;
    let steps = (x1 - x0).abs().max((y1 - y0).abs()).max(1);
    for i in 0..=steps {
        let t = f64::from(i) / f64::from(steps);
        let x = x0 + ((f64::from(x1 - x0)) * t) as i32;
        let y = y0 + ((f64::from(y1 - y0)) * t) as i32;
        fill_rect(buf, w, h, Rect { x, y, w: 2, h: 2 }, colour);
    }
}

/// The gauge fill's colour at a fill ratio, from the
/// source's measured palette steps (`STYLE.md` item
/// 5): grey, then lavender, then violet as the gauge
/// rises. Between attempts the bar keeps its amber.
fn gauge_fill_colour(ratio: f64, attempt: bool) -> u32 {
    if !attempt {
        return COL_AMBER;
    }
    if ratio < 1.0 / 3.0 {
        0x00c8_c8c8
    } else if ratio < 2.0 / 3.0 {
        0x00d5_c4ff
    } else {
        0x0095_7fc8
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

    // Gauge + timer bars. The gauge fill steps through
    // the source's measured palette as the ratio rises;
    // the timer bar warns red in its last quarter.
    let (gauge, target) = (host.attempt_gauge().unwrap_or(0.0), host.gauge_target());
    let gauge_ratio = if target > 0.0 { gauge / target } else { 0.0 };
    let gauge_label = format!("GAUGE {gauge:.2} / {target:.2}");
    draw_bar(
        buf,
        w,
        h,
        lay.gauge,
        BarSpec {
            label: &gauge_label,
            frac: gauge_ratio,
            fill: gauge_fill_colour(gauge_ratio, host.attempt_active()),
            scale: s,
        },
    );
    let time_left = host.attempt_time_left_seconds();
    let time_frac = time_left
        .map(|seconds| seconds / host.attempt_window_seconds())
        .unwrap_or(0.0);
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
            frac: time_frac,
            fill: if host.attempt_active() && time_frac < 0.25 {
                COL_RED
            } else {
                COL_CYAN
            },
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

    // Swing track: the pendulum stage. The coin hangs
    // on a string from an anchor at the track's top
    // centre (the source pins the cord between two
    // fingers; here two dots and their midpoint), and
    // swings on the string's arc — it is presented,
    // never glued to the pointer (`STYLE.md` items
    // 1-3). The pointer itself shows as a small hollow
    // marker on the centre line: the driven target the
    // coin is chasing.
    fill_rect(buf, w, h, lay.track, COL_PANEL_DIM);
    border_rect(buf, w, h, lay.track, COL_AMBER);
    let pres = host.presentation();
    let anchor_x = lay.track.cx();
    let anchor_y = lay.track.y + lay.track.h / 8;
    // The source's screen distortion, as this raster
    // surface can carry it: during an attempt the
    // track's guide lines wave with an amplitude that
    // grows with the level (strength 0.25 x (level+1),
    // `STYLE.md` item 4).
    if host.attempt_active() {
        let amp = ((host.level() + 1) as f64 * 0.25 * 6.0).min(10.0) as i32;
        for row in 0..2 {
            let base_y = lay.track.y + lay.track.h * (1 + row * 2) / 4;
            for px in (lay.track.x + 2)..(lay.track.x + lay.track.w - 2) {
                let wave = ((f64::from(px - lay.track.x) / 28.0).sin() * f64::from(amp)) as i32;
                fill_rect(
                    buf,
                    w,
                    h,
                    Rect {
                        x: px,
                        y: base_y + wave,
                        w: 1,
                        h: 1,
                    },
                    COL_PANEL,
                );
            }
        }
    }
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
    // Coin geometry: animation space (the pointer
    // widened by the measured scale) maps onto the
    // track with the same widening, so the coin can
    // overswing the pointer's own span by that 20%.
    let anim_half = TRACK_WORLD_HALF * host.pointer_animation_scale();
    let coin_px = |world: f64| -> i32 {
        let half = f64::from(lay.track.w) / 2.0;
        lay.track.cx() + ((world / anim_half) * half) as i32
    };
    let string_len = f64::from(lay.track.h) * 0.66;
    let coin_at = |world: f64| -> (i32, i32) {
        let px = coin_px(world);
        let dx = f64::from(px - anchor_x);
        let drop = (string_len * string_len - dx * dx)
            .max(string_len * string_len * 0.12)
            .sqrt();
        (px, anchor_y + drop as i32)
    };
    let (coin_x_px, mut coin_y_px) = coin_at(pres.coin_x());
    // Win jump: an ease-out pop up off the arc; lose
    // droop: a sag below it. Both are the beats'
    // shapes from `anim` — positions only, no state.
    if let Some(f) = pres.jump_frac() {
        let pop = (std::f64::consts::PI * (f * 1.15).min(1.0)).sin();
        coin_y_px -= (pop * f64::from(lay.track.h) * 0.30) as i32;
    }
    if let Some(f) = pres.droop_frac() {
        let sag = (std::f64::consts::PI * f.min(1.0)).sin();
        coin_y_px += (sag * 8.0) as i32;
    }
    // Trail ghosts, oldest first so the freshest draws
    // last.
    for (ghost_x, age) in pres.trail().collect::<Vec<_>>().into_iter().rev() {
        let (gx, gy) = coin_at(ghost_x);
        let fade = 1.0 - age / crate::anim::TRAIL_LIFE_SECONDS;
        let r = ((f64::from(lay.track.h) / 11.0) * (0.4 + 0.6 * fade)) as i32;
        fill_disc(
            buf,
            w,
            h,
            gx,
            gy,
            r.max(2),
            mix(COL_PANEL_DIM, COL_AMBER, fade * 0.35),
        );
    }
    // The fingers and the string.
    let finger_r = (lay.track.h / 22).max(3);
    fill_disc(
        buf,
        w,
        h,
        anchor_x - finger_r * 2,
        anchor_y,
        finger_r,
        COL_DIM,
    );
    fill_disc(
        buf,
        w,
        h,
        anchor_x + finger_r * 2,
        anchor_y,
        finger_r,
        COL_DIM,
    );
    draw_line(
        buf,
        w,
        h,
        (anchor_x, anchor_y),
        (coin_x_px, coin_y_px),
        COL_TEXT,
    );
    // The coin: rim, face, the spin marker riding the
    // face, and the glint. Squash-and-stretch from the
    // presentation (volume conserving).
    let (sq_x, sq_y) = pres.squash();
    let base_r = f64::from(lay.track.h) / 11.0;
    let rx = (base_r * sq_x) as i32;
    let ry = (base_r * sq_y) as i32;
    let coin_rect = |r_x: i32, r_y: i32| Rect {
        x: coin_x_px - r_x,
        y: coin_y_px - r_y,
        w: r_x * 2,
        h: r_y * 2,
    };
    fill_ellipse(buf, w, h, coin_rect(rx + 3, ry + 3), COL_BORDER);
    fill_ellipse(buf, w, h, coin_rect(rx, ry), COL_AMBER);
    fill_ellipse(
        buf,
        w,
        h,
        coin_rect((rx * 2 / 3).max(2), (ry * 2 / 3).max(2)),
        mix(COL_AMBER, 0x00ff_ffee, 0.8 - pres.glint() * 0.5),
    );
    let spin = pres.spin();
    let (sx_off, sy_off) = (
        (spin.cos() * f64::from(rx) * 0.5) as i32,
        (spin.sin() * f64::from(ry) * 0.5) as i32,
    );
    fill_disc(
        buf,
        w,
        h,
        coin_x_px + sx_off,
        coin_y_px + sy_off,
        (rx / 4).max(2),
        COL_PANEL_DIM,
    );
    // The driven target: a small ring on the centre
    // line where the pointer is — what the coin chases.
    if host.pointer_down() {
        let tx = track_pixel_x(&lay.track, host.pointer_world_x());
        let ty = lay.track.cy();
        let tr = (lay.track.h / 16).max(3);
        fill_disc(buf, w, h, tx, ty, tr, COL_CYAN);
        fill_disc(buf, w, h, tx, ty, (tr - 2).max(1), COL_PANEL_DIM);
    }
    // Bank pops: the stroke's points float up off the
    // coin and fade.
    for pop in pres.banks() {
        let fade = 1.0 - pop.age / crate::anim::BANK_POP_LIFE_SECONDS;
        let (bx, by) = coin_at(pop.world_x);
        let rise = (pop.age * f64::from(lay.track.h) * 0.35) as i32;
        draw_text_centred(
            buf,
            w,
            h,
            Rect {
                x: bx - lay.track.w / 4,
                y: by - rise - (GLYPH_ROWS as i32) * s,
                w: lay.track.w / 2,
                h: (GLYPH_ROWS as i32) * s,
            },
            TextStyle {
                scale: s,
                colour: mix(COL_GREEN, COL_PANEL_DIM, fade),
            },
            &format!("+{:.0}", pop.points),
        );
    }
    // Track text: the setup beat names itself; a live
    // attempt says SWING; the verdict banner overrides.
    let mut track_text = if host.in_setup() {
        "READY"
    } else if host.attempt_active() {
        "SWING"
    } else {
        "DRAG HERE TO SWING"
    };
    let mut track_colour = COL_DIM;
    if let Some((banner, _)) = pres.banner() {
        match banner {
            crate::anim::Banner::Win => {
                track_text = "LEVEL UP";
                track_colour = COL_GREEN;
            }
            crate::anim::Banner::Lose => {
                track_text = "TIME UP";
                track_colour = COL_RED;
            }
        }
    }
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
            scale: s + 1,
            colour: track_colour,
        },
        track_text,
    );
    // The win flash, over everything: the source's
    // 0.2 s white fade (`STYLE.md` item 7).
    let flash = pres.flash_frac();
    if flash > 0.0 {
        let t = flash * 0.85;
        for px in buf.iter_mut() {
            *px = mix(0x00ff_ffff, *px, t);
        }
    }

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
