//! In Search Of The Secret Weapon (826) — port of
//! `dist/game/data/scripts/quests/Q00826_InSearchOfTheSecretWeapon/`: Eight
//! certificates off the Ashen Shadow's commanders for Neti, daily, from 100.
//! F176 on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const NETI: i32 = 34095;
const COMMANDERS: [i32; 12] = [
    23653, 23654, 23655, 23656, 23657, 23658, 23659, 23660, 23661, 23662, 23663, 23664,
];
const ASHEN_CERTIFICATE: i32 = 46371;
const SHADOW_WEAPON_COUPON: i32 = 46376;
const MIN_LEVEL: i32 = 100;

pub struct Q00826InSearchOfTheSecretWeapon;

impl QuestScript for Q00826InSearchOfTheSecretWeapon {
    fn id(&self) -> i32 {
        826
    }

    fn name(&self) -> &'static str {
        "Q00826_InSearchOfTheSecretWeapon"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00826_InSearchOfTheSecretWeapon"
    }

    fn start_npcs(&self) -> &[i32] {
        &[NETI]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[NETI]
    }

    fn kill_npcs(&self) -> &[i32] {
        &COMMANDERS
    }

    fn quest_items(&self) -> &[i32] {
        &[ASHEN_CERTIFICATE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "34095-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34095-02.htm" | "34095-03.htm" => {}
            "34095-04.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34095-07.html" if ctx.is_cond(2) => {
                ctx.reward_items(SHADOW_WEAPON_COUPON, 1);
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
                return Some("34095-08.html".to_string());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "34095-01.htm",
            (_, 1) if ctx.is_started() => "34095-05.html",
            (_, _) if ctx.is_started() => "34095-06.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, false) {
            if !ctx.in_range_of_npc(player, range, true) {
                continue;
            }
            ctx.retarget(player);
            if ctx.is_cond(1) && ctx.give_item_randomly(ASHEN_CERTIFICATE, 1, 8, 1.0, true) {
                ctx.set_cond(2, true);
            }
        }
    }
}
