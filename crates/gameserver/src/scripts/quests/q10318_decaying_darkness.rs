//! Decaying Darkness (10318) — port of
//! `dist/game/data/scripts/quests/Q10318_DecayingDarkness/`: Lydia wants
//! eight Curse Residues. One of the Orbis Temple's own, struck, now and then
//! gives way to its cursed self, which leaves them. F217.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10317_orbis_witch::QUEST_NAME as ORBIS_WITCH;

pub const QUEST_NAME: &str = "Q10318_DecayingDarkness";

const LYDIA: i32 = 32892;
/// Victim, Guard, Thrower, Curator, Ancient Hero and Chief Curator; their
/// cursed selves follow in the same order from 18978.
const ORBIS: [i32; 6] = [22911, 22915, 22917, 22921, 22924, 22927];
const CURSED: [i32; 6] = [18978, 18979, 18980, 18981, 18982, 18983];
const CURSE_RESIDUE: i32 = 17733;
const RESIDUES_NEEDED: i64 = 8;
const MIN_LEVEL: i32 = 95;

pub struct Q10318DecayingDarkness;

impl QuestScript for Q10318DecayingDarkness {
    fn id(&self) -> i32 {
        10318
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10318_DecayingDarkness"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LYDIA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LYDIA]
    }
    fn attack_npcs(&self) -> &[i32] {
        &ORBIS
    }
    fn kill_npcs(&self) -> &[i32] {
        &CURSED
    }
    fn quest_items(&self) -> &[i32] {
        &[CURSE_RESIDUE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || !ctx.other_quest_completed(ORBIS_WITCH))
            .then(|| "32892-09.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32892-02.htm" | "32892-03.htm" | "32892-04.htm" => {}
            "32892-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "32892-07.html" if ctx.is_cond(2) => {
                ctx.give_adena(5_427_900, false);
                ctx.add_exp_and_sp(79_260_650, 19_022);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            "32892-01.htm"
        } else if ctx.is_completed() {
            "32892-08.html"
        } else if ctx.is_cond(1) {
            "32892-06.html"
        } else {
            "32892-06a.html"
        };
        Some(page.to_string())
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        if !ctx.is_cond(1) || ctx.roll(100) >= 5 {
            return;
        }
        let Some(kind) = ORBIS.iter().position(|&id| id == ctx.npc_id) else {
            return;
        };
        let Some((x, y, z, _)) = ctx.npc_location(ctx.npc) else {
            return;
        };
        if let Some(cursed) = ctx.add_spawn(CURSED[kind], (x, y, z, 0), false, 60_000, 0) {
            ctx.npc_attack_player_desire(cursed, ctx.player);
        }
        ctx.delete_npc();
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.retarget_random_party_member(1, 3)
            && ctx.give_item_randomly_without_npc(CURSE_RESIDUE, 1, RESIDUES_NEEDED, 0.7, true)
        {
            ctx.set_cond(2, true);
        }
    }
}
