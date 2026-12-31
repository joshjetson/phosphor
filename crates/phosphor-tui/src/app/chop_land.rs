//! App methods: the chop landing — Enter on a setting, or `c` — and the
//! clip that replays it.
//!
//! The slices go on the keys and, with the clip row on, a clip of notes
//! replays them in time: over the clip they came from, for a chop of the
//! timeline (see `audio_chop`), or on the next free bar, for a chop on the
//! pads. One undo step takes back the slices and the notes, and — on a
//! sampler made for the chop — the track and the source's mute with them.

use super::*;

use phosphor_app::sampler::chop::land::{span_label, Feel};
use phosphor_app::sampler::chop::plan::ChopPlan;
use phosphor_app::sampler::chop::replay::{self, Replay};

use crate::state::undo::UndoScope;

impl App {
    /// Put the slices on the keys, or say why not.
    pub(crate) fn land_chop(&mut self) {
        let Some(track_idx) = self.cursor_sampler_track() else { return };
        let Some(chop) = self.nav.sampler_chop.as_deref() else { return };
        let Some(sampler) = self.nav.tracks[track_idx].sampler.as_deref() else { return };
        if chop.plan.waiting().is_some() {
            return self.flash("still listening \u{00b7} the cuts come when it is done \u{00b7} esc stops");
        }
        // Asked before a checkpoint is spent: a refusal changes nothing and
        // must leave nothing on the undo stack either.
        if let Some(reason) = chop.plan.refusal(sampler) {
            self.flash(reason);
            return;
        }
        let plan = chop.plan.clone();
        // With a replay clip the step holds the clips too: one `u` takes the
        // slices and the notes that play them, never one without the other.
        let scope = if plan.clip {
            UndoScope::SamplerAndClips { track_idx }
        } else {
            UndoScope::Sampler { track_idx }
        };
        let before = self.nav.undo_checkpoint(scope);
        let Some(sampler) = self.nav.tracks[track_idx].sampler.as_mut() else { return };
        let landing = match plan.land(sampler) {
            Ok(landing) => landing,
            Err(reason) => {
                self.flash(reason);
                return;
            }
        };
        sampler.cursor = landing.first;
        // The keys the chop covers — and, when the bed turned from keys to
        // pads, every key either mode was sounding, because the zones have
        // just gone quiet and the engine has to hear that too.
        let pads: Vec<usize> = if landing.switched_to_pads {
            sampler.sounding_pads()
        } else {
            (landing.first..landing.first + landing.count).collect()
        };
        let replayed = plan.clip.then(|| self.write_replay_clip(track_idx, &plan, landing.first)).flatten();
        // On a sampler made for this chop from a clip, the track, its pads
        // and the source's mute are the one step.
        let muted = match self.land_chop_bridge(track_idx, replayed.is_some()) {
            Some(muted) => muted,
            None => {
                self.nav.commit_undo(before, "chop");
                String::new()
            }
        };
        self.sync_sampler_pads(track_idx, pads);
        // What it landed with is what the next chop opens with.
        phosphor_app::sampler::chop::prefs::remember(&plan);
        self.stop_chop_listening();
        self.nav.sampler_chop = None;
        self.nav.clip_view.sampler.layer = 0;
        self.stop_sampler_preview();

        let choke = match landing.choke {
            Some(group) => format!(" \u{00b7} choke {group}"),
            None if plan.feel == Feel::Break => " \u{00b7} every choke group was taken".into(),
            None => String::new(),
        };
        let bed = if landing.switched_to_pads { " \u{00b7} the bed is on pads" } else { "" };
        let clip = replayed.unwrap_or_default();
        // As played, a chord played again shares its key: say both counts.
        let cuts = plan.cuts().len();
        let what = match (cuts, landing.count) {
            (1, _) => "1 slice on".to_string(),
            (cuts, keys) if cuts > keys => format!("{cuts} slices on {keys} keys,"),
            (cuts, _) => format!("{cuts} slices on"),
        };
        self.flash(format!(
            "chopped \u{00b7} {what} {}{choke}{bed}{clip}{muted} \u{00b7} u takes it back",
            span_label(landing.first, landing.count),
        ));
    }

    /// Put the clip that replays the chop on the track, and say where — the
    /// words for the landing's flash. `None` when there was nothing to
    /// replay, which a chop that has landed never is.
    ///
    /// The piano roll is pointed at it, so the notes are what a player sees
    /// when they Tab over to move them — the bounce's courtesy.
    fn write_replay_clip(&mut self, track_idx: usize, plan: &ChopPlan, first: usize) -> Option<String> {
        let keys = plan.slice_keys();
        let (replay, bpm) = match self.bridge_over() {
            // From the timeline: over the clip it was cut from, exactly.
            Some(over) => (replay::replay_over(plan.pcm(), &plan.slices(), &keys, first, over, &self.nav.tempo)?, None),
            None => {
                let playhead = self.engine.transport.position_ticks();
                // A synced break plays its slices at the song's tempo, so
                // they are timed at the break's own; an unsynced one plays
                // at its own speed, so it is timed at the song's.
                let bpm = plan.source().synced_bpm().unwrap_or_else(|| self.nav.tempo.bpm_at(playhead));
                let clips = &self.nav.tracks.get(track_idx)?.clips;
                let replay = replay::replay(plan.pcm(), &plan.slices(), first, bpm, playhead, clips, &self.nav.tempo)?;
                (replay, Some(bpm))
            }
        };
        let clip_index = self.place_clip(track_idx, replay.clip());
        self.nav.target_clip(track_idx, clip_index);
        Some(replay_words(&replay, bpm))
    }
}

/// Where the replay went, for the landing's flash. A break at the song's
/// tempo — or synced to it — fills whole bars and loops on the bar line;
/// one that does not still plays exactly as recorded, and the player is
/// owed the number that says why it will not line up. A replay over its
/// clip is as long as the clip, and needs no such number.
fn replay_words(replay: &Replay, bpm: Option<f64>) -> String {
    let whole = (replay.bars_exact - replay.bars_exact.round()).abs() < 0.02;
    match bpm {
        Some(bpm) if !whole => format!(
            " \u{00b7} clip at bar {} \u{00b7} the break runs {:.2} bars at {bpm:.0} BPM",
            replay.bar, replay.bars_exact,
        ),
        _ => format!(" \u{00b7} clip at bar {}", replay.bar),
    }
}
