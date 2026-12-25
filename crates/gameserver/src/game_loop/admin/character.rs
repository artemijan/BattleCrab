//! Character-editing commands — the `AdminEditChar` / `AdminExpSp` /
//! `AdminLevel` / `AdminEnchant` family that mutates a player's progression,
//! integer fields, appearance, and equipment enchant levels.

use super::guard::{self, Guard, OrReject};
use crate::game_loop::admin::lookup::target_player;
use crate::game_loop::combat::target;
use crate::game_loop::helpers;
use crate::game_loop::world::World;
use data::model::inventory::{Inventory, PaperdollSlot};
use data::model::{MAX_VITALITY_POINTS, MIN_VITALITY_POINTS, Player};
use network::server_packets::sm_ids;

/// `AdminExpSp`'s `//add_exp_sp <exp> <sp>` — grant exp+sp to the **targeted
/// player**, driving the level-up path. Faithful to Java `AdminExpSp`: a
/// player target is required (no self-fallback — target yourself to self-grant),
/// the target is told "Admin is adding you …", and the exp/sp menu is refreshed
/// afterwards (Java's trailing `addExpSp(activeChar)`, run for every invocation).
pub(super) fn admin_add_exp_sp(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let result = add_exp_sp(world, client_id, object_id, args);
    guard::finish(world, client_id, result);
}

fn add_exp_sp(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) -> Guard<()> {
    // Java `adminAddExpSp`: the target must be a player, else INVALID_TARGET.
    let target = target::current_player(world, object_id).or_sm(sm_ids::INVALID_TARGET)?;
    // Exactly two numeric tokens, else the usage hint (Java: `countTokens() != 2`
    // or a parse failure returns false → "Usage" sysmessage).
    match (
        args.len(),
        helpers::nth_arg::<i64>(args, 0),
        helpers::nth_arg::<i64>(args, 1),
    ) {
        // Java only applies + messages when at least one value is non-zero.
        (2, Some(exp), Some(sp)) if exp != 0 || sp != 0 => {
            let name = helpers::player_name_or_empty(world, target);
            if let Some(tcid) = helpers::client_for_player(world, target) {
                helpers::send_message(
                    world,
                    tcid,
                    &format!("Admin is adding you {exp} xp and {sp} sp."),
                );
            }
            // `AdminEditChar` uses the no-bonus overload.
            super::death::add_exp_and_sp(world, target, exp as f64, sp as f64, false);
            helpers::send_message(
                world,
                client_id,
                &format!("Added {exp} xp and {sp} sp to {name}."),
            );
        }
        (2, Some(_), Some(_)) => {} // both zero: Java no-ops the grant, still refreshes the menu.
        _ => helpers::send_message(world, client_id, "Usage: //add_exp_sp exp sp"),
    }
    admin_add_exp_sp_menu(world, client_id, object_id);
    Ok(())
}

/// `AdminExpSp`'s `//remove_exp_sp <exp> <sp>` — subtract exp+sp from the
/// **targeted player**, deleveling as needed. The mirror of [`admin_add_exp_sp`]
/// (player target required, target notified, menu refreshed).
pub(super) fn admin_remove_exp_sp(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) {
    let result = remove_exp_sp(world, client_id, object_id, args);
    guard::finish(world, client_id, result);
}

fn remove_exp_sp(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) -> Guard<()> {
    let target = target::current_player(world, object_id).or_sm(sm_ids::INVALID_TARGET)?;
    // Java reads the sp with `Integer.parseInt` here (the add reads a long).
    match (
        args.len(),
        helpers::nth_arg::<i64>(args, 0),
        helpers::nth_arg::<i32>(args, 1).map(i64::from),
    ) {
        (2, Some(exp), Some(sp)) if exp != 0 || sp != 0 => {
            let name = helpers::player_name_or_empty(world, target);
            if let Some(tcid) = helpers::client_for_player(world, target) {
                helpers::send_message(
                    world,
                    tcid,
                    &format!("Admin is removing you {exp} xp and {sp} sp."),
                );
            }
            super::death::remove_exp_and_sp(world, target, exp, sp, true);
            helpers::send_message(
                world,
                client_id,
                &format!("Removed {exp} xp and {sp} sp from {name}."),
            );
        }
        (2, Some(_), Some(_)) => {}
        _ => helpers::send_message(world, client_id, "Usage: //remove_exp_sp exp sp"),
    }
    admin_add_exp_sp_menu(world, client_id, object_id);
    Ok(())
}

/// `AdminExpSp`'s `addExpSp` (the `//add_exp_sp_to_character` command and the
/// trailing menu refresh after every add/remove): open `expsp.htm` for the
/// targeted player through `NpcHtmlMessage(0, 1)` — the item id 1 keeps the
/// window up when its Add/Remove/Set-Level buttons fire. Java requires a player
/// target, else `INVALID_TARGET`.
///
/// Java's `startsWith("admin_add_exp_sp")` also catches
/// `admin_add_exp_sp_to_character`, so opening the menu first prints "Usage:
/// //add_exp_sp exp sp" (and a missing target three lines: `INVALID_TARGET`,
/// the usage, `INVALID_TARGET`). J, fixed: the menu opens without the usage
/// line, and every refusal here is a single `INVALID_TARGET`.
pub(super) fn admin_add_exp_sp_menu(world: &mut World, client_id: u32, object_id: i32) {
    let result = add_exp_sp_menu(world, client_id, object_id);
    guard::finish(world, client_id, result);
}

fn add_exp_sp_menu(world: &mut World, client_id: u32, object_id: i32) -> Guard<()> {
    let target = target::current_player(world, object_id).or_sm(sm_ids::INVALID_TARGET)?;
    let Some(p) = world.objects.get_component::<Player>(&target) else {
        return Ok(());
    };
    // `ClassListData.getClass(…).getClassName()`.
    let r: Vec<(&str, String)> = vec![
        ("name", p.name.clone()),
        ("level", p.level.to_string()),
        ("xp", p.exp.to_string()),
        ("sp", p.sp.to_string()),
        (
            "class",
            super::editchar::find::class_name(world, p.class_id),
        ),
    ];
    super::menu::show_admin_html_replace(world, client_id, "expsp.htm", &r);
    Ok(())
}

/// `AdminLevel`'s `//add_level <n>` / `//set_level <n>`.
///
/// `//add_level` acts on a targeted player and is silent without one (Java
/// also takes a pet; Left); a bad number is "Wrong Number Format".
/// `//set_level` needs a player target (`THAT_IS_AN_INCORRECT_TARGET`), takes
/// a level in `1..=max` ("You must specify level between 1 and N." for
/// anything else, a missing value included), reports "Removed N exp." /
/// "Added N exp.", and refills HP/MP/CP.
pub(super) fn admin_change_level(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
    set: bool,
) {
    let target = target::current_player(world, object_id);
    if !set {
        // `if (target playable) addLevel(Byte.parseByte(val))`: no target is
        // silent before the number is even read. A pet goes through
        // `PetStat.addLevel`, a servitor through its `SummonStat`'s
        // `PlayableStat.addLevel`.
        let summon = target::current(world, object_id)
            .filter(|&t| crate::game_loop::servitor::owner_of(world, t).is_some());
        if target.is_none() && summon.is_none() {
            return;
        }
        let Some(value) = helpers::nth_arg::<i8>(args, 0) else {
            helpers::send_message(world, client_id, "Wrong Number Format");
            return;
        };
        if let Some(summon) = summon {
            if let Some(owner) = crate::game_loop::servitor::owner_of(world, summon) {
                if world
                    .objects
                    .has_component::<data::model::components::summons::PetOf>(&summon)
                {
                    crate::game_loop::servitor::admin_add_pet_level(
                        world,
                        owner,
                        summon,
                        i32::from(value),
                    );
                } else {
                    crate::game_loop::servitor::admin_add_servitor_level(
                        world,
                        owner,
                        summon,
                        i32::from(value),
                    );
                }
            }
            return;
        }
        let Some(target) = target else { return };
        let Some(current) = world
            .objects
            .get_component::<Player>(&target)
            .map(|p| p.level)
        else {
            return;
        };
        change_level(world, target, current, current + i32::from(value));
        return;
    }
    let Some(target) = target else {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::THAT_IS_AN_INCORRECT_TARGET);
        return;
    };
    let Some(current) = world
        .objects
        .get_component::<Player>(&target)
        .map(|p| p.level)
    else {
        return;
    };
    // `AdminLevel`'s own ceiling for `//set_level`: the experience table's
    // `MAX_LEVEL`, lowered to `MaxSubclassLevel` while a subclass is active.
    // It is the accept *range*, not the cap — a value inside it is still put
    // through `setLevel`, which clamps at `MAX_LEVEL - 1`, so typing the top
    // of the range lands one below it.
    let max_level = world.data.experience.max_level as i32;
    let max_level = if world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.class_index != 0)
        && world.cfg.character.max_subclass_level < max_level
    {
        world.cfg.character.max_subclass_level
    } else {
        max_level
    };
    // `Byte.parseByte`, then the range.
    let Some(value) = helpers::nth_arg::<i8>(args, 0)
        .map(i32::from)
        .filter(|v| (1..=max_level).contains(v))
    else {
        helpers::send_message(
            world,
            client_id,
            &format!("You must specify level between 1 and {max_level}."),
        );
        return;
    };
    let p_xp = world
        .objects
        .get_component::<Player>(&target)
        .map_or(0, |p| p.exp);
    let t_xp = world.data.experience.exp_for_level(value);
    change_level(world, target, current, value);
    if p_xp > t_xp {
        helpers::send_message(world, client_id, &format!("Removed {} exp.", p_xp - t_xp));
    } else if p_xp < t_xp {
        helpers::send_message(world, client_id, &format!("Added {} exp.", t_xp - p_xp));
    }
    super::vitals::heal_creature(world, target);
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
}

/// Move a player from `current` to `new_level` (clamped to the reachable
/// range) with the exp set to that level's threshold.
fn change_level(world: &mut World, target: i32, current: i32, new_level: i32) {
    let max_level = world.data.experience.max_level as i32;
    let new_level = new_level.clamp(1, max_level);
    // Set exp to the level's threshold so the exp bar and future exp math stay
    // consistent (Java `PlayerStat.setLevel` → `setExp(getExpForLevel(level))`).
    // The threshold is read for the level `setLevel` will actually settle on:
    // the top of the accept range is one above the reachable cap, and Java
    // ends up one exp point below that row rather than on it (its `//set_level`
    // routes the difference through `addExpAndSp`, which caps there).
    let exp = world
        .data
        .experience
        .exp_for_level(super::death::cap_level(world, new_level));
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.exp = exp;
    }
    super::death::add_level(world, target, current, new_level);
    // Java's `//set_level` goes through `addExpAndSp`, so `addExp`'s notice
    // follows a level gained here too.
    super::death::notify_new_skills(world, target, current);
}

/// `AdminEditChar.setTargetReputation`: clamp to `MaxReputation`, set, tell
/// the player and the GM. A non-player target is silently ignored.
fn set_target_reputation(world: &mut World, client_id: u32, target: i32, value: i32) {
    let Some(old) = world
        .objects
        .get_component::<Player>(&target)
        .map(|p| p.reputation)
    else {
        return;
    };
    let value = value.min(world.cfg.pvp.max_reputation);
    // `Player.setReputation` already announces a change; Java's handler then
    // sends the same line again, so a changed value read twice (J, fixed:
    // once). An unchanged value is announced by the handler alone.
    crate::game_loop::combat::pvp::set_reputation(world, target, value);
    if old == value {
        helpers::send_sm_to_player(
            world,
            target,
            sm_ids::YOUR_REPUTATION_HAS_BEEN_CHANGED_TO_S1,
            &[network::server_packets::SmParam::Int(value)],
        );
    }
    let name = helpers::player_name_or_empty(world, target);
    helpers::send_message(
        world,
        client_id,
        &format!("Successfully Changed karma for {name} from ({old}) to ({value})."),
    );
}

/// `//setreputation <n>` — Java's try/catch answers the usage line for a bad
/// number and for no target at all (the null target throws inside it).
pub(super) fn admin_setreputation(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) {
    let usage = "Usage: //setreputation <new_reputation_value>";
    let (Some(value), Some(target)) = (
        args.first().and_then(|a| a.parse::<i32>().ok()),
        target::current(world, object_id),
    ) else {
        helpers::send_message(world, client_id, usage);
        return;
    };
    set_target_reputation(world, client_id, target, value);
}

/// `//nokarma` — a negative reputation on the targeted player back to 0.
pub(super) fn admin_nokarma(world: &mut World, client_id: u32, object_id: i32) {
    let Some(target) = target::current_player(world, object_id) else {
        helpers::send_message(world, client_id, "You must target a player.");
        return;
    };
    if world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.reputation < 0)
    {
        set_target_reputation(world, client_id, target, 0);
    }
}

/// The PK / PvP / Fame counters `//setpk`, `//setpvp` and `//setfame` write.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Counter {
    Pk,
    Pvp,
    Fame,
}

/// `//setpk <n>`, `//setpvp <n>`, `//setfame <n>` on the targeted player.
///
/// The gates are Java's, which differ per command: `//setfame` first needs the
/// fame system on; `//setpk` tests `target.isPlayer()` without a null check,
/// so no target at all lands in the catch (the usage line) while the other
/// two answer `INVALID_TARGET`.
pub(super) fn admin_set_counter(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    counter: Counter,
    args: &[&str],
) {
    if counter == Counter::Fame && !world.cfg.character.enable_fame_system {
        helpers::send_message(
            world,
            client_id,
            "Fame system is not enabled on the server!",
        );
        return;
    }
    let usage = match counter {
        Counter::Pk => "Usage: //setpk <pk_count>",
        Counter::Pvp => "Usage: //setpvp <pvp_count>",
        Counter::Fame => "Usage: //setfame <new_fame_value>",
    };
    let Some(value) = args.first().and_then(|a| a.parse::<i32>().ok()) else {
        helpers::send_message(world, client_id, usage);
        return;
    };
    let target = target::current(world, object_id);
    if target.is_none() && counter == Counter::Pk {
        helpers::send_message(world, client_id, usage);
        return;
    }
    let Some(target) = target.filter(|t| world.objects.has_component::<Player>(t)) else {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let fame_ceiling = world.cfg.character.max_personal_fame_points.max(0);
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        match counter {
            Counter::Pk => p.pk_kills = value,
            Counter::Pvp => p.pvp_kills = value,
            // `Player.setFame` clamps to `MaxPersonalFamePoints`; Java's
            // messages still print the number typed.
            Counter::Fame => p.fame = value.clamp(0, fame_ceiling),
        }
    }
    if counter == Counter::Pvp {
        crate::game_loop::combat::pvp::update_pvp_title_and_color(world, target, false);
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
    let name = helpers::player_name_or_empty(world, target);
    let (to_player, to_gm) = match counter {
        Counter::Pk => (
            format!("A GM changed your PK count to {value}"),
            format!("{name}'s PK count changed to {value}"),
        ),
        Counter::Pvp => (
            format!("A GM changed your PVP count to {value}"),
            format!("{name}'s PVP count changed to {value}"),
        ),
        // J, fixed: Java tells the player "your Reputation points" here, a
        // copy of the `//setreputation` line; it is the fame that changed.
        Counter::Fame => (
            format!("A GM changed your Fame points to {value}"),
            format!("{name}'s Fame changed to {value}"),
        ),
    };
    helpers::send_text(world, target, &to_player);
    helpers::send_message(world, client_id, &to_gm);
}

/// `AdminVitality`'s `//set_vitality <n>` / `//full_vitality` / `//empty_vitality`
/// / `//get_vitality` — read or set the *targeted player's* vitality points
/// (Java requires a player target). Java passes `quiet = true` to
/// `setVitalityPoints`, so the player gets the gauge update and the UserInfo
/// broadcast but none of the "your vitality has increased/decreased" lines.
///
/// **Deliberate deviation, at operator request (GitHub #8):** Java's
/// `AdminVitality` is *silent on success* — only `//get_vitality` prints
/// anything, so "Vit Set" and "Vit Max" giving no feedback is reference-server
/// behaviour and is indistinguishable, from the GM's side, from a command that
/// did nothing at all. Every arm here now answers the GM with the state of the
/// system (on/off) **and** the outcome — the pool before and after, or the
/// reason nothing moved. Nothing the *target* sees changes; this is GM-facing
/// chat only.
pub(super) fn admin_vitality(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    mode: &str,
    args: &[&str],
) {
    // Java's first gate, ahead of the target check: `if (!Config.ENABLE_VITALITY)
    // { sendSysMessage("Vitality is not enabled on the server!"); return false; }`.
    // Inert on this dist (`EnableVitality = True`), but a server that turns it
    // off should say so rather than silently set a pool nothing reads.
    if !world.cfg.character.enable_vitality {
        helpers::send_message(
            world,
            client_id,
            "Vitality is not enabled on the server! (EnableVitality = False) \
             Nothing was changed.",
        );
        return;
    }
    // Every arm below leads with this, so the GM can always tell a refusal
    // apart from a command that ran and had nothing to do.
    const ON: &str = "Vitality is enabled on the server.";
    let Some(target) = target::current_player(world, object_id) else {
        helpers::send_message(
            world,
            client_id,
            &format!("{ON} Target not found or not a player - nothing was changed."),
        );
        return;
    };
    let name = helpers::player_name_or_empty(world, target);
    let before = crate::game_loop::character::vitality::vitality_points(world, target);
    // What each mode asks for, before the pool's own 0..=140000 clamp.
    let requested = match mode {
        "get" => {
            helpers::send_message(
                world,
                client_id,
                &format!("{ON} Player vitality points: {before} (target: {name})"),
            );
            return;
        }
        "set" => {
            let Some(value) = helpers::nth_arg::<i32>(args, 0) else {
                helpers::send_message(
                    world,
                    client_id,
                    &format!("{ON} Incorrect vitality - nothing was changed."),
                );
                return;
            };
            value
        }
        "full" => MAX_VITALITY_POINTS,
        "empty" => MIN_VITALITY_POINTS,
        _ => return,
    };
    let changed =
        crate::game_loop::character::vitality::set_vitality_points(world, target, requested, true);
    // Java's line to the target (its spelling).
    let to_target = match mode {
        "set" => format!("Admin set your Vitality points to {requested}"),
        "full" => "Admin completly recharged your Vitality".to_string(),
        _ => "Admin completly emptied your Vitality".to_string(),
    };
    helpers::send_text(world, target, &to_target);
    let after = crate::game_loop::character::vitality::vitality_points(world, target);
    // A `set` outside 0..=140000 still succeeds — the pool clamps it — so say
    // so rather than let the GM read the difference as a failure.
    let clamped = if requested == after {
        String::new()
    } else {
        format!(" (requested {requested}, clamped to the 0..{MAX_VITALITY_POINTS} range)")
    };
    let outcome = if changed {
        format!("vitality set to {after}, was {before}{clamped}")
    } else {
        format!("vitality already {after} - nothing changed{clamped}")
    };
    helpers::send_message(world, client_id, &format!("{ON} {name}: {outcome}."));
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
}

/// `//setclass <id>` (`substring(15).trim()`): a bare command opens the class
/// picker; a non-number, an unknown id or the class the player already has is
/// the usage line; no player target is silent.
///
/// Java then fixes a Kamael's or an Ertheia's sex for the class, stops every
/// effect, removes *every* skill (stored), and re-runs `rewardSkills`.
pub(super) fn admin_setclass(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let usage = "Usage: //setclass <valid_new_classid>";
    let Some(raw) = args.first() else {
        super::menu::show_admin_html(world, client_id, "setclass/human_fighter.htm");
        return;
    };
    let Ok(class_id) = raw.parse::<i32>() else {
        helpers::send_message(world, client_id, usage);
        return;
    };
    let Some(target) = target::current_player(world, object_id) else {
        return;
    };
    let current = world
        .objects
        .get_component::<Player>(&target)
        .map(|p| (p.class_id, p.class_index));
    if world.data.player_templates.get(class_id).is_none()
        || current.is_some_and(|(c, _)| c == class_id)
    {
        helpers::send_message(world, client_id, usage);
        return;
    }
    // A new class on the base class reverts Hardin's re-awakening
    // (`resetOriginalClass`).
    if current.is_some_and(|(_, index)| index == 0) {
        if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
            p.original_class_id = None;
        }
        helpers::unset_player_var(world, target, data::model::ORIGINAL_CLASS_VAR);
    }
    // Routed through the shared occupation-change mechanic, which sets the
    // active class on whichever slot is standing (base or subclass).
    if !crate::game_loop::character::subclass::set_class_id(world, target, class_id) {
        helpers::send_message(world, client_id, usage);
        return;
    }
    // "Sex checks": a Kamael class is male or female by id; an Ertheia is
    // always female.
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        match data::enums::Race::from_ordinal(p.race) {
            Some(data::enums::Race::Kamael) => match class_id {
                123 | 125 | 127 | 128 | 131 | 132 | 157 => p.is_female = false,
                124 | 126 | 129 | 130 | 133 | 134 | 165 => p.is_female = true,
                _ => {}
            },
            Some(data::enums::Race::Ertheia) => p.is_female = true,
            _ => {}
        }
    }
    // `stopAllEffectsWithoutExclusions`, then `removeSkill(oldSkill, true,
    // true)` on every skill — the class's, the learned ones and the clan's
    // (the awakening clean-up and race-tree adds before it are removed by the
    // same loop) — then `rewardSkills()` and `store()`.
    crate::game_loop::skills::effects::expire_buffs_where(world, target, |_, _| true);
    if let Some(book) = world
        .objects
        .get_component_mut::<data::model::components::skills::SkillBook>(&target)
    {
        book.0.clear();
    }
    crate::game_loop::clans::remove_clan_skills_from_member(world, target);
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, target);
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
    crate::game_loop::death::reward_skills(world, target);
    super::skills::refresh_skill_list(world, target);
    crate::game_loop::net::store_player_now(world, target);
    let class_name = world
        .data
        .class_list
        .class_name(class_id)
        .map_or_else(|| class_id.to_string(), str::to_string);
    helpers::send_text(
        world,
        target,
        &format!("A GM changed your class to {class_name}."),
    );
    let name = helpers::player_name_or_empty(world, target);
    helpers::send_message(world, client_id, &format!("{name} is a {class_name}."));
}

/// `//settitle <text>` (`substring(15)`, spaces kept) on the targeted player;
/// no player target is silent.
pub(super) fn admin_set_title(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let Some(title) = full.get(15..) else {
        helpers::send_message(world, client_id, "You need to specify the new title.");
        return;
    };
    let Some(target) = target::current_player(world, object_id) else {
        return;
    };
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        // `setTitle`: over 21 characters keeps the first 20.
        p.title = data::model::player_title(title);
    }
    helpers::send_text(world, target, "Your title has been changed by a GM");
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
}

/// `//setcolor` / `//settcolor <hex>` (`Integer.decode("0x" + val)`) — the
/// targeted player's name / title colour. No player target is silent; a bad
/// colour is "You need to specify a valid new color.".
pub(super) fn admin_set_color(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    full: &str,
    title: bool,
) {
    let bad = "You need to specify a valid new color.";
    let Some(val) = full.get(if title { 16 } else { 15 }..) else {
        helpers::send_message(world, client_id, bad);
        return;
    };
    let Some(target) = target::current_player(world, object_id) else {
        return;
    };
    let Some(color) = i64::from_str_radix(val, 16)
        .ok()
        .and_then(|c| i32::try_from(c).ok())
    else {
        helpers::send_message(world, client_id, bad);
        return;
    };
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        if title {
            p.title_color = color;
        } else {
            p.name_color = color;
        }
    }
    helpers::send_text(
        world,
        target,
        if title {
            "Your title color has been changed by a GM"
        } else {
            "Your name color has been changed by a GM"
        },
    );
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
}

/// `//setsex` — flip the targeted player's gender; no player target is
/// silent, and only the player is told.
pub(super) fn admin_set_sex(world: &mut World, object_id: i32) {
    let Some(target) = target::current_player(world, object_id) else {
        return;
    };
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.is_female = !p.is_female;
    }
    helpers::send_text(world, target, "Your gender has been changed by a GM");
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
}

/// `AdminEnchant`'s per-slot `//set<slot> <value>` — set the enchant level of
/// the item equipped in `slot` on the target (no target: the GM; a target that
/// is not a player: `INVALID_TARGET`), then always reopen `enchant.htm`.
/// Java's replies: "Please specify a new enchant value." (none), "Please
/// specify a valid new enchant value." (not a number), "You must set the
/// enchant level to be between 0-127."; an empty slot is silent. On a non-GM
/// target `OverEnchantProtection` caps the level at the category maximum with
/// "Maximum enchantment for … items is N.". The GM and the player are told
/// the old and new level.
pub(super) fn admin_set_enchant(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    slot: PaperdollSlot,
    args: &[&str],
) {
    // `Integer.parseInt(command.substring(12))`: the whole rest of the line.
    match args {
        [] => helpers::send_message(world, client_id, "Please specify a new enchant value."),
        [v] => match v.parse::<i32>() {
            Ok(value) if (0..=127).contains(&value) => {
                set_enchant(world, client_id, object_id, slot, value);
            }
            Ok(_) => helpers::send_message(
                world,
                client_id,
                "You must set the enchant level to be between 0-127.",
            ),
            Err(_) => helpers::send_message(
                world,
                client_id,
                "Please specify a valid new enchant value.",
            ),
        },
        _ => helpers::send_message(
            world,
            client_id,
            "Please specify a valid new enchant value.",
        ),
    }
    super::menu::show_admin_html(world, client_id, "enchant.htm");
}

/// `AdminEnchant.setEnchant`.
fn set_enchant(world: &mut World, client_id: u32, object_id: i32, slot: PaperdollSlot, ench: i32) {
    let target = match target::current(world, object_id) {
        None => object_id,
        Some(t) if world.objects.has_component::<Player>(&t) => t,
        Some(_) => {
            helpers::send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
            return;
        }
    };
    let worn = world
        .objects
        .get_component::<Inventory>(&target)
        .and_then(|inv| inv.paperdoll_item(slot))
        .map(|it| (it.object_id, it.item_id, it.enchant_level));
    let Some((item_oid, item_id, old_level)) = worn else {
        return;
    };
    let (item_name, type2) = world
        .data
        .item_data
        .get(item_id)
        .map_or((String::new(), 0), |t| (t.name.clone(), t.type2));
    let mut value = ench;
    let target_is_gm = world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.is_gm(&world.data));
    if world.cfg.character.over_enchant_protection && !target_is_gm {
        let e = &world.data.enchant;
        let (max, kind) = match type2 {
            data::item_data::TYPE2_WEAPON => (e.max_weapon_enchant, "weapon"),
            data::item_data::TYPE2_ACCESSORY => (e.max_accessory_enchant, "accessory"),
            _ => (e.max_armor_enchant, "armor"),
        };
        if value > max {
            helpers::send_message(
                world,
                client_id,
                &format!("Maximum enchantment for {kind} items is {max}."),
            );
            value = max;
        }
    }
    // Java takes the item off, sets the level and puts it back on.
    let target_client = helpers::client_for_player(world, target).unwrap_or(0);
    crate::game_loop::items::reequip_at_enchant(world, target_client, target, item_oid, value);
    // The charm skills of the old level, which the re-equip does not revoke
    // when the new level's ids differ.
    crate::game_loop::items::agathion::on_enchant_change(world, target, item_oid, old_level);
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
    let target_name = helpers::player_name_or_empty(world, target);
    helpers::send_message(
        world,
        client_id,
        &format!("Changed enchantment of {target_name}'s {item_name} from {old_level} to {value}."),
    );
    helpers::send_text(
        world,
        target,
        &format!(
            "Admin has changed the enchantment of your {item_name} from {old_level} to {value}."
        ),
    );
}

/// `//setsubclass <classId>` — add a subclass to the target (Java's
/// `AdminEditChar` opens a picker; the id form is what the GM panel bypasses
/// use). With no argument, lists the target's current slots.
pub(super) fn admin_setsubclass(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    use crate::game_loop::character::subclass::{AddError, add_subclass};

    let target = target_player(world, object_id);
    let Some(class_id) = helpers::nth_arg::<i32>(args, 0) else {
        let listing = world
            .objects
            .get_component::<Player>(&target)
            .map(|p| {
                let mut s = format!(
                    "Base class {} (index 0){}",
                    p.base_class_id,
                    if p.class_index == 0 { " [active]" } else { "" }
                );
                for sub in &p.subclasses {
                    s.push_str(&format!(
                        "\nSubclass {} (index {}, level {}){}",
                        sub.class_id,
                        sub.class_index,
                        sub.level,
                        if p.class_index == sub.class_index {
                            " [active]"
                        } else {
                            ""
                        }
                    ));
                }
                s
            })
            .unwrap_or_default();
        helpers::send_message(world, client_id, &listing);
        return;
    };

    match add_subclass(world, target, class_id) {
        Ok(index) => helpers::send_message(
            world,
            client_id,
            &format!("Added subclass {class_id} in slot {index}."),
        ),
        Err(AddError::SlotsFull) => {
            helpers::send_message(world, client_id, "No free subclass slots.")
        }
        Err(AddError::AlreadyHave) => {
            helpers::send_message(world, client_id, "That class is already held.")
        }
        Err(AddError::UnknownClass) => helpers::send_message(
            world,
            client_id,
            &format!("Class id {class_id} does not exist."),
        ),
    }
}

/// `//changesubclass <index>` — switch the target's active class (0 = base).
pub(super) fn admin_changesubclass(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) {
    let Some(index) = helpers::nth_arg::<i32>(args, 0) else {
        helpers::send_message(
            world,
            client_id,
            "Usage: //changesubclass <index> (0 = base class)",
        );
        return;
    };
    let target = target_player(world, object_id);
    if crate::game_loop::character::subclass::set_active_class(world, target, index) {
        helpers::send_message(
            world,
            client_id,
            &format!("Active class index is now {index}."),
        );
    } else {
        helpers::send_message(
            world,
            client_id,
            "No such subclass slot (or it is already active).",
        );
    }
}

/// `AdminElement`: `//setl<slot> <element> <0..450>` sets one element on the
/// target's worn item (`none` clears every element, a value of 0 the named
/// one), taking the item off and putting it back on around the change.
///
/// Fixed (F101): Java reads the new value back with
/// `getAttribute(type).toString()`, which throws once that element is gone
/// (a 0 value while others remain, or `none`); the change had been made, but
/// the GM got the usage line instead of the report. The report reads "None"
/// there.
pub(super) fn admin_set_element(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    slot: PaperdollSlot,
    args: &[&str],
) {
    use data::model::stats::Element;
    // `AttributeType.findByName`: any case, `NONE` included.
    let element = args.first().and_then(|name| {
        if name.eq_ignore_ascii_case("none") {
            Some(None)
        } else {
            Element::ALL
                .into_iter()
                .find(|el| format!("{el:?}").eq_ignore_ascii_case(name))
                .map(Some)
        }
    });
    let value = helpers::nth_arg::<i32>(args, 1);
    let (Some(element), Some(value)) = (element, value) else {
        helpers::send_message(
            world,
            client_id,
            "Usage: //setlh/setlc/setlg/setlb/setll/setlw/setls <element>[0-5] <value>[0-450]",
        );
        return;
    };
    if !(0..=450).contains(&value) {
        helpers::send_message(
            world,
            client_id,
            "Usage: //setlh/setlc/setlg/setlb/setll/setlw/setls <element> <value>[0-450]",
        );
        return;
    }
    let target = match target::current(world, object_id) {
        None => object_id,
        Some(t) if world.objects.has_component::<Player>(&t) => t,
        Some(_) => {
            helpers::send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
            return;
        }
    };
    let worn = world
        .objects
        .get_component::<Inventory>(&target)
        .and_then(|inv| inv.paperdoll_item(slot))
        .copied();
    let Some(item) = worn else {
        return;
    };
    let show = |el: Option<Element>, attrs: &data::model::attributes::ItemAttributes| {
        el.and_then(|el| {
            attrs
                .get(el)
                .map(|v| format!("{} +{v}", format!("{el:?}").to_uppercase()))
        })
        .unwrap_or_else(|| "None".to_string())
    };
    let old = show(element, &item.attributes);
    let target_client = helpers::client_for_player(world, target).unwrap_or(0);
    crate::game_loop::items::reequip_with(world, target_client, target, item.object_id, |inv| {
        if let Some(a) = inv.attributes_mut(item.object_id) {
            match element {
                None => a.clear(),
                Some(el) if value < 1 => a.remove(el),
                Some(el) => a.set(el, value),
            }
        }
    });
    let current = world
        .objects
        .get_component::<Inventory>(&target)
        .and_then(|inv| inv.by_object_id(item.object_id))
        .map(|it| show(element, &it.attributes))
        .unwrap_or_else(|| "None".to_string());
    crate::game_loop::items::attributes::refresh_gear_elements(world, target);
    let changes =
        crate::game_loop::character::inventory::modified_changes(world, target, &[item.object_id]);
    crate::game_loop::character::inventory::send_inventory_update(world, target, changes);
    let item_name = world
        .data
        .item_data
        .get(item.item_id)
        .map(|t| t.name.clone())
        .unwrap_or_default();
    let target_name = helpers::player_name_or_empty(world, target);
    helpers::send_message(
        world,
        client_id,
        &format!("Changed elemental power of {target_name}'s {item_name} from {old} to {current}."),
    );
    if target != object_id {
        let gm_name = helpers::player_name_or_empty(world, object_id);
        helpers::send_message(
            world,
            target_client,
            &format!(
                "{gm_name} has changed the elemental power of your {item_name} from {old} to {current}."
            ),
        );
    }
}
