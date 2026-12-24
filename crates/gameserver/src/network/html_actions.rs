//! The per-player html action registry: Java `Player.addHtmlAction` /
//! `validateHtmlAction` / `clearHtmlActions` / `setHtmlActionOriginObjectId`,
//! fed by `AbstractHtmlPacket.runImpl` and `HtmlUtil.buildHtmlActionCache`.
//!
//! Every html page sent to a player records the `bypass` and `link` actions
//! it offers, per [`HtmlActionScope`], together with the object id the page
//! came from (0 = no NPC). `RequestBypassToServer` and `RequestLinkHtml`
//! accept only an action the player was offered; the origin they get back is
//! the NPC the range check and the bypass handler use.
//!
//! Java runs `runImpl` when the packet is sent; the port does the same in
//! `helpers::send_to_client`, which reads the scope, origin and html back out
//! of the outgoing `NpcHtmlMessage` / `TutorialShowHtml` /
//! `ExNpcQuestHtmlMessage` (see [`HtmlActionCache::on_send`]). The community
//! board records through `HtmlUtil.sendCBHtml`'s own call
//! ([`HtmlActionCache::build`] with [`HtmlActionScope::CommBoardHtml`]).

use crate::network::server_packets::opcodes;

/// `AbstractHtmlPacket.VAR_PARAM_START_CHAR`: an action recorded up to a `$`
/// accepts any command starting with what precedes it (an edit-box value).
pub const VAR_PARAM_START_CHAR: char = '$';

/// Java `HtmlActionScope`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HtmlActionScope {
    NpcHtml,
    NpcItemHtml,
    NpcQuestHtml,
    TutorialHtml,
    CommBoardHtml,
}

const SCOPES: usize = 5;

impl HtmlActionScope {
    fn index(self) -> usize {
        self as usize
    }
}

/// Java `Player._htmlActionCaches` + `_htmlActionOriginObjectIds` +
/// `_lastHtmlActionOriginObjId`.
#[derive(Debug, Default)]
pub struct HtmlActionCache {
    actions: [Vec<String>; SCOPES],
    origins: [i32; SCOPES],
    last_origin: i32,
}

impl HtmlActionCache {
    /// `Player.addHtmlAction`.
    pub fn add(&mut self, scope: HtmlActionScope, action: String) {
        self.actions[scope.index()].push(action);
    }

    /// `Player.clearHtmlActions`.
    pub fn clear(&mut self, scope: HtmlActionScope) {
        self.actions[scope.index()].clear();
    }

    /// `Player.getLastHtmlActionOriginId`.
    pub fn last_origin(&self) -> i32 {
        self.last_origin
    }

    /// `Player.validateHtmlAction(String)`: the origin object id of the first
    /// scope (in enum order) that offered `action` (0 = bound to no NPC), or
    /// -1 when none did. A match also becomes the last origin.
    pub fn validate(&mut self, action: &str) -> i32 {
        for i in 0..SCOPES {
            let offered = self.actions[i].iter().any(|cached| {
                match cached.strip_suffix(VAR_PARAM_START_CHAR) {
                    Some(prefix) => action.starts_with(prefix.trim()),
                    None => cached == action,
                }
            });
            if offered {
                self.last_origin = self.origins[i];
                return self.last_origin;
            }
        }
        -1
    }

    /// `HtmlUtil.buildHtmlActionCache`: set the scope's origin and record the
    /// page's bypass and link actions (added to what the scope holds; the
    /// callers clear first).
    pub fn build(&mut self, scope: HtmlActionScope, npc_obj_id: i32, html: &str) {
        self.origins[scope.index()] = npc_obj_id.max(0);
        self.build_bypass_cache(scope, html);
        self.build_link_cache(scope, html);
    }

    /// `HtmlUtil.buildHtmlBypassCache`: every `="bypass …"` attribute, the
    /// command after a `-h ` inside it, cut after its first `$`.
    fn build_bypass_cache(&mut self, scope: HtmlActionScope, html: &str) {
        // `toLowerCase(Locale.ENGLISH)`; ASCII lowering keeps the byte
        // offsets of `html`, and every pattern searched is ASCII.
        let lower = html.to_ascii_lowercase();
        let mut start = lower.find("=\"bypass ");
        while let Some(s) = start {
            let start_end = s + 9;
            let Some(end) = lower[start_end..].find('"').map(|e| start_end + e) else {
                break;
            };
            let h_param = lower[start_end..].find("-h ").map(|p| start_end + p);
            let mut bypass = match h_param {
                Some(p) if p < end => html[p + 3..end].trim(),
                _ => html[start_end..end].trim(),
            };
            if let Some(first) = bypass.find(VAR_PARAM_START_CHAR) {
                bypass = &bypass[..=first];
            }
            self.add(scope, bypass.to_string());
            start = lower[end..].find("=\"bypass ").map(|n| end + n);
        }
    }

    /// `HtmlUtil.buildHtmlLinkCache`: every `="link …"` attribute, kept as
    /// `link <path>`; an empty path or one with `..` is skipped with a
    /// warning.
    fn build_link_cache(&mut self, scope: HtmlActionScope, html: &str) {
        let lower = html.to_ascii_lowercase();
        let mut start = lower.find("=\"link ");
        while let Some(s) = start {
            let start_end = s + 7;
            let Some(end) = lower[start_end..].find('"').map(|e| start_end + e) else {
                break;
            };
            let link = html[start_end..end].trim();
            if link.is_empty() {
                tracing::warn!("Html link path is empty!");
            } else if link.contains("..") {
                tracing::warn!("Html link path is invalid: {link}");
            } else {
                self.add(scope, format!("link {link}"));
            }
            // J, fixed: Java `continue`s on the two warnings without moving
            // `linkStart`, which spins forever on the same anchor; the port
            // goes on to the next one.
            start = lower[end..].find("=\"link ").map(|n| end + n);
        }
    }

    /// `AbstractHtmlPacket.runImpl` for an outgoing packet: an html packet
    /// clears its scope and, unless `validate` is off (Java's
    /// `disableValidation()`), records the page. Any other packet is left
    /// alone.
    pub fn on_send(&mut self, packet: &[u8], validate: bool) {
        let Some((scope, npc_obj_id, html)) = read_html_packet(packet) else {
            return;
        };
        self.clear(scope);
        if validate {
            self.build(scope, npc_obj_id, &html);
        }
    }
}

/// The scope, origin object id and html of an `AbstractHtmlPacket` as the
/// port writes it, or `None` for any other packet. Only the first byte (two
/// for an `Ex` packet) is read for the rest.
fn read_html_packet(packet: &[u8]) -> Option<(HtmlActionScope, i32, String)> {
    let mut r = commons::network::PacketReader::new(packet);
    match r.read_u8()? {
        // `NpcHtmlMessage`: d npcObjId, S html, d itemId — the item id picks
        // NPC_ITEM_HTML.
        opcodes::NPC_HTML_MESSAGE => {
            let npc = r.read_i32()?;
            let html = r.read_string()?;
            let item_id = r.read_i32()?;
            let scope = if item_id == 0 {
                HtmlActionScope::NpcHtml
            } else {
                HtmlActionScope::NpcItemHtml
            };
            Some((scope, npc, html))
        }
        // `TutorialShowHtml(html)`: d type, S html; npcObjId 0.
        opcodes::TUTORIAL_SHOW_HTML => {
            r.read_i32()?;
            Some((HtmlActionScope::TutorialHtml, 0, r.read_string()?))
        }
        opcodes::EX if r.read_i16()? == opcodes::EX_NPC_QUEST_HTML_MESSAGE => {
            let npc = r.read_i32()?;
            Some((HtmlActionScope::NpcQuestHtml, npc, r.read_string()?))
        }
        _ => None,
    }
}
