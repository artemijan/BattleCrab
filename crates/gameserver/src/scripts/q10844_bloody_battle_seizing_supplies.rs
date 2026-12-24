//! Bloody Battle Seizing Supplies (10844) — port of
//! `dist/game/data/scripts/quests/Q10844_BloodyBattleSeizingSupplies/`: twenty
//! boxes of the Embryo's supplies, half of them guarded, for Glenkinchie,
//! once, from 101 for those the Royal Guards trust. F176 on the start button.
//! F237: the step was passed by its link alone.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const ELIKIA: i32 = 34057;
const GLENKINCHIE: i32 = 34063;
const EMBRYO_SUPPLY_BOX: i32 = 34137;
const FORTRESS_GUARDIAN_CAPTAIN: i32 = 23506;
const FORTRESS_RAIDER: i32 = 23505;
const EMBRYO_SUPPLIES: i32 = 46282;
const MIN_LEVEL: i32 = 101;

const NEEDED: i64 = 20;
const GUARDS: [i32; 3] = [FORTRESS_GUARDIAN_CAPTAIN, FORTRESS_RAIDER, FORTRESS_RAIDER];
pub struct Q10844BloodyBattleSeizingSupplies;

impl QuestScript for Q10844BloodyBattleSeizingSupplies {
    fn id(&self) -> i32 {
        10844
    }

    fn name(&self) -> &'static str {
        "Q10844_BloodyBattleSeizingSupplies"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10844_BloodyBattleSeizingSupplies"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ELIKIA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ELIKIA, GLENKINCHIE]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[EMBRYO_SUPPLY_BOX]
    }

    fn quest_items(&self) -> &[i32] {
        &[EMBRYO_SUPPLIES]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || ctx.faction_level(Faction::KingdomRoyalGuards) < 2)
            .then(|| "34057-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34057-02.htm" | "34057-03.htm" | "34057-04.htm" | "34063-02.html" => {}
            "34057-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34063-03.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            "open_box" if ctx.is_cond(2) && ctx.npc_id == EMBRYO_SUPPLY_BOX => {
                let place = ctx.npc_location(ctx.npc)?;
                ctx.delete_npc();
                if ctx.roll(10) < 5 {
                    ctx.give_items(EMBRYO_SUPPLIES, 1);
                    if ctx.quest_items_count(EMBRYO_SUPPLIES) >= NEEDED {
                        ctx.set_cond(3, true);
                    } else {
                        ctx.play_sound(quest_sounds::ITEMGET);
                    }
                    return None;
                }
                let player = ctx.player;
                for guard in GUARDS {
                    if let Some(mob) = ctx.add_spawn(guard, place, true, 120_000, 0) {
                        ctx.set_npc_title(mob, "Supply Guards".to_string());
                        ctx.npc_attack_player_desire(mob, player);
                    }
                }
                return None;
            }
            "34063-06.html" if ctx.is_cond(3) => {
                ctx.add_exp_and_sp(7_262_301_690, 17_429_400);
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
            (ELIKIA, _) if ctx.is_created() => "34057-01.htm",
            (ELIKIA, _) if ctx.is_started() && ctx.cond() > 1 => "34057-06.html",
            (GLENKINCHIE, 1) if ctx.is_started() => "34063-01.html",
            (GLENKINCHIE, 2) if ctx.is_started() => "34063-04.html",
            (GLENKINCHIE, 3) if ctx.is_started() => "34063-05.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("34137.html".to_string())
    }
}
