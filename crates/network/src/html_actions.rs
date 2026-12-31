//! Security: a `bypass` or `link` request is accepted only if a page sent to
//! the player offered it.

use crate::server_packets::opcodes;

/// An action recorded up to a `$` accepts any command that starts with what
/// precedes it.
pub const VAR_PARAM_START_CHAR: char = '$';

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

#[derive(Debug, Default)]
pub struct HtmlActionCache {
    actions: [Vec<String>; SCOPES],
    origins: [i32; SCOPES],
    last_origin: i32,
}

impl HtmlActionCache {
    pub fn add(&mut self, scope: HtmlActionScope, action: String) {
        self.actions[scope.index()].push(action);
    }

    pub fn clear(&mut self, scope: HtmlActionScope) {
        self.actions[scope.index()].clear();
    }

    #[must_use]
    pub fn last_origin(&self) -> i32 {
        self.last_origin
    }

    /// Returns the origin object id of the first scope that offered `action` (0
    /// = no NPC), or -1. A match also becomes the last origin.
    pub fn validate(&mut self, action: &str) -> i32 {
        for i in 0..SCOPES {
            if offers(&self.actions[i], action) {
                self.last_origin = self.origins[i];
                return self.last_origin;
            }
        }
        -1
    }

    /// Unlike `validate`, leaves the last origin as it is.
    #[must_use]
    pub fn offered_in(&self, scope: HtmlActionScope, action: &str) -> bool {
        offers(&self.actions[scope.index()], action)
    }

    /// Adds to what the scope already holds; callers clear it first.
    pub fn build(&mut self, scope: HtmlActionScope, npc_obj_id: i32, html: &str) {
        self.origins[scope.index()] = npc_obj_id.max(0);
        self.build_bypass_cache(scope, html);
        self.build_link_cache(scope, html);
    }

    fn build_bypass_cache(&mut self, scope: HtmlActionScope, html: &str) {
        // ASCII lowering keeps the byte offsets of `html`.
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
            if is_bare_variable(bypass) {
                tracing::warn!("Html bypass is nothing but an edit-box value, not offered.");
            } else {
                self.add(scope, bypass.to_string());
            }
            start = lower[end..].find("=\"bypass ").map(|n| end + n);
        }
    }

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
            start = lower[end..].find("=\"link ").map(|n| end + n);
        }
    }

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

fn offers(recorded: &[String], action: &str) -> bool {
    recorded
        .iter()
        .any(|cached| match cached.strip_suffix(VAR_PARAM_START_CHAR) {
            Some(prefix) => !is_bare_variable(cached) && action.starts_with(prefix.trim()),
            None => cached == action,
        })
}

/// Security: not recorded and matches nothing, since every command starts with
/// the empty string and one such button would allow them all.
fn is_bare_variable(action: &str) -> bool {
    action
        .strip_suffix(VAR_PARAM_START_CHAR)
        .is_some_and(|prefix| prefix.trim().is_empty())
}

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

#[cfg(test)]
mod tests {
    use super::*;

    fn page(html: &str) -> HtmlActionCache {
        let mut c = HtmlActionCache::default();
        c.build(HtmlActionScope::NpcHtml, 5, html);
        c
    }

    #[test]
    fn a_bare_variable_offers_nothing() {
        for html in [
            "<a action=\"bypass $x\">",
            "<a action=\"bypass -h $x\">",
            "<a action=\"bypass -h  $\">",
        ] {
            let mut c = page(html);
            assert_eq!(c.validate("Script Any event"), -1, "{html}");
            assert_eq!(c.validate("$"), -1, "{html}");
        }
        let mut c = HtmlActionCache::default();
        c.add(HtmlActionScope::NpcHtml, " $".to_string());
        assert_eq!(c.validate("Script Any event"), -1);
    }

    #[test]
    fn an_edit_box_button_takes_its_value() {
        let mut c = page(
            "<edit var=\"data1\"><button action=\"bypass -h Script CastleChamberlain deposit $data1\">\
             <button action=\"bypass -h report_ $answer\">",
        );
        assert_eq!(c.validate("Script CastleChamberlain deposit 100"), 5);
        assert_eq!(c.validate("report_ 42"), 5);
        assert_eq!(c.validate("Script CastleChamberlain withdraw 100"), -1);
    }

    #[test]
    fn offered_in_reads_one_scope() {
        let mut c = page("<a action=\"bypass a\">");
        c.build(HtmlActionScope::TutorialHtml, 0, "<a action=\"bypass t\">");
        assert!(c.offered_in(HtmlActionScope::TutorialHtml, "t"));
        assert!(!c.offered_in(HtmlActionScope::TutorialHtml, "a"));
        assert!(c.offered_in(HtmlActionScope::NpcHtml, "a"));
    }
}
