//! Memories Of The Wind (931) — port of
//! `dist/game/data/scripts/quests/Q00931_MemoriesOfTheWind/`: Twelve or
//! twenty-four memories of the wind, off the spirits that the beasts of the
//! altar call when they fall, for Cyphona, daily, from 102 after "Unbelievable
//! Sight", with the Unworldly Visitors' trust. F176 on the start button. F237:
//! the larger missions could be taken by a forged button, or changed for
//! another once under way.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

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

fn trust(ctx: &QuestCtx) -> i32 {
    ctx.faction_level(Faction::UnworldlyVisitors)
}
fn missions(ctx: &QuestCtx) -> &'static str {
    match trust(ctx) {
        ..3 => "34055-04.htm",
        _ => "34055-04a.htm",
    }
}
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
        &[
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
        ]
    }

    fn quest_items(&self) -> &[i32] {
        &[MEMORIES_OF_THE_WIND]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed("Q10831_UnbelievableSight")
            || ctx.faction_level(Faction::UnworldlyVisitors) < 2)
            .then(|| "34055-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34055-02.htm" | "34055-03.htm" | "34055-04.htm" | "34055-04a.htm"
            | "34055-06.html" | "34055-06a.html" => {}
            "select_mission" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                return Some(missions(ctx).to_string());
            }
            "return" => {
                return Some(missions(ctx).to_string());
            }
            "34055-07.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            "34055-07a.html" if ctx.is_cond(1) && trust(ctx) >= 3 => {
                ctx.set_cond(3, true);
            }
            "34055-10.html" if ctx.cond() > 3 => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                let size = ctx.cond() - 3;
                let (rare, some, most) = match size {
                    1 => (
                        UNWORLDLY_VISITORS_ADVANCED_SUPPLY_BOX,
                        UNWORLDLY_VISITORS_INTERMEDIATE_SUPPLY_BOX,
                        UNWORLDLY_VISITORS_BASIC_SUPPLY_BOX,
                    ),
                    _ => (
                        UNWORLDLY_VISITORS_ADVANCED_SUPPLY_BOX,
                        UNWORLDLY_VISITORS_BASIC_SUPPLY_BOX,
                        UNWORLDLY_VISITORS_INTERMEDIATE_SUPPLY_BOX,
                    ),
                };
                let prize = match ctx.roll(100) {
                    ..2 => rare,
                    2..20 => some,
                    _ => most,
                };
                ctx.give_items(prize, 1);
                ctx.add_exp_and_sp(
                    22_221_427_950 * i64::from(size),
                    22_221_360 * i64::from(size),
                );
                ctx.add_faction_points(Faction::UnworldlyVisitors, 100 * size);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some(ctx.already_completed_daily_html());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "34055-01.htm",
            (_, 1) if ctx.is_started() => missions(ctx),
            (_, 2) if ctx.is_started() => "34055-08.html",
            (_, 3) if ctx.is_started() => "34055-08a.html",
            (_, _) if ctx.is_started() => "34055-09.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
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
