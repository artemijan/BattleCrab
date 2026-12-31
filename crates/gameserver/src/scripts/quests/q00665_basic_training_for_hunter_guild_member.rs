use crate::game_loop::quests::tables::{Cond::MinLevel, DONE_FOR_TODAY, StartRule};
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::scripts::quest_kinds::kills;
use data::enums::Faction;
use network::server_packets::quest_sounds;

const QUEST_NAME: &str = "Q00665_BasicTrainingForHunterGuildMember";
const ARCTURUS: i32 = 34267;
const BOSSES: [i32; 7] = [19253, 19254, 19255, 26102, 26136, 25876, 25877];
const MIN_LEVEL: i32 = 85;
const SECOND_MISSION_LEVEL: i32 = 4;
const KILLS: &str = "AncientGhosts";
const COMPLETE_BASIC_TRAINING: i32 = 66505;

const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "34267-00.htm")];

pub struct Q00665BasicTraining;

fn may_take_second(ctx: &QuestCtx) -> bool {
    ctx.faction_level(Faction::HuntersGuild) >= SECOND_MISSION_LEVEL
}

fn missions(ctx: &QuestCtx) -> String {
    if may_take_second(ctx) {
        "34267-04a.htm"
    } else {
        "34267-04.htm"
    }
    .to_string()
}

impl QuestScript for Q00665BasicTraining {
    fn id(&self) -> i32 {
        665
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00665_BasicTrainingForHunterGuildMember"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ARCTURUS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ARCTURUS]
    }
    fn kill_npcs(&self) -> &[i32] {
        &BOSSES
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let cond = ctx.cond();
        match event {
            "34267-02.htm" | "34267-03.htm" | "34267-05.html" | "34267-06.html" => {}
            "34267-06a.html" => {
                // These two buttons' events lack the word `Script`.
                let page = ctx.get_htm(event);
                return Some(page.replace(
                    &format!("bypass -h {QUEST_NAME}"),
                    &format!("bypass -h Script {QUEST_NAME}"),
                ));
            }
            "select_mission" => {
                ctx.accept_quest()?;
                return Some(missions(ctx));
            }
            "return" if cond == 1 => return Some(missions(ctx)),
            "34267-07.html" if cond == 1 => ctx.set_cond(2, true),
            "34267-07a.html" if cond == 1 => {
                if !may_take_second(ctx) {
                    return Some("34267-05.html".to_string());
                }
                ctx.set_cond(3, true);
            }
            "34267-10.html" if matches!(cond, 4 | 5) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                let points = if cond == 4 { 100 } else { 150 };
                ctx.add_faction_points(Faction::HuntersGuild, points);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if let Some(answer) = ctx.done_today(DONE_FOR_TODAY) {
            return Some(answer);
        }
        let page = match ctx.cond() {
            _ if ctx.is_created() => "34267-01.htm",
            1 => return Some(missions(ctx)),
            2 => "34267-08.html",
            3 => "34267-08a.html",
            _ => "34267-09.html",
        };
        Some(page.to_string())
    }

    /// One draw over both missions, among members still hunting (cond 2 or 3),
    /// with the killer in it three times; range is 3D.
    fn on_kill(&self, ctx: &mut QuestCtx) {
        let killer = ctx.player;
        let range = ctx.world.cfg.character.alt_party_range;
        let mut candidates = Vec::new();
        for member in ctx.players_for_each(true, false) {
            ctx.retarget(member);
            if ctx.is_started()
                && matches!(ctx.cond(), 2 | 3)
                && ctx.in_range_of_npc(member, range, true)
            {
                let weight = if member == killer { 3 } else { 1 };
                candidates.extend(std::iter::repeat_n(member, weight));
            }
        }
        ctx.retarget(killer);
        if candidates.is_empty() {
            return;
        }
        let pick = *ctx.pick(&candidates);
        ctx.retarget(pick);
        let kills = ctx.get_int(KILLS) + 1;
        ctx.set_var(KILLS, kills.to_string());
        ctx.play_sound(quest_sounds::ITEMGET);
        let (needed, next) = if ctx.is_cond(2) { (1, 4) } else { (2, 5) };
        if kills >= needed {
            ctx.set_cond(next, true);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log_mission(ctx, COMPLETE_BASIC_TRAINING, KILLS)
    }
}
