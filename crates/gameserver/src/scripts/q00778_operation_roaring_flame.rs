//! Operation Roaring Flame (778) — port of
//! `dist/game/data/scripts/quests/Q00778_OperationRoaringFlame/`: Five hundred
//! of Turakan's letters and five hundred broken weapons from the Raiders'
//! Crossroads for Bruener, daily, from 97 after "An Impending Threat". F176 on
//! the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::network::server_packets::quest_sounds;

const BRUENER: i32 = 33840;
const MOBS: [i32; 10] = [
    23314, 23315, 23316, 23317, 23318, 23319, 23320, 23321, 23322, 23324,
];
const TURAKANS_SECRET_LETTER: i32 = 36682;
const BROKEN_WEAPON_FRAGMENT: i32 = 36683;
const SCROLL_OF_ESCAPE_RAIDERS_CROSSROAD: i32 = 37017;
const ELIXIR_OF_BLESSING: i32 = 32316;
const ELIXIR_OF_MIND: i32 = 30358;
const ELIXIR_OF_LIFE: i32 = 30357;
const ELMORE_NOBLE_BOX: i32 = 37022;
const ENERGY_OF_DESTRUCTION: i32 = 35562;
const MIN_LEVEL: i32 = 97;

pub struct Q00778OperationRoaringFlame;

impl QuestScript for Q00778OperationRoaringFlame {
    fn id(&self) -> i32 {
        778
    }

    fn name(&self) -> &'static str {
        "Q00778_OperationRoaringFlame"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00778_OperationRoaringFlame"
    }

    fn start_npcs(&self) -> &[i32] {
        &[BRUENER]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[BRUENER]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MOBS
    }

    fn quest_items(&self) -> &[i32] {
        &[TURAKANS_SECRET_LETTER, BROKEN_WEAPON_FRAGMENT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || !ctx.other_quest_completed("Q10445_AnImpendingThreat"))
            .then(|| "33840-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33840-02.htm" => {}
            "33840-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33840-06.html" if ctx.is_cond(2) => {
                ctx.add_exp_and_sp(3_470_807_368, 28_945_440);
                ctx.give_items(SCROLL_OF_ESCAPE_RAIDERS_CROSSROAD, 1);
                for item in [ELIXIR_OF_BLESSING, ELIXIR_OF_MIND, ELIXIR_OF_LIFE] {
                    ctx.give_items(item, 5);
                }
                ctx.give_items(ELMORE_NOBLE_BOX, 1);
                ctx.give_items(ENERGY_OF_DESTRUCTION, 1);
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
                return Some("Complete.html".to_string());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "33840-01.htm",
            (_, 1) if ctx.is_started() => "33840-04.html",
            (_, 2) if ctx.is_started() => "33840-05.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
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
            if ctx.quest_items_count(TURAKANS_SECRET_LETTER) < 500 && ctx.roll(100) < 70 {
                let letters = 1 + ctx.roll(2);
                ctx.give_items(TURAKANS_SECRET_LETTER, i64::from(letters));
                ctx.play_sound(quest_sounds::ITEMGET);
            }
            if ctx.quest_items_count(BROKEN_WEAPON_FRAGMENT) < 500 {
                let fragments = 1 + ctx.roll(2);
                ctx.give_items(BROKEN_WEAPON_FRAGMENT, i64::from(fragments));
                ctx.play_sound(quest_sounds::ITEMGET);
            }
            if ctx.quest_items_count(TURAKANS_SECRET_LETTER) >= 500
                && ctx.quest_items_count(BROKEN_WEAPON_FRAGMENT) >= 500
            {
                ctx.set_cond(2, true);
            }
        }
    }
}
