//! Energy Of Sadness And Anger (10832) — port of
//! `dist/game/data/scripts/quests/Q10832_EnergyOfSadnessAndAnger/`: the energy
//! of sadness and of anger, from the two harpes whom the falling spirits of
//! the garden may call, for Belas, once, from 102 after "Unbelievable Sight".
//! F176 on the start button. F237: the last button paid at any step.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const BELAS: i32 = 34056;
const HARPE: i32 = 23561;
const HARPE1: i32 = 23562;
const KERBEROS_LAGER_N: i32 = 23550;
const KERBEROS_LAGER: i32 = 23541;
const KERBEROS_FORT_N: i32 = 23551;
const KERBEROS_FORT: i32 = 23542;
const KERBEROS_NERO_N: i32 = 23552;
const KERBEROS_NERO: i32 = 23543;
const FURY_SYLPH_BARRENA_N: i32 = 23553;
const FURY_SYLPH_BARRENA: i32 = 23544;
const FURY_SYLPH_TEMPTRESS_N: i32 = 23555;
const FURY_SYLPH_TEMPTRESS: i32 = 23546;
const FURY_SYLPH_PURKA_N: i32 = 23556;
const FURY_SYLPH_PURKA: i32 = 23547;
const FURY_KERBEROS_LEGER_N: i32 = 23557;
const FURY_KERBEROS_LEGER: i32 = 23545;
const FURY_KERBEROS_NERO_N: i32 = 23558;
const FURY_KERBEROS_NERO: i32 = 23549;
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
        &[
            HARPE,
            HARPE1,
            KERBEROS_LAGER,
            KERBEROS_LAGER_N,
            KERBEROS_FORT,
            KERBEROS_FORT_N,
            KERBEROS_NERO,
            KERBEROS_NERO_N,
            FURY_SYLPH_BARRENA,
            FURY_SYLPH_BARRENA_N,
            FURY_SYLPH_TEMPTRESS,
            FURY_SYLPH_TEMPTRESS_N,
            FURY_SYLPH_PURKA,
            FURY_SYLPH_PURKA_N,
            FURY_KERBEROS_LEGER,
            FURY_KERBEROS_LEGER_N,
            FURY_KERBEROS_NERO,
            FURY_KERBEROS_NERO_N,
        ]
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

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || !ctx.other_quest_completed("Q10831_UnbelievableSight"))
            .then(|| "34056-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34056-02.htm" | "34056-03.htm" => {}
            "34056-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34056-07.html" if ctx.is_cond(2) => {
                ctx.give_items(SOE, 5);
                ctx.add_exp_and_sp(22_221_427_950, 22_221_360);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "34056-01.htm",
            (_, 1) if ctx.is_started() => "34056-05.html",
            (_, _) if ctx.is_started() => "34056-06.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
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
