//! `TimelineWebServer`: the upcoming-events page on `TimelinePort`.
//! `/`, `/timeline` and `/timeline/` serve the strip, `/timeline/events.json`
//! the week's events; other paths are 404 and other methods 405.
//!
//! Each request asks the game thread, which owns the state, through
//! [`GameEvent::Timeline`](crate::events::GameEvent) and renders there.
//!
//! Differences: times are UTC (the port's clock), not the server's zone.
//! Java's `HttpServer` keeps connections alive; the port answers one
//! request per connection.

use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tracing::{info, warn};

use crate::config::TimelineConfig;
use crate::events::{GameEvent, GameEventTx};
use crate::game_loop::upkeep::timeline::{
    CATEGORY_EPIC_BOSS, CATEGORY_EVENT, CATEGORY_OLYMPIAD, CATEGORY_RAID_BOSS, CATEGORY_SIEGE,
    TimelineEvent,
};

/// What the timeline web server asks of the game thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimelinePage {
    /// `/`, `/timeline`, `/timeline/`: the strip.
    Html,
    /// `/timeline/events.json`.
    Json,
}

/// A request from the web server, answered with the page body.
pub struct TimelineRequest {
    pub page: TimelinePage,
    pub reply: tokio::sync::oneshot::Sender<String>,
}

const MILLIS_PER_HOUR: i64 = 3_600_000;
/// Room reserved for the label of an instant event.
const MIN_LAYOUT_MILLIS: i64 = 20 * 60_000;
const REFRESH_SECONDS: i32 = 60;
const MAX_REQUEST_BYTES: usize = 8192;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const ANSWER_TIMEOUT: Duration = Duration::from_secs(5);

/// `start()`: bind and serve until the process exits. A bind failure is
/// logged and the server stays off, as in Java.
pub async fn run(cfg: TimelineConfig, events: GameEventTx) {
    let bind = if cfg.hostname == "*" {
        format!("0.0.0.0:{}", cfg.port)
    } else {
        format!("{}:{}", cfg.hostname, cfg.port)
    };
    let listener = match TcpListener::bind(&bind).await {
        Ok(l) => l,
        Err(e) => {
            warn!(
                "TimelineWebServer: Could not start on port {}: {e}",
                cfg.port
            );
            return;
        }
    };
    info!(
        "TimelineWebServer: Listening on {}:{}/timeline",
        cfg.hostname, cfg.port
    );
    serve(listener, events).await;
}

/// The accept loop, for `run` and for tests on an ephemeral port.
pub async fn serve(listener: TcpListener, events: GameEventTx) {
    loop {
        let Ok((stream, _)) = listener.accept().await else {
            continue;
        };
        let events = events.clone();
        tokio::spawn(async move {
            if let Err(e) = handle(stream, events).await {
                warn!("TimelineWebServer: Error while serving: {e}");
            }
        });
    }
}

async fn handle(mut stream: TcpStream, events: GameEventTx) -> std::io::Result<()> {
    let head = match tokio::time::timeout(REQUEST_TIMEOUT, read_head(&mut stream)).await {
        Ok(Ok(head)) => head,
        _ => return Ok(()),
    };
    let mut parts = head.lines().next().unwrap_or("").split(' ');
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");
    let head_only = method == "HEAD";
    let (status, content_type, body) = if method != "GET" && !head_only {
        (405, "text/plain", "Method not allowed".to_string())
    } else {
        // `getRequestURI().getPath()`: the query is not part of it.
        match target.split('?').next().unwrap_or("") {
            "/" | "/timeline" | "/timeline/" => match ask(&events, TimelinePage::Html).await {
                Some(body) => (200, "text/html", body),
                None => (500, "text/plain", "Internal error".to_string()),
            },
            "/timeline/events.json" => match ask(&events, TimelinePage::Json).await {
                Some(body) => (200, "application/json", body),
                None => (500, "text/plain", "Internal error".to_string()),
            },
            _ => (404, "text/plain", "Not found".to_string()),
        }
    };
    let reason = match status {
        200 => "OK",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "Internal Server Error",
    };
    let mut response = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}; charset=utf-8\r\nCache-Control: no-cache\r\nConnection: close\r\n"
    );
    if head_only {
        response.push_str("\r\n");
    } else {
        response.push_str(&format!("Content-Length: {}\r\n\r\n{body}", body.len()));
    }
    stream.write_all(response.as_bytes()).await?;
    stream.shutdown().await
}

/// The request head, up to the blank line or [`MAX_REQUEST_BYTES`].
async fn read_head(stream: &mut TcpStream) -> std::io::Result<String> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < MAX_REQUEST_BYTES {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

/// Ask the game thread for the page; `None` when it is gone or too slow.
async fn ask(events: &GameEventTx, page: TimelinePage) -> Option<String> {
    let (reply, rx) = tokio::sync::oneshot::channel();
    events
        .send(GameEvent::Timeline(TimelineRequest { page, reply }))
        .ok()?;
    tokio::time::timeout(ANSWER_TIMEOUT, rx).await.ok()?.ok()
}

/// `renderJson`.
pub(crate) fn render_json(
    now: i64,
    from: i64,
    to: i64,
    alive: &[String],
    events: &[TimelineEvent],
) -> String {
    let mut sb =
        format!("{{\"serverTime\":{now},\"from\":{from},\"to\":{to},\"aliveEpicBosses\":[");
    for (i, name) in alive.iter().enumerate() {
        if i > 0 {
            sb.push(',');
        }
        sb.push_str(&json_string(name));
    }
    sb.push_str("],\"events\":[");
    for (i, e) in events.iter().enumerate() {
        if i > 0 {
            sb.push(',');
        }
        sb.push_str(&format!(
            "{{\"name\":{},\"category\":{},\"start\":{},\"end\":{}}}",
            json_string(&e.name),
            json_string(&e.category),
            e.start,
            e.end
        ));
    }
    sb.push_str("]}");
    sb
}

/// `renderHtml`: the strip from `from` to `to`, now in the middle.
pub(crate) fn render_html(now: i64, from: i64, to: i64, mut events: Vec<TimelineEvent>) -> String {
    let window = (to - from) as f64;
    // Two lanes: important categories claim a lane first, raid bosses fill
    // what is left (a stable sort over the start-then-name order).
    events.sort_by(|a, b| {
        priority(&a.category)
            .cmp(&priority(&b.category))
            .then(a.start.cmp(&b.start))
    });
    let mut lanes: [Vec<(i64, i64)>; 2] = [Vec::new(), Vec::new()];

    let mut sb = String::with_capacity(8192);
    sb.push_str("<!DOCTYPE html><html><head><meta charset=\"utf-8\">");
    sb.push_str(&format!(
        "<meta http-equiv=\"refresh\" content=\"{REFRESH_SECONDS}\">"
    ));
    sb.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">");
    sb.push_str("<title>Timeline</title><style>");
    sb.push_str("html,body{margin:0;padding:0;background:#100d0a;overflow:hidden;font-family:Arial,Helvetica,sans-serif;}");
    sb.push_str(".bar{position:relative;height:40px;margin-top:4px;overflow:hidden;border-top:1px solid #3d3223;border-bottom:1px solid #3d3223;");
    sb.push_str("background:#130f0c;background:linear-gradient(180deg,#0e0c09,#191510);box-shadow:inset 0 2px 8px rgba(0,0,0,.8);}");
    sb.push_str(".fl,.fr{position:absolute;top:0;bottom:0;width:20px;z-index:3;}");
    sb.push_str(
        ".fl{left:0;background:linear-gradient(to right,rgba(16,13,10,.92),rgba(16,13,10,0));}",
    );
    sb.push_str(
        ".fr{right:0;background:linear-gradient(to left,rgba(16,13,10,.92),rgba(16,13,10,0));}",
    );
    sb.push_str(".hr{position:absolute;top:0;bottom:0;width:1px;background:rgba(220,202,166,.14);z-index:0;}");
    sb.push_str(".ev{position:absolute;height:16px;padding:0 3px;border-radius:4px;overflow:hidden;white-space:nowrap;");
    sb.push_str(
        "color:#fff;font-weight:bold;font-size:12px;line-height:16px;z-index:1;cursor:default;}",
    );
    sb.push_str(".l0{top:2px;}.l1{top:22px;}");
    sb.push_str(".past{opacity:.45;}");
    sb.push_str(
        ".now{position:absolute;top:0;bottom:0;left:50%;width:2px;margin-left:-1px;z-index:10;",
    );
    sb.push_str("background:#ffd98a;background:linear-gradient(180deg,#ffd98a,#b3701e);box-shadow:0 0 10px 3px rgba(240,180,90,.55);}");
    sb.push_str(".clock{position:relative;height:24px;line-height:24px;padding:0 8px;}");
    sb.push_str(".edge{position:absolute;top:0;color:rgba(255,255,255,.5);font-size:11px;}");
    sb.push_str(".el{left:8px;}.er{right:8px;}");
    sb.push_str(".mid{text-align:center;color:#d3d3d3;font-size:16px;font-weight:lighter;}");
    sb.push_str("</style></head><body>");

    sb.push_str("<div class=\"bar\">");

    // Hour markers.
    let mut hour = from.div_euclid(MILLIS_PER_HOUR) * MILLIS_PER_HOUR + MILLIS_PER_HOUR;
    while hour < to {
        sb.push_str(&format!(
            "<div class=\"hr\" style=\"left:{}\"></div>",
            percent((hour - from) as f64 / window)
        ));
        hour += MILLIS_PER_HOUR;
    }

    // Events.
    for e in &events {
        let layout_end = e.end.max(e.start + MIN_LAYOUT_MILLIS);
        let Some(lane) = find_lane(&mut lanes, e.start, layout_end) else {
            continue;
        };
        let title = if e.is_instant() {
            format!("{} ({})", e.name, hh_mm(e.start))
        } else {
            format!("{} ({} - {})", e.name, hh_mm(e.start), hh_mm(e.end))
        };
        let past = if e.is_instant() {
            e.start < now
        } else {
            e.end <= now
        };
        sb.push_str(&format!(
            "<div class=\"ev l{lane}{}\" title=\"{}\" style=\"left:{}",
            if past { " past" } else { "" },
            escape(&title),
            percent((e.start - from) as f64 / window)
        ));
        if !e.is_instant() {
            sb.push_str(&format!(
                ";width:{}",
                percent((e.end - e.start) as f64 / window)
            ));
        }
        sb.push_str(&format!(
            ";{}\">{}</div>",
            background(&e.category),
            escape(&e.name)
        ));
    }

    sb.push_str("<div class=\"now\"></div><div class=\"fl\"></div><div class=\"fr\"></div>");
    sb.push_str("</div>");

    // Clock row.
    sb.push_str("<div class=\"clock\">");
    sb.push_str(&format!(
        "<span class=\"edge el\">&mdash; {} &mdash;</span>",
        hh_mm(from)
    ));
    sb.push_str(&format!("<div class=\"mid\">{}</div>", hh_mm(now)));
    sb.push_str(&format!(
        "<span class=\"edge er\">&mdash; {} &mdash;</span>",
        hh_mm(to)
    ));
    sb.push_str("</div>");

    sb.push_str("</body></html>");
    sb
}

/// `findLane`: the first lane with no period overlapping `[start, end)`.
fn find_lane(lanes: &mut [Vec<(i64, i64)>; 2], start: i64, end: i64) -> Option<usize> {
    for (i, lane) in lanes.iter_mut().enumerate() {
        if lane.iter().any(|&(s, e)| start < e && end > s) {
            continue;
        }
        lane.push((start, end));
        return Some(i);
    }
    None
}

fn priority(category: &str) -> i32 {
    match category {
        CATEGORY_SIEGE => 0,
        CATEGORY_EPIC_BOSS => 1,
        CATEGORY_EVENT => 2,
        CATEGORY_OLYMPIAD => 3,
        _ => 4,
    }
}

/// The CSS background, a flat colour first for browsers without gradients.
fn background(category: &str) -> &'static str {
    match category {
        CATEGORY_EPIC_BOSS => {
            "background:#6a1b9a;background:linear-gradient(to top,#4a0d78,#7b1fa2)"
        }
        CATEGORY_RAID_BOSS => {
            "background:#7d4429;background:linear-gradient(to top,#543020,#a65b35)"
        }
        CATEGORY_SIEGE => "background:#b71c1c;background:linear-gradient(to top,#8e0e0e,#d32f2f)",
        CATEGORY_OLYMPIAD => {
            "background:#114a95;background:linear-gradient(to top,#0d3670,#1565c0)"
        }
        _ => "background:#2b2b2b;background:linear-gradient(to top,#1e1e1e,#3a3a3a)",
    }
}

fn percent(fraction: f64) -> String {
    format!("{:.3}%", fraction * 100.0)
}

/// `HH:mm` (UTC).
fn hh_mm(at: i64) -> String {
    let in_day = at.rem_euclid(86_400_000);
    format!(
        "{:02}:{:02}",
        in_day / MILLIS_PER_HOUR,
        in_day % MILLIS_PER_HOUR / 60_000
    )
}

fn escape(text: &str) -> String {
    let mut sb = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '<' => sb.push_str("&lt;"),
            '>' => sb.push_str("&gt;"),
            '&' => sb.push_str("&amp;"),
            '"' => sb.push_str("&quot;"),
            '\'' => sb.push_str("&#39;"),
            _ => sb.push(c),
        }
    }
    sb
}

fn json_string(text: &str) -> String {
    let mut sb = String::with_capacity(text.len() + 2);
    sb.push('"');
    for c in text.chars() {
        if c == '"' || c == '\\' {
            sb.push('\\');
            sb.push(c);
        } else if (c as u32) < 0x20 {
            sb.push_str(&format!("\\u{:04x}", c as u32));
        } else {
            sb.push(c);
        }
    }
    sb.push('"');
    sb
}
