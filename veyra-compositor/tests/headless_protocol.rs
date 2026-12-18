//! Headless Wayland protocol integration tests for `veyra-compositor`.
//!
//! Runs without a display server (`XDG_RUNTIME_DIR` may be unset) by binding a
//! temporary Unix domain socket in `tempfile::TempDir`, starting `VeyraState`
//! inside `calloop`, connecting a real `wayland-client`, and verifying:
//! 1. Core globals, `xdg_toplevel` configure/commit, `wl_shm` mapping, and clean socket removal.
//! 2. Maximize/unmaximize configure transitions and `xdg_popup` constrained lifecycle.
//! 3. Prism Phase 2 protocols (`wl_compositor` v6 `preferred_buffer_scale`,
//!    `wp_fractional_scale_v1::preferred_scale`, and `wp_viewporter`).

use std::{
    collections::BTreeSet,
    io::{BufRead, BufReader, Write},
    os::{fd::AsFd, unix::net::UnixStream},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use smithay::{
    reexports::{
        calloop::{EventLoop, LoopSignal},
        wayland_server::Display,
    },
    utils::{Logical, Rectangle},
};
use veyra_compositor::{
    coords::OutputGeometry,
    ipc::IpcServer,
    layout::FocusDirection,
    prism::{OutputRenderPolicy, PrismBudget, PrismMode, ScaleStrategy},
    state::{LoopData, PrismConfig, VeyraState, register_wayland_sources_absolute},
};
use wayland_client::{
    Connection, Dispatch, QueueHandle,
    protocol::{
        wl_buffer, wl_compositor, wl_output, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool,
        wl_surface,
    },
};
use wayland_protocols::{
    ext::session_lock::v1::client::{
        ext_session_lock_manager_v1, ext_session_lock_surface_v1, ext_session_lock_v1,
    },
    wp::{
        fractional_scale::v1::client::{wp_fractional_scale_manager_v1, wp_fractional_scale_v1},
        text_input::zv3::client::{zwp_text_input_manager_v3, zwp_text_input_v3},
        viewporter::client::{wp_viewport, wp_viewporter},
    },
    xdg::{
        decoration::zv1::client::{zxdg_decoration_manager_v1, zxdg_toplevel_decoration_v1},
        shell::client::{xdg_popup, xdg_positioner, xdg_surface, xdg_toplevel, xdg_wm_base},
    },
};
use wayland_protocols_misc::{
    zwp_input_method_v2::client::{
        zwp_input_method_manager_v2, zwp_input_method_v2, zwp_input_popup_surface_v2,
    },
    zwp_virtual_keyboard_v1::client::{zwp_virtual_keyboard_manager_v1, zwp_virtual_keyboard_v1},
};
use wayland_protocols_wlr::{
    export_dmabuf::v1::client::{zwlr_export_dmabuf_frame_v1, zwlr_export_dmabuf_manager_v1},
    layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1},
    screencopy::v1::client::{zwlr_screencopy_frame_v1, zwlr_screencopy_manager_v1},
    virtual_pointer::v1::client::{zwlr_virtual_pointer_manager_v1, zwlr_virtual_pointer_v1},
};

#[derive(Default)]
struct TestClientState {
    globals: BTreeSet<String>,
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    seat: Option<wl_seat::WlSeat>,
    output: Option<wl_output::WlOutput>,
    all_outputs: Vec<(wl_output::WlOutput, Option<String>)>,
    wm_base: Option<xdg_wm_base::XdgWmBase>,
    layer_shell: Option<zwlr_layer_shell_v1::ZwlrLayerShellV1>,
    session_lock_mgr: Option<ext_session_lock_manager_v1::ExtSessionLockManagerV1>,
    decoration_mgr: Option<zxdg_decoration_manager_v1::ZxdgDecorationManagerV1>,
    fractional_scale_mgr: Option<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1>,
    viewporter: Option<wp_viewporter::WpViewporter>,
    text_input_mgr: Option<zwp_text_input_manager_v3::ZwpTextInputManagerV3>,
    input_method_mgr: Option<zwp_input_method_manager_v2::ZwpInputMethodManagerV2>,
    virtual_kb_mgr: Option<zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1>,
    virtual_pointer_mgr: Option<zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1>,
    screencopy_mgr: Option<zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1>,
    screencopy_buffer_spec: Option<(wl_shm::Format, u32, u32, u32)>,
    screencopy_buffer_done: bool,
    screencopy_ready: bool,
    screencopy_failed: bool,
    export_dmabuf_mgr: Option<zwlr_export_dmabuf_manager_v1::ZwlrExportDmabufManagerV1>,
    export_dmabuf_cancel_reason: Option<zwlr_export_dmabuf_frame_v1::CancelReason>,
    text_input_entered: bool,
    text_input_committed_strings: Vec<String>,
    text_input_done_count: usize,
    pointer_entered: bool,
    pointer_buttons_pressed: Vec<u32>,
    pointer_axis_values: Vec<(wl_pointer::Axis, f64)>,
    im_activated: bool,
    im_deactivated: bool,
    im_done_count: usize,
    im_done_serial: u32,
    im_popup_cursor_rect: Option<(i32, i32, i32, i32)>,
    configured_serial: Option<u32>,
    layer_configured_serial: Option<u32>,
    layer_configured_size: Option<(u32, u32)>,
    lock_acquired: bool,
    lock_finished: bool,
    lock_surface_configured_serial: Option<u32>,
    lock_surface_configured_size: Option<(u32, u32)>,
    toplevel_configured: bool,
    configure_count: usize,
    last_toplevel_size: (i32, i32),
    last_bounds: Option<(i32, i32)>,
    decoration_mode: Option<zxdg_toplevel_decoration_v1::Mode>,
    last_toplevel_states: Vec<u8>,
    popup_configured_size: Option<(i32, i32)>,
    preferred_buffer_scale: Option<i32>,
    preferred_fractional_scale: Option<u32>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for TestClientState {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            state.globals.insert(interface.clone());
            match interface.as_str() {
                "wl_compositor" => {
                    state.compositor = Some(registry.bind::<wl_compositor::WlCompositor, _, _>(
                        name,
                        version.min(6),
                        qh,
                        (),
                    ));
                }
                "wl_shm" => {
                    state.shm =
                        Some(registry.bind::<wl_shm::WlShm, _, _>(name, version.min(1), qh, ()));
                }
                "wl_seat" => {
                    if state.seat.is_none() {
                        state.seat = Some(registry.bind::<wl_seat::WlSeat, _, _>(
                            name,
                            version.min(7),
                            qh,
                            (),
                        ));
                    }
                }
                "wl_output" => {
                    let bound = registry.bind::<wl_output::WlOutput, _, _>(
                        name,
                        version.min(4),
                        qh,
                        (),
                    );
                    if state.output.is_none() {
                        state.output = Some(bound.clone());
                    }
                    state.all_outputs.push((bound, None));
                }
                "xdg_wm_base" => {
                    state.wm_base = Some(registry.bind::<xdg_wm_base::XdgWmBase, _, _>(
                        name,
                        version.min(5),
                        qh,
                        (),
                    ));
                }
                "zwlr_layer_shell_v1" => {
                    state.layer_shell = Some(
                        registry.bind::<zwlr_layer_shell_v1::ZwlrLayerShellV1, _, _>(
                            name,
                            version.min(4),
                            qh,
                            (),
                        ),
                    );
                }
                "zwlr_screencopy_manager_v1" => {
                    state.screencopy_mgr = Some(
                        registry.bind::<zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1, _, _>(
                            name,
                            version.min(3),
                            qh,
                            (),
                        ),
                    );
                }
                "zwlr_export_dmabuf_manager_v1" => {
                    state.export_dmabuf_mgr = Some(
                        registry
                            .bind::<zwlr_export_dmabuf_manager_v1::ZwlrExportDmabufManagerV1, _, _>(
                                name,
                                version.min(1),
                                qh,
                                (),
                            ),
                    );
                }
                "ext_session_lock_manager_v1" => {
                    state.session_lock_mgr = Some(
                        registry
                            .bind::<ext_session_lock_manager_v1::ExtSessionLockManagerV1, _, _>(
                                name,
                                version.min(1),
                                qh,
                                (),
                            ),
                    );
                }
                "zxdg_decoration_manager_v1" => {
                    state.decoration_mgr = Some(
                        registry.bind::<zxdg_decoration_manager_v1::ZxdgDecorationManagerV1, _, _>(
                            name,
                            version.min(1),
                            qh,
                            (),
                        ),
                    );
                }
                "wp_fractional_scale_manager_v1" => {
                    state.fractional_scale_mgr = Some(
                        registry
                            .bind::<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1, _, _>(
                                name,
                                version.min(1),
                                qh,
                                (),
                            ),
                    );
                }
                "wp_viewporter" => {
                    state.viewporter = Some(registry.bind::<wp_viewporter::WpViewporter, _, _>(
                        name,
                        version.min(1),
                        qh,
                        (),
                    ));
                }
                "zwp_text_input_manager_v3" => {
                    state.text_input_mgr = Some(
                        registry.bind::<zwp_text_input_manager_v3::ZwpTextInputManagerV3, _, _>(
                            name,
                            version.min(1),
                            qh,
                            (),
                        ),
                    );
                }
                "zwp_input_method_manager_v2" => {
                    state.input_method_mgr = Some(
                        registry
                            .bind::<zwp_input_method_manager_v2::ZwpInputMethodManagerV2, _, _>(
                                name,
                                version.min(1),
                                qh,
                                (),
                            ),
                    );
                }
                "zwp_virtual_keyboard_manager_v1" => {
                    state.virtual_kb_mgr = Some(
                        registry
                            .bind::<zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1, _, _>(
                                name,
                                version.min(1),
                                qh,
                                (),
                            ),
                    );
                }
                "zwlr_virtual_pointer_manager_v1" => {
                    state.virtual_pointer_mgr = Some(
                        registry
                            .bind::<zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1, _, _>(
                                name,
                                version.min(2),
                                qh,
                                (),
                            ),
                    );
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<wl_compositor::WlCompositor, ()> for TestClientState {
    fn event(
        _: &mut Self,
        _: &wl_compositor::WlCompositor,
        _: wl_compositor::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_surface::WlSurface, ()> for TestClientState {
    fn event(
        state: &mut Self,
        _: &wl_surface::WlSurface,
        event: wl_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_surface::Event::PreferredBufferScale { factor } = event {
            state.preferred_buffer_scale = Some(factor);
        }
    }
}

impl Dispatch<wl_shm::WlShm, ()> for TestClientState {
    fn event(
        _: &mut Self,
        _: &wl_shm::WlShm,
        _: wl_shm::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_shm_pool::WlShmPool, ()> for TestClientState {
    fn event(
        _: &mut Self,
        _: &wl_shm_pool::WlShmPool,
        _: wl_shm_pool::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_buffer::WlBuffer, ()> for TestClientState {
    fn event(
        _: &mut Self,
        _: &wl_buffer::WlBuffer,
        _: wl_buffer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for TestClientState {
    fn event(
        _: &mut Self,
        wm_base: &xdg_wm_base::XdgWmBase,
        event: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            wm_base.pong(serial);
        }
    }
}

impl Dispatch<xdg_positioner::XdgPositioner, ()> for TestClientState {
    fn event(
        _: &mut Self,
        _: &xdg_positioner::XdgPositioner,
        _: xdg_positioner::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<xdg_surface::XdgSurface, ()> for TestClientState {
    fn event(
        state: &mut Self,
        _: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            state.configured_serial = Some(serial);
        }
    }
}

impl Dispatch<xdg_toplevel::XdgToplevel, ()> for TestClientState {
    fn event(
        state: &mut Self,
        _: &xdg_toplevel::XdgToplevel,
        event: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            xdg_toplevel::Event::Configure {
                width,
                height,
                states,
            } => {
                state.toplevel_configured = true;
                state.configure_count += 1;
                state.last_toplevel_size = (width, height);
                state.last_toplevel_states = states;
            }
            xdg_toplevel::Event::ConfigureBounds { width, height } => {
                state.last_bounds = Some((width, height));
            }
            _ => {}
        }
    }
}

impl Dispatch<zxdg_decoration_manager_v1::ZxdgDecorationManagerV1, ()> for TestClientState {
    fn event(
        _: &mut Self,
        _: &zxdg_decoration_manager_v1::ZxdgDecorationManagerV1,
        _: zxdg_decoration_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<zxdg_toplevel_decoration_v1::ZxdgToplevelDecorationV1, ()> for TestClientState {
    fn event(
        state: &mut Self,
        _: &zxdg_toplevel_decoration_v1::ZxdgToplevelDecorationV1,
        event: zxdg_toplevel_decoration_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zxdg_toplevel_decoration_v1::Event::Configure {
            mode: wayland_client::WEnum::Value(mode),
        } = event
        {
            state.decoration_mode = Some(mode);
        }
    }
}

impl Dispatch<xdg_popup::XdgPopup, ()> for TestClientState {
    fn event(
        state: &mut Self,
        _: &xdg_popup::XdgPopup,
        event: xdg_popup::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_popup::Event::Configure { width, height, .. } = event {
            state.popup_configured_size = Some((width, height));
        }
    }
}

impl Dispatch<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1, ()> for TestClientState {
    fn event(
        _: &mut Self,
        _: &wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
        _: wp_fractional_scale_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wp_fractional_scale_v1::WpFractionalScaleV1, ()> for TestClientState {
    fn event(
        state: &mut Self,
        _: &wp_fractional_scale_v1::WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            state.preferred_fractional_scale = Some(scale);
        }
    }
}

impl Dispatch<wp_viewporter::WpViewporter, ()> for TestClientState {
    fn event(
        _: &mut Self,
        _: &wp_viewporter::WpViewporter,
        _: wp_viewporter::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wp_viewport::WpViewport, ()> for TestClientState {
    fn event(
        _: &mut Self,
        _: &wp_viewport::WpViewport,
        _: wp_viewport::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_output::WlOutput, ()> for TestClientState {
    fn event(
        state: &mut Self,
        proxy: &wl_output::WlOutput,
        event: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Name { name } = event {
            if let Some(entry) = state.all_outputs.iter_mut().find(|(out, _)| out == proxy) {
                entry.1 = Some(name);
            }
        }
    }
}

impl Dispatch<zwlr_layer_shell_v1::ZwlrLayerShellV1, ()> for TestClientState {
    fn event(
        _: &mut Self,
        _: &zwlr_layer_shell_v1::ZwlrLayerShellV1,
        _: zwlr_layer_shell_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, ()> for TestClientState {
    fn event(
        state: &mut Self,
        _: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_layer_surface_v1::Event::Configure {
            serial,
            width,
            height,
        } = event
        {
            state.layer_configured_serial = Some(serial);
            state.layer_configured_size = Some((width, height));
        }
    }
}

impl Dispatch<ext_session_lock_manager_v1::ExtSessionLockManagerV1, ()> for TestClientState {
    fn event(
        _: &mut Self,
        _: &ext_session_lock_manager_v1::ExtSessionLockManagerV1,
        _: ext_session_lock_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ext_session_lock_v1::ExtSessionLockV1, ()> for TestClientState {
    fn event(
        state: &mut Self,
        _: &ext_session_lock_v1::ExtSessionLockV1,
        event: ext_session_lock_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_session_lock_v1::Event::Locked => state.lock_acquired = true,
            ext_session_lock_v1::Event::Finished => state.lock_finished = true,
            _ => {}
        }
    }
}

impl Dispatch<ext_session_lock_surface_v1::ExtSessionLockSurfaceV1, ()> for TestClientState {
    fn event(
        state: &mut Self,
        _: &ext_session_lock_surface_v1::ExtSessionLockSurfaceV1,
        event: ext_session_lock_surface_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_session_lock_surface_v1::Event::Configure {
            serial,
            width,
            height,
        } = event
        {
            state.lock_surface_configured_serial = Some(serial);
            state.lock_surface_configured_size = Some((width, height));
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for TestClientState {
    fn event(
        _: &mut Self,
        _: &wl_seat::WlSeat,
        _: wl_seat::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for TestClientState {
    fn event(
        state: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter { .. } => {
                state.pointer_entered = true;
            }
            wl_pointer::Event::Button {
                button,
                state: btn_state,
                ..
            } => {
                if btn_state == wayland_client::WEnum::Value(wl_pointer::ButtonState::Pressed) {
                    state.pointer_buttons_pressed.push(button);
                }
            }
            wl_pointer::Event::Axis {
                axis: wayland_client::WEnum::Value(axis),
                value,
                ..
            } => {
                state.pointer_axis_values.push((axis, value));
            }
            _ => {}
        }
    }
}

impl Dispatch<zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1, ()>
    for TestClientState
{
    fn event(
        _: &mut Self,
        _: &zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1,
        _: zwlr_virtual_pointer_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1, ()> for TestClientState {
    fn event(
        _: &mut Self,
        _: &zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1,
        _: zwlr_virtual_pointer_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1, ()> for TestClientState {
    fn event(
        _: &mut Self,
        _: &zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1,
        _: zwlr_screencopy_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<zwlr_screencopy_frame_v1::ZwlrScreencopyFrameV1, ()> for TestClientState {
    fn event(
        state: &mut Self,
        _: &zwlr_screencopy_frame_v1::ZwlrScreencopyFrameV1,
        event: zwlr_screencopy_frame_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_screencopy_frame_v1::Event::Buffer {
                format: wayland_client::WEnum::Value(fmt),
                width,
                height,
                stride,
            } => {
                state.screencopy_buffer_spec = Some((fmt, width, height, stride));
            }
            zwlr_screencopy_frame_v1::Event::BufferDone => {
                state.screencopy_buffer_done = true;
            }
            zwlr_screencopy_frame_v1::Event::Ready { .. } => {
                state.screencopy_ready = true;
            }
            zwlr_screencopy_frame_v1::Event::Failed => {
                state.screencopy_failed = true;
            }
            _ => {}
        }
    }
}

impl Dispatch<zwlr_export_dmabuf_manager_v1::ZwlrExportDmabufManagerV1, ()> for TestClientState {
    fn event(
        _: &mut Self,
        _: &zwlr_export_dmabuf_manager_v1::ZwlrExportDmabufManagerV1,
        _: zwlr_export_dmabuf_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<zwlr_export_dmabuf_frame_v1::ZwlrExportDmabufFrameV1, ()> for TestClientState {
    fn event(
        state: &mut Self,
        _: &zwlr_export_dmabuf_frame_v1::ZwlrExportDmabufFrameV1,
        event: zwlr_export_dmabuf_frame_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_export_dmabuf_frame_v1::Event::Cancel {
            reason: wayland_client::WEnum::Value(reason),
        } = event
        {
            state.export_dmabuf_cancel_reason = Some(reason);
        }
    }
}

impl Dispatch<zwp_text_input_manager_v3::ZwpTextInputManagerV3, ()> for TestClientState {
    fn event(
        _: &mut Self,
        _: &zwp_text_input_manager_v3::ZwpTextInputManagerV3,
        _: zwp_text_input_manager_v3::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<zwp_text_input_v3::ZwpTextInputV3, ()> for TestClientState {
    fn event(
        state: &mut Self,
        _: &zwp_text_input_v3::ZwpTextInputV3,
        event: zwp_text_input_v3::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwp_text_input_v3::Event::Enter { .. } => state.text_input_entered = true,
            zwp_text_input_v3::Event::Leave { .. } => state.text_input_entered = false,
            zwp_text_input_v3::Event::CommitString { text: Some(txt) } => {
                state.text_input_committed_strings.push(txt);
            }
            zwp_text_input_v3::Event::Done { .. } => {
                state.text_input_done_count += 1;
            }
            _ => {}
        }
    }
}

impl Dispatch<zwp_input_method_manager_v2::ZwpInputMethodManagerV2, ()> for TestClientState {
    fn event(
        _: &mut Self,
        _: &zwp_input_method_manager_v2::ZwpInputMethodManagerV2,
        _: zwp_input_method_manager_v2::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<zwp_input_method_v2::ZwpInputMethodV2, ()> for TestClientState {
    fn event(
        state: &mut Self,
        _: &zwp_input_method_v2::ZwpInputMethodV2,
        event: zwp_input_method_v2::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwp_input_method_v2::Event::Activate => state.im_activated = true,
            zwp_input_method_v2::Event::Deactivate => state.im_activated = false,
            zwp_input_method_v2::Event::Unavailable => state.im_deactivated = true,
            zwp_input_method_v2::Event::Done => {
                state.im_done_count += 1;
                state.im_done_serial += 1;
            }
            _ => {}
        }
    }
}

impl Dispatch<zwp_input_popup_surface_v2::ZwpInputPopupSurfaceV2, ()> for TestClientState {
    fn event(
        state: &mut Self,
        _: &zwp_input_popup_surface_v2::ZwpInputPopupSurfaceV2,
        event: zwp_input_popup_surface_v2::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwp_input_popup_surface_v2::Event::TextInputRectangle {
            x,
            y,
            width,
            height,
        } = event
        {
            state.im_popup_cursor_rect = Some((x, y, width, height));
        }
    }
}

impl Dispatch<zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1, ()>
    for TestClientState
{
    fn event(
        _: &mut Self,
        _: &zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1,
        _: zwp_virtual_keyboard_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1, ()> for TestClientState {
    fn event(
        _: &mut Self,
        _: &zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1,
        _: zwp_virtual_keyboard_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

enum ServerCommand {
    FocusDir(FocusDirection),
    CycleWidth,
    CenterFocusedColumn,
    ScrollBy(i32),
    ToggleFullscreenFocused,
    SwitchWorkspace(usize),
    MoveFocusedToWorkspaceDelta(isize),
    RecomputeUsableViewport,
    SetResizedViewport(Rectangle<i32, Logical>),
    SettleAnimations,
    AddSecondaryOutput {
        name: String,
        physical_size: (i32, i32),
        scale: f64,
        origin: (i32, i32),
    },
    MoveFocusedFloatingRect {
        rect: Rectangle<i32, Logical>,
        reply: mpsc::Sender<Vec<String>>,
    },
    SetOutputPolicy {
        output_name: String,
        prism_mode: PrismMode,
        reply: mpsc::Sender<(ScaleStrategy, ScaleStrategy)>,
    },
    ClickActiveImePopup {
        dx: f64,
        dy: f64,
        button: u32,
        reply: mpsc::Sender<(bool, bool)>,
    },
    PointerMotionAt {
        pos: (f64, f64),
        reply: mpsc::Sender<String>,
    },
    PointerClickAt {
        pos: (f64, f64),
        button: u32,
        reply: mpsc::Sender<String>,
    },
    DisconnectOutput {
        name: String,
        fallback: Option<String>,
        reply: mpsc::Sender<(usize, String)>,
    },
    QueryWindowUnder {
        pos: (f64, f64),
        reply: mpsc::Sender<bool>,
    },
}

struct HeadlessServer {
    socket_path: PathBuf,
    ipc_socket_path: PathBuf,
    loop_signal: LoopSignal,
    cmd_tx: mpsc::Sender<ServerCommand>,
    observed_windows: Arc<AtomicUsize>,
    observed_active_windows: Arc<AtomicUsize>,
    observed_shown_windows: Arc<AtomicUsize>,
    observed_active_anims: Arc<AtomicBool>,
    observed_scroll_x: Arc<AtomicI32>,
    observed_session_locked: Arc<AtomicBool>,
    observed_lock_surfaces: Arc<AtomicUsize>,
    observed_ime_popups: Arc<AtomicUsize>,
    observed_viewport_w: Arc<AtomicUsize>,
    observed_viewport_h: Arc<AtomicUsize>,
    observed_keyboard_focus_is_toplevel: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<anyhow::Result<()>>>,
}

impl HeadlessServer {
    fn start(
        socket_name: &str,
        physical_size: (i32, i32),
        prism_config: PrismConfig,
    ) -> anyhow::Result<(tempfile::TempDir, Self)> {
        Self::start_with_lock(socket_name, physical_size, prism_config, false)
    }

    fn start_with_lock(
        socket_name: &str,
        physical_size: (i32, i32),
        prism_config: PrismConfig,
        start_locked: bool,
    ) -> anyhow::Result<(tempfile::TempDir, Self)> {
        let runtime_dir = tempfile::tempdir()?;
        let socket_path = runtime_dir.path().join(socket_name);
        let socket_path_for_server = socket_path.clone();
        let ipc_socket_path = runtime_dir.path().join(format!("{socket_name}.ipc"));
        let ipc_path_for_server = ipc_socket_path.clone();
        let socket_label = socket_name.to_string();

        let (ready_tx, ready_rx) = mpsc::channel();
        let (cmd_tx, cmd_rx) = mpsc::channel::<ServerCommand>();
        let observed_windows = Arc::new(AtomicUsize::new(0));
        let observed_windows_server = Arc::clone(&observed_windows);
        let observed_active_windows = Arc::new(AtomicUsize::new(0));
        let observed_active_windows_server = Arc::clone(&observed_active_windows);
        let observed_shown_windows = Arc::new(AtomicUsize::new(0));
        let observed_shown_windows_server = Arc::clone(&observed_shown_windows);
        let observed_active_anims = Arc::new(AtomicBool::new(false));
        let observed_active_anims_server = Arc::clone(&observed_active_anims);
        let observed_scroll_x = Arc::new(AtomicI32::new(0));
        let observed_scroll_x_server = Arc::clone(&observed_scroll_x);
        let observed_session_locked = Arc::new(AtomicBool::new(false));
        let observed_session_locked_server = Arc::clone(&observed_session_locked);
        let observed_lock_surfaces = Arc::new(AtomicUsize::new(0));
        let observed_lock_surfaces_server = Arc::clone(&observed_lock_surfaces);
        let observed_ime_popups = Arc::new(AtomicUsize::new(0));
        let observed_ime_popups_server = Arc::clone(&observed_ime_popups);
        let observed_viewport_w = Arc::new(AtomicUsize::new(0));
        let observed_viewport_w_server = Arc::clone(&observed_viewport_w);
        let observed_viewport_h = Arc::new(AtomicUsize::new(0));
        let observed_viewport_h_server = Arc::clone(&observed_viewport_h);
        let observed_keyboard_focus_is_toplevel = Arc::new(AtomicBool::new(false));
        let observed_keyboard_focus_is_toplevel_server =
            Arc::clone(&observed_keyboard_focus_is_toplevel);

        let server_handle = thread::spawn(move || -> anyhow::Result<()> {
            let mut event_loop: EventLoop<'static, LoopData> = EventLoop::try_new()?;
            let loop_signal = event_loop.get_signal();

            let mut display: Display<VeyraState> = Display::new()?;
            register_wayland_sources_absolute(
                &mut event_loop,
                &mut display,
                socket_path_for_server,
            )?;

            let mut state = VeyraState::new(
                display.handle(),
                loop_signal.clone(),
                "veyra-headless-0",
                physical_size.into(),
                prism_config,
                socket_label,
            )?;
            if start_locked {
                state.layout.set_session_locked(true);
                state.pending_redraw = true;
            }

            let mut ipc_server = IpcServer::bind(ipc_path_for_server)?;
            ready_tx.send(loop_signal)?;

            let mut loop_data = LoopData { display, state };
            event_loop.run(Some(Duration::from_millis(10)), &mut loop_data, |data| {
                data.state.prune_dead_lock_surfaces();
                ipc_server.poll(&mut data.state);
                while let Ok(cmd) = cmd_rx.try_recv() {
                    match cmd {
                        ServerCommand::FocusDir(dir) => data.state.flow_focus_direction(dir),
                        ServerCommand::CycleWidth => data.state.flow_cycle_column_width(),
                        ServerCommand::CenterFocusedColumn => {
                            data.state.flow_center_focused_column();
                        }
                        ServerCommand::ScrollBy(dx) => {
                            data.state.flow_scroll_by(dx);
                        }
                        ServerCommand::ToggleFullscreenFocused => {
                            if let Some(window) = data.state.focused_window() {
                                data.state.toggle_fullscreen_window(&window);
                            }
                        }
                        ServerCommand::SwitchWorkspace(idx) => {
                            data.state.flow_switch_workspace(idx);
                        }
                        ServerCommand::MoveFocusedToWorkspaceDelta(delta) => {
                            data.state.flow_move_focused_to_workspace_delta(delta);
                        }
                        ServerCommand::RecomputeUsableViewport => {
                            let out = data.state.output.clone();
                            data.state.recompute_usable_viewport(&out);
                        }
                        ServerCommand::SetResizedViewport(usable) => {
                            if let Some(full) =
                                data.state.layout.output_geometry(&data.state.output)
                            {
                                let _ =
                                    data.state.layout.set_viewport_with_fullscreen(usable, full);
                            }
                        }
                        ServerCommand::SettleAnimations => {
                            let mut t = Instant::now();
                            for _ in 0..160 {
                                t += Duration::from_millis(16);
                                if !data.state.layout.tick_animations(t) {
                                    break;
                                }
                            }
                        }
                        ServerCommand::AddSecondaryOutput {
                            name,
                            physical_size,
                            scale,
                            origin,
                        } => {
                            use smithay::{
                                output::{
                                    Mode as OutputMode, Output, PhysicalProperties,
                                    Scale as OutputScale, Subpixel,
                                },
                                utils::Transform,
                            };
                            let out = Output::new(
                                name.clone(),
                                PhysicalProperties {
                                    size: (600, 340).into(),
                                    subpixel: Subpixel::Unknown,
                                    make: "Veyra".into(),
                                    model: "MixedDPI".into(),
                                },
                            );
                            let mode = OutputMode {
                                size: physical_size.into(),
                                refresh: 60_000,
                            };
                            let frac_scale = OutputScale::Fractional(scale);
                            out.change_current_state(
                                Some(mode),
                                Some(Transform::Normal),
                                Some(frac_scale),
                                Some(origin.into()),
                            );
                            out.set_preferred(mode);
                            let policy = OutputRenderPolicy::resolve(
                                physical_size.into(),
                                scale,
                                PrismMode::Auto,
                                None,
                                PrismBudget::default(),
                            );
                            data.state.register_output_policy(name, policy);
                            data.state.layout.map_output(&out, origin.into());
                            data.state.notify_all_surfaces_scale_preferences();
                        }
                        ServerCommand::MoveFocusedFloatingRect { rect, reply } => {
                            let mut names = Vec::new();
                            if let Some(window) = data.state.focused_window() {
                                if data.state.layout.window_layer(&window)
                                    != Some(veyra_compositor::layout::WindowLayer::Floating)
                                {
                                    let _ = data.state.layout.toggle_floating(&window);
                                }
                                data.state.layout.update_floating_rect(&window, rect);
                                data.state.notify_all_surfaces_scale_preferences();
                                names = data
                                    .state
                                    .outputs_for_window(&window)
                                    .into_iter()
                                    .map(|o| o.name())
                                    .collect();
                            }
                            let _ = reply.send(names);
                        }
                        ServerCommand::SetOutputPolicy {
                            output_name,
                            prism_mode,
                            reply,
                        } => {
                            let target_strategy = data
                                .state
                                .set_output_policy(Some(&output_name), None, Some(prism_mode), None)
                                .expect("set_output_policy")
                                .effective_strategy;
                            let primary_strategy = data
                                .state
                                .policy_for_output(&data.state.output)
                                .effective_strategy;
                            let _ = reply.send((target_strategy, primary_strategy));
                        }
                        ServerCommand::ClickActiveImePopup {
                            dx,
                            dy,
                            button,
                            reply,
                        } => {
                            use smithay::backend::input::ButtonState;
                            let popup_pos = data.state.layout.ime_popups().first().map(|popup| {
                                if let Some(parent) = popup.get_parent() {
                                    let cursor = popup.text_input_rectangle();
                                    smithay::utils::Point::<f64, Logical>::from((
                                        f64::from(parent.location.loc.x + cursor.loc.x) + dx,
                                        f64::from(
                                            parent.location.loc.y + cursor.loc.y + cursor.size.h,
                                        ) + dy,
                                    ))
                                } else {
                                    smithay::utils::Point::<f64, Logical>::from((
                                        48.0 + dx,
                                        48.0 + dy,
                                    ))
                                }
                            });
                            let (hit_inside, missed_outside) = if let Some(pos) = popup_pos {
                                let hit = data.state.layout.ime_popup_surface_under(pos).is_some();
                                let miss = data
                                    .state
                                    .layout
                                    .ime_popup_surface_under((1.0, 1.0).into())
                                    .is_none();
                                veyra_compositor::input::process_pointer_motion_at(
                                    &mut data.state,
                                    pos,
                                    100,
                                );
                                veyra_compositor::input::process_pointer_button(
                                    &mut data.state,
                                    button,
                                    ButtonState::Pressed,
                                    101,
                                );
                                veyra_compositor::input::process_pointer_button(
                                    &mut data.state,
                                    button,
                                    ButtonState::Released,
                                    102,
                                );
                                (hit, miss)
                            } else {
                                (false, false)
                            };
                            let _ = reply.send((hit_inside, missed_outside));
                        }
                        ServerCommand::PointerMotionAt { pos, reply } => {
                            veyra_compositor::input::process_pointer_motion_at(
                                &mut data.state,
                                pos.into(),
                                200,
                            );
                            let _ = reply.send(data.state.layout.active_output_name().to_string());
                        }
                        ServerCommand::PointerClickAt { pos, button, reply } => {
                            use smithay::backend::input::ButtonState;
                            veyra_compositor::input::process_pointer_motion_at(
                                &mut data.state,
                                pos.into(),
                                201,
                            );
                            veyra_compositor::input::process_pointer_button(
                                &mut data.state,
                                button,
                                ButtonState::Pressed,
                                202,
                            );
                            veyra_compositor::input::process_pointer_button(
                                &mut data.state,
                                button,
                                ButtonState::Released,
                                203,
                            );
                            let _ = reply.send(data.state.layout.active_output_name().to_string());
                        }
                        ServerCommand::DisconnectOutput {
                            name,
                            fallback,
                            reply,
                        } => {
                            let removed = data
                                .state
                                .layout
                                .space()
                                .outputs()
                                .find(|o| o.name() == name)
                                .cloned();
                            let fallback_out = fallback.as_deref().and_then(|fb| {
                                data.state
                                    .layout
                                    .space()
                                    .outputs()
                                    .find(|o| o.name() == fb)
                                    .cloned()
                            });
                            if let Some(removed) = removed {
                                data.state
                                    .handle_output_disconnected(&removed, fallback_out.as_ref());
                                data.state.clamp_pointer_to_outputs();
                            }
                            let _ = reply.send((
                                data.state.layout.window_count(),
                                data.state.layout.active_output_name().to_string(),
                            ));
                        }
                        ServerCommand::QueryWindowUnder { pos, reply } => {
                            let hit = data.state.layout.window_under(pos.into()).is_some();
                            let _ = reply.send(hit);
                        }
                    }
                }
                let _ = data.display.flush_clients();
                if !data.state.pending_screencopies.is_empty() {
                    veyra_compositor::wayland::screencopy::fulfill_pending_screencopies_headless(
                        &mut data.state,
                    );
                }
                if !data.state.pending_dmabuf_exports.is_empty() {
                    veyra_compositor::wayland::export_dmabuf::fulfill_pending_dmabuf_exports_headless(
                        &mut data.state,
                    );
                }
                if let Some(next_focus) = data.state.layout.refresh() {
                    data.state.sync_keyboard_focus(next_focus.as_ref());
                }
                observed_windows_server.store(data.state.layout.window_count(), Ordering::SeqCst);
                observed_active_windows_server
                    .store(data.state.layout.active_window_count(), Ordering::SeqCst);
                let shown_count = data
                    .state
                    .layout
                    .all_windows()
                    .filter(|w| data.state.layout.window_has_shown(w))
                    .count();
                observed_shown_windows_server.store(shown_count, Ordering::SeqCst);
                observed_active_anims_server
                    .store(data.state.layout.has_active_animations(), Ordering::SeqCst);
                observed_scroll_x_server
                    .store(data.state.layout.active_scroll_offset(), Ordering::SeqCst);
                observed_session_locked_server
                    .store(data.state.is_session_locked(), Ordering::SeqCst);
                observed_lock_surfaces_server
                    .store(data.state.layout.lock_surface_count(), Ordering::SeqCst);
                observed_ime_popups_server
                    .store(data.state.layout.ime_popup_count(), Ordering::SeqCst);
                let vp = data.state.layout.viewport();
                observed_viewport_w_server.store(vp.size.w.max(0) as usize, Ordering::SeqCst);
                observed_viewport_h_server.store(vp.size.h.max(0) as usize, Ordering::SeqCst);
                let focus_is_toplevel = data
                    .state
                    .seat
                    .get_keyboard()
                    .and_then(|kb| kb.current_focus())
                    .is_some_and(|f| data.state.layout.window_for_surface(&f.0).is_some());
                observed_keyboard_focus_is_toplevel_server
                    .store(focus_is_toplevel, Ordering::SeqCst);
                ipc_server.poll(&mut data.state);
            })?;

            Ok(())
        });

        let loop_signal = ready_rx.recv_timeout(Duration::from_secs(5))?;
        Ok((
            runtime_dir,
            Self {
                socket_path,
                ipc_socket_path,
                loop_signal,
                cmd_tx,
                observed_windows,
                observed_active_windows,
                observed_shown_windows,
                observed_active_anims,
                observed_scroll_x,
                observed_session_locked,
                observed_lock_surfaces,
                observed_ime_popups,
                observed_viewport_w,
                observed_viewport_h,
                observed_keyboard_focus_is_toplevel,
                thread: Some(server_handle),
            },
        ))
    }

    fn send(&self, cmd: ServerCommand) -> anyhow::Result<()> {
        self.cmd_tx.send(cmd)?;
        self.loop_signal.wakeup();
        Ok(())
    }

    fn stop(mut self) -> anyhow::Result<()> {
        self.loop_signal.stop();
        self.loop_signal.wakeup();
        if let Some(handle) = self.thread.take() {
            handle
                .join()
                .map_err(|_| anyhow::anyhow!("server thread panicked"))??;
        }
        Ok(())
    }
}

fn attach_solid_shm_buffer(
    shm: &wl_shm::WlShm,
    surface: &wl_surface::WlSurface,
    width: i32,
    height: i32,
    qh: &QueueHandle<TestClientState>,
) -> anyhow::Result<wl_buffer::WlBuffer> {
    let stride = width * 4;
    let byte_len = (stride * height) as usize;
    let mut backing = tempfile::tempfile()?;
    backing.write_all(&vec![0xFFu8; byte_len])?;
    backing.flush()?;

    let pool = shm.create_pool(backing.as_fd(), byte_len as i32, qh, ());
    let buffer = pool.create_buffer(0, width, height, stride, wl_shm::Format::Argb8888, qh, ());
    pool.destroy();
    surface.attach(Some(&buffer), 0, 0);
    surface.damage_buffer(0, 0, width, height);
    surface.commit();
    Ok(buffer)
}

fn has_xdg_state(states_bytes: &[u8], expected: xdg_toplevel::State) -> bool {
    let expected_u32 = expected as u32;
    states_bytes
        .chunks_exact(4)
        .map(|chunk| u32::from_ne_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .any(|val| val == expected_u32)
}

fn read_ipc_reply(reader: &mut BufReader<&mut UnixStream>) -> anyhow::Result<String> {
    let mut line = String::new();
    for _ in 0..16 {
        line.clear();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            anyhow::bail!("IPC stream closed before reply");
        }
        if line.contains("\"type\":\"reply\"") {
            return Ok(line);
        }
    }
    anyhow::bail!("exceeded max skipped push events waiting for IPC reply");
}

#[test]
fn headless_client_lifecycle_and_clean_exit() -> anyhow::Result<()> {
    let (_runtime_dir, server) =
        HeadlessServer::start("veyra-headless-basic", (1280, 800), PrismConfig::default())?;
    let socket_path = server.socket_path.clone();
    assert!(
        socket_path.exists(),
        "Wayland socket should exist while server runs"
    );

    {
        let stream = UnixStream::connect(&socket_path)?;
        let conn = Connection::from_socket(stream)?;
        let mut event_queue = conn.new_event_queue::<TestClientState>();
        let qh = event_queue.handle();

        let mut client_state = TestClientState::default();
        conn.display().get_registry(&qh, ());
        event_queue.roundtrip(&mut client_state)?;

        for required in [
            "wl_compositor",
            "wl_shm",
            "xdg_wm_base",
            "zxdg_decoration_manager_v1",
            "wl_seat",
            "wl_output",
            "wp_fractional_scale_manager_v1",
            "wp_viewporter",
            "zwp_text_input_manager_v3",
            "zwp_input_method_manager_v2",
            "zwp_virtual_keyboard_manager_v1",
        ] {
            assert!(
                client_state.globals.contains(required),
                "missing required global: {required}; got {:?}",
                client_state.globals
            );
        }

        let compositor = client_state.compositor.as_ref().unwrap().clone();
        let shm = client_state.shm.as_ref().unwrap().clone();
        let wm_base = client_state.wm_base.as_ref().unwrap().clone();

        let surface = compositor.create_surface(&qh, ());
        let xdg_surface = wm_base.get_xdg_surface(&surface, &qh, ());
        let _xdg_toplevel = xdg_surface.get_toplevel(&qh, ());
        surface.commit();

        event_queue.roundtrip(&mut client_state)?;
        assert!(
            client_state.toplevel_configured,
            "expected initial xdg_toplevel::configure"
        );
        let serial = client_state
            .configured_serial
            .expect("expected initial xdg_surface::configure serial");
        xdg_surface.ack_configure(serial);

        let _buffer = attach_solid_shm_buffer(&shm, &surface, 64, 64, &qh)?;
        event_queue.roundtrip(&mut client_state)?;
        assert_eq!(
            server.observed_windows.load(Ordering::SeqCst),
            1,
            "compositor should map 1 window after initial xdg_toplevel commit"
        );
    }

    server.stop()?;
    assert!(
        !socket_path.exists(),
        "Wayland socket should be cleaned up after server exits"
    );

    Ok(())
}

#[test]
fn headless_maximize_resize_and_popup_lifecycle() -> anyhow::Result<()> {
    let (_runtime_dir, server) =
        HeadlessServer::start("veyra-headless-p15", (1280, 800), PrismConfig::default())?;
    let socket_path = server.socket_path.clone();

    {
        let stream = UnixStream::connect(&socket_path)?;
        let conn = Connection::from_socket(stream)?;
        let mut event_queue = conn.new_event_queue::<TestClientState>();
        let qh = event_queue.handle();

        let mut client_state = TestClientState::default();
        conn.display().get_registry(&qh, ());
        event_queue.roundtrip(&mut client_state)?;

        let compositor = client_state.compositor.as_ref().unwrap().clone();
        let shm = client_state.shm.as_ref().unwrap().clone();
        let wm_base = client_state.wm_base.as_ref().unwrap().clone();

        let surface = compositor.create_surface(&qh, ());
        let xdg_surface = wm_base.get_xdg_surface(&surface, &qh, ());
        let xdg_toplevel = xdg_surface.get_toplevel(&qh, ());
        surface.commit();

        event_queue.roundtrip(&mut client_state)?;
        assert_eq!(client_state.last_toplevel_size, (1005, 776));
        assert!(has_xdg_state(
            &client_state.last_toplevel_states,
            xdg_toplevel::State::TiledLeft
        ));
        let serial = client_state.configured_serial.take().unwrap();
        xdg_surface.ack_configure(serial);
        let _initial_buf = attach_solid_shm_buffer(&shm, &surface, 1005, 776, &qh)?;
        event_queue.roundtrip(&mut client_state)?;

        // Request maximize and verify output-sized configure (1280x800) with Maximized state.
        xdg_toplevel.set_maximized();
        event_queue.roundtrip(&mut client_state)?;
        assert_eq!(client_state.last_toplevel_size, (1280, 800));
        assert!(
            has_xdg_state(
                &client_state.last_toplevel_states,
                xdg_toplevel::State::Maximized
            ),
            "expected Maximized state after set_maximized()"
        );
        let max_serial = client_state.configured_serial.take().unwrap();
        xdg_surface.ack_configure(max_serial);
        let _max_buf = attach_solid_shm_buffer(&shm, &surface, 1280, 800, &qh)?;
        event_queue.roundtrip(&mut client_state)?;

        // Request unmaximize and verify Maximized state clears and Flow tiled column size restores.
        xdg_toplevel.unset_maximized();
        event_queue.roundtrip(&mut client_state)?;
        assert_eq!(client_state.last_toplevel_size, (1005, 776));
        assert!(
            !has_xdg_state(
                &client_state.last_toplevel_states,
                xdg_toplevel::State::Maximized
            ),
            "expected Maximized state cleared after unset_maximized()"
        );
        assert!(
            has_xdg_state(
                &client_state.last_toplevel_states,
                xdg_toplevel::State::TiledLeft
            ),
            "expected TiledLeft restored after unset_maximized()"
        );
        let unmax_serial = client_state.configured_serial.take().unwrap();
        xdg_surface.ack_configure(unmax_serial);
        let _restored_buf = attach_solid_shm_buffer(&shm, &surface, 1005, 776, &qh)?;
        event_queue.roundtrip(&mut client_state)?;

        // Create an xdg_popup and verify constrained configure + SHM commit.
        let positioner = wm_base.create_positioner(&qh, ());
        positioner.set_size(160, 120);
        positioner.set_anchor_rect(10, 10, 40, 20);
        positioner.set_anchor(xdg_positioner::Anchor::BottomLeft);
        positioner.set_gravity(xdg_positioner::Gravity::BottomRight);
        positioner.set_constraint_adjustment(
            xdg_positioner::ConstraintAdjustment::FlipX
                | xdg_positioner::ConstraintAdjustment::FlipY,
        );

        let popup_wl_surface = compositor.create_surface(&qh, ());
        let popup_xdg_surface = wm_base.get_xdg_surface(&popup_wl_surface, &qh, ());
        let xdg_popup = popup_xdg_surface.get_popup(Some(&xdg_surface), &positioner, &qh, ());
        popup_wl_surface.commit();

        event_queue.roundtrip(&mut client_state)?;
        assert_eq!(client_state.popup_configured_size, Some((160, 120)));
        let popup_serial = client_state.configured_serial.take().unwrap();
        popup_xdg_surface.ack_configure(popup_serial);
        let _popup_buf = attach_solid_shm_buffer(&shm, &popup_wl_surface, 160, 120, &qh)?;
        event_queue.roundtrip(&mut client_state)?;

        xdg_popup.destroy();
        popup_xdg_surface.destroy();
        popup_wl_surface.destroy();
        positioner.destroy();
        event_queue.roundtrip(&mut client_state)?;
    }

    server.stop()?;
    assert!(!socket_path.exists());
    Ok(())
}

#[test]
fn headless_prism_protocols_and_scale_negotiation() -> anyhow::Result<()> {
    // 4K (3840x2160) @ 150% Auto -> candidate R=3 -> preferred_scale = 360 (3.0 * 120), preferred_buffer_scale = 3
    let prism_config = PrismConfig {
        requested_scale: Some(1.5),
        requested_mode: PrismMode::Auto,
        ..PrismConfig::default()
    };
    let (_runtime_dir, server) =
        HeadlessServer::start("veyra-headless-prism", (3840, 2160), prism_config)?;
    let socket_path = server.socket_path.clone();

    {
        let stream = UnixStream::connect(&socket_path)?;
        let conn = Connection::from_socket(stream)?;
        let mut event_queue = conn.new_event_queue::<TestClientState>();
        let qh = event_queue.handle();

        let mut client_state = TestClientState::default();
        conn.display().get_registry(&qh, ());
        event_queue.roundtrip(&mut client_state)?;

        let compositor = client_state.compositor.as_ref().unwrap().clone();
        let shm = client_state.shm.as_ref().unwrap().clone();
        let wm_base = client_state.wm_base.as_ref().unwrap().clone();
        let fractional_mgr = client_state
            .fractional_scale_mgr
            .as_ref()
            .expect("wp_fractional_scale_manager_v1 missing")
            .clone();
        let viewporter = client_state
            .viewporter
            .as_ref()
            .expect("wp_viewporter missing")
            .clone();

        let surface = compositor.create_surface(&qh, ());
        let _fs = fractional_mgr.get_fractional_scale(&surface, &qh, ());
        let viewport = viewporter.get_viewport(&surface, &qh, ());

        let xdg_surface = wm_base.get_xdg_surface(&surface, &qh, ());
        let xdg_toplevel = xdg_surface.get_toplevel(&qh, ());
        surface.commit();

        event_queue.roundtrip(&mut client_state)?;
        assert_eq!(
            client_state.last_toplevel_size,
            (2029, 1416),
            "expected initial Flow 80% column configure in logical 2560x1440 coordinates"
        );
        assert_eq!(
            client_state.preferred_fractional_scale,
            Some(360),
            "expected 3.0x (360/120) preferred_scale on 4K/150% supersampling policy"
        );
        assert_eq!(
            client_state.preferred_buffer_scale,
            Some(3),
            "expected preferred_buffer_scale = 3 on wl_compositor v6"
        );

        let serial = client_state.configured_serial.take().unwrap();
        xdg_surface.ack_configure(serial);

        // Commit a 3x buffer (300x300) mapped onto a 100x100 logical viewport.
        viewport.set_destination(100, 100);
        let _buf = attach_solid_shm_buffer(&shm, &surface, 300, 300, &qh)?;
        event_queue.roundtrip(&mut client_state)?;
        assert_eq!(server.observed_windows.load(Ordering::SeqCst), 1);

        // Maximize must configure logical dimensions (2560x1440), not physical (3840x2160) or render (7680x4320).
        xdg_toplevel.set_maximized();
        event_queue.roundtrip(&mut client_state)?;
        assert_eq!(client_state.last_toplevel_size, (2560, 1440));
    }

    server.stop()?;
    assert!(!socket_path.exists());
    Ok(())
}

#[test]
fn headless_mixed_dpi_independent_policies_and_fallback() -> anyhow::Result<()> {
    // 1. Concurrent 5K/200% + 4K/150% outputs must retain independent policies and
    //    preserve logical/physical pointer round-trip across non-zero logical origins.
    let budget = PrismBudget::default();
    let policy_5k =
        OutputRenderPolicy::resolve((5120, 2880).into(), 2.0, PrismMode::Auto, None, budget);
    let policy_4k =
        OutputRenderPolicy::resolve((3840, 2160).into(), 1.5, PrismMode::Auto, None, budget);

    assert_eq!(policy_5k.effective_strategy, ScaleStrategy::NativeInteger);
    assert_eq!(policy_5k.preferred_client_scale, 2.0);
    assert_eq!(policy_5k.estimated_target_bytes, 0);
    assert_eq!(
        policy_4k.effective_strategy,
        ScaleStrategy::IntegerSupersampling { render_scale: 3 }
    );
    assert_eq!(policy_4k.preferred_client_scale, 3.0);
    assert_eq!(policy_4k.render_target_size, (7680, 4320).into());

    let geom_5k = OutputGeometry::new(
        (5120, 2880).into(),
        (0.0, 0.0).into(),
        policy_5k.requested_scale,
        policy_5k.render_scale(),
    );
    let geom_4k = OutputGeometry::new(
        (3840, 2160).into(),
        (2560.0, 0.0).into(),
        policy_4k.requested_scale,
        policy_4k.render_scale(),
    );
    assert_eq!(geom_5k.logical_size_i32(), (2560, 1440).into());
    assert_eq!(geom_4k.logical_origin, (2560.0, 0.0).into());
    assert_eq!(geom_4k.logical_size_i32(), (2560, 1440).into());

    // Pointer inside 4K output mapped cleanly across logical origin (2560, 0) -> physical -> logical.
    let logical_pt = smithay::utils::Point::from((3000.0, 500.0));
    let physical_pt = geom_4k.logical_to_physical(logical_pt);
    let round_trip = geom_4k.physical_to_logical(physical_pt);
    assert!((round_trip.x - logical_pt.x).abs() < 1e-6);
    assert!((round_trip.y - logical_pt.y).abs() < 1e-6);

    // 2. Conservative 125% fallback in Auto mode must advertise NativeFractional
    //    (preferred_scale = 150 == 1.25 * 120, preferred_buffer_scale = 2) over real Wayland protocol.
    let fallback_config = PrismConfig {
        requested_scale: Some(1.25),
        requested_mode: PrismMode::Auto,
        ..PrismConfig::default()
    };
    let (_runtime_dir, server) =
        HeadlessServer::start("veyra-headless-fallback", (3840, 2160), fallback_config)?;
    let socket_path = server.socket_path.clone();

    {
        let stream = UnixStream::connect(&socket_path)?;
        let conn = Connection::from_socket(stream)?;
        let mut event_queue = conn.new_event_queue::<TestClientState>();
        let qh = event_queue.handle();

        let mut client_state = TestClientState::default();
        conn.display().get_registry(&qh, ());
        event_queue.roundtrip(&mut client_state)?;

        let compositor = client_state.compositor.as_ref().unwrap().clone();
        let wm_base = client_state.wm_base.as_ref().unwrap().clone();
        let fractional_mgr = client_state.fractional_scale_mgr.as_ref().unwrap().clone();

        let surface = compositor.create_surface(&qh, ());
        let _fs = fractional_mgr.get_fractional_scale(&surface, &qh, ());
        let xdg_surface = wm_base.get_xdg_surface(&surface, &qh, ());
        let _xdg_toplevel = xdg_surface.get_toplevel(&qh, ());
        surface.commit();

        event_queue.roundtrip(&mut client_state)?;
        assert_eq!(
            client_state.preferred_fractional_scale,
            Some(150),
            "expected 1.25x (150/120) preferred_scale under conservative NativeFractional fallback"
        );
        assert_eq!(
            client_state.preferred_buffer_scale,
            Some(2),
            "expected integer buffer scale fallback ceil(1.25)=2"
        );
    }

    server.stop()?;
    assert!(!socket_path.exists());
    Ok(())
}

struct ConnectedClient {
    conn: Connection,
    event_queue: wayland_client::EventQueue<TestClientState>,
    state: TestClientState,
    _buffer: wl_buffer::WlBuffer,
}

impl ConnectedClient {
    fn connect_and_map(socket_path: &PathBuf) -> anyhow::Result<Self> {
        let stream = UnixStream::connect(socket_path)?;
        let conn = Connection::from_socket(stream)?;
        let mut event_queue = conn.new_event_queue::<TestClientState>();
        let qh = event_queue.handle();

        let mut state = TestClientState::default();
        conn.display().get_registry(&qh, ());
        event_queue.roundtrip(&mut state)?;

        let compositor = state.compositor.as_ref().unwrap().clone();
        let shm = state.shm.as_ref().unwrap().clone();
        let wm_base = state.wm_base.as_ref().unwrap().clone();

        let surface = compositor.create_surface(&qh, ());
        let xdg_surface = wm_base.get_xdg_surface(&surface, &qh, ());
        let _xdg_toplevel = xdg_surface.get_toplevel(&qh, ());
        surface.commit();
        event_queue.roundtrip(&mut state)?;

        let serial = state.configured_serial.take().unwrap();
        let (w, h) = state.last_toplevel_size;
        xdg_surface.ack_configure(serial);
        let buffer = attach_solid_shm_buffer(&shm, &surface, w.max(64), h.max(64), &qh)?;
        event_queue.roundtrip(&mut state)?;

        Ok(Self {
            conn,
            event_queue,
            state,
            _buffer: buffer,
        })
    }

    fn roundtrip(&mut self) -> anyhow::Result<()> {
        self.conn.flush()?;
        self.event_queue.roundtrip(&mut self.state)?;
        Ok(())
    }
}

#[test]
fn headless_flow_scrolling_columns_and_workspaces() -> anyhow::Result<()> {
    let (_runtime_dir, server) =
        HeadlessServer::start("veyra-headless-flow", (1280, 800), PrismConfig::default())?;
    let socket_path = server.socket_path.clone();

    {
        let mut c1 = ConnectedClient::connect_and_map(&socket_path)?;
        let mut c2 = ConnectedClient::connect_and_map(&socket_path)?;
        let mut c3 = ConnectedClient::connect_and_map(&socket_path)?;

        assert_eq!(c1.state.last_toplevel_size, (1005, 776));
        assert_eq!(c2.state.last_toplevel_size, (1005, 776));
        assert_eq!(c3.state.last_toplevel_size, (1005, 776));
        assert_eq!(server.observed_windows.load(Ordering::SeqCst), 3);
        assert_eq!(server.observed_scroll_x.load(Ordering::SeqCst), 1783);

        // Cycle focused column (c3) from 80% -> Full (1256x776 on 1280x800).
        server.send(ServerCommand::CycleWidth)?;
        thread::sleep(Duration::from_millis(25));
        c3.roundtrip()?;
        assert_eq!(c3.state.last_toplevel_size, (1256, 776));

        // Focus left twice (c3 -> c2 -> c1) and confirm camera scrolls back to 0.
        server.send(ServerCommand::FocusDir(FocusDirection::Left))?;
        thread::sleep(Duration::from_millis(20));
        server.send(ServerCommand::FocusDir(FocusDirection::Left))?;
        thread::sleep(Duration::from_millis(25));
        c1.roundtrip()?;
        assert_eq!(server.observed_scroll_x.load(Ordering::SeqCst), 0);
        assert!(has_xdg_state(
            &c1.state.last_toplevel_states,
            xdg_toplevel::State::Activated
        ));

        // Toggle fullscreen on c1 -> 1280x800 Fullscreen, then restore -> 1005x776 Tiled.
        server.send(ServerCommand::ToggleFullscreenFocused)?;
        thread::sleep(Duration::from_millis(25));
        c1.roundtrip()?;
        assert_eq!(c1.state.last_toplevel_size, (1280, 800));
        assert!(has_xdg_state(
            &c1.state.last_toplevel_states,
            xdg_toplevel::State::Fullscreen
        ));

        server.send(ServerCommand::ToggleFullscreenFocused)?;
        thread::sleep(Duration::from_millis(25));
        c1.roundtrip()?;
        assert_eq!(c1.state.last_toplevel_size, (1005, 776));
        assert!(!has_xdg_state(
            &c1.state.last_toplevel_states,
            xdg_toplevel::State::Fullscreen
        ));

        // Move c1 to workspace 2 (+1) and check active vs total window counts.
        server.send(ServerCommand::MoveFocusedToWorkspaceDelta(1))?;
        thread::sleep(Duration::from_millis(25));
        c1.roundtrip()?;
        assert_eq!(server.observed_windows.load(Ordering::SeqCst), 3);
        assert_eq!(server.observed_active_windows.load(Ordering::SeqCst), 1);

        // Switch to empty workspace 3 (index 2) -> 0 active windows, 3 total preserved.
        server.send(ServerCommand::SwitchWorkspace(2))?;
        thread::sleep(Duration::from_millis(25));
        assert_eq!(server.observed_windows.load(Ordering::SeqCst), 3);
        assert_eq!(server.observed_active_windows.load(Ordering::SeqCst), 0);

        // Switch back to workspace 1 (index 0) -> 2 active windows remain (c2, c3).
        server.send(ServerCommand::SwitchWorkspace(0))?;
        thread::sleep(Duration::from_millis(25));
        c2.roundtrip()?;
        assert_eq!(server.observed_active_windows.load(Ordering::SeqCst), 2);
    }

    server.stop()?;
    assert!(!socket_path.exists());
    Ok(())
}

#[test]
fn headless_multi_output_hotplug_disconnect_and_pointer_clamp() -> anyhow::Result<()> {
    use smithay::{
        output::{Mode as OutputMode, Output, PhysicalProperties, Scale as OutputScale, Subpixel},
        utils::Transform,
    };

    let mut event_loop: EventLoop<'static, LoopData> = EventLoop::try_new()?;
    let loop_signal = event_loop.get_signal();
    let display: Display<VeyraState> = Display::new()?;

    let prism_config = PrismConfig {
        requested_scale: Some(1.5),
        requested_mode: PrismMode::Auto,
        ..PrismConfig::default()
    };
    let mut state = VeyraState::new(
        display.handle(),
        loop_signal,
        "DP-1",
        (3840, 2160).into(),
        prism_config,
        "veyra-test-multi".to_string(),
    )?;
    let dp1 = state.output.clone();

    // Map secondary 5K@200% output at (2560, 0) and confirm primary Flow viewport is preserved.
    let dp2 = Output::new(
        "DP-2".to_string(),
        PhysicalProperties {
            size: (600, 340).into(),
            subpixel: Subpixel::Unknown,
            make: "Veyra".into(),
            model: "5K".into(),
        },
    );
    let dp2_mode = OutputMode {
        size: (5120, 2880).into(),
        refresh: 60_000,
    };
    dp2.change_current_state(
        Some(dp2_mode),
        Some(Transform::Normal),
        Some(OutputScale::Integer(2)),
        Some((2560, 0).into()),
    );
    dp2.set_preferred(dp2_mode);
    let policy_5k = OutputRenderPolicy::resolve(
        (5120, 2880).into(),
        2.0,
        PrismMode::Auto,
        None,
        PrismBudget::default(),
    );
    state.register_output_policy("DP-2".into(), policy_5k);
    state.layout.map_output(&dp2, (2560, 0).into());

    assert_eq!(
        state.layout.output_geometry(&dp1),
        Some(smithay::utils::Rectangle::new(
            (0, 0).into(),
            (2560, 1440).into()
        ))
    );
    assert_eq!(
        state.output_geometry.logical_size_i32(),
        (2560, 1440).into()
    );
    assert_eq!(
        state.policy_for_output(&dp1).effective_strategy,
        ScaleStrategy::IntegerSupersampling { render_scale: 3 }
    );
    assert_eq!(
        state.policy_for_output(&dp2).effective_strategy,
        ScaleStrategy::NativeInteger
    );

    // Cycle active output DP-1 -> DP-2 -> DP-1.
    assert_eq!(state.cycle_active_output(), Some("DP-2".to_string()));
    assert_eq!(state.output.name(), "DP-2");
    assert_eq!(state.cycle_active_output(), Some("DP-1".to_string()));
    assert_eq!(state.output.name(), "DP-1");

    // Place pointer onto DP-2, then simulate hotplug disconnect and clamp recovery.
    let pointer = state.seat.get_pointer().unwrap();
    pointer.set_location((3500.0, 500.0).into());
    state.layout.unmap_output(&dp2);
    state.remove_output_policy("DP-2");
    state.clamp_pointer_to_outputs();
    let clamped = pointer.current_location();
    assert!(
        clamped.x >= 0.0 && clamped.x <= 2559.0,
        "pointer x should clamp inside DP-1 after DP-2 disconnect, got {}",
        clamped.x
    );
    assert!(clamped.y >= 0.0 && clamped.y <= 1439.0);

    let _ = event_loop.dispatch(
        Some(Duration::from_millis(1)),
        &mut LoopData { display, state },
    );
    Ok(())
}

#[test]
fn headless_flow_center_column_and_scroll_wheel_navigation() -> anyhow::Result<()> {
    let (_runtime_dir, server) = HeadlessServer::start(
        "veyra-headless-center-scroll",
        (1280, 800),
        PrismConfig::default(),
    )?;
    let socket_path = server.socket_path.clone();

    {
        let mut _c1 = ConnectedClient::connect_and_map(&socket_path)?;
        let mut _c2 = ConnectedClient::connect_and_map(&socket_path)?;
        let mut c3 = ConnectedClient::connect_and_map(&socket_path)?;
        let mut c4 = ConnectedClient::connect_and_map(&socket_path)?;

        // Focus c3 (column index 2 out of 4), then center it in viewport.
        server.send(ServerCommand::FocusDir(FocusDirection::Left))?;
        thread::sleep(Duration::from_millis(20));
        server.send(ServerCommand::CenterFocusedColumn)?;
        thread::sleep(Duration::from_millis(25));
        c3.roundtrip()?;
        c4.roundtrip()?;
        assert_eq!(server.observed_scroll_x.load(Ordering::SeqCst), 1908);

        // Pan camera via scroll command and verify clamped bounds.
        server.send(ServerCommand::ScrollBy(-200))?;
        thread::sleep(Duration::from_millis(20));
        assert_eq!(server.observed_scroll_x.load(Ordering::SeqCst), 1708);

        server.send(ServerCommand::ScrollBy(-5000))?;
        thread::sleep(Duration::from_millis(20));
        assert_eq!(server.observed_scroll_x.load(Ordering::SeqCst), 0);
    }

    server.stop()?;
    assert!(!socket_path.exists());
    Ok(())
}

#[test]
fn headless_layer_shell_global_and_ipc_roundtrip() -> anyhow::Result<()> {
    let prism_config = PrismConfig {
        requested_scale: Some(1.5),
        requested_mode: PrismMode::Auto,
        ..PrismConfig::default()
    };
    let (_runtime_dir, server) =
        HeadlessServer::start("veyra-headless-ipc", (3840, 2160), prism_config)?;
    let socket_path = server.socket_path.clone();
    let ipc_path = server.ipc_socket_path.clone();

    // 1. Verify zwlr_layer_shell_v1 is advertised in wl_registry.
    {
        let stream = UnixStream::connect(&socket_path)?;
        let conn = Connection::from_socket(stream)?;
        let mut event_queue = conn.new_event_queue::<TestClientState>();
        let qh = event_queue.handle();

        let mut client_state = TestClientState::default();
        conn.display().get_registry(&qh, ());
        event_queue.roundtrip(&mut client_state)?;
        assert!(
            client_state.globals.contains("zwlr_layer_shell_v1"),
            "zwlr_layer_shell_v1 missing from registry globals: {:?}",
            client_state.globals
        );
    }

    // 2. Verify v1 NDJSON Unix socket IPC initial state, workspace switch, Prism toggle, and error resilience.
    {
        let mut ipc_stream = UnixStream::connect(&ipc_path)?;
        ipc_stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        let mut writer = ipc_stream.try_clone()?;
        let mut reader = BufReader::new(&mut ipc_stream);

        let mut line = String::new();
        reader.read_line(&mut line)?;
        assert!(line.contains("\"version\":1"), "got: {line}");
        assert!(line.contains("\"type\":\"state\""), "got: {line}");
        assert!(line.contains("\"active_workspace\":0"), "got: {line}");
        assert!(line.contains("\"workspace_count\":10"), "got: {line}");
        assert!(
            line.contains("\"prism_strategy\":\"Supersample(3)\""),
            "got: {line}"
        );

        writer.write_all(b"{\"version\":1,\"cmd\":\"switch_workspace\",\"index\":1}\n")?;
        writer.flush()?;
        let mut seen_reply_ok = false;
        let mut seen_ws1 = false;
        for _ in 0..4 {
            line.clear();
            if reader.read_line(&mut line).is_ok() {
                if line.contains("\"type\":\"reply\"") && line.contains("\"ok\":true") {
                    seen_reply_ok = true;
                }
                if line.contains("\"active_workspace\":1") {
                    seen_ws1 = true;
                }
                if seen_reply_ok && seen_ws1 {
                    break;
                }
            }
        }
        assert!(seen_reply_ok, "missing ok:true reply for switch_workspace");
        assert!(seen_ws1, "missing pushed active_workspace:1 state update");

        // Verify workspace 5 (0-based index 4) is reachable over IPC.
        writer.write_all(b"{\"version\":1,\"cmd\":\"switch_workspace\",\"index\":4}\n")?;
        writer.flush()?;
        let mut seen_ws5_reply_ok = false;
        let mut seen_ws5 = false;
        for _ in 0..4 {
            line.clear();
            if reader.read_line(&mut line).is_ok() {
                if line.contains("\"type\":\"reply\"") && line.contains("\"ok\":true") {
                    seen_ws5_reply_ok = true;
                }
                if line.contains("\"active_workspace\":4") {
                    seen_ws5 = true;
                }
                if seen_ws5_reply_ok && seen_ws5 {
                    break;
                }
            }
        }
        assert!(
            seen_ws5_reply_ok,
            "missing ok:true reply for workspace 5 switch_workspace"
        );
        assert!(seen_ws5, "missing pushed active_workspace:4 state update");

        writer.write_all(b"{\"version\":1,\"cmd\":\"toggle_prism_ab\"}\n")?;
        writer.flush()?;
        let mut seen_native_frac = false;
        for _ in 0..4 {
            line.clear();
            if reader.read_line(&mut line).is_ok()
                && line.contains("\"prism_strategy\":\"NativeFractional\"")
            {
                seen_native_frac = true;
                break;
            }
        }
        assert!(seen_native_frac, "expected Prism strategy flip over IPC");

        writer.write_all(
            b"{\"version\":1,\"cmd\":\"set_blur\",\"enabled\":true,\"ignore_alpha\":0.55}\n",
        )?;
        writer.flush()?;
        let reply = read_ipc_reply(&mut reader)?;
        assert!(
            reply.contains("\"ok\":true"),
            "expected ok:true reply for set_blur, got: {reply}"
        );

        writer.write_all(b"{\"version\":99,\"cmd\":\"quit\"}\n")?;
        writer.flush()?;
        let reply = read_ipc_reply(&mut reader)?;
        assert!(
            reply.contains("\"ok\":false") && reply.contains("unsupported_version"),
            "expected unsupported_version reply, got: {reply}"
        );

        writer.write_all(b"{invalid_json\n")?;
        writer.flush()?;
        let reply = read_ipc_reply(&mut reader)?;
        assert!(
            reply.contains("\"ok\":false") && reply.contains("invalid_command"),
            "expected invalid_command reply, got: {reply}"
        );
    }

    server.stop()?;
    assert!(!socket_path.exists());
    assert!(!ipc_path.exists());
    Ok(())
}

#[test]
fn headless_viewport_resync_and_workspace_switch_preserve_shown_windows() -> anyhow::Result<()> {
    let (_runtime_dir, server) =
        HeadlessServer::start("veyra-headless-shown", (1280, 800), PrismConfig::default())?;
    let socket_path = server.socket_path.clone();

    {
        let mut c1 = ConnectedClient::connect_and_map(&socket_path)?;
        let mut c2 = ConnectedClient::connect_and_map(&socket_path)?;
        c1.roundtrip()?;
        c2.roundtrip()?;

        server.send(ServerCommand::SettleAnimations)?;
        thread::sleep(Duration::from_millis(25));
        assert_eq!(server.observed_windows.load(Ordering::SeqCst), 2);
        assert_eq!(server.observed_active_windows.load(Ordering::SeqCst), 2);
        assert_eq!(
            server.observed_shown_windows.load(Ordering::SeqCst),
            2,
            "both mapped windows must start as shown=true"
        );
        assert!(!server.observed_active_anims.load(Ordering::SeqCst));

        // Simulate repeated layer-surface commits (unchanged usable viewport) and focus switches.
        for _ in 0..5 {
            server.send(ServerCommand::RecomputeUsableViewport)?;
        }
        server.send(ServerCommand::FocusDir(FocusDirection::Left))?;
        server.send(ServerCommand::RecomputeUsableViewport)?;
        server.send(ServerCommand::SettleAnimations)?;
        thread::sleep(Duration::from_millis(25));
        c1.roundtrip()?;
        c2.roundtrip()?;
        assert_eq!(
            server.observed_shown_windows.load(Ordering::SeqCst),
            2,
            "layer viewport recompute and focus switch must never reset shown state"
        );
        assert_eq!(server.observed_active_windows.load(Ordering::SeqCst), 2);

        // Simulate an actual usable-viewport resize (snap_windows = true); already-shown windows
        // must remain visible (shown = true) and never replay the vertical opening animation.
        server.send(ServerCommand::SetResizedViewport(Rectangle::new(
            (0, 32).into(),
            (1280, 768).into(),
        )))?;
        thread::sleep(Duration::from_millis(25));
        c1.roundtrip()?;
        c2.roundtrip()?;
        assert_eq!(
            server.observed_shown_windows.load(Ordering::SeqCst),
            2,
            "resized viewport snap must preserve shown state for both windows"
        );
        assert!(
            !server.observed_active_anims.load(Ordering::SeqCst),
            "resized viewport snap must not replay open animation"
        );

        // Switching to another workspace and back (snap_windows = true) must preserve shown = true
        // for every existing window on workspace 0.
        server.send(ServerCommand::SwitchWorkspace(1))?;
        server.send(ServerCommand::SwitchWorkspace(0))?;
        server.send(ServerCommand::SettleAnimations)?;
        thread::sleep(Duration::from_millis(25));
        assert_eq!(server.observed_active_windows.load(Ordering::SeqCst), 2);
        assert_eq!(
            server.observed_shown_windows.load(Ordering::SeqCst),
            2,
            "workspace roundtrip must preserve shown state for both windows"
        );
    }

    server.stop()?;
    assert!(!socket_path.exists());
    Ok(())
}

#[test]
fn headless_initial_configure_waits_for_commit_with_bounds_and_decoration() -> anyhow::Result<()> {
    let (_runtime_dir, server) = HeadlessServer::start(
        "veyra-headless-initcfg",
        (1280, 800),
        PrismConfig::default(),
    )?;
    let socket_path = server.socket_path.clone();

    {
        let stream = UnixStream::connect(&socket_path)?;
        let conn = Connection::from_socket(stream)?;
        let mut event_queue = conn.new_event_queue::<TestClientState>();
        let qh = event_queue.handle();

        let mut client_state = TestClientState::default();
        conn.display().get_registry(&qh, ());
        event_queue.roundtrip(&mut client_state)?;

        let compositor = client_state.compositor.as_ref().unwrap().clone();
        let wm_base = client_state.wm_base.as_ref().unwrap().clone();
        let decoration_mgr = client_state
            .decoration_mgr
            .as_ref()
            .expect("zxdg_decoration_manager_v1 missing")
            .clone();

        let surface = compositor.create_surface(&qh, ());
        let xdg_surface = wm_base.get_xdg_surface(&surface, &qh, ());
        let xdg_toplevel = xdg_surface.get_toplevel(&qh, ());
        let decoration = decoration_mgr.get_toplevel_decoration(&xdg_toplevel, &qh, ());
        decoration.set_mode(zxdg_toplevel_decoration_v1::Mode::ClientSide);

        // Before the client's initial empty wl_surface.commit(), the compositor must NOT
        // send an early configure racing ahead of decoration/state negotiation.
        event_queue.roundtrip(&mut client_state)?;
        assert_eq!(
            client_state.configure_count, 0,
            "initial configure must wait until client commits initial surface state"
        );
        assert!(!client_state.toplevel_configured);

        // Now perform the initial empty commit; compositor must atomically deliver bounds,
        // tiled size, ServerSide decoration mode, and xdg_surface::configure.
        surface.commit();
        event_queue.roundtrip(&mut client_state)?;
        assert_eq!(client_state.configure_count, 1);
        assert!(client_state.toplevel_configured);
        assert_eq!(client_state.last_toplevel_size, (1005, 776));
        assert_eq!(client_state.last_bounds, Some((1280, 800)));
        assert_eq!(
            client_state.decoration_mode,
            Some(zxdg_toplevel_decoration_v1::Mode::ServerSide)
        );
        assert!(has_xdg_state(
            &client_state.last_toplevel_states,
            xdg_toplevel::State::TiledLeft
        ));
    }

    server.stop()?;
    assert!(!socket_path.exists());
    Ok(())
}

#[test]
fn headless_tiled_csd_stale_geometry_nudge_and_full_visual_rect() -> anyhow::Result<()> {
    let (_runtime_dir, server) = HeadlessServer::start(
        "veyra-headless-csd-nudge",
        (1280, 800),
        PrismConfig::default(),
    )?;
    let socket_path = server.socket_path.clone();

    // Client 1: Simulates Chromium committing a +20 CSD buffer (1025x796) with stale
    // untiled xdg_surface geometry (16, 10, 993, 754) despite initial tiled configure (1005, 776).
    let stream1 = UnixStream::connect(&socket_path)?;
    let conn1 = Connection::from_socket(stream1)?;
    let mut eq1 = conn1.new_event_queue::<TestClientState>();
    let qh1 = eq1.handle();
    let mut st1 = TestClientState::default();
    conn1.display().get_registry(&qh1, ());
    eq1.roundtrip(&mut st1)?;

    let comp1 = st1.compositor.as_ref().unwrap().clone();
    let shm1 = st1.shm.as_ref().unwrap().clone();
    let wm1 = st1.wm_base.as_ref().unwrap().clone();
    let surf1 = comp1.create_surface(&qh1, ());
    let xdg1 = wm1.get_xdg_surface(&surf1, &qh1, ());
    let _tl1 = xdg1.get_toplevel(&qh1, ());

    surf1.commit();
    eq1.roundtrip(&mut st1)?;
    assert_eq!(st1.configure_count, 1);
    assert_eq!(st1.last_toplevel_size, (1005, 776));
    let s1 = st1.configured_serial.take().unwrap();
    xdg1.ack_configure(s1);

    // Commit +20 CSD buffer with stale untiled geometry (16, 10, 993, 754).
    xdg1.set_window_geometry(16, 10, 993, 754);
    let _buf1 = attach_solid_shm_buffer(&shm1, &surf1, 1025, 796, &qh1)?;
    eq1.roundtrip(&mut st1)?;

    // Server must immediately send a one-shot 1px nudge configure (1004, 776).
    assert_eq!(
        st1.configure_count, 2,
        "expected one-shot CSD geometry nudge configure"
    );
    assert_eq!(st1.last_toplevel_size, (1004, 776));
    let s2 = st1.configured_serial.take().unwrap();
    xdg1.ack_configure(s2);

    // Client acks nudge pulse (1004, 776) and commits updated geometry (10, 10, 1004, 776).
    xdg1.set_window_geometry(10, 10, 1004, 776);
    let _buf2 = attach_solid_shm_buffer(&shm1, &surf1, 1024, 796, &qh1)?;
    eq1.roundtrip(&mut st1)?;

    // Server must immediately restore exact target size (1005, 776).
    assert_eq!(
        st1.configure_count, 3,
        "expected restore configure back to (1005, 776)"
    );
    assert_eq!(st1.last_toplevel_size, (1005, 776));
    let s3 = st1.configured_serial.take().unwrap();
    xdg1.ack_configure(s3);

    // Client settles at exact (1005, 776); server must send NO further configures.
    xdg1.set_window_geometry(10, 10, 1005, 776);
    let _buf3 = attach_solid_shm_buffer(&shm1, &surf1, 1025, 796, &qh1)?;
    eq1.roundtrip(&mut st1)?;
    assert_eq!(
        st1.configure_count, 3,
        "settled CSD window must not retrigger additional nudge configures"
    );

    // Client 2: Plain non-CSD quantized surface (996x768, no CSD offset) receives no extra nudge.
    let stream2 = UnixStream::connect(&socket_path)?;
    let conn2 = Connection::from_socket(stream2)?;
    let mut eq2 = conn2.new_event_queue::<TestClientState>();
    let qh2 = eq2.handle();
    let mut st2 = TestClientState::default();
    conn2.display().get_registry(&qh2, ());
    eq2.roundtrip(&mut st2)?;

    let comp2 = st2.compositor.as_ref().unwrap().clone();
    let shm2 = st2.shm.as_ref().unwrap().clone();
    let wm2 = st2.wm_base.as_ref().unwrap().clone();
    let surf2 = comp2.create_surface(&qh2, ());
    let xdg2 = wm2.get_xdg_surface(&surf2, &qh2, ());
    let _tl2 = xdg2.get_toplevel(&qh2, ());

    surf2.commit();
    eq2.roundtrip(&mut st2)?;
    assert_eq!(st2.configure_count, 1);
    assert_eq!(st2.last_toplevel_size, (1005, 776));
    let c2_serial = st2.configured_serial.take().unwrap();
    xdg2.ack_configure(c2_serial);

    let _buf_plain = attach_solid_shm_buffer(&shm2, &surf2, 996, 768, &qh2)?;
    eq2.roundtrip(&mut st2)?;
    assert_eq!(
        st2.configure_count, 1,
        "plain quantized window without CSD margins must NOT trigger a CSD nudge"
    );

    drop(conn2);
    drop(conn1);
    server.stop()?;
    assert!(!socket_path.exists());
    Ok(())
}

#[test]
fn headless_ipc_keyboard_layout_cursor_pos_and_window_geometry() -> anyhow::Result<()> {
    let (_runtime_dir, server) = HeadlessServer::start(
        "veyra-headless-ipc-kb-cursor",
        (1280, 800),
        PrismConfig::default(),
    )?;
    let socket_path = server.socket_path.clone();
    let ipc_path = server.ipc_socket_path.clone();

    let stream = UnixStream::connect(&socket_path)?;
    let conn = Connection::from_socket(stream)?;
    let mut eq = conn.new_event_queue::<TestClientState>();
    let qh = eq.handle();
    let mut st = TestClientState::default();
    conn.display().get_registry(&qh, ());
    eq.roundtrip(&mut st)?;

    let comp = st.compositor.as_ref().unwrap().clone();
    let shm = st.shm.as_ref().unwrap().clone();
    let wm = st.wm_base.as_ref().unwrap().clone();
    let surf = comp.create_surface(&qh, ());
    let xdg = wm.get_xdg_surface(&surf, &qh, ());
    let _tl = xdg.get_toplevel(&qh, ());

    surf.commit();
    eq.roundtrip(&mut st)?;
    let serial = st.configured_serial.take().unwrap();
    xdg.ack_configure(serial);
    let _buf = attach_solid_shm_buffer(&shm, &surf, 622, 776, &qh)?;
    eq.roundtrip(&mut st)?;

    {
        let mut ipc_stream = UnixStream::connect(&ipc_path)?;
        ipc_stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        let mut writer = ipc_stream.try_clone()?;
        let mut reader = BufReader::new(&mut ipc_stream);

        // Drain initial state snapshot pushed on connect.
        let mut line = String::new();
        reader.read_line(&mut line)?;

        // Request fresh state snapshot and inspect keyboard + window geometry fields.
        writer.write_all(b"{\"version\":1,\"cmd\":\"get_state\"}\n")?;
        writer.flush()?;
        line.clear();
        reader.read_line(&mut line)?;
        assert!(
            line.contains("\"keyboard\":{\"layouts\":[\"")
                && line.contains("\"active_layout\":0")
                && line.contains("\"caps_lock\":false,\"num_lock\":false}"),
            "expected keyboard state in snapshot, got: {line}"
        );
        assert!(
            line.contains("\"windows\":[{")
                && line.contains("\"x\":")
                && line.contains("\"y\":")
                && line.contains("\"w\":1005")
                && line.contains("\"h\":776"),
            "expected window geometry in snapshot, got: {line}"
        );
        // Consume reply for get_state.
        line.clear();
        reader.read_line(&mut line)?;
        assert!(line.contains("\"ok\":true"), "got: {line}");

        // Query on-demand cursor position.
        writer.write_all(b"{\"version\":1,\"cmd\":\"get_cursor_pos\"}\n")?;
        writer.flush()?;
        line.clear();
        reader.read_line(&mut line)?;
        assert!(
            line.contains("\"type\":\"reply\"")
                && line.contains("\"ok\":true")
                && line.contains("\"x\":")
                && line.contains("\"y\":"),
            "expected get_cursor_pos reply with x/y, got: {line}"
        );

        // Switch keyboard layout: index 0 succeeds, out-of-range index returns invalid_layout.
        writer.write_all(b"{\"version\":1,\"cmd\":\"switch_kb_layout\",\"index\":0}\n")?;
        writer.flush()?;
        line.clear();
        reader.read_line(&mut line)?;
        assert!(line.contains("\"ok\":true"), "got: {line}");

        writer.write_all(b"{\"version\":1,\"cmd\":\"switch_kb_layout\",\"index\":99}\n")?;
        writer.flush()?;
        line.clear();
        reader.read_line(&mut line)?;
        assert!(
            line.contains("\"ok\":false") && line.contains("invalid_layout"),
            "expected invalid_layout reply, got: {line}"
        );
    }

    drop(conn);
    server.stop()?;
    assert!(!socket_path.exists());
    assert!(!ipc_path.exists());
    Ok(())
}

fn ipc_get_state_line(ipc_path: &std::path::Path) -> anyhow::Result<String> {
    let mut stream = UnixStream::connect(ipc_path)?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut reader = BufReader::new(&mut stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    Ok(line)
}

#[test]
fn headless_session_lock_lifecycle_and_fail_closed_crash_recovery() -> anyhow::Result<()> {
    let (_runtime_dir, server) =
        HeadlessServer::start("veyra-headless-lock", (1280, 800), PrismConfig::default())?;
    let socket_path = server.socket_path.clone();
    let ipc_path = server.ipc_socket_path.clone();

    // 1. Connect and map an ordinary Flow client.
    let app_conn = Connection::from_socket(UnixStream::connect(&socket_path)?)?;
    let mut app_eq = app_conn.new_event_queue::<TestClientState>();
    let app_qh = app_eq.handle();
    let mut app_st = TestClientState::default();
    app_conn.display().get_registry(&app_qh, ());
    app_eq.roundtrip(&mut app_st)?;

    assert!(
        app_st.globals.contains("ext_session_lock_manager_v1"),
        "ext_session_lock_manager_v1 missing from registry: {:?}",
        app_st.globals
    );

    let app_comp = app_st.compositor.as_ref().unwrap().clone();
    let app_shm = app_st.shm.as_ref().unwrap().clone();
    let app_wm = app_st.wm_base.as_ref().unwrap().clone();
    let app_surf = app_comp.create_surface(&app_qh, ());
    let app_xdg = app_wm.get_xdg_surface(&app_surf, &app_qh, ());
    let _app_tl = app_xdg.get_toplevel(&app_qh, ());
    app_surf.commit();
    app_eq.roundtrip(&mut app_st)?;
    let app_serial = app_st.configured_serial.take().unwrap();
    app_xdg.ack_configure(app_serial);
    let _app_buf = attach_solid_shm_buffer(&app_shm, &app_surf, 622, 776, &app_qh)?;
    app_eq.roundtrip(&mut app_st)?;
    thread::sleep(Duration::from_millis(20));

    assert_eq!(server.observed_windows.load(Ordering::SeqCst), 1);
    assert!(
        server
            .observed_keyboard_focus_is_toplevel
            .load(Ordering::SeqCst),
        "ordinary Flow window should hold keyboard focus before lock"
    );

    // 2..4. Lock Client A locks, blocks Client B, maps surface, then crashes on scope exit.
    {
        let lock_a_conn = Connection::from_socket(UnixStream::connect(&socket_path)?)?;
        let mut lock_a_eq = lock_a_conn.new_event_queue::<TestClientState>();
        let lock_a_qh = lock_a_eq.handle();
        let mut lock_a_st = TestClientState::default();
        lock_a_conn.display().get_registry(&lock_a_qh, ());
        lock_a_eq.roundtrip(&mut lock_a_st)?;

        let lock_mgr_a = lock_a_st.session_lock_mgr.as_ref().unwrap().clone();
        let lock_a = lock_mgr_a.lock(&lock_a_qh, ());
        lock_a_eq.roundtrip(&mut lock_a_st)?;
        assert!(
            lock_a_st.lock_acquired,
            "Lock Client A should receive locked"
        );
        assert!(!lock_a_st.lock_finished);
        thread::sleep(Duration::from_millis(20));
        assert!(server.observed_session_locked.load(Ordering::SeqCst));
        assert!(
            !server
                .observed_keyboard_focus_is_toplevel
                .load(Ordering::SeqCst),
            "Flow window must lose keyboard focus immediately when locked"
        );

        // Verify IPC reports locked=true, rejects workspace switch, and allows keyboard layout switch.
        {
            let mut ipc_stream = UnixStream::connect(&ipc_path)?;
            ipc_stream.set_read_timeout(Some(Duration::from_secs(2)))?;
            let mut writer = ipc_stream.try_clone()?;
            let mut reader = BufReader::new(&mut ipc_stream);
            let mut line = String::new();
            reader.read_line(&mut line)?;
            assert!(line.contains("\"locked\":true"), "got: {line}");

            writer.write_all(b"{\"version\":1,\"cmd\":\"switch_workspace\",\"index\":1}\n")?;
            writer.flush()?;
            line.clear();
            reader.read_line(&mut line)?;
            assert!(
                line.contains("\"ok\":false") && line.contains("session_locked"),
                "locked compositor must reject switch_workspace, got: {line}"
            );

            writer.write_all(b"{\"version\":1,\"cmd\":\"switch_kb_layout\",\"index\":0}\n")?;
            writer.flush()?;
            line.clear();
            reader.read_line(&mut line)?;
            assert!(
                line.contains("\"ok\":true"),
                "switch_kb_layout should stay allowed while locked, got: {line}"
            );
        }

        // 3. Concurrent Lock Client B must be rejected with ext_session_lock_v1::finished.
        {
            let lock_b_conn = Connection::from_socket(UnixStream::connect(&socket_path)?)?;
            let mut lock_b_eq = lock_b_conn.new_event_queue::<TestClientState>();
            let lock_b_qh = lock_b_eq.handle();
            let mut lock_b_st = TestClientState::default();
            lock_b_conn.display().get_registry(&lock_b_qh, ());
            lock_b_eq.roundtrip(&mut lock_b_st)?;
            let lock_mgr_b = lock_b_st.session_lock_mgr.as_ref().unwrap().clone();
            let _lock_b = lock_mgr_b.lock(&lock_b_qh, ());
            lock_b_eq.roundtrip(&mut lock_b_st)?;
            assert!(!lock_b_st.lock_acquired);
            assert!(
                lock_b_st.lock_finished,
                "concurrent lock client must receive finished"
            );
        }

        // 4. Lock Client A creates lock surface, receives configure(1280, 800), and commits matching buffer.
        let lock_a_surf = lock_a_st
            .compositor
            .as_ref()
            .unwrap()
            .create_surface(&lock_a_qh, ());
        let lock_a_out = lock_a_st.output.as_ref().unwrap().clone();
        let lock_a_ls = lock_a.get_lock_surface(&lock_a_surf, &lock_a_out, &lock_a_qh, ());
        lock_a_eq.roundtrip(&mut lock_a_st)?;
        assert_eq!(lock_a_st.lock_surface_configured_size, Some((1280, 800)));
        let lock_a_serial = lock_a_st.lock_surface_configured_serial.take().unwrap();
        lock_a_ls.ack_configure(lock_a_serial);
        let _lock_a_buf = attach_solid_shm_buffer(
            lock_a_st.shm.as_ref().unwrap(),
            &lock_a_surf,
            1280,
            800,
            &lock_a_qh,
        )?;
        lock_a_eq.roundtrip(&mut lock_a_st)?;
        thread::sleep(Duration::from_millis(20));
        assert_eq!(server.observed_lock_surfaces.load(Ordering::SeqCst), 1);
    }

    // 5. All proxies and connection for Lock Client A dropped without unlock_and_destroy: MUST remain fail-closed!
    thread::sleep(Duration::from_millis(30));

    let locked_snap = ipc_get_state_line(&ipc_path)?;
    assert!(
        locked_snap.contains("\"locked\":true"),
        "crashed lock client must leave session locked (fail-closed), got: {locked_snap}"
    );
    assert!(server.observed_session_locked.load(Ordering::SeqCst));
    assert_eq!(server.observed_lock_surfaces.load(Ordering::SeqCst), 0);
    assert!(
        !server
            .observed_keyboard_focus_is_toplevel
            .load(Ordering::SeqCst),
        "crashed lock client must NEVER restore focus to ordinary Flow window"
    );

    // 6. Replacement Lock Client C connects, locks, maps a lock surface, then unlocks cleanly.
    {
        let lock_c_conn = Connection::from_socket(UnixStream::connect(&socket_path)?)?;
        let mut lock_c_eq = lock_c_conn.new_event_queue::<TestClientState>();
        let lock_c_qh = lock_c_eq.handle();
        let mut lock_c_st = TestClientState::default();
        lock_c_conn.display().get_registry(&lock_c_qh, ());
        lock_c_eq.roundtrip(&mut lock_c_st)?;

        let lock_mgr_c = lock_c_st.session_lock_mgr.as_ref().unwrap().clone();
        let lock_c = lock_mgr_c.lock(&lock_c_qh, ());
        lock_c_eq.roundtrip(&mut lock_c_st)?;
        assert!(
            lock_c_st.lock_acquired,
            "replacement lock client should acquire lock after previous client crashed"
        );

        let lock_c_surf = lock_c_st
            .compositor
            .as_ref()
            .unwrap()
            .create_surface(&lock_c_qh, ());
        let lock_c_out = lock_c_st.output.as_ref().unwrap().clone();
        let lock_c_ls = lock_c.get_lock_surface(&lock_c_surf, &lock_c_out, &lock_c_qh, ());
        lock_c_eq.roundtrip(&mut lock_c_st)?;
        assert_eq!(lock_c_st.lock_surface_configured_size, Some((1280, 800)));
        let lock_c_serial = lock_c_st.lock_surface_configured_serial.take().unwrap();
        lock_c_ls.ack_configure(lock_c_serial);
        let _lock_c_buf = attach_solid_shm_buffer(
            lock_c_st.shm.as_ref().unwrap(),
            &lock_c_surf,
            1280,
            800,
            &lock_c_qh,
        )?;
        lock_c_eq.roundtrip(&mut lock_c_st)?;

        lock_c.unlock_and_destroy();
        lock_c_eq.roundtrip(&mut lock_c_st)?;
    }

    thread::sleep(Duration::from_millis(25));
    let unlocked_snap = ipc_get_state_line(&ipc_path)?;
    assert!(
        unlocked_snap.contains("\"locked\":false"),
        "clean unlock_and_destroy must clear locked state, got: {unlocked_snap}"
    );
    assert!(!server.observed_session_locked.load(Ordering::SeqCst));
    assert_eq!(server.observed_lock_surfaces.load(Ordering::SeqCst), 0);

    // Ordinary Flow client survived entire lock/crash/recovery cycle and regains keyboard focus.
    app_eq.roundtrip(&mut app_st)?;
    assert_eq!(server.observed_windows.load(Ordering::SeqCst), 1);
    assert!(
        server
            .observed_keyboard_focus_is_toplevel
            .load(Ordering::SeqCst),
        "ordinary Flow window must regain keyboard focus after unlock"
    );

    drop(app_conn);
    server.stop()?;
    assert!(!socket_path.exists());
    assert!(!ipc_path.exists());
    Ok(())
}

#[test]
fn headless_shell_crash_and_restart_preserves_clients_and_reclaims_viewport() -> anyhow::Result<()>
{
    let (_runtime_dir, server) = HeadlessServer::start(
        "veyra-headless-shell-restart",
        (1280, 800),
        PrismConfig::default(),
    )?;
    let socket_path = server.socket_path.clone();
    let ipc_path = server.ipc_socket_path.clone();

    // 1. Ordinary Flow application client maps a window.
    let app_conn = Connection::from_socket(UnixStream::connect(&socket_path)?)?;
    let mut app_eq = app_conn.new_event_queue::<TestClientState>();
    let app_qh = app_eq.handle();
    let mut app_st = TestClientState::default();
    app_conn.display().get_registry(&app_qh, ());
    app_eq.roundtrip(&mut app_st)?;

    let app_comp = app_st.compositor.as_ref().unwrap().clone();
    let app_shm = app_st.shm.as_ref().unwrap().clone();
    let app_wm = app_st.wm_base.as_ref().unwrap().clone();
    let app_surf = app_comp.create_surface(&app_qh, ());
    let app_xdg = app_wm.get_xdg_surface(&app_surf, &app_qh, ());
    let _app_tl = app_xdg.get_toplevel(&app_qh, ());
    app_surf.commit();
    app_eq.roundtrip(&mut app_st)?;
    let app_serial = app_st.configured_serial.take().unwrap();
    app_xdg.ack_configure(app_serial);
    let _app_buf = attach_solid_shm_buffer(&app_shm, &app_surf, 622, 776, &app_qh)?;
    app_eq.roundtrip(&mut app_st)?;
    thread::sleep(Duration::from_millis(20));

    assert_eq!(server.observed_windows.load(Ordering::SeqCst), 1);
    assert_eq!(server.observed_viewport_w.load(Ordering::SeqCst), 1280);
    assert_eq!(server.observed_viewport_h.load(Ordering::SeqCst), 800);
    assert!(
        server
            .observed_keyboard_focus_is_toplevel
            .load(Ordering::SeqCst)
    );

    // 2. Shell Client 1 binds zwlr_layer_shell_v1 with exclusive left bar + Exclusive keyboard focus + IPC.
    {
        let shell1_conn = Connection::from_socket(UnixStream::connect(&socket_path)?)?;
        let mut shell1_eq = shell1_conn.new_event_queue::<TestClientState>();
        let shell1_qh = shell1_eq.handle();
        let mut shell1_st = TestClientState::default();
        shell1_conn.display().get_registry(&shell1_qh, ());
        shell1_eq.roundtrip(&mut shell1_st)?;

        let shell1_comp = shell1_st.compositor.as_ref().unwrap().clone();
        let shell1_shm = shell1_st.shm.as_ref().unwrap().clone();
        let shell1_layer_mgr = shell1_st.layer_shell.as_ref().unwrap().clone();
        let bar_surf = shell1_comp.create_surface(&shell1_qh, ());
        let bar_layer = shell1_layer_mgr.get_layer_surface(
            &bar_surf,
            shell1_st.output.as_ref(),
            zwlr_layer_shell_v1::Layer::Top,
            "veyra-bar".to_string(),
            &shell1_qh,
            (),
        );
        bar_layer.set_anchor(
            zwlr_layer_surface_v1::Anchor::Left
                | zwlr_layer_surface_v1::Anchor::Top
                | zwlr_layer_surface_v1::Anchor::Bottom,
        );
        bar_layer.set_size(48, 0);
        bar_layer.set_exclusive_zone(48);
        bar_layer
            .set_keyboard_interactivity(zwlr_layer_surface_v1::KeyboardInteractivity::Exclusive);
        bar_surf.commit();
        shell1_eq.roundtrip(&mut shell1_st)?;

        let serial = shell1_st.layer_configured_serial.take().unwrap();
        let (cfg_w, cfg_h) = shell1_st.layer_configured_size.unwrap();
        assert_eq!((cfg_w, cfg_h), (48, 800));
        bar_layer.ack_configure(serial);
        let _bar_buf = attach_solid_shm_buffer(
            &shell1_shm,
            &bar_surf,
            cfg_w as i32,
            cfg_h as i32,
            &shell1_qh,
        )?;
        shell1_eq.roundtrip(&mut shell1_st)?;
        thread::sleep(Duration::from_millis(20));

        assert_eq!(server.observed_viewport_w.load(Ordering::SeqCst), 1232);
        assert!(
            !server
                .observed_keyboard_focus_is_toplevel
                .load(Ordering::SeqCst),
            "Exclusive layer surface should take keyboard focus from Flow window"
        );

        let shell1_snap = ipc_get_state_line(&ipc_path)?;
        assert!(shell1_snap.contains("\"windows\":[{"));
        // Drop shell1_conn & bar_layer abruptly to simulate shell crash.
    }

    // 3. Verify compositor reclaims exclusive zone, restores focus to Flow client, and preserves app_conn.
    thread::sleep(Duration::from_millis(30));
    app_eq.roundtrip(&mut app_st)?;
    assert_eq!(
        server.observed_windows.load(Ordering::SeqCst),
        1,
        "ordinary Flow window must survive shell crash"
    );
    assert_eq!(
        server.observed_viewport_w.load(Ordering::SeqCst),
        1280,
        "exclusive zone must be reclaimed when shell dies"
    );
    assert!(
        server
            .observed_keyboard_focus_is_toplevel
            .load(Ordering::SeqCst),
        "keyboard focus must automatically restore to Flow window after shell crash"
    );

    // 4. Restarted Shell Client 2 connects to Wayland + IPC and restores bar + workspace IPC.
    {
        let shell2_conn = Connection::from_socket(UnixStream::connect(&socket_path)?)?;
        let mut shell2_eq = shell2_conn.new_event_queue::<TestClientState>();
        let shell2_qh = shell2_eq.handle();
        let mut shell2_st = TestClientState::default();
        shell2_conn.display().get_registry(&shell2_qh, ());
        shell2_eq.roundtrip(&mut shell2_st)?;

        let shell2_comp = shell2_st.compositor.as_ref().unwrap().clone();
        let shell2_shm = shell2_st.shm.as_ref().unwrap().clone();
        let shell2_layer_mgr = shell2_st.layer_shell.as_ref().unwrap().clone();
        let bar2_surf = shell2_comp.create_surface(&shell2_qh, ());
        let bar2_layer = shell2_layer_mgr.get_layer_surface(
            &bar2_surf,
            shell2_st.output.as_ref(),
            zwlr_layer_shell_v1::Layer::Top,
            "veyra-bar".to_string(),
            &shell2_qh,
            (),
        );
        bar2_layer.set_anchor(
            zwlr_layer_surface_v1::Anchor::Left
                | zwlr_layer_surface_v1::Anchor::Top
                | zwlr_layer_surface_v1::Anchor::Bottom,
        );
        bar2_layer.set_size(48, 0);
        bar2_layer.set_exclusive_zone(48);
        bar2_surf.commit();
        shell2_eq.roundtrip(&mut shell2_st)?;
        let serial2 = shell2_st.layer_configured_serial.take().unwrap();
        let (cfg2_w, cfg2_h) = shell2_st.layer_configured_size.unwrap();
        bar2_layer.ack_configure(serial2);
        let _bar2_buf = attach_solid_shm_buffer(
            &shell2_shm,
            &bar2_surf,
            cfg2_w as i32,
            cfg2_h as i32,
            &shell2_qh,
        )?;
        shell2_eq.roundtrip(&mut shell2_st)?;
        thread::sleep(Duration::from_millis(20));

        assert_eq!(server.observed_viewport_w.load(Ordering::SeqCst), 1232);

        let mut ipc_stream = UnixStream::connect(&ipc_path)?;
        ipc_stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        let mut writer = ipc_stream.try_clone()?;
        let mut reader = BufReader::new(&mut ipc_stream);
        let mut line = String::new();
        reader.read_line(&mut line)?;
        assert!(
            line.contains("\"windows\":[{")
                && line.contains("\"x\":60")
                && line.contains("\"w\":966"),
            "restarted shell IPC snapshot must still expose surviving Flow window fitted to bar exclusive zone, got: {line}"
        );

        writer.write_all(b"{\"version\":1,\"cmd\":\"switch_workspace\",\"index\":2}\n")?;
        writer.flush()?;
        line.clear();
        reader.read_line(&mut line)?;
        assert!(line.contains("\"ok\":true"), "got: {line}");
    }

    app_eq.roundtrip(&mut app_st)?;
    drop(app_conn);
    server.stop()?;
    assert!(!socket_path.exists());
    assert!(!ipc_path.exists());
    Ok(())
}

#[test]
fn headless_ime_text_input_and_input_method_roundtrip_with_lock_suppression() -> anyhow::Result<()>
{
    let (_runtime_dir, server) =
        HeadlessServer::start("veyra-headless-ime", (1280, 800), PrismConfig::default())?;
    let socket_path = server.socket_path.clone();

    // Client A (application) maps a toplevel window and binds zwp_text_input_manager_v3.
    let app_conn = Connection::from_socket(UnixStream::connect(&socket_path)?)?;
    let mut app_eq = app_conn.new_event_queue::<TestClientState>();
    let app_qh = app_eq.handle();
    let mut app_st = TestClientState::default();
    app_conn.display().get_registry(&app_qh, ());
    app_eq.roundtrip(&mut app_st)?;

    let app_comp = app_st.compositor.as_ref().unwrap().clone();
    let app_shm = app_st.shm.as_ref().unwrap().clone();
    let app_wm = app_st.wm_base.as_ref().unwrap().clone();
    let app_seat = app_st.seat.as_ref().expect("wl_seat missing").clone();
    let ti_mgr = app_st
        .text_input_mgr
        .as_ref()
        .expect("zwp_text_input_manager_v3 missing")
        .clone();

    // Bind text-input before mapping the focused toplevel so initial focus triggers enter.
    let ti = ti_mgr.get_text_input(&app_seat, &app_qh, ());

    // Client B (simulated fcitx5) binds input-method-v2 and virtual-keyboard-v1 and opens an IME popup.
    let ime_conn = Connection::from_socket(UnixStream::connect(&socket_path)?)?;
    let mut ime_eq = ime_conn.new_event_queue::<TestClientState>();
    let ime_qh = ime_eq.handle();
    let mut ime_st = TestClientState::default();
    ime_conn.display().get_registry(&ime_qh, ());
    ime_eq.roundtrip(&mut ime_st)?;

    let ime_comp = ime_st.compositor.as_ref().unwrap().clone();
    let ime_shm = ime_st.shm.as_ref().unwrap().clone();
    let ime_seat = ime_st.seat.as_ref().expect("wl_seat missing").clone();
    let im_mgr = ime_st
        .input_method_mgr
        .as_ref()
        .expect("zwp_input_method_manager_v2 missing")
        .clone();
    let vk_mgr = ime_st
        .virtual_kb_mgr
        .as_ref()
        .expect("zwp_virtual_keyboard_manager_v1 missing")
        .clone();

    let im = im_mgr.get_input_method(&ime_seat, &ime_qh, ());
    let _ime_pointer = ime_seat.get_pointer(&ime_qh, ());
    let _vk = vk_mgr.create_virtual_keyboard(&ime_seat, &ime_qh, ());
    let popup_surf = ime_comp.create_surface(&ime_qh, ());
    let _im_popup = im.get_input_popup_surface(&popup_surf, &ime_qh, ());
    let _popup_buf = attach_solid_shm_buffer(&ime_shm, &popup_surf, 180, 48, &ime_qh)?;
    ime_eq.roundtrip(&mut ime_st)?;

    // Now map the application window so it gains keyboard + text-input focus.
    let app_surf = app_comp.create_surface(&app_qh, ());
    let app_xdg = app_wm.get_xdg_surface(&app_surf, &app_qh, ());
    let _app_tl = app_xdg.get_toplevel(&app_qh, ());
    app_surf.commit();
    app_eq.roundtrip(&mut app_st)?;

    let cfg_serial = app_st.configured_serial.take().unwrap();
    app_xdg.ack_configure(cfg_serial);
    let _app_buf = attach_solid_shm_buffer(&app_shm, &app_surf, 622, 776, &app_qh)?;
    app_eq.roundtrip(&mut app_st)?;
    thread::sleep(Duration::from_millis(25));
    app_eq.roundtrip(&mut app_st)?;

    assert!(
        app_st.text_input_entered,
        "focused app should receive zwp_text_input_v3::enter"
    );

    // Enable text-input and send a cursor rectangle from Client A.
    ti.enable();
    ti.set_cursor_rectangle(40, 60, 2, 20);
    ti.commit();
    app_eq.roundtrip(&mut app_st)?;
    thread::sleep(Duration::from_millis(25));
    ime_eq.roundtrip(&mut ime_st)?;

    assert!(
        ime_st.im_activated,
        "fcitx5 client should receive zwp_input_method_v2::activate"
    );
    assert!(ime_st.im_done_count >= 1);
    assert_eq!(ime_st.im_popup_cursor_rect, Some((40, 60, 2, 20)));
    assert_eq!(
        server.observed_ime_popups.load(Ordering::SeqCst),
        1,
        "compositor layout should track the alive IME popup surface"
    );

    // Moving and clicking over the IME popup must deliver pointer events to fcitx5
    // without stealing keyboard focus from the focused application window.
    let (reply_tx, reply_rx) = mpsc::channel();
    server.send(ServerCommand::ClickActiveImePopup {
        dx: 60.0,
        dy: 20.0,
        button: 0x110,
        reply: reply_tx,
    })?;
    let (hit_inside, missed_outside) = reply_rx.recv_timeout(Duration::from_secs(2))?;
    assert!(
        hit_inside,
        "ime_popup_surface_under should hit committed IME popup interior"
    );
    assert!(
        missed_outside,
        "ime_popup_surface_under should return None outside popup bounds"
    );
    thread::sleep(Duration::from_millis(25));
    ime_eq.roundtrip(&mut ime_st)?;
    assert!(
        ime_st.pointer_entered,
        "IME client should receive wl_pointer::enter over its popup surface"
    );
    assert_eq!(
        ime_st.pointer_buttons_pressed,
        vec![0x110],
        "IME client should receive left-click on its popup surface"
    );
    assert!(
        server
            .observed_keyboard_focus_is_toplevel
            .load(Ordering::SeqCst),
        "clicking an IME candidate popup must not steal keyboard focus from the app"
    );

    // Simulated fcitx5 commits UTF-8 Chinese text back to the focused app.
    im.commit_string("你好".to_string());
    im.commit(ime_st.im_done_serial);
    ime_eq.roundtrip(&mut ime_st)?;
    thread::sleep(Duration::from_millis(25));
    app_eq.roundtrip(&mut app_st)?;

    assert_eq!(
        app_st.text_input_committed_strings,
        vec!["你好".to_string()]
    );
    assert!(app_st.text_input_done_count >= 1);

    // Acquiring ext-session-lock-v1 must suppress desktop IME popups fail-closed.
    let lock_conn = Connection::from_socket(UnixStream::connect(&socket_path)?)?;
    let mut lock_eq = lock_conn.new_event_queue::<TestClientState>();
    let lock_qh = lock_eq.handle();
    let mut lock_st = TestClientState::default();
    lock_conn.display().get_registry(&lock_qh, ());
    lock_eq.roundtrip(&mut lock_st)?;

    let lock_mgr = lock_st.session_lock_mgr.as_ref().unwrap().clone();
    let lock_obj = lock_mgr.lock(&lock_qh, ());
    lock_eq.roundtrip(&mut lock_st)?;
    thread::sleep(Duration::from_millis(20));

    assert!(lock_st.lock_acquired);
    assert!(server.observed_session_locked.load(Ordering::SeqCst));
    assert_eq!(
        server.observed_ime_popups.load(Ordering::SeqCst),
        0,
        "IME popups must be cleared when session lock activates"
    );

    lock_obj.unlock_and_destroy();
    lock_eq.roundtrip(&mut lock_st)?;
    drop(lock_conn);
    drop(ime_conn);
    drop(app_conn);
    server.stop()?;
    Ok(())
}

#[test]
fn headless_ipc_dynamic_output_xkb_flow_config() -> anyhow::Result<()> {
    let (_runtime_dir, server) = HeadlessServer::start(
        "veyra-headless-dynipc",
        (3840, 2160),
        PrismConfig::default(),
    )?;
    let ipc_path = server.ipc_socket_path.clone();

    let mut ipc_stream = UnixStream::connect(&ipc_path)?;
    ipc_stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut writer = ipc_stream.try_clone()?;
    let mut reader = BufReader::new(&mut ipc_stream);
    let mut line = String::new();
    // Read initial state push.
    reader.read_line(&mut line)?;
    assert!(line.contains("\"outputs\":[{"));
    assert!(line.contains("\"flow\":{"));
    assert!(line.contains("\"input\":{"));

    let mut send_and_read = |cmd_json: &str| -> anyhow::Result<(String, String)> {
        writer.write_all(cmd_json.as_bytes())?;
        writer.write_all(b"\n")?;
        writer.flush()?;

        let reply = read_ipc_reply(&mut reader)?;

        writer.write_all(b"{\"version\":1,\"cmd\":\"get_state\"}\n")?;
        writer.flush()?;
        let mut snap = String::new();
        let mut get_reply = String::new();
        for _ in 0..16 {
            let mut next_line = String::new();
            let n = reader.read_line(&mut next_line)?;
            if n == 0 {
                anyhow::bail!("IPC stream closed before get_state reply");
            }
            if next_line.contains("\"type\":\"state\"") {
                snap = next_line;
            } else if next_line.contains("\"type\":\"reply\"") {
                get_reply = next_line;
                break;
            }
        }
        assert!(get_reply.contains("\"ok\":true"), "get_reply={get_reply}");
        assert!(!snap.is_empty(), "missing state snapshot line");
        Ok((reply, snap))
    };

    // 1. 4K@1.5x Auto -> Supersample(3), no fallback.
    let (reply, snap) = send_and_read(
        r#"{"version":1,"cmd":"set_output_policy","scale":1.5,"prism_mode":"auto"}"#,
    )?;
    assert!(reply.contains("\"ok\":true"), "reply={reply}");
    assert!(
        snap.contains("\"effective_strategy\":\"Supersample(3)\"")
            && snap.contains("\"fallback_reason\":null"),
        "snap={snap}"
    );

    // 2. 4K@1.25x Auto -> NativeFractional conservative fallback with non-null fallback_reason.
    let (reply, snap) = send_and_read(
        r#"{"version":1,"cmd":"set_output_policy","scale":1.25,"prism_mode":"auto"}"#,
    )?;
    assert!(reply.contains("\"ok\":true"), "reply={reply}");
    assert!(
        snap.contains("\"effective_strategy\":\"NativeFractional\"")
            && !snap.contains("\"fallback_reason\":null"),
        "snap={snap}"
    );

    // 3. 2.0x Auto -> NativeInteger (ADR-011 zero offscreen bytes).
    let (reply, snap) = send_and_read(
        r#"{"version":1,"cmd":"set_output_policy","scale":2.0,"prism_mode":"auto"}"#,
    )?;
    assert!(reply.contains("\"ok\":true"), "reply={reply}");
    assert!(
        snap.contains("\"effective_strategy\":\"NativeInteger\"")
            && snap.contains("\"estimated_target_bytes\":0"),
        "snap={snap}"
    );

    // 4. Dynamic XKB keymap update.
    let (reply, snap) = send_and_read(
        r#"{"version":1,"cmd":"set_xkb_config","layout":"us,de","variant":"","model":"pc105","repeat_delay":300,"repeat_rate":30}"#,
    )?;
    assert!(reply.contains("\"ok\":true"), "reply={reply}");
    assert!(
        snap.contains("German") || snap.contains("\"layouts\":[\"English (US)\",\""),
        "snap={snap}"
    );

    // 5. Dynamic Flow spacing + corner radius + natural scroll.
    let (reply, snap) = send_and_read(
        r#"{"version":1,"cmd":"set_flow_config","outer_gap":16,"column_gap":20,"row_gap":14,"corner_radius":18.0}"#,
    )?;
    assert!(reply.contains("\"ok\":true"), "reply={reply}");
    assert!(
        snap.contains("\"outer_gap\":16")
            && snap.contains("\"column_gap\":20")
            && snap.contains("\"row_gap\":14")
            && snap.contains("\"corner_radius\":18.00"),
        "snap={snap}"
    );

    let (reply, snap) = send_and_read(
        r#"{"version":1,"cmd":"set_input_config","natural_scroll":true,"pointer_accel":0.25}"#,
    )?;
    assert!(reply.contains("\"ok\":true"), "reply={reply}");
    assert!(
        snap.contains("\"natural_scroll\":true") && snap.contains("\"pointer_accel\":0.250"),
        "snap={snap}"
    );

    // 6. Invalid bounds must be cleanly rejected with ok:false.
    let (reply, _) = send_and_read(r#"{"version":1,"cmd":"set_output_policy","scale":99.0}"#)?;
    assert!(
        reply.contains("\"ok\":false") && reply.contains("invalid_scale"),
        "reply={reply}"
    );
    let (reply, _) = send_and_read(
        r#"{"version":1,"cmd":"set_flow_config","outer_gap":-5,"column_gap":12,"row_gap":12,"corner_radius":12.0}"#,
    )?;
    assert!(
        reply.contains("\"ok\":false") && reply.contains("invalid_flow_config"),
        "reply={reply}"
    );

    drop(writer);
    drop(reader);
    drop(ipc_stream);
    server.stop()?;
    Ok(())
}

#[test]
fn headless_zwlr_screencopy_captures_pixels_and_fails_closed_when_locked() -> anyhow::Result<()> {
    use std::io::{Read, Seek, SeekFrom};

    let (_runtime_dir, server) = HeadlessServer::start(
        "veyra-headless-screencopy",
        (640, 480),
        PrismConfig::default(),
    )?;

    let stream = UnixStream::connect(&server.socket_path)?;
    let conn = Connection::from_socket(stream)?;
    let mut event_queue = conn.new_event_queue::<TestClientState>();
    let qh = event_queue.handle();

    let mut client_state = TestClientState::default();
    conn.display().get_registry(&qh, ());
    event_queue.roundtrip(&mut client_state)?;

    let sc_mgr = client_state
        .screencopy_mgr
        .as_ref()
        .expect("compositor must advertise zwlr_screencopy_manager_v1")
        .clone();
    let shm = client_state.shm.as_ref().unwrap().clone();
    let output = client_state.output.as_ref().unwrap().clone();

    let frame = sc_mgr.capture_output(0, &output, &qh, ());
    event_queue.roundtrip(&mut client_state)?;
    assert!(client_state.screencopy_buffer_done);
    let (fmt, w, h, stride) = client_state
        .screencopy_buffer_spec
        .expect("screencopy must advertise shm buffer spec");
    assert_eq!(fmt, wl_shm::Format::Argb8888);
    assert_eq!((w, h, stride), (640, 480, 640 * 4));

    let byte_len = (stride * h) as usize;
    let mut backing = tempfile::tempfile()?;
    backing.write_all(&vec![0u8; byte_len])?;
    backing.flush()?;

    let pool = shm.create_pool(backing.as_fd(), byte_len as i32, &qh, ());
    let buf = pool.create_buffer(0, w as i32, h as i32, stride as i32, fmt, &qh, ());
    pool.destroy();

    frame.copy(&buf);
    for _ in 0..20 {
        event_queue.roundtrip(&mut client_state)?;
        if client_state.screencopy_ready {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert!(
        client_state.screencopy_ready && !client_state.screencopy_failed,
        "screencopy frame must succeed while unlocked"
    );

    backing.seek(SeekFrom::Start(0))?;
    let mut first_px = [0u8; 4];
    backing.read_exact(&mut first_px)?;
    assert_eq!(first_px[3], 255, "captured frame alpha must be opaque");
    assert!(
        first_px[0] > 0 || first_px[1] > 0 || first_px[2] > 0,
        "captured pixels must be populated, got {first_px:?}"
    );
    frame.destroy();
    buf.destroy();

    // Now lock the session via ext-session-lock-v1 and confirm screencopy fails closed.
    let lock_mgr = client_state.session_lock_mgr.as_ref().unwrap().clone();
    let _lock = lock_mgr.lock(&qh, ());
    event_queue.roundtrip(&mut client_state)?;
    assert!(client_state.lock_acquired);

    client_state.screencopy_ready = false;
    client_state.screencopy_failed = false;
    let locked_frame = sc_mgr.capture_output(0, &output, &qh, ());
    event_queue.roundtrip(&mut client_state)?;
    assert!(
        client_state.screencopy_failed && !client_state.screencopy_ready,
        "screencopy must fail closed while session lock is active"
    );
    locked_frame.destroy();

    server.stop()?;
    Ok(())
}

#[test]
fn headless_spanning_surface_mixed_dpi_scale_negotiation_and_live_policy_update()
-> anyhow::Result<()> {
    // Primary output DP-1 (`veyra-headless-0`): 5K 5120x2880 @ 2.0x NativeInteger at (0, 0).
    let primary_cfg = PrismConfig {
        requested_scale: Some(2.0),
        requested_mode: PrismMode::Auto,
        ..PrismConfig::default()
    };
    let (_runtime_dir, server) =
        HeadlessServer::start("veyra-headless-spanning", (5120, 2880), primary_cfg)?;

    // Add secondary output DP-2: 4K 3840x2160 @ 1.5x R=3 Supersample at logical (2560, 0).
    server.send(ServerCommand::AddSecondaryOutput {
        name: "DP-2".to_string(),
        physical_size: (3840, 2160),
        scale: 1.5,
        origin: (2560, 0),
    })?;

    let stream = UnixStream::connect(&server.socket_path)?;
    let conn = Connection::from_socket(stream)?;
    let mut event_queue = conn.new_event_queue::<TestClientState>();
    let qh = event_queue.handle();

    let mut state = TestClientState::default();
    conn.display().get_registry(&qh, ());
    event_queue.roundtrip(&mut state)?;

    let compositor = state.compositor.as_ref().unwrap().clone();
    let shm = state.shm.as_ref().unwrap().clone();
    let wm_base = state.wm_base.as_ref().unwrap().clone();
    let fractional_mgr = state.fractional_scale_mgr.as_ref().unwrap().clone();

    let surface = compositor.create_surface(&qh, ());
    let _fs = fractional_mgr.get_fractional_scale(&surface, &qh, ());
    let xdg_surface = wm_base.get_xdg_surface(&surface, &qh, ());
    let _xdg_toplevel = xdg_surface.get_toplevel(&qh, ());
    surface.commit();
    event_queue.roundtrip(&mut state)?;

    let serial = state.configured_serial.take().unwrap();
    xdg_surface.ack_configure(serial);
    let _buffer = attach_solid_shm_buffer(&shm, &surface, 400, 300, &qh)?;
    event_queue.roundtrip(&mut state)?;

    assert_eq!(state.preferred_fractional_scale, Some(240));
    assert_eq!(state.preferred_buffer_scale, Some(2));

    let move_and_sync = |rect: Rectangle<i32, Logical>,
                         state: &mut TestClientState,
                         event_queue: &mut wayland_client::EventQueue<TestClientState>|
     -> anyhow::Result<Vec<String>> {
        let (tx, rx) = mpsc::channel();
        server.send(ServerCommand::MoveFocusedFloatingRect { rect, reply: tx })?;
        let overlapped = rx.recv_timeout(Duration::from_secs(2))?;
        for _ in 0..8 {
            event_queue.roundtrip(state)?;
        }
        Ok(overlapped)
    };

    // 1. Span across DP-1 [0..2560) and DP-2 [2560..5120): must negotiate highest scale (3.0x / 360).
    let overlapped_span = move_and_sync(
        Rectangle::new((2400, 100).into(), (400, 300).into()),
        &mut state,
        &mut event_queue,
    )?;
    assert_eq!(
        overlapped_span,
        vec!["DP-2".to_string(), "veyra-headless-0".to_string()]
    );
    assert_eq!(state.preferred_fractional_scale, Some(360));
    assert_eq!(state.preferred_buffer_scale, Some(3));

    // 2. Move wholly onto DP-2 [2700..3100): overlapped is only DP-2, still 3.0x (360) before switch.
    let overlapped_dp2 = move_and_sync(
        Rectangle::new((2700, 100).into(), (400, 300).into()),
        &mut state,
        &mut event_queue,
    )?;
    assert_eq!(overlapped_dp2, vec!["DP-2".to_string()]);
    assert_eq!(state.preferred_fractional_scale, Some(360));
    assert_eq!(state.preferred_buffer_scale, Some(3));

    // 3. Switch DP-2 to NativeFractional (1.5x -> 180, buffer scale 2) while leaving DP-1 at NativeInteger.
    let (policy_tx, policy_rx) = mpsc::channel();
    server.send(ServerCommand::SetOutputPolicy {
        output_name: "DP-2".to_string(),
        prism_mode: PrismMode::NativeFractional,
        reply: policy_tx,
    })?;
    let (dp2_strategy, dp1_strategy) = policy_rx.recv_timeout(Duration::from_secs(2))?;
    assert_eq!(dp2_strategy, ScaleStrategy::NativeFractional);
    assert_eq!(dp1_strategy, ScaleStrategy::NativeInteger);
    for _ in 0..8 {
        event_queue.roundtrip(&mut state)?;
    }
    assert_eq!(state.preferred_fractional_scale, Some(180));
    assert_eq!(state.preferred_buffer_scale, Some(2));

    // 4. Move back wholly onto DP-1 [100..500): restores 2.0x (240) / buffer scale 2.
    let overlapped_dp1 = move_and_sync(
        Rectangle::new((100, 100).into(), (400, 300).into()),
        &mut state,
        &mut event_queue,
    )?;
    assert_eq!(overlapped_dp1, vec!["veyra-headless-0".to_string()]);
    assert_eq!(state.preferred_fractional_scale, Some(240));
    assert_eq!(state.preferred_buffer_scale, Some(2));

    server.stop()?;
    Ok(())
}

#[test]
fn headless_start_locked_fail_closed_until_lock_client_unlocks() -> anyhow::Result<()> {
    let (_runtime_dir, server) = HeadlessServer::start_with_lock(
        "veyra-headless-start-locked",
        (1280, 800),
        PrismConfig::default(),
        true,
    )?;
    let socket_path = server.socket_path.clone();
    let ipc_path = server.ipc_socket_path.clone();

    // 1. Compositor starts fail-closed before any Wayland client connects.
    thread::sleep(Duration::from_millis(25));
    let initial_snap = ipc_get_state_line(&ipc_path)?;
    assert!(
        initial_snap.contains("\"locked\":true"),
        "start_locked compositor must immediately report locked=true over IPC, got: {initial_snap}"
    );
    assert!(server.observed_session_locked.load(Ordering::SeqCst));
    assert_eq!(server.observed_lock_surfaces.load(Ordering::SeqCst), 0);

    // 2. First ext_session_lock_v1 client (greeter shell) must still be able to bind, map surface, and unlock.
    let lock_conn = Connection::from_socket(UnixStream::connect(&socket_path)?)?;
    let mut lock_eq = lock_conn.new_event_queue::<TestClientState>();
    let lock_qh = lock_eq.handle();
    let mut lock_st = TestClientState::default();
    lock_conn.display().get_registry(&lock_qh, ());
    lock_eq.roundtrip(&mut lock_st)?;

    let lock_mgr = lock_st.session_lock_mgr.as_ref().unwrap().clone();
    let lock = lock_mgr.lock(&lock_qh, ());
    lock_eq.roundtrip(&mut lock_st)?;
    assert!(
        lock_st.lock_acquired,
        "greeter lock client must acquire ext_session_lock_v1 on --start-locked compositor"
    );
    assert!(!lock_st.lock_finished);

    let lock_surf = lock_st
        .compositor
        .as_ref()
        .unwrap()
        .create_surface(&lock_qh, ());
    let lock_out = lock_st.output.as_ref().unwrap().clone();
    let lock_ls = lock.get_lock_surface(&lock_surf, &lock_out, &lock_qh, ());
    lock_eq.roundtrip(&mut lock_st)?;
    assert_eq!(lock_st.lock_surface_configured_size, Some((1280, 800)));
    let serial = lock_st.lock_surface_configured_serial.take().unwrap();
    lock_ls.ack_configure(serial);
    let _buf = attach_solid_shm_buffer(
        lock_st.shm.as_ref().unwrap(),
        &lock_surf,
        1280,
        800,
        &lock_qh,
    )?;
    lock_eq.roundtrip(&mut lock_st)?;
    thread::sleep(Duration::from_millis(20));
    assert_eq!(server.observed_lock_surfaces.load(Ordering::SeqCst), 1);

    // 3. Explicit unlock_and_destroy transitions compositor to unlocked.
    lock.unlock_and_destroy();
    lock_eq.roundtrip(&mut lock_st)?;
    thread::sleep(Duration::from_millis(25));
    let unlocked_snap = ipc_get_state_line(&ipc_path)?;
    assert!(
        unlocked_snap.contains("\"locked\":false"),
        "unlock_and_destroy must clear cold-boot start_locked state, got: {unlocked_snap}"
    );
    assert!(!server.observed_session_locked.load(Ordering::SeqCst));
    assert_eq!(server.observed_lock_surfaces.load(Ordering::SeqCst), 0);

    server.stop()?;
    Ok(())
}

#[test]
fn headless_stage1_multi_output_independent_workspaces_click_to_focus_and_rescue()
-> anyhow::Result<()> {
    let primary_cfg = PrismConfig {
        requested_scale: Some(1.0),
        requested_mode: PrismMode::NativeInteger,
        ..PrismConfig::default()
    };
    let (_runtime_dir, server) =
        HeadlessServer::start("veyra-headless-stage1-multi", (2560, 1440), primary_cfg)?;

    server.send(ServerCommand::AddSecondaryOutput {
        name: "DP-2".to_string(),
        physical_size: (2560, 1440),
        scale: 1.0,
        origin: (2560, 0),
    })?;

    let stream = UnixStream::connect(&server.socket_path)?;
    let conn = Connection::from_socket(stream)?;
    let mut eq = conn.new_event_queue::<TestClientState>();
    let qh = eq.handle();
    let mut state = TestClientState::default();
    conn.display().get_registry(&qh, ());
    eq.roundtrip(&mut state)?;

    let compositor = state.compositor.as_ref().unwrap().clone();
    let shm = state.shm.as_ref().unwrap().clone();
    let wm_base = state.wm_base.as_ref().unwrap().clone();

    let mut mapped_surfaces = Vec::new();
    let mut map_toplevel = |app_id: &str| -> anyhow::Result<wl_buffer::WlBuffer> {
        let idx = mapped_surfaces.len();
        state.configured_serial = None;
        let surface = compositor.create_surface(&qh, ());
        let xdg_surface = wm_base.get_xdg_surface(&surface, &qh, ());
        let toplevel = xdg_surface.get_toplevel(&qh, ());
        toplevel.set_app_id(app_id.to_string());
        toplevel.set_title(format!("Win-{idx}"));
        surface.commit();
        eq.roundtrip(&mut state)?;

        let serial = state
            .configured_serial
            .take()
            .expect("xdg_surface configure serial");
        xdg_surface.ack_configure(serial);
        let buffer = attach_solid_shm_buffer(&shm, &surface, 640, 480, &qh)?;
        eq.roundtrip(&mut state)?;
        mapped_surfaces.push((surface, xdg_surface, toplevel));
        Ok(buffer)
    };

    // Map two tiled windows on primary output `veyra-headless-0`.
    let _b1 = map_toplevel("org.veyra.MultiOne")?;
    let _b2 = map_toplevel("org.veyra.MultiTwo")?;
    assert_eq!(
        server.observed_windows.load(Ordering::SeqCst),
        2,
        "two initial windows mapped on primary output"
    );

    // Focus left column so column 2 extends past x=2560 in logical Flow workspace coords.
    server.send(ServerCommand::FocusDir(FocusDirection::Left))?;
    server.send(ServerCommand::SettleAnimations)?;
    thread::sleep(Duration::from_millis(20));

    // Zero cross-monitor tiled overflow: inside `veyra-headless-0` hits Win-1, while `DP-2` at x=2700 misses.
    let (hit_tx, hit_rx) = mpsc::channel();
    server.send(ServerCommand::QueryWindowUnder {
        pos: (2200.0, 400.0),
        reply: hit_tx,
    })?;
    assert!(
        hit_rx.recv_timeout(Duration::from_secs(2))?,
        "tiled column 2 inside primary output bounds must be hit-testable"
    );
    let (miss_tx, miss_rx) = mpsc::channel();
    server.send(ServerCommand::QueryWindowUnder {
        pos: (2700.0, 400.0),
        reply: miss_tx,
    })?;
    assert!(
        !miss_rx.recv_timeout(Duration::from_secs(2))?,
        "tiled window on primary output must not bleed hit-testing onto DP-2"
    );

    // Click-to-Focus: hovering onto DP-2 keeps active output on `veyra-headless-0`; clicking switches to `DP-2`.
    let (motion_tx, motion_rx) = mpsc::channel();
    server.send(ServerCommand::PointerMotionAt {
        pos: (3000.0, 400.0),
        reply: motion_tx,
    })?;
    assert_eq!(
        motion_rx.recv_timeout(Duration::from_secs(2))?,
        "veyra-headless-0",
        "pointer hover onto DP-2 must not change active output under Click-to-Focus"
    );

    let (click_tx, click_rx) = mpsc::channel();
    server.send(ServerCommand::PointerClickAt {
        pos: (3000.0, 400.0),
        button: 0x110, // BTN_LEFT
        reply: click_tx,
    })?;
    assert_eq!(
        click_rx.recv_timeout(Duration::from_secs(2))?,
        "DP-2",
        "left-click on DP-2 must switch active output to DP-2"
    );

    // Map third window while `DP-2` is active -> owned by `DP-2`.
    let _b3 = map_toplevel("org.veyra.MultiThree")?;
    assert_eq!(
        server.observed_windows.load(Ordering::SeqCst),
        3,
        "third window mapped onto DP-2"
    );

    // Independent workspaces + IPC snapshot verification.
    let mut ipc_stream = UnixStream::connect(&server.ipc_socket_path)?;
    ipc_stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut ipc_writer = ipc_stream.try_clone()?;
    let mut ipc_reader = BufReader::new(&mut ipc_stream);
    let mut initial = String::new();
    ipc_reader.read_line(&mut initial)?;

    let mut run_ipc = |cmd_json: &str| -> anyhow::Result<String> {
        ipc_writer.write_all(cmd_json.as_bytes())?;
        ipc_writer.write_all(b"\n")?;
        ipc_writer.flush()?;
        let reply = read_ipc_reply(&mut ipc_reader)?;
        assert!(
            reply.contains("\"ok\":true"),
            "cmd={cmd_json} reply={reply}"
        );
        ipc_writer.write_all(b"{\"version\":1,\"cmd\":\"get_state\"}\n")?;
        ipc_writer.flush()?;
        let mut snap = String::new();
        for _ in 0..16 {
            let mut l = String::new();
            let n = ipc_reader.read_line(&mut l)?;
            if n == 0 {
                anyhow::bail!("IPC stream closed before get_state reply");
            }
            if l.contains("\"type\":\"state\"") {
                snap = l;
            } else if l.contains("\"type\":\"reply\"") {
                break;
            }
        }
        assert!(!snap.is_empty(), "missing get_state snapshot");
        Ok(snap)
    };

    let snap_ws =
        run_ipc(r#"{"version":1,"cmd":"switch_workspace","index":2,"output":"veyra-headless-0"}"#)?;
    assert!(
        snap_ws.contains(r#""name":"veyra-headless-0""#)
            && snap_ws.contains(r#""active_workspace":2"#)
            && snap_ws.contains(r#""name":"DP-2""#)
            && snap_ws.contains(r#""active_workspace":0"#)
            && snap_ws.contains(r#""output":"DP-2""#),
        "expected independent per-output workspaces in IPC state: {snap_ws}"
    );

    // Move focused window on DP-2 to `veyra-headless-0`, then back to `DP-2` and test disconnect rescue.
    let _ = run_ipc(r#"{"version":1,"cmd":"focus_output","output":"DP-2"}"#)?;
    let snap_moved =
        run_ipc(r#"{"version":1,"cmd":"move_window_to_output","output":"veyra-headless-0"}"#)?;
    assert!(
        !snap_moved.contains(r#""output":"DP-2""#),
        "after moving window to veyra-headless-0, no window should remain on DP-2: {snap_moved}"
    );

    let snap_moved_back =
        run_ipc(r#"{"version":1,"cmd":"move_window_to_output","output":"DP-2"}"#)?;
    assert!(
        snap_moved_back.contains(r#""output":"DP-2""#),
        "moving window back to DP-2 should restore DP-2 ownership: {snap_moved_back}"
    );

    let (disc_tx, disc_rx) = mpsc::channel();
    server.send(ServerCommand::DisconnectOutput {
        name: "DP-2".to_string(),
        fallback: Some("veyra-headless-0".to_string()),
        reply: disc_tx,
    })?;
    let (remaining_windows, active_after_disc) = disc_rx.recv_timeout(Duration::from_secs(2))?;
    assert_eq!(
        remaining_windows, 3,
        "all 3 windows must survive DP-2 disconnect"
    );
    assert_eq!(
        active_after_disc, "veyra-headless-0",
        "active output must fall back to veyra-headless-0 on disconnect"
    );

    let snap_after_disc = ipc_get_state_line(&server.ipc_socket_path)?;
    assert!(
        !snap_after_disc.contains(r#""output":"DP-2""#),
        "rescued windows must be owned by surviving output: {snap_after_disc}"
    );

    drop(mapped_surfaces);
    server.stop()?;
    Ok(())
}

#[test]
fn headless_stage2_configure_outputs_position_transform_disable_and_modes() -> anyhow::Result<()> {
    let (_runtime_dir, server) =
        HeadlessServer::start("veyra-headless-0", (1920, 1080), PrismConfig::default())?;

    server.send(ServerCommand::AddSecondaryOutput {
        name: "DP-2".to_string(),
        physical_size: (3840, 2160),
        scale: 2.0,
        origin: (1920, 0),
    })?;
    // Synchronize past the event-loop iteration that processes `AddSecondaryOutput`.
    let (sync_tx, sync_rx) = mpsc::channel();
    server.send(ServerCommand::PointerMotionAt {
        pos: (100.0, 100.0),
        reply: sync_tx,
    })?;
    let _ = sync_rx.recv_timeout(Duration::from_secs(2))?;

    let send_ipc_cmd = |cmd_json: &str| -> anyhow::Result<String> {
        let mut stream = UnixStream::connect(&server.ipc_socket_path)?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        let mut writer = stream.try_clone()?;
        let mut reader = BufReader::new(&mut stream);

        let mut initial = String::new();
        reader.read_line(&mut initial)?;

        writer.write_all(cmd_json.as_bytes())?;
        writer.write_all(b"\n")?;
        writer.flush()?;

        loop {
            let mut line = String::new();
            reader.read_line(&mut line)?;
            if line.contains(r#""type":"reply""#) {
                return Ok(line);
            }
        }
    };

    let fetch_state = || -> anyhow::Result<String> {
        let mut stream = UnixStream::connect(&server.ipc_socket_path)?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        let mut writer = stream.try_clone()?;
        let mut reader = BufReader::new(&mut stream);

        let mut initial = String::new();
        reader.read_line(&mut initial)?;

        writer.write_all(b"{\"version\":1,\"cmd\":\"get_state\"}\n")?;
        writer.flush()?;

        let mut state_line = String::new();
        reader.read_line(&mut state_line)?;
        let mut reply_line = String::new();
        reader.read_line(&mut reply_line)?;
        Ok(state_line)
    };

    let initial_snap = fetch_state()?;
    assert!(
        initial_snap.contains(r#""name":"DP-2","enabled":true"#),
        "expected DP-2 enabled in initial state: {initial_snap}"
    );
    assert!(
        initial_snap.contains(r#""transform":"normal""#),
        "expected transform metadata in initial state: {initial_snap}"
    );
    assert!(
        initial_snap.contains(r#""modes":[{"w":"#),
        "expected modes list in initial state: {initial_snap}"
    );

    // Move DP-2 to (1920, 200), rotate 90 deg, scale 1.5, supersample.
    // 3840x2160 @ 1.5 -> 2560x1440 normal -> 1440x2560 rotated 90.
    let reconfig_reply = send_ipc_cmd(
        r#"{"version":1,"cmd":"configure_outputs","outputs":[{"name":"DP-2","x":1920,"y":200,"transform":"90","scale":1.5,"prism_mode":"supersample"}]}"#,
    )?;
    assert!(
        reconfig_reply.contains(r#""ok":true"#),
        "configure_outputs should succeed: {reconfig_reply}"
    );

    let snap_rotated = fetch_state()?;
    assert!(
        snap_rotated.contains(r#""name":"DP-2","enabled":true,"active":false,"x":1920,"y":200"#)
            && snap_rotated.contains(r#""transform":"90""#)
            && snap_rotated.contains(r#""logical_w":1440,"logical_h":2560"#),
        "expected rotated swapped logical geometry (1440x2560) at (1920,200): {snap_rotated}"
    );

    // Disable DP-2 while keeping primary active.
    let disable_reply = send_ipc_cmd(
        r#"{"version":1,"cmd":"configure_outputs","outputs":[{"name":"DP-2","enabled":false}]}"#,
    )?;
    assert!(
        disable_reply.contains(r#""ok":true"#),
        "disabling secondary output should succeed: {disable_reply}"
    );
    let snap_disabled = fetch_state()?;
    assert!(
        snap_disabled.contains(r#""name":"DP-2","enabled":false"#),
        "disabled connector must remain reported with enabled:false: {snap_disabled}"
    );

    // Attempt to disable the last active output -> must be rejected cleanly.
    let last_reply = send_ipc_cmd(
        r#"{"version":1,"cmd":"configure_outputs","outputs":[{"name":"veyra-headless-0","enabled":false}]}"#,
    )?;
    assert!(
        last_reply.contains(r#""ok":false"#) && last_reply.contains("cannot_disable_last_output"),
        "expected cannot_disable_last_output error, got: {last_reply}"
    );

    // Re-enable DP-2 with transform normal at (1920, 0).
    let reenable_reply = send_ipc_cmd(
        r#"{"version":1,"cmd":"configure_outputs","outputs":[{"name":"DP-2","enabled":true,"x":1920,"y":0,"transform":"normal"}]}"#,
    )?;
    assert!(
        reenable_reply.contains(r#""ok":true"#),
        "re-enabling DP-2 should succeed: {reenable_reply}"
    );
    let snap_reenabled = fetch_state()?;
    assert!(
        snap_reenabled.contains(r#""name":"DP-2","enabled":true,"active":false,"x":1920,"y":0"#),
        "DP-2 must return enabled at (1920,0): {snap_reenabled}"
    );

    server.stop()?;
    Ok(())
}

#[test]
fn headless_stage3_virtual_output_lifecycle_exclusive_dpms_and_export_dmabuf() -> anyhow::Result<()>
{
    let (_runtime_dir, server) = HeadlessServer::start(
        "veyra-headless-stage3",
        (1920, 1080),
        PrismConfig::default(),
    )?;

    let send_ipc_cmd = |cmd_json: &str| -> anyhow::Result<String> {
        let mut stream = UnixStream::connect(&server.ipc_socket_path)?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        let mut writer = stream.try_clone()?;
        let mut reader = BufReader::new(&mut stream);

        let mut initial = String::new();
        reader.read_line(&mut initial)?;

        writer.write_all(cmd_json.as_bytes())?;
        writer.write_all(b"\n")?;
        writer.flush()?;

        loop {
            let mut line = String::new();
            reader.read_line(&mut line)?;
            if line.contains(r#""type":"reply""#) {
                return Ok(line);
            }
        }
    };

    let fetch_state = || -> anyhow::Result<String> {
        let mut stream = UnixStream::connect(&server.ipc_socket_path)?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        let mut writer = stream.try_clone()?;
        let mut reader = BufReader::new(&mut stream);

        let mut initial = String::new();
        reader.read_line(&mut initial)?;

        writer.write_all(b"{\"version\":1,\"cmd\":\"get_state\"}\n")?;
        writer.flush()?;

        let mut state_line = String::new();
        reader.read_line(&mut state_line)?;
        let mut reply_line = String::new();
        reader.read_line(&mut reply_line)?;
        Ok(state_line)
    };

    let wl_stream = UnixStream::connect(&server.socket_path)?;
    let conn = Connection::from_socket(wl_stream)?;
    let mut event_queue = conn.new_event_queue::<TestClientState>();
    let qh = event_queue.handle();

    let mut client_state = TestClientState::default();
    conn.display().get_registry(&qh, ());
    event_queue.roundtrip(&mut client_state)?;

    let export_mgr = client_state
        .export_dmabuf_mgr
        .as_ref()
        .expect("compositor must advertise zwlr_export_dmabuf_manager_v1")
        .clone();
    let wl_output = client_state.output.as_ref().unwrap().clone();

    // Create an exclusive 3024x1890@120Hz (scale 2.0 -> 1512x945 logical) virtual output.
    let create_reply = send_ipc_cmd(
        r#"{"version":1,"cmd":"create_virtual_output","width":3024,"height":1890,"refresh_mhz":120000,"scale":2.0,"exclusive":true}"#,
    )?;
    assert!(
        create_reply.contains(r#""ok":true"#) && create_reply.contains(r#""name":"VIRTUAL-1""#),
        "expected VIRTUAL-1 created, got: {create_reply}"
    );

    let snap_virt = fetch_state()?;
    assert!(
        snap_virt.contains(r#""remote_physical_dpms_off":true"#)
            && snap_virt.contains(r#""allow_remote_lock_screen":true"#)
            && snap_virt.contains(r#""name":"VIRTUAL-1","enabled":true,"active":true"#)
            && snap_virt.contains(r#""logical_w":1512,"logical_h":945"#)
            && snap_virt.contains(r#""virtual":true"#),
        "expected VIRTUAL-1 active (1512x945) with exclusive remote DPMS: {snap_virt}"
    );

    // Map an xdg_toplevel window while VIRTUAL-1 is active (it should land on VIRTUAL-1).
    let compositor = client_state.compositor.as_ref().unwrap().clone();
    let wm_base = client_state.wm_base.as_ref().unwrap().clone();
    let shm = client_state.shm.as_ref().unwrap().clone();

    let surface = compositor.create_surface(&qh, ());
    let xdg_surface = wm_base.get_xdg_surface(&surface, &qh, ());
    let toplevel = xdg_surface.get_toplevel(&qh, ());
    toplevel.set_title("Remote Window".to_string());
    surface.commit();

    for _ in 0..20 {
        event_queue.roundtrip(&mut client_state)?;
        if client_state.configured_serial.is_some() {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    let serial = client_state
        .configured_serial
        .expect("xdg_surface must be configured");
    xdg_surface.ack_configure(serial);

    let mut backing = tempfile::tempfile()?;
    backing.write_all(&vec![0x7fu8; 320 * 240 * 4])?;
    backing.flush()?;
    let pool = shm.create_pool(backing.as_fd(), 320 * 240 * 4, &qh, ());
    let buf = pool.create_buffer(0, 320, 240, 320 * 4, wl_shm::Format::Argb8888, &qh, ());
    pool.destroy();
    surface.attach(Some(&buf), 0, 0);
    surface.damage_buffer(0, 0, 320, 240);
    surface.commit();

    for _ in 0..20 {
        event_queue.roundtrip(&mut client_state)?;
        if server.observed_windows.load(Ordering::SeqCst) >= 1 {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(server.observed_windows.load(Ordering::SeqCst), 1);

    // Trigger zwlr_export_dmabuf_manager_v1.capture_output -> cleanly handled in headless mode.
    client_state.export_dmabuf_cancel_reason = None;
    let export_frame = export_mgr.capture_output(0, &wl_output, &qh, ());
    for _ in 0..20 {
        event_queue.roundtrip(&mut client_state)?;
        if client_state.export_dmabuf_cancel_reason.is_some() {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        client_state.export_dmabuf_cancel_reason,
        Some(zwlr_export_dmabuf_frame_v1::CancelReason::Temporary),
        "headless export_dmabuf should cleanly cancel with Temporary"
    );
    export_frame.destroy();

    // Lock the session and verify allow_remote_lock_screen policy enforcement.
    let lock_mgr = client_state.session_lock_mgr.as_ref().unwrap().clone();
    let _lock = lock_mgr.lock(&qh, ());
    event_queue.roundtrip(&mut client_state)?;
    assert!(client_state.lock_acquired);

    let remote_allow_reply =
        send_ipc_cmd(r#"{"version":1,"cmd":"set_remote_config","allow_lock_screen":true}"#)?;
    assert!(
        remote_allow_reply.contains(r#""ok":true"#),
        "remote config should be allowed while locked when allow_lock_screen=true: {remote_allow_reply}"
    );

    let disable_lock_remote =
        send_ipc_cmd(r#"{"version":1,"cmd":"set_remote_config","allow_lock_screen":false}"#)?;
    assert!(disable_lock_remote.contains(r#""ok":true"#));

    let blocked_reply =
        send_ipc_cmd(r#"{"version":1,"cmd":"create_virtual_output","width":1920,"height":1080}"#)?;
    assert!(
        blocked_reply.contains(r#""ok":false"#) && blocked_reply.contains("session_locked"),
        "expected session_locked once allow_lock_screen=false: {blocked_reply}"
    );

    _lock.unlock_and_destroy();
    event_queue.roundtrip(&mut client_state)?;

    // Destroying VIRTUAL-1 must rescue the mapped window back onto veyra-headless-0
    // and clear remote_physical_dpms_off.
    let destroy_reply =
        send_ipc_cmd(r#"{"version":1,"cmd":"destroy_virtual_output","name":"VIRTUAL-1"}"#)?;
    assert!(
        destroy_reply.contains(r#""ok":true"#),
        "destroy_virtual_output failed: {destroy_reply}"
    );

    let snap_after = fetch_state()?;
    assert!(
        snap_after.contains(r#""remote_physical_dpms_off":false"#)
            && !snap_after.contains(r#""name":"VIRTUAL-1""#)
            && snap_after.contains(r#""name":"veyra-headless-0","enabled":true,"active":true"#),
        "expected window rescued to veyra-headless-0 and exclusive DPMS cleared: {snap_after}"
    );
    assert_eq!(server.observed_windows.load(Ordering::SeqCst), 1);

    buf.destroy();
    toplevel.destroy();
    xdg_surface.destroy();
    surface.destroy();
    server.stop()?;
    Ok(())
}

#[test]
fn headless_virtual_pointer_v2_delivers_motion_button_axis_and_respects_lock() -> anyhow::Result<()>
{
    let (_runtime_dir, server) =
        HeadlessServer::start("veyra-headless-vptr", (1280, 720), PrismConfig::default())?;

    let send_ipc_cmd = |cmd_json: &str| -> anyhow::Result<String> {
        let mut stream = UnixStream::connect(&server.ipc_socket_path)?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        let mut writer = stream.try_clone()?;
        let mut reader = BufReader::new(&mut stream);

        let mut initial = String::new();
        reader.read_line(&mut initial)?;

        writer.write_all(cmd_json.as_bytes())?;
        writer.write_all(b"\n")?;
        writer.flush()?;

        loop {
            let mut line = String::new();
            reader.read_line(&mut line)?;
            if line.contains(r#""type":"reply""#) {
                return Ok(line);
            }
        }
    };

    let wl_stream = UnixStream::connect(&server.socket_path)?;
    let conn = Connection::from_socket(wl_stream)?;
    let mut event_queue = conn.new_event_queue::<TestClientState>();
    let qh = event_queue.handle();

    let mut client_state = TestClientState::default();
    conn.display().get_registry(&qh, ());
    event_queue.roundtrip(&mut client_state)?;

    let vptr_mgr = client_state
        .virtual_pointer_mgr
        .as_ref()
        .expect("compositor must advertise zwlr_virtual_pointer_manager_v1")
        .clone();
    use wayland_client::Proxy as _;
    assert_eq!(vptr_mgr.version(), 2);

    let compositor = client_state.compositor.as_ref().unwrap().clone();
    let wm_base = client_state.wm_base.as_ref().unwrap().clone();
    let shm = client_state.shm.as_ref().unwrap().clone();
    let seat = client_state.seat.as_ref().unwrap().clone();
    let wl_output = client_state.output.as_ref().unwrap().clone();
    let _wl_pointer = seat.get_pointer(&qh, ());

    let surface = compositor.create_surface(&qh, ());
    let xdg_surface = wm_base.get_xdg_surface(&surface, &qh, ());
    let toplevel = xdg_surface.get_toplevel(&qh, ());
    toplevel.set_title("Virtual Pointer Target".to_string());
    surface.commit();

    for _ in 0..20 {
        event_queue.roundtrip(&mut client_state)?;
        if client_state.configured_serial.is_some() {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    let serial = client_state
        .configured_serial
        .expect("xdg_surface must be configured");
    xdg_surface.ack_configure(serial);

    let mut backing = tempfile::tempfile()?;
    backing.write_all(&vec![0x7fu8; 640 * 480 * 4])?;
    backing.flush()?;
    let pool = shm.create_pool(backing.as_fd(), 640 * 480 * 4, &qh, ());
    let buf = pool.create_buffer(0, 640, 480, 640 * 4, wl_shm::Format::Argb8888, &qh, ());
    pool.destroy();
    surface.attach(Some(&buf), 0, 0);
    surface.damage_buffer(0, 0, 640, 480);
    surface.commit();

    for _ in 0..20 {
        event_queue.roundtrip(&mut client_state)?;
        if server.observed_windows.load(Ordering::SeqCst) >= 1 {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(server.observed_windows.load(Ordering::SeqCst), 1);

    let vptr = vptr_mgr.create_virtual_pointer_with_output(Some(&seat), Some(&wl_output), &qh, ());
    vptr.motion_absolute(100, 640, 360, 1280, 720);
    vptr.frame();
    vptr.motion(101, 4.0, 2.0);
    vptr.frame();
    vptr.button(102, 0x110, wl_pointer::ButtonState::Pressed);
    vptr.frame();
    vptr.button(103, 0x110, wl_pointer::ButtonState::Released);
    vptr.frame();
    vptr.axis_source(wl_pointer::AxisSource::Wheel);
    vptr.axis_discrete(104, wl_pointer::Axis::VerticalScroll, 10.0, 1);
    vptr.frame();

    for _ in 0..20 {
        event_queue.roundtrip(&mut client_state)?;
        if client_state.pointer_entered
            && !client_state.pointer_buttons_pressed.is_empty()
            && !client_state.pointer_axis_values.is_empty()
        {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }

    assert!(
        client_state.pointer_entered,
        "target client must receive wl_pointer::enter from virtual pointer motion"
    );
    assert_eq!(
        client_state.pointer_buttons_pressed,
        vec![0x110],
        "target client must receive left click (0x110) from virtual pointer"
    );
    assert!(
        client_state
            .pointer_axis_values
            .iter()
            .any(|(axis, val)| *axis == wl_pointer::Axis::VerticalScroll
                && (*val - 10.0).abs() < 1e-3),
        "target client must receive vertical scroll axis (10.0), got: {:?}",
        client_state.pointer_axis_values
    );

    // Lock the session and disable remote lock-screen input: virtual pointer must fail closed.
    let lock_mgr = client_state.session_lock_mgr.as_ref().unwrap().clone();
    let _lock = lock_mgr.lock(&qh, ());
    event_queue.roundtrip(&mut client_state)?;
    assert!(client_state.lock_acquired);

    let lock_cfg =
        send_ipc_cmd(r#"{"version":1,"cmd":"set_remote_config","allow_lock_screen":false}"#)?;
    assert!(lock_cfg.contains(r#""ok":true"#));

    client_state.pointer_buttons_pressed.clear();
    client_state.pointer_axis_values.clear();

    vptr.button(200, 0x110, wl_pointer::ButtonState::Pressed);
    vptr.frame();
    vptr.button(201, 0x110, wl_pointer::ButtonState::Released);
    vptr.frame();
    vptr.axis_source(wl_pointer::AxisSource::Wheel);
    vptr.axis_discrete(202, wl_pointer::Axis::VerticalScroll, 10.0, 1);
    vptr.frame();

    for _ in 0..5 {
        event_queue.roundtrip(&mut client_state)?;
        thread::sleep(Duration::from_millis(10));
    }
    assert!(
        client_state.pointer_buttons_pressed.is_empty()
            && client_state.pointer_axis_values.is_empty(),
        "virtual pointer must fail closed while locked with allow_remote_lock_screen=false"
    );

    _lock.unlock_and_destroy();
    event_queue.roundtrip(&mut client_state)?;

    vptr.destroy();
    buf.destroy();
    toplevel.destroy();
    xdg_surface.destroy();
    surface.destroy();
    server.stop()?;
    Ok(())
}

#[test]
fn headless_zwlr_screencopy_shm_on_virtual_output_respects_remote_lock_policy() -> anyhow::Result<()>
{
    use std::io::{Read, Seek, SeekFrom};

    let (_runtime_dir, server) = HeadlessServer::start(
        "veyra-headless-sc-virtual-lock",
        (640, 480),
        PrismConfig::default(),
    )?;

    let send_ipc_cmd = |cmd_json: &str| -> anyhow::Result<String> {
        let mut stream = UnixStream::connect(&server.ipc_socket_path)?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        let mut writer = stream.try_clone()?;
        let mut reader = BufReader::new(&mut stream);

        let mut initial = String::new();
        reader.read_line(&mut initial)?;

        writer.write_all(cmd_json.as_bytes())?;
        writer.write_all(b"\n")?;
        writer.flush()?;

        loop {
            let mut line = String::new();
            let n = reader.read_line(&mut line)?;
            if n == 0 {
                anyhow::bail!("unexpected EOF waiting for IPC reply");
            }
            if line.contains(r#""type":"reply""#) {
                return Ok(line);
            }
        }
    };

    let stream = UnixStream::connect(&server.socket_path)?;
    let conn = Connection::from_socket(stream)?;
    let mut event_queue = conn.new_event_queue::<TestClientState>();
    let qh = event_queue.handle();

    let mut client_state = TestClientState::default();
    conn.display().get_registry(&qh, ());
    event_queue.roundtrip(&mut client_state)?;

    let create_reply = send_ipc_cmd(
        r#"{"version":1,"cmd":"create_virtual_output","width":800,"height":600,"refresh_mhz":60000,"scale":1.0,"exclusive":false}"#,
    )?;
    assert!(
        create_reply.contains(r#""ok":true"#) && create_reply.contains(r#""name":"VIRTUAL-1""#),
        "expected VIRTUAL-1 created, got: {create_reply}"
    );

    let find_output = |st: &TestClientState, target: &str| -> Option<wl_output::WlOutput> {
        st.all_outputs
            .iter()
            .find(|(_, name)| name.as_deref() == Some(target))
            .map(|(out, _)| out.clone())
    };
    for _ in 0..20 {
        event_queue.roundtrip(&mut client_state)?;
        if find_output(&client_state, "VIRTUAL-1").is_some()
            && find_output(&client_state, "veyra-headless-0").is_some()
        {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    let phys_output =
        find_output(&client_state, "veyra-headless-0").expect("expected physical wl_output");
    let virt_output = find_output(&client_state, "VIRTUAL-1").expect("expected VIRTUAL-1 wl_output");

    let sc_mgr = client_state
        .screencopy_mgr
        .as_ref()
        .expect("compositor must advertise zwlr_screencopy_manager_v1")
        .clone();
    let shm = client_state.shm.as_ref().unwrap().clone();

    let lock_mgr = client_state.session_lock_mgr.as_ref().unwrap().clone();
    let _lock = lock_mgr.lock(&qh, ());
    event_queue.roundtrip(&mut client_state)?;
    assert!(client_state.lock_acquired);

    let mut attempt_shm_capture =
        |st: &mut TestClientState, out: &wl_output::WlOutput| -> anyhow::Result<Option<[u8; 4]>> {
            st.screencopy_buffer_spec = None;
            st.screencopy_buffer_done = false;
            st.screencopy_ready = false;
            st.screencopy_failed = false;

            let frame = sc_mgr.capture_output(0, out, &qh, ());
            event_queue.roundtrip(st)?;
            if st.screencopy_failed {
                frame.destroy();
                return Ok(None);
            }
            assert!(st.screencopy_buffer_done);
            let (fmt, w, h, stride) = st
                .screencopy_buffer_spec
                .expect("screencopy must advertise shm buffer spec");
            let byte_len = (stride * h) as usize;
            let mut backing = tempfile::tempfile()?;
            backing.write_all(&vec![0u8; byte_len])?;
            backing.flush()?;

            let pool = shm.create_pool(backing.as_fd(), byte_len as i32, &qh, ());
            let buf = pool.create_buffer(0, w as i32, h as i32, stride as i32, fmt, &qh, ());
            pool.destroy();

            frame.copy(&buf);
            for _ in 0..20 {
                event_queue.roundtrip(st)?;
                if st.screencopy_ready || st.screencopy_failed {
                    break;
                }
                thread::sleep(Duration::from_millis(10));
            }
            let px = if st.screencopy_ready && !st.screencopy_failed {
                backing.seek(SeekFrom::Start(0))?;
                let mut first_px = [0u8; 4];
                backing.read_exact(&mut first_px)?;
                Some(first_px)
            } else {
                None
            };
            frame.destroy();
            buf.destroy();
            Ok(px)
        };

    // 1. Default allow_remote_lock_screen=true: VIRTUAL-1 wl_shm succeeds while locked,
    //    whereas physical output stays fail-closed.
    let virt_px = attempt_shm_capture(&mut client_state, &virt_output)?
        .expect("VIRTUAL-1 wl_shm screencopy must succeed while locked when allow_remote_lock_screen=true");
    assert_eq!(virt_px[3], 255);
    assert!(virt_px[0] > 0 || virt_px[1] > 0 || virt_px[2] > 0);
    assert!(
        attempt_shm_capture(&mut client_state, &phys_output)?.is_none(),
        "physical output screencopy must remain fail-closed while locked"
    );

    // 2. Disable allow_remote_lock_screen: VIRTUAL-1 wl_shm must now fail closed while locked.
    let disable_lock_remote =
        send_ipc_cmd(r#"{"version":1,"cmd":"set_remote_config","allow_lock_screen":false}"#)?;
    assert!(disable_lock_remote.contains(r#""ok":true"#));
    assert!(
        attempt_shm_capture(&mut client_state, &virt_output)?.is_none(),
        "VIRTUAL-1 wl_shm screencopy must fail closed once allow_remote_lock_screen=false"
    );

    _lock.unlock_and_destroy();
    event_queue.roundtrip(&mut client_state)?;
    server.stop()?;
    Ok(())
}
