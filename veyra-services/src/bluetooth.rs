//! BlueZ system-bus `org.bluez.Agent1`, deterministic multi-controller
//! supervisor, and atomic Pair + Bond + Trust + Connect coordinator.

use std::{collections::HashMap, time::Duration};

use serde::Serialize;
use serde_json::{Value as JsonValue, json};
use tokio::{
    task::JoinHandle,
    time::{sleep, timeout},
};
use tracing::{debug, info, warn};
use zbus::{
    Connection, Proxy, interface,
    zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value},
};

use crate::state::{ServiceEvent, ServiceState};

const BLUEZ_BUS: &str = "org.bluez";
const BLUEZ_ROOT: &str = "/";
const BLUEZ_AGENT_MANAGER_PATH: &str = "/org/bluez";
const BLUEZ_AGENT_MANAGER_IFACE: &str = "org.bluez.AgentManager1";
const BLUEZ_ADAPTER_IFACE: &str = "org.bluez.Adapter1";
const BLUEZ_DEVICE_IFACE: &str = "org.bluez.Device1";
const DBUS_PROPS_IFACE: &str = "org.freedesktop.DBus.Properties";
const DBUS_OBJMGR_IFACE: &str = "org.freedesktop.DBus.ObjectManager";
const AGENT_PATH: &str = "/org/veyra/BluetoothAgent";

type ManagedObjects = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AdapterInfo {
    pub dbus_path: String,
    pub adapter_id: String,
    pub address: String,
    pub name: String,
    pub powered: bool,
    pub pairable: bool,
    pub connectable: bool,
    pub discoverable: bool,
    pub discovering: bool,
    pub paired_count: usize,
    pub connected_count: usize,
    pub selected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeviceInfo {
    pub dbus_path: String,
    pub adapter_path: String,
    pub address: String,
    pub name: String,
    pub paired: bool,
    pub bonded: bool,
    pub trusted: bool,
    pub blocked: bool,
    pub connected: bool,
    pub services_resolved: bool,
}

#[derive(Debug, Clone, Default)]
pub struct BluezSnapshot {
    pub adapters: Vec<AdapterInfo>,
    pub devices: Vec<DeviceInfo>,
}

/// System D-Bus `org.bluez.Agent1` implementation exported at `/org/veyra/BluetoothAgent`.
pub struct BluetoothAgent {
    sys_conn: Connection,
}

#[interface(name = "org.bluez.Agent1")]
impl BluetoothAgent {
    async fn release(&self) {
        debug!("org.bluez.Agent1 released by bluetoothd");
    }

    async fn request_pin_code(&self, device: OwnedObjectPath) -> zbus::fdo::Result<String> {
        info!(device = %device, "BlueZ Agent1 RequestPinCode -> returning default 0000");
        let _ = set_dbus_prop(
            &self.sys_conn,
            device.as_str(),
            BLUEZ_DEVICE_IFACE,
            "Trusted",
            Value::Bool(true),
        )
        .await;
        Ok("0000".to_string())
    }

    async fn display_pin_code(&self, device: OwnedObjectPath, pincode: &str) {
        info!(device = %device, %pincode, "BlueZ Agent1 DisplayPinCode");
        let _ = set_dbus_prop(
            &self.sys_conn,
            device.as_str(),
            BLUEZ_DEVICE_IFACE,
            "Trusted",
            Value::Bool(true),
        )
        .await;
    }

    async fn request_passkey(&self, device: OwnedObjectPath) -> zbus::fdo::Result<u32> {
        info!(device = %device, "BlueZ Agent1 RequestPasskey -> returning 0");
        let _ = set_dbus_prop(
            &self.sys_conn,
            device.as_str(),
            BLUEZ_DEVICE_IFACE,
            "Trusted",
            Value::Bool(true),
        )
        .await;
        Ok(0)
    }

    async fn display_passkey(&self, device: OwnedObjectPath, passkey: u32, entered: u16) {
        info!(device = %device, passkey, entered, "BlueZ Agent1 DisplayPasskey");
    }

    async fn request_confirmation(
        &self,
        device: OwnedObjectPath,
        passkey: u32,
    ) -> zbus::fdo::Result<()> {
        info!(
            device = %device,
            passkey,
            "BlueZ Agent1 RequestConfirmation -> auto-confirming SSP pairing"
        );
        let _ = set_dbus_prop(
            &self.sys_conn,
            device.as_str(),
            BLUEZ_DEVICE_IFACE,
            "Trusted",
            Value::Bool(true),
        )
        .await;
        Ok(())
    }

    async fn request_authorization(&self, device: OwnedObjectPath) -> zbus::fdo::Result<()> {
        info!(device = %device, "BlueZ Agent1 RequestAuthorization -> accepting");
        let _ = set_dbus_prop(
            &self.sys_conn,
            device.as_str(),
            BLUEZ_DEVICE_IFACE,
            "Trusted",
            Value::Bool(true),
        )
        .await;
        Ok(())
    }

    async fn authorize_service(
        &self,
        device: OwnedObjectPath,
        uuid: &str,
    ) -> zbus::fdo::Result<()> {
        debug!(device = %device, %uuid, "BlueZ Agent1 AuthorizeService -> accepting");
        let _ = set_dbus_prop(
            &self.sys_conn,
            device.as_str(),
            BLUEZ_DEVICE_IFACE,
            "Trusted",
            Value::Bool(true),
        )
        .await;
        Ok(())
    }

    async fn cancel(&self) {
        debug!("BlueZ Agent1 Cancel");
    }
}

fn prop_bool(map: &HashMap<String, OwnedValue>, key: &str) -> Option<bool> {
    match map.get(key).map(|v| &**v) {
        Some(Value::Bool(b)) => Some(*b),
        _ => None,
    }
}

fn prop_str(map: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    match map.get(key).map(|v| &**v) {
        Some(Value::Str(s)) => Some(s.as_str().to_string()),
        _ => None,
    }
}

fn prop_object_path(map: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    match map.get(key).map(|v| &**v) {
        Some(Value::ObjectPath(p)) => Some(p.as_str().to_string()),
        _ => None,
    }
}

/// Parse BlueZ `ObjectManager.GetManagedObjects` into sorted adapters and devices.
pub fn parse_managed_objects(objects: &ManagedObjects) -> BluezSnapshot {
    let mut adapters: Vec<AdapterInfo> = Vec::new();
    let mut devices: Vec<DeviceInfo> = Vec::new();

    for (path, ifaces) in objects {
        let dbus_path = path.as_str().to_string();
        if let Some(props) = ifaces.get(BLUEZ_ADAPTER_IFACE) {
            let adapter_id = dbus_path
                .rsplit('/')
                .next()
                .unwrap_or(dbus_path.as_str())
                .to_string();
            let address = prop_str(props, "Address")
                .unwrap_or_default()
                .to_ascii_uppercase();
            let alias = prop_str(props, "Alias").unwrap_or_default();
            let raw_name = prop_str(props, "Name").unwrap_or_default();
            let name = if !alias.trim().is_empty() {
                alias
            } else if !raw_name.trim().is_empty() {
                raw_name
            } else {
                adapter_id.clone()
            };
            let powered = prop_bool(props, "Powered").unwrap_or(false);
            let pairable = prop_bool(props, "Pairable").unwrap_or(false);
            let connectable = prop_bool(props, "Connectable").unwrap_or(powered);
            let discoverable = prop_bool(props, "Discoverable").unwrap_or(false);
            let discovering = prop_bool(props, "Discovering").unwrap_or(false);

            adapters.push(AdapterInfo {
                dbus_path,
                adapter_id,
                address,
                name,
                powered,
                pairable,
                connectable,
                discoverable,
                discovering,
                paired_count: 0,
                connected_count: 0,
                selected: false,
            });
        } else if let Some(props) = ifaces.get(BLUEZ_DEVICE_IFACE) {
            let adapter_path = prop_object_path(props, "Adapter").unwrap_or_default();
            let address = prop_str(props, "Address")
                .unwrap_or_default()
                .to_ascii_uppercase();
            let alias = prop_str(props, "Alias").unwrap_or_default();
            let raw_name = prop_str(props, "Name").unwrap_or_default();
            let name = if !alias.trim().is_empty() {
                alias
            } else if !raw_name.trim().is_empty() {
                raw_name
            } else {
                address.clone()
            };
            devices.push(DeviceInfo {
                dbus_path,
                adapter_path,
                address,
                name,
                paired: prop_bool(props, "Paired").unwrap_or(false),
                bonded: prop_bool(props, "Bonded").unwrap_or(false),
                trusted: prop_bool(props, "Trusted").unwrap_or(false),
                blocked: prop_bool(props, "Blocked").unwrap_or(false),
                connected: prop_bool(props, "Connected").unwrap_or(false),
                services_resolved: prop_bool(props, "ServicesResolved").unwrap_or(false),
            });
        }
    }

    adapters.sort_by(|a, b| a.dbus_path.cmp(&b.dbus_path));
    devices.sort_by(|a, b| a.dbus_path.cmp(&b.dbus_path));

    for dev in &devices {
        if let Some(adp) = adapters.iter_mut().find(|a| a.dbus_path == dev.adapter_path) {
            if dev.paired || dev.bonded || dev.trusted {
                adp.paired_count += 1;
            }
            if dev.connected {
                adp.connected_count += 1;
            }
        }
    }

    BluezSnapshot { adapters, devices }
}

/// Deterministically choose the active controller index:
/// 1. Explicit configured MAC (case-insensitive) if present.
/// 2. Controller with active connected devices (highest connected, then paired).
/// 3. Controller with saved/paired/bonded devices (highest paired).
/// 4. First powered controller, else index 0.
pub fn choose_preferred_adapter_index(
    adapters: &[AdapterInfo],
    configured_mac: &str,
) -> Option<usize> {
    if adapters.is_empty() {
        return None;
    }

    let trimmed = configured_mac.trim();
    if !trimmed.is_empty()
        && !trimmed.eq_ignore_ascii_case("auto")
        && let Some(idx) = adapters
            .iter()
            .position(|a| a.address.eq_ignore_ascii_case(trimmed))
    {
        return Some(idx);
    }

    if let Some((idx, _)) = adapters
        .iter()
        .enumerate()
        .filter(|(_, a)| a.connected_count > 0)
        .max_by_key(|(idx, a)| (a.connected_count, a.paired_count, std::cmp::Reverse(*idx)))
    {
        return Some(idx);
    }

    if let Some((idx, _)) = adapters
        .iter()
        .enumerate()
        .filter(|(_, a)| a.paired_count > 0)
        .max_by_key(|(idx, a)| (a.paired_count, std::cmp::Reverse(*idx)))
    {
        return Some(idx);
    }

    adapters.iter().position(|a| a.powered).or(Some(0))
}

async fn set_dbus_prop(
    conn: &Connection,
    path: &str,
    iface: &str,
    prop: &str,
    value: Value<'_>,
) -> Result<(), String> {
    conn.call_method(
        Some(BLUEZ_BUS),
        path,
        Some(DBUS_PROPS_IFACE),
        "Set",
        &(iface, prop, value),
    )
    .await
    .map(|_| ())
    .map_err(|e| format!("Set {iface}.{prop} on {path} failed: {e}"))
}

async fn get_dbus_prop(
    conn: &Connection,
    path: &str,
    iface: &str,
    prop: &str,
) -> Result<OwnedValue, String> {
    let reply = conn
        .call_method(
            Some(BLUEZ_BUS),
            path,
            Some(DBUS_PROPS_IFACE),
            "Get",
            &(iface, prop),
        )
        .await
        .map_err(|e| format!("Get {iface}.{prop} on {path} failed: {e}"))?;
    reply
        .body()
        .deserialize::<OwnedValue>()
        .map_err(|e| format!("Decode {iface}.{prop} on {path} failed: {e}"))
}

async fn get_bool_prop(conn: &Connection, path: &str, iface: &str, prop: &str) -> Option<bool> {
    let val = get_dbus_prop(conn, path, iface, prop).await.ok()?;
    match &*val {
        Value::Bool(b) => Some(*b),
        _ => None,
    }
}

async fn get_path_prop(conn: &Connection, path: &str, iface: &str, prop: &str) -> Option<String> {
    let val = get_dbus_prop(conn, path, iface, prop).await.ok()?;
    match &*val {
        Value::ObjectPath(p) => Some(p.as_str().to_string()),
        _ => None,
    }
}

async fn fetch_snapshot(conn: &Connection) -> Result<BluezSnapshot, String> {
    let reply = conn
        .call_method(
            Some(BLUEZ_BUS),
            BLUEZ_ROOT,
            Some(DBUS_OBJMGR_IFACE),
            "GetManagedObjects",
            &(),
        )
        .await
        .map_err(|e| format!("org.bluez GetManagedObjects failed: {e}"))?;
    let objects: ManagedObjects = reply
        .body()
        .deserialize()
        .map_err(|e| format!("Failed decoding org.bluez GetManagedObjects: {e}"))?;
    Ok(parse_managed_objects(&objects))
}

async fn ensure_adapter_ready(conn: &Connection, adapter_path: &str) -> Result<(), String> {
    set_dbus_prop(
        conn,
        adapter_path,
        BLUEZ_ADAPTER_IFACE,
        "Powered",
        Value::Bool(true),
    )
    .await?;
    if let Err(err) = set_dbus_prop(
        conn,
        adapter_path,
        BLUEZ_ADAPTER_IFACE,
        "PairableTimeout",
        Value::U32(0),
    )
    .await
    {
        debug!(adapter = adapter_path, %err, "Setting PairableTimeout=0 skipped");
    }
    set_dbus_prop(
        conn,
        adapter_path,
        BLUEZ_ADAPTER_IFACE,
        "Pairable",
        Value::Bool(true),
    )
    .await?;
    if let Err(err) = set_dbus_prop(
        conn,
        adapter_path,
        BLUEZ_ADAPTER_IFACE,
        "Connectable",
        Value::Bool(true),
    )
    .await
    {
        debug!(adapter = adapter_path, %err, "Setting Connectable=true skipped");
    }
    Ok(())
}

async fn stop_discovery_if_active(conn: &Connection, adapter_path: &str) {
    if get_bool_prop(conn, adapter_path, BLUEZ_ADAPTER_IFACE, "Discovering")
        .await
        .unwrap_or(false)
    {
        let _ = conn
            .call_method(
                Some(BLUEZ_BUS),
                adapter_path,
                Some(BLUEZ_ADAPTER_IFACE),
                "StopDiscovery",
                &(),
            )
            .await;
    }
}

async fn register_default_agent(conn: &Connection) -> Result<(), String> {
    let agent_path = ObjectPath::from_static_str_unchecked(AGENT_PATH);
    let reg_res = conn
        .call_method(
            Some(BLUEZ_BUS),
            BLUEZ_AGENT_MANAGER_PATH,
            Some(BLUEZ_AGENT_MANAGER_IFACE),
            "RegisterAgent",
            &(&agent_path, "KeyboardDisplay"),
        )
        .await;
    if let Err(err) = reg_res {
        let msg = err.to_string();
        if !msg.contains("AlreadyExists") {
            return Err(format!("RegisterAgent failed: {msg}"));
        }
    }

    conn.call_method(
        Some(BLUEZ_BUS),
        BLUEZ_AGENT_MANAGER_PATH,
        Some(BLUEZ_AGENT_MANAGER_IFACE),
        "RequestDefaultAgent",
        &(&agent_path,),
    )
    .await
    .map_err(|e| format!("RequestDefaultAgent failed: {e}"))?;

    info!(path = AGENT_PATH, "Registered default BlueZ org.bluez.Agent1");
    Ok(())
}

async fn configured_adapter_mac(state: &ServiceState) -> String {
    let guard = state.inner.read().await;
    guard.applied_config.services.bluetooth_adapter.clone()
}

/// Reconcile adapter power, `Pairable=true`, `Connectable=true`, and saved device trust/reconnect.
pub async fn reconcile_bluetooth(
    conn: &Connection,
    configured_mac: &str,
    force_power: Option<bool>,
    attempt_reconnect: bool,
) -> Result<BluezSnapshot, String> {
    let snap = fetch_snapshot(conn).await?;
    if snap.adapters.is_empty() {
        return Ok(snap);
    }

    let preferred_idx = choose_preferred_adapter_index(&snap.adapters, configured_mac);
    let explicit_match = {
        let trimmed = configured_mac.trim();
        !trimmed.is_empty()
            && !trimmed.eq_ignore_ascii_case("auto")
            && snap
                .adapters
                .iter()
                .any(|a| a.address.eq_ignore_ascii_case(trimmed))
    };

    if force_power == Some(false) {
        for adp in &snap.adapters {
            if adp.discovering {
                stop_discovery_if_active(conn, &adp.dbus_path).await;
            }
            if adp.powered
                && let Err(err) = set_dbus_prop(
                    conn,
                    &adp.dbus_path,
                    BLUEZ_ADAPTER_IFACE,
                    "Powered",
                    Value::Bool(false),
                )
                .await
            {
                warn!(adapter = %adp.dbus_path, %err, "Failed powering off Bluetooth adapter");
            }
        }
        return fetch_snapshot(conn).await;
    }

    let any_powered = snap.adapters.iter().any(|a| a.powered);
    let should_enable = force_power == Some(true) || any_powered;
    if !should_enable {
        return Ok(snap);
    }

    for (idx, adp) in snap.adapters.iter().enumerate() {
        let is_preferred = preferred_idx == Some(idx);
        let should_power_this = if explicit_match {
            is_preferred || adp.connected_count > 0
        } else {
            is_preferred || adp.paired_count > 0 || adp.powered
        };

        if should_power_this {
            if let Err(err) = ensure_adapter_ready(conn, &adp.dbus_path).await {
                warn!(adapter = %adp.dbus_path, %err, "Failed reconciling Bluetooth adapter");
            }
        } else if explicit_match && adp.connected_count == 0 {
            if adp.discovering {
                stop_discovery_if_active(conn, &adp.dbus_path).await;
            }
            if adp.powered {
                let _ = set_dbus_prop(
                    conn,
                    &adp.dbus_path,
                    BLUEZ_ADAPTER_IFACE,
                    "Powered",
                    Value::Bool(false),
                )
                .await;
            }
        }
    }

    for dev in &snap.devices {
        if (dev.paired || dev.bonded) && !dev.blocked {
            if !dev.trusted {
                let _ = set_dbus_prop(
                    conn,
                    &dev.dbus_path,
                    BLUEZ_DEVICE_IFACE,
                    "Trusted",
                    Value::Bool(true),
                )
                .await;
            }
            if attempt_reconnect && !dev.connected {
                let conn_clone = conn.clone();
                let dev_path = dev.dbus_path.clone();
                let dev_name = dev.name.clone();
                tokio::spawn(async move {
                    let res = timeout(
                        Duration::from_secs(8),
                        conn_clone.call_method(
                            Some(BLUEZ_BUS),
                            dev_path.as_str(),
                            Some(BLUEZ_DEVICE_IFACE),
                            "Connect",
                            &(),
                        ),
                    )
                    .await;
                    match res {
                        Ok(Ok(_)) => {
                            info!(device = %dev_name, path = %dev_path, "Auto-reconnected saved Bluetooth device");
                        }
                        Ok(Err(err)) => {
                            debug!(device = %dev_name, %err, "Background Bluetooth auto-reconnect skipped");
                        }
                        Err(_) => {
                            debug!(device = %dev_name, "Background Bluetooth auto-reconnect timed out");
                        }
                    }
                });
            }
        }
    }

    fetch_snapshot(conn).await
}

fn adapters_payload_from_snapshot(snap: &BluezSnapshot, configured_mac: &str) -> JsonValue {
    let mut adapters = snap.adapters.clone();
    let preferred_idx = choose_preferred_adapter_index(&adapters, configured_mac);
    if let Some(idx) = preferred_idx
        && let Some(adp) = adapters.get_mut(idx)
    {
        adp.selected = true;
    }
    let active_path = preferred_idx
        .and_then(|i| adapters.get(i))
        .map(|a| a.dbus_path.clone())
        .unwrap_or_default();
    let active_address = preferred_idx
        .and_then(|i| adapters.get(i))
        .map(|a| a.address.clone())
        .unwrap_or_default();

    json!({
        "ok": true,
        "configured_adapter": configured_mac,
        "active_adapter_path": active_path,
        "active_adapter_address": active_address,
        "adapters": adapters,
    })
}

pub async fn get_adapters_json(state: &ServiceState) -> JsonValue {
    let configured = configured_adapter_mac(state).await;
    let Ok(conn) = Connection::system().await else {
        return json!({
            "ok": false,
            "error": "system D-Bus unavailable",
            "configured_adapter": configured,
            "active_adapter_path": "",
            "active_adapter_address": "",
            "adapters": [],
        });
    };
    match fetch_snapshot(&conn).await {
        Ok(snap) => adapters_payload_from_snapshot(&snap, &configured),
        Err(err) => json!({
            "ok": false,
            "error": err,
            "configured_adapter": configured,
            "active_adapter_path": "",
            "active_adapter_address": "",
            "adapters": [],
        }),
    }
}

pub async fn set_bluetooth_enabled(
    state: &ServiceState,
    enabled: bool,
) -> Result<JsonValue, String> {
    let configured = configured_adapter_mac(state).await;
    let conn = Connection::system()
        .await
        .map_err(|e| format!("system D-Bus unavailable: {e}"))?;
    let snap = reconcile_bluetooth(&conn, &configured, Some(enabled), enabled).await?;
    Ok(adapters_payload_from_snapshot(&snap, &configured))
}

pub async fn select_bluetooth_adapter(
    state: &ServiceState,
    raw_address: &str,
) -> Result<JsonValue, String> {
    let trimmed = raw_address.trim();
    let normalized = if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("auto") {
        String::new()
    } else {
        trimmed.to_ascii_uppercase()
    };

    state
        .set_value_and_persist(
            "services.bluetooth_adapter",
            &json!(normalized).to_string(),
        )
        .await
        .map_err(|e| e.to_string())?;

    let conn = Connection::system()
        .await
        .map_err(|e| format!("system D-Bus unavailable: {e}"))?;
    let snap = reconcile_bluetooth(&conn, &normalized, Some(true), false).await?;
    Ok(adapters_payload_from_snapshot(&snap, &normalized))
}

fn is_transient_bt_connect_error(msg: &str) -> bool {
    msg.contains("InProgress")
        || msg.contains("Busy")
        || msg.contains("Software caused connection abort")
        || msg.contains("br-connection-")
        || msg.contains("Failed")
        || msg.contains("Aborted")
        || msg.contains("Resource temporarily unavailable")
}

async fn call_device_connect_with_retries(
    conn: &Connection,
    device_path: &str,
    attempts: usize,
    backoff: Duration,
) -> Result<(), String> {
    let mut last_err = String::new();
    for attempt in 1..=attempts {
        let res = timeout(
            Duration::from_secs(15),
            conn.call_method(
                Some(BLUEZ_BUS),
                device_path,
                Some(BLUEZ_DEVICE_IFACE),
                "Connect",
                &(),
            ),
        )
        .await;
        match res {
            Ok(Ok(_)) => return Ok(()),
            Ok(Err(err)) => {
                let msg = err.to_string();
                if msg.contains("AlreadyConnected") {
                    return Ok(());
                }
                last_err = msg.clone();
                if attempt < attempts && is_transient_bt_connect_error(&msg) {
                    debug!(device = device_path, attempt, %msg, "Transient Bluetooth Connect error; retrying");
                    sleep(backoff).await;
                    continue;
                }
                return Err(msg);
            }
            Err(_) => {
                last_err = "Bluetooth Connect timed out".to_string();
                if attempt < attempts {
                    sleep(backoff).await;
                    continue;
                }
                return Err(last_err);
            }
        }
    }
    Err(last_err)
}

/// Atomic Pair + Bond + Trust + Service Resolve + Profile Connect transaction.
pub async fn pair_and_connect_device(
    state: &ServiceState,
    device_path: &str,
) -> Result<JsonValue, String> {
    if !device_path.starts_with("/org/bluez/") {
        return Err(format!("Invalid BlueZ device path: '{device_path}'"));
    }

    let conn = Connection::system()
        .await
        .map_err(|e| format!("system D-Bus unavailable: {e}"))?;

    let adapter_path = get_path_prop(&conn, device_path, BLUEZ_DEVICE_IFACE, "Adapter")
        .await
        .ok_or_else(|| format!("Device '{device_path}' not found on org.bluez"))?;

    // 1. Ensure adapter is Powered, Pairable (MGMT_SETTING_BONDABLE=1), and Connectable.
    ensure_adapter_ready(&conn, &adapter_path).await?;

    // 2. Stop discovery on all scanning adapters so inquiry traffic does not disrupt SMP/A2DP.
    if let Ok(snap) = fetch_snapshot(&conn).await {
        let mut stopped_any = false;
        for adp in &snap.adapters {
            if adp.discovering {
                stop_discovery_if_active(&conn, &adp.dbus_path).await;
                stopped_any = true;
            }
        }
        if stopped_any {
            sleep(Duration::from_millis(150)).await;
        }
    }

    // 3. Pre-mark Trusted=true so BlueZ clears Temporary=true and never purges the device.
    let _ = set_dbus_prop(
        &conn,
        device_path,
        BLUEZ_DEVICE_IFACE,
        "Trusted",
        Value::Bool(true),
    )
    .await;

    // 4. Pair & bond if not already bonded.
    let paired = get_bool_prop(&conn, device_path, BLUEZ_DEVICE_IFACE, "Paired")
        .await
        .unwrap_or(false);
    let bonded = get_bool_prop(&conn, device_path, BLUEZ_DEVICE_IFACE, "Bonded")
        .await
        .unwrap_or(false);
    if !paired || !bonded {
        info!(device = device_path, adapter = %adapter_path, "Starting bonded Bluetooth Pair()");
        let pair_res = timeout(
            Duration::from_secs(25),
            conn.call_method(
                Some(BLUEZ_BUS),
                device_path,
                Some(BLUEZ_DEVICE_IFACE),
                "Pair",
                &(),
            ),
        )
        .await;
        match pair_res {
            Ok(Ok(_)) => {}
            Ok(Err(err)) => {
                let msg = err.to_string();
                if !msg.contains("AlreadyExists") {
                    return Err(format!("Pair failed: {msg}"));
                }
            }
            Err(_) => return Err("Pairing timed out (25s)".to_string()),
        }
    }

    // 5. Re-assert Trusted=true post-pairing so link keys + trust persist in /var/lib/bluetooth.
    set_dbus_prop(
        &conn,
        device_path,
        BLUEZ_DEVICE_IFACE,
        "Trusted",
        Value::Bool(true),
    )
    .await?;

    // 6. Wait for BlueZ SDP/GATT service resolution (up to 4.5s).
    for _ in 0..30 {
        if get_bool_prop(&conn, device_path, BLUEZ_DEVICE_IFACE, "ServicesResolved")
            .await
            .unwrap_or(false)
        {
            break;
        }
        sleep(Duration::from_millis(150)).await;
    }

    // 7. Explicitly connect all audio/HID profiles (triggers headphone connected chime).
    call_device_connect_with_retries(&conn, device_path, 3, Duration::from_millis(700)).await?;

    // 8. Anti-5s-drop verification: if BlueZ's raw pairing ACL closed right after Connect(),
    //    reconnect once more to lock in A2DP/HFP/HID profile channels.
    sleep(Duration::from_millis(1200)).await;
    let still_connected = get_bool_prop(&conn, device_path, BLUEZ_DEVICE_IFACE, "Connected")
        .await
        .unwrap_or(false);
    if !still_connected {
        info!(
            device = device_path,
            "Bluetooth link dropped after pairing ACL teardown; re-establishing profile connection"
        );
        call_device_connect_with_retries(&conn, device_path, 2, Duration::from_millis(700)).await?;
        sleep(Duration::from_millis(500)).await;
        if !get_bool_prop(&conn, device_path, BLUEZ_DEVICE_IFACE, "Connected")
            .await
            .unwrap_or(false)
        {
            return Err("Device paired but disconnected before profiles stabilized".to_string());
        }
    }

    let configured = configured_adapter_mac(state).await;
    let snap = fetch_snapshot(&conn).await.unwrap_or_default();
    Ok(adapters_payload_from_snapshot(&snap, &configured))
}

/// Reliable profile connection for an already-saved Bluetooth device.
pub async fn connect_device(
    state: &ServiceState,
    device_path: &str,
) -> Result<JsonValue, String> {
    if !device_path.starts_with("/org/bluez/") {
        return Err(format!("Invalid BlueZ device path: '{device_path}'"));
    }

    let conn = Connection::system()
        .await
        .map_err(|e| format!("system D-Bus unavailable: {e}"))?;

    let adapter_path = get_path_prop(&conn, device_path, BLUEZ_DEVICE_IFACE, "Adapter")
        .await
        .ok_or_else(|| format!("Device '{device_path}' not found on org.bluez"))?;

    ensure_adapter_ready(&conn, &adapter_path).await?;
    if get_bool_prop(&conn, &adapter_path, BLUEZ_ADAPTER_IFACE, "Discovering")
        .await
        .unwrap_or(false)
    {
        stop_discovery_if_active(&conn, &adapter_path).await;
        sleep(Duration::from_millis(120)).await;
    }

    let _ = set_dbus_prop(
        &conn,
        device_path,
        BLUEZ_DEVICE_IFACE,
        "Trusted",
        Value::Bool(true),
    )
    .await;

    call_device_connect_with_retries(&conn, device_path, 2, Duration::from_millis(600)).await?;

    let configured = configured_adapter_mac(state).await;
    let snap = fetch_snapshot(&conn).await.unwrap_or_default();
    Ok(adapters_payload_from_snapshot(&snap, &configured))
}

/// Spawn long-lived BlueZ default agent and adapter reconciliation supervisor.
pub fn spawn_bluetooth_supervisor(state: ServiceState) -> JoinHandle<()> {
    tokio::spawn(async move {
        let sys_conn = match Connection::system().await {
            Ok(c) => c,
            Err(err) => {
                warn!(?err, "System D-Bus unavailable; Bluetooth supervisor disabled");
                return;
            }
        };

        if let Err(err) = sys_conn
            .object_server()
            .at(
                AGENT_PATH,
                BluetoothAgent {
                    sys_conn: sys_conn.clone(),
                },
            )
            .await
        {
            warn!(?err, "Failed exporting org.bluez.Agent1 at {AGENT_PATH}");
        }

        if let Err(err) = register_default_agent(&sys_conn).await {
            warn!(%err, "Initial BlueZ default agent registration failed (will retry when org.bluez appears)");
        }

        let initial_mac = configured_adapter_mac(&state).await;
        if let Err(err) = reconcile_bluetooth(&sys_conn, &initial_mac, None, true).await {
            debug!(%err, "Initial Bluetooth reconciliation skipped");
        }

        let dbus_proxy = Proxy::new(
            &sys_conn,
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
        )
        .await
        .ok();
        let mut owner_stream = match &dbus_proxy {
            Some(proxy) => proxy.receive_signal("NameOwnerChanged").await.ok(),
            None => None,
        };
        let mut events_rx = state.events_tx.subscribe();

        loop {
            tokio::select! {
                ev = events_rx.recv() => {
                    match ev {
                        Ok(ServiceEvent::ConfigChanged { changed_keys, config }) => {
                            if changed_keys.iter().any(|k| k == "services.bluetooth_adapter") {
                                let mac = config.services.bluetooth_adapter.clone();
                                if let Err(err) = reconcile_bluetooth(&sys_conn, &mac, None, false).await {
                                    warn!(%err, "Failed reconciling Bluetooth after adapter config change");
                                }
                            }
                        }
                        Ok(ServiceEvent::EffectiveStateChanged(_)) => {}
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
                msg = async {
                    match owner_stream.as_mut() {
                        Some(stream) => stream_compat::next_msg(stream).await,
                        None => std::future::pending::<Option<zbus::Message>>().await,
                    }
                } => {
                    let Some(msg) = msg else {
                        owner_stream = None;
                        continue;
                    };
                    if let Ok((name, _old_owner, new_owner)) =
                        msg.body().deserialize::<(String, String, String)>()
                        && name == BLUEZ_BUS
                        && !new_owner.is_empty()
                    {
                        info!("Detected org.bluez restart; re-registering Agent1 and reconciling adapters");
                        sleep(Duration::from_millis(300)).await;
                        if let Err(err) = register_default_agent(&sys_conn).await {
                            warn!(%err, "Failed re-registering BlueZ Agent1 after restart");
                        }
                        let mac = configured_adapter_mac(&state).await;
                        if let Err(err) = reconcile_bluetooth(&sys_conn, &mac, None, true).await {
                            warn!(%err, "Failed reconciling Bluetooth after org.bluez restart");
                        }
                    }
                }
            }
        }
    })
}

mod stream_compat {
    use std::{
        future::Future,
        pin::Pin,
        task::{Context, Poll},
    };
    use zbus::proxy::SignalStream;

    pub fn next_msg<'a, 'b>(stream: &'a mut SignalStream<'b>) -> NextMsg<'a, 'b> {
        NextMsg(stream)
    }

    pub struct NextMsg<'a, 'b>(&'a mut SignalStream<'b>);

    impl Future for NextMsg<'_, '_> {
        type Output = Option<zbus::Message>;

        fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
            use zbus::export::futures_core::Stream;
            Pin::new(&mut *self.0).poll_next(cx)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_adapter(
        id: &str,
        mac: &str,
        powered: bool,
        paired_count: usize,
        connected_count: usize,
    ) -> AdapterInfo {
        AdapterInfo {
            dbus_path: format!("/org/bluez/{id}"),
            adapter_id: id.to_string(),
            address: mac.to_string(),
            name: format!("host-{id}"),
            powered,
            pairable: true,
            connectable: true,
            discoverable: false,
            discovering: false,
            paired_count,
            connected_count,
            selected: false,
        }
    }

    #[test]
    fn choose_preferred_adapter_respects_explicit_mac_then_connected_then_paired() {
        let adapters = vec![
            mk_adapter("hci0", "AC:F2:3C:78:3C:2E", true, 0, 0),
            mk_adapter("hci1", "20:BD:1D:A7:CF:B4", true, 2, 0),
        ];

        // Explicit MAC wins (case-insensitive).
        assert_eq!(
            choose_preferred_adapter_index(&adapters, "ac:f2:3c:78:3c:2e"),
            Some(0)
        );
        // Unknown configured MAC falls back to adapter owning saved/paired devices (hci1).
        assert_eq!(
            choose_preferred_adapter_index(&adapters, "00:11:22:33:44:55"),
            Some(1)
        );
        // Empty config prefers adapter with saved devices (hci1).
        assert_eq!(choose_preferred_adapter_index(&adapters, ""), Some(1));

        // Connected count beats paired-only count.
        let adapters_conn = vec![
            mk_adapter("hci0", "AC:F2:3C:78:3C:2E", true, 1, 1),
            mk_adapter("hci1", "20:BD:1D:A7:CF:B4", true, 3, 0),
        ];
        assert_eq!(choose_preferred_adapter_index(&adapters_conn, ""), Some(0));

        // Deterministic fallback when both empty: first powered adapter.
        let adapters_empty = vec![
            mk_adapter("hci0", "AC:F2:3C:78:3C:2E", false, 0, 0),
            mk_adapter("hci1", "20:BD:1D:A7:CF:B4", true, 0, 0),
        ];
        assert_eq!(choose_preferred_adapter_index(&adapters_empty, ""), Some(1));
    }

    #[test]
    fn parse_managed_objects_counts_paired_and_connected_per_adapter() {
        let mut objects: ManagedObjects = HashMap::new();

        let mut hci0_props: HashMap<String, OwnedValue> = HashMap::new();
        hci0_props.insert("Address".into(), OwnedValue::try_from(Value::from("ac:f2:3c:78:3c:2e")).unwrap());
        hci0_props.insert("Alias".into(), OwnedValue::try_from(Value::from("pc-mtk")).unwrap());
        hci0_props.insert("Powered".into(), OwnedValue::try_from(Value::from(true)).unwrap());
        hci0_props.insert("Pairable".into(), OwnedValue::try_from(Value::from(true)).unwrap());
        hci0_props.insert("Connectable".into(), OwnedValue::try_from(Value::from(true)).unwrap());
        let mut hci0_ifaces = HashMap::new();
        hci0_ifaces.insert(BLUEZ_ADAPTER_IFACE.to_string(), hci0_props);
        objects.insert(
            OwnedObjectPath::try_from("/org/bluez/hci0").unwrap(),
            hci0_ifaces,
        );

        let mut hci1_props: HashMap<String, OwnedValue> = HashMap::new();
        hci1_props.insert("Address".into(), OwnedValue::try_from(Value::from("20:bd:1d:a7:cf:b4")).unwrap());
        hci1_props.insert("Name".into(), OwnedValue::try_from(Value::from("pc-intel")).unwrap());
        hci1_props.insert("Powered".into(), OwnedValue::try_from(Value::from(true)).unwrap());
        let mut hci1_ifaces = HashMap::new();
        hci1_ifaces.insert(BLUEZ_ADAPTER_IFACE.to_string(), hci1_props);
        objects.insert(
            OwnedObjectPath::try_from("/org/bluez/hci1").unwrap(),
            hci1_ifaces,
        );

        let mut dev_props: HashMap<String, OwnedValue> = HashMap::new();
        dev_props.insert(
            "Adapter".into(),
            OwnedValue::try_from(Value::from(ObjectPath::from_static_str_unchecked(
                "/org/bluez/hci1",
            )))
            .unwrap(),
        );
        dev_props.insert("Address".into(), OwnedValue::try_from(Value::from("6c:16:29:3b:a4:d4")).unwrap());
        dev_props.insert("Alias".into(), OwnedValue::try_from(Value::from("EDIFIER Fit900NB")).unwrap());
        dev_props.insert("Paired".into(), OwnedValue::try_from(Value::from(true)).unwrap());
        dev_props.insert("Bonded".into(), OwnedValue::try_from(Value::from(true)).unwrap());
        dev_props.insert("Trusted".into(), OwnedValue::try_from(Value::from(true)).unwrap());
        dev_props.insert("Connected".into(), OwnedValue::try_from(Value::from(true)).unwrap());
        let mut dev_ifaces = HashMap::new();
        dev_ifaces.insert(BLUEZ_DEVICE_IFACE.to_string(), dev_props);
        objects.insert(
            OwnedObjectPath::try_from("/org/bluez/hci1/dev_6C_16_29_3B_A4_D4").unwrap(),
            dev_ifaces,
        );

        let snap = parse_managed_objects(&objects);
        assert_eq!(snap.adapters.len(), 2);
        assert_eq!(snap.adapters[0].adapter_id, "hci0");
        assert_eq!(snap.adapters[0].address, "AC:F2:3C:78:3C:2E");
        assert_eq!(snap.adapters[0].paired_count, 0);
        assert_eq!(snap.adapters[1].adapter_id, "hci1");
        assert_eq!(snap.adapters[1].address, "20:BD:1D:A7:CF:B4");
        assert_eq!(snap.adapters[1].paired_count, 1);
        assert_eq!(snap.adapters[1].connected_count, 1);
        assert_eq!(snap.devices.len(), 1);
        assert_eq!(snap.devices[0].name, "EDIFIER Fit900NB");
    }
}
