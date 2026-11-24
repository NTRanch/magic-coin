# Magic Coin — source presentation grammar (clean-room study)

origin_lane=ntranch, content_label=nsfw. Static-only study
(D-1588): the original was never executed. Evidence: the
estate's local copy of *Changing Her Personality With My Magic
Coin* (DLsite RJ318915, Unity Mono) — `Assembly-CSharp.dll`
disassembled with ikdasm on primo (39,403 lines, matching the
gate-verified export of 2026-11-08), and the serialized scene
data of `coinmagic_Data/level2` + `sharedassets2.assets` read
with UnityPy. Everything below is behaviour and structure;
no art, text, or code from the source ships in the build —
the presentation is re-authored in Rust against this grammar.

## The swing is a pendulum, not a cursor

1. **The coin hangs on a string.** The coin object (`goen`,
   a skinned disc mesh, 5 bones, scale 0.25, face-on) is a
   child of the holder character. Its cord (`himo`) has its
   transform re-pinned **every frame** to the midpoint
   between the holder's two finger transforms
   (`goenScr::Update`, IL_00d8–0103). The instrument is
   presented, held out — never glued to the pointer.
2. **The pointer drives a blend parameter, not the coin.**
   Per frame during an attempt, the holder's Animator gets
   `SetFloat("saiminPrm", mouseX / screenWidth × 1.2)`
   (`MainGameMode::run`, IL_209c–20c7). The measured 1.2 is
   the pointer-to-animation scale: full-right pointer
   overshoots the blend's end by 20%. The arm poses
   (clips `man_saimin1Anim` / `man_saimin2Anim`) carry the
   coin; the pointer never touches it directly.
3. **The coin lags, and the lag is the game.** The coin's
   target chases the driven pose with exponential smoothing:
   each frame the gap is multiplied by `0.01^deltaTime`
   (`himo10TargetScr::Update`) — the gap falls to 1% per
   second, a time constant of ≈ 0.217 s. Swing points bank
   when the coin's displacement relative to its driver
   changes sign (`goenScr::Update`, IL_0013–00ac): the coin
   swinging *through* the target is what scores, at
   (max |displacement|)² × 1.5, × 1.15 past displacement 8.

## The attempt's beats

4. **Setup beat: 2.0 s.** Before the timer runs there is a
   measured 2 s setup wait (`setup_wait_seconds`; run
   IL_1fb1). At setup: both sliders reset, the gauge colour
   is set **by level** (`SliderCtrl::changeColor2(level)`),
   a screen-distortion effect switches on at strength
   0.25 × (level + 1) (`UICtl::yugami`), the music pitch
   drops to 1 − 0.15 × (level + 1) (`UICtl::bgmPitch`), the
   heroine's eye animation switches to its hypnosis state
   (`Animator::Play("eye00AnimSaimin", layer 3)`), and the
   camera reframes to (1, 1.5, −10.8).
5. **Gauge life.** The hypnosis slider is set **every
   frame** to points × (hp+1)(mp+1)(sp+1) × coefficient
   (IL_20f3–2137); its fill colour **steps through a pastel
   palette as the ratio rises** (`SliderCtrl::changeColor`:
   measured literals (0.784, 0.784, 0.784) grey →
   (0.835, 0.769, 1.0) lavender → (0.584, 0.498, 0.784)
   violet, among further entries not individually read).
   The timer slider drains linearly at −dt/20 (20 s).
6. **The subject reacts with the gauge.** Every frame the
   heroine's Animator gets `SetFloat("saiminEye",
   gaugeRatio)` (IL_2148–215d), and her blink parameter is
   driven by the score itself: `Bs::mabataki = point × 20`
   (`goenScr::Update`, IL_00c1–00d3). Feedback is on the
   character, not only on the bar.
7. **Win beat (gauge ratio ≥ 1, IL_21b7–222b):** level +1,
   a **white fade of 0.2 s** (`UICtl::fadeOut(white, 0.2)`),
   a snap sound (`UIse("pachi")`), the **coin jumps**
   (`ModelCtl::goenJump` → the coin's target teleports to
   (0.8, −2, −13): a pop out of the swing plane), the
   heroine's eyes change to the new level's set, and the
   level text updates.
8. **Lose beat:** timer out → a feedback message naming the
   two corrections (swing wider, prepare better). No flash,
   no pop — the win beat's restraint is the contrast.

## What this shell can and cannot carry

The Android host is a systems shell with no character on
screen, so beats 4 (eye state, camera), 6, and the music
half of 4 have no surface here; they are recorded for the
graphical shell that owns a character. What this shell
implements, in `src/anim.rs` + `src/render.rs`: the
string-and-coin pendulum (1) with the pointer scaled by
the measured 1.2 (2), the measured exponential chase and
crossing banks (3), the 2 s setup beat before the timer
runs (4), the palette-stepping gauge (5), and the win
beat — 0.2 s white flash, coin jump pop, level text (7) —
against the lose beat's plain message (8). The chase and
the 1.2 scale also discharge the presentation half of
ledger obligation `coin.pointer-animation-scale`, open
since the 2026-11-16 pilot for want of a rendering shell.
