//! Freedesktop `org.freedesktop.impl.portal.*` D-Bus interface implementations
//! served at `/org/freedesktop/portal/desktop`.

use std::{collections::HashMap, path::PathBuf, sync::Arc};

use tracing::{debug, info, warn};
use zbus::{
    Connection,
    object_server::SignalEmitter,
    zvariant::{OwnedObjectPath, OwnedValue, Value},
};

use crate::{
    PORTAL_BUS_NAME, PORTAL_OBJECT_PATH, RESPONSE_CANCELLED, RESPONSE_OTHER, RESPONSE_SUCCESS,
    backends::{
        AppChooserBackend, AppChooserRequest, BackendError, CaptureBackend,
        CommandAppChooserBackend, CommandFileChooserBackend, ConsentDecision, ConsentProvider,
        ConsentRequest, DefaultConsentProvider, DefaultScreenCastProvider, FileChooserBackend,
        FileChooserMode, FileChooserRequest, GrimCaptureBackend, ScreenCastProvider,
        parse_xdg_cstr_bytes, path_to_file_uri,
    },
    compositor_lock,
    request::RequestGuard,
    session::{
        GlobalShortcutsSessionState, PortalSession, ScreenCastSessionState, SessionEntry,
        SessionKind, SessionRegistry, ShortcutBinding,
    },
    settings_sync::SettingsStore,
};

/// Dependency container wired into all portal interfaces.
#[derive(Clone)]
pub struct PortalRuntime {
    pub ipc_socket: Option<PathBuf>,
    pub settings: SettingsStore,
    pub sessions: SessionRegistry,
    pub consent: Arc<dyn ConsentProvider>,
    pub capture: Arc<dyn CaptureBackend>,
    pub screencast: Arc<dyn ScreenCastProvider>,
    pub file_chooser: Arc<dyn FileChooserBackend>,
    pub app_chooser: Arc<dyn AppChooserBackend>,
}

impl Default for PortalRuntime {
    fn default() -> Self {
        Self {
            ipc_socket: None,
            settings: SettingsStore::default(),
            sessions: SessionRegistry::default(),
            consent: Arc::new(DefaultConsentProvider {
                helper: None,
                allow_non_interactive_screenshot: false,
            }),
            capture: Arc::new(GrimCaptureBackend::default()),
            screencast: Arc::new(DefaultScreenCastProvider),
            file_chooser: Arc::new(CommandFileChooserBackend::default()),
            app_chooser: Arc::new(CommandAppChooserBackend::default()),
        }
    }
}

fn owned<V>(val: V) -> OwnedValue
where
    V: Into<Value<'static>>,
{
    OwnedValue::try_from(val.into()).expect("zvariant OwnedValue conversion")
}

fn empty_results() -> (u32, HashMap<String, OwnedValue>) {
    (RESPONSE_OTHER, HashMap::new())
}

fn cancelled_results() -> (u32, HashMap<String, OwnedValue>) {
    (RESPONSE_CANCELLED, HashMap::new())
}

fn opt_bool(options: &HashMap<String, OwnedValue>, key: &str, default: bool) -> bool {
    options
        .get(key)
        .and_then(|v| bool::try_from(v).ok())
        .unwrap_or(default)
}

fn opt_u32(options: &HashMap<String, OwnedValue>, key: &str, default: u32) -> u32 {
    options
        .get(key)
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or(default)
}

fn opt_string(options: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    options
        .get(key)
        .and_then(|v| String::try_from(v.clone()).ok())
        .filter(|s| !s.is_empty())
}

fn opt_cstr_path(options: &HashMap<String, OwnedValue>, key: &str) -> Option<PathBuf> {
    let val = options.get(key)?;
    let bytes = Vec::<u8>::try_from(val.clone()).ok()?;
    parse_xdg_cstr_bytes(&bytes)
}

/// Normalize shortcut trigger strings and detect compositor security triggers (lock/panic).
pub fn is_reserved_compositor_trigger(trigger: &str) -> bool {
    let normalized = trigger
        .trim()
        .to_ascii_lowercase()
        .replace([' ', '<'], "")
        .replace('>', "+");
    let parts: Vec<&str> = normalized.split('+').filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        return false;
    }
    let has_super = parts
        .iter()
        .any(|p| matches!(*p, "super" | "logo" | "meta" | "mod4"));
    let has_ctrl = parts.iter().any(|p| matches!(*p, "ctrl" | "control"));
    let has_alt = parts.iter().any(|p| matches!(*p, "alt" | "mod1"));
    let has_shift = parts.contains(&"shift");

    if has_super && parts.len() == 2 && (parts.contains(&"l") || parts.contains(&"q") || parts.contains(&"escape")) {
        return true;
    }
    if has_ctrl && has_alt && parts.contains(&"backspace") {
        return true;
    }
    if has_ctrl && has_shift && parts.contains(&"escape") {
        return true;
    }
    false
}

/// `org.freedesktop.impl.portal.Settings`
pub struct SettingsPortal {
    pub store: SettingsStore,
}

#[zbus::interface(name = "org.freedesktop.impl.portal.Settings")]
impl SettingsPortal {
    #[zbus(property, name = "version")]
    async fn version(&self) -> u32 {
        2
    }

    async fn read_all(
        &self,
        namespaces: Vec<String>,
    ) -> HashMap<String, HashMap<String, OwnedValue>> {
        self.store.read_all(&namespaces).await
    }

    async fn read(&self, namespace: String, key: String) -> zbus::fdo::Result<OwnedValue> {
        self.store
            .read_key(&namespace, &key)
            .await
            .ok_or_else(|| zbus::fdo::Error::Failed(format!("unknown setting {namespace}.{key}")))
    }

    #[zbus(signal)]
    pub async fn setting_changed(
        emitter: &SignalEmitter<'_>,
        namespace: &str,
        key: &str,
        value: Value<'_>,
    ) -> zbus::Result<()>;
}

/// `org.freedesktop.impl.portal.Screenshot`
pub struct ScreenshotPortal {
    pub conn: Connection,
    pub runtime: PortalRuntime,
}

#[zbus::interface(name = "org.freedesktop.impl.portal.Screenshot")]
impl ScreenshotPortal {
    #[zbus(property, name = "AvailableTargets")]
    async fn available_targets(&self) -> u32 {
        1 | 4
    }

    #[zbus(property, name = "version")]
    async fn version(&self) -> u32 {
        2
    }

    async fn screenshot(
        &self,
        handle: OwnedObjectPath,
        app_id: String,
        parent_window: String,
        options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let Ok((guard, cancel)) = RequestGuard::register(&self.conn, handle).await else {
            return empty_results();
        };

        let result = async {
            if compositor_lock::is_session_locked(self.runtime.ipc_socket.as_deref()).await {
                warn!(%app_id, "Blocked Screenshot portal call while compositor session is locked");
                return empty_results();
            }

            let interactive = opt_bool(&options, "interactive", false);
            let decision = self
                .runtime
                .consent
                .authorize(
                    ConsentRequest {
                        portal: "screenshot".to_string(),
                        app_id: app_id.clone(),
                        parent_window,
                        title: "Allow screenshot capture?".to_string(),
                        body: if app_id.trim().is_empty() {
                            "A desktop application requested a screen capture.".to_string()
                        } else {
                            format!("Application '{app_id}' requested a screen capture.")
                        },
                        interactive,
                    },
                    &cancel,
                )
                .await;

            match decision {
                ConsentDecision::Allowed => {}
                ConsentDecision::Denied | ConsentDecision::Cancelled => {
                    return cancelled_results();
                }
            }

            match self
                .runtime
                .capture
                .capture_screenshot(&app_id, &cancel)
                .await
            {
                Ok(path) => {
                    let uri = path_to_file_uri(&path);
                    let mut out = HashMap::new();
                    out.insert("uri".to_string(), owned(uri));
                    (RESPONSE_SUCCESS, out)
                }
                Err(BackendError::Cancelled) => cancelled_results(),
                Err(err) => {
                    warn!(%app_id, %err, "Screenshot capture unavailable or failed");
                    empty_results()
                }
            }
        }
        .await;

        guard.finish().await;
        result
    }

    async fn pick_color(
        &self,
        handle: OwnedObjectPath,
        app_id: String,
        parent_window: String,
        _options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let Ok((guard, cancel)) = RequestGuard::register(&self.conn, handle).await else {
            return empty_results();
        };

        let result = async {
            if compositor_lock::is_session_locked(self.runtime.ipc_socket.as_deref()).await {
                warn!(%app_id, "Blocked PickColor portal call while compositor session is locked");
                return empty_results();
            }

            let decision = self
                .runtime
                .consent
                .authorize(
                    ConsentRequest {
                        portal: "pick_color".to_string(),
                        app_id: app_id.clone(),
                        parent_window,
                        title: "Allow screen color sampling?".to_string(),
                        body: format!("Application '{app_id}' requested PickColor."),
                        interactive: true,
                    },
                    &cancel,
                )
                .await;

            if decision != ConsentDecision::Allowed {
                return cancelled_results();
            }

            match self.runtime.capture.pick_color(&app_id, &cancel).await {
                Ok(rgb) => {
                    let mut out = HashMap::new();
                    out.insert("color".to_string(), owned(rgb));
                    (RESPONSE_SUCCESS, out)
                }
                Err(BackendError::Cancelled) => cancelled_results(),
                Err(err) => {
                    warn!(%app_id, %err, "PickColor unavailable or failed");
                    empty_results()
                }
            }
        }
        .await;

        guard.finish().await;
        result
    }
}

/// `org.freedesktop.impl.portal.ScreenCast`
pub struct ScreenCastPortal {
    pub conn: Connection,
    pub runtime: PortalRuntime,
}

#[zbus::interface(name = "org.freedesktop.impl.portal.ScreenCast")]
impl ScreenCastPortal {
    #[zbus(property, name = "AvailableSourceTypes")]
    async fn available_source_types(&self) -> u32 {
        1 | 2
    }

    #[zbus(property, name = "AvailableCursorModes")]
    async fn available_cursor_modes(&self) -> u32 {
        1 | 2
    }

    #[zbus(property, name = "version")]
    async fn version(&self) -> u32 {
        4
    }

    async fn create_session(
        &self,
        handle: OwnedObjectPath,
        session_handle: OwnedObjectPath,
        app_id: String,
        _options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let Ok((guard, _cancel)) = RequestGuard::register(&self.conn, handle).await else {
            return empty_results();
        };

        let inserted = self
            .runtime
            .sessions
            .insert(
                &session_handle,
                SessionEntry {
                    app_id: app_id.clone(),
                    kind: SessionKind::ScreenCast(ScreenCastSessionState::default()),
                },
            )
            .await;

        let res = if !inserted {
            empty_results()
        } else {
            let sc_provider = Arc::clone(&self.runtime.screencast);
            let session_obj = PortalSession {
                handle: session_handle.clone(),
                registry: self.runtime.sessions.clone(),
                revoke_hook: Some(Arc::new(move |sid| {
                    sc_provider.revoke_session(sid);
                })),
            };
            if self
                .conn
                .object_server()
                .at(session_handle.as_str(), session_obj)
                .await
                .is_err()
            {
                let _ = self.runtime.sessions.remove(session_handle.as_str()).await;
                empty_results()
            } else {
                debug!(%app_id, session = %session_handle.as_str(), "Created ScreenCast portal session");
                (RESPONSE_SUCCESS, HashMap::new())
            }
        };

        guard.finish().await;
        res
    }

    async fn select_sources(
        &self,
        handle: OwnedObjectPath,
        session_handle: OwnedObjectPath,
        app_id: String,
        options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let Ok((guard, _cancel)) = RequestGuard::register(&self.conn, handle).await else {
            return empty_results();
        };

        let types = opt_u32(&options, "types", 1);
        let multiple = opt_bool(&options, "multiple", false);
        let cursor_mode = opt_u32(&options, "cursor_mode", 1);
        let persist_mode = opt_u32(&options, "persist_mode", 0);

        let updated = self
            .runtime
            .sessions
            .with_entry_mut(session_handle.as_str(), |entry| {
                if entry.app_id != app_id {
                    return false;
                }
                if let SessionKind::ScreenCast(state) = &mut entry.kind {
                    state.source_types = types;
                    state.multiple = multiple;
                    state.cursor_mode = cursor_mode;
                    state.persist_mode = persist_mode;
                    state.selected = true;
                    true
                } else {
                    false
                }
            })
            .await
            .unwrap_or(false);

        guard.finish().await;
        if updated {
            (RESPONSE_SUCCESS, HashMap::new())
        } else {
            empty_results()
        }
    }

    async fn start(
        &self,
        handle: OwnedObjectPath,
        session_handle: OwnedObjectPath,
        app_id: String,
        parent_window: String,
        _options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let Ok((guard, cancel)) = RequestGuard::register(&self.conn, handle).await else {
            return empty_results();
        };

        let result = async {
            if compositor_lock::is_session_locked(self.runtime.ipc_socket.as_deref()).await {
                warn!(%app_id, "Blocked ScreenCast Start while compositor session is locked");
                return empty_results();
            }

            let maybe_state = self
                .runtime
                .sessions
                .with_entry(session_handle.as_str(), |entry| {
                    if entry.app_id != app_id {
                        return None;
                    }
                    match &entry.kind {
                        SessionKind::ScreenCast(s) => Some(s.clone()),
                        SessionKind::GlobalShortcuts(_) => None,
                    }
                })
                .await
                .flatten();

            let Some(sc_state) = maybe_state else {
                warn!(%app_id, session = %session_handle.as_str(), "Rejected ScreenCast Start for unknown/unowned session");
                return empty_results();
            };

            let decision = self
                .runtime
                .consent
                .authorize(
                    ConsentRequest {
                        portal: "screencast".to_string(),
                        app_id: app_id.clone(),
                        parent_window,
                        title: "Allow screen sharing?".to_string(),
                        body: format!("Application '{app_id}' requested ScreenCast access."),
                        interactive: true,
                    },
                    &cancel,
                )
                .await;

            if decision != ConsentDecision::Allowed {
                return cancelled_results();
            }

            match self
                .runtime
                .screencast
                .start_streams(session_handle.as_str(), &sc_state, &cancel)
                .await
            {
                Ok(streams) => {
                    let ids: Vec<u32> = streams.iter().map(|s| s.node_id).collect();
                    let still_active = self
                        .runtime
                        .sessions
                        .with_entry_mut(session_handle.as_str(), |entry| {
                            if let SessionKind::ScreenCast(s) = &mut entry.kind {
                                s.started = true;
                                s.active_stream_ids = ids;
                                true
                            } else {
                                false
                            }
                        })
                        .await
                        .unwrap_or(false);
                    if !still_active {
                        self.runtime.screencast.revoke_session(session_handle.as_str());
                        return cancelled_results();
                    }

                    let wire_streams: Vec<(u32, HashMap<String, OwnedValue>)> = streams
                        .into_iter()
                        .map(|s| {
                            let mut props = HashMap::new();
                            props.insert("source_type".to_string(), owned(s.source_type));
                            if let Some((w, h)) = s.size {
                                props.insert("size".to_string(), owned((w, h)));
                            }
                            (s.node_id, props)
                        })
                        .collect();

                    let mut out = HashMap::new();
                    out.insert("streams".to_string(), owned(wire_streams));
                    (RESPONSE_SUCCESS, out)
                }
                Err(BackendError::Cancelled) => cancelled_results(),
                Err(err) => {
                    warn!(%app_id, %err, "ScreenCast start failed or unsupported");
                    empty_results()
                }
            }
        }
        .await;

        guard.finish().await;
        result
    }
}

/// `org.freedesktop.impl.portal.FileChooser`
pub struct FileChooserPortal {
    pub conn: Connection,
    pub runtime: PortalRuntime,
}

impl FileChooserPortal {
    async fn handle_choose(
        &self,
        mode: FileChooserMode,
        handle: OwnedObjectPath,
        app_id: String,
        title: String,
        options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let Ok((guard, cancel)) = RequestGuard::register(&self.conn, handle).await else {
            return empty_results();
        };

        let req = FileChooserRequest {
            mode,
            app_id: app_id.clone(),
            title,
            multiple: opt_bool(&options, "multiple", false),
            directory: opt_bool(&options, "directory", false),
            current_name: opt_string(&options, "current_name"),
            current_folder: opt_cstr_path(&options, "current_folder"),
        };

        let result = match self.runtime.file_chooser.choose(req, &cancel).await {
            Ok(paths) => {
                let uris: Vec<String> = paths.iter().map(|p| path_to_file_uri(p)).collect();
                let mut out = HashMap::new();
                out.insert("uris".to_string(), owned(uris));
                (RESPONSE_SUCCESS, out)
            }
            Err(BackendError::Cancelled) => cancelled_results(),
            Err(err) => {
                warn!(%app_id, %err, "FileChooser backend failed or unavailable");
                empty_results()
            }
        };

        guard.finish().await;
        result
    }
}

#[zbus::interface(name = "org.freedesktop.impl.portal.FileChooser")]
impl FileChooserPortal {
    async fn open_file(
        &self,
        handle: OwnedObjectPath,
        app_id: String,
        _parent_window: String,
        title: String,
        options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        self.handle_choose(FileChooserMode::OpenFile, handle, app_id, title, options)
            .await
    }

    async fn save_file(
        &self,
        handle: OwnedObjectPath,
        app_id: String,
        _parent_window: String,
        title: String,
        options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        self.handle_choose(FileChooserMode::SaveFile, handle, app_id, title, options)
            .await
    }

    async fn save_files(
        &self,
        handle: OwnedObjectPath,
        app_id: String,
        _parent_window: String,
        title: String,
        options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        self.handle_choose(FileChooserMode::SaveFiles, handle, app_id, title, options)
            .await
    }
}

/// `org.freedesktop.impl.portal.GlobalShortcuts`
pub struct GlobalShortcutsPortal {
    pub conn: Connection,
    pub runtime: PortalRuntime,
}

#[zbus::interface(name = "org.freedesktop.impl.portal.GlobalShortcuts")]
impl GlobalShortcutsPortal {
    #[zbus(property, name = "version")]
    async fn version(&self) -> u32 {
        2
    }

    async fn create_session(
        &self,
        handle: OwnedObjectPath,
        session_handle: OwnedObjectPath,
        app_id: String,
        _options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let Ok((guard, _cancel)) = RequestGuard::register(&self.conn, handle).await else {
            return empty_results();
        };

        let inserted = self
            .runtime
            .sessions
            .insert(
                &session_handle,
                SessionEntry {
                    app_id: app_id.clone(),
                    kind: SessionKind::GlobalShortcuts(GlobalShortcutsSessionState::default()),
                },
            )
            .await;

        let res = if !inserted {
            empty_results()
        } else {
            let session_obj = PortalSession {
                handle: session_handle.clone(),
                registry: self.runtime.sessions.clone(),
                revoke_hook: None,
            };
            if self
                .conn
                .object_server()
                .at(session_handle.as_str(), session_obj)
                .await
                .is_err()
            {
                let _ = self.runtime.sessions.remove(session_handle.as_str()).await;
                empty_results()
            } else {
                (RESPONSE_SUCCESS, HashMap::new())
            }
        };

        guard.finish().await;
        res
    }

    async fn bind_shortcuts(
        &self,
        handle: OwnedObjectPath,
        session_handle: OwnedObjectPath,
        shortcuts: Vec<(String, HashMap<String, OwnedValue>)>,
        _parent_window: String,
        _options: HashMap<String, OwnedValue>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let Ok((guard, _cancel)) = RequestGuard::register(&self.conn, handle).await else {
            return empty_results();
        };

        let mut parsed = Vec::with_capacity(shortcuts.len());
        let mut rejected_reserved = false;
        for (id, meta) in shortcuts {
            let preferred_trigger = opt_string(&meta, "preferred_trigger").unwrap_or_default();
            if is_reserved_compositor_trigger(&preferred_trigger) {
                warn!(%id, %preferred_trigger, "Rejected GlobalShortcuts binding targeting reserved compositor security shortcut");
                rejected_reserved = true;
                break;
            }
            let description = opt_string(&meta, "description").unwrap_or_else(|| id.clone());
            parsed.push(ShortcutBinding {
                id,
                description,
                preferred_trigger,
            });
        }

        let res = if rejected_reserved {
            empty_results()
        } else {
            let updated = self
                .runtime
                .sessions
                .with_entry_mut(session_handle.as_str(), |entry| {
                    if let SessionKind::GlobalShortcuts(state) = &mut entry.kind {
                        state.bindings = parsed.clone();
                        true
                    } else {
                        false
                    }
                })
                .await
                .unwrap_or(false);

            if !updated {
                empty_results()
            } else {
                let wire = encode_shortcuts_wire(&parsed);
                let _ = Self::shortcuts_changed(
                    &emitter,
                    session_handle.clone(),
                    encode_shortcuts_wire(&parsed),
                )
                .await;
                let mut out = HashMap::new();
                out.insert("shortcuts".to_string(), owned(wire));
                (RESPONSE_SUCCESS, out)
            }
        };

        guard.finish().await;
        res
    }

    async fn list_shortcuts(
        &self,
        handle: OwnedObjectPath,
        session_handle: OwnedObjectPath,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let Ok((guard, _cancel)) = RequestGuard::register(&self.conn, handle).await else {
            return empty_results();
        };

        let res = match self
            .runtime
            .sessions
            .with_entry(session_handle.as_str(), |entry| match &entry.kind {
                SessionKind::GlobalShortcuts(s) => Some(s.bindings.clone()),
                SessionKind::ScreenCast(_) => None,
            })
            .await
            .flatten()
        {
            Some(bindings) => {
                let mut out = HashMap::new();
                out.insert(
                    "shortcuts".to_string(),
                    owned(encode_shortcuts_wire(&bindings)),
                );
                (RESPONSE_SUCCESS, out)
            }
            None => empty_results(),
        };

        guard.finish().await;
        res
    }

    async fn configure_shortcuts(
        &self,
        session_handle: OwnedObjectPath,
        _parent_window: String,
        _options: HashMap<String, OwnedValue>,
    ) {
        debug!(session = %session_handle.as_str(), "ConfigureShortcuts delegated to veyra-settings / session policy");
    }

    #[zbus(signal)]
    pub async fn activated(
        emitter: &SignalEmitter<'_>,
        session_handle: OwnedObjectPath,
        shortcut_id: &str,
        timestamp: u64,
        options: HashMap<String, Value<'_>>,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    pub async fn deactivated(
        emitter: &SignalEmitter<'_>,
        session_handle: OwnedObjectPath,
        shortcut_id: &str,
        timestamp: u64,
        options: HashMap<String, Value<'_>>,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    pub async fn shortcuts_changed(
        emitter: &SignalEmitter<'_>,
        session_handle: OwnedObjectPath,
        shortcuts: Vec<(String, HashMap<String, OwnedValue>)>,
    ) -> zbus::Result<()>;
}

fn encode_shortcuts_wire(
    bindings: &[ShortcutBinding],
) -> Vec<(String, HashMap<String, OwnedValue>)> {
    bindings
        .iter()
        .map(|b| {
            let mut props = HashMap::new();
            props.insert("description".to_string(), owned(b.description.clone()));
            props.insert(
                "trigger_description".to_string(),
                owned(b.preferred_trigger.clone()),
            );
            (b.id.clone(), props)
        })
        .collect()
}

/// `org.freedesktop.impl.portal.Access`
pub struct AccessPortal {
    pub conn: Connection,
    pub runtime: PortalRuntime,
}

#[zbus::interface(name = "org.freedesktop.impl.portal.Access")]
impl AccessPortal {
    #[allow(clippy::too_many_arguments)]
    async fn access_dialog(
        &self,
        handle: OwnedObjectPath,
        app_id: String,
        parent_window: String,
        title: String,
        subtitle: String,
        body: String,
        _options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let Ok((guard, cancel)) = RequestGuard::register(&self.conn, handle).await else {
            return empty_results();
        };

        let full_body = if subtitle.is_empty() {
            body
        } else {
            format!("{subtitle}\n{body}")
        };

        let decision = self
            .runtime
            .consent
            .authorize(
                ConsentRequest {
                    portal: "access".to_string(),
                    app_id,
                    parent_window,
                    title,
                    body: full_body,
                    interactive: true,
                },
                &cancel,
            )
            .await;

        guard.finish().await;
        match decision {
            ConsentDecision::Allowed => (RESPONSE_SUCCESS, HashMap::new()),
            ConsentDecision::Denied | ConsentDecision::Cancelled => cancelled_results(),
        }
    }
}

/// `org.freedesktop.impl.portal.AppChooser`
pub struct AppChooserPortal {
    pub conn: Connection,
    pub runtime: PortalRuntime,
}

#[zbus::interface(name = "org.freedesktop.impl.portal.AppChooser")]
impl AppChooserPortal {
    #[zbus(property, name = "version")]
    async fn version(&self) -> u32 {
        2
    }

    async fn choose_application(
        &self,
        handle: OwnedObjectPath,
        app_id: String,
        parent_window: String,
        choices: Vec<String>,
        options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let Ok((guard, cancel)) = RequestGuard::register(&self.conn, handle).await else {
            return empty_results();
        };

        let result = async {
            if compositor_lock::is_session_locked(self.runtime.ipc_socket.as_deref()).await {
                warn!(%app_id, "Blocked AppChooser portal call while compositor session is locked");
                return empty_results();
            }

            let req = AppChooserRequest {
                app_id: app_id.clone(),
                parent_window,
                choices,
                last_choice: opt_string(&options, "last_choice"),
                content_type: opt_string(&options, "content_type"),
                filename: opt_string(&options, "filename"),
            };

            match self.runtime.app_chooser.choose_application(req, &cancel).await {
                Ok(choice) => {
                    let mut out = HashMap::new();
                    out.insert("choice".to_string(), owned(choice));
                    (RESPONSE_SUCCESS, out)
                }
                Err(BackendError::Cancelled) => cancelled_results(),
                Err(err) => {
                    warn!(%app_id, %err, "AppChooser backend failed or unavailable");
                    empty_results()
                }
            }
        }
        .await;

        guard.finish().await;
        result
    }

    async fn update_choices(&self, _handle: OwnedObjectPath, _choices: Vec<String>) {}
}

/// Register all 7 portal interfaces at `/org/freedesktop/portal/desktop`, claim the
/// `org.freedesktop.impl.portal.desktop.veyra` well-known name, and run settings sync.
pub async fn register_portal_server(
    conn: &Connection,
    runtime: PortalRuntime,
    replace_name: bool,
) -> zbus::Result<()> {
    let server = conn.object_server();
    server
        .at(
            PORTAL_OBJECT_PATH,
            SettingsPortal {
                store: runtime.settings.clone(),
            },
        )
        .await?;
    server
        .at(
            PORTAL_OBJECT_PATH,
            ScreenshotPortal {
                conn: conn.clone(),
                runtime: runtime.clone(),
            },
        )
        .await?;
    server
        .at(
            PORTAL_OBJECT_PATH,
            ScreenCastPortal {
                conn: conn.clone(),
                runtime: runtime.clone(),
            },
        )
        .await?;
    server
        .at(
            PORTAL_OBJECT_PATH,
            FileChooserPortal {
                conn: conn.clone(),
                runtime: runtime.clone(),
            },
        )
        .await?;
    server
        .at(
            PORTAL_OBJECT_PATH,
            GlobalShortcutsPortal {
                conn: conn.clone(),
                runtime: runtime.clone(),
            },
        )
        .await?;
    server
        .at(
            PORTAL_OBJECT_PATH,
            AppChooserPortal {
                conn: conn.clone(),
                runtime: runtime.clone(),
            },
        )
        .await?;
    server
        .at(
            PORTAL_OBJECT_PATH,
            AccessPortal {
                conn: conn.clone(),
                runtime,
            },
        )
        .await?;

    if replace_name {
        use zbus::fdo::RequestNameFlags;
        conn.request_name_with_flags(
            PORTAL_BUS_NAME,
            RequestNameFlags::AllowReplacement | RequestNameFlags::ReplaceExisting,
        )
        .await?;
    } else {
        conn.request_name(PORTAL_BUS_NAME).await?;
    }

    info!(
        bus = PORTAL_BUS_NAME,
        path = PORTAL_OBJECT_PATH,
        "Registered all org.freedesktop.impl.portal.* interfaces"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::is_reserved_compositor_trigger;

    #[test]
    fn detects_reserved_lock_and_panic_shortcuts() {
        assert!(is_reserved_compositor_trigger("Super+L"));
        assert!(is_reserved_compositor_trigger("Super+Q"));
        assert!(is_reserved_compositor_trigger("<Super>l"));
        assert!(is_reserved_compositor_trigger("Super+Escape"));
        assert!(is_reserved_compositor_trigger("Ctrl+Alt+BackSpace"));
        assert!(is_reserved_compositor_trigger("Ctrl+Shift+Escape"));
        assert!(!is_reserved_compositor_trigger("Super+Shift+M"));
        assert!(!is_reserved_compositor_trigger("Ctrl+K"));
    }
}
