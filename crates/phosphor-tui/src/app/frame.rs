//! One frame drawn: the screen, the value flash over it, the mouse's hover
//! and ghost — then the plugin that waited to be seen loading. Called by
//! the loop when the pace says a frame is wanted (see `pace`).

use std::time::Instant;

use anyhow::Result;
use phosphor_core::transport::TransportSnapshot;
use ratatui::Terminal;

use super::App;
use crate::ui;

impl App {
    /// Draw the frame for `snapshot` at `now`; `work_ms` is how long the
    /// last frame's work took, for the log.
    pub(crate) fn draw_frame<H: crate::window::Host>(
        &mut self,
        terminal: &mut Terminal<H>,
        snapshot: &TransportSnapshot,
        now: Instant,
        work_ms: u64,
    ) -> Result<()> {
        // Frame details now and then, and on the first few.
        let count = self.redraw.pace.drawn;
        if count < 3 || count.is_multiple_of(500) {
            let size = terminal.size()?;
            crate::debug_log::system(&format!(
                "frame={count} term={}x{} tracks={} focused={:?} cursor={} work={work_ms}ms",
                size.width,
                size.height,
                self.nav.tracks.len(),
                self.nav.focused_pane,
                self.nav.track_cursor,
            ));
        }

        // The value flash is painted over the frame once it is drawn. The
        // screen draws at the full rate while a flash is lit, so it drains
        // smoothly with no tick of its own. Held aside for the draw, which
        // borrows the rest of the app.
        let edit_id = self.nav.undo_stack.edit_id();
        // A Dream layer's rack whose layer has gone — the cursor on another
        // track, the layer deleted — gives the clip view back.
        self.nav.follow_layer_rack();
        self.refresh_copy_ghost();
        self.refresh_razor_hover();
        let mut flash = std::mem::take(&mut self.value_flash);
        let status = Self::live(&self.status_message);
        let mouse = &mut self.mouse;
        let mut moved = false;
        let drawn = terminal.draw(|frame| {
            ui::draw(frame, snapshot, &self.nav, status, &mut mouse.hits);
            moved = flash.apply(frame.buffer_mut(), edit_id, Instant::now());
            mouse.hits.settle(frame.buffer_mut(), mouse.at);
            mouse.paint_ghost(frame.buffer_mut());
        });
        self.value_flash = flash;
        drawn?;
        self.redraw.pace.drew(now, moved);
        // After the draw, which showed that it is loading.
        self.load_waiting_plugin();
        Ok(())
    }
}
