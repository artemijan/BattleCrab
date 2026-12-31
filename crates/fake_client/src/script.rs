//! The scenario language: one action or expectation a line, for one client or
//! several at once.

use commons::number::ToNumber;
use std::collections::HashMap;
use std::io::BufRead;
use std::net::SocketAddr;
use std::time::Duration;

use commons::network::PacketWriter;
use entities::sea_orm::{ColumnTrait, EntityTrait, QueryFilter, sea_query::Expr};
use tokio::time::Instant;

use crate::net::{Account, Link, Lobby};
use crate::world::{Event, World};

#[derive(Clone)]
pub struct Options {
    pub login: SocketAddr,
    pub server_key: String,
    pub server_id: u8,
    pub db: Option<String>,
    pub keep_going: bool,
    pub verbose: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            login: ([127, 0, 0, 1], 2106).into(),
            server_key: String::new(),
            server_id: 1,
            db: None,
            keep_going: false,
            verbose: false,
        }
    }
}

/// How long an expectation or a step that waits for an answer may take.
const PATIENCE: Duration = Duration::from_secs(5);
/// How near the client walks to an NPC before it clicks it.
const REACH: f64 = 100.0;

struct Bot {
    account: Account,
    link: Option<Link>,
    world: World,
    /// The first event of the last action's outcome.
    mark: usize,
    /// When the character was last selected: the server ignores another
    /// selection on the connection for 3 s.
    selected: Instant,
}

struct Runner {
    o: Options,
    bots: HashMap<String, Bot>,
    current: String,
    /// Distinguishes the accounts of one run from those of the last.
    tag: String,
}

pub async fn run(file: &str, n: usize, o: &Options) -> Result<(), String> {
    let mut r = Runner {
        o: o.clone(),
        bots: HashMap::new(),
        current: String::new(),
        tag: format!(
            "{}{}",
            std::process::id() % 100_000,
            (b'a' + (n % 26).to_u8()) as char
        ),
    };
    let mut failures = 0;
    let mut first = None;
    let mut play = async |r: &mut Runner, at: usize, line: &str| -> bool {
        let text = line.trim();
        if text.is_empty() || text.starts_with('#') {
            return true;
        }
        let outcome = r.line(text).await;
        let faults = r.faults();
        let error = outcome.err().or_else(|| {
            (!faults.is_empty()).then(|| format!("malformed packet: {}", faults.join("; ")))
        });
        match error {
            None => {
                println!("  ok {at:3}  {text}");
                true
            }
            Some(e) => {
                println!("FAIL {at:3}  {text}\n          {e}");
                r.explain();
                failures += 1;
                first.get_or_insert(format!("line {at}: {text}: {e}"));
                false
            }
        }
    };
    if file == "-" {
        // Read off the async threads: the clients go on answering the server
        // between two lines.
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        std::thread::spawn(move || {
            for l in std::io::stdin().lock().lines().map_while(Result::ok) {
                if tx.send(l).is_err() {
                    break;
                }
            }
        });
        let mut at = 0;
        loop {
            match tokio::time::timeout(Duration::from_millis(50), rx.recv()).await {
                Ok(Some(l)) => {
                    at += 1;
                    play(&mut r, at, &l).await;
                }
                Ok(None) => break,
                Err(_) => {
                    let _ = r.pump().await;
                }
            }
        }
    } else {
        let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
        for (i, l) in text.lines().enumerate() {
            if !play(&mut r, i + 1, l).await && !r.o.keep_going {
                break;
            }
        }
    }
    match first {
        None => Ok(()),
        Some(_) if failures > 1 => Err(format!("{failures} lines failed")),
        Some(e) => Err(e),
    }
}

/// Splits on blanks, keeping a quoted run together.
fn words(line: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let (mut quoted, mut open) = (false, false);
    for c in line.chars() {
        if c == '"' {
            quoted = !quoted;
            if !open {
                out.push(String::new());
                open = true;
            }
        } else if c.is_whitespace() && !quoted {
            open = false;
        } else {
            if !open {
                out.push(String::new());
                open = true;
            }
            out.last_mut().unwrap().push(c);
        }
    }
    out
}

fn num<T: std::str::FromStr>(a: &[String], i: usize, what: &str) -> Result<T, String> {
    a.get(i)
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| format!("{what} expected"))
}

fn option<'a>(a: &'a [String], key: &str) -> Option<&'a str> {
    a.iter()
        .find_map(|w| w.strip_prefix(key).and_then(|v| v.strip_prefix('=')))
}

fn packet(op: u8, f: impl FnOnce(&mut PacketWriter)) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(op);
    f(&mut w);
    w.into_bytes()
}

fn distance(a: [i32; 3], b: [i32; 3]) -> f64 {
    f64::from(a[0] - b[0]).hypot(f64::from(a[1] - b[1]))
}

/// A comparison such as `>= 5`; a bare number means equal.
fn holds(have: i64, a: &[String]) -> Result<bool, String> {
    let (op, at) = match a.first().map(String::as_str) {
        Some(o @ (">=" | "<=" | ">" | "<" | "=" | "!=")) => (o, 1),
        _ => ("=", 0),
    };
    let want: i64 = num(a, at, "a number")?;
    Ok(match op {
        ">=" => have >= want,
        "<=" => have <= want,
        ">" => have > want,
        "<" => have < want,
        "!=" => have != want,
        _ => have == want,
    })
}

/// The links of a window: label and action.
fn links(html: &str) -> Vec<(String, String)> {
    let lower = html.to_ascii_lowercase();
    let mut out = Vec::new();
    let attr = |tag: &str, low: &str, name: &str| -> Option<String> {
        let at = low.find(&format!("{name}="))? + name.len() + 1;
        let rest = &tag[at..];
        Some(match rest.chars().next()? {
            q @ ('"' | '\'') => rest[1..].split(q).next()?.to_string(),
            _ => rest.split([' ', '>']).next()?.to_string(),
        })
    };
    for (open, _) in lower.match_indices('<') {
        let low = &lower[open..];
        if !(low.starts_with("<a ") || low.starts_with("<button ")) {
            continue;
        }
        let Some(end) = low.find('>') else { continue };
        let (tag, low_tag) = (&html[open..open + end], &low[..end]);
        let Some(action) = attr(tag, low_tag, "action") else {
            continue;
        };
        // `<a>` and Salvation's `<Button ALIGN=LEFT>` hold their label; the older
        // button names it in `value`.
        let close = if low.starts_with("<a ") {
            "</a"
        } else {
            "</button"
        };
        let body = &html[open + end + 1..];
        let label = attr(tag, low_tag, "value").unwrap_or_else(|| {
            body[..body.to_ascii_lowercase().find(close).unwrap_or(0)].to_string()
        });
        out.push((label, action));
    }
    out
}

/// A window as the player reads it.
fn text_of(html: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in html.chars() {
        match c {
            '<' => tag = true,
            '>' if tag => {
                tag = false;
                out.push(' ');
            }
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Runner {
    fn bot(&mut self) -> Result<&mut Bot, String> {
        self.bots
            .get_mut(&self.current)
            .ok_or_else(|| "no client yet; start with `login`".into())
    }

    fn world(&mut self) -> Result<&mut World, String> {
        Ok(&mut self.bot()?.world)
    }

    async fn send(&mut self, p: Vec<u8>) -> Result<(), String> {
        let b = self.bot()?;
        b.link
            .as_mut()
            .ok_or("the client is logged out")?
            .send(&p)
            .await
    }

    /// Takes in everything that has arrived, for every client.
    async fn pump(&mut self) -> Result<(), String> {
        for (name, b) in &mut self.bots {
            let Some(link) = &mut b.link else { continue };
            loop {
                match link.packets.try_recv() {
                    Ok(p) => {
                        if self.o.verbose {
                            println!(
                                "       {name} <- {} ({})",
                                crate::opcodes::name(&p),
                                p.len()
                            );
                        }
                        b.world.take(&p);
                        if b.world.appearing {
                            // What the client does when the new area has loaded.
                            b.world.appearing = false;
                            link.send(&[0x3A]).await?;
                        }
                    }
                    Err(tokio::sync::mpsc::error::TryRecvError::Empty) => break,
                    Err(_) => {
                        b.link = None;
                        break;
                    }
                }
            }
        }
        Ok(())
    }

    async fn wait(&mut self, d: Duration) -> Result<(), String> {
        let end = Instant::now() + d;
        loop {
            self.pump().await?;
            if Instant::now() >= end {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Polls until `ready` holds for the current client.
    async fn until(
        &mut self,
        limit: Duration,
        what: &str,
        ready: impl Fn(&World, usize) -> bool,
    ) -> Result<(), String> {
        let end = Instant::now() + limit;
        loop {
            self.pump().await?;
            let b = self.bot()?;
            if ready(&b.world, b.mark) {
                return Ok(());
            }
            if b.link.is_none() {
                return Err("the server closed the connection".into());
            }
            if Instant::now() >= end {
                return Err(format!("no {what} in {} s", limit.as_secs_f64()));
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    fn faults(&mut self) -> Vec<String> {
        let mut all = Vec::new();
        for (name, b) in &mut self.bots {
            for f in b.world.faults.drain(..) {
                let f = format!("{name}: {f}");
                if !all.contains(&f) {
                    all.push(f);
                }
            }
        }
        all
    }

    /// What the last action led to, for a line that failed.
    fn explain(&mut self) {
        let Ok(b) = self.bot() else { return };
        let mut last = String::new();
        let mut out: Vec<(String, usize)> = Vec::new();
        let me = b.world.oid;
        for e in &b.world.events[b.mark.min(b.world.events.len())..] {
            let line = match e {
                // The bystanders' doings.
                Event::Packet(p)
                    if [
                        "ATTACK",
                        "CHANGE_MOVE_TYPE",
                        "DELETE_OBJECT",
                        "MOVE_TO_LOCATION",
                        "NPC_INFO",
                        "NPC_SAY",
                        "SOCIAL_ACTION",
                        "STATUS_UPDATE",
                        "STOP_MOVE",
                    ]
                    .contains(&p.as_str()) =>
                {
                    continue;
                }
                Event::Hit(a, t, _) | Event::Cast(a, t, ..) if *a != me && *t != me => continue,
                Event::NpcSay(..) => continue,
                Event::Packet(p) => p.clone(),
                Event::Html(h) | Event::Tutorial(h) => {
                    format!(
                        "window: {}",
                        text_of(h).chars().take(300).collect::<String>()
                    )
                }
                e => format!("{e:?}"),
            };
            if line == last {
                out.last_mut().unwrap().1 += 1;
            } else {
                out.push((line.clone(), 1));
                last = line;
            }
        }
        let skip = out.len().saturating_sub(40);
        for (l, n) in &out[skip..] {
            println!(
                "          {l}{}",
                if *n > 1 {
                    format!(" x{n}")
                } else {
                    String::new()
                }
            );
        }
    }

    async fn line(&mut self, text: &str) -> Result<(), String> {
        let mut a = words(text);
        // `name: action` speaks for another client.
        if let Some(n) = a[0].strip_suffix(':') {
            if !self.bots.contains_key(n) {
                return Err(format!("no client {n}"));
            }
            self.current = n.to_string();
            a.remove(0);
            if a.is_empty() {
                return Ok(());
            }
        }
        let cmd = a.remove(0);
        self.pump().await?;
        if !matches!(cmd.as_str(), "expect" | "print" | "wait" | "login") {
            let b = self.bot()?;
            b.mark = b.world.events.len();
        }
        match cmd.as_str() {
            "login" => self.login(&a).await,
            "relog" => {
                self.leave(0x00).await?;
                self.enter().await
            }
            "restart" => {
                let since = self.bot()?.selected.elapsed();
                self.wait(Duration::from_millis(3200).saturating_sub(since))
                    .await?;
                self.leave(0x57).await?;
                self.enter().await
            }
            "logout" => self.leave(0x00).await,
            "wait" => {
                self.wait(Duration::from_millis(num(&a, 0, "milliseconds")?))
                    .await
            }
            "gm" => {
                let me = self.world()?.oid.to_string();
                let cmd = a.join(" ").replace("{self}", &me);
                self.send(packet(0x74, |w| w.write_string(&cmd))).await?;
                self.wait(Duration::from_millis(400)).await
            }
            "move" => {
                let to = [num(&a, 0, "x")?, num(&a, 1, "y")?, num(&a, 2, "z")?];
                self.walk(to).await
            }
            "target" => {
                let oid = self.object(a.first().ok_or("whom?")?).await?;
                self.click(oid).await?;
                self.until(PATIENCE, "target", |w, _| w.target == oid).await
            }
            "untarget" => self.send(packet(0x48, |w| w.write_i16(0))).await,
            "talk" => {
                let oid = self.object(a.first().ok_or("to whom?")?).await?;
                self.approach(oid).await?;
                self.click(oid).await?;
                self.until(PATIENCE, "target", |w, _| w.target == oid)
                    .await?;
                self.wait(Duration::from_millis(150)).await?;
                let b = self.bot()?;
                b.mark = b.world.events.len();
                self.click(oid).await?;
                self.until(PATIENCE, "dialog window", |w, m| {
                    w.events[m..].iter().any(|e| matches!(e, Event::Html(_)))
                })
                .await
            }
            "click" => self.follow(&a).await,
            "bypass" => {
                let cmd = a.join(" ");
                self.send(packet(0x23, |w| w.write_string(&cmd))).await?;
                self.wait(Duration::from_millis(400)).await
            }
            "attack" | "kill" => {
                let oid = self.object(a.first().ok_or("whom?")?).await?;
                let limit = option(&a, "within")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(60);
                self.fight(oid, cmd == "kill", Duration::from_secs(limit))
                    .await
            }
            "cast" => {
                let skill = num(&a, 0, "a skill id")?;
                self.send(packet(0x39, |w| {
                    w.write_i32(skill);
                    w.write_i32(0);
                    w.write_u8(0);
                }))
                .await?;
                let me = self.world()?.oid;
                self.until(PATIENCE, "cast", |w, m| {
                    w.events[m..]
                        .iter()
                        .any(|e| matches!(e, Event::Cast(c, _, s, _) if *c == me && *s == skill))
                })
                .await
            }
            "use" => {
                let oid = self.held(&a)?;
                self.send(packet(0x19, |w| {
                    w.write_i32(oid);
                    w.write_i32(0);
                }))
                .await?;
                self.wait(Duration::from_millis(400)).await
            }
            "drop" => {
                let oid = self.held(&a)?;
                let count = num(&a, 1, "a count").unwrap_or(1);
                let at = self.world()?.pos;
                self.send(packet(0x17, |w| {
                    w.write_i32(oid);
                    w.write_i64(count);
                    for v in &at {
                        w.write_i32(*v);
                    }
                }))
                .await?;
                self.wait(Duration::from_millis(400)).await
            }
            "destroy" => {
                let oid = self.held(&a)?;
                let count = num(&a, 1, "a count").unwrap_or(1);
                self.send(packet(0x60, |w| {
                    w.write_i32(oid);
                    w.write_i64(count);
                }))
                .await?;
                self.wait(Duration::from_millis(400)).await
            }
            "pickup" => {
                let id: i32 = num(&a, 0, "an item id")?;
                let me = self.world()?.pos;
                let w = self.world()?;
                let oid = *w
                    .ground
                    .iter()
                    .filter(|(_, g)| g.0 == id)
                    .min_by(|a, b| distance(a.1.2, me).total_cmp(&distance(b.1.2, me)))
                    .ok_or(format!("no item {id} on the ground"))?
                    .0;
                self.click(oid).await?;
                self.until(PATIENCE, "pickup", |w, _| !w.ground.contains_key(&oid))
                    .await
            }
            "buy" => {
                let (id, count): (i32, i64) = (
                    num(&a, 0, "an item id")?,
                    num(&a, 1, "a count").unwrap_or(1),
                );
                let (list, rows) = self.world()?.shop.clone().ok_or("no shop window is open")?;
                if !rows.iter().any(|r| r.0 == id) {
                    return Err(format!("the shop does not sell {id}: {rows:?}"));
                }
                self.send(packet(0x40, |w| {
                    w.write_i32(list);
                    w.write_i32(1);
                    w.write_i32(id);
                    w.write_i64(count);
                }))
                .await?;
                self.wait(Duration::from_millis(400)).await
            }
            "sell" => {
                let oid = self.held(&a)?;
                let count = num(&a, 1, "a count").unwrap_or(1);
                let w = self.world()?;
                let id = w.items[&oid].id;
                let list = w.shop.as_ref().ok_or("no shop window is open")?.0;
                self.send(packet(0x37, |w| {
                    w.write_i32(list);
                    w.write_i32(1);
                    w.write_i32(oid);
                    w.write_i32(id);
                    w.write_i64(count);
                }))
                .await?;
                self.wait(Duration::from_millis(400)).await
            }
            "learn" => {
                let (id, level): (i32, i32) = (num(&a, 0, "a skill id")?, num(&a, 1, "a level")?);
                for op in [0x73u8, 0x7C] {
                    self.send(packet(op, |w| {
                        w.write_i32(id);
                        w.write_i32(level);
                        w.write_i32(0); // class skill
                    }))
                    .await?;
                    self.wait(Duration::from_millis(300)).await?;
                }
                Ok(())
            }
            "action" => {
                let id = num(&a, 0, "an action id")?;
                self.send(packet(0x56, |w| {
                    w.write_i32(id);
                    w.write_i32(0);
                    w.write_u8(0);
                }))
                .await
            }
            "say" | "shout" => {
                let text = a.join(" ");
                let kind = i32::from(cmd == "shout");
                self.send(packet(0x49, |w| {
                    w.write_string(&text);
                    w.write_i32(kind);
                }))
                .await
            }
            "tell" => {
                let to = self.name_of(a.first().ok_or("whom?")?);
                let text = a[1..].join(" ");
                self.send(packet(0x49, |w| {
                    w.write_string(&text);
                    w.write_i32(2);
                    w.write_string(&to);
                }))
                .await
            }
            "revive" => {
                // 0 is the village; the client sends it from the death window.
                let to = num(&a, 0, "a point").unwrap_or(0);
                self.send(packet(0x7D, |w| w.write_i32(to))).await?;
                self.until(Duration::from_secs(15), "revival", |w, _| !w.dead)
                    .await
            }
            "answer" => {
                let yes = i32::from(a.first().is_some_and(|v| v == "yes"));
                let (id, from) = self.world()?.dialog.take().ok_or("nothing was asked")?;
                self.send(packet(0xC6, |w| {
                    w.write_i32(id);
                    w.write_i32(yes);
                    w.write_i32(from);
                }))
                .await?;
                self.wait(Duration::from_millis(300)).await
            }
            "invite" => {
                let to = self.name_of(a.first().ok_or("whom?")?);
                self.send(packet(0x42, |w| {
                    w.write_string(&to);
                    w.write_i32(0);
                }))
                .await?;
                self.wait(Duration::from_millis(300)).await
            }
            "join" => {
                let yes = i32::from(a.first().is_none_or(|v| v != "no"));
                self.send(packet(0x43, |w| w.write_i32(yes))).await?;
                self.wait(Duration::from_millis(300)).await
            }
            "leave" => self.send(vec![0x44]).await,
            "trade" => {
                // ask NAME | yes | no | add ITEM COUNT | done
                let p = match a.first().map(String::as_str) {
                    Some("ask") => {
                        let oid = self.object(a.get(1).ok_or("whom?")?).await?;
                        packet(0x1A, |w| w.write_i32(oid))
                    }
                    Some(v @ ("yes" | "no")) => {
                        let yes = i32::from(v == "yes");
                        packet(0x55, |w| w.write_i32(yes))
                    }
                    Some("add") => {
                        let oid = self.held(&a[1..])?;
                        let count = num(&a, 2, "a count").unwrap_or(1);
                        packet(0x1B, |w| {
                            w.write_i32(1);
                            w.write_i32(oid);
                            w.write_i64(count);
                        })
                    }
                    Some(v @ ("done" | "cancel")) => {
                        let done = i32::from(v == "done");
                        packet(0x1C, |w| w.write_i32(done))
                    }
                    _ => return Err("trade ask|yes|no|add|done|cancel".into()),
                };
                self.send(p).await?;
                self.wait(Duration::from_millis(400)).await
            }
            "abort" => {
                let quest = num(&a, 0, "a quest id")?;
                self.send(packet(0x63, |w| w.write_i32(quest))).await?;
                self.wait(Duration::from_millis(300)).await
            }
            "raw" => {
                let hex: String = a.concat();
                let bytes = (0..hex.len() / 2)
                    .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16))
                    .collect::<Result<Vec<u8>, _>>()
                    .map_err(|e| e.to_string())?;
                self.send(bytes).await?;
                self.wait(Duration::from_millis(400)).await
            }
            "expect" => self.expect(&a).await,
            "print" => self.print(a.first().map_or("state", String::as_str)),
            _ => Err(format!("unknown action {cmd}")),
        }
    }

    /// `login NAME [class=N] [race=N] [female] [gm]`
    async fn login(&mut self, a: &[String]) -> Result<(), String> {
        let name = a.first().ok_or("a client name expected")?.clone();
        let class: i32 = option(a, "class")
            .map_or(Ok(0), str::parse)
            .map_err(|_| "class")?;
        // A class of CREATABLE_CLASSES says its race; the rest are refused anyway.
        let race = match option(a, "race") {
            Some(r) => r.parse().map_err(|_| "race")?,
            None => data::player_template::CREATABLE_CLASSES
                .iter()
                .find(|c| c.0 == class)
                .map(|c| c.1 as i32)
                .ok_or(format!("class {class} cannot be created"))?,
        };
        let female = a.iter().any(|w| w == "female") || race == 6 || class == 124;
        let account = Account {
            login: self.o.login,
            server_key: self.o.server_key.clone(),
            server_id: self.o.server_id,
            name: option(a, "account")
                .map_or_else(|| format!("{name}{}", self.tag), str::to_string)
                .to_lowercase(),
            password: option(a, "password").unwrap_or("fake").to_string(),
        };
        let mut lobby = Lobby::open(&account).await?;
        if lobby.characters() == 0 {
            let mut full = format!("{name}{}", self.tag);
            full[..1].make_ascii_uppercase();
            lobby.create(&full, race, female, class).await?;
            if a.iter().any(|w| w == "gm") {
                self.promote(&full).await?;
            }
        }
        // The account cannot log in again while this connection holds it.
        drop(lobby);
        self.bots.insert(
            name.clone(),
            Bot {
                account,
                link: None,
                world: World::default(),
                mark: 0,
                selected: Instant::now(),
            },
        );
        self.current = name;
        self.enter().await
    }

    /// Gives a character GM rights in the database, before it is loaded.
    async fn promote(&self, name: &str) -> Result<(), String> {
        use entities::entity::characters::{Column, Entity};
        let url = self.o.db.as_deref().ok_or("a `gm` needs --db")?;
        let db = commons::db::connect(url, 1)
            .await
            .map_err(|e| e.to_string())?;
        for _ in 0..50 {
            let done = Entity::update_many()
                .col_expr(Column::Accesslevel, Expr::value(100))
                .filter(Column::CharName.eq(name))
                .exec(&db)
                .await
                .map_err(|e| e.to_string())?;
            if done.rows_affected == 1 {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        Err(format!("{name} is not in the database"))
    }

    async fn enter(&mut self) -> Result<(), String> {
        let account = self.bot()?.account.clone();
        // A character just logged out may still be saving.
        tokio::time::sleep(Duration::from_millis(500)).await;
        let (link, selected) = Lobby::open(&account).await?.enter(0).await?;
        let mut r = commons::network::PacketReader::new(&selected[1..]);
        let name = r.read_string().ok_or("CharacterSelected is cut short")?;
        let oid = r.read_i32().ok_or("CharacterSelected is cut short")?;
        let b = self.bot()?;
        b.link = Some(link);
        b.world = World {
            oid,
            name,
            ..Default::default()
        };
        b.mark = 0;
        b.selected = Instant::now();
        self.until(Duration::from_secs(10), "UserInfo", |w, _| w.max_hp > 0)
            .await?;
        self.wait(Duration::from_millis(1000)).await
    }

    /// Logs out (0x00) or goes back to the lobby (0x57), and lets the link go.
    async fn leave(&mut self, op: u8) -> Result<(), String> {
        self.send(vec![op]).await?;
        self.wait(Duration::from_millis(800)).await?;
        let name = if op == 0 {
            "LOG_OUT_OK"
        } else {
            "RESTART_RESPONSE"
        };
        let b = self.bot()?;
        let said = b.world.events[b.mark..]
            .iter()
            .any(|e| matches!(e, Event::Packet(p) if p == name));
        b.link = None;
        if said {
            Ok(())
        } else {
            Err(format!("the server did not answer with {name}"))
        }
    }

    /// An object by client name, NPC id, NPC name, or `self`.
    async fn object(&mut self, what: &str) -> Result<i32, String> {
        if what == "self" {
            return Ok(self.world()?.oid);
        }
        if what == "target" {
            return Ok(self.world()?.target);
        }
        if let Some(b) = self.bots.get(what) {
            return Ok(b.world.oid);
        }
        let end = Instant::now() + PATIENCE;
        loop {
            self.pump().await?;
            let w = self.world()?;
            let me = w.pos;
            let near = w
                .npcs
                .iter()
                .filter(|(_, n)| !n.dead && (n.id.to_string() == what || n.name == what))
                .min_by(|a, b| distance(a.1.pos, me).total_cmp(&distance(b.1.pos, me)))
                .map(|(oid, _)| *oid)
                .or_else(|| {
                    let mut statics = w.statics.iter();
                    statics
                        .find(|(_, id)| id.to_string() == what)
                        .map(|(oid, _)| *oid)
                });
            if let Some(oid) = near {
                return Ok(oid);
            }
            if Instant::now() >= end {
                return Err(format!("no {what} in sight"));
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    fn name_of(&self, client: &str) -> String {
        self.bots
            .get(client)
            .map_or_else(|| client.to_string(), |b| b.world.name.clone())
    }

    /// The object id of a held item, the worn one last.
    fn held(&mut self, a: &[String]) -> Result<i32, String> {
        let id: i32 = num(a, 0, "an item id")?;
        self.world()?
            .items
            .iter()
            .filter(|(_, i)| i.id == id)
            .min_by_key(|(_, i)| i.equipped)
            .map(|(oid, _)| *oid)
            .ok_or(format!("no item {id} in the bag"))
    }

    async fn click(&mut self, oid: i32) -> Result<(), String> {
        let at = self.world()?.pos;
        self.send(packet(0x1F, |w| {
            w.write_i32(oid);
            for v in &at {
                w.write_i32(*v);
            }
            w.write_u8(0);
        }))
        .await
    }

    /// Walks to a point the way a mouse click does, reporting the position on
    /// the way and on arrival.
    async fn walk(&mut self, to: [i32; 3]) -> Result<(), String> {
        let from = self.world()?.pos;
        self.send(packet(0x0F, |w| {
            to.iter().chain(&from).for_each(|v| w.write_i32(*v));
            w.write_i32(1);
        }))
        .await?;
        self.wait(Duration::from_millis(200)).await?;
        // The server answers with where it lets the character go; round an
        // obstacle it sends the next leg once this one is done.
        let mut from = from;
        loop {
            let to = self.world()?.pos;
            if to == from {
                return Ok(());
            }
            self.leg(from, to).await?;
            self.wait(Duration::from_millis(400)).await?;
            from = to;
        }
    }

    /// One straight run, reporting the position twice a second.
    async fn leg(&mut self, from: [i32; 3], to: [i32; 3]) -> Result<(), String> {
        let whole = distance(from, to);
        let start = Instant::now();
        loop {
            let w = self.world()?;
            if w.pos != to {
                return Ok(()); // sent elsewhere on the way
            }
            let speed = (f64::from(w.run_speed) * w.speed_mult.max(0.1)).max(1.0);
            let gone = start.elapsed().as_secs_f64() * speed;
            let part = if whole > 0.0 {
                (gone / whole).min(1.0)
            } else {
                1.0
            };
            let at: Vec<i32> = (0..3)
                .map(|i| from[i] + (f64::from(to[i] - from[i]) * part).to_i32())
                .collect();
            self.send(packet(0x59, |w| {
                for v in &at {
                    w.write_i32(*v);
                }
                w.write_i32(0);
                w.write_i32(0);
            }))
            .await?;
            if part >= 1.0 {
                return Ok(());
            }
            self.wait(Duration::from_millis(500)).await?;
        }
    }

    async fn approach(&mut self, oid: i32) -> Result<(), String> {
        let w = self.world()?;
        let Some(n) = w.npcs.get(&oid) else {
            return Ok(());
        };
        let (me, at) = (w.pos, n.pos);
        let d = distance(me, at);
        if d <= REACH {
            return Ok(());
        }
        let part = (d - REACH * 0.6) / d;
        let step = |i: usize| me[i] + (f64::from(at[i] - me[i]) * part).to_i32();
        self.walk([step(0), step(1), at[2]]).await
    }

    /// Clicks the target again until it dies, or once it has been hit.
    async fn fight(&mut self, oid: i32, to_death: bool, limit: Duration) -> Result<(), String> {
        let end = Instant::now() + limit;
        self.click(oid).await?;
        self.until(PATIENCE, "target", |w, _| w.target == oid)
            .await?;
        let me = self.world()?.oid;
        loop {
            self.click(oid).await?;
            for _ in 0..20 {
                self.wait(Duration::from_millis(100)).await?;
                let b = self.bot()?;
                let now = &b.world.events[b.mark..];
                if b.world.dead {
                    return Err("the character died".into());
                }
                if now.iter().any(|e| matches!(e, Event::Died(o) if *o == oid))
                    || !to_death
                        && now
                            .iter()
                            .any(|e| matches!(e, Event::Hit(a, t, _) if (*a, *t) == (me, oid)))
                {
                    return Ok(());
                }
            }
            if Instant::now() >= end {
                let hits = self.hits(me, oid)?;
                return Err(format!(
                    "still standing after {} s: {hits}",
                    limit.as_secs()
                ));
            }
        }
    }

    fn hits(&mut self, from: i32, to: i32) -> Result<String, String> {
        let b = self.bot()?;
        let all: Vec<i32> = b.world.events[b.mark..]
            .iter()
            .filter_map(|e| match e {
                Event::Hit(a, t, d) if (*a, *t) == (from, to) => Some(*d),
                _ => None,
            })
            .collect();
        Ok(format!(
            "{} blows, {} damage",
            all.len(),
            all.iter().sum::<i32>()
        ))
    }

    /// Follows a link of the open window by a part of its label or its action.
    /// `name=value` fills an edit box.
    async fn follow(&mut self, a: &[String]) -> Result<(), String> {
        let want = a.first().ok_or("which link?")?.to_lowercase();
        let w = self.world()?;
        let all: Vec<(String, String)> = [w.html.as_ref().map(|h| &h.1), w.tutorial.as_ref()]
            .into_iter()
            .flatten()
            .flat_map(|h| links(h))
            .collect();
        let (_, action) = all
            .iter()
            .find(|(l, _)| text_of(l).to_lowercase() == want)
            .or_else(|| {
                all.iter().find(|(l, act)| {
                    l.to_lowercase().contains(&want) || act.to_lowercase().contains(&want)
                })
            })
            .cloned()
            .ok_or_else(|| {
                let have: Vec<String> = all
                    .iter()
                    .map(|(l, act)| format!("[{}] {act}", text_of(l)))
                    .collect();
                format!("no such link; the window has: {}", have.join(", "))
            })?;
        let mut action = action;
        for (k, v) in a[1..].iter().filter_map(|w| w.split_once('=')) {
            action = action.replace(&format!("${k}"), v);
        }
        let p = if let Some(c) = action.strip_prefix("bypass ") {
            let c = c.trim().trim_start_matches("-h ").trim().to_string();
            packet(0x23, |w| w.write_string(&c))
        } else if let Some(c) = action.strip_prefix("link ") {
            let c = c.trim().to_string();
            if c.starts_with("tutorial") {
                packet(0x85, |w| {
                    w.write_i32(0);
                    w.write_string(&c);
                })
            } else {
                packet(0x22, |w| w.write_string(&c))
            }
        } else {
            packet(0x86, |w| w.write_string(&action))
        };
        self.send(p).await?;
        self.wait(Duration::from_millis(500)).await
    }

    /// `expect [not] WHAT ... [within=MS]`
    async fn expect(&mut self, a: &[String]) -> Result<(), String> {
        let mut a = a.to_vec();
        let limit = option(&a, "within")
            .and_then(|v| v.parse().ok())
            .map_or(PATIENCE, Duration::from_millis);
        a.retain(|w| !w.starts_with("within="));
        let not = a.first().is_some_and(|w| w == "not");
        if not {
            a.remove(0);
        }
        let what = if a.is_empty() {
            String::new()
        } else {
            a.remove(0)
        };
        // An event must not happen, for a moment; a state must come to an end.
        let event = [
            "html", "sm", "say", "screen", "teleport", "cast", "ask", "packet",
        ]
        .contains(&what.as_str());
        let quiet = not && event;
        let end = Instant::now()
            + if quiet {
                Duration::from_millis(500)
            } else {
                limit
            };
        loop {
            self.pump().await?;
            let (met, have) = self.check(&what, &a)?;
            if quiet && met {
                return Err(format!("it did: {have}"));
            }
            if !quiet && met != not {
                return Ok(());
            }
            if Instant::now() >= end {
                return if quiet {
                    Ok(())
                } else {
                    Err(format!("have: {have}"))
                };
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    }

    /// Whether an expectation is met, and what there is instead.
    fn check(&mut self, what: &str, a: &[String]) -> Result<(bool, String), String> {
        let other = match what {
            "party" | "target" => a
                .first()
                .and_then(|n| self.bots.get(n))
                .map(|b| b.world.oid),
            _ => None,
        };
        let bot = self.bot()?;
        let (world, now) = (&bot.world, &bot.world.events[bot.mark..]);
        let text = a.first().cloned().unwrap_or_default();
        let number = |have: i64, a: &[String]| Ok((holds(have, a)?, have.to_string()));
        let any = |f: &dyn Fn(&Event) -> Option<(bool, String)>| {
            let seen: Vec<(bool, String)> = now.iter().filter_map(f).collect();
            let have: Vec<&str> = seen.iter().map(|s| s.1.as_str()).collect();
            Ok((seen.iter().any(|s| s.0), have.join(" | ")))
        };
        match what {
            "level" => number(world.level.into(), a),
            "class" => number(world.class.into(), a),
            "hp" => number(world.hp.into(), a),
            "mp" => number(world.mp.into(), a),
            "maxhp" => number(world.max_hp.into(), a),
            "maxmp" => number(world.max_mp.into(), a),
            "exp" => number(world.exp, a),
            "sp" => number(world.sp, a),
            "patk" => number(world.stats.p_atk.into(), a),
            "pdef" => number(world.stats.p_def.into(), a),
            "matk" => number(world.stats.m_atk.into(), a),
            "mdef" => number(world.stats.m_def.into(), a),
            "pspd" => number(world.stats.p_atk_spd.into(), a),
            "mspd" => number(world.stats.m_atk_spd.into(), a),
            "speed" => number(
                (f64::from(world.run_speed) * world.speed_mult)
                    .round()
                    .to_i64(),
                a,
            ),
            "dead" => Ok((world.dead, if world.dead { "dead" } else { "alive" }.into())),
            "online" => Ok((bot.link.is_some(), "the connection".into())),
            "item" => {
                let id: i32 = num(a, 0, "an item id")?;
                let have: i64 = world
                    .items
                    .values()
                    .filter(|i| i.id == id)
                    .map(|i| i.count)
                    .sum();
                if a.len() > 1 {
                    number(have, &a[1..])
                } else {
                    Ok((have > 0, have.to_string()))
                }
            }
            "worn" => {
                let id: i32 = num(a, 0, "an item id")?;
                let worn: Vec<i32> = world
                    .items
                    .values()
                    .filter(|i| i.equipped)
                    .map(|i| i.id)
                    .collect();
                Ok((worn.contains(&id), format!("worn {worn:?}")))
            }
            "enchant" => {
                let id: i32 = num(a, 0, "an item id")?;
                let have = world
                    .items
                    .values()
                    .filter(|i| i.id == id)
                    .map(|i| i.enchant)
                    .max();
                number(have.map_or(-1, i64::from), &a[1..])
            }
            "skill" => {
                let have = world
                    .skills
                    .get(&num(a, 0, "a skill id")?)
                    .copied()
                    .unwrap_or(0);
                if a.len() > 1 {
                    number(have.into(), &a[1..])
                } else {
                    Ok((have > 0, format!("level {have}")))
                }
            }
            "buff" => {
                let id: i32 = num(a, 0, "a skill id")?;
                Ok((world.buffs.contains_key(&id), format!("{:?}", world.buffs)))
            }
            // The bit set of a quest's conditions, read as the highest one.
            "quest" => {
                let id: i32 = num(a, 0, "a quest id")?;
                let have = world
                    .quests
                    .get(&id)
                    .map(|c| i64::from(32 - (*c & i32::MAX).leading_zeros()));
                match have {
                    Some(c) if a.len() > 1 => number(c, &a[1..]),
                    Some(c) => Ok((true, format!("cond {c}"))),
                    None => Ok((false, format!("not under way; {:?}", world.quests.keys()))),
                }
            }
            "npc" => {
                let mut ids: Vec<i32> = world
                    .npcs
                    .values()
                    .filter(|n| !n.dead)
                    .map(|n| n.id)
                    .collect();
                ids.sort_unstable();
                ids.dedup();
                Ok((
                    ids.contains(&num(a, 0, "an npc id")?),
                    format!("in sight {ids:?}"),
                ))
            }
            "near" => {
                let to = [num(a, 0, "x")?, num(a, 1, "y")?, num(a, 2, "z")?];
                let within: f64 = num(a, 3, "a distance").unwrap_or(100.0);
                Ok((
                    distance(world.pos, to) <= within,
                    format!("at {:?}", world.pos),
                ))
            }
            "target" => {
                let have = world.npcs.get(&world.target).map_or(world.target, |n| n.id);
                let met = match text.as_str() {
                    "none" => world.target == 0,
                    "self" => world.target == world.oid,
                    t => other == Some(world.target) || have.to_string() == t,
                };
                Ok((met, format!("target {have}")))
            }
            "party" => {
                let met = other.map_or(!world.party.is_empty(), |o| world.party.contains_key(&o));
                Ok((met, format!("{:?}", world.party.values())))
            }
            "html" => any(&|e| match e {
                Event::Html(h) | Event::Tutorial(h) => {
                    let t = text_of(h);
                    Some((t.contains(&text) || h.contains(&text), t))
                }
                _ => None,
            }),
            "sm" => {
                let id: i32 = num(a, 0, "a system message id")?;
                let part = a.get(1).cloned().unwrap_or_default();
                any(&|e| match e {
                    Event::Sm(i, p) => {
                        let p = p.join(",");
                        Some((*i == id && p.contains(&part), format!("{i}({p})")))
                    }
                    _ => None,
                })
            }
            "say" => any(&|e| match e {
                Event::Say(f, t) => Some((t.contains(&text), format!("{f}: {t}"))),
                Event::NpcSay(id, t) => Some((
                    id.to_string() == text || t.contains(&text) && !t.is_empty(),
                    format!("{id} {t}"),
                )),
                _ => None,
            }),
            "screen" => any(&|e| match e {
                Event::Screen(id, t) => Some((
                    id.to_string() == text || t.contains(&text) && !t.is_empty(),
                    format!("{id} {t}"),
                )),
                _ => None,
            }),
            "teleport" => any(&|e| match e {
                Event::Teleport(p) => Some((true, format!("{p:?}"))),
                _ => None,
            }),
            "cast" => {
                let id: i32 = num(a, 0, "a skill id")?;
                any(&|e| match e {
                    Event::Cast(_, _, s, l) => Some((*s == id, format!("{s}-{l}"))),
                    _ => None,
                })
            }
            "ask" => any(&|e| match e {
                Event::Dialog(id) => Some((true, format!("dialog {id}"))),
                Event::PartyAsk(f) => Some((true, format!("party from {f}"))),
                Event::TradeAsk(f) => Some((true, format!("trade from {f}"))),
                _ => None,
            }),
            "packet" => any(&|e| match e {
                Event::Packet(p) => Some((p.eq_ignore_ascii_case(&text), p.clone())),
                _ => None,
            }),
            "shop" => {
                let have = world.shop.clone().unwrap_or_default();
                let met = match a.first() {
                    Some(_) => have.1.iter().any(|r| r.0.to_string() == text),
                    None => world.shop.is_some(),
                };
                Ok((met, format!("{have:?}")))
            }
            _ => Err(format!("cannot expect {what:?}")),
        }
    }

    fn print(&mut self, what: &str) -> Result<(), String> {
        let w = self.world()?;
        let say = |s: String| println!("          {s}");
        match what {
            "state" => {
                say(format!(
                    "{} oid {} class {} level {} at {:?}",
                    w.name, w.oid, w.class, w.level, w.pos
                ));
                say(format!(
                    "hp {}/{} mp {}/{} cp {}/{} exp {} sp {} {:?}",
                    w.hp, w.max_hp, w.mp, w.max_mp, w.cp, w.max_cp, w.exp, w.sp, w.stats
                ));
            }
            "html" => {
                for h in [w.html.as_ref().map(|h| &h.1), w.tutorial.as_ref()]
                    .into_iter()
                    .flatten()
                {
                    say(text_of(h));
                    for (l, act) in links(h) {
                        say(format!("  [{}] {act}", text_of(&l)));
                    }
                }
            }
            "npcs" => {
                let me = w.pos;
                let mut all: Vec<_> = w.npcs.values().collect();
                all.sort_by(|a, b| distance(a.pos, me).total_cmp(&distance(b.pos, me)));
                for n in all {
                    say(format!(
                        "{} {} {} {:?} {:.0} away hp {}/{}{}{}",
                        n.id,
                        n.name,
                        n.title,
                        n.pos,
                        distance(n.pos, me),
                        n.hp,
                        n.max_hp,
                        if n.attackable { " attackable" } else { "" },
                        if n.dead { " dead" } else { "" }
                    ));
                }
            }
            "players" => w.players.values().for_each(|p| say(format!("{p:?}"))),
            "items" => w.items.iter().for_each(|i| say(format!("{i:?}"))),
            "ground" => w.ground.iter().for_each(|i| say(format!("{i:?}"))),
            "skills" => say(format!("{:?}", w.skills)),
            "quests" => say(format!("{:?}", w.quests)),
            "buffs" => say(format!("{:?}", w.buffs)),
            "events" => {
                self.explain();
            }
            _ => return Err(format!("cannot print {what}")),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_splits_on_blanks_outside_quotes() {
        assert_eq!(
            words(r#"click "About the quest" a=1"#),
            ["click", "About the quest", "a=1"]
        );
    }

    #[test]
    fn links_are_found_whatever_their_spelling() {
        let html = r#"<html><body>Hi<br><a action="bypass -h npc_1_Quest">Quest</a>
            <Button value="OK" action='bypass go' width=80></body></html>"#;
        assert_eq!(
            links(html),
            [
                ("Quest".to_string(), "bypass -h npc_1_Quest".to_string()),
                ("OK".to_string(), "bypass go".to_string())
            ]
        );
        assert_eq!(text_of(html), "Hi Quest");
    }

    #[test]
    fn a_comparison_reads_its_sign() {
        let w = |s: &str| words(s);
        assert!(holds(5, &w("5")).unwrap() && holds(5, &w(">= 5")).unwrap());
        assert!(!holds(5, &w("< 5")).unwrap());
    }
}
