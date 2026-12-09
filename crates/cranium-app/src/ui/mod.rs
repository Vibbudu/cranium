pub mod actions;
pub mod browser_dialogs;
pub mod command_bar;
pub mod context_menu;
pub mod controls;
pub mod downloads;
pub mod edge_peek;
pub mod extensions;
pub mod favorites_grid;
pub mod find_bar;
pub mod fluid_orb;
pub mod icons;
pub mod library;
pub mod pane_toolbar;
pub mod settings;
pub mod sidebar;
pub mod sidebar_rows;
pub mod space_dock;
pub mod space_editor;
pub mod ssl_popover;
pub mod theme;
pub mod top_bar;
pub mod viewport;
pub mod window_controls;

#[derive(Clone, Debug, Default)]
struct OverlayCutouts(Vec<(egui::Rect, f32)>);

fn cutouts_id() -> egui::Id {
    egui::Id::unique("cranium_overlay_cutouts")
}

pub fn clear_overlay_cutouts(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        d.remove::<OverlayCutouts>(cutouts_id());
    });
}

pub fn record_overlay_cutout(ctx: &egui::Context, rect: egui::Rect, corner_radius: f32) {
    ctx.data_mut(|d| {
        let mut entry = d.get_temp::<OverlayCutouts>(cutouts_id()).unwrap_or_default();
        entry.0.push((rect, corner_radius));
        d.insert_temp(cutouts_id(), entry);
    });
}

pub fn take_overlay_cutouts(ctx: &egui::Context) -> Vec<(egui::Rect, f32)> {
    ctx.data_mut(|d| {
        let out = d.get_temp::<OverlayCutouts>(cutouts_id()).unwrap_or_default();
        d.remove::<OverlayCutouts>(cutouts_id());
        out.0
    })
}

const POPOVER_KEYS: &[&str] = &["downloads", "extensions", "ssl", "command_bar", "space_editor"];

pub fn clear_popover_open_passes(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        for key in POPOVER_KEYS {
            d.remove::<u64>(egui::Id::unique(("cranium_pop_open_pass", *key)));
        }
    });
}

/// Returns `true` when the user clicks anywhere on host chrome (sidebar, topbar, stage)
/// outside `rect` after the popover has finished its opening pass.
pub fn should_dismiss_outside(ctx: &egui::Context, key: &str, rect: egui::Rect) -> bool {
    let pass = ctx.cumulative_pass_nr();
    let id = egui::Id::unique(("cranium_pop_open_pass", key));
    let opened_pass = ctx.data_mut(|d| {
        if let Some(p) = d.get_temp::<u64>(id) {
            p
        } else {
            d.insert_temp(id, pass);
            pass
        }
    });
    if pass <= opened_pass + 1 || egui::Popup::is_any_open(ctx) {
        return false;
    }
    let any_pressed = ctx.input(|i| i.pointer.any_pressed());
    if !any_pressed {
        return false;
    }
    let pos = ctx
        .input(|i| i.pointer.interact_pos())
        .or_else(|| ctx.pointer_latest_pos());
    pos.map(|p| !rect.expand(2.0).contains(p)).unwrap_or(false)
}
