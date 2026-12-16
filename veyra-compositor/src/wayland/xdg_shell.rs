//! `xdg_shell` protocol handlers for toplevel and popup surfaces.

use smithay::{
    delegate_xdg_decoration, delegate_xdg_shell,
    desktop::{
        PopupKeyboardGrab, PopupKind, PopupPointerGrab, PopupUngrabStrategy, Window,
        find_popup_root_surface, get_popup_toplevel_coords,
    },
    input::pointer::{Focus as PointerFocusMode, GrabStartData as PointerGrabStartData},
    reexports::{
        wayland_protocols::xdg::{
            decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode as DecorationMode,
            shell::server::xdg_toplevel,
        },
        wayland_server::{Resource, protocol::wl_seat},
    },
    utils::{Logical, Rectangle, Serial},
    wayland::{
        seat::WaylandFocus,
        shell::xdg::{
            PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState,
            decoration::XdgDecorationHandler,
        },
    },
};
use tracing::{debug, info, warn};

use crate::state::{SurfaceFocus, VeyraState};

impl XdgShellHandler for VeyraState {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        let window = Window::new_wayland_window(surface.clone());
        let output = self.output.clone();
        output.enter(surface.wl_surface());
        self.send_surface_scale_preferences_for_output(surface.wl_surface(), &output);
        self.layout.map_window_initial(window.clone(), &output);

        // Give keyboard focus to the newly mapped toplevel so keyboard input works
        // immediately after launch. The initial configure itself is sent on the client's
        // first wl_surface.commit() so decoration mode, fractional scale, and bounds apply atomically.
        self.sync_keyboard_focus(Some(&window));

        info!(
            mapped_windows = self.layout.window_count(),
            workspace = self.layout.active_workspace_index() + 1,
            scroll_offset_x = self.layout.active_scroll_offset(),
            "Mapped new xdg_toplevel window in Flow"
        );
    }

    fn new_popup(&mut self, surface: PopupSurface, positioner: PositionerState) {
        let popup_kind = PopupKind::Xdg(surface.clone());
        let target_out = find_popup_root_surface(&popup_kind)
            .ok()
            .and_then(|root| self.layout.window_for_surface(&root))
            .map(|win| self.primary_output_for_window(&win))
            .unwrap_or_else(|| self.output.clone());
        target_out.enter(surface.wl_surface());
        self.send_surface_scale_preferences_for_output(surface.wl_surface(), &target_out);

        self.unconstrain_popup(&surface, positioner);

        if let Err(err) = self.popups.track_popup(PopupKind::Xdg(surface.clone())) {
            warn!(?err, "Failed to track new xdg_popup");
        }

        if !surface.is_initial_configure_sent() {
            let _ = surface.send_configure();
        }
        debug!("Configured and tracked new xdg_popup");
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        let surface_id = surface.wl_surface().id();
        self.remove_window_by_id(&surface_id);
        info!(
            mapped_windows = self.layout.window_count(),
            "xdg_toplevel destroyed"
        );
    }

    fn move_request(&mut self, _surface: ToplevelSurface, _seat: wl_seat::WlSeat, _serial: Serial) {
        debug!("Ignored client-initiated xdg_toplevel::move; use Super+LeftDrag on floating windows");
    }

    fn resize_request(
        &mut self,
        surface: ToplevelSurface,
        seat: wl_seat::WlSeat,
        serial: Serial,
        edges: xdg_toplevel::ResizeEdge,
    ) {
        let Some(seat) = smithay::input::Seat::from_resource(&seat) else {
            return;
        };
        let Some(start_data) = check_grab(&seat, surface.wl_surface(), serial) else {
            debug!("Ignored resize_request without matching pointer grab serial");
            return;
        };
        let Some(window) = self.layout.window_for_surface(surface.wl_surface()) else {
            return;
        };
        let _ = self.start_window_resize_grab(window, edges, start_data, serial);
    }

    fn maximize_request(&mut self, surface: ToplevelSurface) {
        if let Some(window) = self.layout.window_for_surface(surface.wl_surface()) {
            self.set_window_maximized(&window, true);
        }
    }

    fn unmaximize_request(&mut self, surface: ToplevelSurface) {
        if let Some(window) = self.layout.window_for_surface(surface.wl_surface()) {
            self.set_window_maximized(&window, false);
        }
    }

    fn fullscreen_request(
        &mut self,
        surface: ToplevelSurface,
        _output: Option<smithay::reexports::wayland_server::protocol::wl_output::WlOutput>,
    ) {
        if let Some(window) = self.layout.window_for_surface(surface.wl_surface()) {
            self.set_window_fullscreen(&window, true);
        }
    }

    fn unfullscreen_request(&mut self, surface: ToplevelSurface) {
        if let Some(window) = self.layout.window_for_surface(surface.wl_surface()) {
            self.set_window_fullscreen(&window, false);
        }
    }

    fn grab(&mut self, surface: PopupSurface, seat: wl_seat::WlSeat, serial: Serial) {
        let Some(seat) = smithay::input::Seat::from_resource(&seat) else {
            return;
        };
        let popup_kind = PopupKind::Xdg(surface);
        let Ok(root) = find_popup_root_surface(&popup_kind) else {
            return;
        };

        let ret = self
            .popups
            .grab_popup(SurfaceFocus(root), popup_kind, &seat, serial);

        if let Ok(mut grab) = ret {
            if let Some(keyboard) = seat.get_keyboard() {
                if keyboard.is_grabbed()
                    && !(keyboard.has_grab(serial)
                        || keyboard.has_grab(grab.previous_serial().unwrap_or(serial)))
                {
                    grab.ungrab(PopupUngrabStrategy::All);
                    return;
                }
                keyboard.set_grab(self, PopupKeyboardGrab::new(&grab), serial);
            }
            if let Some(pointer) = seat.get_pointer() {
                if pointer.is_grabbed()
                    && !(pointer.has_grab(serial)
                        || pointer.has_grab(grab.previous_serial().unwrap_or(serial)))
                {
                    grab.ungrab(PopupUngrabStrategy::All);
                    return;
                }
                pointer.set_grab(
                    self,
                    PopupPointerGrab::new(&grab),
                    serial,
                    PointerFocusMode::Keep,
                );
            }
            debug!("Installed popup grab");
        } else if let Err(err) = ret {
            debug!(?err, "Ignored popup grab request");
        }
    }

    fn reposition_request(
        &mut self,
        surface: PopupSurface,
        positioner: PositionerState,
        token: u32,
    ) {
        self.unconstrain_popup(&surface, positioner);
        surface.send_repositioned(token);
        let _ = surface.send_configure();
    }
}

impl VeyraState {
    fn unconstrain_popup(&self, popup: &PopupSurface, positioner: PositionerState) {
        let popup_kind = PopupKind::Xdg(popup.clone());
        let Ok(root) = find_popup_root_surface(&popup_kind) else {
            return;
        };
        let Some(window) = self.layout.window_for_surface(&root) else {
            return;
        };
        let Some(output_geo) = self
            .layout
            .output_geometry_for_window(&window)
            .or_else(|| self.layout.output_geometry(&self.output))
        else {
            return;
        };
        let window_loc = self
            .layout
            .window_location(&window)
            .unwrap_or_else(|| (0, 0).into());

        // Target bounds relative to the root toplevel surface.
        let mut target: Rectangle<i32, Logical> = output_geo;
        target.loc -= window_loc;
        target.loc -= get_popup_toplevel_coords(&popup_kind);

        let geometry = positioner.get_unconstrained_geometry(target);
        popup.with_pending_state(|state| {
            state.geometry = geometry;
        });
    }
}

fn check_grab(
    seat: &smithay::input::Seat<VeyraState>,
    surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    serial: Serial,
) -> Option<PointerGrabStartData<VeyraState>> {
    let pointer = seat.get_pointer()?;
    if !pointer.has_grab(serial) {
        return None;
    }
    let start_data = pointer.grab_start_data()?;
    let focus_surface = start_data
        .focus
        .as_ref()
        .and_then(|(focus, _)| focus.wl_surface())?;
    if !focus_surface.id().same_client_as(&surface.id()) {
        return None;
    }
    Some(start_data)
}

impl XdgDecorationHandler for VeyraState {
    fn new_decoration(&mut self, toplevel: ToplevelSurface) {
        toplevel.with_pending_state(|state| {
            state.decoration_mode = Some(DecorationMode::ServerSide);
        });
        if toplevel.is_initial_configure_sent() {
            toplevel.send_pending_configure();
        }
    }

    fn request_mode(&mut self, toplevel: ToplevelSurface, _mode: DecorationMode) {
        toplevel.with_pending_state(|state| {
            state.decoration_mode = Some(DecorationMode::ServerSide);
        });
        if toplevel.is_initial_configure_sent() {
            toplevel.send_pending_configure();
        }
    }

    fn unset_mode(&mut self, toplevel: ToplevelSurface) {
        toplevel.with_pending_state(|state| {
            state.decoration_mode = Some(DecorationMode::ServerSide);
        });
        if toplevel.is_initial_configure_sent() {
            toplevel.send_pending_configure();
        }
    }
}

delegate_xdg_shell!(VeyraState);
delegate_xdg_decoration!(VeyraState);
