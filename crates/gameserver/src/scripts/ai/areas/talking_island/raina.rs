//! Raina AI — port of `dist/game/data/scripts/ai/areas/TalkingIsland/Raina/`.
//! The Subclass/Dual Class Master in Talking Island village: adds, replaces
//! and changes subclasses, gives an awakened Ertheia a dual class, reawakens a
//! dual class, and (with `AltDualClassWithoutQuest`) upgrades a subclass to
//! the dual class.
//!
//! The pages list classes as `<fstring p1="ask" p2="reply">`, which the client
//! turns into `menu_select?ask=…&reply=…`; those land in [`Raina::on_menu_select`].
//!
//! F91: Java checks a menu's gates (transformed, summon, race, quest, levels,
//! inventory, certificate) only when it opens the class list, and the steps
//! behind it take whatever `ask`/`reply` the client sends. Adding a subclass
//! (`ask=1`) then skipped the quest and level-75 gates, and replacing or
//! changing one (`ask=4`, `ask=9`) took any class id at all, an awakened or
//! Ertheia class included. Each step here re-runs its menu's gates, and a
//! replacement class must be one the menu would have listed.
//!
//! F92: Java's replace and change menus list the dual class's slot too, and
//! replacing it there (`modifySubClass(…, false)`) turns the dual class into
//! an ordinary subclass, though the page says dual classes can't be reset.
//! The port lists and takes only the ordinary subclass slots.

use crate::game_loop::character::subclass;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use data::model::class_names;
use network::server_packets::{self, SmParam, sm_ids};

const RAINA: i32 = 33491;

// Items
const SUBCLASS_CERTIFICATE: i32 = 30433;
const CHAOS_POMANDER: i32 = 37375;
const ADENA: i32 = 57;

/// `SocialAction.LEVEL_UP`.
const LEVEL_UP: i32 = 2122;

const ERTHEIA: i32 = 6;
const KAMAEL: i32 = 5;

/// `PlayerClass.OVERLORD` (the Earth Bender here), `WARSMITH`: never offered as subclasses.
const NEVER_SUBCLASSED: [i32; 2] = [51, 57];
const MALE_SOULBREAKER: i32 = 128;
const FEMALE_SOULBREAKER: i32 = 129;
const INSPECTOR: i32 = 135;

/// `subclassSetMap`: a class's sister classes, which it may not take.
const SUBCLASS_SETS: [&[i32]; 5] = [
    &[6, 5, 20, 33], // Dark Avenger, Paladin, Temple Knight, Shillien Knight
    &[8, 36, 23],    // Treasure Hunter, Abyss Walker, Plains Walker
    &[9, 24, 37],    // Hawkeye, Silver Ranger, Phantom Ranger
    &[14, 28, 41],   // Warlock, Elemental Summoner, Phantom Summoner
    &[12, 27, 40],   // Sorcerer, Spellsinger, Spellhowler
];

/// `classCloak` / `powerItem`, by awakened group.
const CLASS_ITEMS: [(&str, i32, i32); 8] = [
    ("SIXTH_SIGEL_GROUP", 30310, 32264),
    ("SIXTH_TIR_GROUP", 30311, 32265),
    ("SIXTH_OTHEL_GROUP", 30312, 32266),
    ("SIXTH_YR_GROUP", 30313, 32267),
    ("SIXTH_FEOH_GROUP", 30314, 32268),
    ("SIXTH_WYNN_GROUP", 30315, 32269),
    ("SIXTH_IS_GROUP", 30316, 32270),
    ("SIXTH_EOLH_GROUP", 30317, 32271),
];

/// `dualClassList`: the awakened classes a dual class may be, less the ones
/// this server retired (all of Iss and Aeore, and the Kamael classes).
const DUAL_CLASS_LIST: [i32; 22] = [
    148, 149, 150, 151, // Sigel
    152, 153, 154, 155, // Tyrr
    158, 159, 160, 161, // Othell
    162, 163, 164, // Yul
    166, 167, 168, 169, // Feoh
    176, 177, 178, // Wynn
];

/// `REAWAKEN_PRICE`, by level from 85 (the last entry for 94 and above).
const REAWAKEN_PRICE: [i64; 10] = [
    100_000_000,
    90_000_000,
    80_000_000,
    70_000_000,
    60_000_000,
    50_000_000,
    40_000_000,
    30_000_000,
    20_000_000,
    10_000_000,
];

/// `11170000 + classId`: the class's name NpcString.
const CLASS_NAME_NPC_STRING: i32 = 11_170_000;

pub struct Raina;

impl QuestScript for Raina {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Raina"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/TalkingIsland/Raina"
    }
    fn start_npcs(&self) -> &[i32] {
        &[RAINA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[RAINA]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[RAINA]
    }
    fn menu_select_npcs(&self) -> &[i32] {
        &[RAINA]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(if ctx.world.cfg.character.alt_dual_class_without_quest {
            "addDualClassWithoutQuest.html".to_string()
        } else {
            "33491.html".to_string()
        })
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "33491-01.html"
            | "33491-02.html"
            | "33491-03.html"
            | "33491-04.html"
            | "33491-05.html"
            | "reawakenCancel.html" => Some(event.to_string()),
            "freeClassChange" => {
                if let Some(page) = free_change_gate(ctx) {
                    return Some(page.to_string());
                }
                let rows = free_change_rows(ctx);
                send_page(ctx, "freeClassChange.html", &[("%classList%", rows)]);
                None
            }
            "addSubclass" => {
                if let Some(page) = add_gate(ctx) {
                    return Some(page.to_string());
                }
                let subs = available_subclasses(ctx);
                if !subs.is_empty() {
                    send_page(
                        ctx,
                        "subclassList.html",
                        &[("%subclassList%", class_rows(&subs, 0))],
                    );
                }
                None
            }
            "removeSubclass" => {
                if let Some(page) = remove_gate(ctx) {
                    return Some(page.to_string());
                }
                let rows = slot_rows(ctx, 2);
                send_page(ctx, "subclassRemoveList.html", &[("%removeList%", rows)]);
                None
            }
            "changeSubclass" => {
                if let Some(page) = change_gate(ctx) {
                    return Some(page.to_string());
                }
                let rows = slot_rows(ctx, 7);
                send_page(ctx, "subclassChangeList.html", &[("%removeList%", rows)]);
                None
            }
            "ertheiaDualClass" => Some(
                if ertheia_dual_ok(ctx) {
                    "addDualClassErtheia.html"
                } else {
                    "addDualClassErtheiaFailed.html"
                }
                .to_string(),
            ),
            "reawakenDualclass" => {
                if ctx.is_transformed() {
                    return Some("noTransform.html".into());
                }
                if ctx.has_summon() {
                    return Some("noSummon.html".into());
                }
                if !reawaken_ok(ctx) || ctx.player_level() < 85 {
                    return Some("reawakenNoDual.html".into());
                }
                if !ctx.is_inventory_under(0.8, true) || ctx.weight_penalty() >= 2 {
                    return Some("inventoryLimit.html".into());
                }
                let price = reawaken_price(ctx).to_string();
                send_page(ctx, "reawaken.html", &[("%price%", price)]);
                None
            }
            "reawakenDualclassConfirm" => {
                if ctx.is_transformed() {
                    return Some("noTransform.html".into());
                }
                if ctx.has_summon() {
                    return Some("noSummon.html".into());
                }
                if !reawaken_ok(ctx) {
                    return Some("reawakenNoDual.html".into());
                }
                if !can_pay_reawaken(ctx) {
                    let price = reawaken_price(ctx).to_string();
                    send_page(ctx, "reawakenNoFee.html", &[("%price%", price)]);
                } else {
                    send_page(ctx, "reawakenList.html", &[]);
                }
                None
            }
            "upgradeSubClassToDualClass" => {
                if !ctx.world.cfg.character.alt_dual_class_without_quest {
                    return None;
                }
                if ctx.is_transformed() {
                    return Some("noTransform.html".into());
                }
                if ctx.has_summon() {
                    return Some("noSummon.html".into());
                }
                if ctx.player_race() == ERTHEIA {
                    return Some("noErtheia.html".into());
                }
                if !ctx.is_inventory_under(0.9, true) || ctx.weight_penalty() >= 2 {
                    return Some("inventoryLimit.html".into());
                }
                let (has_dual, on_sub) = player_flags(ctx);
                if has_dual || !on_sub || ctx.player_level() < 80 {
                    return Some("addDualClassWithoutQuestFailed.html".into());
                }
                upgrade_to_dual(ctx);
                None
            }
            _ => {
                if let Some(new_class) = event.strip_prefix("freeClassChange_") {
                    if let Some(page) = free_change_gate(ctx) {
                        return Some(page.to_string());
                    }
                    let new_class = new_class.parse::<i32>().ok()?;
                    if !free_changes(ctx).contains(&new_class) {
                        return None;
                    }
                    free_change(ctx, new_class);
                    return Some("freeClassChangeDone.html".into());
                }
                if let Some(group) = event.strip_prefix("addDualClass_") {
                    if !ertheia_dual_ok(ctx) {
                        return Some("addDualClassErtheiaFailed.html".into());
                    }
                    let rows = dual_class_rows(ctx, Some(group), 6);
                    send_page(
                        ctx,
                        "addDualClassErtheiaList.html",
                        &[("%dualclassList%", rows)],
                    );
                } else if let Some(group) = event.strip_prefix("reawaken_") {
                    let rows = dual_class_rows(ctx, Some(group), 5);
                    send_page(ctx, "reawakenClassList.html", &[("%dualclassList%", rows)]);
                }
                None
            }
        }
    }

    fn on_menu_select(&self, ctx: &mut QuestCtx, ask: i32, reply: i32) {
        match ask {
            // Add subclass: confirm, then add.
            0 | 1 => {
                if add_gate(ctx).is_some() || !is_valid_new_subclass(ctx, reply) {
                    return;
                }
                if ask == 0 {
                    let row = class_rows(&[reply], 1);
                    send_page(ctx, "addConfirm.html", &[("%confirmButton%", row)]);
                    return;
                }
                let total = subclass_count(ctx);
                if subclass::add_subclass_at(ctx.world, ctx.player, reply, total + 1, false)
                    .is_err()
                {
                    return;
                }
                subclass::set_active_class(ctx.world, ctx.player, total + 1);
                subclass::send_subjob_info(
                    ctx.world,
                    ctx.player,
                    network::enter_world::SUBJOB_NEW_SLOT_USED,
                );
                ctx.send_sm(sm_ids::THE_NEW_SUBCLASS_HAS_BEEN_ADDED);
                send_page(ctx, "addSuccess.html", &[]);
            }
            // Replace a subclass: the class list, confirm, replace.
            2..=4 => {
                if remove_gate(ctx).is_some() {
                    return;
                }
                replace_step(ctx, ask - 2, reply, false);
            }
            // Change a subclass, keeping its level: the same three steps.
            7..=9 => {
                if change_gate(ctx).is_some() {
                    return;
                }
                replace_step(ctx, ask - 7, reply, true);
            }
            // Reawaken the dual class.
            5 => {
                if ctx.is_transformed() || ctx.has_summon() || !reawaken_ok(ctx) {
                    return;
                }
                if !dual_classes(ctx, None).contains(&reply) {
                    return;
                }
                if !can_pay_reawaken(ctx) {
                    let price = reawaken_price(ctx).to_string();
                    send_page(ctx, "reawakenNoFee.html", &[("%price%", price)]);
                    return;
                }
                // Java takes the fee and the cloak before `modifySubClass` and
                // keeps them when it fails; here they go once it succeeded.
                let price = reawaken_price(ctx);
                let cloak = cloak_id(ctx);
                let index = current_index(ctx);
                if subclass::modify_subclass(ctx.world, ctx.player, index, reply, true) {
                    ctx.take_items(ADENA, price);
                    ctx.take_items(cloak, 1);
                    after_replace(ctx);
                    subclass::send_subjob_info(
                        ctx.world,
                        ctx.player,
                        network::enter_world::SUBJOB_CLASS_CHANGED,
                    );
                    send_page(ctx, "reawakenSuccess.html", &[]);
                    refresh_dual_skills(ctx);
                    // `giveItems(player, getCloakId(player), 1)`: the cloak of
                    // the class just taken.
                    let new_cloak = cloak_id(ctx);
                    ctx.give_items(new_cloak, 1);
                    ctx.take_items(CHAOS_POMANDER, -1);
                    ctx.give_items(CHAOS_POMANDER, 2);
                }
            }
            // An Ertheia's dual class.
            6 => {
                // Java re-checks only the dual class and the quest here, so a
                // typed `ask=6` gave any character an awakened dual class. The
                // menu's whole gate runs again: an awakened Ertheia of 85+.
                if ctx.is_transformed() || ctx.has_summon() || !ertheia_dual_ok(ctx) {
                    return;
                }
                if !dual_classes(ctx, None).contains(&reply) {
                    return;
                }
                let total = subclass_count(ctx);
                if subclass::add_subclass_at(ctx.world, ctx.player, reply, total + 1, true).is_ok()
                {
                    subclass::set_active_class(ctx.world, ctx.player, total + 1);
                    subclass::send_subjob_info(
                        ctx.world,
                        ctx.player,
                        network::enter_world::SUBJOB_NEW_SLOT_USED,
                    );
                    ctx.send_sm(sm_ids::THE_NEW_SUBCLASS_HAS_BEEN_ADDED);
                    send_page(ctx, "addSuccess.html", &[]);
                    refresh_dual_skills(ctx);
                    let power = power_item_id(ctx);
                    ctx.give_items(power, 1);
                    ctx.take_items(CHAOS_POMANDER, -1);
                    ctx.give_items(CHAOS_POMANDER, 2);
                }
            }
            _ => {}
        }
    }
}

/// The replace (`keep_progress` false) and change (true) menus' three steps:
/// 0 lists the classes for the picked slot, 1 confirms the picked class, 2
/// replaces the slot.
fn replace_step(ctx: &mut QuestCtx, step: i32, reply: i32, keep_progress: bool) {
    let (list_ask, confirm_ask) = if keep_progress { (8, 9) } else { (3, 4) };
    let key = format!("SUBCLASS_INDEX_{}", ctx.player);
    match step {
        0 => {
            let subs = available_subclasses(ctx);
            if subs.is_empty() {
                return;
            }
            ctx.set_npc_var_int(&key, reply);
            let page = if keep_progress {
                "changeSubclassList.html"
            } else {
                "removeSubclassList.html"
            };
            send_page(
                ctx,
                page,
                &[("%subclassList%", class_rows(&subs, list_ask))],
            );
        }
        1 => {
            if slot_index(ctx, &key).is_none() || !is_valid_new_subclass(ctx, reply) {
                return;
            }
            let row = class_rows(&[reply], confirm_ask);
            send_page(ctx, "addConfirm2.html", &[("%confirmButton%", row)]);
        }
        _ => {
            let Some(index) = slot_index(ctx, &key) else {
                return;
            };
            if !is_valid_new_subclass(ctx, reply) {
                return;
            }
            let old = ctx
                .world
                .objects
                .get_component::<data::model::Player>(&ctx.player)
                .and_then(|p| {
                    p.live_subclasses()
                        .into_iter()
                        .find(|s| s.class_index == index)
                });
            let Some(old) = old else {
                return;
            };
            if !subclass::modify_subclass(ctx.world, ctx.player, index, reply, false) {
                return;
            }
            after_replace(ctx);
            if keep_progress {
                // The change menu asks for a Subclass Certificate and Java
                // never takes it; the change costs one here.
                ctx.take_items(SUBCLASS_CERTIFICATE, 1);
                subclass::carry_progress(ctx.world, ctx.player, old.level, old.exp);
            }
            subclass::send_subjob_info(
                ctx.world,
                ctx.player,
                network::enter_world::SUBJOB_CLASS_CHANGED,
            );
            send_page(ctx, "addSuccess.html", &[]);
            ctx.send_sm(sm_ids::THE_NEW_SUBCLASS_HAS_BEEN_ADDED);
        }
    }
}

/// `abortCast()`, `stopAllEffects…()`, `stopCubics()` after a replace;
/// `modify_subclass` already stopped the cast and the buffs.
fn after_replace(ctx: &mut QuestCtx) {
    crate::game_loop::skills::cubic::stop_cubics(ctx.world, ctx.player);
}

/// `cleanSkillUponAwakening`, `restoreDualSkills`, `AcquireSkillList`,
/// `sendSkillList`.
fn refresh_dual_skills(ctx: &mut QuestCtx) {
    ctx.clean_skills_upon_awakening();
    subclass::restore_dual_skills(ctx.world, ctx.player);
    subclass::send_acquire_skill_list(ctx.world, ctx.player);
    ctx.send_skill_list();
}

/// `upgradeSubClassToDualClass`: the active subclass becomes the dual class.
pub(in crate::scripts) fn upgrade_to_dual(ctx: &mut QuestCtx) {
    let class_id = ctx.player_class_id();
    if let Some(p) = ctx
        .world
        .objects
        .get_component_mut::<data::model::Player>(&ctx.player)
    {
        let index = p.class_index;
        if let Some(s) = p.subclasses.iter_mut().find(|s| s.class_index == index) {
            s.dual = true;
        }
    }
    let msg = server_packets::system_message_with(
        sm_ids::SUBCLASS_S1_HAS_BEEN_UPGRADED_TO_DUEL_CLASS_S2_CONGRATULATIONS,
        &[SmParam::ClassId(class_id), SmParam::ClassId(class_id)],
    );
    crate::game_loop::helpers::send_to_player(ctx.world, ctx.player, msg);
    subclass::send_subjob_info(
        ctx.world,
        ctx.player,
        network::enter_world::SUBJOB_CLASS_CHANGED,
    );
    ctx.broadcast_social_action(LEVEL_UP);
}

// --- free class change ------------------------------------------------------

// Not in Java: this server retired its support classes. A character who still
// has one may leave it, once per class slot, for a class of the same line and
// transfer. The change is spent by itself: the new class is not a retired one.

/// The free change's refusals.
fn free_change_gate(ctx: &QuestCtx) -> Option<&'static str> {
    if ctx.is_transformed() {
        Some("noTransform.html")
    } else if ctx.has_summon() {
        Some("noSummon.html")
    } else if free_changes(ctx).is_empty() {
        Some("freeClassChangeNo.html")
    } else if crate::game_loop::olympiad::matches::in_match(ctx.world, ctx.player)
        || ctx
            .world
            .olympiad
            .nobles
            .get(&ctx.player)
            .is_some_and(|n| n.comp_done > 0)
    {
        Some("freeClassChangeOlympiad.html")
    } else {
        None
    }
}

/// The classes on offer: none the character already has in another slot.
fn free_changes(ctx: &QuestCtx) -> Vec<i32> {
    let held: Vec<i32> = ctx
        .world
        .objects
        .get_component::<data::model::Player>(&ctx.player)
        .map(|p| {
            p.subclasses
                .iter()
                .map(|s| s.class_id)
                .chain([p.base_class_id])
                .collect()
        })
        .unwrap_or_default();
    class_names::free_change_classes(ctx.player_class_id())
        .into_iter()
        .filter(|&c| {
            !held.iter().any(|&h| {
                class_names::equals_or_child_of(h, c) || class_names::equals_or_child_of(c, h)
            })
        })
        .collect()
}

fn free_change_rows(ctx: &QuestCtx) -> String {
    class_name_rows(ctx, free_changes(ctx), |c| {
        format!("Script Raina freeClassChange_{c}")
    })
}

fn skill_book(ctx: &QuestCtx) -> data::model::components::skills::SkillBook {
    let book = ctx.world.objects.get_component(&ctx.player);
    book.cloned().unwrap_or_default()
}

/// The change: the class, then the skills only the old class taught go, and
/// the SP they cost comes back.
fn free_change(ctx: &mut QuestCtx, new_class: i32) {
    let old_class = ctx.player_class_id();
    let awakened = ctx.is_in_category("SIXTH_CLASS_GROUP");
    let before = skill_book(ctx).0;
    ctx.set_class_id(new_class);
    if awakened {
        ctx.clean_skills_upon_awakening();
        ctx.add_race_skills();
    } else {
        let trees = &ctx.world.data.skill_trees;
        let taught = |class_id: i32| -> rustc_hash::FxHashSet<i32> {
            trees
                .complete_entries(class_id)
                .iter()
                .map(|e| e.skill_id)
                .collect()
        };
        let (old, new) = (taught(old_class), taught(new_class));
        for id in old.difference(&new) {
            ctx.remove_skill(*id);
        }
    }
    let kept = skill_book(ctx).0;
    let refund: i64 = {
        let entries = ctx.world.data.skill_trees.complete_entries(old_class);
        before
            .iter()
            .filter(|(id, _)| !kept.contains_key(id))
            .flat_map(|(&id, &level)| {
                entries
                    .iter()
                    .filter(move |e| e.skill_id == id && e.skill_level <= level)
            })
            .map(|e| e.level_up_sp)
            .sum()
    };
    if refund > 0 {
        // Straight to the SP: `addExpAndSp` would also touch the exp and level.
        let ceiling = ctx.world.cfg.character.sp_ceiling();
        if let Some(p) = ctx
            .world
            .objects
            .get_component_mut::<data::model::Player>(&ctx.player)
        {
            p.sp = p.sp.saturating_add(refund).min(ceiling.max(p.sp));
        }
        crate::game_loop::helpers::send_sm_to_player(
            ctx.world,
            ctx.player,
            sm_ids::YOU_HAVE_ACQUIRED_S1_SP,
            &[SmParam::Long(refund)],
        );
    }
    after_replace(ctx);
    subclass::restore_dual_skills(ctx.world, ctx.player);
    ctx.send_skill_list();
    crate::game_loop::character::player_info::broadcast_user_info(ctx.world, ctx.player);
}

// --- gates ------------------------------------------------------------------

/// The `addSubclass` menu's refusals, in Java's order.
fn add_gate(ctx: &QuestCtx) -> Option<&'static str> {
    if ctx.is_transformed() {
        Some("noTransform.html")
    } else if ctx.has_summon() {
        Some("noSummon.html")
    } else if ctx.player_race() == ERTHEIA {
        Some("noErtheia.html")
    } else if !have_done_quest(ctx, false) {
        Some("noQuest.html")
    } else if !all_subclasses_leveled(ctx)
        || subclass_count(ctx) >= ctx.world.cfg.character.max_subclass
    {
        Some("addFailed.html")
    } else if !ctx.is_inventory_under(0.9, true) || ctx.weight_penalty() >= 2 {
        Some("inventoryLimit.html")
    } else {
        None
    }
}

/// The `removeSubclass` menu's refusals.
fn remove_gate(ctx: &QuestCtx) -> Option<&'static str> {
    if ctx.is_transformed() {
        Some("noTransform.html")
    } else if ctx.has_summon() {
        Some("noSummon.html")
    } else if ctx.player_race() == ERTHEIA {
        Some("noErtheia.html")
    } else if !ctx.is_inventory_under(0.9, true) || ctx.weight_penalty() >= 2 {
        Some("inventoryLimit.html")
    } else if subclass_count(ctx) == 0 {
        Some("noSubChange.html")
    } else {
        None
    }
}

/// The `changeSubclass` menu's refusals.
fn change_gate(ctx: &QuestCtx) -> Option<&'static str> {
    if ctx.is_transformed() {
        Some("noTransform.html")
    } else if ctx.has_summon() {
        Some("noSummon.html")
    } else if ctx.player_race() == ERTHEIA {
        Some("noErtheia.html")
    } else if !ctx.is_inventory_under(0.8, true) || ctx.weight_penalty() >= 2 {
        Some("inventoryLimit.html")
    } else if subclass_count(ctx) == 0 {
        Some("noSubChange.html")
    } else if !ctx.owns_at_least_one_item(&[SUBCLASS_CERTIFICATE]) {
        Some("noCertificate.html")
    } else {
        None
    }
}

/// `ertheiaDualClass`'s gate: an awakened Ertheia of 85+, without a dual
/// class, with Q10472 done.
fn ertheia_dual_ok(ctx: &QuestCtx) -> bool {
    let (has_dual, _) = player_flags(ctx);
    ctx.player_race() == ERTHEIA
        && ctx.player_level() >= 85
        && ctx.is_in_category("SIXTH_CLASS_GROUP")
        && !has_dual
        && have_done_quest(ctx, true)
}

/// `hasDualClass() && isDualClassActive() && isAwakenedClass()`.
fn reawaken_ok(ctx: &QuestCtx) -> bool {
    ctx.world
        .objects
        .get_component::<data::model::Player>(&ctx.player)
        .is_some_and(|p| p.has_dual_class() && p.is_dual_class_active())
        && ctx.is_in_category("SIXTH_CLASS_GROUP")
}

fn can_pay_reawaken(ctx: &QuestCtx) -> bool {
    ctx.quest_items_count(ADENA) >= reawaken_price(ctx)
        && ctx.owns_at_least_one_item(&[cloak_id(ctx)])
}

fn reawaken_price(ctx: &QuestCtx) -> i64 {
    let level = ctx.player_level();
    let index = if level > 94 {
        REAWAKEN_PRICE.len() - 1
    } else {
        (level - 85).clamp(0, REAWAKEN_PRICE.len() as i32 - 1) as usize
    };
    REAWAKEN_PRICE[index]
}

/// `haveDoneQuest`: Q10385 (Q10472 for an Ertheia) completed, or
/// `AltSubClassWithoutQuests`.
fn have_done_quest(ctx: &QuestCtx, ertheia: bool) -> bool {
    let quest = if ertheia {
        crate::scripts::quests::q10472_winds_of_fate_encroaching_shadows::QUEST_NAME
    } else {
        crate::scripts::quests::q10385_red_thread_of_fate::QUEST_NAME
    };
    ctx.other_quest_completed(quest) || ctx.world.cfg.character.alt_sub_class_without_quests
}

/// `hasAllSubclassLeveled`: every subclass at 75 or above.
fn all_subclasses_leveled(ctx: &QuestCtx) -> bool {
    ctx.world
        .objects
        .get_component::<data::model::Player>(&ctx.player)
        .is_none_or(|p| p.live_subclasses().iter().all(|s| s.level >= 75))
}

// --- class lists ------------------------------------------------------------

fn player_flags(ctx: &QuestCtx) -> (bool, bool) {
    ctx.world
        .objects
        .get_component::<data::model::Player>(&ctx.player)
        .map_or((false, false), |p| {
            (p.has_dual_class(), p.is_subclass_active())
        })
}

fn subclass_count(ctx: &QuestCtx) -> i32 {
    ctx.world
        .objects
        .get_component::<data::model::Player>(&ctx.player)
        .map_or(0, |p| p.subclasses.len() as i32)
}

fn current_index(ctx: &QuestCtx) -> i32 {
    ctx.world
        .objects
        .get_component::<data::model::Player>(&ctx.player)
        .map_or(0, |p| p.class_index)
}

/// The slot index stored by the list step, if it names a held slot.
fn slot_index(ctx: &QuestCtx, key: &str) -> Option<i32> {
    let held = ctx
        .world
        .objects
        .get_component::<data::model::npc::Npc>(&ctx.npc)
        .and_then(|n| n.vars.get(key).copied())?;
    ctx.world
        .objects
        .get_component::<data::model::Player>(&ctx.player)
        .filter(|p| {
            p.subclasses
                .iter()
                .any(|s| s.class_index == held && !s.dual)
        })
        .map(|_| held)
}

/// `getSubclasses(player, classId)`: the third-class set less the class
/// itself, Ertheia classes, other races' Kamael classes, the wrong-gender
/// Soulbreaker, the Inspector before slot 2 reaches 75, the class's sister
/// classes and anything the current class descends from.
fn subclasses_for(ctx: &QuestCtx, class_id: i32) -> Vec<i32> {
    let cats = &ctx.world.data.categories;
    if !cats.contains("THIRD_CLASS_GROUP", class_id)
        && !cats.contains("FOURTH_CLASS_GROUP", class_id)
    {
        return Vec::new();
    }
    let Some(p) = ctx
        .world
        .objects
        .get_component::<data::model::Player>(&ctx.player)
    else {
        return Vec::new();
    };
    let race = p.race;
    let female = p.is_female;
    let slot2_75 = p
        .live_subclasses()
        .iter()
        .any(|s| s.class_index == 2 && s.level >= 75);
    let current = p.class_id;
    let sisters = SUBCLASS_SETS
        .iter()
        .find(|set| set.contains(&class_id))
        .copied()
        .unwrap_or(&[]);
    class_names::all_class_ids()
        .filter(|&c| cats.contains("THIRD_CLASS_GROUP", c) && !NEVER_SUBCLASSED.contains(&c))
        .filter(|&c| c != class_id && !class_names::is_retired(c))
        .filter(|&c| {
            let r = class_names::class_race(c).unwrap_or(-1);
            r != ERTHEIA && !(r == KAMAEL && race != KAMAEL)
        })
        .filter(|&c| {
            race != KAMAEL
                || !((female && c == MALE_SOULBREAKER)
                    || (!female && c == FEMALE_SOULBREAKER)
                    || (c == INSPECTOR && !slot2_75))
        })
        .filter(|c| !sisters.contains(c))
        .filter(|&c| !class_names::equals_or_child_of(current, c))
        .collect()
}

/// The base class, or its second-class ancestor once it has advanced past it.
///
/// Java steps up one parent only, which lands an awakened base on its
/// third-class parent: that class is in no sister set, so the base's own
/// sister classes were offered. The walk goes on up to the second class.
fn base_for_subclassing(ctx: &QuestCtx) -> i32 {
    let mut base = ctx
        .world
        .objects
        .get_component::<data::model::Player>(&ctx.player)
        .map_or(0, |p| p.base_class_id);
    let cats = &ctx.world.data.categories;
    while [
        "FOURTH_CLASS_GROUP",
        "FIFTH_CLASS_GROUP",
        "SIXTH_CLASS_GROUP",
    ]
    .iter()
    .any(|c| cats.contains(c, base))
    {
        match class_names::class_parent(base) {
            Some(parent) => base = parent,
            None => break,
        }
    }
    base
}

/// `getAvailableSubClasses`: [`subclasses_for`] the base, less every class a
/// held subclass is or descends from.
fn available_subclasses(ctx: &QuestCtx) -> Vec<i32> {
    let held: Vec<i32> = ctx
        .world
        .objects
        .get_component::<data::model::Player>(&ctx.player)
        .map(|p| p.subclasses.iter().map(|s| s.class_id).collect())
        .unwrap_or_default();
    subclasses_for(ctx, base_for_subclassing(ctx))
        .into_iter()
        .filter(|&c| !held.iter().any(|&h| class_names::equals_or_child_of(h, c)))
        .collect()
}

/// `isValidNewSubClass`.
fn is_valid_new_subclass(ctx: &QuestCtx, class_id: i32) -> bool {
    available_subclasses(ctx).contains(&class_id)
}

/// `getDualClasses(player, cType)`: the list less the base and current class,
/// filtered to the group when one is named.
fn dual_classes(ctx: &QuestCtx, group: Option<&str>) -> Vec<i32> {
    let (base, current) = ctx
        .world
        .objects
        .get_component::<data::model::Player>(&ctx.player)
        .map_or((-1, -1), |p| (p.base_class_id, p.class_id));
    DUAL_CLASS_LIST
        .iter()
        .copied()
        .filter(|&c| c != base && c != current)
        .filter(|&c| group.is_none_or(|g| ctx.world.data.categories.contains(g, c)))
        .collect()
}

fn cloak_id(ctx: &QuestCtx) -> i32 {
    CLASS_ITEMS
        .iter()
        .find(|(g, _, _)| ctx.is_in_category(g))
        .map_or(0, |&(_, cloak, _)| cloak)
}

fn power_item_id(ctx: &QuestCtx) -> i32 {
    CLASS_ITEMS
        .iter()
        .find(|(g, _, _)| ctx.is_in_category(g))
        .map_or(0, |&(_, _, power)| power)
}

// --- pages ------------------------------------------------------------------

/// `<fstring p1="ask" p2="classId">11170000+classId</fstring>` per class.
fn class_rows(classes: &[i32], ask: i32) -> String {
    classes
        .iter()
        .map(|&c| {
            format!(
                "<fstring p1=\"{ask}\" p2=\"{c}\">{}</fstring>",
                CLASS_NAME_NPC_STRING + c
            )
        })
        .collect()
}

/// One row per held ordinary subclass slot, keyed by its index (F92).
fn slot_rows(ctx: &QuestCtx, ask: i32) -> String {
    ctx.world
        .objects
        .get_component::<data::model::Player>(&ctx.player)
        .map(|p| {
            p.subclasses
                .iter()
                .filter(|s| !s.dual)
                .map(|s| {
                    format!(
                        "<fstring p1=\"{ask}\" p2=\"{}\">{}</fstring>",
                        s.class_index,
                        CLASS_NAME_NPC_STRING + s.class_id
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// One awakened-look button per dual class, `menu_select?ask=<ask>`.
fn dual_class_rows(ctx: &QuestCtx, group: Option<&str>, ask: i32) -> String {
    class_name_rows(ctx, dual_classes(ctx, group), |c| {
        format!("menu_select?ask={ask}&reply={c}")
    })
}

/// One awakened-look button per class, each with its own bypass.
fn class_name_rows(ctx: &QuestCtx, classes: Vec<i32>, bypass: impl Fn(i32) -> String) -> String {
    classes
        .into_iter()
        .map(|c| {
            let name = ctx.world.data.class_list.class_name(c).unwrap_or_default();
            format!(
                "<button value=\"{name}\" action=\"bypass -h {}\" width=\"200\" height=\"31\" \
                 back=\"L2UI_CT1.HtmlWnd_DF_Awake_Down\" fore=\"L2UI_CT1.HtmlWnd_DF_Awake\"><br>",
                bypass(c)
            )
        })
        .collect()
}

/// `getNpcHtmlMessage(…)` with its replacements, sent.
fn send_page(ctx: &mut QuestCtx, file: &str, replacements: &[(&str, String)]) {
    let mut html = ctx.get_htm(file);
    if html.is_empty() {
        return;
    }
    for (from, to) in replacements {
        html = html.replace(from, to);
    }
    let packet = server_packets::npc_html_message(ctx.npc, &html);
    crate::game_loop::helpers::send_to_player(ctx.world, ctx.player, packet);
}
