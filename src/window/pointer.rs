//! Release pointer lock whenever the game loses focus or the viewer takes over.
use super::View;
use winit::window::CursorGrabMode;

impl View {
    pub(super) fn capture(&mut self, enabled: bool) {
        self.game.release();
        self.captured =
            enabled && self.window.has_focus() && self.window.set_cursor_grab(CursorGrabMode::Locked).is_ok();
        if !self.captured {
            let _ = self.window.set_cursor_grab(CursorGrabMode::None);
        }
        self.window.set_cursor_visible(!self.captured);
    }

    pub(super) fn play_key(&mut self, code: winit::keyboard::KeyCode, down: bool) -> bool {
        use winit::keyboard::KeyCode::*;
        match code {
            Tab | Enter if down => {
                self.game.panel.open = !self.game.panel.open;
                self.capture(!self.game.panel.open);
            }
            Escape if self.game.panel.open && down => {
                self.game.panel.open = false;
                self.capture(true);
            }
            Escape => return false,
            _ => self.game.key(code, down),
        }
        self.window.set_title(&self.game.title());
        self.window.request_redraw();
        true
    }

    pub(super) fn click(&mut self, down: bool) {
        if self.game.panel.open {
            self.game.click(down);
            if !self.game.panel.open {
                self.capture(true);
            }
            self.window.set_title(&self.game.title());
            self.window.request_redraw();
        } else if down {
            if self.captured {
                self.game.kick();
            } else {
                self.capture(true);
            }
        }
    }
}
