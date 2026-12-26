//! MIDI helpers the instruments share.

use phosphor_plugin::MidiEvent;

/// How many of a block's events an instrument plays: the most a block's
/// ordering scratch holds. Events past it are dropped, as they always were.
pub(crate) const MAX_EVENTS: usize = 256;

/// The order to play a block's events in: their indices, sorted by sample
/// offset, events at the same offset kept in the order they arrived.
///
/// An insertion sort into the caller's scratch, so nothing is allocated on
/// the audio thread. Bounded — at most `MAX_EVENTS`² compares in a block,
/// and a block's events arrive almost always already in order, which is
/// the sort's linear best case.
pub(crate) fn in_order<'a>(events: &[MidiEvent], scratch: &'a mut [usize; MAX_EVENTS]) -> &'a [usize] {
    let count = events.len().min(MAX_EVENTS);
    for (i, slot) in scratch.iter_mut().enumerate().take(count) {
        *slot = i;
    }
    for i in 1..count {
        let mut j = i;
        while j > 0 && events[scratch[j]].sample_offset < events[scratch[j - 1]].sample_offset {
            scratch.swap(j, j - 1);
            j -= 1;
        }
    }
    &scratch[..count]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(offset: u32, data1: u8) -> MidiEvent {
        MidiEvent { sample_offset: offset, status: 0x90, data1, data2: 100 }
    }

    #[test]
    fn events_come_out_by_offset_and_ties_keep_their_order() {
        let events = [at(5, 1), at(0, 2), at(5, 3), at(2, 4), at(0, 5)];
        let mut scratch = [0; MAX_EVENTS];
        let order: Vec<u8> = in_order(&events, &mut scratch).iter().map(|&i| events[i].data1).collect();
        assert_eq!(order, [2, 5, 4, 1, 3]);
    }

    #[test]
    fn a_block_past_the_scratch_plays_its_first_events() {
        let events: Vec<MidiEvent> = (0..300).map(|i| at(0, (i % 128) as u8)).collect();
        let mut scratch = [0; MAX_EVENTS];
        let order = in_order(&events, &mut scratch);
        assert_eq!(order.len(), MAX_EVENTS);
        assert!(order.iter().enumerate().all(|(n, &i)| n == i));
    }
}
