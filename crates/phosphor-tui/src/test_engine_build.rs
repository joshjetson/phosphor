//! What a session load and a track rebuild tell the audio thread.
//!
//! Both are built from `phosphor_app::engine_build`, which is also what the
//! offline renderer builds its own mixer from — so the stream of commands a
//! load sends is the thing an export has to agree with. A rich session
//! (every instrument, clips with controllers, insert chains with a bypassed
//! slot, both MIDI effects with a progression, a sequencer, a sampler with a
//! pad, a Drum Rack on the player's own kit, sends, a sidechain key, and
//! chains on a bus and the master) is saved, opened in a fresh app, and the
//! commands it sent are written out one per line and held to the fixture
//! beside this file. A change to what a load sends shows up as a diff of
//! that fixture, which is where it can be read and judged.

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;

    use phosphor_core::mixer::MixerCommand;
    use phosphor_core::EngineConfig;

    use crate::app::App;
    use crate::state::*;

    fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
    }

    /// A folder of the test's own, gone when the test is.
    fn scratch(tag: &str) -> phosphor_app::paths::ScratchDir {
        phosphor_app::paths::ScratchDir::new(&format!("phosphor-build-{tag}"))
    }

    fn write_wav(path: &std::path::Path, frames: usize) {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 44_100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(path, spec).unwrap();
        for i in 0..frames {
            let s = (core::f32::consts::TAU * 220.0 * i as f32 / 44_100.0).sin();
            w.write_sample((s * 20_000.0) as i32).unwrap();
        }
        w.finalize().unwrap();
    }

    fn index_of(app: &App, instrument: InstrumentType) -> usize {
        app.nav
            .tracks
            .iter()
            .position(|t| t.instrument_type == Some(instrument) && t.sequencer.is_none())
            .expect("the track is there")
    }

    /// Every instrument, and every kind of thing a track can carry.
    fn rich_session(dir: &std::path::Path) -> App {
        let mut app = app();
        for &instrument in InstrumentType::ALL {
            app.create_instrument_track(instrument);
        }

        // The sampler, with a sound on the pad under the caret.
        let wav = dir.join("kick.wav");
        write_wav(&wav, 4_410);
        app.nav.track_cursor = index_of(&app, InstrumentType::Sampler);
        app.nav.focused_pane = Pane::ClipView;
        app.do_load_sample(&wav.display().to_string());
        // Two more pads, so a load sends them as one range — and one of
        // them names a file the load test deletes, so the range carries a
        // pad with no sound behind it.
        let snare = dir.join("snare.wav");
        write_wav(&snare, 2_205);
        app.move_sampler_pad(1);
        app.do_load_sample(&snare.display().to_string());
        let gone = dir.join("gone.wav");
        write_wav(&gone, 1_000);
        app.move_sampler_pad(1);
        app.do_load_sample(&gone.display().to_string());
        let sampler_state = app.nav.tracks[index_of(&app, InstrumentType::Sampler)]
            .sampler
            .as_deref()
            .cloned()
            .expect("a sampler");
        assert!(!sampler_state.sounding_pads().is_empty(), "the sample did not land");

        // A Drum Rack on the player's own kit.
        let drums = index_of(&app, InstrumentType::DrumRack);
        app.nav.tracks[drums].kit =
            Some(Arc::new(phosphor_app::kits::UserKit::new("mine", sampler_state)));

        // The synth: clips with controllers, a chain with a bypassed slot,
        // both MIDI effects, pan, sends and a key off the drums.
        let synth = index_of(&app, InstrumentType::Synth);
        let drums_id = app.nav.tracks[drums].mixer_id;
        {
            let track = &mut app.nav.tracks[synth];
            let notes = vec![
                phosphor_core::clip::NoteSnapshot::new(60, 100, 0, 960),
                phosphor_core::clip::NoteSnapshot::new(64, 90, 960, 1920),
            ];
            let mut clip = Clip::of_notes(0, 3840, notes.clone());
            clip.controls = vec![phosphor_core::clip::ClipEvent::new(480, 0xB0, 1, 64)];
            clip.number = 1;
            let mut second = Clip::of_notes(7680, 3840, notes);
            second.number = 2;
            track.clips = vec![clip, second];
            let mut comp = FxInstance::new(
                FxType::Compressor,
                phosphor_app::fx::default_params(FxType::Compressor),
            );
            comp.bypass = true;
            track.fx_chain = vec![
                FxInstance::new(FxType::Eq, phosphor_app::fx::default_params(FxType::Eq)),
                comp,
                FxInstance::new(FxType::Delay, phosphor_app::fx::default_params(FxType::Delay)),
            ];
            let mut chord = MidiFxInstance::new(MidiFxType::Chord);
            chord.custom_chords = vec![phosphor_core::midi_fx::UserChord {
                root: 2,
                quality: 1,
                bass: 0,
                custom: [0; 8],
                custom_len: 0,
            }];
            chord.custom_name = "two".into();
            let mut arp = MidiFxInstance::new(MidiFxType::Arp);
            arp.bypass = true;
            track.midi_fx = vec![chord, arp];
            track.pan = -0.25;
            track.sends[..2].copy_from_slice(&[0.5, 0.25]);
            // The compressor's own key.
            track.fx_chain[1].key.source = drums_id;
            track.muted = true;
            track.volume = 0.5;
        }

        // A bus and the master with chains of their own, and a return level.
        for kind in [phosphor_core::project::TrackKind::Return(phosphor_core::fx::ReturnSlot::at(0)), phosphor_core::project::TrackKind::Master] {
            let bus = app.nav.tracks.iter().position(|t| t.kind == kind).unwrap();
            app.nav.tracks[bus].fx_chain =
                vec![FxInstance::new(FxType::Reverb, phosphor_app::fx::default_params(FxType::Reverb))];
            app.nav.tracks[bus].volume = 0.8;
        }
        app
    }

    /// One command as a line: its kind, who it is addressed to, and the part
    /// of its payload that can be compared.
    fn describe(cmd: &MixerCommand) -> String {
        use std::sync::atomic::Ordering::Relaxed;
        // A track built before it is sent is the same strip for the same
        // handle: one line for both, so the listing says what is built.
        let strip = |kind: &phosphor_core::project::TrackKind, handle: &phosphor_core::project::TrackHandle| {
            format!(
                "AddTrack {kind:?} id={} muted={} soloed={} armed={} volume={}",
                handle.id,
                handle.config.muted.load(Relaxed),
                handle.config.soloed.load(Relaxed),
                handle.config.armed.load(Relaxed),
                handle.config.get_volume(),
            )
        };
        match cmd {
            MixerCommand::AddTrack { kind, handle } => strip(kind, handle),
            MixerCommand::InstallTrack(track) => strip(&track.kind, &track.handle),
            // Started before it is sent or where it lands, the same box.
            MixerCommand::SetInstrument { track_id, instrument }
            | MixerCommand::InstallInstrument { track_id, instrument } => {
                format!("SetInstrument t{track_id} {}", instrument.info().name)
            }
            MixerCommand::RemoveTrack { track_id } => format!("RemoveTrack t{track_id}"),
            MixerCommand::SetGroup { track_id, group } => format!("SetGroup t{track_id} {group:?}"),
            MixerCommand::SetFrozen { track_id, region, .. } => format!("SetFrozen t{track_id} {}", region.is_some()),
            MixerCommand::SetParameter { track_id, param_index, value } => {
                format!("SetParameter t{track_id} {param_index}={value}")
            }
            MixerCommand::CreateClip { track_id, start_tick, length_ticks } => {
                format!("CreateClip t{track_id} {start_tick}+{length_ticks}")
            }
            MixerCommand::UpdateClip { track_id, clip_index, events } => {
                format!("UpdateClip t{track_id} #{clip_index} {events:?}")
            }
            MixerCommand::UpdateClipPosition { track_id, clip_index, start_tick, length_ticks } => {
                format!("UpdateClipPosition t{track_id} #{clip_index} {start_tick}+{length_ticks}")
            }
            MixerCommand::RemoveClip { track_id, clip_index } => {
                format!("RemoveClip t{track_id} #{clip_index}")
            }
            MixerCommand::SetClipRun { track_id, clip_index, run } => format!("SetClipRun t{track_id} #{clip_index} {run:?}"),
            MixerCommand::SetClipAudio { track_id, clip_index, audio } => match audio {
                Some(a) => format!(
                    "SetClipAudio t{track_id} #{clip_index} frames={} from={} gain={}",
                    a.pcm.frames(),
                    a.source_start,
                    a.gain
                ),
                None => format!("SetClipAudio t{track_id} #{clip_index} none"),
            },
            MixerCommand::DiscardRecording => "DiscardRecording".into(),
            MixerCommand::SetPattern { track_id, slot, block } => {
                format!("SetPattern t{track_id} slot{slot} {block:?}")
            }
            MixerCommand::AddFx { target, slot, effect } | MixerCommand::InstallFx { target, slot, effect } => {
                let params: Vec<f32> =
                    (0..effect.parameter_count()).map(|i| effect.get_parameter(i)).collect();
                format!("AddFx {target:?} slot{slot} {} {params:?}", effect.name())
            }
            MixerCommand::AddMidiFx { track_id, slot, fx } | MixerCommand::InstallMidiFx { track_id, slot, fx } => {
                let params: Vec<f32> =
                    (0..fx.parameter_count()).map(|i| fx.get_parameter(i)).collect();
                format!("AddMidiFx t{track_id} slot{slot} {} {params:?}", fx.name())
            }
            MixerCommand::RemoveMidiFx { track_id, slot } => format!("RemoveMidiFx t{track_id} slot{slot}"),
            MixerCommand::SetMidiFxParam { track_id, slot, param_index, value } => {
                format!("SetMidiFxParam t{track_id} slot{slot} {param_index}={value}")
            }
            MixerCommand::SetMidiFxBypass { track_id, slot, bypassed } => {
                format!("SetMidiFxBypass t{track_id} slot{slot} {bypassed}")
            }
            MixerCommand::CueMidiFx { track_id, slot, cue } => format!("CueMidiFx t{track_id} slot{slot} {cue:?}"),
            MixerCommand::SetPracticeClick { bpm, pattern } => format!("SetPracticeClick {bpm} {pattern}"),
            MixerCommand::SetLfo { track_id, slot, spec } => format!("SetLfo t{track_id} slot{slot} {spec:?}"),
            // Never part of a song's build: the playground is told by its
            // own moves.
            MixerCommand::Playground(_) => "Playground".into(),
            MixerCommand::LoopFx(_) => "LoopFx".into(),
            MixerCommand::SetSetTap(_) => "SetSetTap".into(),
            MixerCommand::RecordSet(on) => format!("RecordSet {on}"),
            MixerCommand::SetScopeTap(tap) => format!("SetScopeTap {}", tap.is_some()),
            MixerCommand::SetFxTap { target, tap } => format!("SetFxTap {target:?} {:?}", tap.as_ref().map(|t| t.slot())),
            MixerCommand::SetMonoCheck(on) => format!("SetMonoCheck {on}"),
            MixerCommand::SetTempoMap(map) => format!("SetTempoMap {map:?}"),
            MixerCommand::SetChordMap(map) => format!("SetChordMap {map:?}"),
            MixerCommand::SetMidiFxProgression { track_id, slot, chords } => {
                format!("SetMidiFxProgression t{track_id} slot{slot} {chords:?}")
            }
            MixerCommand::SetSamplerPad { track_id, pad, config, layers } => format!(
                "SetSamplerPad t{track_id} pad{pad} {config:?} layers={}",
                layers.len()
            ),
            MixerCommand::SetSamplerRange { track_id, pads } => {
                let pads: Vec<String> = pads
                    .iter()
                    .map(|(pad, config, layers, phrases)| {
                        format!("{pad}:{config:?}/{}/{}", layers.len(), phrases.len())
                    })
                    .collect();
                format!("SetSamplerRange t{track_id} {}", pads.join(" "))
            }
            MixerCommand::SetSamplerPreview { track_id, preview } => {
                format!("SetSamplerPreview t{track_id} {}", preview.is_some())
            }
            MixerCommand::SetSamplerChild { track_id, child }
            | MixerCommand::InstallSamplerChild { track_id, child } => format!(
                "SetSamplerChild t{track_id} {}",
                child.as_ref().map_or_else(|| "none".to_string(), |c| c.info().name)
            ),
            MixerCommand::SetSamplerChildParam { track_id, param_index, value } => {
                format!("SetSamplerChildParam t{track_id} {param_index}={value}")
            }
            MixerCommand::SetPartEffectParam { track_id, part, slot, param, value } => {
                format!("SetPartEffectParam t{track_id} {part}/{slot} {param}={value}")
            }
            MixerCommand::SetPartEffectBypass { track_id, part, slot, bypass } => {
                format!("SetPartEffectBypass t{track_id} {part}/{slot} {bypass}")
            }
            MixerCommand::SetWavetable { track_id, osc, table } => {
                format!("SetWavetable t{track_id} osc{osc} {} {:016x}", table.name(), table.id())
            }
            MixerCommand::SetModTap { track_id, .. } => format!("SetModTap t{track_id}"),
            MixerCommand::SetLfoCurves { track_id, curves } => format!("SetLfoCurves t{track_id} {}", curves.len()),
            MixerCommand::SetSamplerPhrases { track_id, pad, phrases } => {
                format!("SetSamplerPhrases t{track_id} pad{pad} {}", phrases.len())
            }
            MixerCommand::RemoveFx { target, slot } => format!("RemoveFx {target:?} slot{slot}"),
            MixerCommand::MoveFx { target, from, to } => format!("MoveFx {target:?} {from}->{to}"),
            MixerCommand::SetFxParam { target, slot, param, value } => {
                format!("SetFxParam {target:?} slot{slot} {param}={value}")
            }
            MixerCommand::SetFxBypass { target, slot, bypass } => {
                format!("SetFxBypass {target:?} slot{slot} {bypass}")
            }
            MixerCommand::SetSendLevel { track_id, send, gain } => {
                format!("SetSendLevel t{track_id} {send:?}={gain}")
            }
            MixerCommand::RemoveReturn { slot } => format!("RemoveReturn {slot:?}"),
            MixerCommand::SetReturn { slot, pan, pre_fader } => format!("SetReturn {slot:?} pan={pan} pre={pre_fader}"),
            MixerCommand::AddChannel { target, effect } | MixerCommand::InstallChannel { target, effect } => {
                format!("AddChannel {target:?} {}", effect.name())
            }
            MixerCommand::SetChannelParam { target, param, value } => format!("SetChannelParam {target:?} {param}={value}"),
            // The open sends, by slot; a strip with none says so.
            MixerCommand::SetSends { track_id, gains } => {
                let open: Vec<String> =
                    gains.iter().enumerate().filter(|(_, g)| **g > 0.0).map(|(slot, g)| format!("{slot}={g}")).collect();
                format!("SetSends t{track_id} {}", if open.is_empty() { "none".to_string() } else { open.join(" ") })
            }
            MixerCommand::SetPan { track_id, pan } => format!("SetPan t{track_id} {pan}"),
            MixerCommand::SetEnvelopes { track_id, envelopes } => {
                let lanes = envelopes.as_ref().map_or(0, |e| e.lanes.len());
                format!("SetEnvelopes t{track_id} {lanes}")
            }
            MixerCommand::SetKeySource { track_id, slot, source } => {
                format!("SetKeySource t{track_id} s{slot} {source:?}")
            }
            // Its buffers are built on the way, the same pad either way.
            MixerCommand::SetKeyPad { track_id, slot, pad, .. } => format!("SetKeyPad t{track_id} s{slot} {pad:?}"),
            MixerCommand::SetKeyListen { listen } => format!("SetKeyListen {listen:?}"),
            MixerCommand::SetTestTone { on } => format!("SetTestTone {on}"),
            MixerCommand::SetMidiRoute { track_id, route } => format!("SetMidiRoute t{track_id} {route:?}"),
            MixerCommand::SetClockOut { on, always } => format!("SetClockOut {on} {always}"),
            MixerCommand::FollowClock(on) => format!("FollowClock {on}"),
            MixerCommand::FollowDelay(us) => format!("FollowDelay {us}"),
            MixerCommand::SetMidiOut(_) => "SetMidiOut".to_string(),
            MixerCommand::MidiPanic => "MidiPanic".to_string(),
            MixerCommand::SetRecordTap { track_id, .. } => format!("SetRecordTap t{track_id}"),
            MixerCommand::SetCompensation(plan) => format!("SetCompensation total={}", plan.total),
            MixerCommand::SetFxParamRetimed { target, slot, param, value, plan } => {
                format!("SetFxParamRetimed {target:?} slot{slot} {param}={value} total={}", plan.total())
            }
        }
    }

    /// The commands as text, one per line.
    fn listing(cmds: &[MixerCommand]) -> String {
        cmds.iter().map(describe).collect::<Vec<_>>().join("\n") + "\n"
    }

    /// The fixture, or — when it does not match — the listing written beside
    /// the scratch directory so the difference can be read with `diff`.
    fn hold_to(fixture: &str, got: &str, name: &str, dir: &std::path::Path) {
        // A Windows checkout may hand the fixture over with CRLF endings.
        if fixture.replace("\r\n", "\n") != got {
            let out = dir.join(name);
            std::fs::write(&out, got).unwrap();
            panic!("{name} differs from the fixture; what was sent is in {}", out.display());
        }
    }

    #[test]
    fn a_session_load_sends_what_it_always_sent() {
        let dir = scratch("load");
        let mut source = rich_session(&dir);
        let path = dir.join("rich.phos");
        assert!(source.do_save(&path.display().to_string()), "the session did not save");

        // A sample that has gone missing since the save, and a track first
        // in the file whose instrument this build does not have. It used to
        // be a hole the sidechain key had to resolve past; it is kept now,
        // silent in its place, with its clips and its chain — `SetInstrument
        // t0 missing` in the fixture — so every track after it keeps its
        // number.
        std::fs::remove_file(dir.join("gone.wav")).unwrap();
        let mut file: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let tracks = file["tracks"].as_array_mut().unwrap();
        // Every key — each on its slot — names a track one place further on.
        for track in tracks.iter_mut() {
            for fx in track.get_mut("fx").and_then(serde_json::Value::as_array_mut).into_iter().flatten() {
                if let Some(key) = fx.get("key_track").and_then(serde_json::Value::as_u64) {
                    fx["key_track"] = serde_json::Value::from(key + 1);
                }
            }
        }
        let mut unknown = tracks[0].clone();
        unknown["instrument_type"] = serde_json::Value::from("theremin");
        tracks.insert(0, unknown);
        std::fs::write(&path, serde_json::to_string_pretty(&file).unwrap()).unwrap();

        let mut app = app();
        let _ = app.drain_mixer_commands();
        app.do_load(&path.display().to_string());
        let got = listing(&app.drain_mixer_commands());
        assert!(got.contains("SetSamplerRange"), "the pads did not travel as a range");
        assert!(got.contains("SetKeySource t0 s1 Some("), "the key did not survive the hole");
        hold_to(include_str!("fixtures/load_commands.txt"), &got, "load_commands.txt", &dir);
    }

    /// What you hear is what you get: the rich session, opened, played by a
    /// live engine's mixer fed exactly what the open sent it — drained under
    /// the callback's own budget — and exported by the offline renderer, are
    /// the same samples, bit for bit, on one thread or several.
    ///
    /// Compared up to the last bar: at the very end an export lets go of the
    /// held notes and rings out, where playback simply carries on.
    #[test]
    fn an_export_is_what_playback_plays() {
        export_matches_playback("playback", |_| {});
    }

    /// The same, for a song whose tempo changes inside the stretch compared
    /// — the song is three bars of 4/4 long: a jump on beat 3 of bar 1, a
    /// ramp across bar 2 into bar 3, and 7/8 from bar 2.  The live engine
    /// drains the load under its budget and the renderer applies it whole;
    /// the map's arithmetic lands both on the same ticks.
    #[test]
    fn an_export_with_tempo_changes_is_what_playback_plays() {
        export_matches_playback("playback-tempo", |source| {
            source.change_tempo_map(changing_map(), "tempo", None);
        });
    }

    /// The same, through four returns — one taking its sends before the
    /// faders, panned, fed by a track whose fader is at the bottom; one
    /// muted — with a soloed track and an EQ and a compressor on the
    /// master: the export hears the returns and the master as playback
    /// does.
    #[test]
    fn an_export_through_returns_and_the_master_is_what_playback_plays() {
        use phosphor_core::fx::ReturnSlot;
        export_matches_playback("playback-returns", |source| {
            source.add_return();
            source.add_return();
            let (c, d) = (ReturnSlot::at(2), ReturnSlot::at(3));
            let mut reverb = phosphor_app::fx::default_params(FxType::Reverb);
            phosphor_app::fx::all_wet(FxType::Reverb, &mut reverb);
            let row = source.nav.return_row(c).unwrap();
            source.nav.tracks[row].fx_chain = vec![FxInstance::new(FxType::Reverb, reverb)];
            source.nav.tracks[row].pre_fader = true;
            source.nav.tracks[row].pan = 0.5;
            let row = source.nav.return_row(d).unwrap();
            source.nav.tracks[row].fx_chain = vec![FxInstance::new(FxType::Delay, phosphor_app::fx::default_params(FxType::Delay))];
            source.nav.tracks[row].muted = true;
            let tracks: Vec<usize> = (0..source.nav.tracks.len()).filter(|&i| source.nav.tracks[i].is_live()).collect();
            for (n, &i) in tracks.iter().enumerate() {
                source.nav.tracks[i].sends[c.index()] = 0.4;
                source.nav.tracks[i].sends[d.index()] = 0.3;
                // One fader at the bottom: heard only through the send
                // that is taken before it.
                if n == 1 {
                    source.nav.tracks[i].volume = 0.0;
                }
                // Two soloed, that one among them: the rest go quiet in
                // the returns too.
                source.nav.tracks[i].soloed = matches!(n, 1 | 2);
            }
            let master = source.nav.tracks.iter().position(|t| t.is_master()).unwrap();
            source.nav.tracks[master].fx_chain = vec![
                FxInstance::new(FxType::Eq, phosphor_app::fx::default_params(FxType::Eq)),
                FxInstance::new(FxType::Compressor, phosphor_app::fx::default_params(FxType::Compressor)),
            ];
        });
    }

    /// A jump on beat 3 of bar 1, a ramp across bar 2 into bar 3, and 7/8
    /// from bar 2.
    fn changing_map() -> phosphor_core::tempo_map::TempoMap {
        use phosphor_core::tempo_map::{MeterPoint, Signature, TempoMap, TempoPoint};
        let bar = 4 * phosphor_core::transport::Transport::PPQ;
        TempoMap::new(
            vec![
                TempoPoint { tick: 0, centibpm: 12_000, ramp: false },
                TempoPoint { tick: bar / 2, centibpm: 14_350, ramp: false },
                TempoPoint { tick: bar, centibpm: 9_000, ramp: true },
                TempoPoint { tick: 2 * bar, centibpm: 17_000, ramp: false },
            ],
            vec![
                MeterPoint { tick: 0, sig: Signature::COMMON },
                MeterPoint { tick: bar, sig: Signature::new(7, 8).unwrap() },
            ],
        )
    }

    /// The same, with the recording synced: made at 100 bpm and stretched
    /// smooth along every change of that map — the jump, the ramp — as the
    /// live worker renders it and as the export does.
    #[test]
    fn an_export_with_a_recording_following_the_map_is_what_playback_plays() {
        export_matches_playback("playback-clip-stretch", |source| {
            source.change_tempo_map(changing_map(), "tempo", None);
            let voice = source.nav.tracks.iter().position(|t| t.kind == phosphor_core::project::TrackKind::Audio).unwrap();
            let audio = source.nav.tracks[voice].clips[0].audio.as_mut().unwrap();
            audio.sync = phosphor_app::stretch::SyncMode::Smooth;
            audio.bpm = Some(100.0);
        });
    }

    /// The same, with a loop on a pad that follows the song's tempo: made
    /// at 100 bpm, played at 120 by `beats`. Playback hears the render the
    /// live worker made once it landed; the export makes its own, by the
    /// same function, and the two are the same samples.
    #[test]
    fn an_export_with_a_stretched_loop_is_what_playback_plays() {
        // The pad names the file where it is, so it is kept until the song
        // has been opened again — and gone with the test.
        let dir = scratch("loop");
        export_matches_playback("playback-stretch", |source| {
            let wav = dir.join("break 100bpm.wav");
            let beat = 44_100.0 * 60.0 / 100.0;
            let spec = hound::WavSpec { channels: 1, sample_rate: 44_100, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
            let mut w = hound::WavWriter::create(&wav, spec).unwrap();
            for i in 0..(beat * 4.0) as usize {
                let into = (i as f64 % beat) as f32;
                w.write_sample(((-into / 600.0).exp() * (into * 0.15).sin() * 20_000.0) as i32).unwrap();
            }
            w.finalize().unwrap();
            source.nav.track_cursor = index_of(source, InstrumentType::Sampler);
            // The pad the clips' second note plays.
            while phosphor_app::sampler::SamplerState::note_of_pad(source.nav.tracks[source.nav.track_cursor].sampler.as_deref().unwrap().cursor) < 64 {
                source.move_sampler_pad(1);
            }
            source.do_load_sample(&wav.display().to_string());
            let layer = &source.nav.tracks[source.nav.track_cursor].sampler.as_deref().unwrap().current().layers[0];
            assert_eq!(layer.sync, phosphor_app::stretch::SyncMode::Beats, "the loop did not load synced");
        });
    }

    /// The same, with files imported the way a player brings them in: a
    /// drum loop at 48 kHz that syncs by `beats`, a voice at 96 kHz that
    /// plays as it is, and an MP3 — each converted to the song's rate,
    /// copied into its folder, saved and opened again.
    #[test]
    fn an_export_with_imported_audio_is_what_playback_plays() {
        use crate::test_audio_import::tests::{finish_import, write_loop};
        export_matches_playback("playback-import", |source| {
            // The files to bring in: the song keeps its own copies, so
            // they can go with the closure.
            let dir = scratch("import-sources");
            let drums = dir.join("drums_100bpm.wav");
            write_loop(&drums, 48_000, 2, 100.0, 8.0);
            let voice = dir.join("voice.wav");
            write_loop(&voice, 96_000, 1, 77.0, 5.0);
            let mp3 = dir.join("hook.mp3");
            let mut file = phosphor_app::export::mp3::Mp3File::create(&mp3, 44_100, 192, "hook").unwrap();
            let tone: Vec<f32> = (0..44_100 * 2).flat_map(|i| {
                let s = 0.3 * (i as f32 * 0.03).sin();
                [s, -s]
            }).collect();
            file.write(&tone).unwrap();
            file.close().and_then(phosphor_app::audio_file::PartFile::commit).unwrap();
            source.import_audio_files(vec![drums]);
            finish_import(source);
            let synced = source.nav.tracks.iter().flat_map(|t| &t.clips).filter_map(|c| c.audio.as_ref()).any(|a| a.sync == phosphor_app::stretch::SyncMode::Beats);
            assert!(synced, "the loop did not import synced");
            source.import_audio_files(vec![voice, mp3]);
            finish_import(source);
            let imported = source.nav.tracks.iter().filter(|t| t.kind == phosphor_core::project::TrackKind::Audio).count();
            assert_eq!(imported, 4, "the recording's track and three imports");
        });
    }

    /// The same, with fades: an imported drum loop cut in two by the razor,
    /// the right half trimmed so it no longer joins, crossfaded on the
    /// seam with equal power and faded out; the voice faded in and out in
    /// two other shapes. Saved and opened, so the fades cross the file too.
    #[test]
    fn an_export_with_fades_and_crossfades_is_what_playback_plays() {
        use crate::test_audio_import::tests::{finish_import, write_loop};
        use phosphor_core::fade::{Fade, FadeShape};
        use phosphor_core::transport::Transport;
        const BEAT: i64 = Transport::PPQ;
        let opened = |app: &mut App| {
            // The fades came back with the song, the crossfade crossing.
            let crossing = app.nav.tracks.iter().any(|t| (0..t.clips.len()).any(|i| phosphor_app::state::audio_fade::crossing_in(&t.clips, i)));
            let faded = app.nav.tracks.iter().flat_map(|t| &t.clips).filter(|c| c.audio.as_ref().is_some_and(|a| a.fades.any())).count();
            assert!(crossing && faded == 3, "the fades did not come back: crossing {crossing}, {faded} faded");
        };
        export_matches_playback_opened("playback-fades", |source| {
            let dir = scratch("fade-sources");
            let drums = dir.join("drums_100bpm.wav");
            write_loop(&drums, 44_100, 2, 120.0, 16.0);
            source.import_audio_files(vec![drums]);
            finish_import(source);
            let track = source.nav.tracks.iter().position(|t| t.clips.iter().any(|c| c.audio.as_ref().is_some_and(|a| a.takes[0].path.to_string_lossy().contains("import")))).expect("the loop");
            let map = Arc::clone(&source.nav.tempo);
            let whole = source.nav.tracks[track].clips[0].clone();
            let (left, mut right) = whole.cut_at(whole.start_tick + 4 * BEAT, &map).expect("a cut");
            right.trim_front(right.start_tick + BEAT / 2, &map);
            let mut left = left;
            left.trim_end(right.start_tick);
            let r = right.audio.as_mut().unwrap();
            r.fades.cross = true;
            r.fades.fade_in = Fade { ticks: BEAT, shape: FadeShape::EqualPower };
            r.fades.fade_out = Fade { ticks: 2 * BEAT, shape: FadeShape::Exp };
            left.audio.as_mut().unwrap().fades.fade_in = Fade { ticks: BEAT / 4, shape: FadeShape::Linear };
            source.nav.tracks[track].clips = vec![left, right];
            let voice = source.nav.tracks.iter().position(|t| t.clips.iter().any(|c| c.audio.as_ref().is_some_and(|a| a.gain == 0.7))).expect("the voice");
            let v = source.nav.tracks[voice].clips[0].audio.as_mut().unwrap();
            v.fades.fade_in = Fade { ticks: BEAT, shape: FadeShape::Log };
            v.fades.fade_out = Fade { ticks: 2 * BEAT, shape: FadeShape::SCurve };
            let crossed = phosphor_app::state::audio_fade::crossing_ticks(&source.nav.tracks[track].clips, 1, &map);
            assert!(crossed.is_some_and(|(before, after)| before > 0 && after > 0), "the crossfade has no room: {crossed:?}");
        }, opened);
    }

    /// The same, for a song with automation: a fader ramp and a cutoff
    /// sweep on the synth, a bent pan lane and an effect's lane on the
    /// recording, a mute lane switching a track off and on, and a fader
    /// lane under an LFO. Saved and opened first, so the lanes cross the
    /// file on their way to both engines.
    #[test]
    fn an_export_with_automation_is_what_playback_plays() {
        export_matches_playback("playback-automation", automated_song);
    }

    /// The same, with the synth's fader and cutoff lanes overridden — the
    /// player turned both knobs after opening the song: the export plays
    /// the knobs where they were turned, as playback does, and the other
    /// lanes as drawn.
    #[test]
    fn an_export_with_overridden_lanes_is_what_playback_plays() {
        use phosphor_app::envelope::{set_setting, Param};
        use phosphor_app::lfo::Target;
        export_matches_playback_opened("playback-overridden", automated_song, |app| {
            let synth = index_of(app, InstrumentType::Synth);
            let track = &mut app.nav.tracks[synth];
            let mut out = Vec::new();
            for (param, value) in [(Param::Control(Target::Volume), 0.8), (Param::Control(Target::Instrument(phosphor_dsp::synth::P_CUTOFF)), 0.65)] {
                let lane = track.automation.find(param).unwrap();
                track.automation.watch_mut(lane).unwrap().overridden = true;
                set_setting(track, param, value, &mut out);
            }
            for command in out {
                let _ = app.engine.shared.mixer_command_tx.send(command);
            }
        });
    }

    /// The same, for lanes the recorder wrote: a cutoff ridden on the synth
    /// panel in touch and the drums' mute thrown and thrown back in latch,
    /// every move by its own key while the song plays — so what an export
    /// plays of a recorded ride is what playback plays.
    #[test]
    fn an_export_with_recorded_automation_is_what_playback_plays() {
        use crate::test_support::{press, press_shift};
        use crossterm::event::KeyCode;
        use phosphor_app::envelope::Param;
        use phosphor_app::lfo::Target;
        use phosphor_app::state::{ClipTab, ClipViewFocus, Pane};
        export_matches_playback("playback-recorded", |source| {
            let bar = 4 * phosphor_core::transport::Transport::PPQ;
            let (synth, drums) = (index_of(source, InstrumentType::Synth), index_of(source, InstrumentType::DrumRack));
            press(source, KeyCode::Char(' '));
            press_shift(source, 'A');
            source.engine.transport.play();
            source.follow_automation();
            // The ride, on the synth's panel.
            source.nav.track_cursor = synth;
            source.nav.focus_pane(Pane::ClipView);
            source.nav.clip_view_visible = true;
            source.nav.clip_view_target = None;
            source.nav.clip_view.focus = ClipViewFocus::PianoRoll;
            source.nav.clip_view.clip_tab = ClipTab::InstConfig;
            source.nav.clip_view.synth_param_cursor = phosphor_dsp::synth::P_CUTOFF;
            for k in 1..=12 {
                source.engine.transport.set_position(k * bar / 8);
                press(source, KeyCode::Char(if k <= 6 { 'h' } else { 'l' }));
            }
            // The throws, in latch, on the tracks pane.
            press(source, KeyCode::Char(' '));
            press_shift(source, 'W');
            press(source, KeyCode::Char(' '));
            press(source, KeyCode::Char('2'));
            source.nav.track_cursor = drums;
            for tick in [bar + bar / 4, bar + 3 * bar / 4] {
                source.engine.transport.set_position(tick);
                press(source, KeyCode::Char('m'));
            }
            source.engine.transport.set_position(2 * bar);
            source.follow_automation();
            source.engine.transport.stop();
            source.follow_automation();
            let lanes = |t: usize, param| phosphor_app::envelope::find_live(&source.nav.tracks[t], param).is_some();
            assert!(lanes(synth, Param::Control(Target::Instrument(phosphor_dsp::synth::P_CUTOFF))), "no ride recorded");
            assert!(lanes(drums, Param::Mute), "no throws recorded");
            assert_eq!(source.nav.undo_stack.done().last().map(|s| s.label), Some("record automation"));
        });
    }

    /// A song with lanes of every kind, for the two tests above.
    fn automated_song(source: &mut App) {
        use phosphor_app::envelope::{Lane, Param};
        use phosphor_app::lfo::{Lfo, Place, Target};
        {
            let bar = 4 * phosphor_core::transport::Transport::PPQ;
            let draw = |track: &mut phosphor_app::state::TrackState, param: Param, points: &[(i64, f32)]| {
                let mut lane = Lane::on(track, param);
                for &(t, p) in points {
                    lane.write(t, p);
                }
                track.automation.add(lane).unwrap();
            };
            let synth = index_of(source, InstrumentType::Synth);
            let track = &mut source.nav.tracks[synth];
            draw(track, Param::Control(Target::Volume), &[(0, 0.3), (bar, 0.9), (2 * bar, 0.5)]);
            draw(track, Param::Control(Target::Instrument(phosphor_dsp::synth::P_CUTOFF)), &[(0, 0.1), (2 * bar, 1.0)]);
            let lfo = Lfo { depth: 40, ..Lfo::new(Target::Volume, 9) };
            let place = Place::on(track, lfo);
            track.lfos.add_place(place);
            let voice = source.nav.tracks.iter().position(|t| t.kind == phosphor_core::project::TrackKind::Audio).unwrap();
            let track = &mut source.nav.tracks[voice];
            draw(track, Param::Control(Target::Pan), &[(0, 0.0), (bar, 1.0)]);
            track.automation.get_mut(0).unwrap().bend(0, 6);
            draw(track, Param::Control(Target::Effect { slot: 0, param: 2 }), &[(0, 0.2), (bar + bar / 2, 0.8)]);
            let drums = index_of(source, InstrumentType::DrumRack);
            let track = &mut source.nav.tracks[drums];
            draw(track, Param::Mute, &[(bar / 2, 1.0), (bar, 0.0)]);
            let lane = track.automation.get_mut(0).unwrap();
            lane.toggle_hold(0);
        }
    }

    /// The same, for a song with a chord track that every instrument
    /// follows a different way — a Drum Rack asked to follow too, which it
    /// never does. Saved and opened first, so the chords and the follow
    /// modes cross the file on their way to both engines.
    #[test]
    fn an_export_with_chord_follow_is_what_playback_plays() {
        use phosphor_app::chords::{parse, ChordPoint, ChordTrack};
        use phosphor_core::midi_fx::Follow;
        export_matches_playback("playback-chords", |source| {
            let bar = 4 * phosphor_core::transport::Transport::PPQ;
            source.nav.chords = ChordTrack::new(
                ["Cm7", "F7", "Bbmaj7"]
                    .iter()
                    .enumerate()
                    .map(|(i, name)| ChordPoint { tick: i as i64 * bar, chord: parse(name).unwrap() })
                    .collect(),
            );
            source.push_chord_map();
            let modes = [Follow::Chords, Follow::Voicing, Follow::Scale];
            for (k, track) in source.nav.tracks.iter_mut().filter(|t| !t.is_bus()).enumerate() {
                track.follow = modes[k % modes.len()];
            }
        });
    }

    /// The same, for a song whose pitched tracks carry a chordulator: a
    /// left hand changing chords under a right hand that keeps playing,
    /// both hands struck together on the change, the left hand silent on
    /// one track. Saved and opened first, so the device crosses the file.
    #[test]
    fn an_export_with_a_chordulator_is_what_playback_plays() {
        use crate::state::{MidiFxInstance, MidiFxType};
        use phosphor_core::clip::NoteSnapshot;
        export_matches_playback("playback-chordulator", |source| {
            let beat = phosphor_core::transport::Transport::PPQ;
            let mut notes = Vec::new();
            for (bar, chord) in [[45u8, 48, 52, 55], [41, 45, 48, 52], [43, 47, 50, 53], [48, 52, 55, 59]].iter().enumerate() {
                let at = bar as i64 * 4 * beat;
                notes.extend(chord.iter().map(|&n| NoteSnapshot::new(n, 90, at, 4 * beat - 10)));
                for (k, pitch) in [61u8, 66, 70, 73].into_iter().enumerate() {
                    notes.push(NoteSnapshot::new(pitch + bar as u8, 100, at + k as i64 * beat, beat / 2));
                }
            }
            for (k, track) in source.nav.tracks.iter_mut().filter(|t| t.midi_fx_refusal(MidiFxType::Chordulator).is_none()).enumerate() {
                if let Some(clip) = track.clips.first_mut() {
                    clip.notes.extend(notes.iter().cloned());
                }
                let mut device = MidiFxInstance::new(MidiFxType::Chordulator);
                device.params[1] = (k % 2) as f32;
                device.params[2] = f32::from(u8::from(k == 1));
                let at = MidiFxType::Chordulator.slot_in(&track.midi_fx);
                track.midi_fx.insert(at, device);
            }
        });
    }

    /// The same, for a song whose pitched tracks walk a Tonnetz: a start
    /// chord struck under the split, then a bar of moves — flips, slides,
    /// a key held across another, the stay key — with sevenths and a bass
    /// on one track and latch on another — and a second clip after the
    /// first, of moves only. The walk starts again at the start chord when
    /// play begins and where each clip begins, so the export hears the same
    /// chords.
    #[test]
    fn an_export_with_a_tonnetz_is_what_playback_plays() {
        use crate::state::{MidiFxInstance, MidiFxType};
        use phosphor_core::clip::NoteSnapshot;
        use phosphor_core::midi_fx::tonnetz::{TONNETZ_BASS_PARAM, TONNETZ_LATCH_PARAM, TONNETZ_CHORD_PARAM};
        export_matches_playback("playback-tonnetz", |source| {
            let beat = phosphor_core::transport::Transport::PPQ;
            let mut notes = vec![NoteSnapshot::new(45, 90, 0, beat - 10), NoteSnapshot::new(48, 90, 0, beat - 10)];
            for (k, key) in [64u8, 67, 62, 69, 70, 60, 65, 71, 66].into_iter().enumerate() {
                let at = (k as i64 + 1) * beat;
                notes.push(NoteSnapshot::new(key, 70 + k as u8 * 5, at, if k == 3 { 2 * beat } else { beat - 20 }));
            }
            for (k, track) in source.nav.tracks.iter_mut().filter(|t| t.midi_fx_refusal(MidiFxType::Tonnetz).is_none()).enumerate() {
                if let Some(clip) = track.clips.first_mut() {
                    clip.notes = notes.clone();
                    let mut second = clip.clone();
                    second.start_tick = clip.start_tick + clip.length_ticks;
                    second.notes = notes.iter().skip(2).map(|n| NoteSnapshot { start_tick: n.start_tick - beat, ..n.clone() }).collect();
                    track.clips.truncate(1);
                    track.clips.push(second);
                }
                let mut device = MidiFxInstance::new(MidiFxType::Tonnetz);
                device.params[TONNETZ_CHORD_PARAM] = (k % 2) as f32;
                device.params[TONNETZ_BASS_PARAM] = (k % 3) as f32;
                device.params[TONNETZ_LATCH_PARAM] = f32::from(u8::from(k == 1));
                let at = MidiFxType::Tonnetz.slot_in(&track.midi_fx);
                track.midi_fx.insert(at, device);
            }
        });
    }

    /// The same, for the Tonnetz's other two modes: in the layers, a bar
    /// through every layer — a bass key held under a start chord, a single
    /// move, a two-step, a named V7, a move with colour, the voicing keys'
    /// octave and inversion — and on the pads, a triad, a fourth pad, one
    /// let go. Both start again at every clip, so the export hears the
    /// same chords.
    #[test]
    fn an_export_with_tonnetz_layers_and_pads_is_what_playback_plays() {
        use crate::state::{MidiFxInstance, MidiFxType};
        use phosphor_core::clip::NoteSnapshot;
        use phosphor_core::midi_fx::tonnetz::{TONNETZ_MODE_PARAM, TONNETZ_PADS_PARAM};
        for (name, mode, keys) in [
            ("playback-tonnetz-layers", 1.0, vec![(28u8, 0i64, 6i64), (36, 0, 1), (40, 0, 1), (52, 1, 1), (62, 2, 1), (79, 3, 1), (88, 4, 1), (98, 4, 1), (99, 5, 1), (48, 5, 2)]),
            ("playback-tonnetz-pads", 2.0, vec![(11, 0, 4), (12, 0, 4), (21, 0, 2), (22, 2, 3), (13, 5, 1), (100, 5, 1)]),
        ] {
            export_matches_playback(name, |source| {
                let beat = phosphor_core::transport::Transport::PPQ;
                let notes: Vec<NoteSnapshot> =
                    keys.iter().map(|&(k, at, len)| NoteSnapshot::new(k, 90, at * beat, len * beat - 10)).collect();
                for track in source.nav.tracks.iter_mut().filter(|t| t.midi_fx_refusal(MidiFxType::Tonnetz).is_none()) {
                    if let Some(clip) = track.clips.first_mut() {
                        clip.notes = notes.clone();
                        let mut second = clip.clone();
                        second.start_tick = clip.start_tick + clip.length_ticks;
                        track.clips.truncate(1);
                        track.clips.push(second);
                    }
                    let mut device = MidiFxInstance::new(MidiFxType::Tonnetz);
                    device.params[TONNETZ_MODE_PARAM] = mode;
                    device.params[TONNETZ_PADS_PARAM] = 3.0;
                    let at = MidiFxType::Tonnetz.slot_in(&track.midi_fx);
                    track.midi_fx.insert(at, device);
                }
            });
        }
    }

    /// The same, for the grid: overlapping keys across three octaves — one
    /// chord at a time, led from key to key and back to the key still
    /// held, latched on one track — and stacked, the shared notes counted,
    /// with sevenths and a bass. Both start again at every clip.
    #[test]
    fn an_export_with_a_tonnetz_grid_is_what_playback_plays() {
        use crate::state::{MidiFxInstance, MidiFxType};
        use phosphor_core::clip::NoteSnapshot;
        use phosphor_core::midi_fx::tonnetz::{
            TONNETZ_BASS_PARAM, TONNETZ_KEYS_PARAM, TONNETZ_LATCH_PARAM, TONNETZ_MODE_PARAM, TONNETZ_CHORD_PARAM,
        };
        let keys = [(65u8, 0i64, 4i64), (66, 1, 1), (64, 1, 2), (77, 3, 1), (41, 4, 2), (90, 5, 1), (65, 6, 1)];
        for (name, stack) in [("playback-tonnetz-grid", 0.0), ("playback-tonnetz-grid-stack", 1.0)] {
            export_matches_playback(name, |source| {
                let beat = phosphor_core::transport::Transport::PPQ;
                let notes: Vec<NoteSnapshot> =
                    keys.iter().map(|&(k, at, len)| NoteSnapshot::new(k, 80 + k % 30, at * beat, len * beat - 10)).collect();
                for (n, track) in source.nav.tracks.iter_mut().filter(|t| t.midi_fx_refusal(MidiFxType::Tonnetz).is_none()).enumerate() {
                    if let Some(clip) = track.clips.first_mut() {
                        clip.notes = notes.clone();
                        let mut second = clip.clone();
                        second.start_tick = clip.start_tick + clip.length_ticks;
                        track.clips.truncate(1);
                        track.clips.push(second);
                    }
                    let mut device = MidiFxInstance::new(MidiFxType::Tonnetz);
                    device.params[TONNETZ_MODE_PARAM] = 3.0;
                    device.params[TONNETZ_KEYS_PARAM] = stack;
                    device.params[TONNETZ_LATCH_PARAM] = f32::from(u8::from(n == 1));
                    device.params[TONNETZ_CHORD_PARAM] = (n % 2) as f32;
                    device.params[TONNETZ_BASS_PARAM] = (n % 3) as f32;
                    let at = MidiFxType::Tonnetz.slot_in(&track.midi_fx);
                    track.midi_fx.insert(at, device);
                }
            });
        }
    }

    /// The same, for a song with a key and one chord that starts late and
    /// stops: every instrument follows the scale — the key's before the
    /// chord and under its N.C., the chord's under it.
    #[test]
    fn an_export_with_a_song_key_is_what_playback_plays() {
        use phosphor_app::chords::{parse, ChordPoint, ChordTrack, SongKey};
        use phosphor_core::midi_fx::Follow;
        export_matches_playback("playback-key", |source| {
            let bar = 4 * phosphor_core::transport::Transport::PPQ;
            source.nav.chords = ChordTrack::new(vec![
                ChordPoint { tick: bar, chord: parse("F7").unwrap() },
                ChordPoint { tick: 2 * bar, chord: None },
            ])
            .keyed(Some(SongKey { tonic: 1, scale: 11 }));
            source.push_chord_map();
            for track in source.nav.tracks.iter_mut().filter(|t| !t.is_bus()) {
                track.follow = Follow::Scale;
            }
        });
    }

    /// The same, with plugins in the song — a CLAP sine through a CLAP
    /// gain, a VST3 sine through a VST3 delay that reports latency — and a
    /// tempo change: playback runs the plugins the open built, the export
    /// builds its own from the saved state, and the two are the same.
    #[test]
    fn an_export_with_plugins_is_what_playback_plays() {
        use crate::test_plugins::tests::fixture_plugin_as;
        use phosphor_app::plugins::Format;
        use phosphor_core::tempo_map::{MeterPoint, Signature, TempoMap, TempoPoint};
        export_matches_playback("playback-plugins", |source| {
            let pairs = [
                (Format::Clap, phosphor_test_plugin::SINE_ID.to_string(), phosphor_test_plugin::GAIN_ID.to_string()),
                (Format::Vst3, phosphor_test_plugin::vst3::id("sine"), phosphor_test_plugin::vst3::id("delay")),
            ];
            for (format, instrument, effect) in pairs {
                let instrument = fixture_plugin_as(format, &instrument, true);
                let effect = fixture_plugin_as(format, &effect, false);
                source.create_instrument_track_undoable(InstrumentType::Plugin(instrument));
                assert!(!phosphor_app::plugins::is_missing(instrument));
                let outcome = source.nav.add_fx(FxType::Plugin(effect));
                source.apply_fx_add(outcome);
            }
            let bar = 4 * phosphor_core::transport::Transport::PPQ;
            let map = TempoMap::new(
                vec![
                    TempoPoint { tick: 0, centibpm: 12_000, ramp: false },
                    TempoPoint { tick: bar, centibpm: 15_000, ramp: false },
                ],
                vec![MeterPoint { tick: 0, sig: Signature::COMMON }, MeterPoint { tick: bar, sig: Signature::new(3, 4).unwrap() }],
            );
            source.change_tempo_map(map, "tempo", None);
        });
    }

    /// Key pressure in the song, on every note, into a CLAP and a VST3
    /// sine that each press the voice of its key: saved, reopened, played
    /// and exported, the two are the same — and so is every built-in
    /// instrument, which hears the pressure and plays on unmoved.
    #[test]
    fn an_export_with_key_pressure_is_what_playback_plays() {
        use crate::test_plugins::tests::fixture_plugin_as;
        use phosphor_app::plugins::Format;
        use phosphor_core::note_pressure::NotePressure;
        export_matches_playback("playback-pressure", |source| {
            let synth = index_of(source, InstrumentType::Synth);
            let mut clips = source.nav.tracks[synth].clips.clone();
            for note in clips.iter_mut().flat_map(|c| c.notes.iter_mut()) {
                note.pressure = NotePressure::from_points(vec![(0, 30), (note.duration_ticks / 2, 127)]);
            }
            for (format, id) in [(Format::Clap, phosphor_test_plugin::SINE_ID.to_string()), (Format::Vst3, phosphor_test_plugin::vst3::id("sine"))] {
                let sine = fixture_plugin_as(format, &id, true);
                source.create_instrument_track_undoable(InstrumentType::Plugin(sine));
                let plugged = source.nav.track_cursor;
                source.nav.tracks[plugged].clips = clips.clone();
            }
            source.nav.tracks[synth].clips = clips;
        });
    }

    /// LFOs in the song — on a CLAP gain's control (a modulation on top of
    /// its value), on a VST3 sine's level (its value, once a block), on
    /// Phosphor Synth's cutoff (moved as the synth plays), on a fader and
    /// on a pan stepping by sample and hold: the export moves every one of
    /// them as playback did.
    #[test]
    fn an_export_with_lfos_is_what_playback_plays() {
        use crate::test_plugins::tests::fixture_plugin_as;
        use phosphor_app::lfo::{Division, Lfo, Shape, Target};
        use phosphor_app::plugins::Format;
        export_matches_playback("playback-lfos", |source| {
            let synth = index_of(source, InstrumentType::Synth);
            let clips = source.nav.tracks[synth].clips.clone();
            let sine = fixture_plugin_as(Format::Vst3, &phosphor_test_plugin::vst3::id("sine"), true);
            let gain = fixture_plugin_as(Format::Clap, phosphor_test_plugin::GAIN_ID, false);
            source.create_instrument_track_undoable(InstrumentType::Plugin(sine));
            let outcome = source.nav.add_fx(FxType::Plugin(gain));
            source.apply_fx_add(outcome);
            let plugged = source.nav.track_cursor;
            let fast = |target, seed| Lfo { depth: 60, division: Division::from_label("1/8").unwrap(), ..Lfo::new(target, seed) };
            let track = &mut source.nav.tracks[plugged];
            track.clips = clips;
            track.lfos.add(fast(Target::Effect { slot: 0, param: 0 }, 1));
            track.lfos.add(fast(Target::Instrument(0), 2));
            track.lfos.add(Lfo { shape: Shape::SampleHold, ..fast(Target::Pan, 3) });
            let synth = &mut source.nav.tracks[synth];
            synth.lfos.add(fast(Target::Instrument(phosphor_dsp::synth::P_CUTOFF), 4));
            synth.lfos.add(fast(Target::Volume, 5));
        });
    }

    /// Notes and steps left to chance, with tracks soloed and one muted:
    /// after a save and an open, the export plays the first time through
    /// exactly as playback does — every track throwing its own dice.
    #[test]
    fn an_export_with_chance_is_what_playback_plays() {
        use phosphor_app::sequencer::ops::{dispatch, SeqOp};
        export_matches_playback("playback-chance", |source| {
            for track in source.nav.tracks.iter_mut().filter(|t| t.kind == phosphor_core::project::TrackKind::Instrument) {
                for clip in &mut track.clips {
                    for (i, note) in clip.notes.iter_mut().enumerate() {
                        note.chance = [50, 25, 75][i % 3];
                    }
                }
                if track.sequencer.is_some() {
                    for step in 0..16u8 {
                        dispatch(track, SeqOp::SelectStep(step));
                        dispatch(track, SeqOp::ToggleStep);
                        (0..usize::from(step % 4)).for_each(|_| { dispatch(track, SeqOp::StepChanceDown); });
                    }
                    dispatch(track, SeqOp::SetPlaying(true));
                }
            }
            let sequencer = source.nav.tracks.iter().position(|t| t.sequencer.is_some()).expect("a sequencer");
            for at in [index_of(source, InstrumentType::Synth), index_of(source, InstrumentType::DX7), sequencer] {
                source.nav.tracks[at].soloed = true;
            }
        });
    }

    /// Clips that loop — a beat and a half of each instrument's clip
    /// repeating across it, a note cut at every loop end — play in an
    /// export as they play live, after a save and an open.
    #[test]
    fn an_export_with_looped_clips_is_what_playback_plays() {
        export_matches_playback("playback-clip-loop", |source| {
            for track in source.nav.tracks.iter_mut().filter(|t| t.kind == phosphor_core::project::TrackKind::Instrument) {
                for clip in &mut track.clips {
                    let length = clip.length_ticks;
                    clip.set_length(3 * phosphor_core::transport::Transport::PPQ / 2);
                    clip.toggle_loop();
                    clip.set_length(length);
                }
            }
        });
    }

    /// Linked copies — one on every instrument track after its own clips,
    /// all one group, then edited through one of them — play in an export
    /// as they play live, after a save and an open that keeps the links.
    #[test]
    fn an_export_with_linked_clips_is_what_playback_plays() {
        export_matches_playback("playback-linked", |source| {
            let id = source.nav.fresh_link_id();
            let rows: Vec<usize> = (0..source.nav.tracks.len())
                .filter(|&t| source.nav.tracks[t].kind == phosphor_core::project::TrackKind::Instrument)
                .filter(|&t| !source.nav.tracks[t].clips.is_empty())
                .collect();
            let model = source.nav.tracks[rows[0]].clips[0].clone();
            for &t in &rows {
                let track = &mut source.nav.tracks[t];
                let end = track.clips.iter().map(|c| c.start_tick + c.length_ticks).max().unwrap_or(0);
                track.clips[0].link = Some(id);
                let number = track.clips.len() + 1;
                track.clips.push(Clip { start_tick: end, number, link: Some(id), ..model.clone() });
            }
            let ppq = phosphor_core::transport::Transport::PPQ;
            source.nav.tracks[rows[0]].clips[0].notes.push(phosphor_core::clip::NoteSnapshot::new(67, 90, ppq, ppq));
            assert_eq!(source.nav.spread_link(rows[0], 0).len(), 2 * rows.len() - 1);
        });
    }

    /// A group holding two tracks — its own reverb, its fader down — plays
    /// in an export exactly as it plays live, after a save and an open.
    #[test]
    fn an_export_with_a_group_is_what_playback_plays() {
        export_matches_playback("playback-group", |source| {
            let first = index_of(source, InstrumentType::Synth);
            let strip = crate::state::TrackState::new("group 1", 0, false, phosphor_core::project::TrackKind::Group, vec![]);
            source.build_group(strip, (first, first + 1));
            let group = &mut source.nav.tracks[first];
            group.volume = 0.4;
            group.fx_chain = vec![FxInstance::new(FxType::Reverb, phosphor_app::fx::default_params(FxType::Reverb))];
        });
    }

    /// The channel EQ turned on every kind of strip — a track's lows up and
    /// highs down, one with its low cut, one switched out with its knobs
    /// kept, a group's mid swept, a return's — plays in an export exactly
    /// as it plays live, after a save and an open.
    #[test]
    fn an_export_with_channel_eqs_is_what_playback_plays() {
        use phosphor_dsp::fx::channel_eq::EqSettings;
        export_matches_playback("playback-eq", |source| {
            let flat = EqSettings::FLAT;
            let live: Vec<usize> = (0..source.nav.tracks.len()).filter(|&i| source.nav.tracks[i].is_live()).collect();
            source.nav.tracks[live[0]].eq = EqSettings { low_db: 6.0, high_db: -9.0, ..flat };
            source.nav.tracks[live[1]].eq = EqSettings { low_cut: true, mid_db: -4.5, mid_hz: 400.0, ..flat };
            source.nav.tracks[live[2]].eq = EqSettings { on: false, high_db: 15.0, ..flat };
            for &i in &live {
                source.nav.tracks[i].sends[0] = 0.3;
            }
            let first = index_of(source, InstrumentType::Synth);
            let strip = crate::state::TrackState::new("group 1", 0, false, phosphor_core::project::TrackKind::Group, vec![]);
            source.build_group(strip, (first, first + 1));
            source.nav.tracks[first].eq = EqSettings { mid_db: 8.0, mid_hz: 2_500.0, ..flat };
            let ret = source.nav.return_row(phosphor_core::fx::ReturnSlot::at(0)).unwrap();
            source.nav.tracks[ret].eq = EqSettings { high_db: -12.0, low_cut: true, ..flat };
        });
    }

    /// A vocoder on the synth on its `choir` sound, sung by the recording
    /// on the voice track, and one on the voice's own strip playing its
    /// robot: an export after a save and an open plays them exactly as
    /// playback does. The vocoder counts its control steps itself, so a
    /// render cut into the renderer's blocks is the same samples as one
    /// cut into the live engine's.
    #[test]
    fn an_export_with_a_vocoder_is_what_playback_plays() {
        use phosphor_dsp::fx::vocoder::{default_natural_params, recall, Carrier, Role, PARAM_CARRIER, PARAM_VOICE};
        export_matches_playback("playback-vocoder", |source| {
            let voice = source.nav.tracks.iter().position(|t| t.kind == phosphor_core::project::TrackKind::Audio).unwrap();
            let synth = index_of(source, InstrumentType::Synth);
            let mut sung = FxInstance::new(FxType::Vocoder, default_natural_params().to_vec());
            recall(1, &mut sung.params);
            sung.key.source = source.nav.tracks[voice].mixer_id;
            source.nav.tracks[synth].fx_chain.push(sung);
            let mut robot = FxInstance::new(FxType::Vocoder, default_natural_params().to_vec());
            robot.params[PARAM_VOICE] = Role::ALL.iter().position(|&r| r == Role::Track).unwrap() as f32;
            robot.params[PARAM_CARRIER] = Carrier::ALL.iter().position(|&c| c == Carrier::Robot).unwrap() as f32;
            source.nav.tracks[voice].fx_chain.push(robot);
        });
    }

    /// Everything the arranging tools add, in one song: tempo changes,
    /// sections and an end mark, chords, a group with a plugin on it, a
    /// frozen track and a recording that follows the tempo. `session` is
    /// where the song is saved — a freeze needs it, to put its audio
    /// beside it.
    fn everything(source: &mut App, session: &std::path::Path) {
        use crate::test_plugins::tests::fixture_plugin_as;
        use phosphor_app::chords::{parse, ChordPoint, ChordTrack};
        use phosphor_app::plugins::Format;
        let bar = 4 * phosphor_core::transport::Transport::PPQ;
        source.change_tempo_map(changing_map(), "tempo", None);
        let map = phosphor_app::state::arrange::name_section(&source.nav.tempo, 0, "intro");
        let map = phosphor_app::state::arrange::name_section(&map, 2 * bar, "verse");
        let sections = map.sections().to_vec();
        source.change_tempo_map(map.with_sections(sections, Some(4 * bar)), "sections", None);
        source.nav.chords = ChordTrack::new(
            ["Cm7", "F7"].iter().enumerate().map(|(i, name)| ChordPoint { tick: i as i64 * bar, chord: parse(name).unwrap() }).collect(),
        );
        source.push_chord_map();

        // A group round the synth and the track under it, a plugin on it.
        let first = index_of(source, InstrumentType::Synth);
        let strip = crate::state::TrackState::new("group 1", 0, false, phosphor_core::project::TrackKind::Group, vec![]);
        source.build_group(strip, (first, first + 1));
        source.nav.track_cursor = first;
        let gain = fixture_plugin_as(Format::Clap, phosphor_test_plugin::GAIN_ID, false);
        let outcome = source.nav.add_fx(FxType::Plugin(gain));
        source.apply_fx_add(outcome);
        source.nav.tracks[first].volume = 0.6;

        // The recording follows the map.
        let voice = source.nav.tracks.iter().position(|t| t.kind == phosphor_core::project::TrackKind::Audio).unwrap();
        let audio = source.nav.tracks[voice].clips[0].audio.as_mut().unwrap();
        audio.sync = phosphor_app::stretch::SyncMode::Smooth;
        audio.bpm = Some(100.0);

        // And the DX7 frozen.
        assert!(source.do_save(&session.display().to_string()));
        source.nav.track_cursor = index_of(source, InstrumentType::DX7);
        source.freeze_or_unfreeze();
        for _ in 0..4000 {
            source.poll_freeze();
            if source.freeze_job.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let dx7 = &source.nav.tracks[source.nav.track_cursor];
        assert!(dx7.frozen.as_ref().is_some_and(|f| f.pcm.is_some()), "the DX7 did not freeze");
    }

    /// Everything at once — after a save and an open, playback and the
    /// export are the same samples.
    #[test]
    fn an_export_of_everything_is_what_playback_plays() {
        let name = "playback-everything";
        // The song file export_matches_playback writes into its scratch
        // folder.
        let session = std::env::temp_dir().join(format!("phosphor-build-{name}-{}", std::process::id())).join("rich.phos");
        export_matches_playback(name, |source| everything(source, &session));
    }

    /// Everything at once survives a save, an open and a save again, byte
    /// for byte.
    #[test]
    fn everything_saves_opens_and_saves_the_same() {
        let dir = scratch("resave");
        let mut source = rich_session(&dir);
        write_wav(&dir.join("voice.wav"), 44_100 * 3);
        source.create_audio_track();
        let voice = source.nav.track_cursor;
        let take = AudioTake {
            path: std::path::PathBuf::from("voice.wav"),
            pcm: Some(phosphor_app::sampler::wav::load_wav(&dir.join("voice.wav")).unwrap()),
            skip: 0,
        };
        source.nav.tracks[voice].clips = vec![Clip::of_audio(0, 8 * phosphor_core::transport::Transport::PPQ, AudioClip::of_take(take))];
        let path = dir.join("rich.phos");
        everything(&mut source, &path);
        assert!(source.do_save(&path.display().to_string()));
        let first = std::fs::read_to_string(&path).unwrap();
        let mut app = app();
        app.do_load(&path.display().to_string());
        crate::test_support::settle_stretch(&mut app);
        assert!(app.do_save(&path.display().to_string()));
        let second = std::fs::read_to_string(&path).unwrap();
        if first != second {
            std::fs::write(dir.join("first.json"), &first).unwrap();
            std::fs::write(dir.join("second.json"), &second).unwrap();
            panic!("the second save differs from the first: diff {} {}", dir.join("first.json").display(), dir.join("second.json").display());
        }
        for word in ["\"intro\"", "\"verse\"", "Cm7", "frozen", "group 1"] {
            assert!(first.contains(word), "{word} was not saved");
        }
    }

    /// Open `shape`d rich session in a live engine and in the renderer and
    /// hold the two to the same samples.
    fn export_matches_playback(name: &str, shape: impl FnOnce(&mut App)) {
        export_matches_playback_opened(name, shape, |_| {});
    }

    /// [`export_matches_playback`], with `opened` doing to the opened song
    /// what a song file does not keep — an automated knob turned, its lane
    /// overridden — before playback and the export both hear it.
    fn export_matches_playback_opened(name: &str, shape: impl FnOnce(&mut App), opened: impl FnOnce(&mut App)) {
        use phosphor_core::project::TrackKind;

        let dir = scratch(name);
        let mut source = rich_session(&dir);
        // Something to hear on every track, one of them muted, so the mix
        // has every instrument, its effects and a mute in it.
        let clips = source.nav.tracks[index_of(&source, InstrumentType::Synth)].clips.clone();
        for track in source.nav.tracks.iter_mut().filter(|t| t.kind == TrackKind::Instrument) {
            if track.clips.is_empty() {
                track.clips = clips.clone();
            }
            track.muted = track.instrument_type == Some(InstrumentType::Rhodes);
        }
        // And a recording: an audio track playing a file from half a beat
        // into the song, past its first bar, through an effect and a pan.
        write_wav(&dir.join("voice.wav"), 44_100 * 3);
        source.create_audio_track();
        let voice = source.nav.track_cursor;
        let take = AudioTake {
            path: std::path::PathBuf::from("voice.wav"),
            pcm: Some(phosphor_app::sampler::wav::load_wav(&dir.join("voice.wav")).unwrap()),
            skip: 100,
        };
        let mut audio = AudioClip::of_take(take);
        audio.gain = 0.7;
        let half_beat = phosphor_core::transport::Transport::PPQ / 2;
        source.nav.tracks[voice].clips = vec![Clip::of_audio(half_beat, 8 * phosphor_core::transport::Transport::PPQ, audio)];
        source.nav.tracks[voice].pan = -0.4;
        source.nav.tracks[voice].fx_chain = vec![FxInstance::new(FxType::Eq, phosphor_app::fx::default_params(FxType::Eq))];
        shape(&mut source);
        let path = dir.join("rich.phos");
        assert!(source.do_save(&path.display().to_string()));
        hold_export_to_playback(&path, opened);
    }

    /// The song saved at `path` opened in a live engine and in the
    /// renderer, with `opened` done to it first, held to the same samples
    /// up to its last bar.
    pub(crate) fn hold_export_to_playback(path: &std::path::Path, opened: impl FnOnce(&mut App)) {
        hold_song_export_to_playback(path, opened, true);
    }

    /// [`hold_export_to_playback`] for a song that may hold no recording:
    /// `recorded` says whether one must reach the engine.
    pub(crate) fn hold_song_export_to_playback(path: &std::path::Path, opened: impl FnOnce(&mut App), recorded: bool) {
        use phosphor_app::render::{self, Progress, Song, Span};
        use phosphor_core::mixer::Mixer;

        // Opened, and everything the app has told its engine since it began
        // — by an app whose device runs the blocks playback is heard in
        // below, as a real one does: what it builds for the audio thread (a
        // pad key's taps among them) is sized to that device's block.
        let mut app = App::new(EngineConfig { buffer_size: render::BLOCK as u32, sample_rate: 44100 }, false, false);
        app.do_load(&path.display().to_string());
        crate::test_support::settle_stretch(&mut app);
        opened(&mut app);
        // As the first frame does: every track told its seat in the song,
        // and the lanes followed.
        app.nav.sync_tracks_to_audio();
        app.follow_automation();
        let commands = app.drain_mixer_commands();
        assert!(
            !recorded || commands.iter().any(|c| matches!(c, MixerCommand::SetClipAudio { audio: Some(_), .. })),
            "the recording did not reach the engine"
        );
        // Playback is heard as late as the plugins make the mix; the export
        // starts that much in, so its frame 0 is the song's.
        let late = commands
            .iter()
            .find_map(|c| match c {
                MixerCommand::SetCompensation(plan) => Some(plan.total * 2),
                _ => None,
            })
            .unwrap_or(0);

        // Playback: the live engine's mixer, real-time workers and all, on
        // the same harness the busy song plays through.
        let rate = 44_100;
        let tempo = app.engine.transport.tempo_bpm();
        let mut live = render::Engine::with_mixer(rate, render::BLOCK, tempo, |rx, vu, takes| {
            Mixer::new(rx, vu, takes, rate, render::BLOCK)
        });
        for command in commands {
            // Every track armed and played by the keyboard, as the one under
            // the cursor is: while the song plays back, that changes nothing
            // the mix is heard as — its clips stay in time.
            if let MixerCommand::AddTrack { handle, .. } = &command {
                handle.config.armed.store(true, std::sync::atomic::Ordering::Relaxed);
                handle.config.midi_active.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            live.send(command);
        }
        // The callback's budgeted drain, with no time passing: what a song
        // sounds like does not depend on how many callbacks it took to load.
        while live.queued() > 0 {
            live.block(0, &[]);
        }
        live.transport.play();
        let end = phosphor_app::timeline::song_end(&app.nav.tracks).expect("the song has an end");
        let last_bar = app.nav.tempo.prev_bar_line(end);
        let compared = app.nav.tempo.frames_between(0, last_bar, rate) as usize * 2;
        let mut played = Vec::new();
        while played.len() < compared + late {
            played.extend_from_slice(live.block(render::BLOCK, &[]));
        }
        played.drain(..late);
        played.truncate(compared);
        let loud = played.iter().filter(|s| s.abs() > 0.01).count();
        assert!(loud > compared / 10, "playback was mostly silence");

        // The export makes its own renders from nothing, so it is held to
        // playback as audio, not as the same buffers handed over.
        let mut song = Song::of(&app.nav);
        song.tracks.iter_mut().for_each(phosphor_app::stretch::follow::forget);
        for threads in [1, 4] {
            let mut exported = Vec::new();
            render::render(&song, Span { start: 0, end, tail: true }, rate, threads, &Progress::default(), |block| {
                exported.extend_from_slice(block);
                Ok(())
            })
            .expect("the export finishes");
            exported.truncate(compared);
            let first_difference = played.iter().zip(&exported).position(|(a, b)| a.to_bits() != b.to_bits());
            assert_eq!(first_difference, None, "{threads} thread(s): the export left playback here");
            assert_eq!(exported.len(), played.len());
        }
    }

    /// Undo bringing a track back and a duplicate are the same build as a
    /// load. When they became one, a rebuild's sampler commands moved from
    /// before the clips to the load's place, after the routing — the same
    /// commands, to a track no other command touches, so the same sound.
    #[test]
    fn a_track_rebuild_sends_what_it_always_sent() {
        let dir = scratch("rebuild");
        let mut app = rich_session(&dir);
        let _ = app.drain_mixer_commands();
        let mut got = String::new();
        for instrument in [InstrumentType::Synth, InstrumentType::Sampler, InstrumentType::DrumRack] {
            app.nav.track_cursor = index_of(&app, instrument);
            app.duplicate_current_track();
            got += &listing(&app.drain_mixer_commands());
        }
        hold_to(include_str!("fixtures/rebuild_commands.txt"), &got, "rebuild_commands.txt", &dir);
    }
}
