//! What the window remembers between runs, in the player's config.json
//! beside every other preference — written through its one safe writer
//! (`phosphor_app::config`), which saves off the window's thread once the
//! changes stop.

use phosphor_app::config;

const TEXT_SIZE: &str = "window_text_size";
const SIZE: &str = "window_size";

/// The text size, in points.
pub fn text_size() -> f32 {
    crate::grid::saved_points(config::read(TEXT_SIZE).and_then(|v| v.as_f64()))
}

pub fn keep_text_size(points: f32) {
    config::write(TEXT_SIZE, serde_json::Value::from(points as f64));
}

/// The window's inside, in points, as it was last left.
pub fn window_size() -> Option<(f64, f64)> {
    let value = config::read(SIZE)?;
    let pair = value.as_array()?;
    let (w, h) = (pair.first()?.as_f64()?, pair.get(1)?.as_f64()?);
    (w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0).then_some((w, h))
}

pub fn keep_window_size(w: f64, h: f64) {
    config::write(SIZE, serde_json::json!([w.round(), h.round()]));
}
