//! Alerts: a message to a chat webhook when a server is in trouble
//! (`docs/MONITORING.md` §11).
//!
//! The dashboard sends them because it already polls both servers and is its
//! own process, so it can report one that is gone. It cannot report that it is
//! itself down, or its whole machine: that takes a monitor on another machine.
//!
//! [`Rules`] decides what is worth a message, from the samples and poll
//! results alone; [`Webhook`] delivers it.

use std::collections::BTreeMap;
use std::time::Duration;

use tokio::sync::mpsc;

use crate::monitor::wire::WireSample;

/// How long a server must be unreachable before it counts as down: a deploy
/// restarts it in less.
const DOWN_AFTER_MS: i64 = 90_000;

/// Samples are judged over this much time.
const WINDOW_MS: i64 = 60_000;

/// The same alert about the same server comes at most this often.
const REPEAT_AFTER_MS: i64 = 15 * 60_000;

const SEND_TIMEOUT: Duration = Duration::from_secs(10);
const SEND_ATTEMPTS: u32 = 5;

/// Messages waiting for delivery. Past this they are dropped: a chat service
/// that is down must not cost the dashboard its memory.
const QUEUE: usize = 100;

enum Fold {
    /// Counters: the total over the window.
    Sum,
    /// Gauges: the highest reading in it.
    Peak,
}

struct Rule {
    metric: &'static str,
    fold: Fold,
    /// The least value that raises the alert.
    at_least: i64,
    text: &'static str,
}

const RULES: &[Rule] = &[
    Rule {
        metric: "panics_contained",
        fold: Fold::Sum,
        at_least: 1,
        text: "code panicked and was contained; see `panic contained in` in the log",
    },
    Rule {
        metric: "db_writes_failed",
        fold: Fold::Sum,
        at_least: 1,
        text: "database writes failed and were lost",
    },
    Rule {
        metric: "player_save_retries",
        fold: Fold::Sum,
        at_least: 1,
        text: "character saves are being retried: the database takes no writes (disk full?)",
    },
    Rule {
        metric: "db_queue_depth",
        fold: Fold::Peak,
        at_least: 1000,
        text: "database commands are waiting: the database is falling behind",
    },
    Rule {
        metric: "backups_failed",
        fold: Fold::Sum,
        at_least: 1,
        text: "database backups failed",
    },
    Rule {
        // 600 ticks a minute: one in ten.
        metric: "tick_overruns",
        fold: Fold::Sum,
        at_least: 60,
        text: "game ticks over 50 ms in a minute: the server is lagging",
    },
];

#[derive(Default)]
struct ServiceState {
    /// When the current run of failed polls began.
    failing_since: Option<i64>,
    down_sent: bool,
    started: Option<i64>,
    /// The samples of the last [`WINDOW_MS`]: when, and one value per rule.
    window: Vec<(i64, Vec<i64>)>,
    /// When each rule last sent, by index.
    sent: BTreeMap<usize, i64>,
}

/// What has been seen of each server, and what was already said about it.
#[derive(Default)]
pub struct Rules {
    services: BTreeMap<String, ServiceState>,
}

impl Rules {
    /// A poll failed at `now`. Returns the message to send, if any.
    pub fn poll_failed(&mut self, service: &str, now: i64, error: &str) -> Option<String> {
        let st = self.services.entry(service.to_string()).or_default();
        let since = *st.failing_since.get_or_insert(now);
        if st.down_sent || now - since < DOWN_AFTER_MS {
            return None;
        }
        st.down_sent = true;
        Some(format!(
            "🔴 {service} is DOWN: no answer for {} s ({error})",
            (now - since) / 1000
        ))
    }

    /// A poll at `now` brought `samples` (perhaps none). Returns the messages
    /// to send.
    pub fn poll_ok(&mut self, service: &str, now: i64, samples: &[WireSample]) -> Vec<String> {
        let st = self.services.entry(service.to_string()).or_default();
        let mut out = Vec::new();
        st.failing_since = None;
        let was_down = std::mem::take(&mut st.down_sent);

        let newest_start = samples.iter().max_by_key(|s| s.ts).map(|s| s.started);
        let restarted = match (st.started, newest_start) {
            (Some(old), Some(new)) => old != new,
            _ => false,
        };
        st.started = newest_start.or(st.started);
        if was_down {
            out.push(format!("🟢 {service} is up again"));
        } else if restarted {
            // A crash that systemd repaired within seconds looks like this.
            out.push(format!(
                "🟡 {service} restarted (expected after a deploy, otherwise it crashed)"
            ));
        }

        for s in samples {
            let values = RULES
                .iter()
                .map(|r| s.metrics.get(r.metric).copied().unwrap_or(0))
                .collect();
            st.window.push((s.ts, values));
        }
        let newest = st.window.iter().map(|(ts, _)| *ts).max().unwrap_or(0);
        st.window.retain(|(ts, _)| *ts > newest - WINDOW_MS);
        for (i, rule) in RULES.iter().enumerate() {
            if st
                .sent
                .get(&i)
                .is_some_and(|sent| now - sent < REPEAT_AFTER_MS)
            {
                continue;
            }
            let values = st.window.iter().map(|(_, v)| v[i]);
            let value = match rule.fold {
                Fold::Sum => values.sum(),
                Fold::Peak => values.max().unwrap_or(0),
            };
            if value >= rule.at_least {
                st.sent.insert(i, now);
                out.push(format!("🟠 {service}: {value} {}", rule.text));
            }
        }
        out
    }
}

/// Posts messages to the configured webhook, off the poll loop.
#[derive(Clone)]
pub struct Webhook {
    tx: mpsc::Sender<String>,
}

impl Webhook {
    /// `None` when `url` is empty (alerts off) or not a usable address. The
    /// address is a secret: it is never logged.
    ///
    /// # Panics
    ///
    /// When the HTTP client cannot be built, or outside a tokio runtime.
    pub fn start(url: &str) -> Option<Self> {
        let url = url.trim();
        if url.is_empty() {
            tracing::info!(
                "alerts: off (${} is not set)",
                crate::config::ALERT_WEBHOOK_ENV
            );
            return None;
        }
        let parsed = match reqwest::Url::parse(url) {
            Ok(u) if u.scheme() == "https" || is_loopback(&u) => u,
            _ => {
                tracing::error!(
                    "alerts: off, ${} is not an https:// address",
                    crate::config::ALERT_WEBHOOK_ENV
                );
                return None;
            }
        };
        let client = reqwest::Client::builder()
            .timeout(SEND_TIMEOUT)
            .build()
            .expect("reqwest client with static config must build");
        let (tx, mut rx) = mpsc::channel::<String>(QUEUE);
        tokio::spawn(async move {
            while let Some(text) = rx.recv().await {
                deliver(&client, &parsed, &text).await;
            }
        });
        tracing::info!("alerts: on");
        Some(Self { tx })
    }

    pub fn send(&self, text: String) {
        tracing::warn!("alert: {text}");
        if self.tx.try_send(text).is_err() {
            tracing::error!("alerts: too many undelivered messages, one dropped");
        }
    }
}

fn is_loopback(url: &reqwest::Url) -> bool {
    url.host_str()
        .is_some_and(|h| h == "127.0.0.1" || h == "localhost")
}

/// The request for one message, in the shape the service behind `url` reads.
fn request(client: &reqwest::Client, url: &reqwest::Url, text: &str) -> reqwest::RequestBuilder {
    let host = url.host_str().unwrap_or("");
    let is = |domain: &str| host == domain || host.ends_with(&format!(".{domain}"));
    if is("telegram.org") {
        // The chat is in the address already (`…/sendMessage?chat_id=…`).
        client.post(url.clone()).query(&[("text", text)])
    } else if is("discord.com") || is("discordapp.com") {
        client.post(url.clone()).json(&serde_json::json!({
            "content": text,
            "allowed_mentions": { "parse": [] },
        }))
    } else {
        // Slack, Mattermost and most others.
        client
            .post(url.clone())
            .json(&serde_json::json!({ "text": text }))
    }
}

async fn deliver(client: &reqwest::Client, url: &reqwest::Url, text: &str) {
    for attempt in 0..SEND_ATTEMPTS {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_secs(1 << (2 * attempt))).await;
        }
        let problem = match request(client, url, text).send().await {
            Ok(r) if r.status().is_success() => return,
            Ok(r) => format!("HTTP {}", r.status()),
            // `without_url`: the address carries the credential.
            Err(e) => e.without_url().to_string(),
        };
        tracing::warn!("alerts: delivery failed: {problem}");
    }
    tracing::error!("alerts: gave up on a message: {text}");
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAME: &str = "game_server";

    fn sample(ts: i64, started: i64, metrics: &[(&str, i64)]) -> WireSample {
        WireSample {
            service: GAME.into(),
            ts,
            started,
            interval_ms: 5000,
            cpu_micros: 0,
            rss_bytes: None,
            heap_bytes: None,
            metrics: metrics.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
        }
    }

    #[test]
    fn down_is_said_once_after_a_deploys_worth_of_silence() {
        let mut rules = Rules::default();
        assert_eq!(rules.poll_failed(GAME, 0, "refused"), None);
        assert_eq!(rules.poll_failed(GAME, 89_000, "refused"), None);
        let text = rules.poll_failed(GAME, 90_000, "refused").unwrap();
        assert!(text.contains("game_server is DOWN"), "{text}");
        assert_eq!(rules.poll_failed(GAME, 95_000, "refused"), None);
        let up = rules.poll_ok(GAME, 100_000, &[sample(100_000, 1, &[])]);
        assert_eq!(up, ["🟢 game_server is up again"]);
        commons::assert_empty!(rules.poll_ok(GAME, 105_000, &[]));
    }

    /// The crash systemd repairs before anyone would call it down.
    #[test]
    fn a_new_start_time_is_a_restart() {
        let mut rules = Rules::default();
        commons::assert_empty!(rules.poll_ok(GAME, 0, &[sample(0, 1, &[])]));
        rules.poll_failed(GAME, 5000, "refused");
        let out = rules.poll_ok(GAME, 10_000, &[sample(10_000, 9000, &[])]);
        assert_eq!(out.len(), 1);
        assert!(out[0].contains("restarted"), "{}", out[0]);
    }

    #[test]
    fn counters_add_up_over_a_minute_and_repeat_only_after_a_while() {
        let mut rules = Rules::default();
        let slow = |ts| sample(ts, 1, &[("tick_overruns", 25)]);
        commons::assert_empty!(rules.poll_ok(GAME, 0, &[slow(0)]));
        commons::assert_empty!(rules.poll_ok(GAME, 5000, &[slow(5000)]));
        let out = rules.poll_ok(GAME, 10_000, &[slow(10_000)]);
        assert_eq!(out.len(), 1);
        assert!(out[0].contains("75 game ticks"), "{}", out[0]);
        commons::assert_empty!(rules.poll_ok(GAME, 15_000, &[slow(15_000)]));

        // An hour later the old samples no longer count.
        let later = 3_600_000;
        commons::assert_empty!(rules.poll_ok(GAME, later, &[slow(later)]));
        let panic = sample(later + 5000, 1, &[("panics_contained", 1)]);
        assert_eq!(rules.poll_ok(GAME, later + 5000, &[panic]).len(), 1);
    }

    #[test]
    fn each_service_gets_its_own_message_shape() {
        let client = reqwest::Client::new();
        let build = |url: &str| {
            let url = reqwest::Url::parse(url).unwrap();
            let r = request(&client, &url, "a & b").build().unwrap();
            let body = r.body().and_then(|b| b.as_bytes()).unwrap_or_default();
            (
                r.url().to_string(),
                String::from_utf8_lossy(body).into_owned(),
            )
        };
        let (_, body) = build("https://discord.com/api/webhooks/1/x");
        assert!(body.contains(r#""content":"a & b""#), "{body}");
        let (url, _) = build("https://api.telegram.org/bot1:x/sendMessage?chat_id=5");
        assert!(url.ends_with("?chat_id=5&text=a+%26+b"), "{url}");
        let (_, body) = build("https://hooks.slack.com/services/x");
        assert_eq!(body, r#"{"text":"a & b"}"#);
        // Not fooled by a look-alike host.
        let (_, body) = build("https://notdiscord.com/x");
        assert_eq!(body, r#"{"text":"a & b"}"#);
    }

    /// Through the real client to a socket.
    #[tokio::test]
    async fn a_message_reaches_the_webhook() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/hook", listener.local_addr().unwrap());
        Webhook::start(&url).unwrap().send("it broke".into());
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut got = String::new();
        while !got.contains("it broke") {
            let mut buf = [0u8; 1024];
            let n = stream.read(&mut buf).await.unwrap();
            assert!(n > 0, "closed early: {got}");
            got.push_str(&String::from_utf8_lossy(&buf[..n]));
        }
        assert!(got.starts_with("POST /hook"), "{got}");
        let answer = b"HTTP/1.1 204 No Content\r\nconnection: close\r\n\r\n";
        stream.write_all(answer).await.unwrap();
    }

    #[tokio::test]
    async fn a_plain_http_or_empty_address_turns_alerts_off() {
        assert!(Webhook::start("  ").is_none());
        assert!(Webhook::start("http://example.com/hook").is_none());
        assert!(Webhook::start("not an address").is_none());
    }
}
