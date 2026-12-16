//! Minimal native Wayland `wl_shm` + `xdg_shell` + `wl_seat` smoke client.
//!
//! Displays a `480x320` test pattern (resizing dynamically if the compositor
//! configures a non-zero size, e.g., on maximize via `Ctrl+Shift+M`), logs
//! pointer/keyboard events received from the compositor, and exits cleanly when
//! `Esc` is pressed or `xdg_toplevel::close` arrives.

use std::{io::Write, os::fd::AsFd};

use wayland_client::{
    Connection, Dispatch, QueueHandle, WEnum,
    protocol::{
        wl_buffer, wl_compositor, wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_shm,
        wl_shm_pool, wl_surface,
    },
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

const DEFAULT_WIDTH: i32 = 480;
const DEFAULT_HEIGHT: i32 = 320;
const EVDEV_KEY_ESC: u32 = 1;

struct SmokeClientState {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm_base: Option<xdg_wm_base::XdgWmBase>,
    seat: Option<wl_seat::WlSeat>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    surface: Option<wl_surface::WlSurface>,
    xdg_surface: Option<xdg_surface::XdgSurface>,
    xdg_toplevel: Option<xdg_toplevel::XdgToplevel>,
    buffer: Option<wl_buffer::WlBuffer>,
    current_width: i32,
    current_height: i32,
    pending_width: i32,
    pending_height: i32,
    running: bool,
}

impl Default for SmokeClientState {
    fn default() -> Self {
        Self {
            compositor: None,
            shm: None,
            wm_base: None,
            seat: None,
            pointer: None,
            keyboard: None,
            surface: None,
            xdg_surface: None,
            xdg_toplevel: None,
            buffer: None,
            current_width: 0,
            current_height: 0,
            pending_width: DEFAULT_WIDTH,
            pending_height: DEFAULT_HEIGHT,
            running: true,
        }
    }
}

fn draw_test_pattern(width: i32, height: i32) -> anyhow::Result<std::fs::File> {
    let mut file = tempfile::tempfile()?;
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);

    for y in 0..height {
        for x in 0..width {
            let border = x < 6 || x >= width - 6 || y < 6 || y >= height - 6;
            let crosshair = (x - width / 2).abs() <= 1 || (y - height / 2).abs() <= 1;
            let checker = ((x / 32) + (y / 32)) % 2 == 0;

            // ARGB8888 little-endian byte order: [B, G, R, A]
            let bgra: [u8; 4] = if border {
                [0xFF, 0xA8, 0x4C, 0xFF] // Blue-cyan border
            } else if crosshair {
                [0x50, 0xE0, 0xFF, 0xFF] // Warm gold crosshair
            } else if checker {
                [0x46, 0x34, 0x26, 0xFF]
            } else {
                [0x68, 0x4E, 0x3A, 0xFF]
            };
            pixels.extend_from_slice(&bgra);
        }
    }

    file.write_all(&pixels)?;
    file.flush()?;
    Ok(file)
}

fn ensure_shm_buffer(
    state: &mut SmokeClientState,
    qh: &QueueHandle<SmokeClientState>,
    width: i32,
    height: i32,
) -> anyhow::Result<()> {
    if state.buffer.is_some() && state.current_width == width && state.current_height == height {
        return Ok(());
    }
    let shm = state
        .shm
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("missing wl_shm"))?;

    if let Some(old) = state.buffer.take() {
        old.destroy();
    }

    let stride = width * 4;
    let byte_len = stride * height;
    let backing_file = draw_test_pattern(width, height)?;
    let pool = shm.create_pool(backing_file.as_fd(), byte_len, qh, ());
    let buffer = pool.create_buffer(0, width, height, stride, wl_shm::Format::Argb8888, qh, ());
    pool.destroy();

    state.buffer = Some(buffer);
    state.current_width = width;
    state.current_height = height;
    Ok(())
}

impl Dispatch<wl_registry::WlRegistry, ()> for SmokeClientState {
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
                "xdg_wm_base" => {
                    state.wm_base = Some(registry.bind::<xdg_wm_base::XdgWmBase, _, _>(
                        name,
                        version.min(5),
                        qh,
                        (),
                    ));
                }
                "wl_seat" => {
                    state.seat =
                        Some(registry.bind::<wl_seat::WlSeat, _, _>(name, version.min(7), qh, ()));
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<wl_compositor::WlCompositor, ()> for SmokeClientState {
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

impl Dispatch<wl_surface::WlSurface, ()> for SmokeClientState {
    fn event(
        _: &mut Self,
        _: &wl_surface::WlSurface,
        _: wl_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_shm::WlShm, ()> for SmokeClientState {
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

impl Dispatch<wl_shm_pool::WlShmPool, ()> for SmokeClientState {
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

impl Dispatch<wl_buffer::WlBuffer, ()> for SmokeClientState {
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

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for SmokeClientState {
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

impl Dispatch<xdg_surface::XdgSurface, ()> for SmokeClientState {
    fn event(
        state: &mut Self,
        xdg_surface: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            xdg_surface.ack_configure(serial);
            let width = state.pending_width.max(64);
            let height = state.pending_height.max(64);
            if let Err(err) = ensure_shm_buffer(state, qh, width, height) {
                eprintln!("[shm_smoke_client] failed to allocate SHM buffer: {err}");
                state.running = false;
                return;
            }
            if let (Some(surface), Some(buffer)) = (&state.surface, &state.buffer) {
                surface.attach(Some(buffer), 0, 0);
                surface.damage_buffer(0, 0, width, height);
                surface.commit();
                println!("[shm_smoke_client] Committed {width}x{height} SHM buffer");
            }
        }
    }
}

impl Dispatch<xdg_toplevel::XdgToplevel, ()> for SmokeClientState {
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
                println!(
                    "[shm_smoke_client] xdg_toplevel::configure width={width} height={height} states={states:?}"
                );
                state.pending_width = if width > 0 { width } else { DEFAULT_WIDTH };
                state.pending_height = if height > 0 { height } else { DEFAULT_HEIGHT };
            }
            xdg_toplevel::Event::Close => {
                println!("[shm_smoke_client] Received xdg_toplevel::close; exiting");
                state.running = false;
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for SmokeClientState {
    fn event(
        state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(caps),
        } = event
        {
            if caps.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
                state.pointer = Some(seat.get_pointer(qh, ()));
                println!("[shm_smoke_client] Bound wl_pointer");
            }
            if caps.contains(wl_seat::Capability::Keyboard) && state.keyboard.is_none() {
                state.keyboard = Some(seat.get_keyboard(qh, ()));
                println!("[shm_smoke_client] Bound wl_keyboard");
            }
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for SmokeClientState {
    fn event(
        _: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter {
                surface_x,
                surface_y,
                ..
            } => {
                println!("[shm_smoke_client] pointer enter ({surface_x:.1}, {surface_y:.1})");
            }
            wl_pointer::Event::Leave { .. } => {
                println!("[shm_smoke_client] pointer leave");
            }
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => {
                println!("[shm_smoke_client] pointer motion ({surface_x:.1}, {surface_y:.1})");
            }
            wl_pointer::Event::Button { button, state, .. } => {
                println!("[shm_smoke_client] pointer button={button:#x} state={state:?}");
            }
            wl_pointer::Event::Axis { axis, value, .. } => {
                println!("[shm_smoke_client] pointer axis={axis:?} value={value:.2}");
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for SmokeClientState {
    fn event(
        state: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Enter { .. } => {
                println!("[shm_smoke_client] keyboard enter");
            }
            wl_keyboard::Event::Leave { .. } => {
                println!("[shm_smoke_client] keyboard leave");
            }
            wl_keyboard::Event::Key {
                key,
                state: key_state,
                ..
            } => {
                println!("[shm_smoke_client] keyboard key={key} state={key_state:?}");
                if key == EVDEV_KEY_ESC
                    && matches!(key_state, WEnum::Value(wl_keyboard::KeyState::Pressed))
                {
                    println!("[shm_smoke_client] Esc pressed; exiting cleanly");
                    state.running = false;
                }
            }
            _ => {}
        }
    }
}

fn main() -> anyhow::Result<()> {
    let conn = Connection::connect_to_env()?;
    let mut event_queue = conn.new_event_queue::<SmokeClientState>();
    let qh = event_queue.handle();

    let mut state = SmokeClientState::default();

    let display = conn.display();
    display.get_registry(&qh, ());
    event_queue.roundtrip(&mut state)?;
    // Second roundtrip to receive wl_seat capabilities.
    event_queue.roundtrip(&mut state)?;

    let compositor = state
        .compositor
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("missing wl_compositor global"))?
        .clone();
    if state.shm.is_none() {
        anyhow::bail!("missing wl_shm global");
    }
    let wm_base = state
        .wm_base
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("missing xdg_wm_base global"))?
        .clone();

    let surface = compositor.create_surface(&qh, ());
    let xdg_surface = wm_base.get_xdg_surface(&surface, &qh, ());
    let xdg_toplevel = xdg_surface.get_toplevel(&qh, ());
    xdg_toplevel.set_title("Veyra SHM Smoke Client".into());
    xdg_toplevel.set_app_id("dev.veyra.ShmSmokeClient".into());

    surface.commit();
    state.surface = Some(surface);
    state.xdg_surface = Some(xdg_surface);
    state.xdg_toplevel = Some(xdg_toplevel);

    println!("[shm_smoke_client] Waiting for events (press Esc in window to exit)...");
    while state.running {
        event_queue.blocking_dispatch(&mut state)?;
    }

    Ok(())
}
