//! Penny's missions to Kartia's Labyrinth (564, 570) — port of
//! `Q00564_BasicMissionKartiasLabyrinthSolo` and
//! `Q00570_SpecialMissionKartiasLabyrinthParty` in
//! `dist/game/data/scripts/quests/`: any of the Kartia Researcher's dailies
//! ([`super::kartia_incarnations`]), alone or with a party, and pay for each.
//!
//! F176 on the start buttons. F214: yesterday's dailies counted for today;
//! the reward was paid without the Researcher, and the buttons of the talk
//! set the quest back at any step; Penny's reminder after the start was the
//! reward's page; and the first click on the next day said "no quest".

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::scripts::kartia_incarnations as incarnations;

const PENNY: i32 = 34413;
const KARTIA_RESEARCHER: i32 = 33647;
const SCROLL_OF_ESCAPE_KARTIAS_LABYRINTH: i32 = 39497;

pub struct KartiaMission {
    id: i32,
    name: &'static str,
    html_dir: &'static str,
    levels: (i32, i32),
    /// Adventure Guild amity.
    amity: i32,
    /// Zellaka's, Pelline's and Kalios' daily, with the exp and SP for it.
    dailies: [(&'static str, i64, i64); 3],
    /// The exp and SP paid once, with a scroll of escape.
    once: Option<(i64, i64)>,
}

/// Adventure Guild points for each of the dailies.
const POINTS: [i32; 3] = [100, 125, 150];

pub const Q00564: KartiaMission = KartiaMission {
    id: 564,
    name: "Q00564_BasicMissionKartiasLabyrinthSolo",
    html_dir: "quests/Q00564_BasicMissionKartiasLabyrinthSolo",
    levels: (85, 97),
    amity: 0,
    dailies: [
        (incarnations::Q00497.name, 0, 0),
        (incarnations::Q00498.name, 0, 0),
        (incarnations::Q00499.name, 0, 0),
    ],
    once: Some((1_409_345_453, 3_968_411)),
};

pub const Q00570: KartiaMission = KartiaMission {
    id: 570,
    name: "Q00570_SpecialMissionKartiasLabyrinthParty",
    html_dir: "quests/Q00570_SpecialMissionKartiasLabyrinthParty",
    levels: (87, 99),
    amity: 2,
    dailies: [
        (incarnations::Q00494.name, 349_752_660, 349_740),
        (incarnations::Q00495.name, 646_727_130, 646_710),
        (incarnations::Q00496.name, 1_793_099_880, 1_793_070),
    ],
    once: None,
};

impl KartiaMission {
    fn any_done(&self, ctx: &QuestCtx) -> bool {
        self.dailies
            .iter()
            .any(|(quest, ..)| ctx.other_quest_done_today(quest))
    }
}

impl QuestScript for KartiaMission {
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
        &[PENNY, KARTIA_RESEARCHER]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let level = ctx.player_level();
        let page = if level < self.levels.0 || level > self.levels.1 {
            "nolevel.html"
        } else if ctx.faction_level(Faction::AdventureGuild) < self.amity {
            "34413-00.htm"
        } else {
            return None;
        };
        Some(page.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34413-02.htm" | "34413-03.htm" | "34413-05.html" => {}
            "34413-04.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            // The client's help page on instance zones.
            "34413-06.html" => ctx.tutorial_show_id(29),
            "34413-07.html" if ctx.is_cond(1) => ctx.set_cond(2, true),
            "34413-09.html" if ctx.is_cond(4) => {
                if !self.any_done(ctx) {
                    return Some("34413-07.html".to_string());
                }
                for ((quest, exp, sp), points) in self.dailies.into_iter().zip(POINTS) {
                    if ctx.other_quest_done_today(quest) {
                        ctx.add_faction_points(Faction::AdventureGuild, points);
                        if exp > 0 {
                            ctx.add_exp_and_sp(exp, sp);
                        }
                    }
                }
                if let Some((exp, sp)) = self.once {
                    ctx.give_items(SCROLL_OF_ESCAPE_KARTIAS_LABYRINTH, 1);
                    ctx.add_exp_and_sp(exp, sp);
                }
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
        let page = match (ctx.npc_id, ctx.cond()) {
            (PENNY, _) if ctx.is_created() => "34413-01.htm",
            _ if !ctx.is_started() => return Some(ctx.no_quest_html()),
            (PENNY, 1) => "34413-04.html",
            (PENNY, 2) => "34413-07.html",
            (PENNY, _) => "34413-08.html",
            (_, 2) if self.any_done(ctx) => {
                ctx.set_cond(4, true);
                "33647-02.html"
            }
            (_, 2) => "33647-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
