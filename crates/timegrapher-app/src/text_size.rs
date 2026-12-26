//! How large Ctrl and + (Cmd on a Mac) make the text. egui changes the
//! size itself, up to five times the usual, whatever the window holds; the
//! app is laid out for at least [`LEAST`], so the text stops where the
//! window would hold less, and nothing goes off its edges (#4454).

use eframe::egui::{self, gui_zoom::kb_shortcuts, Vec2};

/// The least room the app is laid out for, in points, and the window's
/// least size at the usual text size.
pub const LEAST: Vec2 = Vec2::new(LEAST_W, LEAST_H);
const LEAST_W: f32 = 800.0;
const LEAST_H: f32 = 600.0;

/// Keep the text to what the window has room for. Never under the usual
/// size, which a desktop may show in a window smaller than [`LEAST`].
/// Called as a frame begins, before egui reads its keys at the end of it.
pub fn keep_to_window(ctx: &egui::Context) {
    least_window_follows_screen(ctx);
    let now = ctx.zoom_factor();
    let room = ctx.content_rect().size() * now / LEAST;
    // Down to egui's own steps, tenths of the usual size. The thousandth is
    // for rounding, where the window holds a step exactly.
    let most = ((room.min_elem() * 10.0 + 0.001).floor() / 10.0).max(1.0);
    if now > most {
        ctx.set_zoom_factor(most);
    }
    // A step larger wouldn't fit: its keys are taken out, or a frame would
    // show it.
    if now >= most {
        ctx.input_mut(|i| {
            i.consume_shortcut(&kb_shortcuts::ZOOM_IN);
            i.consume_shortcut(&kb_shortcuts::ZOOM_IN_SECONDARY);
        });
    }
}

/// Where the pixels a point of the screen the window's least size was last
/// set for are kept, once [`set_least_window`] has asked for it.
fn least_set_for() -> egui::Id {
    egui::Id::new("least window size")
}

/// Keep the window's least size at [`LEAST`] at the usual text size.
/// eframe opens the window with its least size at the text size kept from
/// the last run: smaller text let it be made too small for the usual size.
/// At the usual size eframe's own is right, and is left.
pub fn set_least_window(ctx: &egui::Context) {
    if ctx.zoom_factor() != 1.0 {
        ctx.data_mut(|d| d.insert_temp(least_set_for(), 0.0_f32));
    }
}

/// Set the least size [`set_least_window`] asked for, and again on a screen
/// of another scale: egui sets it in pixels, which Windows keeps from
/// screen to screen.
fn least_window_follows_screen(ctx: &egui::Context) {
    let scale = ctx.native_pixels_per_point().unwrap_or(1.0);
    let set_for = ctx.data(|d| d.get_temp::<f32>(least_set_for()));
    if set_for.is_some_and(|s| s != scale) {
        ctx.data_mut(|d| d.insert_temp(least_set_for(), scale));
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(
            LEAST / ctx.zoom_factor(),
        ));
    }
}
