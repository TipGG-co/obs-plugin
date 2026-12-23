//! TipGG's paired-app API (`/api/streamgg/*`), the one the StreamGG desktop app uses.

use std::sync::LazyLock;
use std::time::Duration;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

pub const TOKEN_HEADER: &str = "X-StreamGG-Token";

/// Where TipGG is. The variables point the plugin at another TipGG, such as a local one.
pub struct Origins {
    pub api: String,
    pub web: String,
    pub overlay: String,
    /// The realtime gateway; on the overlay host in production.
    pub realtime: String,
}

pub static ORIGINS: LazyLock<Origins> = LazyLock::new(|| {
    let origin = |variable: &str, default: &str| {
        std::env::var(variable)
            .ok()
            .map(|url| url.trim_end_matches('/').to_owned())
            .filter(|url| is_secure_origin(url))
            .unwrap_or_else(|| default.to_owned())
    };
    let overlay = origin("TIPGG_OVERLAY_URL", "https://overlay.tipgg.co");
    Origins {
        api: origin("TIPGG_API_URL", "https://api.tipgg.co"),
        web: origin("TIPGG_WEB_URL", "https://tipgg.co"),
        realtime: origin("TIPGG_REALTIME_URL", &overlay),
        overlay,
    }
});

/// https anywhere, plain http on this computer only: the device token never crosses a network in the clear.
fn is_secure_origin(url: &str) -> bool {
    let (host, local_only) = match (url.strip_prefix("https://"), url.strip_prefix("http://")) {
        (Some(host), _) => (host, false),
        (_, Some(host)) => (host, true),
        _ => return false,
    };
    let (name, port) = host.split_once(':').unwrap_or((host, "443"));
    let plain = |b: u8| b.is_ascii_alphanumeric() || b == b'.' || b == b'-';
    !name.is_empty()
        && name.bytes().all(plain)
        && port.parse::<u16>().is_ok()
        && (!local_only || matches!(name, "localhost" | "127.0.0.1"))
}

/// Why a call failed. The panel words each one (`notice` in panel.html).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fail {
    Unreachable,
    /// The device token was revoked on TipGG.
    Revoked,
    NotFound,
    Busy,
    Server,
}

impl Fail {
    pub fn notice(self) -> &'static str {
        match self {
            Self::Unreachable => "unreachable",
            Self::Revoked => "revoked",
            Self::Busy => "busy",
            Self::NotFound | Self::Server => "server",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pairing {
    /// The secret the plugin polls with; never shown.
    pub device_code: String,
    pub user_code: String,
    pub verification_url: String,
    pub interval: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Widget {
    pub id: String,
    pub kind: String,
    /// `None` until the owner makes the widget's link in Stream Studio.
    pub overlay_token: Option<String>,
    pub frame: Frame,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
}

impl Widget {
    /// The widget's overlay page, built the way Stream Studio builds it:
    /// the path only names the widget, the token decides what renders. In widget frame mode the page lays the
    /// widget out in its own frame, so the source hugs it. `None` without a link, or when the kind or the token is
    /// not a plain word, since both come from the server and land in a URL.
    pub fn page(&self) -> Option<String> {
        let slug = match self.kind.as_str() {
            "tip_alert" => "alert",
            "activity_feed" => "activity",
            "tip_goal" => "goal",
            "spin_wheel" => "wheel",
            "running_text" => "running-text",
            "live_chat" => "chat",
            other => other,
        };
        let token = self.overlay_token.as_deref()?;
        (is_word(slug) && is_word(token))
            .then(|| format!("{}/{slug}?token={token}&frame=widget", ORIGINS.overlay))
    }
}

/// Letters, digits, `_` and `-`: safe in a URL and in a header as it is.
fn is_word(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

static AGENT: LazyLock<Agent> = LazyLock::new(|| {
    Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0) // the token only ever goes to the API host
        .timeout_global(Some(Duration::from_secs(15)))
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into()
});

fn call<T: DeserializeOwned>(
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> Result<T, Fail> {
    let mut request = ureq::http::Request::builder()
        .method(method)
        .uri(format!("{}{path}", ORIGINS.api))
        .header("Accept", "application/json");
    if let Some(token) = token {
        request = request.header(TOKEN_HEADER, token);
    }
    let sent = match body {
        Some(body) => request
            .header("Content-Type", "application/json")
            .body(body.to_string())
            .map_err(|_| Fail::Server)
            .and_then(|request| AGENT.run(request).map_err(|_| Fail::Unreachable)),
        None => request
            .body(())
            .map_err(|_| Fail::Server)
            .and_then(|request| AGENT.run(request).map_err(|_| Fail::Unreachable)),
    };
    let mut response = sent?;
    let status = response.status().as_u16();
    let text = response
        .body_mut()
        .read_to_string()
        .map_err(|_| Fail::Unreachable)?;
    parse(status, &text)
}

/// The `data` of a 2xx answer, or what any other answer means. A 401 without TipGG's own code comes from something
/// in between (a captive portal), so it does not sign out.
fn parse<T: DeserializeOwned>(status: u16, text: &str) -> Result<T, Fail> {
    let mut body: Value = serde_json::from_str(text).unwrap_or_default();
    match status {
        200..300 => serde_json::from_value(body["data"].take()).map_err(|_| Fail::Server),
        401 if body["error"]["code"] == "UNAUTHENTICATED" => Err(Fail::Revoked),
        404 => Err(Fail::NotFound),
        429 => Err(Fail::Busy),
        _ => Err(Fail::Server),
    }
}

pub fn start_pairing(device_name: &str) -> Result<Pairing, Fail> {
    call(
        "POST",
        "/api/streamgg/pairings",
        None,
        Some(json!({ "deviceName": device_name })),
    )
}

/// The device token once the owner has approved, `None` while they have not. `NotFound` when the code expired.
pub fn collect_pairing(device_code: &str) -> Result<Option<String>, Fail> {
    #[derive(Deserialize)]
    struct Status {
        status: String,
        token: Option<String>,
    }
    let answer: Status = call(
        "POST",
        "/api/streamgg/pairings/token",
        None,
        Some(json!({ "deviceCode": device_code })),
    )?;
    match answer.token {
        // The token becomes a request header and a config value: nothing but a plain token may pass.
        Some(token) if answer.status == "approved" => {
            let plain = token.len() <= 100 && token.bytes().all(|b| b.is_ascii_graphic());
            if plain {
                Ok(Some(token))
            } else {
                Err(Fail::Server)
            }
        }
        _ => Ok(None),
    }
}

/// The profile the device is paired with, as `Name (@username)`.
pub fn account(token: &str) -> Result<String, Fail> {
    #[derive(Deserialize)]
    struct Me {
        profile: Profile,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Profile {
        username: String,
        display_name: String,
    }
    let me: Me = call("GET", "/api/streamgg/me", Some(token), None)?;
    Ok(format!(
        "{} (@{})",
        me.profile.display_name, me.profile.username
    ))
}

pub fn widgets(token: &str) -> Result<Vec<Widget>, Fail> {
    call("GET", "/api/streamgg/widgets", Some(token), None)
}

/// Revokes the device token on TipGG.
pub fn sign_out(token: &str) -> Result<(), Fail> {
    // A 204 has no `data`, which reads as null.
    call::<Option<Value>>("DELETE", "/api/streamgg/me", Some(token), None).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn widget(kind: &str, token: Option<&str>) -> Widget {
        Widget {
            id: "wgt_1".into(),
            kind: kind.into(),
            overlay_token: token.map(Into::into),
            frame: Frame {
                width: 560,
                height: 300,
            },
        }
    }

    #[test]
    fn a_widget_page_is_built_only_from_plain_words() {
        let page = |kind, token| widget(kind, token).page();
        assert_eq!(
            page("tip_alert", Some("ovt_a-1")).as_deref(),
            Some("https://overlay.tipgg.co/alert?token=ovt_a-1&frame=widget")
        );
        assert_eq!(
            page("qr", Some("ovt_b")).as_deref(),
            Some("https://overlay.tipgg.co/qr?token=ovt_b&frame=widget")
        );
        assert_eq!(page("tip_alert", None), None);
        assert_eq!(page("../x", Some("ovt_a")), None);
        assert_eq!(page("qr", Some("ovt_a&x=1")), None);
    }

    #[test]
    fn plain_http_is_for_this_computer_only() {
        for url in [
            "https://api.tipgg.co",
            "http://localhost:8080",
            "http://127.0.0.1:1",
        ] {
            assert!(is_secure_origin(url), "{url}");
        }
        for url in [
            "http://api.tipgg.co",
            "http://localhost.evil.co",
            "https://",
            "https://a/b",
            "ftp://a",
            "https://u@a",
        ] {
            assert!(!is_secure_origin(url), "{url}");
        }
    }

    #[test]
    fn only_tipggs_own_401_signs_out() {
        let status = |status, body| parse::<Value>(status, body).unwrap_err();
        assert_eq!(
            status(401, r#"{"error":{"code":"UNAUTHENTICATED"}}"#),
            Fail::Revoked
        );
        assert_eq!(
            status(401, "<html>Sign in to the hotel Wi-Fi</html>"),
            Fail::Server
        );
        assert_eq!(status(404, ""), Fail::NotFound);
        assert_eq!(status(429, ""), Fail::Busy);
        assert_eq!(parse::<Option<Value>>(204, ""), Ok(None));
    }

    /// `cargo test -- --ignored`: the real TipGG over TLS. A made-up token changes nothing there.
    #[test]
    #[ignore = "needs the network"]
    fn tipgg_refuses_a_made_up_token() {
        assert_eq!(widgets("not-a-token"), Err(Fail::Revoked));
    }
}
