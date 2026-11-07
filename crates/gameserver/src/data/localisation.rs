//! The multilingual tables under `data/lang/{lang}/` — ports of
//! `SystemMessageId.loadLocalisations`, `NpcStringId.loadLocalisations`,
//! `SendMessageLocalisationData`, `NpcNameLocalisationData` and the item
//! names `WorldExchangeManager.load` reads — with the
//! `mechanics.clientstrings.Builder` the first two format through, and the
//! write-time rewrite `SystemMessage`, `NpcSay` and `ExShowScreenMessage` do
//! for a player whose language is not `en`.
//!
//! Loaded at boot with `MultiLangEnable` (and again by `//reload
//! localisations`), for every allowed language whose file exists. Kept from
//! Java:
//!
//! - A system message or npc string localisation is kept only for an id the
//!   Java class declares (`client_string_ids`). An unknown system message id is
//!   dropped quietly, but an unknown npc string id throws in
//!   `attachLocalizedText`, which ends the file there: the shipped `el` file
//!   opens with 25801, so none of its npc strings load. A translation that is
//!   empty or over 255 chars is skipped with a warning, and so is a missing
//!   one. A `$s0` throws in the `Builder` and ends the file too.
//! - A rewritten system message is sent as `$s1` (1987) with the formatted
//!   text. Its parameters format as Java's `toString` of their values: the
//!   numbers as numbers (an npc name as 1000000 + its id, an item name as
//!   the item id), and the skill, zone and popup parameters as an `int[]`,
//!   which Java prints as `[I@` and the array's identity hash. The port cannot
//!   reproduce the hash and writes `[I@0`.
//! - `NpcSay` and `ExShowScreenMessage` pass their parameter *list* as the one
//!   argument, so `$s1` reads `[a, b]` (`[]` with none) and `$s2` on reads
//!   `[PARAM-2]`. A screen message by system message id never carries its
//!   parameters on the wire, and the port's has none, so its `$s1` is `[]`.
//! - The `Builder` returns a lone parameter's value from the first argument
//!   whatever its number, and `null` with none.
//! - `SendMessageLocalisation` splits both sides on `XXX`. Without one it is an
//!   exact match; with them, a message containing every piece has each
//!   replaced in turn. Java keys the entries by the `String[]` itself, so they
//!   are tried in no fixed order; the port tries them in file order. A
//!   translation with fewer pieces throws in Java; the port stops replacing.
//! - A file that does not parse loads nothing. Past that, an entry missing an
//!   attribute or with a bad number ends the file, keeping the entries before
//!   it, except that a missing system message or npc string `id` only skips
//!   the entry.
//! - Java compares the languages by `hashCode`. With the two-letter codes the
//!   lists use no two collide, so the port compares them.
//! - Java takes a parameter number from any Unicode digit; the port reads ASCII
//!   ones.
//!
//! Java reads the item names from `ItemNameLocalisation.xml`, where the
//! datapack ships `ItemNamesLocalisation.xml`, so they never load here.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use commons::network::{PacketReader, PacketWriter};
use quick_xml::events::Event;
use tracing::{error, info, warn};

use crate::config::MultilingualConfig;
use crate::data::client_string_ids::{NPC_STRING_IDS, SYSTEM_MESSAGE_IDS};
use crate::network::server_packets::opcodes;

/// `SystemMessageId.S1_2`, what a rewritten system message is sent as.
const S1_2: i16 = 1987;

/// `SystemMessage.TYPE_*` as written.
const TYPE_TEXT: u8 = 0;

/// `mechanics.clientstrings.Builder`: a translation cut into its text and
/// its `$s1`…`$s9` (also `$c`, `$p`, any case) parameters.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Builder {
    /// A `BuilderText` alone.
    Text(String),
    /// A `BuilderObject` alone (0-based index).
    Param(usize),
    /// A `BuilderContainer`.
    Container(Vec<Part>),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Part {
    Text(String),
    Param(usize),
}

impl Builder {
    /// `Builder.newBuilder`. `Err` where `BuilderObject` throws on `$s0`.
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let a: Vec<u16> = text.encode_utf16().collect();
        let n = a.len();
        let mut parts = Vec::new();
        let mut i1 = 0;
        let mut i2 = 0;
        let text_of = |from: usize, to: usize| String::from_utf16_lossy(&a[from..to]);
        while i1 < n {
            // `(c == '$') && (index1 < (arrayLength - 2))`.
            if a[i1] == u16::from(b'$') && i1 + 2 < n {
                let c2 = a[i1 + 1];
                if b"cspCSP".iter().any(|&c| c2 == u16::from(c)) {
                    let c3 = a[i1 + 2];
                    if (u16::from(b'0')..=u16::from(b'9')).contains(&c3) {
                        let id = usize::from(c3 - u16::from(b'0'));
                        if id < 1 {
                            return Err(format!("Illegal Id: {id}"));
                        }
                        if i1 > i2 {
                            parts.push(Part::Text(text_of(i2, i1)));
                        }
                        parts.push(Part::Param(id - 1));
                        i1 += 2;
                        i2 = i1 + 1;
                    }
                }
            }
            i1 += 1;
        }
        if i1 > i2 {
            parts.push(Part::Text(text_of(i2, i1)));
        }
        if parts.len() == 1 {
            return Ok(match parts.pop() {
                Some(Part::Text(t)) => Builder::Text(t),
                Some(Part::Param(i)) => Builder::Param(i),
                None => unreachable!(),
            });
        }
        Ok(Builder::Container(parts))
    }

    /// `Builder.toString(Object... params)`, the parameters already in their
    /// `toString` form.
    pub(crate) fn format(&self, params: &[String]) -> String {
        match self {
            Builder::Text(t) => t.clone(),
            Builder::Param(_) => params
                .first()
                .cloned()
                .unwrap_or_else(|| "null".to_string()),
            Builder::Container(parts) => parts
                .iter()
                .map(|p| match p {
                    Part::Text(t) => t.clone(),
                    Part::Param(i) => match params.get(*i) {
                        Some(v) => v.clone(),
                        None => format!("[PARAM-{}]", i + 1),
                    },
                })
                .collect(),
        }
    }
}

/// Every table, by language.
#[derive(Debug, Default)]
pub struct Localisations {
    /// `SystemMessageLocalisation.xml`: lang → message id → text.
    system_messages: HashMap<String, HashMap<i32, Builder>>,
    /// `NpcStringLocalisation.xml`: lang → npc string id → text.
    npc_strings: HashMap<String, HashMap<i32, Builder>>,
    /// `SendMessageLocalisation.xml`: lang → (message, translation) split on
    /// `XXX`, in file order.
    send_messages: HashMap<String, Vec<(Vec<String>, Vec<String>)>>,
    /// `NpcNameLocalisation.xml`: lang → npc id → `[name, title]`.
    npc_names: HashMap<String, HashMap<i32, [String; 2]>>,
    /// `ItemNameLocalisation.xml`: lang → item id → name, `-1` the "blessed"
    /// word.
    item_names: HashMap<String, HashMap<i32, String>>,
}

/// One element of a parsed file: its depth (1 for the root), name and
/// unescaped attributes.
struct Element {
    depth: usize,
    name: String,
    attrs: Vec<(String, String)>,
}

impl Element {
    fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

/// The whole document, or `None` where the DOM parse would throw — Java
/// parses a file completely before reading any of it.
fn parse_document(content: &str) -> Option<Vec<Element>> {
    let mut reader = quick_xml::Reader::from_str(content);
    let mut depth = 0usize;
    let mut out = Vec::new();
    loop {
        let (e, empty) = match reader.read_event().ok()? {
            Event::Eof => break,
            Event::Start(e) => (e, false),
            Event::Empty(e) => (e, true),
            Event::End(_) => {
                depth = depth.checked_sub(1)?;
                continue;
            }
            _ => continue,
        };
        depth += 1;
        let mut attrs = Vec::new();
        for a in e.attributes() {
            let a = a.ok()?;
            let value = a
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .ok()?
                .into_owned();
            attrs.push((a.key.as_ref().to_string(), value));
        }
        out.push(Element {
            depth,
            name: e.name().as_ref().to_string(),
            attrs,
        });
        if empty {
            depth -= 1;
        }
    }
    (depth == 0).then_some(out)
}

/// The `<localisation>` (or other) children of the root `<list>`, in order.
fn list_children<'a>(elements: &'a [Element], child: &'a str) -> impl Iterator<Item = &'a Element> {
    let mut in_list = false;
    elements.iter().filter(move |e| {
        if e.depth == 1 {
            in_list = e.name == "list";
        }
        in_list && e.depth == 2 && e.name == child
    })
}

fn read_file(root: &str, lang: &str, file: &str) -> Option<(String, String)> {
    let path = format!("{root}data/lang/{lang}/{file}");
    if !Path::new(&path).is_file() {
        return None;
    }
    let content = std::fs::read_to_string(&path).unwrap_or_default();
    Some((path, content))
}

/// Which of the two `ClientString` classes a file localises.
#[derive(Clone, Copy)]
enum ClientStrings {
    SystemMessage,
    NpcString,
}

impl ClientStrings {
    fn class(self) -> &'static str {
        match self {
            ClientStrings::SystemMessage => "SystemMessageId",
            ClientStrings::NpcString => "NpcStringId",
        }
    }

    fn short(self) -> &'static str {
        match self {
            ClientStrings::SystemMessage => "SMID",
            ClientStrings::NpcString => "NSID",
        }
    }

    fn known(self, id: i32) -> bool {
        match self {
            ClientStrings::SystemMessage => SYSTEM_MESSAGE_IDS.binary_search(&id).is_ok(),
            ClientStrings::NpcString => NPC_STRING_IDS.binary_search(&id).is_ok(),
        }
    }
}

/// `SystemMessageId.loadLocalisations` / `NpcStringId.loadLocalisations`.
fn load_client_strings(
    root: &str,
    cfg: &MultilingualConfig,
    kind: ClientStrings,
    file: &str,
) -> HashMap<String, HashMap<i32, Builder>> {
    let class = kind.class();
    let mut out: HashMap<String, HashMap<i32, Builder>> = HashMap::new();
    if !cfg.enable {
        info!("{class}: MultiLanguage disabled.");
        return out;
    }
    for lang in &cfg.allowed {
        let Some((path, content)) = read_file(root, lang, file) else {
            continue;
        };
        match parse_document(&content) {
            None => error!("{class}: Failed loading '{path}'"),
            Some(elements) => {
                for e in list_children(&elements, "localisation") {
                    let Some(raw_id) = e.attr("id") else {
                        continue;
                    };
                    let Ok(id) = raw_id.parse::<i32>() else {
                        error!("{class}: Failed loading '{path}'");
                        break;
                    };
                    let known = kind.known(id);
                    let Some(text) = e.attr("translation") else {
                        warn!(
                            "{class}: No text defined for {} '{id}', lang '{lang}'.",
                            kind.short()
                        );
                        continue;
                    };
                    let len = text.encode_utf16().count();
                    if len == 0 || len > 255 {
                        warn!(
                            "{class}: Invalid text defined for {} '{id}' (to long or empty), lang '{lang}'.",
                            kind.short()
                        );
                        continue;
                    }
                    // An unknown npc string has no array to attach to.
                    if !known && matches!(kind, ClientStrings::NpcString) {
                        error!("{class}: Failed loading '{path}'");
                        break;
                    }
                    let builder = match Builder::parse(text) {
                        Ok(b) => b,
                        Err(_) => {
                            error!("{class}: Failed loading '{path}'");
                            break;
                        }
                    };
                    if known {
                        out.entry(lang.clone()).or_default().insert(id, builder);
                    }
                }
            }
        }
        info!("{class}: Loaded localisations for [{lang}].");
    }
    out
}

/// `SendMessageLocalisationData.load`.
fn load_send_messages(
    root: &str,
    cfg: &MultilingualConfig,
) -> HashMap<String, Vec<(Vec<String>, Vec<String>)>> {
    let mut out = HashMap::new();
    if !cfg.enable {
        return out;
    }
    for lang in &cfg.allowed {
        let Some((path, content)) = read_file(root, lang, "SendMessageLocalisation.xml") else {
            continue;
        };
        let mut entries = Vec::new();
        match parse_document(&content) {
            None => warn!("Error parsing {path}"),
            Some(elements) => {
                for e in list_children(&elements, "localisation") {
                    let (Some(message), Some(translation)) =
                        (e.attr("message"), e.attr("translation"))
                    else {
                        warn!("Error parsing {path}");
                        break;
                    };
                    let split = |s: &str| {
                        commons::util::java_split(s, "XXX")
                            .into_iter()
                            .map(str::to_string)
                            .collect::<Vec<_>>()
                    };
                    entries.push((split(message), split(translation)));
                }
            }
        }
        if !entries.is_empty() {
            info!("SendMessageLocalisationData: Loaded localisations for [{lang}].");
            out.insert(lang.clone(), entries);
        }
    }
    out
}

/// `NpcNameLocalisationData.load`.
fn load_npc_names(
    root: &str,
    cfg: &MultilingualConfig,
) -> HashMap<String, HashMap<i32, [String; 2]>> {
    let mut out = HashMap::new();
    if !cfg.enable {
        return out;
    }
    for lang in &cfg.allowed {
        let Some((path, content)) = read_file(root, lang, "NpcNameLocalisation.xml") else {
            continue;
        };
        let mut names = HashMap::new();
        match parse_document(&content) {
            None => warn!("Error parsing {path}"),
            Some(elements) => {
                for e in list_children(&elements, "localisation") {
                    let (Some(Ok(id)), Some(name), Some(title)) = (
                        e.attr("id").map(str::parse::<i32>),
                        e.attr("name"),
                        e.attr("title"),
                    ) else {
                        warn!("Error parsing {path}");
                        break;
                    };
                    names.insert(id, [name.to_string(), title.to_string()]);
                }
            }
        }
        if !names.is_empty() {
            info!("NpcNameLocalisationData: Loaded localisations for [{lang}].");
            out.insert(lang.clone(), names);
        }
    }
    out
}

/// `WorldExchangeManager.parseDocument` for one language's file: `None` when
/// it is absent or does not read (Java keeps no map for it then).
fn load_item_names_file(root: &str, lang: &str) -> Option<HashMap<i32, String>> {
    let (path, content) = read_file(root, lang, "ItemNameLocalisation.xml")?;
    let Some(elements) = parse_document(&content) else {
        warn!("Error parsing {path}");
        return None;
    };
    let mut local = HashMap::new();
    for e in list_children(&elements, "blessed") {
        local.insert(-1, e.attr("name")?.to_string());
    }
    for e in list_children(&elements, "item") {
        let id = e.attr("id")?.parse::<i32>().ok()?;
        local.insert(id, e.attr("name")?.to_string());
    }
    Some(local)
}

/// `WorldExchangeManager.load`'s item names: every allowed language with
/// `MultiLangEnable`, then the world exchange's own default language when it
/// differs from `MultiLangDefault` and is still missing, enabled or not.
fn load_item_names(
    root: &str,
    cfg: &MultilingualConfig,
    world_exchange_lang: &str,
) -> HashMap<String, HashMap<i32, String>> {
    let mut out = HashMap::new();
    if cfg.enable {
        for lang in &cfg.allowed {
            if let Some(local) = load_item_names_file(root, lang)
                && !local.is_empty()
            {
                info!("WorldExchangeManager: Loaded ItemName localisations for [{lang}].");
                out.insert(lang.clone(), local);
            }
        }
    }
    if cfg.default != world_exchange_lang && !out.contains_key(world_exchange_lang) {
        match load_item_names_file(root, world_exchange_lang) {
            Some(local) => {
                out.insert(world_exchange_lang.to_string(), local);
            }
            None => {
                warn!("Cannot parse ItemNameLocalisation.xml: file does not exist or is not valid.")
            }
        }
    }
    out
}

impl Localisations {
    /// The boot load: `GameServer` reads the four text tables only with
    /// `MultiLangEnable`; the world exchange reads its item names either way.
    pub fn load(root: &str, cfg: &MultilingualConfig, world_exchange_lang: &str) -> Self {
        let mut tables = if cfg.enable {
            Self::load_text(root, cfg)
        } else {
            Self::default()
        };
        tables.item_names = load_item_names(root, cfg, world_exchange_lang);
        tables
    }

    /// `//reload localisations`: everything but the item names, which only
    /// the world exchange's own load reads.
    pub fn reload(&self, root: &str, cfg: &MultilingualConfig) -> Self {
        let mut tables = Self::load_text(root, cfg);
        tables.item_names = self.item_names.clone();
        tables
    }

    fn load_text(root: &str, cfg: &MultilingualConfig) -> Self {
        Self {
            system_messages: load_client_strings(
                root,
                cfg,
                ClientStrings::SystemMessage,
                "SystemMessageLocalisation.xml",
            ),
            npc_strings: load_client_strings(
                root,
                cfg,
                ClientStrings::NpcString,
                "NpcStringLocalisation.xml",
            ),
            send_messages: load_send_messages(root, cfg),
            npc_names: load_npc_names(root, cfg),
            item_names: HashMap::new(),
        }
    }

    /// `SystemMessageId.getLocalisation(lang)`.
    pub(crate) fn system_message(&self, lang: &str, id: i32) -> Option<&Builder> {
        self.system_messages.get(lang)?.get(&id)
    }

    /// `NpcStringId.getLocalisation(lang)`.
    pub(crate) fn npc_string(&self, lang: &str, id: i32) -> Option<&Builder> {
        self.npc_strings.get(lang)?.get(&id)
    }

    /// `NpcNameLocalisationData.getLocalisation(lang, id)`: `[name, title]`.
    pub(crate) fn npc_name(&self, lang: &str, npc_id: i32) -> Option<&[String; 2]> {
        self.npc_names.get(lang)?.get(&npc_id)
    }

    /// `NpcNameLocalisationData.hasLocalisation(id)`, in any language.
    pub(crate) fn has_npc_name(&self, npc_id: i32) -> bool {
        self.npc_names.values().any(|m| m.contains_key(&npc_id))
    }

    /// `WorldExchangeManager._localItemNames.get(lang)`.
    pub(crate) fn item_names(&self, lang: &str) -> Option<&HashMap<i32, String>> {
        self.item_names.get(lang)
    }

    /// `SendMessageLocalisationData.getLocalisation`'s table lookup and
    /// replace, for a player whose language is `lang`.
    pub(crate) fn send_message(&self, lang: Option<&str>, message: &str) -> String {
        let Some(entries) = lang.and_then(|l| self.send_messages.get(l)) else {
            return message.to_string();
        };
        let mut localisation = message.to_string();
        for (search, replacement) in entries {
            if search.len() == 1 {
                if search[0] == localisation {
                    return replacement[0].clone();
                }
            } else if search
                .iter()
                .all(|part| localisation.contains(part.as_str()))
            {
                for (i, part) in search.iter().enumerate() {
                    let Some(to) = replacement.get(i) else {
                        break;
                    };
                    localisation = localisation.replace(part.as_str(), to);
                }
                break;
            }
        }
        localisation
    }

    /// The localisation branch of `SystemMessage`, `NpcSay` and
    /// `ExShowScreenMessage.writeImpl` for a player whose language is `lang`
    /// (not `en`): the packet rewritten, or `None` to send it as built.
    pub(crate) fn localise_packet(&self, lang: &str, body: &[u8]) -> Option<Vec<u8>> {
        match *body.first()? {
            opcodes::SYSTEM_MESSAGE => self.localise_system_message(lang, &body[1..]),
            opcodes::NPC_SAY => self.localise_npc_say(lang, &body[1..]),
            opcodes::EX if body.get(1..3)? == opcodes::EX_SHOW_SCREEN_MESSAGE.to_le_bytes() => {
                self.localise_screen_message(lang, &body[3..])
            }
            _ => None,
        }
    }

    fn localise_system_message(&self, lang: &str, rest: &[u8]) -> Option<Vec<u8>> {
        let mut r = PacketReader::new(rest);
        let id = i32::from(r.read_i16()? as u16);
        let builder = self.system_message(lang, id)?;
        let count = r.read_u8()?;
        let mut params = Vec::with_capacity(usize::from(count));
        for _ in 0..count {
            params.push(match r.read_u8()? {
                0 | 12 => r.read_string()?,
                1..=3 | 11 => r.read_i32()?.to_string(),
                6 => r.read_i64()?.to_string(),
                9 | 20 | 24 => r.read_u8()?.to_string(),
                5 | 10 | 13 | 15 => r.read_i16()?.to_string(),
                4 => {
                    r.read_bytes(8)?;
                    "[I@0".to_string()
                }
                7 | 16 => {
                    r.read_bytes(12)?;
                    "[I@0".to_string()
                }
                _ => return None,
            });
        }
        let mut w = PacketWriter::new();
        w.write_u8(opcodes::SYSTEM_MESSAGE);
        w.write_i16(S1_2);
        w.write_u8(1);
        w.write_u8(TYPE_TEXT);
        w.write_string(&builder.format(&params));
        Some(w.into_bytes())
    }

    fn localise_npc_say(&self, lang: &str, rest: &[u8]) -> Option<Vec<u8>> {
        let mut r = PacketReader::new(rest);
        let [object_id, text_type, npc_id, npc_string] = r.read_i32_array::<4>()?;
        if !NPC_STRING_IDS.binary_search(&npc_string).is_ok() {
            return None;
        }
        let builder = self.npc_string(lang, npc_string)?;
        let list = java_list(&mut r)?;
        let mut w = PacketWriter::new();
        w.write_u8(opcodes::NPC_SAY);
        w.write_i32(object_id);
        w.write_i32(text_type);
        w.write_i32(npc_id);
        w.write_i32(-1);
        w.write_string(&builder.format(&[list]));
        Some(w.into_bytes())
    }

    fn localise_screen_message(&self, lang: &str, rest: &[u8]) -> Option<Vec<u8>> {
        let mut r = PacketReader::new(rest);
        let head = r.read_i32_array::<11>()?;
        let (sys_message_id, npc_string) = (head[1], head[10]);
        let text = if sys_message_id > -1 {
            // The system message form keeps its parameters off the wire.
            self.system_message(lang, sys_message_id)?
                .format(&["[]".to_string()])
        } else if npc_string > -1 {
            if !NPC_STRING_IDS.binary_search(&npc_string).is_ok() {
                return None;
            }
            let builder = self.npc_string(lang, npc_string)?;
            builder.format(&[java_list(&mut r)?])
        } else {
            return None;
        };
        let mut w = PacketWriter::new();
        w.write_u8(opcodes::EX);
        w.write_i16(opcodes::EX_SHOW_SCREEN_MESSAGE);
        for (i, v) in head.iter().enumerate() {
            // The id fields are written as -1.
            w.write_i32(if i == 1 || i == 10 { -1 } else { *v });
        }
        w.write_string(&text);
        Some(w.into_bytes())
    }
}

/// The rest of the packet's strings as Java's `List.toString`: `[a, b]`.
fn java_list(r: &mut PacketReader) -> Option<String> {
    let mut items = Vec::new();
    while r.remaining() > 0 {
        items.push(r.read_string()?);
    }
    Some(format!("[{}]", items.join(", ")))
}

/// A client's language for the write-time rewrite, with the tables it reads
/// — what Java reaches through `client.getPlayer().getLang()`. Only a
/// language other than `en` is kept, as only that one is ever rewritten.
#[derive(Debug, Clone)]
pub struct Recipient {
    pub(crate) lang: String,
    pub(crate) tables: Arc<Localisations>,
}

impl Recipient {
    /// The recipient for a player of language `lang`, `None` for `en` or
    /// none.
    pub fn of(lang: Option<&str>, tables: &Arc<Localisations>) -> Option<Self> {
        let lang = lang.filter(|l| *l != "en")?;
        Some(Self {
            lang: lang.to_string(),
            tables: Arc::clone(tables),
        })
    }

    /// The packet as this client is written it.
    pub fn localise(&self, body: bytes::Bytes) -> bytes::Bytes {
        match self.tables.localise_packet(&self.lang, &body) {
            Some(rewritten) => bytes::Bytes::from(rewritten),
            None => body,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::server_packets::{self as sp, SmParam};

    fn root() -> String {
        concat!(env!("CARGO_MANIFEST_DIR"), "/../../dist/game/").to_string()
    }

    fn enabled() -> MultilingualConfig {
        MultilingualConfig {
            enable: true,
            ..MultilingualConfig::default()
        }
        .with_allowed(&["en", "el"])
    }

    impl MultilingualConfig {
        fn with_allowed(mut self, langs: &[&str]) -> Self {
            self.allowed = langs.iter().map(|l| l.to_string()).collect();
            self
        }
    }

    #[test]
    fn builder_matches_java() {
        let b = Builder::parse("$s1 hit $c2 for $s3.").unwrap();
        let p = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(b.format(&p(&["A", "B", "7"])), "A hit B for 7.");
        assert_eq!(b.format(&p(&["A"])), "A hit [PARAM-2] for [PARAM-3].");
        assert_eq!(b.format(&[]), "[PARAM-1] hit [PARAM-2] for [PARAM-3].");
        // A lone parameter reads the first argument whatever its number.
        assert_eq!(Builder::parse("$s2").unwrap().format(&p(&["x", "y"])), "x");
        assert_eq!(Builder::parse("$s2").unwrap().format(&[]), "null");
        // `$s` at the very end, or without a digit, is text.
        assert_eq!(
            Builder::parse("cost $s").unwrap(),
            Builder::Text("cost $s".into())
        );
        assert!(Builder::parse("$s0").is_err());
    }

    #[test]
    fn shipped_el_files_load_as_java_does() {
        let t = Localisations::load(&root(), &enabled(), "en");
        // Id 34 is a declared system message.
        assert!(t.system_message("el", 34).is_some());
        // The npc string file opens with an undeclared id (25801), which
        // ends it at once.
        assert!(t.npc_string("el", 1000288).is_none());
        assert_eq!(t.npc_name("el", 30080).unwrap()[1], "Τηλεμεταφορέας");
        assert!(t.has_npc_name(20120));
        assert_eq!(
            t.send_message(Some("el"), "You have learned 5 new skills."),
            "Έμαθες 5 νέες ικανότητες."
        );
        assert_eq!(
            t.send_message(Some("el"), "Entering world in Silence mode."),
            "Είσοδος στον κόσμο σε Σιωπηλή κατάσταση."
        );
        assert_eq!(
            t.send_message(None, "Entering world in Silence mode."),
            "Entering world in Silence mode."
        );
        // `ItemNameLocalisation.xml` is not the shipped file's name.
        assert!(t.item_names("el").is_none());
        // Off, nothing loads.
        let off = Localisations::load(&root(), &MultilingualConfig::default(), "en");
        assert!(off.system_message("el", 34).is_none());
    }

    #[test]
    fn system_message_is_rewritten_as_s1_text() {
        let t = Localisations::load(&root(), &enabled(), "en");
        let welcome = sp::system_message_with(34, &[]);
        let out = t.localise_packet("el", &welcome).expect("localised");
        let mut r = PacketReader::new(&out[1..]);
        assert_eq!(r.read_i16(), Some(S1_2));
        assert_eq!(r.read_u8(), Some(1));
        assert_eq!(r.read_u8(), Some(TYPE_TEXT));
        assert_eq!(
            r.read_string().as_deref(),
            Some("Καλωσόρισες στον κόσμο του Lineage II.")
        );
        // No localisation, or another message: as built.
        assert!(t.localise_packet("ru", &welcome).is_none());
        assert!(
            t.localise_packet("el", &sp::system_message_with(35, &[SmParam::Int(1)]))
                .is_none()
        );
    }

    #[test]
    fn npc_string_lists_pass_as_one_argument() {
        let mut t = Localisations::default();
        t.npc_strings.insert(
            "el".into(),
            HashMap::from([(1000288, Builder::parse("$s1! ... $s2").unwrap())]),
        );
        let say = sp::npc_say_param(5, 20120, 1000288, "Bob");
        let out = t.localise_packet("el", &say).expect("localised");
        let mut r = PacketReader::new(&out[1..]);
        assert_eq!(
            r.read_i32_array::<4>(),
            Some([5, 22, 20120 + 1_000_000, -1])
        );
        assert_eq!(r.read_string().as_deref(), Some("[Bob]! ... [PARAM-2]"));
        // The literal-text form has no npc string to look up.
        assert!(
            t.localise_packet("el", &sp::npc_say_text(5, 20120, "hi"))
                .is_none()
        );
    }
}
