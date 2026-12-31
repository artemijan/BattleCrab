//! Trandon AI — port of `ai/areas/TalkingIsland/Trandon`. Certifies a
//! subclass at 65/70/75/80 and the dual class at 85–105 (a certificate item
//! per step), opens the subclass and dual-class certification skill lists,
//! and resets them for a fee. The certification skills themselves live in
//! `crate::game_loop::character::certification`.

use crate::game_loop::character::certification;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::skills::acquire;
use data::skill_tree::AcquireSkillType;

const TRANDON: i32 = 33490;
const SUB_CERTIFICATE: i32 = 10280;
const DUAL_CERTIFICATE: i32 = 36078;
const ADENA: i32 = 57;
const ERTHEIA: i32 = 6;

const SUB_SKILL_LEVELS: [i32; 4] = [65, 70, 75, 80];
const DUAL_SKILL_LEVELS: [i32; 7] = [85, 90, 95, 99, 101, 103, 105];
const SUB_CERTIFICATE_COUNT_VAR: &str = "SUB_CERTIFICATE_COUNT";
const DUAL_CERTIFICATE_COUNT_VAR: &str = "DUAL_CERTIFICATE_COUNT";

pub struct Trandon;

/// `(level, base level, class index, class id, subclass active, dual active,
/// subclass indexes)`.
struct State {
    level: i32,
    base_level: i32,
    class_index: i32,
    class_id: i32,
    sub_active: bool,
    dual_active: bool,
    indexes: Vec<i32>,
}

fn state(ctx: &QuestCtx) -> Option<State> {
    let p = ctx
        .world
        .objects
        .get_component::<data::model::Player>(&ctx.player)?;
    Some(State {
        level: p.level,
        base_level: if p.is_subclass_active() {
            p.base_level
        } else {
            p.level
        },
        class_index: p.class_index,
        class_id: p.class_id,
        sub_active: p.is_subclass_active(),
        dual_active: p.is_dual_class_active(),
        indexes: p.subclasses.iter().map(|s| s.class_index).collect(),
    })
}

fn sub_var(index: i32, level: i32) -> String {
    format!("SubSkill-{index}-{level}")
}

fn dual_var(level: i32) -> String {
    format!("DualSkill-{level}")
}

fn has_var(ctx: &QuestCtx, key: &str) -> bool {
    ctx.player_var(key).is_some()
}

/// `hasAllSubCertifications`.
fn has_all_sub_certifications(ctx: &QuestCtx, s: &State) -> bool {
    s.sub_active
        && SUB_SKILL_LEVELS
            .iter()
            .all(|&lv| has_var(ctx, &sub_var(s.class_index, lv)))
}

/// `hasSubCertificate`: any certification on any subclass slot.
fn has_sub_certificate(ctx: &QuestCtx, s: &State) -> bool {
    s.indexes.iter().any(|&i| {
        SUB_SKILL_LEVELS
            .iter()
            .any(|&lv| has_var(ctx, &sub_var(i, lv)))
    })
}

fn has_dual_certificate(ctx: &QuestCtx) -> bool {
    DUAL_SKILL_LEVELS
        .iter()
        .any(|&lv| has_var(ctx, &dual_var(lv)))
}

fn inventory_full(ctx: &QuestCtx) -> bool {
    !ctx.is_inventory_under(0.9, false) || ctx.weight_penalty() >= 2
}

/// `getWarehouse().destroyItemByItemId(…, item, -1, …)`: every one stored.
fn destroy_in_warehouse(ctx: &mut QuestCtx, item_id: i32) {
    if let Some(wh) = ctx
        .world
        .objects
        .get_component_mut::<data::model::inventory::Warehouse>(&ctx.player)
    {
        let count = wh.0.count_of(item_id);
        if count > 0 {
            wh.0.remove_item(item_id, count);
        }
    }
}

impl QuestScript for Trandon {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Trandon"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/TalkingIsland/Trandon"
    }
    fn start_npcs(&self) -> &[i32] {
        &[TRANDON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[TRANDON]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[TRANDON]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let mut parts = event.split(' ');
        let head = parts.next()?;
        let index_arg = parts.next().and_then(|v| v.parse::<i32>().ok());
        let s = state(ctx)?;
        match head {
            "33490.html" | "33490-01.html" | "33490-02.html" | "33490-03.html"
            | "33490-04.html" | "33490-05.html" | "33490-06.html" | "33490-07.html"
            | "33490-08.html" | "33490-09.html" | "33490-10.html" | "33490-11.html"
            | "33490-19.html" => Some(head.to_string()),
            "33490-12.html" => Some(
                if ctx.player_race() == ERTHEIA || has_all_sub_certifications(ctx, &s) {
                    "33490-15.html"
                } else if !s.sub_active {
                    "33490-13.html"
                } else if inventory_full(ctx) {
                    "33490-14.html"
                } else {
                    head
                }
                .to_string(),
            ),
            "subCertify" => {
                if !s.sub_active {
                    return None;
                }
                let index = index_arg.filter(|i| (0..4).contains(i))?;
                let level = SUB_SKILL_LEVELS[index as usize];
                Some(if s.level < level {
                    ctx.get_htm("33490-16.html")
                        .replace("%level%", &level.to_string())
                } else if has_var(ctx, &sub_var(s.class_index, level)) {
                    "33490-17.html".to_string()
                } else {
                    ctx.get_htm("33490-18.html")
                        .replace("%level%", &level.to_string())
                        .replace("%index%", &index.to_string())
                })
            }
            "giveSubCertify" => {
                if !s.sub_active || ctx.player_race() == ERTHEIA {
                    return None;
                }
                let index = index_arg.filter(|i| (0..4).contains(i))?;
                let level = SUB_SKILL_LEVELS[index as usize];
                let key = sub_var(s.class_index, level);
                if s.level < level || has_var(ctx, &key) {
                    return None;
                }
                let count_key = format!("{SUB_CERTIFICATE_COUNT_VAR}{}", s.class_id);
                let count = ctx.player_var_int(&count_key, 0);
                if count < SUB_SKILL_LEVELS.len() as i32 {
                    ctx.set_player_var_int(&count_key, count + 1);
                    crate::game_loop::helpers::set_player_var(ctx.world, ctx.player, &key, "true");
                    ctx.give_items(SUB_CERTIFICATE, 1);
                }
                Some("33490-20.html".to_string())
            }
            "learnSubSkill" => {
                if ctx.player_race() == ERTHEIA {
                    Some("33490-15.html".to_string())
                } else if s.sub_active || ctx.quest_items_count(SUB_CERTIFICATE) == 0 {
                    Some("33490-21.html".to_string())
                } else {
                    acquire::show_list_of(ctx.world, ctx.player, AcquireSkillType::Subclass);
                    None
                }
            }
            "deleteSubSkill" => {
                if ctx.player_race() == ERTHEIA {
                    return Some("33490-15.html".to_string());
                }
                if s.sub_active {
                    return Some("33490-21.html".to_string());
                }
                let fee = ctx.world.cfg.character.fee_delete_subclass_skills;
                if ctx.quest_items_count(ADENA) < fee {
                    return Some("33490-22.html".to_string());
                }
                if !has_sub_certificate(ctx, &s) {
                    return Some("33490-23.html".to_string());
                }
                ctx.take_items(SUB_CERTIFICATE, -1);
                destroy_in_warehouse(ctx, SUB_CERTIFICATE);
                ctx.take_items(ADENA, fee);
                let class_ids: Vec<i32> = ctx
                    .world
                    .objects
                    .get_component::<data::model::Player>(&ctx.player)
                    .map(|p| p.subclasses.iter().map(|c| c.class_id).collect())
                    .unwrap_or_default();
                for id in class_ids {
                    ctx.unset_player_var(&format!("{SUB_CERTIFICATE_COUNT_VAR}{id}"));
                }
                for i in 1..=3 {
                    for lv in SUB_SKILL_LEVELS {
                        ctx.unset_player_var(&sub_var(i, lv));
                    }
                }
                certification::take_skills(ctx.world, ctx.player, certification::SUB_SKILL_LIST);
                None
            }
            "33490-26.html" => Some(
                if !s.dual_active {
                    "33490-24.html"
                } else if inventory_full(ctx) {
                    "33490-25.html"
                } else {
                    head
                }
                .to_string(),
            ),
            "dualCertify" => {
                if !s.dual_active {
                    return None;
                }
                let index =
                    index_arg.filter(|&i| i >= 0 && (i as usize) < DUAL_SKILL_LEVELS.len())?;
                let level = DUAL_SKILL_LEVELS[index as usize];
                let key = dual_var(level);
                let page = if has_var(ctx, &key) {
                    ctx.get_htm("33490-27.html")
                } else if s.level < level || s.base_level < level {
                    ctx.get_htm("33490-28.html")
                } else {
                    let count = ctx.player_var_int(DUAL_CERTIFICATE_COUNT_VAR, 0);
                    if count < DUAL_SKILL_LEVELS.len() as i32 {
                        ctx.set_player_var_int(DUAL_CERTIFICATE_COUNT_VAR, count + 1);
                        crate::game_loop::helpers::set_player_var(
                            ctx.world, ctx.player, &key, "true",
                        );
                        ctx.give_items(DUAL_CERTIFICATE, 1);
                    }
                    ctx.get_htm("33490-29.html")
                };
                Some(page.replace("%level%", &level.to_string()))
            }
            "learnDualSkill" => {
                if s.sub_active {
                    Some("33490-30.html".to_string())
                } else if ctx.quest_items_count(DUAL_CERTIFICATE) == 0 {
                    Some("33490-31.html".to_string())
                } else if s.level < DUAL_SKILL_LEVELS[0] || s.base_level < DUAL_SKILL_LEVELS[0] {
                    None
                } else {
                    acquire::show_list_of(ctx.world, ctx.player, AcquireSkillType::Dualclass);
                    None
                }
            }
            "deleteDualSkill" => {
                if s.sub_active {
                    return Some("33490-30.html".to_string());
                }
                let fee = ctx.world.cfg.character.fee_delete_dualclass_skills;
                if ctx.quest_items_count(ADENA) < fee {
                    return Some("33490-32.html".to_string());
                }
                if !has_dual_certificate(ctx) {
                    return Some("33490-33.html".to_string());
                }
                ctx.take_items(DUAL_CERTIFICATE, -1);
                destroy_in_warehouse(ctx, DUAL_CERTIFICATE);
                ctx.take_items(ADENA, fee);
                ctx.unset_player_var(DUAL_CERTIFICATE_COUNT_VAR);
                for lv in DUAL_SKILL_LEVELS {
                    ctx.unset_player_var(&dual_var(lv));
                }
                certification::take_skills(ctx.world, ctx.player, certification::DUAL_SKILL_LIST);
                None
            }
            _ => None,
        }
    }
}
