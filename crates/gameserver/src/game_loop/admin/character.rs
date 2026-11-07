//! Character-editing commands: `AdminExpSp`, `AdminLevel`, `AdminVitality`,
//! `AdminEnchant`, and the `AdminEditChar` field, class and appearance
//! commands.

use crate::game_loop::admin::target_player;
use crate::game_loop::character::inventory;
use crate::game_loop::combat::target;
use crate::game_loop::helpers;
use crate::model::inventory::{Inventory, PaperdollSlot};
use crate::model::{MAX_VITALITY_POINTS, MIN_VITALITY_POINTS, Player};
use crate::network::server_packets::sm_ids;
use crate::world::World;

/// `AdminExpSp`: `//add_exp_sp <exp> <sp>`, `//remove_exp_sp <exp> <sp>` and
/// `//add_exp_sp_to_character`, for the targeted player. Every form ends on
/// `expsp.htm`.
///
/// Kept from Java:
/// - The values are the command past its 16th (remove: 19th) character, so
///   `//add_exp_sp_to_character` reads `_to_character`, fails and says the
///   usage line before its page.
/// - No player target is `INVALID_TARGET` and the usage line, then
///   `INVALID_TARGET` again from the page.
/// - Two zeros do nothing and say nothing. The removed SP is an `int`.
pub(super) fn admin_exp_sp(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    if full.starts_with("admin_add_exp_sp") {
        let ok = full
            .get(16..)
            .is_some_and(|v| change_exp_sp(world, client_id, object_id, v, true));
        if !ok {
            helpers::send_sys_message(world, client_id, "Usage: //add_exp_sp exp sp");
        }
    } else if full.starts_with("admin_remove_exp_sp") {
        let ok = full
            .get(19..)
            .is_some_and(|v| change_exp_sp(world, client_id, object_id, v, false));
        if !ok {
            helpers::send_sys_message(world, client_id, "Usage: //remove_exp_sp exp sp");
        }
    }
    exp_sp_page(world, client_id, object_id);
}

/// `adminAddExpSp` / `adminRemoveExpSP`: `false` is the usage line.
fn change_exp_sp(world: &mut World, client_id: u32, object_id: i32, val: &str, add: bool) -> bool {
    let Some(player) = target::current_player(world, object_id) else {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return false;
    };
    let tokens: Vec<&str> = val.split_whitespace().collect();
    if tokens.len() != 2 {
        return false;
    }
    let Ok(exp) = tokens[0].parse::<i64>() else {
        return false;
    };
    let sp = if add {
        tokens[1].parse::<i64>().ok()
    } else {
        tokens[1].parse::<i32>().ok().map(i64::from)
    };
    let Some(sp) = sp else {
        return false;
    };
    if exp == 0 && sp == 0 {
        return true;
    }
    let name = helpers::player_name_or_empty(world, player);
    let pcid = helpers::client_for_player(world, player);
    if add {
        if let Some(pcid) = pcid {
            helpers::send_message(
                world,
                pcid,
                &format!("Admin is adding you {exp} xp and {sp} sp."),
            );
        }
        super::death::add_exp_and_sp(world, player, exp as f64, sp as f64, false);
        helpers::send_sys_message(
            world,
            client_id,
            &format!("Added {exp} xp and {sp} sp to {name}."),
        );
    } else {
        if let Some(pcid) = pcid {
            helpers::send_message(
                world,
                pcid,
                &format!("Admin is removing you {exp} xp and {sp} sp."),
            );
        }
        super::death::remove_exp_and_sp(world, player, exp, sp);
        helpers::send_sys_message(
            world,
            client_id,
            &format!("Removed {exp} xp and {sp} sp from {name}."),
        );
    }
    true
}

/// `AdminExpSp.addExpSp`: `expsp.htm` for the targeted player, the class by
/// its `classList.xml` name.
fn exp_sp_page(world: &World, client_id: u32, object_id: i32) {
    let Some(player) = target::current_player(world, object_id) else {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let Some(p) = world.objects.get_component::<Player>(&player) else {
        return;
    };
    let r = [
        ("name", p.name.clone()),
        ("level", p.level.to_string()),
        ("xp", p.exp.to_string()),
        ("sp", p.sp.to_string()),
        (
            "class",
            world
                .data
                .class_list
                .name(p.class_id)
                .unwrap_or_default()
                .to_string(),
        ),
    ];
    super::menu::show_admin_html_replace(world, client_id, "expsp.htm", &r);
}

/// `AdminLevel`'s `//add_level <n>`: `addLevel` on the targeted playable.
///
/// Kept from Java: nothing without a playable target; a value that is no
/// number, or none, is "Wrong Number Format"; past the top level the
/// command does nothing (`PlayerStat.addLevel` refuses before the trim).
/// The port floors the level at 1, where Java would set zero or less. A
/// servitor has no level of its own in the port, so only players and pets
/// take it.
pub(super) fn admin_add_level(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let target = target::current(world, object_id);
    let Some(target) = target.filter(|t| {
        world.objects.has_component::<Player>(t)
            || world
                .objects
                .has_component::<crate::model::components::summons::PetOf>(t)
            || world
                .objects
                .has_component::<crate::model::components::summons::ServitorOf>(t)
    }) else {
        return;
    };
    let Some(value) = args.first().and_then(|v| v.parse::<i32>().ok()) else {
        helpers::send_sys_message(world, client_id, "Wrong Number Format");
        return;
    };
    if world.objects.has_component::<Player>(&target) {
        player_add_level(world, target, value);
    } else if world
        .objects
        .has_component::<crate::model::components::summons::PetOf>(&target)
        && let Some(owner) = world
            .objects
            .get_component::<crate::model::components::summons::ServitorOf>(&target)
            .map(|s| s.owner_object_id)
    {
        crate::game_loop::servitor::exp::add_pet_level(world, owner, target, value);
    }
}

/// `PlayerStat.addLevel(value)` through `PlayableStat.addLevel`: refused past
/// `MAX_LEVEL - 1`; the exp is put back inside the new level's row.
fn player_add_level(world: &mut World, player: i32, value: i32) {
    let max_level = world.data.experience.max_level as i32;
    let Some((level, exp)) = world
        .objects
        .get_component::<Player>(&player)
        .map(|p| (p.level, p.exp))
    else {
        return;
    };
    if level + value > max_level - 1 {
        return;
    }
    let new_level = (level + value).max(1);
    let table = &world.data.experience;
    if exp >= table.exp_for_level(new_level + 1) || table.exp_for_level(new_level) > exp {
        let synced = table.exp_for_level(new_level);
        if let Some(p) = world.objects.get_component_mut::<Player>(&player) {
            p.exp = synced;
        }
    }
    super::death::add_level(world, player, level, new_level);
}

/// `AdminLevel`'s `//set_level <n>`: the targeted player's exp is moved to
/// the level's row, then HP, MP and CP are full.
///
/// Kept from Java:
/// - No player target is `THAT_IS_AN_INCORRECT_TARGET`.
/// - The top is `MAX_LEVEL`, or `MaxSubclassLevel` on a subclass; the port
///   has no dual class to exempt.
/// - Going down sets the level first (the port's setter also recomputes the
///   maximum vitals and the skills, which Java reads live), then removes the
///   exp; going up adds
///   it, which stops one point short of the top row. Either way the GM is
///   told the amount, and an equal exp says nothing.
pub(super) fn admin_set_level(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some(player) = target::current_player(world, object_id) else {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::THAT_IS_AN_INCORRECT_TARGET);
        return;
    };
    let Some((class_index, p_xp)) = world
        .objects
        .get_component::<Player>(&player)
        .map(|p| (p.class_index, p.exp))
    else {
        return;
    };
    let mut max_level = world.data.experience.max_level as i32;
    if class_index != 0 && world.cfg.character.max_subclass_level < max_level {
        max_level = world.cfg.character.max_subclass_level;
    }
    let level = args
        .first()
        .and_then(|v| v.parse::<i32>().ok())
        .filter(|l| (1..=max_level).contains(l));
    let Some(level) = level else {
        helpers::send_sys_message(
            world,
            client_id,
            &format!("You must specify level between 1 and {max_level}."),
        );
        return;
    };
    let t_xp = world.data.experience.exp_for_level(level);
    if p_xp > t_xp {
        super::death::set_level(world, player, level);
        super::death::remove_exp_and_sp(world, player, p_xp - t_xp, 0);
        helpers::send_sys_message(world, client_id, &format!("Removed {} exp.", p_xp - t_xp));
    } else if p_xp < t_xp {
        super::death::add_exp_and_sp(world, player, (t_xp - p_xp) as f64, 0.0, false);
        helpers::send_sys_message(world, client_id, &format!("Added {} exp.", t_xp - p_xp));
    }
    super::vitals::heal_creature(world, player);
    crate::game_loop::character::player_info::broadcast_user_info(world, player);
}

/// The integer `Player` fields `//editchar` can set directly.
#[derive(Clone, Copy)]
pub(super) enum IntField {
    Reputation,
    Fame,
    Pk,
    Pvp,
}

impl IntField {
    fn label(self) -> &'static str {
        match self {
            IntField::Reputation => "Reputation",
            IntField::Fame => "Fame",
            IntField::Pk => "PK count",
            IntField::Pvp => "PvP count",
        }
    }
}

/// `//setreputation`/`//setfame`/`//setpk`/`//setpvp <n>` — set an integer field
/// on the target player (or self).
pub(super) fn set_int_field(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    field: IntField,
    args: &[&str],
) {
    let Some(value) = helpers::nth_arg::<i32>(args, 0) else {
        helpers::send_sys_message(
            world,
            client_id,
            &format!("Usage: //set{} <value>", field.label().to_lowercase()),
        );
        return;
    };
    set_field_value(world, client_id, object_id, field, value);
}

pub(super) fn set_field_value(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    field: IntField,
    value: i32,
) {
    let target = target_player(world, object_id);
    let fame_ceiling = world.cfg.character.max_personal_fame_points.max(0);
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        match field {
            IntField::Reputation => p.reputation = value,
            // Clamped like every other fame write (`Player.setFame`);
            // `//set fame` cannot exceed `MaxPersonalFamePoints` either.
            IntField::Fame => {
                p.fame = value.clamp(0, fame_ceiling);
            }
            IntField::Pk => p.pk_kills = value,
            IntField::Pvp => p.pvp_kills = value,
        }
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
    helpers::send_sys_message(
        world,
        client_id,
        &format!("{} set to {value}.", field.label()),
    );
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
/// reason nothing moved. The target hears Java's lines, and a `set` value
/// that is no number sets 0 as Java's does.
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
        helpers::send_sys_message(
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
        helpers::send_sys_message(
            world,
            client_id,
            &format!("{ON} Target not found or not a player - nothing was changed."),
        );
        return;
    };
    let name = helpers::player_name_or_empty(world, target);
    let before = crate::game_loop::character::vitality::vitality_points(world, target);
    // What each mode asks for, before the pool's own 0..=MAX_VITALITY_POINTS clamp.
    let requested = match mode {
        "get" => {
            helpers::send_sys_message(
                world,
                client_id,
                &format!("{ON} Player vitality points: {before} (target: {name})"),
            );
            return;
        }
        // Java's parse failure says "Incorrect vitality" and goes on with 0.
        "set" => helpers::nth_arg::<i32>(args, 0).unwrap_or_else(|| {
            helpers::send_sys_message(
                world,
                client_id,
                &format!("{ON} Incorrect vitality - setting 0."),
            );
            0
        }),
        "full" => MAX_VITALITY_POINTS,
        "empty" => MIN_VITALITY_POINTS,
        _ => return,
    };
    let changed =
        crate::game_loop::character::vitality::set_vitality_points(world, target, requested, true);
    let after = crate::game_loop::character::vitality::vitality_points(world, target);
    // A `set` outside 0..=MAX_VITALITY_POINTS still succeeds — the pool clamps it — so say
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
    helpers::send_sys_message(world, client_id, &format!("{ON} {name}: {outcome}."));
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
    // Java's lines to the target, the value as asked.
    let told = match mode {
        "set" => format!("Admin set your Vitality points to {requested}"),
        "full" => "Admin completly recharged your Vitality".to_string(),
        _ => "Admin completly emptied your Vitality".to_string(),
    };
    if let Some(tcid) = helpers::client_for_player(world, target) {
        helpers::send_message(world, tcid, &told);
    }
}

/// `AdminEditChar`'s `//setclass <id>` — change the target player's (or self's)
/// class. Reuses `set_level` at the current level to recompute vitals/stats and
/// grant the new class's skills, then rebroadcasts. With no argument, opens the
/// `setclass/` class-picker menu (Java's catch branch).
///
/// (A marker here claimed Java pruned the old class's skills. It does not:
/// `setClassId` → `rewardSkills` only ever *adds*, and its one removal path,
/// `checkPlayerSkills`, downgrades by **level**, never by class. That path is
/// already run via `set_level`. What was genuinely missing — dropping hennas
/// the new class may not wear — now happens in `subclass::set_class_id`.)
pub(super) fn admin_setclass(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    // Java: no (parseable) argument throws StringIndexOutOfBoundsException and
    // opens the class-picker menu instead of printing a usage line.
    let Some(class_id) = helpers::nth_arg::<i32>(args, 0) else {
        super::menu::show_admin_html(world, client_id, "setclass/human_fighter.htm");
        return;
    };
    if world.data.player_templates.get(class_id).is_none() {
        helpers::send_sys_message(
            world,
            client_id,
            &format!("Class id {class_id} does not exist."),
        );
        return;
    }
    let target = target_player(world, object_id);
    // Routed through the shared occupation-change mechanic. This used to set
    // `base_class_id` unconditionally, which — now that subclasses exist —
    // would rewrite the character's *base* class while standing on a subclass.
    if crate::game_loop::character::subclass::set_class_id(world, target, class_id) {
        helpers::send_sys_message(world, client_id, &format!("Class set to {class_id}."));
    } else {
        helpers::send_sys_message(
            world,
            client_id,
            &format!("Class id {class_id} does not exist."),
        );
    }
}

/// `//settitle <text>` — set the target player's title.
pub(super) fn admin_set_title(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let title = args.join(" ");
    let target = target_player(world, object_id);
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.title = title;
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
    helpers::send_sys_message(world, client_id, "Title changed.");
}

/// `//setcolor`/`//settcolor <hex>` — set the target player's name/title color.
pub(super) fn admin_set_color(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
    title: bool,
) {
    let Some(color) = args
        .first()
        .and_then(|s| i32::from_str_radix(s.trim_start_matches("0x"), 16).ok())
    else {
        helpers::send_sys_message(world, client_id, "Usage: //setcolor <hex, e.g. FF0000>");
        return;
    };
    let target = target_player(world, object_id);
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        if title {
            p.title_color = color;
        } else {
            p.name_color = color;
        }
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
    helpers::send_sys_message(world, client_id, "Color changed.");
}

/// `//setsex` — flip the target player's gender.
pub(super) fn admin_set_sex(world: &mut World, client_id: u32, object_id: i32) {
    let target = target_player(world, object_id);
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.is_female = !p.is_female;
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
    helpers::send_sys_message(world, client_id, "Gender flipped.");
}

/// `AdminEnchant`'s slot commands, by their six-character code.
const ENCHANT_SLOTS: [(&str, PaperdollSlot); 37] = {
    use PaperdollSlot::*;
    [
        ("seteh", Head),
        ("setec", Chest),
        ("seteg", Gloves),
        ("seteb", Feet),
        ("setel", Legs),
        ("setew", RHand),
        ("setes", LHand),
        ("setle", LEar),
        ("setre", REar),
        ("setlf", LFinger),
        ("setrf", RFinger),
        ("seten", Neck),
        ("setun", Under),
        ("setba", Cloak),
        ("setbe", Belt),
        ("seth1", Hair),
        ("seth2", Hair2),
        ("setbr", Brooch),
        ("setj1", BroochJewel1),
        ("setj2", BroochJewel2),
        ("setj3", BroochJewel3),
        ("setj4", BroochJewel4),
        ("setj5", BroochJewel5),
        ("setj6", BroochJewel6),
        ("setbt", RBracelet),
        ("setsb", LBracelet),
        ("seta1", Agathion1),
        ("seta2", Agathion2),
        ("seta3", Agathion3),
        ("seta4", Agathion4),
        ("seta5", Agathion5),
        ("sett1", Deco1),
        ("sett2", Deco2),
        ("sett3", Deco3),
        ("sett4", Deco4),
        ("sett5", Deco5),
        ("sett6", Deco6),
    ]
};

/// `AdminEnchant`: `//enchant`, `//agathion`, `//talisman` and `//jewels`
/// pages, and `//set<slot> <value>` for the item in that slot of the target
/// (or the GM, with no target).
///
/// Kept from Java:
/// - The value is the command past its 12th character: none at all is
///   "Auto-Set Enchant value to 0." and a zero, a trailing space alone is
///   "Please specify a valid new enchant value.", and 0..127 is the range.
/// - After a slot command the page is page 0, which shows nothing; only a
///   target that is not a player gets `INVALID_TARGET` from it.
/// - An empty slot, or one the item does not sit in itself (the legs of a
///   full body armour), says nothing.
/// - With `OverEnchantProtection`, a non-GM's value is cut to the weapon,
///   accessory or armour ceiling with a line saying so.
pub(super) fn admin_enchant(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let page = match full {
        "admin_enchant" => Some(1),
        "admin_agathion" => Some(2),
        "admin_talisman" => Some(3),
        "admin_jewels" => Some(4),
        _ => None,
    };
    if let Some(page) = page {
        enchant_page(world, client_id, object_id, page);
        return;
    }
    let slot = ENCHANT_SLOTS
        .iter()
        .find(|(code, _)| full.starts_with(&format!("admin_{code}")))
        .map(|(_, slot)| *slot);
    if let Some(slot) = slot {
        match full.get(12..).map(str::parse::<i32>) {
            None => {
                helpers::send_sys_message(world, client_id, "Auto-Set Enchant value to 0.");
                set_enchant(world, client_id, object_id, 0, slot);
            }
            Some(Ok(ench)) if (0..=127).contains(&ench) => {
                set_enchant(world, client_id, object_id, ench, slot)
            }
            Some(Ok(_)) => helpers::send_sys_message(
                world,
                client_id,
                "New enchant value can only be 0 - 127.",
            ),
            Some(Err(_)) => helpers::send_sys_message(
                world,
                client_id,
                "Please specify a valid new enchant value.",
            ),
        }
    }
    enchant_page(world, client_id, object_id, 0);
}

/// `getTarget() != null ? getTarget().asPlayer() : activeChar`: `None` for a
/// target that is not a player.
fn enchant_target(world: &World, object_id: i32) -> Option<i32> {
    match target::current(world, object_id) {
        None => Some(object_id),
        Some(t) => world.objects.has_component::<Player>(&t).then_some(t),
    }
}

/// `AdminEnchant.setEnchant`.
fn set_enchant(world: &mut World, client_id: u32, object_id: i32, ench: i32, slot: PaperdollSlot) {
    let Some(player) = enchant_target(world, object_id) else {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let Some((item_oid, item_id, cur)) = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| {
            let item = inv.paperdoll_item(slot)?;
            (inv.paperdoll_slot_of(item.object_id) == Some(slot as usize)).then_some((
                item.object_id,
                item.item_id,
                item.enchant_level,
            ))
        })
    else {
        return;
    };
    let template = world.data.item_data.get(item_id);
    let item_name = template.map(|t| t.name.clone()).unwrap_or_default();
    let mut enchant = ench;
    if world.cfg.character.over_enchant_protection && !helpers::is_gm(world, player) {
        let type2 = template.map_or(-1, |t| t.type2);
        let e = &world.data.enchant;
        let (kind, max) = if type2 == crate::data::item_data::TYPE2_WEAPON {
            ("weapon", e.max_weapon_enchant)
        } else if type2 == crate::data::item_data::TYPE2_ACCESSORY {
            ("accessory", e.max_accessory_enchant)
        } else {
            ("armor", e.max_armor_enchant)
        };
        if enchant > max {
            helpers::send_sys_message(
                world,
                client_id,
                &format!("Maximum enchantment for {kind} items is {max}."),
            );
            enchant = max;
        }
    }
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
        inv.set_item_enchant(item_oid, enchant);
    }
    let changes = inventory::modified_changes(world, player, &[item_oid]);
    inventory::send_inventory_update(world, player, changes);
    // Java's stats read the enchant live; the port's are recomputed.
    crate::game_loop::stats::stat_pump::request(world, player);
    crate::game_loop::character::player_info::broadcast_char_info(world, player);
    let name = helpers::player_name_or_empty(world, player);
    helpers::send_sys_message(
        world,
        client_id,
        &format!("Changed enchantment of {name}'s {item_name} from {cur} to {enchant}."),
    );
    if let Some(pcid) = helpers::client_for_player(world, player) {
        helpers::send_message(
            world,
            pcid,
            &format!(
                "Admin has changed the enchantment of your {item_name} from {cur} to {enchant}."
            ),
        );
    }
}

/// `AdminEnchant.showMainPage`: 1 is `enchant.htm`; 2, 3 and 4 the agathion,
/// talisman and jewel pages with each slot's icon and enchant (a blank for
/// an empty slot or a zero); 0 nothing.
fn enchant_page(world: &World, client_id: u32, object_id: i32, page: i32) {
    let Some(player) = enchant_target(world, object_id) else {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let (file, prefix, first, count) = match page {
        1 => {
            super::menu::show_admin_html(world, client_id, "enchant.htm");
            return;
        }
        2 => ("enchantAgathion.htm", "ag", PaperdollSlot::Agathion1, 5),
        3 => ("enchantTalisman.htm", "t", PaperdollSlot::Deco1, 6),
        4 => ("enchantJewels.htm", "j", PaperdollSlot::BroochJewel1, 6),
        _ => return,
    };
    let Some(inv) = world.objects.get_component::<Inventory>(&player) else {
        return;
    };
    let mut replacements = Vec::new();
    for i in 0..count {
        let slot = PaperdollSlot::ALL[first as usize + i];
        let (icon, ench) = match inv.paperdoll_item(slot) {
            None => (
                "L2UI_CT1.Windows.Windows_DF_TooltipBG".to_string(),
                " ".to_string(),
            ),
            Some(item) => (
                world
                    .data
                    .item_data
                    .template_icon(item.item_id)
                    .unwrap_or("icon.etc_question_mark_i00")
                    .to_string(),
                if item.enchant_level != 0 {
                    item.enchant_level.to_string()
                } else {
                    " ".to_string()
                },
            ),
        };
        replacements.push((format!("{prefix}{i}_icon"), icon));
        replacements.push((format!("{prefix}{i}_ench"), ench));
    }
    let r: Vec<(&str, String)> = replacements
        .iter()
        .map(|(k, v)| (k.as_str(), v.clone()))
        .collect();
    super::menu::show_admin_html_replace(world, client_id, file, &r);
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
        helpers::send_sys_message(world, client_id, &listing);
        return;
    };

    match add_subclass(world, target, class_id) {
        Ok(index) => helpers::send_sys_message(
            world,
            client_id,
            &format!("Added subclass {class_id} in slot {index}."),
        ),
        Err(AddError::SlotsFull) => {
            helpers::send_sys_message(world, client_id, "No free subclass slots.")
        }
        Err(AddError::AlreadyHave) => {
            helpers::send_sys_message(world, client_id, "That class is already held.")
        }
        Err(AddError::UnknownClass) => helpers::send_sys_message(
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
        helpers::send_sys_message(
            world,
            client_id,
            "Usage: //changesubclass <index> (0 = base class)",
        );
        return;
    };
    let target = target_player(world, object_id);
    if crate::game_loop::character::subclass::set_active_class(world, target, index) {
        helpers::send_sys_message(
            world,
            client_id,
            &format!("Active class index is now {index}."),
        );
    } else {
        helpers::send_sys_message(
            world,
            client_id,
            "No such subclass slot (or it is already active).",
        );
    }
}
