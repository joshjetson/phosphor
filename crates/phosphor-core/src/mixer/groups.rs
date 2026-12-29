//! Summing folders: tracks that play into a group, and the group that plays
//! into the master.
//!
//! A group is a track with no instrument. Its children's faders, pans and
//! meters run as ever, but where they would add into the master they add
//! into the group's own buffers — the place an instrument would have
//! written — and once every track is mixed, each group runs its inserts on
//! that sum and goes through its own fader into the master. Sends stay
//! where the children put them, straight to the buses: the folder Ableton
//! and Logic's summing stack have, not a pre-fader stem.
//!
//! Positions are worked out when the track list or a membership changes,
//! never in the block, and a song with no group skips every line here.

use super::*;

impl Mixer {
    /// Each track's group as a position in the list, and whether the song
    /// has groups at all. After every command that adds, removes or
    /// regroups a track — not every block. A walk of the list per track:
    /// for the few dozen tracks a song has, a few thousand comparisons on
    /// the one callback that applies the command, and no allocation.
    pub(super) fn resolve_groups(&mut self) {
        self.has_groups = self.tracks.iter().any(|t| t.kind == TrackKind::Group);
        for index in 0..self.tracks.len() {
            let at = self.tracks[index]
                .group
                .and_then(|id| self.tracks.iter().position(|t| t.id == id && t.kind == TrackKind::Group));
            self.tracks[index].group_at = at.filter(|&g| g != index);
        }
    }
}

/// Which tracks solo keeps audible through their family this block: the
/// children of a soloed group, and the group of a soloed child — soloing a
/// guitar inside its folder must not silence the folder it plays through.
/// One walk of the list.
pub(super) fn mark_solo_kin(tracks: &mut [AudioTrack]) {
    for track in tracks.iter_mut() {
        track.solo_kin = false;
    }
    for index in 0..tracks.len() {
        let Some(group) = tracks[index].group_at else { continue };
        if tracks[group].handle.config.is_soloed() {
            tracks[index].solo_kin = true;
        }
        if tracks[index].handle.config.is_soloed() {
            tracks[group].solo_kin = true;
        }
    }
}

/// The fader the strip at `index` plays at this block: its volume, or
/// `None` when it is muted or soloed out — or when the group it plays in
/// is, so a muted group silences its tracks' sends as well as their sum,
/// the ones taken before the fader too. A fader at the bottom is `Some`
/// of nothing: heard, at no level, its pre-fader sends still open. One
/// look at the group, by position.
///
/// A mute lane takes the place of the player's mute. On its own strip it
/// mutes in the strip's gains, ramped over a step (see
/// [`super::envelopes`]). On the group a track plays in, it closes the
/// track's sends as the group's mute button does: ramped over a step by
/// the gate the mix takes them through (see `mix_strip`), so they are
/// already shut when a block the lane holds muted from end to end comes —
/// and that block silences the track here, as the button would, with
/// nothing left to cut.
pub(super) fn strip_volume(tracks: &[AudioTrack], index: usize, any_solo: bool) -> Option<f32> {
    let heard = |track: &AudioTrack, own: bool| {
        let muted = match (track.env.has_mute_lane(), own) {
            (true, true) => false,
            (true, false) => track.env.muted_through(),
            (false, _) => track.handle.config.is_muted(),
        };
        let soloed = track.handle.config.is_soloed() || track.solo_kin;
        is_audible(track.kind, muted, soloed, any_solo)
    };
    let track = &tracks[index];
    let group_heard = track.group_at.is_none_or(|g| heard(&tracks[g], false));
    (heard(track, true) && group_heard).then(|| track.handle.config.get_volume())
}

/// A track and the group it plays into, both to write. Never the same
/// track: `resolve_groups` sees to it.
pub(super) fn with_group(tracks: &mut [AudioTrack], index: usize, group: usize) -> (&mut AudioTrack, &mut AudioTrack) {
    if index < group {
        let (before, from) = tracks.split_at_mut(group);
        (&mut before[index], &mut from[0])
    } else {
        let (before, from) = tracks.split_at_mut(index);
        (&mut from[0], &mut before[group])
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{add_armed_synth, make_note_on, setup_mixer};
    use super::*;

    /// A group with two synths in it, each playing middle C. Returns the
    /// mixer, the channel and the handles: group, then the two children.
    fn grouped() -> (Mixer, Sender<MixerCommand>, Arc<Transport>, [Arc<TrackHandle>; 3]) {
        let (mut mixer, tx, _clip_rx, transport) = setup_mixer();
        let group = Arc::new(TrackHandle::new(10, TrackKind::Group));
        tx.send(MixerCommand::AddTrack { kind: TrackKind::Group, handle: group.clone() }).unwrap();
        let a = add_armed_synth(&tx, 0);
        let b = add_armed_synth(&tx, 1);
        for id in [0, 1] {
            tx.send(MixerCommand::SetGroup { track_id: id, group: Some(10) }).unwrap();
        }
        let mut output = vec![0.0f32; 512];
        mixer.process(&mut output, &[], &transport);
        (mixer, tx, transport, [group, a, b])
    }

    /// The loudest sample of a few blocks with middle C played into the
    /// children.
    fn peak(mixer: &mut Mixer, transport: &Transport, handles: &[Arc<TrackHandle>]) -> f32 {
        for h in handles {
            h.config.midi_active.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        let mut output = vec![0.0f32; 512];
        mixer.process(&mut output, &[make_note_on(60, 110)], transport);
        let mut peak = 0.0f32;
        for _ in 0..20 {
            output.fill(0.0);
            mixer.process(&mut output, &[], transport);
            peak = peak.max(output.iter().fold(0.0, |a, &s| a.max(s.abs())));
        }
        peak
    }

    /// The group's fader is in the children's path, and its meter moves
    /// while they play.
    #[test]
    fn children_play_through_the_groups_fader() {
        let (mut mixer, _tx, transport, [group, a, b]) = grouped();
        assert!(peak(&mut mixer, &transport, &[a, b]) > 0.01, "nothing came through the group");
        assert!(group.vu.get().0 > 0.0, "the group's meter did not move");

        let (mut mixer, _tx, transport, [group, a, b]) = grouped();
        group.config.set_volume(0.0);
        assert!(peak(&mut mixer, &transport, &[a, b]) < 1.0e-6, "the group's fader is not in the path");
    }

    /// Muting the group silences its children; soloing a child keeps its
    /// group open; soloing the group keeps its children.
    #[test]
    fn mute_and_solo_follow_the_family() {
        let (mut mixer, tx, transport, [group, a, b]) = grouped();
        group.config.muted.store(true, std::sync::atomic::Ordering::Relaxed);
        // Sending to a bus too: a muted group silences its tracks' sends.
        for track_id in [0, 1] {
            tx.send(MixerCommand::SetSendLevel { track_id, send: crate::fx::ReturnSlot::at(0), gain: 0.5 }).unwrap();
        }
        assert!(peak(&mut mixer, &transport, &[a.clone(), b.clone()]) < 1.0e-6, "a muted group let its children through");

        // A group soloed out goes quiet with its sends too: a track outside
        // it is soloed.
        let (mut mixer, tx, transport, [_group, a, b]) = grouped();
        let outside = add_armed_synth(&tx, 2);
        outside.config.soloed.store(true, std::sync::atomic::Ordering::Relaxed);
        outside.config.set_volume(0.0);
        for track_id in [0, 1] {
            tx.send(MixerCommand::SetSendLevel { track_id, send: crate::fx::ReturnSlot::at(0), gain: 0.5 }).unwrap();
        }
        assert!(peak(&mut mixer, &transport, &[a.clone(), b.clone()]) < 1.0e-6, "a soloed-out group's sends sounded");

        let (mut mixer, _tx, transport, [_group, a, b]) = grouped();
        a.config.soloed.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(peak(&mut mixer, &transport, &[a.clone(), b.clone()]) > 0.01, "soloing a child silenced its group");

        let (mut mixer, _tx, transport, [group, a, b]) = grouped();
        group.config.soloed.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(peak(&mut mixer, &transport, &[a, b]) > 0.01, "soloing the group silenced its children");
    }

    /// Out of the group, a track plays straight to the master again.
    #[test]
    fn ungrouped_children_play_to_the_master() {
        let (mut mixer, tx, transport, [group, a, b]) = grouped();
        group.config.set_volume(0.0);
        for id in [0, 1] {
            tx.send(MixerCommand::SetGroup { track_id: id, group: None }).unwrap();
        }
        assert!(peak(&mut mixer, &transport, &[a, b]) > 0.01, "taken out of the group, the children stayed in it");
    }

    /// A key can never name a group: its sum is made after every keyed
    /// strip, so the track keys off itself instead. Another track is a key.
    #[test]
    fn a_group_is_never_a_key() {
        let (mut mixer, tx, transport, _) = grouped();
        // The key lives on a slot; a key listen resolves it whatever the
        // slot's effect wants.
        tx.send(MixerCommand::AddFx {
            target: crate::fx::FxTarget::Track(0),
            slot: 0,
            effect: Box::new(crate::fx::Gain::at(0.0)),
        })
        .unwrap();
        tx.send(MixerCommand::SetKeySource { track_id: 0, slot: 0, source: Some(10) }).unwrap();
        tx.send(super::super::tests::listen(Some(0))).unwrap();
        let mut output = vec![0.0f32; 512];
        mixer.process(&mut output, &[], &transport);
        let track = mixer.tracks.iter().find(|t| t.id == 0).unwrap();
        assert!(!track.keyed, "a track keyed off its group");
        tx.send(MixerCommand::SetKeySource { track_id: 0, slot: 0, source: Some(1) }).unwrap();
        mixer.process(&mut output, &[], &transport);
        let track = mixer.tracks.iter().find(|t| t.id == 0).unwrap();
        assert!(track.keyed, "a track could not key off another track");
    }
}
