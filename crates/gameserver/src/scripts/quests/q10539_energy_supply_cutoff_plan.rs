//! Energy Supply Cutoff Plan (10539) — port of
//! `dist/game/data/scripts/quests/Q10539_EnergySupplyCutoffPlan/`: Marka,
//! Schlien and Berimah, the keepers of the giants' energy, for Krenaht, with
//! the party, once, from 100 with the Giant Trackers' trust after "Kamael
//! Disarray". F176 on the start button. F237: the pay was there for the button
//! alone, and every button of its pages named 10537, so the quest could not be
//! taken.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY,
    Cond::{FactionLevel, Finished, MinLevel},
    StartRule, TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::borrowed_pages::own_links;
use crate::scripts::quest_kinds::kills;
use data::enums::Faction;

const KRENAHT: i32 = 34237;
const MARKA: i32 = 23739;
const SCHLIEN: i32 = 23740;
const BERIMAH: i32 = 23741;
const RUNE_STONE: i32 = 39738;
const MIN_LEVEL: i32 = 100;

const KEEPERS: [i32; 3] = [MARKA, SCHLIEN, BERIMAH];

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34237-00.htm"),
    (Finished("Q10537_KamaelDisarray"), "34237-00.htm"),
    (FactionLevel(Faction::GiantTrackers, 4), "34237-00.htm"),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "34237-01.htm"),
    (ANY, At(1), "34237-05.html"),
    (ANY, Started, "34237-06.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

/// The quest its pages name, and the one they should.
const LINKS: [&str; 2] = ["Q10537_KamaelDisarray", "Q10539_EnergySupplyCutoffPlan"];

pub struct Q10539EnergySupplyCutoffPlan;

impl QuestScript for Q10539EnergySupplyCutoffPlan {
    fn id(&self) -> i32 {
        10539
    }

    fn name(&self) -> &'static str {
        "Q10539_EnergySupplyCutoffPlan"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10539_EnergySupplyCutoffPlan"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KRENAHT]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KRENAHT]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[MARKA, SCHLIEN, BERIMAH]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34237-02.htm" | "34237-03.htm" => {}
            "34237-04.htm" => {
                ctx.accept_quest()?;
            }
            "34237-07.html" if ctx.is_cond(2) => {
                ctx.give_items(RUNE_STONE, 1);
                ctx.add_exp_and_sp(11_073_888_000, 26_577_180);
                ctx.exit_quest(false, true);
                return Some("34237-08.html".to_string());
            }
            _ => return None,
        }
        own_links(ctx, Some(event.to_string()), LINKS)
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let answer = ctx.talk(TALK);
        own_links(ctx, answer, LINKS)
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, false) {
            if !ctx.check_if_in_range(player, range, false) {
                continue;
            }
            ctx.retarget(player);
            if !ctx.is_cond(1) {
                continue;
            }
            let key = ctx.npc_id.to_string();
            ctx.set_var(&key, "1");
            ctx.send_npc_log_list();
            if KEEPERS.iter().all(|id| ctx.get_int(&id.to_string()) > 0) {
                ctx.set_cond(2, true);
            }
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log_each(ctx, 1, &KEEPERS)
    }
}
