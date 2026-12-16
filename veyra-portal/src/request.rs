//! Dynamic per-call `org.freedesktop.impl.portal.Request` export and cancellation token.

use std::sync::Arc;

use tokio::sync::watch;
use zbus::{Connection, interface, zvariant::OwnedObjectPath};

/// Cooperative cancellation token driven by `org.freedesktop.impl.portal.Request.Close()`.
#[derive(Debug, Clone)]
pub struct CancelToken {
    rx: watch::Receiver<bool>,
    tx: Arc<watch::Sender<bool>>,
}

impl CancelToken {
    pub fn new() -> Self {
        let (tx, rx) = watch::channel(false);
        Self {
            rx,
            tx: Arc::new(tx),
        }
    }

    pub fn is_cancelled(&self) -> bool {
        *self.rx.borrow()
    }

    pub fn cancel(&self) {
        let _ = self.tx.send(true);
    }

    pub async fn cancelled(&self) {
        let mut rx = self.rx.clone();
        if *rx.borrow() {
            return;
        }
        while rx.changed().await.is_ok() {
            if *rx.borrow() {
                return;
            }
        }
    }
}

impl Default for CancelToken {
    fn default() -> Self {
        Self::new()
    }
}

/// Dynamic D-Bus object exported at a portal call's `handle` path.
pub struct PortalRequest {
    cancel: Arc<watch::Sender<bool>>,
}

#[interface(name = "org.freedesktop.impl.portal.Request")]
impl PortalRequest {
    async fn close(&self) {
        let _ = self.cancel.send(true);
    }
}

/// Registers `PortalRequest` at `handle` on the D-Bus object server and removes it on finish.
pub struct RequestGuard {
    conn: Connection,
    handle: OwnedObjectPath,
}

impl RequestGuard {
    pub async fn register(
        conn: &Connection,
        handle: OwnedObjectPath,
    ) -> zbus::Result<(Self, CancelToken)> {
        let token = CancelToken::new();
        let iface = PortalRequest {
            cancel: Arc::clone(&token.tx),
        };
        conn.object_server().at(handle.as_str(), iface).await?;
        Ok((
            Self {
                conn: conn.clone(),
                handle,
            },
            token,
        ))
    }

    pub async fn finish(self) {
        let _ = self
            .conn
            .object_server()
            .remove::<PortalRequest, _>(self.handle.as_str())
            .await;
    }
}
