//! Energy Of Sadness And Anger (10832) — port of
//! `dist/game/data/scripts/quests/Q10832_EnergyOfSadnessAndAnger/`: the energy
//! of sadness and of anger, from the two harpes whom the falling spirits of
//! the garden may call, for Belas, once, from 102 after "Unbelievable Sight".
//! F176 on the start button. F237: the last button paid at any step.

use crate::game_loop::quests::tables::{
    Button,
    Cond::{Finished, MinLevel},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, Give},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::talk;
use crate::scripts::quests::q00743_at_the_altar_of_oblivion::{
    HARPE, HARPE1, KERBEROS_FORT, KERBEROS_FORT_N, KERBEROS_LAGER, KERBEROS_LAGER_N, KERBEROS_NERO,
    KERBEROS_NERO_N, MONSTERS,
};
use network::server_packets::quest_sounds;

const BELAS: i32 = 34056;
const SAD_ENERGY: i32 = 45837;
const ANGRY_ENERGY: i32 = 45838;
const SOE: i32 = 46158;
const MIN_LEVEL: i32 = 102;

const CERBERUSES: [i32; 6] = [
    KERBEROS_LAGER,
    KERBEROS_LAGER_N,
    KERBEROS_FORT,
    KERBEROS_FORT_N,
    KERBEROS_NERO,
    KERBEROS_NERO_N,
];

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34056-00.htm"),
    (Finished("Q10831_UnbelievableSight"), "34056-00.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("34056-02.htm", Show),
    ("34056-03.htm", Show),
    ("34056-04.htm", Accept),
    (
        "34056-07.html",
        Do(
            2,
            &[Give(SOE, 5), ExpSp(22_221_427_950, 22_221_360), Finish],
        ),
    ),
];

pub struct Q10832EnergyOfSadnessAndAnger;

impl QuestScript for Q10832EnergyOfSadnessAndAnger {
    fn id(&self) -> i32 {
        10832
    }

    fn name(&self) -> &'static str {
        "Q10832_EnergyOfSadnessAndAnger"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10832_EnergyOfSadnessAndAnger"
    }

    fn start_npcs(&self) -> &[i32] {
        &[BELAS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[BELAS]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[SAD_ENERGY, ANGRY_ENERGY]
    }

    fn item_add_items(&self) -> &[i32] {
        &[ANGRY_ENERGY, SAD_ENERGY]
    }

    /// Java's `ON_PLAYER_ITEM_ADD` on the two energies, for one got any
    /// other way than the kill below (which moves the step itself).
    fn on_item_add(&self, ctx: &mut QuestCtx, _item_id: i32) {
        if ctx.has_qs()
            && ctx.is_cond(1)
            && ctx.quest_items_count(ANGRY_ENERGY) > 0
            && ctx.quest_items_count(SAD_ENERGY) > 0
        {
            ctx.set_cond(2, true);
        }
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        talk::by_cond_else_no_quest(ctx, "34056-01.htm", "34056-05.html", "34056-06.html")
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if !ctx.is_cond(1) {
            return;
        }
        let energy = match ctx.npc_id {
            HARPE => ANGRY_ENERGY,
            HARPE1 => SAD_ENERGY,
            _ => {
                if ctx.roll(100) >= 2 {
                    return;
                }
                let called = if CERBERUSES.contains(&ctx.npc_id) {
                    HARPE
                } else {
                    HARPE1
                };
                let Some((x, y, z, _)) = ctx.npc_location(ctx.npc) else {
                    return;
                };
                if let Some(mob) = ctx.add_spawn(called, (x, y, z, 0), true, 120_000, 0) {
                    let player = ctx.player;
                    ctx.npc_attack_player_desire(mob, player);
                }
                return;
            }
        };
        if ctx.roll(100) < 50 && !(ctx.quest_items_count(energy) > 0) {
            ctx.give_items(energy, 1);
            if (ctx.quest_items_count(ANGRY_ENERGY) > 0) && (ctx.quest_items_count(SAD_ENERGY) > 0)
            {
                ctx.set_cond(2, true);
            } else {
                ctx.play_sound(quest_sounds::ITEMGET);
            }
        }
    }
}
