//! Veyra XDG Desktop Portal backend (`org.freedesktop.impl.portal.desktop.veyra`).

pub mod backends;
pub mod compositor_lock;
pub mod portal;
pub mod readiness;
pub mod request;
pub mod session;
pub mod settings_sync;

pub const PORTAL_BUS_NAME: &str = "org.freedesktop.impl.portal.desktop.veyra";
pub const PORTAL_OBJECT_PATH: &str = "/org/freedesktop/portal/desktop";

/// Freedesktop XDG Portal standard response code: user allowed and request succeeded.
pub const RESPONSE_SUCCESS: u32 = 0;
/// Freedesktop XDG Portal standard response code: user denied or request cancelled.
pub const RESPONSE_CANCELLED: u32 = 1;
/// Freedesktop XDG Portal standard response code: request failed for another reason.
pub const RESPONSE_OTHER: u32 = 2;
