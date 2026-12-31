use super::guard::{self, Guard, OrReject};
use crate::game_loop::admin::lookup::target_player;
use crate::game_loop::combat::target;
use crate::game_loop::helpers;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::inventory::{Inventory, PaperdollSlot};
use data::model::{MAX_VITALITY_POINTS, MIN_VITALITY_POINTS, Player};
use network::server_packets::sm_ids;
use std::fmt::Write as _;

pub(super) fn admin_add_exp_sp(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let result = add_exp_sp(world, client_id, object_id, args);
    guard::finish(world, client_id, result);
}

fn add_exp_sp(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) -> Guard<()> {
    let target = target::current_player(world, object_id).or_sm(sm_ids::INVALID_TARGET)?;
    match (
        args.len(),
        helpers::nth_arg::<i64>(args, 0),
        helpers::nth_arg::<i64>(args, 1),
    ) {
        (2, Some(exp), Some(sp)) if exp != 0 || sp != 0 => {
            let name = helpers::player_name_or_empty(world, target);
            if let Some(tcid) = helpers::client_for_player(world, target) {
                helpers::send_message(
                    world,
                    tcid,
                    &format!("Admin is adding you {exp} xp and {sp} sp."),
                );
            }
            super::death::add_exp_and_sp(world, target, exp.to_f64(), sp.to_f64(), false);
            helpers::send_message(
                world,
                client_id,
                &format!("Added {exp} xp and {sp} sp to {name}."),
            );
        }
        (2, Some(_), Some(_)) => {}
        _ => helpers::send_message(world, client_id, "Usage: //add_exp_sp exp sp"),
    }
    admin_add_exp_sp_menu(world, client_id, object_id);
    Ok(())
}

pub(super) fn admin_remove_exp_sp(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) -> Guard<()> {
    let target = target::current_player(world, object_id).or_sm(sm_ids::INVALID_TARGET)?;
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

pub(super) fn admin_add_exp_sp_menu(world: &mut World, client_id: u32, object_id: i32) {
    let result = add_exp_sp_menu(world, client_id, object_id);
    guard::finish(world, client_id, result);
}

fn add_exp_sp_menu(world: &mut World, client_id: u32, object_id: i32) -> Guard<()> {
    let target = target::current_player(world, object_id).or_sm(sm_ids::INVALID_TARGET)?;
    let Some(p) = world.objects.get_component::<Player>(&target) else {
        return Ok(());
    };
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

pub(super) fn admin_change_level(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
    set: bool,
) {
    let target = target::current_player(world, object_id);
    if !set {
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
    // The top of the accepted range is not the cap: the level is still clamped
    // to `MAX_LEVEL - 1`.
    let max_level = i32::from(world.data.experience.max_level);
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

fn change_level(world: &mut World, target: i32, current: i32, new_level: i32) {
    let max_level = i32::from(world.data.experience.max_level);
    let new_level = new_level.clamp(1, max_level);
    // The exp is read for the level actually reached: the top of the range is
    // one above the cap and ends one exp point below that row.
    let exp = world
        .data
        .experience
        .exp_for_level(super::death::cap_level(world, new_level));
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.exp = exp;
    }
    super::death::add_level(world, target, current, new_level);
    super::death::notify_new_skills(world, target, current);
}

fn set_target_reputation(world: &mut World, client_id: u32, target: i32, value: i32) {
    let Some(old) = world
        .objects
        .get_component::<Player>(&target)
        .map(|p| p.reputation)
    else {
        return;
    };
    let value = value.min(world.cfg.pvp.max_reputation);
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Counter {
    Pk,
    Pvp,
    Fame,
}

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
            // Fame is clamped to the ceiling, but the messages print the number
            // typed.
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
        Counter::Fame => (
            format!("A GM changed your Fame points to {value}"),
            format!("{name}'s Fame changed to {value}"),
        ),
    };
    helpers::send_text(world, target, &to_player);
    helpers::send_message(world, client_id, &to_gm);
}

pub(super) fn admin_vitality(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    mode: &str,
    args: &[&str],
) {
    const ON: &str = "Vitality is enabled on the server.";

    if !world.cfg.character.enable_vitality {
        helpers::send_message(
            world,
            client_id,
            "Vitality is not enabled on the server! (EnableVitality = False) \
             Nothing was changed.",
        );
        return;
    }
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
    let to_target = match mode {
        "set" => format!("Admin set your Vitality points to {requested}"),
        "full" => "Admin completly recharged your Vitality".to_string(),
        _ => "Admin completly emptied your Vitality".to_string(),
    };
    helpers::send_text(world, target, &to_target);
    let after = crate::game_loop::character::vitality::vitality_points(world, target);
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
    if current.is_some_and(|(_, index)| index == 0) {
        if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
            p.original_class_id = None;
        }
        helpers::unset_player_var(world, target, data::model::ORIGINAL_CLASS_VAR);
    }
    if !crate::game_loop::character::subclass::set_class_id(world, target, class_id) {
        helpers::send_message(world, client_id, usage);
        return;
    }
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
    super::skills::strip_all_skills(world, target);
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

pub(super) fn admin_set_title(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let Some(title) = full.get(15..) else {
        helpers::send_message(world, client_id, "You need to specify the new title.");
        return;
    };
    let Some(target) = target::current_player(world, object_id) else {
        return;
    };
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        // A title over 21 characters keeps the first 20.
        p.title = data::model::player_title(title);
    }
    helpers::send_text(world, target, "Your title has been changed by a GM");
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
}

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

pub(super) fn admin_set_enchant(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    slot: PaperdollSlot,
    args: &[&str],
) {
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

fn target_or_self(world: &World, client_id: u32, object_id: i32) -> Option<i32> {
    match target::current(world, object_id) {
        None => Some(object_id),
        Some(t) if world.objects.has_component::<Player>(&t) => Some(t),
        Some(_) => {
            helpers::send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
            None
        }
    }
}

fn set_enchant(world: &mut World, client_id: u32, object_id: i32, slot: PaperdollSlot, ench: i32) {
    let Some(target) = target_or_self(world, client_id, object_id) else {
        return;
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
    let target_client = helpers::client_for_player(world, target).unwrap_or(0);
    crate::game_loop::items::reequip_at_enchant(world, target_client, target, item_oid, value);
    // The re-equip does not revoke the old level's charm skills when the new
    // level's ids differ.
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

pub(super) fn admin_setsubclass(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    use crate::game_loop::character::subclass::{AddError, add_subclass};

    let target = target_player(world, object_id);
    let Some(class_id) = helpers::nth_arg::<i32>(args, 0) else {
        let listing = world
            .objects
            .get_component::<Player>(&target)
            .map_or_default(|p| {
                let mut s = format!(
                    "Base class {} (index 0){}",
                    p.base_class_id,
                    if p.class_index == 0 { " [active]" } else { "" }
                );
                for sub in &p.subclasses {
                    let _ = write!(
                        s,
                        "\nSubclass {} (index {}, level {}){}",
                        sub.class_id,
                        sub.class_index,
                        sub.level,
                        if p.class_index == sub.class_index {
                            " [active]"
                        } else {
                            ""
                        }
                    );
                }
                s
            });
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
            helpers::send_message(world, client_id, "No free subclass slots.");
        }
        Err(AddError::AlreadyHave) => {
            helpers::send_message(world, client_id, "That class is already held.");
        }
        Err(AddError::UnknownClass) => helpers::send_message(
            world,
            client_id,
            &format!("Class id {class_id} does not exist."),
        ),
    }
}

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

pub(super) fn admin_set_element(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    slot: PaperdollSlot,
    args: &[&str],
) {
    use data::model::stats::Element;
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
    let Some(target) = target_or_self(world, client_id, object_id) else {
        return;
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
        .map_or_else(|| "None".to_string(), |it| show(element, &it.attributes));
    crate::game_loop::items::attributes::refresh_gear_elements(world, target);
    let changes =
        crate::game_loop::character::inventory::modified_changes(world, target, &[item.object_id]);
    crate::game_loop::character::inventory::send_inventory_update(world, target, &changes);
    let item_name = world
        .data
        .item_data
        .get(item.item_id)
        .map_or_default(|t| t.name.clone());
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
