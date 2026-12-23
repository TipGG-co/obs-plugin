//! The TipGG account: pairing, the profile's widgets, and the realtime connection that brings confirmed tips.
//!
//! One background thread follows the account (`run`). The panel's clicks change the state and wake it.

use std::collections::VecDeque;
use std::io::ErrorKind;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tungstenite::client::IntoClientRequest;
use tungstenite::http::HeaderValue;
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{Error, Message};

use crate::tipgg::{self, Fail, ORIGINS, Pairing, Widget};
use crate::{lock, obs};

/// TipGG's overlay client pings at this rate.
const PING_EVERY: Duration = Duration::from_secs(25);
/// Two missed answers: the connection is gone even if the socket has not noticed.
const SILENCE: Duration = Duration::from_secs(60);
const NETWORK_TIMEOUT: Duration = Duration::from_secs(15);
/// How often a quiet connection looks at whether the streamer disconnected or OBS is closing.
const TICK: Duration = Duration::from_secs(1);
const MAX_MESSAGE: usize = 64 * 1024;
const MAX_TIPS: usize = 100;
/// The gateway's replay overlaps a little, so this many delivered event IDs are remembered.
const MAX_SEEN: usize = 1000;

pub struct State {
    token: Option<String>,
    pub account: Option<String>,
    pub pairing: Option<Pairing>,
    /// `None` until TipGG has answered once.
    pub widgets: Option<Vec<Widget>>,
    /// Newest first. Kept until OBS closes or the account changes.
    pub tips: VecDeque<Tip>,
    pub online: bool,
    /// What went wrong or needs saying, by name; the panel words it.
    pub notice: Option<&'static str>,
}

impl State {
    pub fn signed_in(&self) -> bool {
        self.token.is_some()
    }
}

static STATE: Mutex<State> = Mutex::new(State {
    token: None,
    account: None,
    pairing: None,
    widgets: None,
    tips: VecDeque::new(),
    online: false,
    notice: None,
});
static THREAD: Mutex<Option<Thread>> = Mutex::new(None);
static STOPPING: AtomicBool = AtomicBool::new(false);

/// A confirmed tip. The name and the message are untrusted supporter text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Tip {
    pub id: String,
    pub at: String,
    pub name: String,
    pub message: String,
    pub amount: i64,
    pub currency: String,
}

pub fn read<R>(look: impl FnOnce(&State) -> R) -> R {
    look(&lock(&STATE))
}

fn update<R>(change: impl FnOnce(&mut State) -> R) -> R {
    change(&mut lock(&STATE))
}

pub fn set_notice(notice: Option<&'static str>) {
    update(|state| state.notice = notice);
}

fn wake() {
    if let Some(thread) = lock(&THREAD).as_ref() {
        thread.unpark();
    }
}

fn stopping() -> bool {
    STOPPING.load(Ordering::Relaxed)
}

/// Called once OBS has loaded its scenes.
pub fn start() {
    update(|state| {
        state.token = obs::setting(c"DeviceToken");
        state.account = state.token.as_ref().and_then(|_| obs::setting(c"Account"));
    });
    match thread::Builder::new()
        .name("tipgg-session".into())
        .spawn(run)
    {
        Ok(handle) => *lock(&THREAD) = Some(handle.thread().clone()),
        Err(error) => obs::log(&format!("the session thread could not start: {error}")),
    }
}

pub fn stop() {
    STOPPING.store(true, Ordering::Relaxed);
    wake();
}

/// Another scene collection was opened: its TipGG sources may hold old links.
pub fn relink() {
    if let Some(widgets) = read(|state| state.widgets.clone()) {
        obs::place(&widgets, |_| false);
    }
}

fn run() {
    let mut inbox = Inbox::default();
    let mut account = None;
    let mut attempt = 0;
    while !stopping() {
        let (token, pairing) = read(|state| (state.token.clone(), state.pairing.clone()));
        if token != account {
            // A new account starts from live events, never from another account's cursor.
            inbox = Inbox::default();
            attempt = 0;
            account.clone_from(&token);
        }
        match (token, pairing) {
            (Some(token), _) => {
                if load_widgets(&token).is_ok() {
                    listen(&token, &mut inbox, &mut attempt);
                }
                update(|state| state.online = false);
                if is_current(&token) {
                    thread::park_timeout(backoff(attempt));
                    attempt += 1;
                }
            }
            (None, Some(pairing)) => {
                // A click on Connect or Cancel wakes the thread early; the loop then looks again.
                thread::park_timeout(Duration::from_secs(pairing.interval.clamp(1, 30)));
                if read(|state| {
                    state
                        .pairing
                        .as_ref()
                        .is_some_and(|now| now.device_code == pairing.device_code)
                }) {
                    collect(&pairing);
                }
            }
            (None, None) => thread::park(),
        }
    }
}

/// `1 s × 2^attempt` up to 30 s, scaled by 50–100 % so many plugins do not reconnect in step.
fn backoff(attempt: u32) -> Duration {
    let mut byte = [255u8];
    // Without OS randomness the delay is just not spread out.
    let _ = getrandom::fill(&mut byte);
    let base = Duration::from_secs(1 << attempt.min(5)).min(Duration::from_secs(30));
    base.mul_f64(0.5 + f64::from(byte[0]) / 510.0)
}

fn is_current(token: &str) -> bool {
    !stopping() && read(|state| state.token.as_deref() == Some(token))
}

/// Starts pairing and opens TipGG's approval page. The session thread polls for the answer.
pub fn connect() -> Result<(), Fail> {
    let pairing = tipgg::start_pairing(&device_name())?;
    open_approval(&pairing);
    update(|state| state.pairing = Some(pairing));
    wake();
    Ok(())
}

/// `OBS Studio (<computer>)`, shown to the streamer in TipGG's device list.
fn device_name() -> String {
    let computer = if cfg!(windows) {
        std::env::var("COMPUTERNAME").ok()
    } else {
        std::process::Command::new("hostname")
            .output()
            .ok()
            .and_then(|output| String::from_utf8(output.stdout).ok())
    };
    match computer
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        Some(name) => format!("OBS Studio ({})", name.chars().take(80).collect::<String>()),
        None => "OBS Studio".into(),
    }
}

pub fn open_approval(pairing: &Pairing) {
    // The address comes from the server and is handed to the system: only a page of TipGG's own site is opened.
    let own = pairing
        .verification_url
        .strip_prefix(&ORIGINS.web)
        .is_some_and(|rest| rest.starts_with('/'));
    if own
        && pairing
            .verification_url
            .bytes()
            .all(|b| b.is_ascii_graphic())
    {
        open_browser(&pairing.verification_url);
    } else {
        obs::log("TipGG's approval page is not on its own site; not opened");
    }
}

pub fn open_browser(url: &str) {
    let (program, args): (_, &[&str]) = if cfg!(windows) {
        ("rundll32", &["url.dll,FileProtocolHandler", url])
    } else if cfg!(target_os = "macos") {
        ("open", &[url])
    } else {
        ("xdg-open", &[url])
    };
    match std::process::Command::new(program).args(args).spawn() {
        // Waited for on its own thread, so no finished process is left behind on macOS and Linux.
        Ok(mut child) => drop(thread::spawn(move || child.wait())),
        Err(error) => obs::log(&format!("could not open the browser: {error}")),
    }
}

pub fn cancel() {
    update(|state| state.pairing = None);
    wake();
}

/// One poll of a pairing. Once approved the account is signed in and the pairing is over.
fn collect(pairing: &Pairing) {
    let failed = |notice| {
        update(|state| {
            state.pairing = None;
            state.notice = Some(notice);
        });
    };
    match tipgg::collect_pairing(&pairing.device_code) {
        Ok(Some(token)) => {
            obs::set_setting(c"DeviceToken", Some(&token));
            update(|state| {
                state.token = Some(token.clone());
                state.pairing = None;
                state.notice = None;
                state.tips.clear();
            });
            load_account(&token);
        }
        Ok(None) => {}
        Err(Fail::NotFound) => failed("expired"),
        // The network or TipGG is having a moment: keep polling until the code expires.
        Err(Fail::Unreachable | Fail::Busy) => {}
        Err(fail) => failed(fail.notice()),
    }
}

fn load_account(token: &str) {
    if let Ok(account) = tipgg::account(token) {
        obs::set_setting(c"Account", Some(&account));
        update(|state| state.account = Some(account));
    }
}

fn forget(notice: Option<&'static str>) {
    obs::set_setting(c"DeviceToken", None);
    obs::set_setting(c"Account", None);
    update(|state| {
        *state = State {
            token: None,
            account: None,
            pairing: None,
            widgets: None,
            tips: VecDeque::new(),
            online: false,
            notice,
        }
    });
    wake();
}

pub fn disconnect() {
    let Some(token) = read(|state| state.token.clone()) else {
        return;
    };
    let told = tipgg::sign_out(&token);
    forget(match told {
        Ok(()) | Err(Fail::Revoked) => None,
        Err(_) => Some("disconnected_here_only"),
    });
}

/// Fetches the widgets and gives the sources in OBS their current links.
fn load_widgets(token: &str) -> Result<Vec<Widget>, Fail> {
    let loaded = tipgg::widgets(token);
    if !is_current(token) {
        return Err(Fail::Unreachable); // the streamer disconnected meanwhile
    }
    match &loaded {
        Ok(widgets) => {
            obs::place(widgets, |_| false);
            update(|state| {
                state.widgets = Some(widgets.clone());
                if matches!(state.notice, Some("unreachable" | "busy" | "server")) {
                    state.notice = None;
                }
            });
            if read(|state| state.account.is_none()) {
                load_account(token);
            }
        }
        Err(Fail::Revoked) => forget(Some("revoked")),
        Err(fail) => set_notice(Some(fail.notice())),
    }
    loaded
}

/// Adds one widget, or all of them, to the current scene with links as they are on TipGG right now.
pub fn add(widget_id: Option<&str>) {
    let Some(token) = read(|state| state.token.clone()) else {
        return;
    };
    let Ok(widgets) = load_widgets(&token) else {
        return;
    };
    if !obs::place(&widgets, |widget| {
        widget_id.is_none_or(|id| id == widget.id)
    }) {
        set_notice(Some("no_scene"));
    }
}

/// Follows the profile's events until the connection ends.
/// The plugin sends only `ping` and `resume`.
fn listen(token: &str, inbox: &mut Inbox, attempt: &mut u32) {
    let Some((mut socket, tcp)) = open_socket(token) else {
        return;
    };
    if let Some(resume) = inbox.resume_message()
        && socket.send(Message::text(resume)).is_err()
    {
        return;
    }
    if tcp.set_read_timeout(Some(TICK)).is_err() {
        return;
    }
    *attempt = 0;
    update(|state| state.online = true);
    let (mut heard, mut pinged) = (Instant::now(), Instant::now());
    while is_current(token) && heard.elapsed() < SILENCE {
        if pinged.elapsed() >= PING_EVERY {
            if socket.send(Message::text(r#"{"type":"ping"}"#)).is_err() {
                return;
            }
            pinged = Instant::now();
        }
        match socket.read() {
            Ok(message) => {
                heard = Instant::now();
                let Message::Text(frame) = message else {
                    continue;
                };
                match inbox.accept(&frame) {
                    Some(Event::Tip(tip)) => update(|state| {
                        state.tips.push_front(tip);
                        state.tips.truncate(MAX_TIPS);
                    }),
                    Some(Event::WidgetsChanged) if load_widgets(token) == Err(Fail::Revoked) => {
                        return;
                    }
                    _ => {}
                }
            }
            // Nothing arrived within a tick (Windows says TimedOut, the others WouldBlock).
            Err(Error::Io(error))
                if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            // Closed or broken. The next round asks TipGG for the widgets first, which tells a revoked token apart.
            Err(_) => return,
        }
    }
    let _ = socket.close(None);
    let _ = socket.flush();
}

type Socket = tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<TcpStream>>;

/// The realtime socket, and a handle to its TCP stream for changing the read timeout.
fn open_socket(token: &str) -> Option<(Socket, TcpStream)> {
    let url = format!("ws{}/studio", ORIGINS.realtime.strip_prefix("http")?);
    let mut request = url.into_client_request().ok()?;
    // A header, not the query string: proxies log URLs.
    let mut header = HeaderValue::from_str(token).ok()?;
    header.set_sensitive(true);
    request.headers_mut().insert(tipgg::TOKEN_HEADER, header);

    let host = request.uri().host()?.to_owned();
    let port = request
        .uri()
        .port_u16()
        .unwrap_or(if request.uri().scheme_str() == Some("wss") {
            443
        } else {
            80
        });
    let tcp = (host, port)
        .to_socket_addrs()
        .ok()?
        .find_map(|address| TcpStream::connect_timeout(&address, NETWORK_TIMEOUT).ok())?;
    tcp.set_read_timeout(Some(NETWORK_TIMEOUT)).ok()?;
    tcp.set_write_timeout(Some(NETWORK_TIMEOUT)).ok()?;
    let handle = tcp.try_clone().ok()?;
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE))
        .max_frame_size(Some(MAX_MESSAGE));
    match tungstenite::client_tls_with_config(request, tcp, Some(config), None) {
        Ok((socket, _)) => Some((socket, handle)),
        Err(error) => {
            obs::log(&format!("realtime did not connect: {error}"));
            None
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Event {
    Tip(Tip),
    /// A widget was published or a link was replaced: the sources in OBS may need new links.
    WidgetsChanged,
}

/// Parses gateway frames, drops events already delivered, and keeps the cursor to resume from.
#[derive(Default)]
struct Inbox {
    seen: VecDeque<String>,
}

impl Inbox {
    /// Frames that are not events, duplicates, and event types or versions this build does not know are ignored.
    fn accept(&mut self, frame: &str) -> Option<Event> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Envelope {
            id: String,
            #[serde(rename = "type")]
            kind: String,
            version: u32,
            #[serde(default)]
            occurred_at: String,
            #[serde(default)]
            data: Value,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct TipData {
            display_name: String,
            amount: Money,
            message: String,
        }
        #[derive(Deserialize)]
        struct Money {
            amount: i64,
            currency: String,
        }

        let event: Envelope = serde_json::from_str(frame).ok()?;
        if !event.id.starts_with("evt_") || self.seen.contains(&event.id) {
            return None;
        }
        self.seen.push_back(event.id.clone());
        if self.seen.len() > MAX_SEEN {
            self.seen.pop_front();
        }
        match (event.kind.as_str(), event.version) {
            ("widget.config_published" | "token.revoked", _) => Some(Event::WidgetsChanged),
            ("tip.confirmed", 1) => {
                let tip: TipData = serde_json::from_value(event.data).ok()?;
                Some(Event::Tip(Tip {
                    id: event.id,
                    at: event.occurred_at,
                    name: tip.display_name,
                    message: tip.message,
                    amount: tip.amount.amount,
                    currency: tip.amount.currency,
                }))
            }
            _ => None,
        }
    }

    fn resume_message(&self) -> Option<String> {
        let last = self.seen.back()?;
        Some(json!({ "type": "resume", "lastEventId": last }).to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tip(id: &str) -> String {
        json!({
            "id": id, "type": "tip.confirmed", "version": 1, "occurredAt": "2026-12-24T01:00:00Z",
            "data": { "displayName": "Bima", "amount": { "amount": 50000, "currency": "IDR" }, "message": "Gas!" },
        })
        .to_string()
    }

    #[test]
    fn a_tip_is_delivered_once_and_becomes_the_cursor() {
        let mut inbox = Inbox::default();
        assert_eq!(inbox.resume_message(), None);
        let Some(Event::Tip(first)) = inbox.accept(&tip("evt_1")) else {
            panic!("no tip")
        };
        assert_eq!(
            (first.name.as_str(), first.amount, first.currency.as_str()),
            ("Bima", 50000, "IDR")
        );
        assert_eq!(inbox.accept(&tip("evt_1")), None);
        assert_eq!(
            inbox.resume_message().unwrap(),
            r#"{"lastEventId":"evt_1","type":"resume"}"#
        );
    }

    #[test]
    fn unknown_frames_are_ignored_and_changed_links_are_noticed() {
        let mut inbox = Inbox::default();
        for frame in [
            r#"{"type":"pong"}"#,
            "junk",
            r#"{"id":"evt_2","type":"tip.confirmed","version":2,"data":{}}"#,
        ] {
            assert_eq!(inbox.accept(frame), None, "{frame}");
        }
        let revoked = r#"{"id":"evt_3","type":"token.revoked","version":1,"data":{}}"#;
        assert_eq!(inbox.accept(revoked), Some(Event::WidgetsChanged));
    }

    #[test]
    fn remembered_events_are_bounded() {
        let mut inbox = Inbox::default();
        for n in 0..MAX_SEEN + 10 {
            inbox.accept(&tip(&format!("evt_{n}")));
        }
        assert_eq!(inbox.seen.len(), MAX_SEEN);
    }

    #[test]
    fn retries_slow_down_to_half_a_minute() {
        assert!(backoff(0) <= Duration::from_secs(1));
        assert!((15..=30).contains(&backoff(40).as_secs()));
    }
}
