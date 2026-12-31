use crate::game_loop::quests::tables::{
    Button,
    Cond::MinLevel,
    Press::{Accept, Show},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::scripts::quest_kinds::kills;
use data::model::class_names::class_level;
use data::model::quest::state;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00492_TombRaiders";

const ZENYA: i32 = 32140;
const RELICS_OF_THE_EMPIRE: i32 = 34769;
const MONSTERS: [i32; 4] = [23193, 23194, 23195, 23196];
const MIN_LEVEL: i32 = 80;

const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "noLevel.html")];

const BUTTONS: &[Button] = &[("32140-02.htm", Show), ("32140-03.htm", Accept)];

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

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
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
            ctx.add_exp_and_sp(300_500 * level, 75 * level);
            ctx.play_sound(quest_sounds::FINISH);
            ctx.exit_quest_type(QuestType::Daily, true);
            return Some("32140-04.html".to_string());
        }
        Some(ctx.no_quest_html())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::collect(ctx, 1, (RELICS_OF_THE_EMPIRE, 50, 0.30), false);
    }
}
