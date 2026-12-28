//! Keys → the pitch shifter's panel: how each knob moves, the `sound` row
//! that recalls a whole setting, and the word a mode change leaves.
//!
//! The panel answers to the house grammar `fx_keys` holds once. What is
//! here is the step each control takes: the semitones stride by an octave,
//! because an octave is the big step every musician expects of a pitch
//! knob; the cents by ten; the glide walks a table of round times.

use super::*;

use phosphor_app::plugins::latency::words;
use phosphor_dsp::fx::pitch::{
    mode_latency, mode_of, natural_param, recall, uses, Mode, PARAM_CENTS, PARAM_FORMANT, PARAM_GLIDE, PARAM_MODE,
    PARAM_SEMI, PARAM_SOUND, SOUNDS,
};

/// The glide's round times, in milliseconds, a press apart.
const GLIDE_STEPS: [f32; 22] = [
    15.0, 20.0, 25.0, 30.0, 40.0, 50.0, 60.0, 80.0, 100.0, 120.0, 150.0, 200.0, 250.0, 300.0, 400.0, 500.0, 600.0,
    800.0, 1000.0, 1200.0, 1500.0, 2000.0,
];
/// Glide presses a stride is worth: three is about a doubling.
const GLIDE_STRIDE: i32 = 3;

impl App {
    /// Turn the pitch shifter control under the cursor.
    pub(super) fn adjust_pitch_control(&mut self, delta: i32, coarse: bool) {
        let Some(control) = self.fx_param_here() else { return };
        let Some(info) = natural_param(control) else { return };
        let Some(params) = self.fx_params() else { return };
        if !uses(params, control) {
            let why = crate::ui::fx::pitch_why_not(control);
            self.status_message = Some((why.into(), std::time::Instant::now()));
            return;
        }
        let current = params.get(control).copied().unwrap_or(info.default);
        let next = match control {
            PARAM_SOUND => step_list(current, delta, SOUNDS.len()),
            PARAM_MODE => step_list(current, delta, Mode::ALL.len()),
            // A switch turns rather than toggles: right is the second
            // position, as on every other switch on a panel.
            PARAM_FORMANT => f32::from(delta > 0),
            PARAM_SEMI => current + (delta * if coarse { 12 } else { 1 }) as f32,
            PARAM_GLIDE => glide_step(current, if coarse { delta * GLIDE_STRIDE } else { delta }),
            _ => current + (delta * if coarse { 10 } else { 1 }) as f32,
        };
        let next = next.clamp(info.min, info.max);
        let slot = self.nav.clip_view.fx.slot.unwrap_or(0);
        self.set_fx_param_here(slot, control, next);
        if control == PARAM_SOUND && next != current {
            self.recall_pitch_sound(slot, next as usize);
        } else if control == PARAM_MODE && next != current {
            self.say_pitch_mode();
        } else if control == PARAM_CENTS && next == 0.0 && current != 0.0 {
            self.status_message = Some(("cents: 0, on the semitone".into(), std::time::Instant::now()));
        }
    }

    /// Write a sound's whole setting, on both sides. Done here rather than
    /// inside the effect, as the time processor's sounds are, so one
    /// `set_parameter` is always one control and a session load cannot
    /// depend on order. The writes fold into the one undo step the row's
    /// own turn began.
    fn recall_pitch_sound(&mut self, slot: usize, index: usize) {
        let Some(mut params) = self.fx_params().map(<[f32]>::to_vec) else { return };
        let before = params.clone();
        let mode_before = mode_of(&before);
        recall(index, &mut params);
        for (control, (&now, &was)) in params.iter().zip(&before).enumerate() {
            if now != was {
                self.set_fx_param_here(slot, control, now);
            }
        }
        if mode_of(&params) != mode_before {
            self.say_pitch_mode();
        } else {
            self.status_message = Some((format!("sound: {}", SOUNDS[index].name), std::time::Instant::now()));
        }
    }

    /// A mode change moves the track's delay, and the whole mix moves with
    /// it — while playing, a moment heard again or skipped, crossed over in
    /// 20 ms. Say the new delay in the panel's own words for it, and on a
    /// track being played through live say plainly when it is too late.
    fn say_pitch_mode(&mut self) {
        let Some(params) = self.fx_params() else { return };
        let mode = mode_of(params);
        let late = mode_latency(mode, f64::from(self.nav.sample_rate));
        let late = words(late as u32, self.nav.sample_rate).unwrap_or_default();
        let name = Mode::LABELS[Mode::ALL.iter().position(|&m| m == mode).unwrap_or(0)];
        // Short enough for the bottom bar of the smallest terminal. Played
        // through live is what the mix does not hold back: the armed track
        // the keyboard plays, or an armed audio track monitoring its input.
        let live = self.nav.tracks.get(self.nav.track_cursor).is_some_and(|t| {
            t.handle.as_ref().is_some_and(|h| phosphor_core::mixer::compensation::is_monitored(h, t.kind))
        });
        // Tight playing is felt late from about 20 ms on, and tape listens
        // far enough ahead to join an 808's sub that it is past that: only
        // the harmonizer is quick enough to play through, so the other two
        // say how late they are and point to it.
        let said = if live && mode != Mode::Harmonizer {
            let ms = |mode| (mode_latency(mode, f64::from(self.nav.sample_rate)) as f64 * 1000.0 / f64::from(self.nav.sample_rate)).round();
            format!("{name} lags {} ms live \u{00b7} harmonizer is {} ms", ms(mode), ms(Mode::Harmonizer))
        } else {
            format!("mode {name} \u{00b7} {late} \u{00b7} mix moves too")
        };
        self.status_message = Some((said, std::time::Instant::now()));
    }
}

/// A glide moved `presses` steps along its table, from the nearest step to
/// where it is.
fn glide_step(value: f32, presses: i32) -> f32 {
    let above = GLIDE_STEPS.iter().position(|&s| s >= value).unwrap_or(GLIDE_STEPS.len() - 1) as i32;
    // From between two steps the first press up lands on the step above,
    // which is already `above`, so it counts one press less.
    let between_going_up = GLIDE_STEPS[above as usize] != value && presses > 0;
    let next = above + presses - i32::from(between_going_up);
    GLIDE_STEPS[next.clamp(0, GLIDE_STEPS.len() as i32 - 1) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The glide walks its table both ways, from a step or from between two.
    #[test]
    fn the_glide_walks_round_times() {
        assert_eq!(glide_step(30.0, 1), 40.0);
        assert_eq!(glide_step(30.0, -1), 25.0);
        assert_eq!(glide_step(15.0, -1), 15.0);
        assert_eq!(glide_step(2000.0, 1), 2000.0);
        assert_eq!(glide_step(35.0, 1), 40.0, "between two, up lands on the next");
        assert_eq!(glide_step(35.0, -1), 30.0, "between two, down lands on the last");
        assert_eq!(glide_step(30.0, GLIDE_STRIDE), 60.0);
    }
}
