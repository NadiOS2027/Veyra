//! Built-in native Wayland IME protocol handlers (`fcitx5` support):
//! `zwp_text_input_manager_v3`, `zwp_input_method_manager_v2`, and
//! `zwp_virtual_keyboard_manager_v1`.

use smithay::{
    delegate_input_method_manager, delegate_text_input_manager, delegate_virtual_keyboard_manager,
    desktop::{WindowSurfaceType, layer_map_for_output},
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Rectangle},
    wayland::input_method::{InputMethodHandler, PopupSurface},
};
use tracing::debug;

use crate::state::VeyraState;

impl InputMethodHandler for VeyraState {
    fn new_popup(&mut self, surface: PopupSurface) {
        if self.is_session_locked() {
            debug!("Suppressing IME popup while session lock is active");
            return;
        }
        self.output.enter(surface.wl_surface());
        self.send_surface_scale_preferences(surface.wl_surface());
        self.layout.upsert_ime_popup(surface);
        self.pending_redraw = true;
    }

    fn dismiss_popup(&mut self, surface: PopupSurface) {
        self.layout.remove_ime_popup(&surface);
        self.pending_redraw = true;
    }

    fn popup_repositioned(&mut self, surface: PopupSurface) {
        if self.is_session_locked() {
            self.layout.remove_ime_popup(&surface);
            return;
        }
        self.layout.upsert_ime_popup(surface);
        self.pending_redraw = true;
    }

    fn parent_geometry(&self, parent: &WlSurface) -> Rectangle<i32, Logical> {
        if let Some(rect) = self.layout.surface_visual_rect(parent, &self.output) {
            return rect;
        }

        for out in self.layout.space().outputs() {
            let map = layer_map_for_output(out);
            if let Some(layer) = map.layer_for_surface(parent, WindowSurfaceType::ALL)
                && let Some(layer_geo) = map.layer_geometry(layer)
            {
                let output_geo = self
                    .layout
                    .output_geometry(out)
                    .unwrap_or_else(|| self.layout.viewport());
                return Rectangle::new(output_geo.loc + layer_geo.loc, layer_geo.size);
            }
        }

        Rectangle::new((0, 0).into(), self.output_geometry.logical_size_i32())
    }
}

delegate_text_input_manager!(VeyraState);
delegate_input_method_manager!(VeyraState);
delegate_virtual_keyboard_manager!(VeyraState);
