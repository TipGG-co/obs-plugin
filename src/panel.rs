//! Serves the panel to OBS's browser dock from this computer only.
//!
//! Other programs and web pages on the computer can reach the port, so every request that reads or changes anything
//! needs the key made at start. It sits in the page's `#fragment`, which a browser never sends.

use std::net::Ipv4Addr;
use std::sync::Arc;
use std::thread;

use serde::Deserialize;
use serde_json::{Value, json};
use tiny_http::{Header, Method, Request, Response, Server};

use crate::obs::{self, Placement};
use crate::session;
use crate::tipgg::ORIGINS;

const PAGE: &str = include_str!("panel.html");
const KEY_HEADER: &str = "X-TipGG-Key";
/// A click carries a name and an ID.
const MAX_BODY: usize = 1024;

/// Starts the server and returns the panel's address.
pub fn start() -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
    let key: Arc<str> = crate::random_hex::<32>()?.into();
    let server = Server::http((Ipv4Addr::LOCALHOST, 0))?;
    let port = server.server_addr().to_ip().ok_or("no port")?.port();
    let url = format!("http://127.0.0.1:{port}/#{key}");
    thread::Builder::new()
        .name("tipgg-panel".into())
        .spawn(move || {
            for request in server.incoming_requests() {
                let key = Arc::clone(&key);
                // One thread per request: a click may wait for the network while the panel keeps refreshing.
                let _ = thread::Builder::new()
                    .name("tipgg-request".into())
                    .spawn(move || answer(request, &key));
            }
        })?;
    Ok(url)
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name, value).expect("a fixed ASCII header")
}

fn answer(mut request: Request, key: &str) {
    let allowed = request
        .headers()
        .iter()
        .any(|h| h.field.equiv(KEY_HEADER) && h.value.as_str() == key);
    let response = match (request.method(), request.url()) {
        (Method::Get, "/") => Response::from_string(PAGE)
            .with_header(header("Content-Type", "text/html; charset=utf-8"))
            .with_header(header("Content-Security-Policy", "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'")),
        (_, "/state" | "/do") if !allowed => Response::from_string("").with_status_code(403),
        (Method::Get, "/state") => state(),
        (Method::Post, "/do") => {
            let mut body = String::new();
            let read = std::io::Read::read_to_string(&mut std::io::Read::take(request.as_reader(), MAX_BODY as u64), &mut body);
            match read.ok().and_then(|_| serde_json::from_str::<Action>(&body).ok()) {
                Some(action) => {
                    act(action);
                    state()
                }
                None => Response::from_string("").with_status_code(400),
            }
        }
        _ => Response::from_string("").with_status_code(404),
    };
    // The dock may have been closed meanwhile.
    let _ = request.respond(response.with_header(header("Cache-Control", "no-store")));
}

#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
enum Action {
    Connect,
    OpenApproval,
    Cancel,
    Disconnect,
    AddAll,
    Add { id: String },
    Show { id: String },
    Hide { id: String },
    Reload { id: String },
    OpenStudio,
}

fn act(action: Action) {
    session::set_notice(None);
    match action {
        Action::Connect => {
            if let Err(fail) = session::connect() {
                session::set_notice(Some(fail.notice()));
            }
        }
        Action::OpenApproval => {
            if let Some(pairing) = session::read(|state| state.pairing.clone()) {
                session::open_approval(&pairing);
            }
        }
        Action::Cancel => session::cancel(),
        Action::Disconnect => session::disconnect(),
        Action::AddAll => session::add(None),
        Action::Add { id } => session::add(Some(&id)),
        Action::Show { id } => obs::set_visible(&id, true),
        Action::Hide { id } => obs::set_visible(&id, false),
        Action::Reload { id } => obs::reload(&id),
        Action::OpenStudio => session::open_browser(&format!("{}/dashboard/studio", ORIGINS.web)),
    }
}

/// What the panel shows. It never holds the device token, a widget's token or the pairing's secret.
fn state() -> Response<std::io::Cursor<Vec<u8>>> {
    // Asked before the state is locked: OBS's UI thread may itself be waiting for that lock.
    let scene = if session::read(|state| state.widgets.is_some()) {
        obs::placements()
    } else {
        None
    };
    let (scene, places) =
        scene.map_or_else(Default::default, |(name, places)| (Some(name), places));
    let body = session::read(|state| {
        let widgets = state.widgets.as_ref().map(|widgets| {
            widgets
                .iter()
                .map(|widget| {
                    let place = match places.get(&widget.id) {
                        Some(Placement::Visible) => "visible",
                        Some(Placement::Hidden) => "hidden",
                        Some(Placement::Absent) | None if widget.page().is_none() => "no_link",
                        Some(Placement::Absent) | None => "absent",
                    };
                    json!({ "id": widget.id, "kind": widget.kind, "place": place })
                })
                .collect::<Value>()
        });
        json!({
            "locale": obs::locale(),
            "signedIn": state.signed_in(),
            "account": state.account,
            "code": state.pairing.as_ref().map(|pairing| &pairing.user_code),
            "online": state.online,
            "notice": state.notice,
            "scene": scene,
            "widgets": widgets,
            "tips": state.tips,
        })
    });
    Response::from_string(body.to_string()).with_header(header("Content-Type", "application/json"))
}
