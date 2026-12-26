//! What the wavetable synth keeps beyond its knobs, as songs and presets
//! write it: each LFO's drawn curve. Optional everywhere it appears and
//! absent until a curve is drawn, so every file written before — and every
//! file of every other instrument — reads and writes byte for byte as it
//! did.

use std::sync::Arc;

use phosphor_dsp::wavetable::panel::LFOS;
use phosphor_plugin::curve::{Curve, Point};
use serde::{Deserialize, Serialize};

/// The synth's drawn curves as a file holds them: one list of points an
/// LFO, each point `[place, level, bend]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedCurves(pub Vec<Vec<[f32; 3]>>);

impl SavedCurves {
    /// A track's or a preset's curves, as written.
    #[must_use]
    pub fn from_curves(curves: &[Curve]) -> Self {
        Self(curves.iter().map(|c| c.points().iter().map(|p| [p.x, p.y, p.bend]).collect()).collect())
    }

    /// The curves back, one an LFO: a file with fewer has the default curve
    /// where it stops, and points past the thirty-two a curve holds, or
    /// out of range, are kept to it as any curve keeps them.
    #[must_use]
    pub fn to_curves(&self) -> Arc<[Curve]> {
        (0..LFOS)
            .map(|l| {
                self.0.get(l).map_or_else(Curve::default, |points| {
                    let points: Vec<Point> = points.iter().map(|&[x, y, bend]| Point::new(x, y, bend)).collect();
                    Curve::new(&points)
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Curves written and read back are the curves; a short or empty file
    /// reads as the defaults where it stops; the JSON is the plain shape.
    #[test]
    fn curves_survive_the_file() {
        let drawn = Curve::new(&[Point::new(0.0, -0.5, 0.25), Point::new(0.5, 1.0, -0.5)]);
        let curves: Arc<[Curve]> = (0..LFOS).map(|l| if l == 1 { drawn } else { Curve::default() }).collect();
        let saved = SavedCurves::from_curves(&curves);
        let json = serde_json::to_string(&saved).unwrap();
        let back: SavedCurves = serde_json::from_str(&json).unwrap();
        assert_eq!(*back.to_curves(), *curves);
        assert!(json.starts_with("[[[0.0,0.0,0.0]"), "{json}");
        let short = SavedCurves(vec![vec![[0.0, 0.5, 0.0]]]);
        let read = short.to_curves();
        assert_eq!(read.len(), LFOS);
        assert_eq!(read[0].level(0.7), 0.5);
        assert_eq!(read[3], Curve::default());
    }
}
