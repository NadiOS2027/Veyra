//! Input event translation and seat dispatch for `veyra-compositor`.

use smithay::{
    backend::input::{
        AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event, InputBackend, InputEvent,
        KeyState, KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent, PointerMotionEvent,
    },
    desktop::Window,
    input::{
        keyboard::{FilterResult, Keysym},
        pointer::{
            AxisFrame, ButtonEvent, GrabStartData as PointerGrabStartData, MotionEvent,
            RelativeMotionEvent,
        },
    },
    utils::{Logical, Point, SERIAL_COUNTER},
    wayland::shell::wlr_layer::Layer as WlrLayer,
};
use tracing::info;

use crate::{
    ipc::{
        serialize_capture_fullscreen, serialize_capture_region, serialize_lock_session,
        serialize_open_files, serialize_open_terminal, serialize_toggle_drawer,
    },
    layout::FocusDirection,
    state::{SurfaceFocus, VeyraState, cursor_icon_for_resize_edge},
};

const BTN_LEFT: u32 = 0x110;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyBinding {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub logo: bool,
    pub key: String,
    pub display: String,
}

fn canonicalize_key_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.len() == 1 {
        let ch = trimmed.chars().next()?;
        if ch.is_ascii_alphabetic() {
            return Some(ch.to_ascii_uppercase().to_string());
        }
        if ch.is_ascii_digit() {
            return Some(ch.to_string());
        }
    }
    let lower = trimmed.to_ascii_lowercase();
    let mapped = match lower.as_str() {
        "space" => "Space",
        "escape" | "esc" => "Escape",
        "return" | "enter" => "Return",
        "tab" => "Tab",
        "backspace" => "BackSpace",
        "delete" | "del" => "Delete",
        "left" => "Left",
        "right" => "Right",
        "up" => "Up",
        "down" => "Down",
        "home" => "Home",
        "end" => "End",
        "pageup" | "page_up" | "prior" => "PageUp",
        "pagedown" | "page_down" | "next" => "PageDown",
        "comma" | "," | "less" | "<" => "Comma",
        "period" | "." | "greater" | ">" => "Period",
        "bracketleft" | "[" | "braceleft" | "{" => "BracketLeft",
        "bracketright" | "]" | "braceright" | "}" => "BracketRight",
        "minus" | "-" | "underscore" | "_" => "Minus",
        "equal" | "=" | "plus" | "+" => "Equal",
        "slash" | "/" | "question" | "?" => "Slash",
        "semicolon" | ";" | "colon" | ":" => "Semicolon",
        "apostrophe" | "'" | "quotedbl" | "\"" => "Apostrophe",
        "grave" | "`" | "asciitilde" | "~" => "Grave",
        "backslash" | "\\" | "bar" | "|" => "Backslash",
        "print" | "printscreen" | "prtsc" | "sys_req" => "Print",
        other => {
            if let Some(rest) = other.strip_prefix('f')
                && let Ok(n) = rest.parse::<u8>()
                && (1..=12).contains(&n)
            {
                return Some(format!("F{n}"));
            }
            return None;
        }
    };
    Some(mapped.to_string())
}

pub fn parse_keybinding(raw: &str) -> Result<KeyBinding, &'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("invalid_keybindings");
    }
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut logo = false;
    let mut key: Option<String> = None;

    for part in trimmed.split('+') {
        let token = part.trim();
        if token.is_empty() {
            return Err("invalid_keybindings");
        }
        match token.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" => alt = true,
            "shift" => shift = true,
            "super" | "logo" | "meta" | "mod4" => logo = true,
            _ => {
                if key.is_some() {
                    return Err("invalid_keybindings");
                }
                key = Some(canonicalize_key_name(token).ok_or("invalid_keybindings")?);
            }
        }
    }

    let key = key.ok_or("invalid_keybindings")?;
    if !ctrl && !alt && !logo && !key.starts_with('F') && key != "Print" {
        return Err("invalid_keybindings");
    }
    if ctrl && alt && !shift && !logo && key.starts_with('F') {
        return Err("invalid_keybindings");
    }

    let mut parts = Vec::new();
    if ctrl {
        parts.push("Ctrl".to_string());
    }
    if alt {
        parts.push("Alt".to_string());
    }
    if shift {
        parts.push("Shift".to_string());
    }
    if logo {
        parts.push("Super".to_string());
    }
    parts.push(key.clone());

    Ok(KeyBinding {
        ctrl,
        alt,
        shift,
        logo,
        key,
        display: parts.join("+"),
    })
}

fn keysym_matches_token(sym: Keysym, token: &str) -> bool {
    if token.len() == 1 {
        let ch = token.chars().next().unwrap_or_default();
        if ch.is_ascii_alphabetic() {
            let lower = ch.to_ascii_lowercase() as u32;
            let upper = ch.to_ascii_uppercase() as u32;
            let raw = u32::from(sym);
            return raw == lower || raw == upper;
        }
        if ch.is_ascii_digit() {
            return match ch {
                '1' => matches!(sym, Keysym::_1 | Keysym::exclam),
                '2' => matches!(sym, Keysym::_2 | Keysym::at),
                '3' => matches!(sym, Keysym::_3 | Keysym::numbersign),
                '4' => matches!(sym, Keysym::_4 | Keysym::dollar),
                '5' => matches!(sym, Keysym::_5 | Keysym::percent),
                '6' => matches!(sym, Keysym::_6 | Keysym::asciicircum),
                '7' => matches!(sym, Keysym::_7 | Keysym::ampersand),
                '8' => matches!(sym, Keysym::_8 | Keysym::asterisk),
                '9' => matches!(sym, Keysym::_9 | Keysym::parenleft),
                '0' => matches!(sym, Keysym::_0 | Keysym::parenright),
                _ => false,
            };
        }
    }
    match token {
        "Space" => sym == Keysym::space,
        "Escape" => sym == Keysym::Escape,
        "Return" => matches!(sym, Keysym::Return | Keysym::KP_Enter),
        "Tab" => matches!(sym, Keysym::Tab | Keysym::ISO_Left_Tab),
        "BackSpace" => sym == Keysym::BackSpace,
        "Delete" => sym == Keysym::Delete,
        "Left" => sym == Keysym::Left,
        "Right" => sym == Keysym::Right,
        "Up" => sym == Keysym::Up,
        "Down" => sym == Keysym::Down,
        "Home" => sym == Keysym::Home,
        "End" => sym == Keysym::End,
        "PageUp" => sym == Keysym::Page_Up,
        "PageDown" => sym == Keysym::Page_Down,
        "Comma" => matches!(sym, Keysym::comma | Keysym::less),
        "Period" => matches!(sym, Keysym::period | Keysym::greater),
        "BracketLeft" => matches!(sym, Keysym::bracketleft | Keysym::braceleft),
        "BracketRight" => matches!(sym, Keysym::bracketright | Keysym::braceright),
        "Minus" => matches!(sym, Keysym::minus | Keysym::underscore),
        "Equal" => matches!(sym, Keysym::equal | Keysym::plus),
        "Slash" => matches!(sym, Keysym::slash | Keysym::question),
        "Semicolon" => matches!(sym, Keysym::semicolon | Keysym::colon),
        "Apostrophe" => matches!(sym, Keysym::apostrophe | Keysym::quotedbl),
        "Grave" => matches!(sym, Keysym::grave | Keysym::asciitilde),
        "Backslash" => matches!(sym, Keysym::backslash | Keysym::bar),
        "Print" => matches!(sym, Keysym::Print | Keysym::Sys_Req),
        "F1" => sym == Keysym::F1,
        "F2" => sym == Keysym::F2,
        "F3" => sym == Keysym::F3,
        "F4" => sym == Keysym::F4,
        "F5" => sym == Keysym::F5,
        "F6" => sym == Keysym::F6,
        "F7" => sym == Keysym::F7,
        "F8" => sym == Keysym::F8,
        "F9" => sym == Keysym::F9,
        "F10" => sym == Keysym::F10,
        "F11" => sym == Keysym::F11,
        "F12" => sym == Keysym::F12,
        _ => false,
    }
}

impl KeyBinding {
    fn matches(&self, sym: Keysym, mods: ModifierSnapshot) -> bool {
        self.ctrl == mods.ctrl
            && self.alt == mods.alt
            && self.shift == mods.shift
            && self.logo == mods.logo
            && keysym_matches_token(sym, &self.key)
    }
}

/// Authoritative configurable compositor keybindings synced from `veyra-services`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeybindTable {
    pub toggle_launcher: KeyBinding,
    pub open_terminal: KeyBinding,
    pub open_files: KeyBinding,
    pub toggle_clipboard: KeyBinding,
    pub capture_region: KeyBinding,
    pub capture_fullscreen: KeyBinding,
    pub lock_session: KeyBinding,
    pub close_focused: KeyBinding,
    pub toggle_maximize: KeyBinding,
    pub toggle_fullscreen: KeyBinding,
    pub toggle_floating: KeyBinding,
    pub focus_left: KeyBinding,
    pub focus_right: KeyBinding,
    pub focus_up: KeyBinding,
    pub focus_down: KeyBinding,
    pub move_column_left: KeyBinding,
    pub move_column_right: KeyBinding,
    pub cycle_column_width: KeyBinding,
    pub center_column: KeyBinding,
    pub toggle_stack: KeyBinding,
    pub move_workspace_prev: KeyBinding,
    pub move_workspace_next: KeyBinding,
    pub cycle_output: KeyBinding,
    pub move_window_to_output: KeyBinding,
    pub toggle_emily_text: KeyBinding,
    pub toggle_prism_ab: KeyBinding,
    pub quit_compositor: KeyBinding,
}

impl Default for KeybindTable {
    fn default() -> Self {
        Self {
            toggle_launcher: parse_keybinding("Super+D").unwrap(),
            open_terminal: parse_keybinding("Super+Return").unwrap(),
            open_files: parse_keybinding("Super+E").unwrap(),
            toggle_clipboard: parse_keybinding("Super+V").unwrap(),
            capture_region: parse_keybinding("Shift+Super+S").unwrap(),
            capture_fullscreen: parse_keybinding("Print").unwrap(),
            lock_session: parse_keybinding("Super+Q").unwrap(),
            close_focused: parse_keybinding("Super+X").unwrap(),
            toggle_maximize: parse_keybinding("Super+M").unwrap(),
            toggle_fullscreen: parse_keybinding("Super+N").unwrap(),
            toggle_floating: parse_keybinding("Super+F").unwrap(),
            focus_left: parse_keybinding("Super+H").unwrap(),
            focus_right: parse_keybinding("Super+L").unwrap(),
            focus_up: parse_keybinding("Super+K").unwrap(),
            focus_down: parse_keybinding("Super+J").unwrap(),
            move_column_left: parse_keybinding("Shift+Super+H").unwrap(),
            move_column_right: parse_keybinding("Shift+Super+L").unwrap(),
            cycle_column_width: parse_keybinding("Super+R").unwrap(),
            center_column: parse_keybinding("Super+C").unwrap(),
            toggle_stack: parse_keybinding("Super+S").unwrap(),
            move_workspace_prev: parse_keybinding("Super+Up").unwrap(),
            move_workspace_next: parse_keybinding("Super+Down").unwrap(),
            cycle_output: parse_keybinding("Super+O").unwrap(),
            move_window_to_output: parse_keybinding("Shift+Super+O").unwrap(),
            toggle_emily_text: parse_keybinding("Super+A").unwrap(),
            toggle_prism_ab: parse_keybinding("Super+P").unwrap(),
            quit_compositor: parse_keybinding("Super+Escape").unwrap(),
        }
    }
}

impl KeybindTable {
    fn match_action(&self, sym: Keysym, mods: ModifierSnapshot) -> Option<ShortcutAction> {
        let bindings = [
            (&self.quit_compositor, ShortcutAction::QuitCompositor),
            (&self.lock_session, ShortcutAction::LockSession),
            (&self.toggle_launcher, ShortcutAction::ToggleLauncher),
            (&self.open_terminal, ShortcutAction::OpenTerminal),
            (&self.open_files, ShortcutAction::OpenFiles),
            (&self.toggle_clipboard, ShortcutAction::ToggleClipboard),
            (&self.capture_region, ShortcutAction::CaptureRegion),
            (&self.capture_fullscreen, ShortcutAction::CaptureFullscreen),
            (&self.close_focused, ShortcutAction::CloseFocused),
            (&self.toggle_maximize, ShortcutAction::ToggleMaximizeFocused),
            (
                &self.toggle_fullscreen,
                ShortcutAction::ToggleFullscreenFocused,
            ),
            (&self.toggle_floating, ShortcutAction::ToggleFloatingFocused),
            (
                &self.focus_left,
                ShortcutAction::FocusDir(FocusDirection::Left),
            ),
            (
                &self.focus_right,
                ShortcutAction::FocusDir(FocusDirection::Right),
            ),
            (&self.focus_up, ShortcutAction::FocusDir(FocusDirection::Up)),
            (
                &self.focus_down,
                ShortcutAction::FocusDir(FocusDirection::Down),
            ),
            (&self.move_column_left, ShortcutAction::MoveColumn(-1)),
            (&self.move_column_right, ShortcutAction::MoveColumn(1)),
            (&self.cycle_column_width, ShortcutAction::CycleColumnWidth),
            (&self.center_column, ShortcutAction::CenterFocusedColumn),
            (&self.toggle_stack, ShortcutAction::ToggleStackWithLeft),
            (
                &self.move_workspace_prev,
                ShortcutAction::MoveToWorkspaceDelta(-1),
            ),
            (
                &self.move_workspace_next,
                ShortcutAction::MoveToWorkspaceDelta(1),
            ),
            (&self.cycle_output, ShortcutAction::CycleOutput),
            (
                &self.move_window_to_output,
                ShortcutAction::MoveWindowToOutput,
            ),
            (&self.toggle_emily_text, ShortcutAction::ToggleEmilyText),
            (&self.toggle_prism_ab, ShortcutAction::TogglePrismStrategy),
        ];
        for (binding, action) in bindings {
            if binding.matches(sym, mods) {
                return Some(action);
            }
        }
        None
    }
}

#[derive(Debug, PartialEq, Eq)]
enum ShortcutAction {
    QuitCompositor,
    CloseFocused,
    ToggleMaximizeFocused,
    ToggleFullscreenFocused,
    TogglePrismStrategy,
    FocusDir(FocusDirection),
    MoveColumn(i32),
    CycleColumnWidth,
    CenterFocusedColumn,
    CycleOutput,
    MoveWindowToOutput,
    ToggleStackWithLeft,
    ToggleFloatingFocused,
    ToggleLauncher,
    OpenTerminal,
    OpenFiles,
    ToggleClipboard,
    ToggleEmilyText,
    CaptureRegion,
    CaptureFullscreen,
    LockSession,
    SwitchWorkspace(usize),
    MoveToWorkspace(usize),
    MoveToWorkspaceDelta(isize),
    SwitchVt(i32),
}

/// Dispatch a backend input event into the authoritative compositor state.
pub fn process_input_event<B: InputBackend>(state: &mut VeyraState, event: InputEvent<B>) {
    state.record_user_activity();
    match event {
        InputEvent::Keyboard { event } => handle_keyboard::<B>(state, event),
        InputEvent::PointerMotion { event } => handle_pointer_motion::<B>(state, event),
        InputEvent::PointerMotionAbsolute { event } => {
            handle_pointer_motion_absolute::<B>(state, event);
        }
        InputEvent::PointerButton { event } => handle_pointer_button::<B>(state, event),
        InputEvent::PointerAxis { event } => handle_pointer_axis::<B>(state, event),
        _ => {}
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct ModifierSnapshot {
    ctrl: bool,
    alt: bool,
    shift: bool,
    logo: bool,
}

fn workspace_index_for_keysym(sym: Keysym, allow_shifted: bool) -> Option<usize> {
    match sym {
        Keysym::_1 => Some(0),
        Keysym::_2 => Some(1),
        Keysym::_3 => Some(2),
        Keysym::_4 => Some(3),
        Keysym::_5 => Some(4),
        Keysym::_6 => Some(5),
        Keysym::_7 => Some(6),
        Keysym::_8 => Some(7),
        Keysym::_9 => Some(8),
        Keysym::_0 => Some(9),
        Keysym::exclam if allow_shifted => Some(0),
        Keysym::at if allow_shifted => Some(1),
        Keysym::numbersign if allow_shifted => Some(2),
        Keysym::dollar if allow_shifted => Some(3),
        Keysym::percent if allow_shifted => Some(4),
        Keysym::asciicircum if allow_shifted => Some(5),
        Keysym::ampersand if allow_shifted => Some(6),
        Keysym::asterisk if allow_shifted => Some(7),
        Keysym::parenleft if allow_shifted => Some(8),
        Keysym::parenright if allow_shifted => Some(9),
        _ => None,
    }
}

fn evaluate_keyboard_shortcut(
    sym: Keysym,
    key_state: KeyState,
    mods: ModifierSnapshot,
    session_locked: bool,
    keybinds: &KeybindTable,
) -> Option<ShortcutAction> {
    if session_locked {
        if key_state == KeyState::Pressed
            && let Some(vt) = keysym_vt_target(sym, mods.ctrl && mods.alt)
        {
            return Some(ShortcutAction::SwitchVt(vt));
        }
        return None;
    }

    if key_state == KeyState::Released {
        return None;
    }

    if let Some(vt) = keysym_vt_target(sym, mods.ctrl && mods.alt) {
        return Some(ShortcutAction::SwitchVt(vt));
    }
    if let Some(action) = keybinds.match_action(sym, mods) {
        return Some(action);
    }
    if mods.logo && !mods.ctrl && !mods.alt && !mods.shift {
        if sym == Keysym::space {
            return Some(ShortcutAction::ToggleLauncher);
        }
        if let Some(ws) = workspace_index_for_keysym(sym, false) {
            return Some(ShortcutAction::SwitchWorkspace(ws));
        }
    }
    if mods.logo
        && mods.shift
        && !mods.ctrl
        && !mods.alt
        && let Some(ws) = workspace_index_for_keysym(sym, true)
    {
        return Some(ShortcutAction::MoveToWorkspace(ws));
    }

    None
}

fn handle_keyboard<B: InputBackend>(state: &mut VeyraState, event: B::KeyboardKeyEvent) {
    let Some(keyboard) = state.seat.get_keyboard() else {
        return;
    };

    let serial = SERIAL_COUNTER.next_serial();
    let time = Event::time_msec(&event);
    let keycode = event.key_code();
    let key_state = event.state();
    let session_locked = state.is_session_locked();
    let keybinds = state.keybindings.clone();

    let action = keyboard.input(
        state,
        keycode,
        key_state,
        serial,
        time,
        |_, modifiers, keysym| {
            let sym = keysym.modified_sym();
            let mods = ModifierSnapshot {
                ctrl: modifiers.ctrl,
                alt: modifiers.alt,
                shift: modifiers.shift,
                logo: modifiers.logo,
            };
            let shortcut =
                evaluate_keyboard_shortcut(sym, key_state, mods, session_locked, &keybinds);
            match shortcut {
                Some(action) => FilterResult::Intercept(action),
                None => FilterResult::Forward,
            }
        },
    );

    match action {
        Some(ShortcutAction::QuitCompositor) => {
            info!(
                shortcut = %keybinds.quit_compositor.display,
                "Exit shortcut pressed; stopping compositor"
            );
            state.loop_signal.stop();
        }
        Some(ShortcutAction::CloseFocused) => {
            state.close_focused_window();
        }
        Some(ShortcutAction::ToggleMaximizeFocused) => {
            if let Some(window) = state.focused_window() {
                state.toggle_maximize_window(&window);
            }
        }
        Some(ShortcutAction::ToggleFullscreenFocused) => {
            if let Some(window) = state.focused_window() {
                state.toggle_fullscreen_window(&window);
            }
        }
        Some(ShortcutAction::TogglePrismStrategy) => {
            state.toggle_prism_ab();
        }
        Some(ShortcutAction::FocusDir(dir)) => {
            state.flow_focus_direction(dir);
        }
        Some(ShortcutAction::MoveColumn(delta)) => {
            state.flow_move_column(delta);
        }
        Some(ShortcutAction::CycleColumnWidth) => {
            state.flow_cycle_column_width();
        }
        Some(ShortcutAction::CenterFocusedColumn) => {
            state.flow_center_focused_column();
        }
        Some(ShortcutAction::CycleOutput) => {
            if let Some(output) = state.cycle_active_output() {
                info!(%output, "Switched active output");
            }
        }
        Some(ShortcutAction::MoveWindowToOutput) => {
            if let Some(output) = state.move_focused_window_to_output(None) {
                info!(%output, "Moved focused window to output");
            }
        }
        Some(ShortcutAction::ToggleStackWithLeft) => {
            state.flow_toggle_stack_with_left();
        }
        Some(ShortcutAction::ToggleFloatingFocused) => {
            state.flow_toggle_floating_focused();
        }
        Some(ShortcutAction::ToggleLauncher) => {
            info!("Launcher toggle shortcut triggered");
            state
                .pending_ipc_events
                .push(serialize_toggle_drawer("launcher"));
        }
        Some(ShortcutAction::OpenTerminal) => {
            info!("Open terminal shortcut triggered");
            state.pending_ipc_events.push(serialize_open_terminal());
        }
        Some(ShortcutAction::OpenFiles) => {
            info!("Open files shortcut triggered");
            state.pending_ipc_events.push(serialize_open_files());
        }
        Some(ShortcutAction::ToggleClipboard) => {
            info!("Clipboard drawer toggle shortcut triggered");
            state
                .pending_ipc_events
                .push(serialize_toggle_drawer("clipboard"));
        }
        Some(ShortcutAction::ToggleEmilyText) => {
            info!("Emily text dialog toggle shortcut triggered");
            state
                .pending_ipc_events
                .push(serialize_toggle_drawer("emily_text"));
        }
        Some(ShortcutAction::CaptureRegion) => {
            info!("Capture region shortcut triggered");
            state.pending_ipc_events.push(serialize_capture_region());
        }
        Some(ShortcutAction::CaptureFullscreen) => {
            info!("Capture fullscreen shortcut triggered");
            state
                .pending_ipc_events
                .push(serialize_capture_fullscreen());
        }
        Some(ShortcutAction::LockSession) => {
            info!("Lock session shortcut Super+L triggered");
            state.pending_ipc_events.push(serialize_lock_session());
        }
        Some(ShortcutAction::SwitchWorkspace(idx)) => {
            state.flow_switch_workspace(idx);
        }
        Some(ShortcutAction::MoveToWorkspace(idx)) => {
            state.flow_move_focused_to_workspace(idx);
        }
        Some(ShortcutAction::MoveToWorkspaceDelta(delta)) => {
            state.flow_move_focused_to_workspace_delta(delta);
        }
        Some(ShortcutAction::SwitchVt(vt)) => {
            info!(vt, "VT switch shortcut requested");
            state.vt_switch_request = Some(vt);
        }
        None => {}
    }
}

fn keysym_vt_target(sym: Keysym, ctrl_alt: bool) -> Option<i32> {
    match sym {
        Keysym::XF86_Switch_VT_1 => return Some(1),
        Keysym::XF86_Switch_VT_2 => return Some(2),
        Keysym::XF86_Switch_VT_3 => return Some(3),
        Keysym::XF86_Switch_VT_4 => return Some(4),
        Keysym::XF86_Switch_VT_5 => return Some(5),
        Keysym::XF86_Switch_VT_6 => return Some(6),
        Keysym::XF86_Switch_VT_7 => return Some(7),
        Keysym::XF86_Switch_VT_8 => return Some(8),
        Keysym::XF86_Switch_VT_9 => return Some(9),
        Keysym::XF86_Switch_VT_10 => return Some(10),
        Keysym::XF86_Switch_VT_11 => return Some(11),
        Keysym::XF86_Switch_VT_12 => return Some(12),
        _ => {}
    }
    if !ctrl_alt {
        return None;
    }
    match sym {
        Keysym::F1 => Some(1),
        Keysym::F2 => Some(2),
        Keysym::F3 => Some(3),
        Keysym::F4 => Some(4),
        Keysym::F5 => Some(5),
        Keysym::F6 => Some(6),
        Keysym::F7 => Some(7),
        Keysym::F8 => Some(8),
        Keysym::F9 => Some(9),
        Keysym::F10 => Some(10),
        Keysym::F11 => Some(11),
        Keysym::F12 => Some(12),
        _ => None,
    }
}

fn handle_pointer_motion<B: InputBackend>(state: &mut VeyraState, event: B::PointerMotionEvent) {
    process_pointer_motion_relative(
        state,
        event.delta(),
        event.delta_unaccel(),
        event.time_msec(),
        event.time(),
    );
}

/// Apply a relative pointer displacement in global logical coordinates, updating
/// hover focus, emitting motion + relative_motion + frame, and marking cursor state dirty.
pub fn process_pointer_motion_relative(
    state: &mut VeyraState,
    delta: Point<f64, Logical>,
    delta_unaccel: Point<f64, Logical>,
    time_msec: u32,
    utime: u64,
) {
    let Some(pointer) = state.seat.get_pointer() else {
        return;
    };

    let cur = pointer.current_location();
    let new_pos = state.clamp_point_to_outputs(Point::from((cur.x + delta.x, cur.y + delta.y)));

    let under = surface_under_point(state, new_pos);
    let serial = SERIAL_COUNTER.next_serial();
    pointer.motion(
        state,
        under.clone(),
        &MotionEvent {
            location: new_pos,
            serial,
            time: time_msec,
        },
    );
    pointer.relative_motion(
        state,
        under,
        &RelativeMotionEvent {
            delta,
            delta_unaccel,
            utime,
        },
    );
    pointer.frame(state);
    if !pointer.is_grabbed() {
        update_edge_resize_cursor(state, new_pos);
    }
    state.cursor_dirty = true;
}

fn handle_pointer_motion_absolute<B: InputBackend>(
    state: &mut VeyraState,
    event: B::PointerMotionAbsoluteEvent,
) {
    let output_logical = state.output_geometry.logical_size();
    let origin = state.output_geometry.logical_origin;
    let pos = Point::from((
        origin.x + event.x_transformed(output_logical.w.round() as i32),
        origin.y + event.y_transformed(output_logical.h.round() as i32),
    ));

    process_pointer_motion_at(state, pos, event.time_msec());
}

/// Move the seat pointer to global logical `pos`, updating hover focus and emitting a frame.
pub fn process_pointer_motion_at(state: &mut VeyraState, pos: Point<f64, Logical>, time_msec: u32) {
    let Some(pointer) = state.seat.get_pointer() else {
        return;
    };

    let under = surface_under_point(state, pos);
    let serial = SERIAL_COUNTER.next_serial();
    pointer.motion(
        state,
        under,
        &MotionEvent {
            location: pos,
            serial,
            time: time_msec,
        },
    );
    pointer.frame(state);
    if !pointer.is_grabbed() {
        update_edge_resize_cursor(state, pos);
    }
    state.cursor_dirty = true;
}

fn update_edge_resize_cursor(state: &mut VeyraState, pos: Point<f64, Logical>) {
    if state.is_session_locked() {
        state.set_compositor_cursor_override(None);
        return;
    }
    let super_held = state
        .seat
        .get_keyboard()
        .is_some_and(|k| k.modifier_state().logo);
    if super_held {
        state.set_compositor_cursor_override(None);
        return;
    }
    let icon = state
        .layout
        .resizable_edge_under(pos)
        .map(|(_, _, edge)| cursor_icon_for_resize_edge(edge));
    state.set_compositor_cursor_override(icon);
}

fn handle_pointer_button<B: InputBackend>(state: &mut VeyraState, event: B::PointerButtonEvent) {
    process_pointer_button(state, event.button_code(), event.state(), event.time_msec());
}

/// Deliver a pointer button press/release at the current seat pointer location.
pub fn process_pointer_button(
    state: &mut VeyraState,
    button: u32,
    button_state: ButtonState,
    time_msec: u32,
) {
    let Some(pointer) = state.seat.get_pointer() else {
        return;
    };

    let serial = SERIAL_COUNTER.next_serial();

    if button_state == ButtonState::Pressed && !pointer.is_grabbed() {
        let pos = pointer.current_location();
        if !state.is_session_locked() && button == BTN_LEFT {
            let mods = state
                .seat
                .get_keyboard()
                .map(|k| k.modifier_state())
                .unwrap_or_default();
            if mods.logo && !mods.ctrl && !mods.alt {
                if let Some(PointerHit::Window(_, _, window)) = hit_target_under_point(state, pos) {
                    state.focus_window(&window);
                    let start_data = PointerGrabStartData {
                        focus: None,
                        button,
                        location: pos,
                    };
                    if state.start_floating_move_grab(window, start_data, serial) {
                        pointer.button(
                            state,
                            &ButtonEvent {
                                button,
                                state: button_state,
                                serial,
                                time: time_msec,
                            },
                        );
                        pointer.frame(state);
                    }
                    return;
                }
            } else if !mods.logo
                && let Some((window, _layer, edges)) = state.layout.resizable_edge_under(pos)
            {
                let start_data = PointerGrabStartData {
                    focus: None,
                    button,
                    location: pos,
                };
                if state.start_window_resize_grab(window, edges, start_data, serial) {
                    pointer.button(
                        state,
                        &ButtonEvent {
                            button,
                            state: button_state,
                            serial,
                            time: time_msec,
                        },
                    );
                    pointer.frame(state);
                    return;
                }
            }
        }
        let clicked_output = state.layout.output_for_point(pos).map(|o| o.name());
        match hit_target_under_point(state, pos) {
            Some(PointerHit::Window(focus, loc, window)) => {
                if pointer.current_focus().as_ref() != Some(&focus) {
                    pointer.motion(
                        state,
                        Some((focus, loc)),
                        &MotionEvent {
                            location: pos,
                            serial,
                            time: time_msec,
                        },
                    );
                }
                state.focus_window(&window);
            }
            Some(PointerHit::Layer(focus, loc, accepts_kb)) => {
                if pointer.current_focus().as_ref() != Some(&focus) {
                    pointer.motion(
                        state,
                        Some((focus.clone(), loc)),
                        &MotionEvent {
                            location: pos,
                            serial,
                            time: time_msec,
                        },
                    );
                }
                if !state.is_session_locked()
                    && let Some(ref out_name) = clicked_output
                    && out_name != &state.output.name()
                {
                    let _ = state.focus_output_by_name(out_name, false);
                }
                if accepts_kb && let Some(keyboard) = state.seat.get_keyboard() {
                    keyboard.set_focus(state, Some(focus), serial);
                }
            }
            None => {
                if !state.is_session_locked()
                    && let Some(ref out_name) = clicked_output
                    && out_name != &state.output.name()
                {
                    let _ = state.focus_output_by_name(out_name, false);
                }
                if !state.has_exclusive_layer_focus()
                    && let Some(keyboard) = state.seat.get_keyboard()
                {
                    keyboard.set_focus(state, None, serial);
                }
            }
        }
    }

    pointer.button(
        state,
        &ButtonEvent {
            button,
            state: button_state,
            serial,
            time: time_msec,
        },
    );
    pointer.frame(state);
}

fn handle_pointer_axis<B: InputBackend>(state: &mut VeyraState, event: B::PointerAxisEvent) {
    let Some(pointer) = state.seat.get_pointer() else {
        return;
    };

    let source = event.source();
    let horizontal_amount = event
        .amount(Axis::Horizontal)
        .unwrap_or_else(|| event.amount_v120(Axis::Horizontal).unwrap_or(0.0) * 15.0 / 120.0);
    let vertical_amount = event
        .amount(Axis::Vertical)
        .unwrap_or_else(|| event.amount_v120(Axis::Vertical).unwrap_or(0.0) * 15.0 / 120.0);

    let mods = state.seat.get_keyboard().map(|k| k.modifier_state());
    if !state.is_session_locked() && mods.is_some_and(|m| (m.ctrl && m.shift) || m.logo) {
        let raw = if horizontal_amount.abs() > 1e-3 {
            horizontal_amount
        } else {
            vertical_amount
        };
        if raw.abs() > 1e-3 {
            let delta_x = (raw * 4.0).round().clamp(-320.0, 320.0) as i32;
            if delta_x != 0 {
                state.flow_scroll_by(delta_x);
            }
        }
        return;
    }

    let horizontal_v120 = event.amount_v120(Axis::Horizontal).map(|v| {
        if state.natural_scroll {
            -(v as i32)
        } else {
            v as i32
        }
    });
    let vertical_v120 = event.amount_v120(Axis::Vertical).map(|v| {
        if state.natural_scroll {
            -(v as i32)
        } else {
            v as i32
        }
    });
    let client_horizontal = if state.natural_scroll {
        -horizontal_amount
    } else {
        horizontal_amount
    };
    let client_vertical = if state.natural_scroll {
        -vertical_amount
    } else {
        vertical_amount
    };

    let mut frame = AxisFrame::new(event.time_msec()).source(source);
    if client_horizontal != 0.0 {
        frame = frame.value(Axis::Horizontal, client_horizontal);
        if let Some(v120) = horizontal_v120 {
            frame = frame.v120(Axis::Horizontal, v120);
        }
    }
    if client_vertical != 0.0 {
        frame = frame.value(Axis::Vertical, client_vertical);
        if let Some(v120) = vertical_v120 {
            frame = frame.v120(Axis::Vertical, v120);
        }
    }
    if source == AxisSource::Finger {
        if event.amount(Axis::Horizontal) == Some(0.0) {
            frame = frame.stop(Axis::Horizontal);
        }
        if event.amount(Axis::Vertical) == Some(0.0) {
            frame = frame.stop(Axis::Vertical);
        }
    }

    pointer.axis(state, frame);
    pointer.frame(state);
}

/// Deliver a pre-assembled scroll axis frame from a virtual pointer without
/// applying local touchpad `natural_scroll` inversion.
pub fn process_virtual_pointer_axis(state: &mut VeyraState, frame: AxisFrame) {
    let Some(pointer) = state.seat.get_pointer() else {
        return;
    };

    pointer.axis(state, frame);
    pointer.frame(state);
    state.cursor_dirty = true;
}

enum PointerHit {
    Window(SurfaceFocus, Point<f64, Logical>, Window),
    Layer(SurfaceFocus, Point<f64, Logical>, bool),
}

fn hit_target_under_point(state: &VeyraState, pos: Point<f64, Logical>) -> Option<PointerHit> {
    if state.is_session_locked() {
        return state
            .layout
            .lock_surface_under(pos)
            .map(|(surf, loc)| PointerHit::Layer(SurfaceFocus(surf), loc, true));
    }

    if let Some((surf, loc)) = state.layout.ime_popup_surface_under(pos) {
        return Some(PointerHit::Layer(SurfaceFocus(surf), loc, false));
    }

    if let Some((surf, loc, layer)) = state.layout.layer_surface_under(pos, &[WlrLayer::Overlay]) {
        return Some(PointerHit::Layer(
            SurfaceFocus(surf),
            loc,
            layer.can_receive_keyboard_focus(),
        ));
    }

    let point_has_fullscreen = state
        .layout
        .output_for_point(pos)
        .is_some_and(|out| state.layout.has_active_fullscreen_on(&out));
    if point_has_fullscreen && let Some((surf, loc, win)) = state.layout.surface_under(pos) {
        return Some(PointerHit::Window(SurfaceFocus(surf), loc, win));
    }

    if let Some((surf, loc, layer)) = state.layout.layer_surface_under(pos, &[WlrLayer::Top]) {
        return Some(PointerHit::Layer(
            SurfaceFocus(surf),
            loc,
            layer.can_receive_keyboard_focus(),
        ));
    }

    if let Some((surf, loc, win)) = state.layout.surface_under(pos) {
        return Some(PointerHit::Window(SurfaceFocus(surf), loc, win));
    }

    if let Some((surf, loc, layer)) = state
        .layout
        .layer_surface_under(pos, &[WlrLayer::Bottom, WlrLayer::Background])
    {
        return Some(PointerHit::Layer(
            SurfaceFocus(surf),
            loc,
            layer.can_receive_keyboard_focus(),
        ));
    }

    None
}

fn surface_under_point(
    state: &VeyraState,
    pos: Point<f64, Logical>,
) -> Option<(SurfaceFocus, Point<f64, Logical>)> {
    match hit_target_under_point(state, pos)? {
        PointerHit::Window(focus, loc, _) | PointerHit::Layer(focus, loc, _) => Some((focus, loc)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn super_solo_tap_does_not_trigger_launcher() {
        let kb = KeybindTable::default();
        for sym in [Keysym::Super_L, Keysym::Super_R] {
            assert_eq!(
                evaluate_keyboard_shortcut(
                    sym,
                    KeyState::Pressed,
                    ModifierSnapshot::default(),
                    false,
                    &kb,
                ),
                None
            );
            assert_eq!(
                evaluate_keyboard_shortcut(
                    sym,
                    KeyState::Released,
                    ModifierSnapshot {
                        logo: true,
                        ..Default::default()
                    },
                    false,
                    &kb,
                ),
                None
            );
        }
    }

    #[test]
    fn super_space_toggles_launcher_without_release_action() {
        let kb = KeybindTable::default();
        assert_eq!(
            evaluate_keyboard_shortcut(
                Keysym::Super_L,
                KeyState::Pressed,
                ModifierSnapshot::default(),
                false,
                &kb,
            ),
            None
        );

        assert_eq!(
            evaluate_keyboard_shortcut(
                Keysym::space,
                KeyState::Pressed,
                ModifierSnapshot {
                    logo: true,
                    ..Default::default()
                },
                false,
                &kb,
            ),
            Some(ShortcutAction::ToggleLauncher)
        );

        assert_eq!(
            evaluate_keyboard_shortcut(
                Keysym::Super_L,
                KeyState::Released,
                ModifierSnapshot {
                    logo: true,
                    ..Default::default()
                },
                false,
                &kb,
            ),
            None
        );
    }

    #[test]
    fn super_switches_and_moves_workspaces_without_hijacking_ctrl_shift() {
        let kb = KeybindTable::default();
        let _ = evaluate_keyboard_shortcut(
            Keysym::Super_L,
            KeyState::Pressed,
            ModifierSnapshot::default(),
            false,
            &kb,
        );
        let action = evaluate_keyboard_shortcut(
            Keysym::_5,
            KeyState::Pressed,
            ModifierSnapshot {
                logo: true,
                ..Default::default()
            },
            false,
            &kb,
        );
        assert_eq!(action, Some(ShortcutAction::SwitchWorkspace(4)));

        let action = evaluate_keyboard_shortcut(
            Keysym::Super_L,
            KeyState::Released,
            ModifierSnapshot::default(),
            false,
            &kb,
        );
        assert_eq!(action, None);

        for sym in [
            Keysym::Left,
            Keysym::Right,
            Keysym::D,
            Keysym::percent,
            Keysym::_0,
        ] {
            let ctrl_shift_action = evaluate_keyboard_shortcut(
                sym,
                KeyState::Pressed,
                ModifierSnapshot {
                    ctrl: true,
                    shift: true,
                    ..Default::default()
                },
                false,
                &kb,
            );
            assert_eq!(ctrl_shift_action, None);
        }

        // Super + Shift + 1..0 moves focused window to workspace 0..9
        let move_ws1 = evaluate_keyboard_shortcut(
            Keysym::exclam,
            KeyState::Pressed,
            ModifierSnapshot {
                logo: true,
                shift: true,
                ..Default::default()
            },
            false,
            &kb,
        );
        assert_eq!(move_ws1, Some(ShortcutAction::MoveToWorkspace(0)));

        let move_ws5 = evaluate_keyboard_shortcut(
            Keysym::percent,
            KeyState::Pressed,
            ModifierSnapshot {
                logo: true,
                shift: true,
                ..Default::default()
            },
            false,
            &kb,
        );
        assert_eq!(move_ws5, Some(ShortcutAction::MoveToWorkspace(4)));

        let move_ws0 = evaluate_keyboard_shortcut(
            Keysym::parenright,
            KeyState::Pressed,
            ModifierSnapshot {
                logo: true,
                shift: true,
                ..Default::default()
            },
            false,
            &kb,
        );
        assert_eq!(move_ws0, Some(ShortcutAction::MoveToWorkspace(9)));

        assert_eq!(
            evaluate_keyboard_shortcut(
                Keysym::exclam,
                KeyState::Pressed,
                ModifierSnapshot {
                    logo: true,
                    shift: true,
                    ..Default::default()
                },
                true,
                &kb,
            ),
            None
        );
    }

    #[test]
    fn super_d_toggles_launcher_without_release_action() {
        let kb = KeybindTable::default();
        assert_eq!(
            evaluate_keyboard_shortcut(
                Keysym::Super_L,
                KeyState::Pressed,
                ModifierSnapshot::default(),
                false,
                &kb,
            ),
            None
        );

        let action = evaluate_keyboard_shortcut(
            Keysym::d,
            KeyState::Pressed,
            ModifierSnapshot {
                logo: true,
                ..Default::default()
            },
            false,
            &kb,
        );
        assert_eq!(action, Some(ShortcutAction::ToggleLauncher));

        let action = evaluate_keyboard_shortcut(
            Keysym::Super_L,
            KeyState::Released,
            ModifierSnapshot::default(),
            false,
            &kb,
        );
        assert_eq!(action, None);
    }

    #[test]
    fn default_keybindings_match_expected_layout() {
        let kb = KeybindTable::default();
        assert_eq!(kb.toggle_launcher.display, "Super+D");
        assert_eq!(kb.open_terminal.display, "Super+Return");
        assert_eq!(kb.open_files.display, "Super+E");
        assert_eq!(kb.toggle_clipboard.display, "Super+V");
        assert_eq!(kb.lock_session.display, "Super+Q");
        assert_eq!(kb.quit_compositor.display, "Super+Escape");
        assert_eq!(kb.close_focused.display, "Super+X");
        assert_eq!(kb.toggle_maximize.display, "Super+M");
        assert_eq!(kb.toggle_fullscreen.display, "Super+N");
        assert_eq!(kb.toggle_floating.display, "Super+F");
        assert_eq!(kb.focus_left.display, "Super+H");
        assert_eq!(kb.focus_right.display, "Super+L");
        assert_eq!(kb.focus_up.display, "Super+K");
        assert_eq!(kb.focus_down.display, "Super+J");
        assert_eq!(kb.move_column_left.display, "Shift+Super+H");
        assert_eq!(kb.move_column_right.display, "Shift+Super+L");
        assert_eq!(kb.cycle_column_width.display, "Super+R");
        assert_eq!(kb.center_column.display, "Super+C");
        assert_eq!(kb.toggle_stack.display, "Super+S");
        assert_eq!(kb.move_workspace_prev.display, "Super+Up");
        assert_eq!(kb.move_workspace_next.display, "Super+Down");
        assert_eq!(kb.cycle_output.display, "Super+O");
        assert_eq!(kb.toggle_emily_text.display, "Super+A");
        assert_eq!(kb.toggle_prism_ab.display, "Super+P");
    }

    #[test]
    fn super_q_triggers_lock_and_locked_session_blocks_shortcuts_except_vt() {
        let kb = KeybindTable::default();
        let focus_right_action = evaluate_keyboard_shortcut(
            Keysym::l,
            KeyState::Pressed,
            ModifierSnapshot {
                logo: true,
                ..Default::default()
            },
            false,
            &kb,
        );
        assert_eq!(
            focus_right_action,
            Some(ShortcutAction::FocusDir(FocusDirection::Right))
        );

        let action = evaluate_keyboard_shortcut(
            Keysym::q,
            KeyState::Pressed,
            ModifierSnapshot {
                logo: true,
                ..Default::default()
            },
            false,
            &kb,
        );
        assert_eq!(action, Some(ShortcutAction::LockSession));

        // When locked, Super+D, Super+1, Super+X, and Super+Escape are blocked.
        assert_eq!(
            evaluate_keyboard_shortcut(
                Keysym::d,
                KeyState::Pressed,
                ModifierSnapshot {
                    logo: true,
                    ..Default::default()
                },
                true,
                &kb,
            ),
            None
        );

        assert_eq!(
            evaluate_keyboard_shortcut(
                Keysym::_1,
                KeyState::Pressed,
                ModifierSnapshot {
                    logo: true,
                    ..Default::default()
                },
                true,
                &kb,
            ),
            None
        );

        assert_eq!(
            evaluate_keyboard_shortcut(
                Keysym::x,
                KeyState::Pressed,
                ModifierSnapshot {
                    logo: true,
                    ..Default::default()
                },
                true,
                &kb,
            ),
            None
        );

        assert_eq!(
            evaluate_keyboard_shortcut(
                Keysym::Escape,
                KeyState::Pressed,
                ModifierSnapshot {
                    logo: true,
                    ..Default::default()
                },
                true,
                &kb,
            ),
            None
        );

        // VT switching remains permitted while locked.
        let action = evaluate_keyboard_shortcut(
            Keysym::F2,
            KeyState::Pressed,
            ModifierSnapshot {
                ctrl: true,
                alt: true,
                ..Default::default()
            },
            true,
            &kb,
        );
        assert_eq!(action, Some(ShortcutAction::SwitchVt(2)));
    }

    #[test]
    fn parse_keybinding_handles_modifiers_punctuation_and_rejects_vt_switches() {
        let parsed = parse_keybinding("ctrl + shift + comma").expect("valid comma binding");
        assert!(parsed.ctrl && parsed.shift && !parsed.alt && !parsed.logo);
        assert_eq!(parsed.key, "Comma");
        assert_eq!(parsed.display, "Ctrl+Shift+Comma");

        assert!(parse_keybinding("Ctrl+Alt+F3").is_err());
        assert!(parse_keybinding("Shift").is_err());
        assert!(parse_keybinding("Q").is_err());
    }

    #[test]
    fn custom_keybindings_override_defaults() {
        let kb = KeybindTable {
            close_focused: parse_keybinding("Ctrl+Shift+Q").unwrap(),
            ..Default::default()
        };

        // Old Super+X should no longer trigger CloseFocused
        let old_action = evaluate_keyboard_shortcut(
            Keysym::x,
            KeyState::Pressed,
            ModifierSnapshot {
                logo: true,
                ..Default::default()
            },
            false,
            &kb,
        );
        assert_eq!(old_action, None);

        // New Ctrl+Shift+Q should trigger CloseFocused
        let new_action = evaluate_keyboard_shortcut(
            Keysym::Q,
            KeyState::Pressed,
            ModifierSnapshot {
                ctrl: true,
                shift: true,
                ..Default::default()
            },
            false,
            &kb,
        );
        assert_eq!(new_action, Some(ShortcutAction::CloseFocused));
    }

    #[test]
    fn super_return_triggers_open_terminal_only_when_unlocked() {
        let kb = KeybindTable::default();
        let action = evaluate_keyboard_shortcut(
            Keysym::Return,
            KeyState::Pressed,
            ModifierSnapshot {
                logo: true,
                ..Default::default()
            },
            false,
            &kb,
        );
        assert_eq!(action, Some(ShortcutAction::OpenTerminal));

        let locked_action = evaluate_keyboard_shortcut(
            Keysym::Return,
            KeyState::Pressed,
            ModifierSnapshot {
                logo: true,
                ..Default::default()
            },
            true,
            &kb,
        );
        assert_eq!(locked_action, None);
    }

    #[test]
    fn super_e_and_super_v_trigger_files_and_clipboard_only_when_unlocked() {
        let kb = KeybindTable::default();

        let e_action = evaluate_keyboard_shortcut(
            Keysym::e,
            KeyState::Pressed,
            ModifierSnapshot {
                logo: true,
                ..Default::default()
            },
            false,
            &kb,
        );
        assert_eq!(e_action, Some(ShortcutAction::OpenFiles));

        let v_action = evaluate_keyboard_shortcut(
            Keysym::v,
            KeyState::Pressed,
            ModifierSnapshot {
                logo: true,
                ..Default::default()
            },
            false,
            &kb,
        );
        assert_eq!(v_action, Some(ShortcutAction::ToggleClipboard));

        let locked_e = evaluate_keyboard_shortcut(
            Keysym::e,
            KeyState::Pressed,
            ModifierSnapshot {
                logo: true,
                ..Default::default()
            },
            true,
            &kb,
        );
        assert_eq!(locked_e, None);
    }

    #[test]
    fn screenshot_shortcuts_match_print_and_shift_super_s() {
        let kb = KeybindTable::default();
        assert_eq!(parse_keybinding("print").unwrap().display, "Print");

        let region_action = evaluate_keyboard_shortcut(
            Keysym::S,
            KeyState::Pressed,
            ModifierSnapshot {
                shift: true,
                logo: true,
                ..Default::default()
            },
            false,
            &kb,
        );
        assert_eq!(region_action, Some(ShortcutAction::CaptureRegion));

        let full_action = evaluate_keyboard_shortcut(
            Keysym::Print,
            KeyState::Pressed,
            ModifierSnapshot::default(),
            false,
            &kb,
        );
        assert_eq!(full_action, Some(ShortcutAction::CaptureFullscreen));

        let locked_full = evaluate_keyboard_shortcut(
            Keysym::Print,
            KeyState::Pressed,
            ModifierSnapshot::default(),
            true,
            &kb,
        );
        assert_eq!(locked_full, None);
    }
}
