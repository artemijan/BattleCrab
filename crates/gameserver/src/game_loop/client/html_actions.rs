//! The html action cache: Java `Player._htmlActionCaches` and
//! `_htmlActionOriginObjectIds`, filled by `HtmlUtil.buildHtmlActionCache`.
//! (`_lastHtmlActionOriginObjId` is read only by `OlympiadManager`'s dualbox
//! page, which comes with the Olympiad UI.)
//!
//! Every html window the server sends records the `bypass` and `link` actions
//! it contains, per [`HtmlActionScope`], together with the object the window
//! came from (its origin, 0 for none). `RequestBypassToServer` and
//! `RequestLinkHtml` accept only a recorded action, and range-check its origin.
//!
//! Java fills the cache in `AbstractHtmlPacket.runImpl`, which runs when the
//! packet is sent. The port does the same: [`on_sent`] runs inside
//! `send_to_client` and reads the html back out of the packet, so every html
//! sender is covered without each call site taking part. The community board
//! is the exception, as in Java: `ShowBoard` is not an html packet, so
//! `HtmlUtil.sendCBHtml` builds the cache itself ([`build_comm_board`]).
//!
//! `disableValidation()` (the clan notice, the hero diary, the GM bypass error
//! page) clears the scope and records nothing: [`send_unvalidated`].
//!
//! Java quirks kept:
//! - Bypasses are found by the lower-case text `="bypass `, and a `-h ` after
//!   it (before the closing quote) starts the action. A `$` cuts the action
//!   after it, and the cut action then matches any bypass that starts with the
//!   part before the `$` (trimmed).
//! - A cached action that is empty makes Java's `charAt(length - 1)` throw, so
//!   the bypass that reaches it is dropped, even if a later action matches.
//!
//! Not kept: `buildHtmlLinkCache` loops forever on an empty link or one with
//! `..` (its `continue` never advances the search). The port skips that link
//! and keeps scanning.

use crate::network::server_packets::opcodes;
use crate::world::World;
use commons::network::PacketReader;
use tracing::warn;

/// Java `HtmlActionScope` (`NPC_HTML`, `NPC_ITEM_HTML`, …), in its
/// declaration order: validation walks the scopes in this order and the first
/// match wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HtmlActionScope {
    Npc,
    NpcItem,
    NpcQuest,
    Tutorial,
    CommBoard,
    Premium,
}

const SCOPES: usize = 6;

/// `AbstractHtmlPacket.VAR_PARAM_START_CHAR`.
const VAR_PARAM_START_CHAR: char = '$';

/// One player's cache.
#[derive(Debug, Default)]
pub(crate) struct HtmlActions {
    caches: [Vec<String>; SCOPES],
    origins: [i32; SCOPES],
}

impl HtmlActions {
    /// `Player.addHtmlAction`.
    pub(crate) fn add(&mut self, scope: HtmlActionScope, action: String) {
        self.caches[scope as usize].push(action);
    }

    /// `Player.clearHtmlActions`.
    pub(crate) fn clear(&mut self, scope: HtmlActionScope) {
        self.caches[scope as usize].clear();
    }

    /// `Player.setHtmlActionOriginObjectId`.
    pub(crate) fn set_origin(&mut self, scope: HtmlActionScope, npc_object_id: i32) {
        self.origins[scope as usize] = npc_object_id;
    }

    /// `Player.validateHtmlAction`: the origin of the first scope that holds
    /// `action` (0 = bound to no object), or -1 when no scope does.
    pub(crate) fn validate(&self, action: &str) -> i32 {
        for i in 0..SCOPES {
            match matches_cache(&self.caches[i], action) {
                Some(true) => return self.origins[i],
                Some(false) => {}
                // Java's `charAt(-1)` throws out of the packet handler.
                None => return -1,
            }
        }
        -1
    }

    /// `HtmlUtil.buildHtmlActionCache`: set the scope's origin and record its
    /// bypasses and links. The caller clears the scope first, as Java's
    /// callers do.
    pub(crate) fn build(&mut self, scope: HtmlActionScope, npc_object_id: i32, html: &str) {
        self.set_origin(scope, npc_object_id);
        for bypass in bypass_actions(html) {
            self.add(scope, bypass);
        }
        for link in link_actions(html) {
            self.add(scope, link);
        }
    }
}

/// `validateHtmlAction(Iterable, String)`. `None` is Java's exception on an
/// empty cached action.
fn matches_cache(cache: &[String], action: &str) -> Option<bool> {
    for cached in cache {
        let last = cached.chars().last()?;
        if last == VAR_PARAM_START_CHAR {
            let stem = java_trim(&cached[..cached.len() - VAR_PARAM_START_CHAR.len_utf8()]);
            if action.starts_with(stem) {
                return Some(true);
            }
        } else if cached == action {
            return Some(true);
        }
    }
    Some(false)
}

/// Java `String.trim`: strips every char up to and including the space.
fn java_trim(s: &str) -> &str {
    s.trim_matches(|c: char| c <= ' ')
}

/// `HtmlUtil.buildHtmlBypassCache`.
fn bypass_actions(html: &str) -> Vec<String> {
    // Java lower-cases with `Locale.ENGLISH`; the searched patterns are ASCII,
    // and an ASCII-only fold keeps the byte offsets of the original.
    let lower = html.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut start = lower.find("=\"bypass ");
    while let Some(s) = start {
        let body = s + 9;
        let Some(end) = lower[body..].find('"').map(|i| i + body) else {
            break;
        };
        let h_param = lower[body..].find("-h ").map(|i| i + body);
        let mut bypass = match h_param {
            Some(h) if h < end => java_trim(&html[h + 3..end]),
            _ => java_trim(&html[body..end]),
        }
        .to_string();
        if let Some(p) = bypass.find(VAR_PARAM_START_CHAR) {
            bypass.truncate(p + VAR_PARAM_START_CHAR.len_utf8());
        }
        out.push(bypass);
        start = lower[end..].find("=\"bypass ").map(|i| i + end);
    }
    out
}

/// `HtmlUtil.buildHtmlLinkCache`. Each link is kept as `link <path>`.
fn link_actions(html: &str) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut start = lower.find("=\"link ");
    while let Some(s) = start {
        let body = s + 7;
        let Some(end) = lower[body..].find('"').map(|i| i + body) else {
            break;
        };
        let link = java_trim(&html[body..end]);
        if link.is_empty() {
            warn!("Html link path is empty!");
        } else if link.contains("..") {
            warn!("Html link path is invalid: {link}");
        } else {
            out.push(format!("link {link}"));
        }
        start = lower[end..].find("=\"link ").map(|i| i + end);
    }
    out
}

/// The cache of an in-game client, if it has one.
pub(crate) fn with_actions<R>(
    world: &World,
    client_id: u32,
    f: impl FnOnce(&mut HtmlActions) -> R,
) -> Option<R> {
    let session = world.clients.get(&client_id)?;
    let lock = session.html_actions()?;
    let mut actions = lock.lock().unwrap_or_else(|e| e.into_inner());
    Some(f(&mut actions))
}

/// `Player.validateHtmlAction` for `client_id`: the origin, 0, or -1.
pub(crate) fn validate(world: &World, client_id: u32, action: &str) -> i32 {
    with_actions(world, client_id, |a| a.validate(action)).unwrap_or(-1)
}

/// The html packets `AbstractHtmlPacket` covers, read back: scope, origin and
/// html. `None` for any other packet.
fn html_packet(packet: &[u8]) -> Option<(HtmlActionScope, i32, String)> {
    let (&opcode, body) = packet.split_first()?;
    let mut r = PacketReader::new(body);
    match opcode {
        // `NpcHtmlMessage`: the item id picks the scope.
        opcodes::NPC_HTML_MESSAGE => {
            let npc = r.read_i32()?;
            let html = r.read_string()?;
            let item_id = r.read_i32()?;
            let scope = if item_id == 0 {
                HtmlActionScope::Npc
            } else {
                HtmlActionScope::NpcItem
            };
            Some((scope, npc, html))
        }
        // `TutorialShowHtml`: built without an npc.
        opcodes::TUTORIAL_SHOW_HTML => {
            r.read_i32()?;
            Some((HtmlActionScope::Tutorial, 0, r.read_string()?))
        }
        opcodes::EX => match r.read_i16()? {
            opcodes::EX_NPC_QUEST_HTML_MESSAGE => {
                let npc = r.read_i32()?;
                Some((HtmlActionScope::NpcQuest, npc, r.read_string()?))
            }
            opcodes::EX_PREMIUM_MANAGER_SHOW_HTML => {
                let npc = r.read_i32()?;
                Some((HtmlActionScope::Premium, npc, r.read_string()?))
            }
            _ => None,
        },
        _ => None,
    }
}

/// `AbstractHtmlPacket.runImpl`, run as the packet goes out: clear the
/// packet's scope and record its actions.
pub(crate) fn on_sent(world: &World, client_id: u32, packet: &[u8]) {
    if !is_html_opcode(packet) {
        return;
    }
    let Some((scope, npc, html)) = html_packet(packet) else {
        return;
    };
    with_actions(world, client_id, |a| {
        a.clear(scope);
        a.build(scope, npc.max(0), &html);
    });
}

/// A cheap opcode check, so ordinary packets skip the decode.
fn is_html_opcode(packet: &[u8]) -> bool {
    match packet.first() {
        Some(&opcodes::NPC_HTML_MESSAGE) | Some(&opcodes::TUTORIAL_SHOW_HTML) => true,
        Some(&opcodes::EX) if packet.len() >= 3 => {
            let sub = i16::from_le_bytes([packet[1], packet[2]]);
            sub == opcodes::EX_NPC_QUEST_HTML_MESSAGE
                || sub == opcodes::EX_PREMIUM_MANAGER_SHOW_HTML
        }
        _ => false,
    }
}

/// Send an html packet after `disableValidation()`: the scope is cleared and
/// none of its actions are recorded.
pub(crate) fn send_unvalidated(world: &World, client_id: u32, packet: Vec<u8>) {
    let scope = html_packet(&packet).map(|(scope, ..)| scope);
    crate::game_loop::helpers::send_to_client(world, client_id, packet);
    if let Some(scope) = scope {
        with_actions(world, client_id, |a| a.clear(scope));
    }
}

/// `HtmlUtil.sendCBHtml`'s cache step: clear the board scope and record the
/// board's actions with no origin.
pub(crate) fn build_comm_board(world: &World, client_id: u32, html: &str) {
    with_actions(world, client_id, |a| {
        a.clear(HtmlActionScope::CommBoard);
        a.build(HtmlActionScope::CommBoard, 0, html);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bypasses_follow_the_h_flag_and_cut_at_the_dollar() {
        let html = r#"<a action="bypass -h npc_5_Chat 1">x</a>
            <button action="bypass npc_5_Buy 2">
            <edit var="n"><a action="bypass -h npc_5_create_clan $n">y</a>
            <a action="link default/x.htm">z</a>"#;
        assert_eq!(
            bypass_actions(html),
            vec!["npc_5_Chat 1", "npc_5_Buy 2", "npc_5_create_clan $"]
        );
        assert_eq!(link_actions(html), vec!["link default/x.htm"]);
    }

    #[test]
    fn validation_matches_exactly_or_by_the_dollar_stem() {
        let mut a = HtmlActions::default();
        a.build(
            HtmlActionScope::Npc,
            77,
            r#"<a action="bypass -h npc_77_Chat 1"><a action="bypass -h create $name">"#,
        );
        assert_eq!(a.validate("npc_77_Chat 1"), 77);
        assert_eq!(a.validate("npc_77_Chat 2"), -1);
        assert_eq!(a.validate("create MyClan"), 77);
    }

    /// An empty cached action ends validation, even when a later one matches.
    #[test]
    fn an_empty_cached_action_drops_the_bypass() {
        let mut a = HtmlActions::default();
        a.add(HtmlActionScope::Npc, String::new());
        a.add(HtmlActionScope::Npc, "ok".into());
        assert_eq!(a.validate("ok"), -1);
    }

    #[test]
    fn bad_links_are_skipped_not_looped_on() {
        let html = r#"<a action="link "><a action="link ../etc"><a action="link a.htm">"#;
        assert_eq!(link_actions(html), vec!["link a.htm"]);
    }
}
