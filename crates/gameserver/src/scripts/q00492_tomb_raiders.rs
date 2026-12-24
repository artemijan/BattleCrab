//! Tomb Raiders (492) — port of
//! `dist/game/data/scripts/quests/Q00492_TombRaiders/`: Zenya's daily from
//! 80, fifty Relics of the Empire from the apparitions, paid in exp by
//! level. Zenya turns away a player whose main class is awakened. F176: the
//! start button checks nothing; the port checks level and state. F202: the
//! quest ended as a daily but Zenya never offered it again, so it could be
//! done once; the port takes it back up once the day is over.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::class_names::class_level;
use crate::model::quest::state;
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00492_TombRaiders";

const ZENYA: i32 = 32140;
const RELICS_OF_THE_EMPIRE: i32 = 34769;
const MONSTERS: [i32; 4] = [
    23193, // Apparition Destroyer
    23194, // Apparition Assassin
    23195, // Apparition Sniper
    23196, // Apparition Wizard
];
const MIN_LEVEL: i32 = 80;

pub struct Q00492TombRaiders;

impl QuestScript for Q00492TombRaiders {
    fn id(&self) -> i32 {
        492
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00492_TombRaiders"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ZENYA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ZENYA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[RELICS_OF_THE_EMPIRE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "noLevel.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32140-02.htm" => {}
            "32140-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if !ctx.is_subclass_active()
            && !ctx.is_dual_class_active()
            && class_level(ctx.player_class_id()) == 4
        {
            return Some("noClass.html".to_string());
        }
        if ctx.is_completed() && ctx.is_now_available() {
            ctx.set_state(state::CREATED);
        }
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        if ctx.is_created() {
            return Some("32140-01.htm".to_string());
        }
        if ctx.is_cond(1) {
            return Some("32140-05.html".to_string());
        }
        if ctx.is_cond(2) && ctx.quest_items_count(RELICS_OF_THE_EMPIRE) >= 50 {
            ctx.take_items(RELICS_OF_THE_EMPIRE, 50);
            let level = i64::from(ctx.player_level());
            ctx.add_exp_and_sp(300500 * level, 75 * level);
            ctx.play_sound(quest_sounds::FINISH);
            ctx.exit_quest_type(QuestType::Daily, true);
            return Some("32140-04.html".to_string());
        }
        Some(ctx.no_quest_html())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs()
            && ctx.is_started()
            && ctx.is_cond(1)
            && ctx.give_item_randomly(RELICS_OF_THE_EMPIRE, 1, 50, 0.30, true)
        {
            ctx.set_cond(2, false);
        }
    }
}
