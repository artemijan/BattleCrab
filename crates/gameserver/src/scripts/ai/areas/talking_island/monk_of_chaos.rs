//! Monk of Chaos AI — port of `ai/areas/TalkingIsland/MonkOfChaos`. Opens
//! the revelation skill list for the base or the dual class, and cancels the
//! learned revelations for 100M adena, handing back a Chaos Pomander each.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::skills::acquire;
use commons::number::ToNumber;
use data::skill_tree::AcquireSkillType;

const MONK_OF_CHAOS: i32 = 33880;
const MIN_LEVEL: i32 = 85;
const CANCEL_FEE: i64 = 100_000_000;
const CHAOS_POMANDER: i32 = 37374;
const CHAOS_POMANDER_DUALCLASS: i32 = 37375;
const ADENA: i32 = 57;

pub struct MonkOfChaos;

fn flags(ctx: &QuestCtx) -> (bool, bool) {
    (ctx.is_subclass_active(), ctx.is_dual_class_active())
}

impl QuestScript for MonkOfChaos {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "MonkOfChaos"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/TalkingIsland/MonkOfChaos"
    }
    fn start_npcs(&self) -> &[i32] {
        &[MONK_OF_CHAOS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[MONK_OF_CHAOS]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[MONK_OF_CHAOS]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let (sub, dual) = flags(ctx);
        match event {
            "33880-1.html" | "33880-2.html" => Some(event.to_string()),
            "LearnRevelationSkills" => {
                if ctx.player_level() < MIN_LEVEL || !ctx.is_in_category("SIXTH_CLASS_GROUP") {
                    return Some("no-learn.html".into());
                }
                if sub && !dual {
                    return Some("no-subclass.html".into());
                }
                let kind = if dual {
                    AcquireSkillType::RevelationDualclass
                } else {
                    AcquireSkillType::Revelation
                };
                acquire::show_list_of(ctx.world, ctx.player, kind);
                None
            }
            "CancelRevelationSkills" => {
                if sub && !dual {
                    return Some("no-subclass.html".into());
                }
                let vars = if dual {
                    acquire::DUAL_REVELATION_VARS
                } else {
                    acquire::REVELATION_VARS
                };
                let count = vars
                    .iter()
                    .filter(|v| ctx.player_var_int(v, 0) > 0)
                    .count()
                    .to_i64();
                if ctx.player_level() < MIN_LEVEL
                    || !ctx.is_in_category("SIXTH_CLASS_GROUP")
                    || count == 0
                {
                    return Some("no-cancel.html".into());
                }
                if ctx.quest_items_count(ADENA) < CANCEL_FEE {
                    return Some("no-adena.html".into());
                }
                ctx.take_items(ADENA, CANCEL_FEE);
                let ids: Vec<i32> = ctx
                    .world
                    .data
                    .skill_trees
                    .all_revelation(dual)
                    .iter()
                    .map(|s| s.skill_id)
                    .collect();
                // `player.removeSkill(skill)` for each known one: its passive
                // effects and shortcuts go with it (the port used to drop only
                // the book entry).
                for id in ids {
                    ctx.remove_skill(id);
                }
                for v in vars {
                    ctx.unset_player_var(v);
                }
                ctx.send_skill_list();
                ctx.give_items(
                    if dual {
                        CHAOS_POMANDER_DUALCLASS
                    } else {
                        CHAOS_POMANDER
                    },
                    count,
                );
                Some("canceled.html".into())
            }
            _ => None,
        }
    }
}
