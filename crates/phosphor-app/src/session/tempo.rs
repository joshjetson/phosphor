//! The tempo map as a session keeps it — with the song's sections and its
//! end mark, which the map carries.
//!
//! Absent from every song of one tempo in 4/4 with no sections, so those
//! files are byte for byte what they were before maps existed; the song's
//! tempo is the transport's `tempo_bpm` either way.

use serde::{Deserialize, Serialize};

use phosphor_core::tempo_map::{centibpm, MeterPoint, SectionPoint, Signature, TempoMap, TempoPoint};

/// Every tempo point and every signature, by tick. The tempo at tick 0 is
/// written here too (and as `tempo_bpm`, for builds that know nothing of
/// maps), because a ramp can start on it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionTempoMap {
    #[serde(default)]
    pub tempos: Vec<SessionTempo>,
    #[serde(default)]
    pub signatures: Vec<SessionSignature>,
    /// The section boundaries. Absent when there are none, which is every
    /// session written before sections existed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<SessionSection>,
    /// The song's end as the player marked it, in ticks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_tick: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionSection {
    pub tick: i64,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionTempo {
    pub tick: i64,
    pub bpm: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ramp: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionSignature {
    pub tick: i64,
    pub num: u8,
    pub den: u8,
}

impl SessionTempoMap {
    /// What a session writes for `map`: nothing for a song of one tempo in
    /// 4/4.
    #[must_use]
    pub fn from_map(map: &TempoMap) -> Option<Self> {
        (!map.is_plain()).then(|| Self {
            sections: map.sections().iter().map(|s| SessionSection { tick: s.tick, name: s.name.to_string() }).collect(),
            end_tick: map.end(),
            ..Self::timing(map)
        })
    }

    /// `map`'s tempos and signatures alone, written whatever they are —
    /// what a frozen track remembers of the song it was rendered in.
    #[must_use]
    pub fn timing(map: &TempoMap) -> Self {
        Self {
            tempos: map.tempos().iter().map(|p| SessionTempo { tick: p.tick, bpm: p.bpm(), ramp: p.ramp }).collect(),
            signatures: map
                .meters()
                .iter()
                .map(|m| SessionSignature { tick: m.tick, num: m.sig.num, den: m.sig.den })
                .collect(),
            sections: Vec::new(),
            end_tick: None,
        }
    }

    /// The song's map from what a session saved: `saved`, or — with none —
    /// one tempo of `tempo_bpm` in 4/4. A signature a hand edit has broken
    /// is left out rather than refused: the song still opens, in the
    /// signatures that do read.
    #[must_use]
    pub fn to_map(saved: Option<&Self>, tempo_bpm: f64) -> TempoMap {
        let base = centibpm(tempo_bpm);
        let Some(saved) = saved else { return TempoMap::constant(base) };
        let mut tempos: Vec<TempoPoint> = saved
            .tempos
            .iter()
            .map(|t| TempoPoint { tick: t.tick, centibpm: centibpm(t.bpm), ramp: t.ramp })
            .collect();
        if tempos.is_empty() {
            tempos.push(TempoPoint { tick: 0, centibpm: base, ramp: false });
        }
        let meters = saved
            .signatures
            .iter()
            .filter_map(|s| Signature::new(s.num, s.den).map(|sig| MeterPoint { tick: s.tick, sig }))
            .collect();
        let sections = saved.sections.iter().map(|s| SectionPoint { tick: s.tick, name: s.name.as_str().into() }).collect();
        TempoMap::new(tempos, meters).with_sections(sections, saved.end_tick)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every tempo the map can hold comes back from a session as itself —
    /// through the song's own `tempo_bpm` and through the map's points.
    #[test]
    fn every_tempo_round_trips_through_a_session() {
        for centi in phosphor_core::tempo_map::MIN_CENTIBPM..=phosphor_core::tempo_map::MAX_CENTIBPM {
            let map = TempoMap::new(
                vec![
                    TempoPoint { tick: 0, centibpm: centi, ramp: false },
                    TempoPoint { tick: 3840, centibpm: centi, ramp: false },
                ],
                Vec::new(),
            );
            let saved = SessionTempoMap::from_map(&map);
            let json = serde_json::to_string(&(saved, map.base_bpm())).unwrap();
            let (saved, bpm): (Option<SessionTempoMap>, f64) = serde_json::from_str(&json).unwrap();
            assert_eq!(SessionTempoMap::to_map(saved.as_ref(), bpm), map, "{centi} hundredths of a BPM");
            assert_eq!(TempoMap::constant(centibpm(bpm)).base_centibpm(), centi);
        }
    }
}
