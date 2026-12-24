//! Basic Training for Hunter Guild Member (665) — port of
//! `dist/game/data/scripts/quests/Q00665_BasicTrainingForHunterGuildMember/`:
//! a daily from 85 with Arcturus: one boss of seven for a new member, or
//! two for one of amity level 4.
//!
//! F176 on the start button. F211: the levels were the wrong way round, so
//! the two-boss mission was offered to new members only and its refusal
//! answered nothing; that mission's own page had two dead buttons; the
//! mission could be chosen again at any step; and a party's kill could fall
//! to a member who had nothing left to hunt.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::network::server_packets::quest_sounds;

const QUEST_NAME: &str = "Q00665_BasicTrainingForHunterGuildMember";
const ARCTURUS: i32 = 34267;
const BOSSES: [i32; 7] = [
    19253, // Zellaka
    19254, // Pelline
    19255, // Kalios
    26102, // Dark Rider
    26136, // Burnstein
    25876, // Maliss
    25877, // Isadora
];
const MIN_LEVEL: i32 = 85;
/// The amity level that is offered the two-boss mission too.
const SECOND_MISSION_LEVEL: i32 = 4;
/// How many bosses have fallen; Java's name.
const KILLS: &str = "AncientGhosts";
/// `NpcStringId.COMPLETE_BASIC_TRAINING`.
const COMPLETE_BASIC_TRAINING: i32 = 66505;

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

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "34267-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let cond = ctx.cond();
        match event {
            "34267-02.htm" | "34267-03.htm" | "34267-05.html" | "34267-06.html" => {}
            "34267-06a.html" => {
                // Its two buttons lack the word `Script`.
                let page = ctx.get_htm(event);
                return Some(page.replace(
                    &format!("bypass -h {QUEST_NAME}"),
                    &format!("bypass -h Script {QUEST_NAME}"),
                ));
            }
            "select_mission" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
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
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some(ctx.already_completed_daily_html());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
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

    /// Java's `getRandomPartyMemberState(killer, -1, 3, npc)`: one member
    /// drawn, the killer three times over, within `AltPartyRange` (3D). The
    /// draw is among those still hunting (cond 2 or 3) only (F211), and one
    /// draw over both missions: drawing the basic mission's hunters first
    /// left the intermediate ones of the party without a kill until every
    /// basic one was done.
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
        let pick = candidates[ctx.roll(candidates.len() as i32) as usize];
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
        if ctx.cond() < 2 {
            return Vec::new();
        }
        vec![(COMPLETE_BASIC_TRAINING, true, ctx.get_int(KILLS))]
    }
}
