//! Infernal Flames Burning in Crystal Prison (180) — port of
//! `dist/game/data/scripts/quests/Q00180_InfernalFlamesBurningInCrystalPrison/`:
//! Baylor's death for Fioren of Parnassus, once, from 97. F176 on the start
//! button. F236: a Baylor killed after the quest was done gave another mark
//! and set it going again, and each of the two gave one.

use crate::game_loop::quests::tables::{
    Button,
    Cond::MinLevel,
    Press::{Accept, Show},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::ai::bosses::baylor::baylor_warzone::BAYLOR;
use network::server_packets::quest_sounds;

const FIOREN: i32 = 33044;
const BELETH_MARK: i32 = 17591;
const ENCHANT_ARMOR_R: i32 = 22428;
const MIN_LEVEL: i32 = 97;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "33044-02.html")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33044-04.htm", Show),
    ("33044-05.htm", Show),
    ("33044-06.html", Accept),
];

pub struct Q00180InfernalFlamesBurningInCrystalPrison;

impl QuestScript for Q00180InfernalFlamesBurningInCrystalPrison {
    fn id(&self) -> i32 {
        180
    }
    fn name(&self) -> &'static str {
        "Q00180_InfernalFlamesBurningInCrystalPrison"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00180_InfernalFlamesBurningInCrystalPrison"
    }
    fn start_npcs(&self) -> &[i32] {
        &[FIOREN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[FIOREN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[BAYLOR]
    }
    fn quest_items(&self) -> &[i32] {
        &[BELETH_MARK]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_completed() {
            "33044-03.html"
        } else if ctx.is_created() {
            "33044-01.htm"
        } else if ctx.is_cond(2) {
            ctx.take_items(BELETH_MARK, -1);
            ctx.give_items(ENCHANT_ARMOR_R, 1);
            ctx.add_exp_and_sp(14_000_000, 6_400_000);
            ctx.exit_quest(false, true);
            "33044-08.html"
        } else {
            "33044-07.html"
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        proof_for_the_party(ctx, BELETH_MARK);
    }
}

/// Fioren's two raid quests (180, 181): every party member near the kill and
/// at cond 1 gets the proof, with the item sound, and moves to cond 2.
pub(crate) fn proof_for_the_party(ctx: &mut QuestCtx, proof: i32) {
    let range = ctx.world.cfg.character.alt_party_range;
    for player in ctx.players_for_each(true, false) {
        if !ctx.check_if_in_range(player, range, false) {
            continue;
        }
        ctx.retarget(player);
        if ctx.is_cond(1) {
            ctx.give_items(proof, 1);
            ctx.play_sound(quest_sounds::ITEMGET);
            ctx.set_cond(2, true);
        }
    }
}
