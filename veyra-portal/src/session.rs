//! Dynamic `org.freedesktop.impl.portal.Session` objects and ownership registry.

use std::{collections::HashMap, sync::Arc};

use tokio::sync::RwLock;
use zbus::{interface, object_server::SignalEmitter, zvariant::OwnedObjectPath};

#[derive(Debug, Clone, Default)]
pub struct ScreenCastSessionState {
    pub source_types: u32,
    pub multiple: bool,
    pub cursor_mode: u32,
    pub persist_mode: u32,
    pub selected: bool,
    pub started: bool,
    pub active_stream_ids: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutBinding {
    pub id: String,
    pub description: String,
    pub preferred_trigger: String,
}

#[derive(Debug, Clone, Default)]
pub struct GlobalShortcutsSessionState {
    pub bindings: Vec<ShortcutBinding>,
}

#[derive(Debug, Clone)]
pub enum SessionKind {
    ScreenCast(ScreenCastSessionState),
    GlobalShortcuts(GlobalShortcutsSessionState),
}

#[derive(Debug, Clone)]
pub struct SessionEntry {
    pub app_id: String,
    pub kind: SessionKind,
}

/// Thread-safe registry tracking active `ScreenCast` and `GlobalShortcuts` sessions.
#[derive(Debug, Clone, Default)]
pub struct SessionRegistry {
    inner: Arc<RwLock<HashMap<String, SessionEntry>>>,
}

impl SessionRegistry {
    pub async fn insert(&self, handle: &OwnedObjectPath, entry: SessionEntry) -> bool {
        let mut guard = self.inner.write().await;
        let key = handle.as_str().to_string();
        if guard.contains_key(&key) {
            return false;
        }
        guard.insert(key, entry);
        true
    }

    pub async fn remove(&self, handle: &str) -> Option<SessionEntry> {
        self.inner.write().await.remove(handle)
    }

    pub async fn with_entry_mut<F, R>(&self, handle: &str, f: F) -> Option<R>
    where
        F: FnOnce(&mut SessionEntry) -> R,
    {
        let mut guard = self.inner.write().await;
        guard.get_mut(handle).map(f)
    }

    pub async fn with_entry<F, R>(&self, handle: &str, f: F) -> Option<R>
    where
        F: FnOnce(&SessionEntry) -> R,
    {
        let guard = self.inner.read().await;
        guard.get(handle).map(f)
    }
}

/// Callback invoked when `Session.Close()` revokes an active session.
pub type RevokeHook = Arc<dyn Fn(&str) + Send + Sync>;

/// Dynamic D-Bus `org.freedesktop.impl.portal.Session` exported at `session_handle`.
pub struct PortalSession {
    pub handle: OwnedObjectPath,
    pub registry: SessionRegistry,
    pub revoke_hook: Option<RevokeHook>,
}

#[interface(name = "org.freedesktop.impl.portal.Session")]
impl PortalSession {
    #[zbus(property, name = "version")]
    async fn version(&self) -> u32 {
        1
    }

    async fn close(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        #[zbus(object_server)] server: &zbus::ObjectServer,
    ) {
        let removed = self.registry.remove(self.handle.as_str()).await;
        if removed.is_some()
            && let Some(hook) = &self.revoke_hook
        {
            hook(self.handle.as_str());
        }
        let _ = Self::closed(&emitter).await;
        let _ = server.remove::<Self, _>(self.handle.as_str()).await;
    }

    #[zbus(signal)]
    async fn closed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}
