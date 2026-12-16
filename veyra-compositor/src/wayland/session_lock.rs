//! `ext-session-lock-v1` protocol handler enforcing compositor-level screen locking.

use smithay::{
    delegate_session_lock,
    output::Output,
    reexports::wayland_server::{Resource, protocol::wl_output::WlOutput},
    utils::Size,
    wayland::session_lock::{
        LockSurface, SessionLockHandler, SessionLockManagerState, SessionLocker,
    },
};
use tracing::{info, warn};

use crate::state::VeyraState;

impl SessionLockHandler for VeyraState {
    fn lock_state(&mut self) -> &mut SessionLockManagerState {
        &mut self.session_lock_state
    }

    fn lock(&mut self, confirmation: SessionLocker) {
        self.prune_dead_lock_surfaces();

        if self.active_lock.as_ref().is_some_and(Resource::is_alive) {
            warn!("Rejecting concurrent ext-session-lock-v1 request while lock client is active");
            return;
        }

        self.active_lock = Some(confirmation.ext_session_lock().clone());
        self.layout.set_session_locked(true);
        self.clear_seat_focus_for_lock();
        confirmation.lock();
        self.pending_redraw = true;
        self.cursor_dirty = true;
        info!("Session locked via ext-session-lock-v1");
    }

    fn unlock(&mut self) {
        self.active_lock = None;
        self.layout.set_session_locked(false);
        self.restore_focus_after_unlock();
        self.pending_redraw = true;
        self.cursor_dirty = true;
        info!("Session unlocked via ext-session-lock-v1");
    }

    fn new_surface(&mut self, surface: LockSurface, output: WlOutput) {
        let target_output = Output::from_resource(&output).unwrap_or_else(|| self.output.clone());
        let logical_size = self
            .layout
            .output_geometry(&target_output)
            .map(|g| g.size)
            .unwrap_or_else(|| self.output_geometry.logical_size_i32());

        // Set initial size before returning so Smithay's immediate send_configure() transmits bounds.
        surface.with_pending_state(|state| {
            state.size = Some(Size::from((
                logical_size.w.max(1) as u32,
                logical_size.h.max(1) as u32,
            )));
        });

        target_output.enter(surface.wl_surface());
        self.send_surface_scale_preferences_for_output(surface.wl_surface(), &target_output);
        self.layout
            .insert_lock_surface(target_output.name(), surface.clone());
        self.sync_lock_keyboard_focus();
        self.pending_redraw = true;
    }
}

delegate_session_lock!(VeyraState);
