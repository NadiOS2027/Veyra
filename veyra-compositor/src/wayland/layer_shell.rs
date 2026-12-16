//! `zwlr_layer_shell_v1` protocol handler for desktop panels, wallpapers, and drawers.

use smithay::{
    delegate_layer_shell,
    desktop::{LayerSurface as DesktopLayerSurface, PopupKind, layer_map_for_output},
    output::Output,
    reexports::wayland_server::protocol::wl_output::WlOutput,
    wayland::shell::{
        wlr_layer::{
            Layer, LayerSurface as WlrLayerSurface, LayerSurfaceConfigure, WlrLayerShellHandler,
            WlrLayerShellState,
        },
        xdg::PopupSurface,
    },
};
use tracing::{debug, warn};

use crate::state::VeyraState;

impl WlrLayerShellHandler for VeyraState {
    fn shell_state(&mut self) -> &mut WlrLayerShellState {
        &mut self.layer_shell_state
    }

    fn new_layer_surface(
        &mut self,
        surface: WlrLayerSurface,
        output: Option<WlOutput>,
        layer: Layer,
        namespace: String,
    ) {
        let target_output = output
            .as_ref()
            .and_then(Output::from_resource)
            .unwrap_or_else(|| self.output.clone());
        let desktop_layer = DesktopLayerSurface::new(surface.clone(), namespace.clone());

        {
            let mut map = layer_map_for_output(&target_output);
            if let Err(err) = map.map_layer(&desktop_layer) {
                warn!(%namespace, ?err, "Failed to map layer surface onto output");
                return;
            }
            map.arrange();
        }

        self.recompute_usable_viewport(&target_output);
        target_output.enter(desktop_layer.wl_surface());
        self.send_surface_scale_preferences_for_output(desktop_layer.wl_surface(), &target_output);
        self.sync_layer_keyboard_focus();
        self.pending_redraw = true;

        debug!(
            %namespace,
            ?layer,
            output = %target_output.name(),
            "Mapped new zwlr_layer_surface_v1"
        );
    }

    fn new_popup(&mut self, _parent: WlrLayerSurface, popup: PopupSurface) {
        if let Err(err) = self.popups.track_popup(PopupKind::Xdg(popup.clone())) {
            warn!(?err, "Failed to track layer popup");
        }
        if !popup.is_initial_configure_sent() {
            let _ = popup.send_configure();
        }
    }

    fn ack_configure(
        &mut self,
        _surface: smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
        _configure: LayerSurfaceConfigure,
    ) {
    }

    fn layer_destroyed(&mut self, surface: WlrLayerSurface) {
        let outputs: Vec<Output> = self.layout.space().outputs().cloned().collect();
        let mut affected = Vec::new();
        for out in outputs {
            let unmapped = {
                let mut map = layer_map_for_output(&out);
                let found = map
                    .layers()
                    .find(|l| l.layer_surface() == &surface)
                    .cloned();
                if let Some(desktop_layer) = found {
                    map.unmap_layer(&desktop_layer);
                    map.arrange();
                    true
                } else {
                    false
                }
            };
            if unmapped {
                affected.push(out);
            }
        }
        for out in affected {
            self.recompute_usable_viewport(&out);
        }
        self.sync_layer_keyboard_focus();
        self.pending_redraw = true;
    }
}

delegate_layer_shell!(VeyraState);
