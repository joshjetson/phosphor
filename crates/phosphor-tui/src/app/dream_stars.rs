//! App methods: Dream patches among the favourites — `*` on the patch row
//! or the stage stars the patch playing, and Enter on it in Space F or the
//! library (Space L) puts it on a Dream track.
//!
//! A star names the patch by its id (see `phosphor_app::sound_ref`), so a
//! patch renamed or moved to another bank keeps it; one deleted keeps its
//! row, red, until the player takes the star off. A patch only the song has
//! — not in the library — cannot be starred: there would be nothing to come
//! back to in the next song.

use super::favourites::Opened;
use super::App;
use phosphor_app::sound_ref::SoundRef;

impl App {
    /// `*` on the patch row or the stage: star the patch track `idx`
    /// plays, or take its star off.
    pub(crate) fn star_dream_patch(&mut self, idx: usize) {
        self.nav.dream.library.reload();
        let Some(patch) = self.dream_patch(idx) else { return self.flash("no patch here \u{b7} a makes one") };
        let Some(theirs) = self.nav.dream.library.patch(&patch.id) else {
            return self.flash("not in the library \u{b7} W saves it, then * stars it");
        };
        // The star takes the name the library has, which is the one it
        // will show in the next song.
        let sound = SoundRef::dream(theirs);
        self.toggle_star(sound);
    }

    /// Enter on a starred Dream patch (`add` false), or `a` / Ctrl+T (`add`
    /// true): onto the cursor's Dream track, the list left up so the next
    /// can be tried on the same keys; else a Dream track added after it,
    /// playing the patch. One undo step either way.
    pub(crate) fn open_dream_favourite(&mut self, id: &str, name: &str, add: bool) -> Opened {
        self.nav.dream.library.reload();
        let Some(at) = self.nav.dream.library.find(id) else {
            self.flash(format!("'{name}' is gone from the library \u{b7} d removes the star"));
            return Opened::Nothing;
        };
        let here = self.nav.track_cursor;
        if !add && self.dream_here().is_some() {
            if self.ask_unfreeze_to_edit(here) {
                return Opened::Nothing;
            }
            self.dream_focus(here);
            self.load_dream_patch(here, at);
            return Opened::Here;
        }
        self.close_sound_lists();
        self.add_dream_track(at);
        Opened::Added
    }
}
