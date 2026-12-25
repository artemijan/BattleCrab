//! At The Altar Of Oblivion (743) — port of
//! `dist/game/data/scripts/quests/Q00743_AtTheAltarOfOblivion/`: The essence
//! of evil thoughts, off the harpes that the beasts of the altar now and then
//! call when they fall, for Ferin, daily, from 102 after "Energy of Sadness
//! and Anger", with the Unworldly Visitors' trust. F176 on the start button.
//! F237: the reward button paid at any step, and the quest could be done once
//! only, though its pages treat it as a daily one.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use data::enums::Faction;
use data::model::quest::state;

const FERIN: i32 = 34054;
pub(in crate::scripts) const HARPE: i32 = 23561;
pub(in crate::scripts) const HARPE1: i32 = 23562;
pub(in crate::scripts) const KERBEROS_LAGER_N: i32 = 23550;
pub(in crate::scripts) const KERBEROS_LAGER: i32 = 23541;
pub(in crate::scripts) const KERBEROS_FORT_N: i32 = 23551;
pub(in crate::scripts) const KERBEROS_FORT: i32 = 23542;
pub(in crate::scripts) const KERBEROS_NERO_N: i32 = 23552;
pub(in crate::scripts) const KERBEROS_NERO: i32 = 23543;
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
/// The Altar of Oblivion's monsters, which both its quests (743, 10832) hunt.
pub(in crate::scripts) const MONSTERS: [i32; 18] = [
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
];
const ESSENCE_OF_EVIL_THOUGHTS: i32 = 48006;
const WIND_CRYSTAL: i32 = 47259;
const MIN_LEVEL: i32 = 102;

pub struct Q00743AtTheAltarOfOblivion;

impl QuestScript for Q00743AtTheAltarOfOblivion {
    fn id(&self) -> i32 {
        743
    }

    fn name(&self) -> &'static str {
        "Q00743_AtTheAltarOfOblivion"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00743_AtTheAltarOfOblivion"
    }

    fn start_npcs(&self) -> &[i32] {
        &[FERIN]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[FERIN]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[ESSENCE_OF_EVIL_THOUGHTS]
    }

    fn item_add_items(&self) -> &[i32] {
        &[ESSENCE_OF_EVIL_THOUGHTS]
    }

    /// Java's `ON_PLAYER_ITEM_ADD` on the essence, for one got any other way
    /// than the kill below (which moves the step itself).
    fn on_item_add(&self, ctx: &mut QuestCtx, _item_id: i32) {
        if ctx.has_qs() && ctx.is_cond(1) && ctx.quest_items_count(ESSENCE_OF_EVIL_THOUGHTS) > 0 {
            ctx.set_cond(2, true);
        }
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed("Q10832_EnergyOfSadnessAndAnger")
            || ctx.faction_level(Faction::UnworldlyVisitors) < 4)
            .then(|| "34054-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34054-02.htm" | "34054-03.htm" => {}
            "34054-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34054-07.html" if ctx.is_cond(2) => {
                ctx.give_items(WIND_CRYSTAL, 3);
                ctx.add_exp_and_sp(5_555_356_987, 5_555_340);
                ctx.add_faction_points(Faction::UnworldlyVisitors, 100);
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
            (_, _) if ctx.is_created() => "34054-01.htm",
            (_, 1) if ctx.is_started() => "34054-05.html",
            (_, _) if ctx.is_started() => "34054-06.html",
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
        let harpe = match ctx.npc_id {
            HARPE | HARPE1 => {
                if ctx.roll(100) < 15 {
                    ctx.give_items(ESSENCE_OF_EVIL_THOUGHTS, 1);
                    ctx.set_cond(2, true);
                }
                return;
            }
            KERBEROS_LAGER_N..=FURY_KERBEROS_NERO_N => HARPE,
            _ => HARPE1,
        };
        if ctx.roll(100) >= 2 {
            return;
        }
        let Some((x, y, z, _)) = ctx.npc_location(ctx.npc) else {
            return;
        };
        if let Some(mob) = ctx.add_spawn(harpe, (x, y, z, 0), true, 120_000, 0) {
            let player = ctx.player;
            ctx.npc_attack_player_desire(mob, player);
        }
    }
}
