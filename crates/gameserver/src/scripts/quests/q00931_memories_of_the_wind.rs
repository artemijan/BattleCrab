//! Memories Of The Wind (931) — port of
//! `dist/game/data/scripts/quests/Q00931_MemoriesOfTheWind/`: Twelve or
//! twenty-four memories of the wind, off the spirits that the beasts of the
//! altar call when they fall, for Cyphona, daily, from 102 after "Unbelievable
//! Sight", with the Unworldly Visitors' trust. F176 on the start button. F237:
//! the larger missions could be taken by a forged button, or changed for
//! another once under way.

use crate::game_loop::quests::tables::{
    Cond::{FactionLevel, Finished, MinLevel},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::faction_daily::{Missions, NO_BONUS};
use data::enums::Faction;

const CYPHONA: i32 = 34055;
const EL_FERA: i32 = 23797;
const EL_FLOATO: i32 = 23559;
const ENERGY_OF_WIND: i32 = 19647;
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
const MEMORIES_OF_THE_WIND: i32 = 47188;
const UNWORLDLY_VISITORS_BASIC_SUPPLY_BOX: i32 = 47181;
const UNWORLDLY_VISITORS_INTERMEDIATE_SUPPLY_BOX: i32 = 47182;
const UNWORLDLY_VISITORS_ADVANCED_SUPPLY_BOX: i32 = 47183;
const MIN_LEVEL: i32 = 102;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34055-00.htm"),
    (Finished("Q10831_UnbelievableSight"), "34055-00.htm"),
    (FactionLevel(Faction::UnworldlyVisitors, 2), "34055-00.htm"),
];

/// The missions, and what they pay.
const MISSIONS: Missions = Missions {
    faction: Faction::UnworldlyVisitors,
    npc: CYPHONA,
    payer: CYPHONA,
    larger_from: &[3],
    min_level: MIN_LEVEL,
    boxes: [
        UNWORLDLY_VISITORS_BASIC_SUPPLY_BOX,
        UNWORLDLY_VISITORS_INTERMEDIATE_SUPPLY_BOX,
        UNWORLDLY_VISITORS_ADVANCED_SUPPLY_BOX,
    ],
    exp: 22_221_427_950,
    sp: 22_221_360,
    bonus: NO_BONUS,
};

const KILL_NPCS: &[i32] = &[
    EL_FERA,
    EL_FLOATO,
    ENERGY_OF_WIND,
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
];

pub struct Q00931MemoriesOfTheWind;

impl QuestScript for Q00931MemoriesOfTheWind {
    fn id(&self) -> i32 {
        931
    }

    fn name(&self) -> &'static str {
        "Q00931_MemoriesOfTheWind"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00931_MemoriesOfTheWind"
    }

    fn start_npcs(&self) -> &[i32] {
        &[CYPHONA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[CYPHONA]
    }

    fn kill_npcs(&self) -> &[i32] {
        KILL_NPCS
    }

    fn quest_items(&self) -> &[i32] {
        &[MEMORIES_OF_THE_WIND]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        MISSIONS.on_event(ctx, event)
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        MISSIONS.on_talk(ctx)
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if ctx.cond() < 2
            || !ctx.in_range_of_npc(ctx.player, ctx.world.cfg.character.alt_party_range, true)
        {
            return;
        }
        let called = match ctx.npc_id {
            EL_FERA | EL_FLOATO => {
                let cond = ctx.cond();
                if cond < 4
                    && ctx.give_item_randomly(
                        MEMORIES_OF_THE_WIND,
                        1,
                        i64::from(cond - 1) * 12,
                        0.5,
                        true,
                    )
                {
                    ctx.set_cond(cond + 2, true);
                }
                return;
            }
            ENERGY_OF_WIND => {
                if ctx.roll(100) >= 50 {
                    return;
                }
                EL_FLOATO
            }
            _ if ctx.roll(100) < 50 => ENERGY_OF_WIND,
            _ if ctx.roll(100) < 25 => EL_FERA,
            _ => return,
        };
        let Some((x, y, z, _)) = ctx.npc_location(ctx.npc) else {
            return;
        };
        if let Some(mob) = ctx.add_spawn(called, (x, y, z, 0), true, 120_000, 0) {
            let player = ctx.player;
            ctx.npc_attack_player_desire(mob, player);
        }
    }
}
