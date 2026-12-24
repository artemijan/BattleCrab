//! Penny's missions with a guide on the way (562, 565, 566) — port of
//! `Q00562_BasicMissionAltarOfEvil`, `Q00565_BasicMissionFairySettlementWest`
//! and `Q00566_BasicMissionFairySettlementEast` in
//! `dist/game/data/scripts/quests/`, the same script three times: the way by
//! Elisa, another gatekeeper and the Dark Elf Village's teleport device, or
//! straight there, and the host's two dailies.
//!
//! F176 on the start buttons. F212 (562) and F213 (565, 566): yesterday's
//! dailies counted for today; the host's page gave a scroll of escape with
//! every click, and using it took the player's own as well; the teleport
//! device and the host set the quest back at any step, as did the buttons of
//! the way; and Penny's reminders at conds 2 to 4 were a missing page and the
//! reward's. The fairies' pages describe the way to the Altar of Evil (they
//! are 562's), so the host takes a player who has skipped the rest of it.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::scripts::{fairy_settlement_dailies, swampland_dailies};

pub const ALTAR_OF_EVIL: &str = "Q00562_BasicMissionAltarOfEvil";
const PENNY: i32 = 34413;
const ELISA: i32 = 30848;
const DE_VILLAGE_TELEPORT_DEVICE: i32 = 30134;
const SCROLL_OF_ESCAPE_TOWN_OF_ADEN: i32 = 48413;
const TOWN_OF_ADEN: (i32, i32, i32) = (146632, 26760, -2213);
/// The host has given the scroll home.
const SCROLL_GIVEN: &str = "scroll";

pub struct GuidedMission {
    id: i32,
    name: &'static str,
    html_dir: &'static str,
    levels: (i32, i32),
    /// Adventure Guild amity.
    amity: i32,
    /// Penny, the host, Elisa, the second gatekeeper, the teleport device.
    npcs: [i32; 5],
    dailies: [&'static str; 2],
    /// The scroll of escape to the place.
    scroll: i32,
    exp: i64,
    sp: i64,
    points: i32,
}

pub const Q00562: GuidedMission = GuidedMission {
    id: 562,
    name: ALTAR_OF_EVIL,
    html_dir: "quests/Q00562_BasicMissionAltarOfEvil",
    levels: (85, 88),
    amity: 0,
    // Lapathia; Bella.
    npcs: [PENNY, 34414, ELISA, 30256, DE_VILLAGE_TELEPORT_DEVICE],
    dailies: [
        swampland_dailies::Q00581.name,
        swampland_dailies::Q00582.name,
    ],
    scroll: 39494,
    exp: 231_860_550,
    sp: 231_840,
    points: 200,
};

pub const Q00565: GuidedMission = GuidedMission {
    id: 565,
    name: "Q00565_BasicMissionFairySettlementWest",
    html_dir: "quests/Q00565_BasicMissionFairySettlementWest",
    levels: (88, 92),
    amity: 3,
    // The Fairy Citizen; Rada.
    npcs: [PENNY, 32921, ELISA, 33100, DE_VILLAGE_TELEPORT_DEVICE],
    dailies: [
        fairy_settlement_dailies::Q00585.name,
        fairy_settlement_dailies::TO_CALM_THE_FLOOD,
    ],
    scroll: 39498,
    exp: 527_029_380,
    sp: 527_010,
    points: 240,
};

pub const Q00566: GuidedMission = GuidedMission {
    id: 566,
    name: "Q00566_BasicMissionFairySettlementEast",
    html_dir: "quests/Q00566_BasicMissionFairySettlementEast",
    levels: (90, 94),
    amity: 4,
    // Nerupa; Rada.
    npcs: [PENNY, 30370, ELISA, 33100, DE_VILLAGE_TELEPORT_DEVICE],
    dailies: [
        fairy_settlement_dailies::Q00586.name,
        fairy_settlement_dailies::Q00774.name,
    ],
    scroll: 39498,
    exp: 793_414_440,
    sp: 793_410,
    points: 250,
};

impl GuidedMission {
    /// The host has been seen and both dailies are done.
    fn is_done(&self, ctx: &QuestCtx) -> bool {
        ctx.cond() >= 7
            || ctx.is_cond(6) && self.dailies.iter().all(|q| ctx.other_quest_done_today(q))
    }
}

impl QuestScript for GuidedMission {
    fn id(&self) -> i32 {
        self.id
    }
    fn name(&self) -> &'static str {
        self.name
    }
    fn html_dir(&self) -> &'static str {
        self.html_dir
    }
    fn start_npcs(&self) -> &[i32] {
        &[PENNY]
    }
    fn talk_npcs(&self) -> &[i32] {
        &self.npcs
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let level = ctx.player_level();
        let page = if level < self.levels.0 || level > self.levels.1 {
            "nolevel.html"
        } else if ctx.faction_level(Faction::AdventureGuild) < self.amity {
            "34413-11.html"
        } else {
            return None;
        };
        Some(page.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let [_, host, _, guide, _] = self.npcs;
        match event {
            _ if event == format!("{guide}-02.html") || event == format!("{host}-03.html") => {}
            _ if event == format!("{guide}-03.html") && ctx.is_cond(3) => ctx.set_cond(4, true),
            _ if event == format!("{host}-04.html") && ctx.is_cond(7) => {
                if ctx.get_int(SCROLL_GIVEN) == 0 {
                    ctx.set_var(SCROLL_GIVEN, "1");
                    ctx.give_items(SCROLL_OF_ESCAPE_TOWN_OF_ADEN, 1);
                }
            }
            "34413-02.htm" | "34413-03.htm" => {}
            "34413-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34413-05.html" if ctx.is_cond(1) => ctx.set_cond(5, true),
            "34413-09.html" if ctx.is_cond(1) => ctx.set_cond(2, true),
            "30848-02.html" if ctx.is_cond(2) => ctx.set_cond(3, true),
            "usescroll" if ctx.is_cond(7) => {
                ctx.set_cond(8, true);
                if ctx.take_items(SCROLL_OF_ESCAPE_TOWN_OF_ADEN, 1) {
                    let (x, y, z) = TOWN_OF_ADEN;
                    ctx.teleport_to(x, y, z);
                }
                return None;
            }
            "keepscroll" if ctx.is_cond(7) => {
                ctx.set_cond(8, true);
                return None;
            }
            "34413-07.html" if !self.is_done(ctx) => {
                // Java's answer to a click before the host is done.
                return ctx.is_started().then(|| "34413-08.html".to_string());
            }
            "34413-07.html" => {
                ctx.give_items(self.scroll, 1);
                ctx.add_exp_and_sp(self.exp, self.sp);
                ctx.add_faction_points(Faction::AdventureGuild, self.points);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() && ctx.npc_id == PENNY {
            if !ctx.is_now_available() {
                return Some(ctx.already_completed_daily_html());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let [_, host, _, guide, _] = self.npcs;
        let page = match (ctx.npc_id, ctx.cond()) {
            (PENNY, _) if ctx.is_created() => "34413-01.htm",
            _ if !ctx.is_started() => return Some(ctx.no_quest_html()),
            (PENNY, 1) => "34413-04.htm",
            (PENNY, 2..=4) => "34413-10.html",
            (PENNY, _) if self.is_done(ctx) => "34413-06.html",
            (PENNY, _) => "34413-08.html",
            (ELISA, 2) => "30848-01.html",
            (DE_VILLAGE_TELEPORT_DEVICE, 4) => {
                ctx.set_cond(5, true);
                "30134-01.html"
            }
            (npc, 3) if npc == guide => return Some(format!("{guide}-01.html")),
            (npc, 2..=5) if npc == host => {
                ctx.set_cond(6, true);
                return Some(format!("{host}-01.html"));
            }
            (npc, 6) if npc == host && !self.is_done(ctx) => {
                return Some(format!("{host}-01.html"));
            }
            (npc, 6 | 7) if npc == host => {
                if ctx.is_cond(6) {
                    ctx.set_cond(7, true);
                }
                return Some(format!("{host}-02.html"));
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
