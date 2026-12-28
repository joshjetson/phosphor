//! A `sound` row: a list of whole settings an effect's first control
//! recalls, written once for every effect that has one.
//!
//! Each effect keeps its own table of sounds, in its own controls; what is
//! the same everywhere is how a sound is written into a parameter vector
//! and how the panel tells that the controls still hold it.

/// Write a sound into `params`: the `row` control set to `index`, then
/// every `(control, value)` it names. Controls past the vector's end are
/// left alone, so an older, shorter vector takes what it can.
pub(crate) fn write(params: &mut [f32], row: usize, index: usize, settings: &[(usize, f32)]) {
    if let Some(at) = params.get_mut(row) {
        *at = index as f32;
    }
    for &(control, value) in settings {
        if let Some(at) = params.get_mut(control) {
            *at = value;
        }
    }
}

/// Which sound the `row` control names.
pub(crate) fn chosen(params: &[f32], row: usize) -> usize {
    params.get(row).map_or(0, |v| v.round().max(0.0) as usize)
}

/// Whether every control a sound sets still holds its value exactly.
pub(crate) fn holds(params: &[f32], settings: &[(usize, f32)]) -> bool {
    settings.iter().all(|&(control, value)| params.get(control) == Some(&value))
}
