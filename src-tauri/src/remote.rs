//! Phone remote: a small web server on the local network. The phone opens
//! the page (`phone.html` of the frontend build) from a QR code in Settings; a
//! WebSocket then carries the mixer state, the app settings the page shows
//! and ~15 meter frames per second out, and commands in ([`ClientCmd`]: what a
//! phone may do — updates, backups, clock fixes, shortcuts and the remote
//! itself stay on the computer).
//!
//! While it runs, the computer also answers to a name of its own over mDNS
//! (`local_name`), so a phone that knows such names (every iPhone) keeps
//! finding it when the router hands out another address.
//!
//! Off by default. Every request needs the random key from the QR code, and
//! only addresses from the local network (or loopback) are served, even if
//! the port is forwarded by accident. 100.64/10 is Tailscale's range but also
//! carrier-grade NAT, where it holds other customers of the same ISP, so it
//! is only served on a connection that arrived on a `tailscale*` interface.
//!
//! The page and socket are plain HTTP: anyone who can read this network's
//! traffic can read the key. That is the trade for a QR code that opens
//! without certificate warnings; the key is replaced from Settings.

use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::Duration;

use axum::extract::connect_info::Connected;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::serve::IncomingStream;
use axum::Router;
use lm_protocol::{
    AppState, BusId, CompParams, EngineCommand, EqBand, EqParams, GateParams, LimiterParams,
    MeterFrame, StripId, StripKind, Target,
};
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, watch};

pub const DEFAULT_PORT: u16 = 8723;
const ICON: &[u8] = include_bytes!("../icons/icon.png");
/// Phones at once; more get 503.
const MAX_CLIENTS: usize = 8;
/// The page only sends small JSON commands.
const MAX_MESSAGE: usize = 4096;

/// Stands in for the script of a page that is no longer served: fetches the
/// page anew, under an address no cache has seen, and not in a loop.
const LOAD_ANEW: &str = r#"var tried = /[?&]r=(\d+)/.exec(location.search);
if (!tried || Date.now() - tried[1] > 20000) {
  var key = /[?&]k=([^&]*)/.exec(location.search);
  location.replace("/?k=" + (key ? key[1] : "") + "&r=" + Date.now());
}
"#;

const SERVICE: &str = "_linuxmeeter._tcp.local.";
/// Commands that emit no state are followed by one after this long.
const REFRESH: Duration = Duration::from_millis(120);

/// Commands from the phone (`src/lib/phoneIpc.ts`).
#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase", rename_all_fields = "camelCase")]
enum ClientCmd {
    Gain { target: Target, db: f32 },
    Mute { target: Target, mute: bool },
    Mics { mute: bool },
    Solo { strip: StripId, solo: bool },
    Denoise { strip: StripId, on: bool },
    Route { strip: StripId, bus: BusId, on: bool },
    Gate { strip: StripId, params: GateParams },
    Comp { strip: StripId, params: CompParams },
    Eq { strip: StripId, params: EqParams },
    Limiter { bus: BusId, params: LimiterParams },
    BusEq { bus: BusId, params: EqParams },
    StripDevice { strip: StripId, hw_key: String, channels: Option<[u32; 2]> },
    BusTarget { bus: BusId, hw_key: String, channels: Option<[u32; 2]> },
    AppStrip { app: String, strip: Option<StripId>, profile: String },
    DefaultOutput { on: bool },
    VolumeDevice { node: Option<String> },
    Rename { target: Target, label: String },
    Profile { name: String },
    SaveProfile { name: String },
    DeleteProfile { name: String },
    AddStrip { kind: StripKind },
    RemoveStrip { strip: StripId },
    AddBus { hardware: bool },
    RemoveBus { bus: BusId },
    Set { setting: Setting },
    /// Nothing came for a while: is the connection alive? Answered with `Pong`.
    Ping,
}

/// An app setting a phone may change.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Setting {
    Theme(String),
    Notifications(bool),
    MicTone(bool),
    SharedAppRules(bool),
    ChannelSelectors(bool),
    Autostart(bool),
}

/// The app settings the window and the phone page show (`UiSettings` in
/// `src/lib/ipc.ts`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiSettings {
    pub theme: String,
    pub notifications: bool,
    pub mic_tone: bool,
    pub shared_app_rules: bool,
    pub channel_selectors: bool,
    pub autostart: bool,
    pub version: String,
}

/// What the server needs from the app around it.
pub trait Host: Send + Sync {
    /// A file of the frontend build, with its content type.
    fn asset(&self, path: &str) -> Option<(Vec<u8>, String)>;
    fn settings(&self) -> UiSettings;
    /// Apply and store a setting, and tell the window and the phones.
    fn set(&self, setting: Setting);
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
enum ServerMsg<'a> {
    State { state: &'a AppState },
    Settings {
        settings: UiSettings,
        /// The mDNS name, if it is being answered.
        local_name: Option<String>,
        /// The page being served ([`page_id`]); an older one reloads itself.
        page: Option<String>,
    },
    Pong,
    Meters { frame: &'a MeterFrame },
}

struct Inner {
    cmd_tx: pipewire::channel::Sender<EngineCommand>,
    state: Arc<RwLock<Option<AppState>>>,
    token: RwLock<String>,
    tx: broadcast::Sender<Arc<str>>,
    clients: AtomicUsize,
    on_clients: Box<dyn Fn(usize) + Send + Sync>,
    host: OnceLock<Box<dyn Host>>,
    local_name: RwLock<Option<String>>,
    /// A state for the phones is already on its way (see `refresh_soon`).
    refreshing: AtomicBool,
    /// Counts up to drop every connected phone (remote off, new key).
    kick: watch::Sender<u64>,
}

/// A running server; its own stop signal, so stopping one and starting the
/// next cannot be mixed up.
struct Server {
    port: u16,
    stop: watch::Sender<bool>,
    /// Answers to the local name; None if mDNS is not possible here.
    mdns: Option<mdns_sd::ServiceDaemon>,
}

pub struct Remote {
    inner: Arc<Inner>,
    running: Mutex<Option<Server>>,
    meter_tick: AtomicUsize,
}

/// The remote's address for the QR code.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteInfo {
    pub enabled: bool,
    pub port: u16,
    pub url: String,
    pub qr_svg: String,
    pub clients: usize,
    pub error: Option<String>,
}

impl Remote {
    pub fn new(
        cmd_tx: pipewire::channel::Sender<EngineCommand>,
        state: Arc<RwLock<Option<AppState>>>,
        on_clients: impl Fn(usize) + Send + Sync + 'static,
    ) -> Arc<Self> {
        let (tx, _) = broadcast::channel(64);
        let (kick, _) = watch::channel(0);
        Arc::new(Self {
            inner: Arc::new(Inner {
                cmd_tx,
                state,
                token: RwLock::new(String::new()),
                tx,
                clients: AtomicUsize::new(0),
                on_clients: Box::new(on_clients),
                host: OnceLock::new(),
                local_name: RwLock::new(None),
                refreshing: AtomicBool::new(false),
                kick,
            }),
            running: Mutex::new(None),
            meter_tick: AtomicUsize::new(0),
        })
    }

    /// The app is up: from here on the page can be served.
    pub fn set_host(&self, host: Box<dyn Host>) {
        let _ = self.inner.host.set(host);
        // A phone that came back during the start has no settings yet and
        // would miss that there is a newer page.
        if self.clients() > 0 {
            if let Some(host) = self.inner.host.get() {
                self.publish_settings(host.settings());
            }
        }
    }

    pub fn clients(&self) -> usize {
        self.inner.clients.load(Ordering::Relaxed)
    }

    pub fn is_running(&self) -> bool {
        self.running.lock().expect("lock").is_some()
    }

    /// Start serving on `port` with `token`. Errors (port taken) come back
    /// right away. A server already on that port keeps running and takes the
    /// new key; phones that used the old one are dropped.
    pub fn start(&self, port: u16, token: &str) -> Result<(), String> {
        let changed = {
            let mut t = self.inner.token.write().expect("lock");
            std::mem::replace(&mut *t, token.to_string()) != token
        };
        if self.running.lock().expect("lock").as_ref().is_some_and(|s| s.port == port) {
            if changed {
                self.kick();
                if let Some(s) = self.running.lock().expect("lock").as_mut() {
                    withdraw(s.mdns.take());
                    s.mdns = self.announce(port, token);
                }
            }
            return Ok(());
        }
        self.stop();
        let listener = bind(port).map_err(|e| match e.kind() {
            std::io::ErrorKind::AddrInUse => format!("port {port} is already in use"),
            _ => format!("cannot listen on port {port}: {e}"),
        })?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let inner = self.inner.clone();
        let (stop_tx, mut stop) = watch::channel(false);
        tauri::async_runtime::spawn(async move {
            let listener = match tokio::net::TcpListener::from_std(listener) {
                Ok(l) => l,
                Err(e) => return tracing::error!("remote: {e}"),
            };
            let app = Router::new()
                .route("/", get(page))
                .route("/assets/{*path}", get(asset))
                .route("/manifest.webmanifest", get(manifest))
                .route("/icon.png", get(icon))
                .route("/ws", get(ws))
                .with_state(inner);
            let served = axum::serve(listener, app.into_make_service_with_connect_info::<Peer>())
                .with_graceful_shutdown(async move {
                    let _ = stop.wait_for(|s| *s).await;
                })
                .await;
            if let Err(e) = served {
                tracing::error!("remote server stopped: {e}");
            }
        });
        *self.running.lock().expect("lock") = Some(Server {
            port,
            stop: stop_tx,
            mdns: self.announce(port, token),
        });
        tracing::info!("phone remote listening on port {port}");
        Ok(())
    }

    /// Stop the server and drop every phone.
    pub fn stop(&self) {
        if let Some(server) = self.running.lock().expect("lock").take() {
            server.stop.send_replace(true);
            withdraw(server.mdns);
            self.kick();
            tracing::info!("phone remote stopped");
        }
    }

    fn announce(&self, port: u16, token: &str) -> Option<mdns_sd::ServiceDaemon> {
        let name = local_name(token);
        let daemon = answer(&name, port)
            .inspect_err(|e| tracing::warn!("phone remote: no local name: {e}"))
            .ok();
        *self.inner.local_name.write().expect("lock") = daemon.is_some().then_some(name);
        daemon
    }

    /// Drop every connected phone.
    fn kick(&self) {
        self.inner.kick.send_modify(|n| *n += 1);
    }

    pub fn publish_state(&self, state: &AppState) {
        self.publish(&ServerMsg::State { state });
    }

    /// An app setting changed, here or on a phone.
    pub fn publish_settings(&self, settings: UiSettings) {
        self.publish(&settings_message(&self.inner, settings));
    }

    /// Every second engine frame (~15/s) goes to the phones.
    pub fn publish_meters(&self, frame: &MeterFrame) {
        if self.clients() == 0
            || !self
                .meter_tick
                .fetch_add(1, Ordering::Relaxed)
                .is_multiple_of(2)
        {
            return;
        }
        // f32 prints up to nine digits; a meter needs one after the point.
        let round = |v: &[[f32; 4]]| v.iter().map(|m| m.map(round1)).collect();
        self.publish(&ServerMsg::Meters {
            frame: &MeterFrame {
                seq: frame.seq,
                strips: round(&frame.strips),
                buses: round(&frame.buses),
                strips_pre: round(&frame.strips_pre),
                buses_pre: round(&frame.buses_pre),
                strip_bands: frame.strip_bands.clone(),
                bus_bands: frame.bus_bands.clone(),
            },
        });
    }

    fn publish(&self, msg: &ServerMsg) {
        if self.clients() == 0 {
            return;
        }
        if let Ok(text) = serde_json::to_string(msg) {
            let _ = self.inner.tx.send(text.into());
        }
    }

    /// The window sent a command that emits no state (faders, EQ, dynamics):
    /// the phones follow through one shortly after.
    pub fn follow_window(&self) {
        if self.clients() > 0 {
            refresh_soon(&self.inner);
        }
    }

    /// The URL and QR code for the settings panel.
    pub fn info(&self, enabled: bool, port: u16, token: &str, error: Option<String>) -> RemoteInfo {
        let url = format!("http://{}:{port}/?k={token}", lan_ip());
        let qr_svg = qrcode::QrCode::new(url.as_bytes())
            .map(|c| {
                c.render::<qrcode::render::svg::Color>()
                    .min_dimensions(180, 180)
                    .quiet_zone(true)
                    .build()
            })
            .unwrap_or_default();
        RemoteInfo {
            enabled,
            port,
            url,
            qr_svg,
            clients: self.clients(),
            error,
        }
    }
}

/// One digit after the point; silence for what is not a number.
fn round1(v: f32) -> f32 {
    if v.is_finite() {
        (v * 10.0).round() / 10.0
    } else {
        -90.0
    }
}

/// Ask the engine for a state in [`REFRESH`], once for all commands until then.
fn refresh_soon(inner: &Arc<Inner>) {
    if inner.refreshing.swap(true, Ordering::Relaxed) {
        return;
    }
    let inner = inner.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(REFRESH).await;
        inner.refreshing.store(false, Ordering::Relaxed);
        let _ = inner.cmd_tx.send(EngineCommand::RequestState);
    });
}

fn settings_message(inner: &Inner, settings: UiSettings) -> ServerMsg<'static> {
    ServerMsg::Settings {
        settings,
        local_name: inner.local_name.read().expect("lock").clone(),
        page: inner.host.get().and_then(|h| h.asset("phone.html")).map(|(p, _)| page_id(&p)),
    }
}

/// Names a version of the page: its HTML names scripts and styles by content.
fn page_id(html: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(html)[..6].iter().map(|b| format!("{b:02x}")).collect()
}

/// The page with its own id in it, to compare with the one served later.
fn with_id(html: Vec<u8>) -> Vec<u8> {
    let id = page_id(&html);
    match String::from_utf8(html) {
        Ok(s) => s.replacen("data-phone", &format!("data-phone data-page=\"{id}\""), 1).into_bytes(),
        Err(e) => e.into_bytes(),
    }
}

/// This pairing's name on the local network. Made from the key, without giving
/// it away: two computers with linuxmeeter never share a name, and a new key
/// also retires the old address.
fn local_name(token: &str) -> String {
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(format!("linuxmeeter-remote:{token}"));
    let id: String = hash[..4].iter().map(|b| format!("{b:02x}")).collect();
    format!("linuxmeeter-{id}.local")
}

/// Answer mDNS queries for `name`, following this machine's addresses.
fn answer(name: &str, port: u16) -> mdns_sd::Result<mdns_sd::ServiceDaemon> {
    let instance = name.trim_end_matches(".local");
    let no_properties: &[(&str, &str)] = &[];
    let info = mdns_sd::ServiceInfo::new(SERVICE, instance, &format!("{name}."), "", port, no_properties)?
        .enable_addr_auto();
    let daemon = mdns_sd::ServiceDaemon::new()?;
    // The server listens on IPv4 only.
    daemon.disable_interface(mdns_sd::IfKind::IPv6)?;
    daemon.register(info)?;
    Ok(daemon)
}

fn withdraw(daemon: Option<mdns_sd::ServiceDaemon>) {
    if let Some(d) = daemon {
        let _ = d.shutdown();
    }
}

/// Listen on `port`. Switched off and on again quickly, the previous server
/// may still be letting go of it, so "in use" is retried for a moment.
fn bind(port: u16) -> std::io::Result<std::net::TcpListener> {
    let mut tries = 0;
    loop {
        match std::net::TcpListener::bind(("0.0.0.0", port)) {
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && tries < 20 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(25));
            }
            r => return r,
        }
    }
}

/// A fresh random key (128 bits, hex).
pub fn new_token() -> String {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect("system randomness");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// This machine's address on the local network: the source address the
/// kernel would use to reach the internet (no packet is sent).
fn lan_ip() -> IpAddr {
    std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("192.0.2.1:9")?;
            s.local_addr()
        })
        .map(|a| a.ip())
        .unwrap_or(IpAddr::from([127, 0, 0, 1]))
}

/// Both ends of a connection: where the phone is, and which of our
/// addresses (so which interface) it reached.
#[derive(Clone, Copy, Debug)]
struct Peer {
    remote: SocketAddr,
    local: Option<SocketAddr>,
}

impl Connected<IncomingStream<'_, tokio::net::TcpListener>> for Peer {
    fn connect_info(stream: IncomingStream<'_, tokio::net::TcpListener>) -> Self {
        Peer {
            remote: *stream.remote_addr(),
            local: stream.io().local_addr().ok(),
        }
    }
}

/// Local network, loopback, or link-local (IPv4 and IPv6, incl. ULA fc00::/7,
/// which also covers Tailscale's IPv6 range).
pub fn is_local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => is_local(IpAddr::V4(v4)),
            None => {
                let s = v6.segments()[0];
                v6.is_loopback() || (s & 0xfe00) == 0xfc00 || (s & 0xffc0) == 0xfe80
            }
        },
    }
}

/// 100.64.0.0/10: Tailscale, or an ISP's carrier-grade NAT.
fn is_cgnat(ip: IpAddr) -> bool {
    let v4 = match ip {
        IpAddr::V4(v4) => v4,
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => v4,
            None => return false,
        },
    };
    let o = v4.octets();
    o[0] == 100 && (64..128).contains(&o[1])
}

/// May a phone at `remote` be served? `iface` is the name of our interface
/// the connection arrived on, when known. 100.64/10 only via Tailscale.
pub fn peer_allowed(remote: IpAddr, iface: Option<&str>) -> bool {
    is_local(remote) || (is_cgnat(remote) && iface.is_some_and(|n| n.starts_with("tailscale")))
}

/// The name of the interface holding `ip` (getifaddrs).
fn iface_of(ip: IpAddr) -> Option<String> {
    let ip = match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(ip),
        v4 => v4,
    };
    let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: getifaddrs fills `head` with a list we free below; every
    // pointer is checked before it is read.
    unsafe {
        if libc::getifaddrs(&mut head) != 0 {
            return None;
        }
        let mut found = None;
        let mut cur = head;
        while !cur.is_null() {
            let ifa = &*cur;
            cur = ifa.ifa_next;
            if ifa.ifa_addr.is_null() || ifa.ifa_name.is_null() {
                continue;
            }
            let addr = match i32::from((*ifa.ifa_addr).sa_family) {
                libc::AF_INET => {
                    let sin = &*(ifa.ifa_addr as *const libc::sockaddr_in);
                    IpAddr::from(u32::from_be(sin.sin_addr.s_addr).to_be_bytes())
                }
                libc::AF_INET6 => {
                    let sin6 = &*(ifa.ifa_addr as *const libc::sockaddr_in6);
                    IpAddr::from(sin6.sin6_addr.s6_addr)
                }
                _ => continue,
            };
            if addr == ip {
                found = Some(
                    std::ffi::CStr::from_ptr(ifa.ifa_name)
                        .to_string_lossy()
                        .into_owned(),
                );
                break;
            }
        }
        libc::freeifaddrs(head);
        found
    }
}

/// Equal without an early exit, so response time says nothing about how
/// much of a guessed key was right.
fn same_key(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// A browser sends `Origin` on every WebSocket; it must be the page this
/// server handed out, not another site the phone has open. Clients that send
/// none (not a browser) are judged by the key alone.
fn same_origin(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN) else {
        return true;
    };
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok());
    let origin_host = origin.to_str().ok().and_then(|o| {
        o.strip_prefix("http://")
            .or_else(|| o.strip_prefix("https://"))
    });
    matches!((origin_host, host), (Some(o), Some(h)) if o.eq_ignore_ascii_case(h))
}

#[derive(Deserialize)]
struct KeyQuery {
    #[serde(default)]
    k: String,
}

fn allowed(inner: &Inner, key: &str, peer: Peer) -> bool {
    let key_ok = {
        let token = inner.token.read().expect("lock");
        !token.is_empty() && same_key(&token, key)
    };
    key_ok && on_our_network(peer)
}

fn on_our_network(peer: Peer) -> bool {
    let ip = peer.remote.ip();
    if is_local(ip) {
        return true;
    }
    // Only now: the interface lookup is a syscall walk.
    let iface = peer.local.and_then(|l| iface_of(l.ip()));
    let ok = peer_allowed(ip, iface.as_deref());
    if !ok {
        tracing::warn!("remote: refused {ip} (not on the local network)");
    }
    ok
}

async fn page(
    State(inner): State<Arc<Inner>>,
    ConnectInfo(peer): ConnectInfo<Peer>,
    Query(q): Query<KeyQuery>,
) -> Response {
    if !allowed(&inner, &q.k, peer) {
        return (
            StatusCode::FORBIDDEN,
            "linuxmeeter: scan the QR code in linuxmeeter's Settings (Phone remote) to open the remote.",
        )
            .into_response();
    }
    let Some((page, _)) = inner.host.get().and_then(|h| h.asset("phone.html")) else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "linuxmeeter is still starting; reload in a moment.",
        )
            .into_response();
    };
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
            // The key is in this page's URL: never pass it on, never frame it.
            (header::REFERRER_POLICY, "no-referrer"),
            (header::X_FRAME_OPTIONS, "DENY"),
            (header::CONTENT_SECURITY_POLICY, "frame-ancestors 'none'"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        with_id(page),
    )
        .into_response()
}

/// Scripts, styles and fonts of the page. They are the same in every copy of
/// linuxmeeter, so they need no key, only an address of the local network.
async fn asset(
    State(inner): State<Arc<Inner>>,
    ConnectInfo(peer): ConnectInfo<Peer>,
    Path(path): Path<String>,
) -> Response {
    if !on_our_network(peer) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let plain = path.split('/').all(|p| !p.is_empty() && !p.starts_with('.'));
    let file = inner
        .host
        .get()
        .filter(|_| plain)
        .and_then(|h| h.asset(&format!("assets/{path}")));
    match file {
        Some((bytes, mime)) => (
            [
                (header::CONTENT_TYPE, mime.as_str()),
                // The names carry a hash of the content.
                (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            ],
            bytes,
        )
            .into_response(),
        // The script of an earlier version: a phone kept that page.
        None if plain && path.starts_with("phone-") && path.ends_with(".js") => (
            [
                (header::CONTENT_TYPE, "text/javascript"),
                (header::CACHE_CONTROL, "no-store"),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            ],
            LOAD_ANEW,
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Name, icon and start address (with the key) for "Add to Home screen".
async fn manifest(
    State(inner): State<Arc<Inner>>,
    ConnectInfo(peer): ConnectInfo<Peer>,
    Query(q): Query<KeyQuery>,
) -> Response {
    if !allowed(&inner, &q.k, peer) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let manifest = serde_json::json!({
        "name": "linuxmeeter",
        "short_name": "linuxmeeter",
        "start_url": format!("/?k={}", q.k),
        "scope": "/",
        "display": "fullscreen",
        "background_color": "#0a0b0d",
        "theme_color": "#121317",
        "icons": [{ "src": "/icon.png", "sizes": "512x512", "type": "image/png" }],
    });
    (
        [
            (header::CONTENT_TYPE, "application/manifest+json"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        manifest.to_string(),
    )
        .into_response()
}

async fn icon(ConnectInfo(peer): ConnectInfo<Peer>) -> Response {
    if !on_our_network(peer) {
        return StatusCode::FORBIDDEN.into_response();
    }
    ([(header::CONTENT_TYPE, "image/png")], ICON).into_response()
}

async fn ws(
    State(inner): State<Arc<Inner>>,
    ConnectInfo(peer): ConnectInfo<Peer>,
    Query(q): Query<KeyQuery>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    // Before the key check: a key replaced from here on drops this phone too.
    let kicked = inner.kick.subscribe();
    if !same_origin(&headers) || !allowed(&inner, &q.k, peer) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if inner.clients.load(Ordering::Relaxed) >= MAX_CLIENTS {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    upgrade
        .max_message_size(MAX_MESSAGE)
        .max_frame_size(MAX_MESSAGE)
        .on_upgrade(move |socket| client(socket, inner, kicked))
}

async fn client(mut socket: WebSocket, inner: Arc<Inner>, mut kicked: watch::Receiver<u64>) {
    let n = inner.clients.fetch_add(1, Ordering::Relaxed) + 1;
    (inner.on_clients)(n);
    let mut rx = inner.tx.subscribe();

    // Start with the look and the full state.
    if let Some(host) = inner.host.get() {
        let msg = settings_message(&inner, host.settings());
        if let Ok(text) = serde_json::to_string(&msg) {
            let _ = socket.send(Message::Text(text.into())).await;
        }
    }
    if let Some(text) = state_message(&inner) {
        let _ = socket.send(Message::Text(text.into())).await;
    }

    loop {
        tokio::select! {
            msg = socket.recv() => {
                let Some(Ok(msg)) = msg else { break };
                let Message::Text(text) = msg else { continue };
                let Ok(cmd) = serde_json::from_str::<ClientCmd>(text.as_str()) else { continue };
                if matches!(cmd, ClientCmd::Ping) {
                    let pong = serde_json::to_string(&ServerMsg::Pong).unwrap_or_default();
                    if socket.send(Message::Text(pong.into())).await.is_err() {
                        break;
                    }
                    continue;
                }
                handle(&inner, cmd);
            }
            out = rx.recv() => match out {
                Ok(text) => {
                    if socket.send(Message::Text(text.as_ref().into())).await.is_err() {
                        break;
                    }
                }
                // Slow phone: skip what it missed. A state may have been among
                // it and the next one can be hours away, so send the current.
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    if let Some(text) = state_message(&inner) {
                        if socket.send(Message::Text(text.into())).await.is_err() {
                            break;
                        }
                    }
                }
                Err(broadcast::error::RecvError::Closed) => break,
            },
            _ = kicked.changed() => break,
        }
    }
    let _ = socket.send(Message::Close(None)).await;
    let n = inner.clients.fetch_sub(1, Ordering::Relaxed) - 1;
    (inner.on_clients)(n);
}

/// The current mixer state as a message for a phone.
fn state_message(inner: &Inner) -> Option<String> {
    let state = inner.state.read().expect("lock").clone()?;
    serde_json::to_string(&ServerMsg::State { state: &state }).ok()
}

/// Keep `v` in a range; JSON has no NaN, but a huge number becomes infinite.
fn within(v: &mut f32, min: f32, max: f32) {
    *v = if v.is_finite() { v.clamp(min, max) } else { min };
}

/// The ranges of the window's own controls, whatever a phone sends.
fn tame_eq(mut eq: EqParams) -> EqParams {
    let tame = |b: &mut EqBand| {
        within(&mut b.freq_hz, 20.0, 20_000.0);
        within(&mut b.gain_db, -18.0, 18.0);
        within(&mut b.q, 0.1, 10.0);
    };
    eq.bands.iter_mut().for_each(tame);
    eq.color.iter_mut().for_each(tame);
    eq
}

fn tame_comp(mut p: CompParams) -> CompParams {
    within(&mut p.threshold_db, -60.0, 0.0);
    within(&mut p.ratio, 1.0, 20.0);
    within(&mut p.attack_ms, 0.1, 500.0);
    within(&mut p.release_ms, 10.0, 2000.0);
    within(&mut p.makeup_db, -12.0, 24.0);
    p
}

fn tame_gate(mut p: GateParams) -> GateParams {
    within(&mut p.threshold_db, -70.0, 0.0);
    within(&mut p.attack_ms, 0.1, 500.0);
    within(&mut p.release_ms, 10.0, 2000.0);
    within(&mut p.hold_ms, 1.0, 1000.0);
    p
}

fn tame_limiter(mut p: LimiterParams) -> LimiterParams {
    within(&mut p.threshold_db, -12.0, 0.0);
    within(&mut p.release_ms, 1.0, 2000.0);
    p
}

fn handle(inner: &Arc<Inner>, cmd: ClientCmd) {
    // These emit no state (whoever drags is ahead of the engine anyway); the
    // window and the other phones follow through a refresh.
    let quiet = matches!(
        cmd,
        ClientCmd::Gain { .. }
            | ClientCmd::Gate { .. }
            | ClientCmd::Comp { .. }
            | ClientCmd::Eq { .. }
            | ClientCmd::Limiter { .. }
            | ClientCmd::BusEq { .. }
    );
    let Some(cmd) = engine_command(inner, cmd) else {
        return;
    };
    let _ = inner.cmd_tx.send(cmd);
    if quiet {
        refresh_soon(inner);
    }
}

fn engine_command(inner: &Inner, cmd: ClientCmd) -> Option<EngineCommand> {
    Some(match cmd {
        ClientCmd::Gain { target, mut db } => {
            within(&mut db, lm_protocol::taper::MIN_DB, lm_protocol::taper::MAX_DB);
            EngineCommand::SetGain { target, db }
        }
        ClientCmd::Mute { target, mute } => EngineCommand::SetMute { target, mute },
        ClientCmd::Mics { mute } => EngineCommand::SetMicsMute { mute },
        ClientCmd::Solo { strip, solo } => EngineCommand::SetSolo { strip, solo },
        ClientCmd::Denoise { strip, on } => EngineCommand::SetDenoise { strip, on },
        ClientCmd::Route { strip, bus, on } => EngineCommand::SetRoute { strip, bus, on },
        ClientCmd::Gate { strip, params } => EngineCommand::SetGateParams {
            strip,
            params: tame_gate(params),
        },
        ClientCmd::Comp { strip, params } => EngineCommand::SetCompParams {
            strip,
            params: tame_comp(params),
        },
        ClientCmd::Eq { strip, params } => EngineCommand::SetEqParams {
            strip,
            params: tame_eq(params),
        },
        ClientCmd::Limiter { bus, params } => EngineCommand::SetLimiterParams {
            bus,
            params: tame_limiter(params),
        },
        ClientCmd::BusEq { bus, params } => EngineCommand::SetBusEqParams {
            bus,
            params: tame_eq(params),
        },
        ClientCmd::StripDevice { strip, hw_key, channels } => EngineCommand::SetStripDevice {
            strip,
            hw_key: known_device(inner, hw_key)?,
            channels,
        },
        ClientCmd::BusTarget { bus, hw_key, channels } => EngineCommand::SetBusTarget {
            bus,
            hw_key: known_device(inner, hw_key)?,
            channels,
        },
        ClientCmd::AppStrip { app, strip, profile } => {
            EngineCommand::SetAppStrip { profile, app, strip }
        }
        ClientCmd::DefaultOutput { on } => EngineCommand::SetDefaultOutput { on },
        ClientCmd::VolumeDevice { node } => EngineCommand::SetVolumeDevice {
            node: match node {
                Some(n) => Some(known_device(inner, n)?),
                None => None,
            },
        },
        ClientCmd::Rename { target, label } => EngineCommand::Rename { target, label },
        // Switch between saved profiles only; `SaveProfile` creates one.
        ClientCmd::Profile { name } => {
            if !lm_engine::persist::list_profiles().contains(&name) {
                return None;
            }
            EngineCommand::LoadProfile { name }
        }
        // Never over an existing profile.
        ClientCmd::SaveProfile { name } => {
            let name = lm_protocol::clean_profile_name(&name)?;
            if lm_engine::persist::list_profiles().contains(&name) {
                return None;
            }
            EngineCommand::SaveProfileAs { name }
        }
        ClientCmd::DeleteProfile { name } => EngineCommand::DeleteProfile { name },
        ClientCmd::AddStrip { kind } => EngineCommand::AddStrip { kind, hw_key: None },
        ClientCmd::RemoveStrip { strip } => EngineCommand::RemoveStrip { strip },
        ClientCmd::AddBus { hardware } => EngineCommand::AddBus { hardware },
        ClientCmd::RemoveBus { bus } => EngineCommand::RemoveBus { bus },
        ClientCmd::Ping => return None,
        ClientCmd::Set { setting } => {
            if let Some(host) = inner.host.get() {
                host.set(setting);
            }
            return None;
        }
    })
}

/// `name` if it is a device in the current state, or one a strip or bus
/// already uses (unplugged right now): the name ends up in config files and
/// links, so nothing made up gets through.
fn known_device(inner: &Inner, name: String) -> Option<String> {
    let state = inner.state.read().expect("lock");
    let s = state.as_ref()?;
    let used = s.strips.iter().map(|x| &x.hw_key).chain(s.buses.iter().map(|b| &b.target_hw_key));
    let known = s.devices.iter().any(|d| d.node_name == name)
        || used.flatten().any(|k| *k == name)
        || s.volume_device.as_ref() == Some(&name);
    known.then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_local_addresses_are_served() {
        for ok in [
            "127.0.0.1",
            "192.168.1.20",
            "10.0.0.5",
            "172.16.3.4",
            "169.254.1.1",
            "::1",
            "fd12::1",
            "fe80::1",
            "::ffff:192.168.0.2",
        ] {
            assert!(is_local(ok.parse().unwrap()), "{ok}");
        }
        for bad in [
            "8.8.8.8",
            "100.101.102.103",
            "100.128.0.1",
            "2001:db8::1",
            "::ffff:1.1.1.1",
        ] {
            assert!(!is_local(bad.parse().unwrap()), "{bad}");
        }
    }

    #[test]
    fn cgnat_needs_tailscale() {
        let ts: IpAddr = "100.101.102.103".parse().unwrap();
        assert!(peer_allowed(ts, Some("tailscale0")));
        // An ISP's CGNAT: same range, but on the ordinary uplink.
        assert!(!peer_allowed(ts, Some("eth0")));
        assert!(!peer_allowed(ts, Some("wlp3s0")));
        assert!(!peer_allowed(ts, None));
        assert!(!peer_allowed(
            "::ffff:100.64.0.1".parse().unwrap(),
            Some("eth0")
        ));
        assert!(!peer_allowed(
            "100.128.0.1".parse().unwrap(),
            Some("tailscale0")
        ));
        assert!(!peer_allowed(
            "8.8.8.8".parse().unwrap(),
            Some("tailscale0")
        ));
        assert!(peer_allowed("192.168.1.2".parse().unwrap(), None));
    }

    #[test]
    fn loopback_has_an_interface() {
        assert_eq!(
            iface_of("127.0.0.1".parse().unwrap()).as_deref(),
            Some("lo")
        );
        assert_eq!(
            iface_of("::ffff:127.0.0.1".parse().unwrap()).as_deref(),
            Some("lo")
        );
        assert_eq!(iface_of("192.0.2.77".parse().unwrap()), None);
    }

    #[test]
    fn keys_compare_exactly() {
        assert!(same_key("abc123", "abc123"));
        assert!(!same_key("abc123", "abc124"));
        assert!(!same_key("abc123", "abc12"));
        assert!(!same_key("abc123", ""));
    }

    #[test]
    fn websockets_from_other_sites_are_refused() {
        let h = |origin: Option<&str>, host: &str| {
            let mut m = HeaderMap::new();
            m.insert(header::HOST, host.parse().unwrap());
            if let Some(o) = origin {
                m.insert(header::ORIGIN, o.parse().unwrap());
            }
            same_origin(&m)
        };
        assert!(h(Some("http://192.168.1.5:8723"), "192.168.1.5:8723"));
        assert!(h(None, "192.168.1.5:8723"));
        assert!(!h(Some("http://evil.example"), "192.168.1.5:8723"));
        assert!(!h(Some("http://192.168.1.5:8724"), "192.168.1.5:8723"));
        assert!(!h(Some("null"), "192.168.1.5:8723"));
    }

    #[test]
    fn commands_parse_from_the_page() {
        let c: ClientCmd =
            serde_json::from_str(r#"{"cmd":"gain","target":{"strip":3},"db":-6.5}"#)
                .unwrap();
        assert!(matches!(
            c,
            ClientCmd::Gain {
                target: Target::Strip { strip: 3 },
                ..
            }
        ));
        let c: ClientCmd =
            serde_json::from_str(r#"{"cmd":"mute","target":{"bus":"B1"},"mute":true}"#).unwrap();
        assert!(matches!(
            c,
            ClientCmd::Mute {
                target: Target::Bus { bus: BusId::B1 },
                mute: true
            }
        ));
        let c: ClientCmd = serde_json::from_str(r#"{"cmd":"mics","mute":false}"#).unwrap();
        assert!(matches!(c, ClientCmd::Mics { mute: false }));
        let c: ClientCmd = serde_json::from_str(r#"{"cmd":"profile","name":"Gaming"}"#).unwrap();
        assert!(matches!(c, ClientCmd::Profile { .. }));
    }

    fn remote_with(state: AppState) -> Arc<Remote> {
        let (tx, _rx) = pipewire::channel::channel();
        Remote::new(tx, Arc::new(RwLock::new(Some(state))), |_| {})
    }

    fn parse(json: &str) -> ClientCmd {
        serde_json::from_str(json).unwrap_or_else(|e| panic!("{json}: {e}"))
    }

    /// The shapes `src/lib/phoneIpc.ts` sends (pinned there as well).
    #[test]
    fn every_page_command_parses() {
        let band = r#"{"kind":"peak","freqHz":1000,"gainDb":3,"q":1}"#;
        let eq = format!(r#"{{"enabled":true,"bands":[{band}],"color":[]}}"#);
        for json in [
            r#"{"cmd":"solo","strip":1,"solo":true}"#,
            r#"{"cmd":"route","strip":1,"bus":"A2","on":true}"#,
            r#"{"cmd":"denoise","strip":1,"on":true}"#,
            r#"{"cmd":"gate","strip":1,"params":{"enabled":true,"thresholdDb":-40,"attackMs":20,"releaseMs":100,"holdMs":50}}"#,
            r#"{"cmd":"comp","strip":1,"params":{"enabled":true,"thresholdDb":-18,"ratio":4,"attackMs":20,"releaseMs":100,"makeupDb":0}}"#,
            &format!(r#"{{"cmd":"eq","strip":1,"params":{eq}}}"#),
            &format!(r#"{{"cmd":"busEq","bus":"A1","params":{eq}}}"#),
            r#"{"cmd":"limiter","bus":"A1","params":{"enabled":true,"thresholdDb":-1,"releaseMs":50}}"#,
            r#"{"cmd":"stripDevice","strip":1,"hwKey":"alsa_input.x","channels":[1,4294967295]}"#,
            r#"{"cmd":"busTarget","bus":"A1","hwKey":"alsa_output.x","channels":null}"#,
            r#"{"cmd":"appStrip","app":"Firefox","strip":null,"profile":"TV"}"#,
            r#"{"cmd":"defaultOutput","on":true}"#,
            r#"{"cmd":"volumeDevice","node":null}"#,
            r#"{"cmd":"rename","target":{"bus":"A1"},"label":"Desk"}"#,
            r#"{"cmd":"saveProfile","name":"New"}"#,
            r#"{"cmd":"deleteProfile","name":"Old"}"#,
            r#"{"cmd":"addStrip","kind":"virtual"}"#,
            r#"{"cmd":"removeStrip","strip":4}"#,
            r#"{"cmd":"addBus","hardware":false}"#,
            r#"{"cmd":"removeBus","bus":"B3"}"#,
            r#"{"cmd":"ping"}"#,
        ] {
            parse(json);
        }
        for (json, want) in [
            (r#"{"cmd":"set","setting":{"theme":"console"}}"#, Setting::Theme("console".into())),
            (r#"{"cmd":"set","setting":{"micTone":false}}"#, Setting::MicTone(false)),
            (r#"{"cmd":"set","setting":{"sharedAppRules":true}}"#, Setting::SharedAppRules(true)),
            (r#"{"cmd":"set","setting":{"channelSelectors":true}}"#, Setting::ChannelSelectors(true)),
            (r#"{"cmd":"set","setting":{"notifications":true}}"#, Setting::Notifications(true)),
            (r#"{"cmd":"set","setting":{"autostart":true}}"#, Setting::Autostart(true)),
        ] {
            assert!(matches!(parse(json), ClientCmd::Set { setting } if setting == want), "{json}");
        }
    }

    #[test]
    fn a_full_eq_fits_into_one_message() {
        let band = r#"{"kind":"high_shelf","freqHz":12345.678901234567,"gainDb":-12.345678901234567,"q":1.2345678901234567}"#;
        let bands = [band; lm_protocol::MAX_EQ_BANDS].join(",");
        let color = [band; 4].join(",");
        let json = format!(r#"{{"cmd":"eq","strip":1,"params":{{"enabled":true,"bands":[{bands}],"color":[{color}]}}}}"#);
        assert!(json.len() < MAX_MESSAGE, "{}", json.len());
    }

    #[test]
    fn values_from_a_phone_stay_in_range() {
        let r = remote_with(AppState::default());
        let run = |json: &str| engine_command(&r.inner, parse(json)).unwrap();
        assert!(matches!(run(r#"{"cmd":"gain","target":{"strip":1},"db":500}"#),
            EngineCommand::SetGain { db, .. } if db == lm_protocol::taper::MAX_DB));
        let eq = run(r#"{"cmd":"eq","strip":1,"params":{"enabled":true,"bands":[{"kind":"peak","freqHz":1e30,"gainDb":90,"q":0}],"color":[]}}"#);
        let EngineCommand::SetEqParams { params, .. } = eq else { panic!() };
        let b = params.bands[0];
        assert_eq!((b.freq_hz, b.gain_db, b.q), (20_000.0, 18.0, 0.1));
        let comp = run(r#"{"cmd":"comp","strip":1,"params":{"enabled":true,"thresholdDb":-18,"ratio":0,"attackMs":20,"releaseMs":100,"makeupDb":1e40}}"#);
        assert!(matches!(comp, EngineCommand::SetCompParams { params, .. }
            if params.ratio == 1.0 && params.makeup_db == -12.0));
    }

    #[test]
    fn only_devices_that_exist_can_be_picked() {
        let mut state = AppState::default();
        state.devices.push(lm_protocol::DeviceInfo {
            node_name: "alsa_output.desk".into(),
            description: "Desk".into(),
            media_class: "Audio/Sink".into(),
            serial: 1,
            channels: 2,
            id: 5,
        });
        let r = remote_with(state);
        let run = |json: &str| engine_command(&r.inner, parse(json));
        assert!(run(r#"{"cmd":"busTarget","bus":"A1","hwKey":"alsa_output.desk","channels":null}"#).is_some());
        assert!(run(r#"{"cmd":"busTarget","bus":"A1","hwKey":"made.up","channels":null}"#).is_none());
        assert!(run(r#"{"cmd":"volumeDevice","node":"made.up"}"#).is_none());
        assert!(run(r#"{"cmd":"volumeDevice","node":null}"#).is_some());
    }

    #[test]
    fn meter_values_are_short() {
        let text = serde_json::to_string(&[round1(-23.456_789), round1(f32::NEG_INFINITY)]).unwrap();
        assert_eq!(text, "[-23.5,-90.0]");
    }

    #[test]
    fn the_local_name_changes_with_the_key_and_hides_it() {
        let name = local_name("00112233445566778899aabbccddeeff");
        assert!(name.starts_with("linuxmeeter-") && name.ends_with(".local"));
        assert_eq!(name.len(), "linuxmeeter-12345678.local".len());
        assert_eq!(name, local_name("00112233445566778899aabbccddeeff"));
        assert_ne!(name, local_name("10112233445566778899aabbccddeeff"));
    }

    #[test]
    fn a_page_knows_which_version_it_is() {
        let html = br#"<html lang="en" data-phone><script src="a.js">"#.to_vec();
        let served = String::from_utf8(with_id(html.clone())).unwrap();
        assert!(served.contains(&format!(r#"<html lang="en" data-phone data-page="{}">"#, page_id(&html))), "{served}");
        assert_ne!(page_id(&html), page_id(br#"<html lang="en" data-phone><script src="b.js">"#));
        assert_eq!(serde_json::to_string(&ServerMsg::Pong).unwrap(), r#"{"type":"pong"}"#);
    }

    struct FakeHost;
    impl Host for FakeHost {
        fn asset(&self, path: &str) -> Option<(Vec<u8>, String)> {
            matches!(path, "phone.html" | "assets/x.js")
                .then(|| (path.as_bytes().to_vec(), "text/javascript".into()))
        }
        fn settings(&self) -> UiSettings {
            UiSettings {
                theme: "standard".into(),
                notifications: false,
                mic_tone: false,
                shared_app_rules: false,
                channel_selectors: false,
                autostart: false,
                version: "1".into(),
            }
        }
        fn set(&self, _: Setting) {}
    }

    fn get_path(port: u16, path: &str) -> String {
        use std::io::{Read, Write};
        let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(s, "GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }

    #[test]
    fn the_page_needs_the_key_and_only_its_files_are_served() {
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let r = remote_with(AppState::default());
        r.start(port, "key").unwrap();
        assert!(get_path(port, "/?k=key").contains("503"), "the app is still starting");
        r.set_host(Box::new(FakeHost));
        assert!(get_path(port, "/?k=key").contains("phone.html"));
        for refused in ["/", "/?k=wrong", "/manifest.webmanifest"] {
            assert!(get_path(port, refused).contains("403"), "{refused}");
        }
        assert!(get_path(port, "/manifest.webmanifest?k=key").contains("/?k=key"));
        assert!(get_path(port, "/assets/x.js").contains("200 OK"));
        let old = get_path(port, "/assets/phone-0ld.js");
        assert!(old.contains("200 OK") && old.contains("no-store") && old.contains("location.replace"), "{old}");
        for missing in ["/assets/../phone.html", "/assets/%2e%2e/phone.html", "/assets//x.js", "/index.html"] {
            assert!(get_path(port, missing).contains("404"), "{missing}");
        }
        r.stop();
    }

    /// Opens the phone's WebSocket; the reply's status line, plus the socket.
    fn open_ws(port: u16, key: &str) -> (String, std::net::TcpStream) {
        use std::io::{Read, Write};
        let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(
            s,
            "GET /ws?k={key} HTTP/1.1\r\nHost: x\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\
             Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
        )
        .unwrap();
        let mut head = Vec::new();
        let mut b = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") && s.read(&mut b).unwrap_or(0) == 1 {
            head.push(b[0]);
        }
        let head = String::from_utf8_lossy(&head);
        (head.lines().next().unwrap_or_default().to_string(), s)
    }

    /// True once the server ends the connection.
    fn is_dropped(mut s: std::net::TcpStream) -> bool {
        use std::io::Read;
        let mut buf = [0u8; 256];
        loop {
            match s.read(&mut buf) {
                Ok(0) => return true,
                Ok(_) => continue,
                Err(e) => return e.kind() == std::io::ErrorKind::ConnectionReset,
            }
        }
    }

    /// REGRESSION: phones reconnect as soon as the port answers after an
    /// update, before the page can be served. They were never told which page
    /// is current and kept the old one.
    #[test]
    fn a_phone_that_is_early_still_hears_about_the_new_page() {
        use std::io::Read;
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let r = remote_with(AppState::default());
        r.start(port, "key").unwrap();
        let (status, mut phone) = open_ws(port, "key");
        assert!(status.contains("101"), "{status}");
        while r.clients() == 0 {
            std::thread::sleep(Duration::from_millis(5));
        }
        r.set_host(Box::new(FakeHost));
        let want = format!(r#""page":"{}""#, page_id(b"phone.html"));
        let mut got = String::new();
        let mut buf = [0u8; 4096];
        while !got.contains(&want) {
            let n = phone.read(&mut buf).expect("the settings arrive");
            assert!(n > 0, "{got}");
            got.push_str(&String::from_utf8_lossy(&buf[..n]));
        }
        r.stop();
    }

    /// REGRESSION: "new code" restarted the server on the same port, which
    /// failed while the old one still held it — or left phones with the old
    /// key connected. Switching off and on again had the same race.
    #[test]
    fn a_new_key_drops_phones_and_keeps_serving() {
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let (cmd_tx, _cmd_rx) = pipewire::channel::channel();
        let r = Remote::new(cmd_tx, Arc::new(RwLock::new(None)), |_| {});
        r.start(port, "old").unwrap();
        let (status, phone) = open_ws(port, "old");
        assert!(status.contains("101"), "{status}");

        r.start(port, "new").unwrap();
        assert!(is_dropped(phone), "the old key's phone must be disconnected");
        assert!(open_ws(port, "old").0.contains("403"));
        let (status, phone) = open_ws(port, "new");
        assert!(status.contains("101"), "{status}");

        r.stop();
        r.start(port, "new").unwrap();
        assert!(is_dropped(phone), "switching off must disconnect phones");
        assert!(open_ws(port, "new").0.contains("101"));
        r.stop();
    }

    #[test]
    fn tokens_are_random_hex() {
        let a = new_token();
        assert_eq!(a.len(), 32);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, new_token());
    }
}
