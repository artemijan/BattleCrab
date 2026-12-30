//! Hardin (Agent of Chaos) AI — port of `ai/areas/TalkingIsland/Hardin`.
//! Re-awakens an awakened base or dual class into another awakened class
//! for a Chaos Essence, handing out two Chaos Pomanders. The first base-class
//! re-awakening records the original class (`OriginalClass`), which keeps
//! naming the base template: the root class the client is told and the
//! collision box.
//!
//! F94: Java's `try_<classId>` takes any class id the client sends: the list
//! it offers is not checked again, so a hand-made bypass re-awakens into a
//! class of another group, an unawakened class, or the class already held.
//! The port takes only a class the list would offer.
//!
//! Unlike Java, the list leaves out the classes this server retired, and the
//! Feoh Earth Lord (174) belongs to the Feoh group.

use crate::game_loop::character::subclass;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use data::model::class_names;

const HARDIN: i32 = 33870;
const CHAOS_ESSENCE: i32 = 36949;
const CHAOS_ESSENCE_DUAL_CLASS: i32 = 37494;
const CHAOS_POMANDER: i32 = 37374;
const CHAOS_POMANDER_DUAL_CLASS: i32 = 37375;

const DWARF: i32 = 4;
const ORC: i32 = 3;
const ERTHEIA: i32 = 6;
const TYRR_MAESTRO: i32 = 156;
const FEOH_EARTH_LORD: i32 = 174;
const FEOH_ARCHMAGE: i32 = 166;

pub struct Hardin;

/// The player fields the dialogue reads.
struct State {
    race: i32,
    class_id: i32,
    base_template_class: i32,
    sub_active: bool,
    dual_active: bool,
}

fn state(ctx: &QuestCtx) -> Option<State> {
    let p = ctx
        .world
        .objects
        .get_component::<data::model::Player>(&ctx.player)?;
    Some(State {
        race: p.race,
        class_id: p.class_id,
        base_template_class: p.base_template_class(),
        sub_active: p.is_subclass_active(),
        dual_active: p.is_dual_class_active(),
    })
}

/// `getHtmlMessage`: the refusals, in Java's order.
fn refusal(ctx: &QuestCtx, s: &State) -> Option<&'static str> {
    let cfg = &ctx.world.cfg.character;
    if s.race == ERTHEIA {
        let cond = ctx.other_quest_cond(
            crate::scripts::quests::q10472_winds_of_fate_encroaching_shadows::QUEST_NAME,
        );
        if (7..=17).contains(&cond) {
            return Some("33870-03.html");
        }
        if !cfg.hardin_enable_ertheias {
            return Some("33870-02.html");
        }
    }
    if !ctx.is_in_category("SIXTH_CLASS_GROUP") {
        return Some("33870-no.html");
    }
    if s.dual_active {
        if !ctx.owns_at_least_one_item(&[CHAOS_ESSENCE_DUAL_CLASS]) {
            return Some("33870-no_already_reawakened.html");
        }
    } else if s.sub_active {
        return Some("33870-no.html");
    } else if !ctx.owns_at_least_one_item(&[CHAOS_ESSENCE]) {
        return Some("33870-no_already_reawakened.html");
    }
    if ctx.has_summon() {
        return Some("33870-no_summon.html");
    }
    let in_match = crate::game_loop::olympiad::matches::in_match(ctx.world, ctx.player);
    let fought = ctx
        .world
        .olympiad
        .nobles
        .get(&ctx.player)
        .is_some_and(|n| n.comp_done > 0);
    if in_match || fought {
        return Some("33870-no_olympiad.html");
    }
    None
}

/// The name before the first `_`, less its last letter: Java's
/// `substring(0, indexOf('_') - 1)`, which drops one letter too many but
/// does so on both sides of the comparison.
fn awaken_group(class_id: i32) -> String {
    // Its enum name is still `ISS_DOMINATOR`.
    let class_id = if class_id == FEOH_EARTH_LORD {
        FEOH_ARCHMAGE
    } else {
        class_id
    };
    let name = class_names::class_name(class_id).unwrap_or_default();
    match name.find('_') {
        Some(i) => name[..i - 1].to_string(),
        None => name.to_string(),
    }
}

/// The `list` event's classes, in `PlayerClass` order.
fn offered_classes(ctx: &QuestCtx, s: &State) -> Vec<i32> {
    let cfg = &ctx.world.cfg.character;
    let current_race = class_names::class_race(s.class_id).unwrap_or(-1);
    let current_mage = class_names::is_mage(s.class_id);
    class_names::all_class_ids()
        .filter(|&c| {
            let race = class_names::class_race(c).unwrap_or(-1);
            let level = class_names::class_level(c);
            let skip = (level != 4 && race != ERTHEIA)
                || (cfg.hardin_enable_ertheias && race == ERTHEIA && level != 3)
                || (!cfg.hardin_enable_ertheias && race == ERTHEIA)
                || class_names::is_retired(c)
                || c == s.class_id
                || c == s.base_template_class;
            if skip {
                return false;
            }
            if !s.dual_active || cfg.hardin_enable_dual_class_checks {
                if !cfg.hardin_enable_all_races && race != current_race {
                    return false;
                }
                if !cfg.hardin_enable_all_specs && class_names::is_mage(c) != current_mage {
                    return false;
                }
                if cfg.hardin_same_awaken_group && awaken_group(c) != awaken_group(s.class_id) {
                    return false;
                }
                if cfg.hardin_retail_limitations
                    && ((c == TYRR_MAESTRO && s.race != DWARF)
                        || (c == FEOH_EARTH_LORD && s.race != ORC))
                {
                    return false;
                }
            }
            true
        })
        .collect()
}

/// The `try_<classId>` re-awakening.
fn reawaken(ctx: &mut QuestCtx, s: &State, new_class: i32) {
    ctx.take_items(
        if s.dual_active {
            CHAOS_ESSENCE_DUAL_CLASS
        } else {
            CHAOS_ESSENCE
        },
        1,
    );
    ctx.give_items(
        if s.dual_active {
            CHAOS_POMANDER_DUAL_CLASS
        } else {
            CHAOS_POMANDER
        },
        2,
    );
    let oid = ctx.player;
    if !s.dual_active
        && let Some(p) = ctx
            .world
            .objects
            .get_component_mut::<data::model::Player>(&oid)
        && p.original_class_id.is_none()
    {
        p.original_class_id = Some(s.class_id);
        if let Some(name) = class_names::class_name(s.class_id) {
            crate::game_loop::helpers::set_player_var(
                ctx.world,
                oid,
                data::model::ORIGINAL_CLASS_VAR,
                name,
            );
        }
    }
    // Ertheias can only be female.
    if class_names::class_race(new_class) == Some(ERTHEIA)
        && class_names::class_race(s.class_id) != Some(ERTHEIA)
        && let Some(p) = ctx
            .world
            .objects
            .get_component_mut::<data::model::Player>(&oid)
    {
        p.is_female = true;
    }
    // `setPlayerClass`, then the dual slot or the base class follows.
    subclass::set_class_id(ctx.world, oid, new_class);
    ctx.clean_skills_upon_awakening();
    ctx.add_race_skills();
    let removed = ctx
        .world
        .cfg
        .character
        .hardin_removed_skills
        .get(&new_class)
        .cloned()
        .unwrap_or_default();
    // `removeSkill(skill)`: the effects stopped and the shortcuts gone too.
    for id in removed {
        ctx.remove_skill(id);
    }
    subclass::restore_dual_skills(ctx.world, oid);
    crate::game_loop::net::store_player_now(ctx.world, oid);
    crate::game_loop::character::player_info::broadcast_user_info(ctx.world, oid);
    ctx.send_skill_list();
    subclass::send_subjob_info(ctx.world, oid, network::enter_world::SUBJOB_CLASS_CHANGED);
    // `ExUserInfoInvenWeight`.
    let max_load = crate::game_loop::stats::weight::max_load(ctx.world, oid);
    if let Some(inv) = ctx
        .world
        .objects
        .get_component::<data::model::inventory::Inventory>(&oid)
    {
        let packet =
            network::enter_world::ex_user_info_inven_weight(oid, inv, &ctx.world.data, max_load);
        crate::game_loop::helpers::send_to_player(ctx.world, oid, packet);
    }
}

impl QuestScript for Hardin {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Hardin"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/TalkingIsland/Hardin"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HARDIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[HARDIN]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let s = state(ctx)?;
        Some(refusal(ctx, &s).unwrap_or("33870-01.html").to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let s = state(ctx)?;
        if let Some(page) = refusal(ctx, &s) {
            return Some(page.to_string());
        }
        if event == "list" {
            let mut rows = String::new();
            for c in offered_classes(ctx, &s) {
                let name = ctx.world.data.class_list.class_name(c).unwrap_or_default();
                rows.push_str(&format!(
                    "<button value=\"{name}\" action=\"bypass -h Script Hardin try_{c}\" \
                     width=\"200\" height=\"31\" back=\"L2UI_CT1.HtmlWnd_DF_Awake_Down\" \
                     fore=\"L2UI_CT1.HtmlWnd_DF_Awake\"><br1>"
                ));
            }
            rows.push_str("<br><br><br><br><br>");
            return Some(
                ctx.get_htm("33870-reawake_list.html")
                    .replace("%CLASS_LIST%", &rows),
            );
        }
        if event.contains("try") {
            // F94: only a class the list offers.
            let new_class = event.replace("try_", "").parse::<i32>().ok()?;
            if !offered_classes(ctx, &s).contains(&new_class) {
                return None;
            }
            reawaken(ctx, &s, new_class);
        }
        None
    }
}
