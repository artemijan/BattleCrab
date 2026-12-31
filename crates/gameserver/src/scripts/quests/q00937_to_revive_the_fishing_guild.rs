//! To Revive The Fishing Guild (937) — port of
//! `dist/game/data/scripts/quests/Q00937_ToReviveTheFishingGuild/`: A hundred
//! fish landed for the fishing guild, again and again, from 85. F176 on the
//! start button.

use crate::game_loop::quests::tables::{Cond::MinLevel, StartRule};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quest_kinds::talk;
use data::enums::Faction;
use network::server_packets::quest_sounds;

const OFULLE: i32 = 31572;
const LINNAEUS: i32 = 31577;
const PERELIN: i32 = 31563;
const BLEAKER: i32 = 31567;
const CYANO: i32 = 31569;
const PAMFUS: i32 = 31568;
const LANOSCO: i32 = 31570;
const HUFS: i32 = 31571;
const MONAKAN: i32 = 31573;
const BERIX: i32 = 31576;
const LITULON: i32 = 31575;
const WILLIE: i32 = 31574;
const HILGENDORF: i32 = 31578;
const PLATIS: i32 = 31696;
const KLAUS: i32 = 31579;
const BATIDAE: i32 = 31989;
const EINDARKNER: i32 = 31697;
const GALBA: i32 = 32007;
const SANTIAGO: i32 = 34138;
/// The fishing guild's members, who give out both guild dailies (937, 938).
pub(in crate::scripts) const FISHERMEN: [i32; 19] = [
    OFULLE, LINNAEUS, PERELIN, BLEAKER, CYANO, PAMFUS, LANOSCO, HUFS, MONAKAN, BERIX, LITULON,
    WILLIE, HILGENDORF, PLATIS, KLAUS, BATIDAE, EINDARKNER, GALBA, SANTIAGO,
];
const BASIC_SUPPLY_BOX: i32 = 47571;
const INTERMEDIATE_SUPPLY_BOX: i32 = 47572;
const MIN_LEVEL: i32 = 85;
const COUNT_VAR: &str = "FishWinCount";
const FISHING: (i32, bool) = (93705, true);

const FISH: i32 = 100;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "noLevel.htm")];

pub struct Q00937ToReviveTheFishingGuild;

impl QuestScript for Q00937ToReviveTheFishingGuild {
    fn id(&self) -> i32 {
        937
    }

    fn name(&self) -> &'static str {
        "Q00937_ToReviveTheFishingGuild"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00937_ToReviveTheFishingGuild"
    }

    fn start_npcs(&self) -> &[i32] {
        &FISHERMEN
    }

    fn talk_npcs(&self) -> &[i32] {
        &FISHERMEN
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "Guild-02.htm" | "Guild-03.htm" => {}
            "Guild-04.htm" => {
                ctx.accept_quest()?;
            }
            "Guild-07.html" if ctx.is_cond(2) => {
                let supply = if ctx.faction_level(Faction::FishingGuild) <= 2 {
                    BASIC_SUPPLY_BOX
                } else {
                    INTERMEDIATE_SUPPLY_BOX
                };
                ctx.give_items(supply, 1);
                ctx.add_faction_points(Faction::FishingGuild, 100);
                ctx.exit_quest(true, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        talk::by_cond_else_no_quest(ctx, "Guild-01.htm", "Guild-05.html", "Guild-06.html")
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log_begun(ctx, 1, FISHING, COUNT_VAR)
    }

    fn on_fishing(&self, ctx: &mut QuestCtx, win: bool) {
        if !win || !ctx.has_qs() || !ctx.is_cond(1) {
            return;
        }
        let landed = ctx.get_int(COUNT_VAR) + 1;
        ctx.set_var(COUNT_VAR, landed.to_string());
        if landed >= FISH {
            ctx.set_cond(2, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
        ctx.send_npc_log_list();
    }

    fn handles_global_events(&self) -> bool {
        true
    }
}
