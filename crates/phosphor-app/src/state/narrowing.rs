//! The house rules for a list that typing narrows: `j` and `k` walk it
//! until a letter has been typed; from the first letter on, letters narrow
//! it and the arrows walk; Backspace takes a letter back. The plugin list
//! and the computer-audio source list both keep them, through this.

/// A list that typing narrows: what has been typed, and its cursor.
pub trait Narrowing {
    fn typed(&mut self) -> &mut String;
    fn cursor(&mut self) -> &mut usize;
    fn typed_text(&self) -> &str;

    /// Whether `j` and `k` walk the list rather than narrowing it.
    fn list_owns_letters(&self) -> bool {
        self.typed_text().is_empty()
    }

    /// A letter typed: the list narrows, and the cursor goes back to the
    /// top of what is left.
    fn type_letter(&mut self, ch: char) {
        if !ch.is_control() {
            self.typed().push(ch);
            *self.cursor() = 0;
        }
    }

    /// Backspace: one letter back. `false` when there was nothing typed.
    fn backspace(&mut self) -> bool {
        let had = self.typed().pop().is_some();
        if had {
            *self.cursor() = 0;
        }
        had
    }

    /// Walk `delta` rows, staying inside a list of `len`.
    fn move_cursor(&mut self, delta: isize, len: usize) {
        let last = len.saturating_sub(1) as isize;
        let cursor = self.cursor();
        *cursor = (*cursor as isize + delta).clamp(0, last.max(0)) as usize;
    }
}
