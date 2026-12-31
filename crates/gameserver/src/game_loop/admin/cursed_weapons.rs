use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{send_message, send_to_client};
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::space::Position;
use db::DbCommand;
use network::server_packets::{self, SmParam, sm_ids};
use std::fmt::Write as _;

use crate::game_loop::character::inventory::send_inventory_item_list;
use crate::game_loop::combat::pvp::get_killer_rep_and_pk;
use crate::game_loop::combat::target;
pub(crate) use commons::util::now_millis;

/// Deletes the weapon's row and writes the wielder back only while activated: a
/// weapon on the ground must not load as held.
pub(crate) fn save_data(world: &World, idx: usize) {
    let cw = &world.cursed_weapons[idx];
    if !cw.is_activated {
        let _ = world.db.send(DbCommand::RemoveCursedWeapon {
            item_id: cw.item_id,
        });
        return;
    }
    let _ = world.db.send(DbCommand::StoreCursedWeapon {
        item_id: cw.item_id,
        char_id: cw.player_id,
        reputation: cw.player_reputation,
        pk_kills: cw.player_pk_kills,
        nb_kills: cw.nb_kills,
        end_time: cw.end_time,
    });
}

pub(crate) fn idx_by_item(world: &World, item_id: i32) -> Option<usize> {
    world
        .cursed_weapons
        .iter()
        .position(|cw| cw.item_id == item_id)
}

fn resolve(world: &World, client_id: u32, args: &[&str]) -> Option<usize> {
    let found = match args.first() {
        Some(arg) if arg.chars().all(|c| c.is_ascii_digit()) => match arg.parse::<i32>() {
            Ok(id) => Some(idx_by_item(world, id)),
            Err(_) => None,
        },
        Some(arg) => {
            let needle = arg.replace('_', " ").to_lowercase();
            Some(
                world
                    .cursed_weapons
                    .iter()
                    .position(|cw| cw.name.to_lowercase().contains(&needle)),
            )
        }
        None => None,
    };
    if found.is_none() {
        send_message(
            world,
            client_id,
            "Usage: //cw_remove|//cw_goto|//cw_add <itemid|name>",
        );
    }
    let idx = found.flatten();
    if idx.is_none() {
        send_message(world, client_id, "Unknown cursed weapon ID.");
    }
    idx
}

fn holder_name(world: &World, player_id: i32) -> String {
    crate::game_loop::helpers::player_name(world, player_id).unwrap_or_else(|| "null".to_string())
}

pub(super) fn admin_cw_info(world: &mut World, client_id: u32) {
    send_message(world, client_id, "====== Cursed Weapons: ======");
    let now = now_millis();
    let lines: Vec<String> = {
        let mut out = Vec::new();
        for cw in &world.cursed_weapons {
            out.push(format!("> {} ({})", cw.name, cw.item_id));
            if cw.is_activated {
                let holder = holder_name(world, cw.player_id);
                out.push(format!("  Player holding: {holder}"));
                out.push(format!("    Player Reputation: {}", cw.player_reputation));
                out.push(format!(
                    "    Time Remaining: {} min.",
                    cw.time_left(now) / 60000
                ));
                out.push(format!("    Kills : {}", cw.nb_kills));
            } else if cw.is_dropped {
                out.push("  Lying on the ground.".to_string());
                out.push(format!(
                    "    Time Remaining: {} min.",
                    cw.time_left(now) / 60000
                ));
                out.push(format!("    Kills : {}", cw.nb_kills));
            } else {
                out.push("  Don't exist in the world.".to_string());
            }
            out.push(String::new()); // marks the EMPTY_3 divider slot
        }
        out
    };
    for line in lines {
        if line.is_empty() {
            send_to_client(
                world,
                client_id,
                server_packets::system_message_with(sm_ids::EMPTY_3, &[]),
            );
        } else {
            send_message(world, client_id, &line);
        }
    }
}

pub(super) fn admin_cw_info_menu(world: &mut World, client_id: u32) {
    let now = now_millis();
    let mut body = String::new();
    for cw in &world.cursed_weapons {
        let _ = write!(
            body,
            "<table width=270><tr><td>Name:</td><td>{}</td></tr>",
            cw.name
        );
        if cw.is_activated {
            let holder = holder_name(world, cw.player_id);
            let _ = write!(body, "<tr><td>Weilder:</td><td>{holder}</td></tr>");
            let _ = write!(
                body,
                "<tr><td>Karma:</td><td>{}</td></tr>",
                cw.player_reputation
            );
            let _ = write!(
                body,
                "<tr><td>Kills:</td><td>{}/{}</td></tr>",
                cw.player_pk_kills, cw.nb_kills
            );
            let _ = write!(
                body,
                "<tr><td>Time remaining:</td><td>{} min.</td></tr>",
                cw.time_left(now) / 60000
            );
            let _ = write!(
                body,
                "<tr><td><button value=\"Remove\" action=\"bypass -h admin_cw_remove {0}\" width=73 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td><td><button value=\"Go\" action=\"bypass -h admin_cw_goto {0}\" width=73 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr>",
                cw.item_id
            );
        } else if cw.is_dropped {
            body.push_str("<tr><td>Position:</td><td>Lying on the ground</td></tr>");
            let _ = write!(
                body,
                "<tr><td>Time remaining:</td><td>{} min.</td></tr>",
                cw.time_left(now) / 60000
            );
            let _ = write!(body, "<tr><td>Kills:</td><td>{}</td></tr>", cw.nb_kills);
            let _ = write!(
                body,
                "<tr><td><button value=\"Remove\" action=\"bypass -h admin_cw_remove {0}\" width=73 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td><td><button value=\"Go\" action=\"bypass -h admin_cw_goto {0}\" width=73 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr>",
                cw.item_id
            );
        } else {
            let _ = write!(
                body,
                "<tr><td>Position:</td><td>Doesn't exist.</td></tr><tr><td><button value=\"Give to Target\" action=\"bypass -h admin_cw_add {}\" width=130 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td><td></td></tr>",
                cw.item_id
            );
        }
        body.push_str("</table><br>");
    }
    super::menu::show_admin_html_replace(world, client_id, "cwinfo.htm", &[("cwinfo", body)]);
}

pub(super) fn admin_cw_reload(world: &mut World) {
    let fresh = data::CursedWeaponData::load_from(&world.data.root);
    for cfg in fresh.weapons {
        if let Some(cw) = world
            .cursed_weapons
            .iter_mut()
            .find(|c| c.item_id == cfg.item_id)
        {
            cw.name = cfg.name;
            cw.skill_id = cfg.skill_id;
            cw.disappear_chance = cfg.disappear_chance;
            cw.drop_rate = cfg.drop_rate;
            cw.duration = cfg.duration;
            cw.duration_lost = cfg.duration_lost;
            cw.stage_kills = cfg.stage_kills;
        }
    }
    world.data.cursed_weapons = data::CursedWeaponData::load_from(&world.data.root).into();
}

pub(super) fn admin_cw_goto(world: &mut World, client_id: u32, gm_object_id: i32, args: &[&str]) {
    let Some(idx) = resolve(world, client_id, args) else {
        return;
    };
    let cw = &world.cursed_weapons[idx];
    let holder = cw.is_activated.then_some(cw.player_id);
    let dropped = (cw.is_dropped && cw.dropped_item_oid != 0).then_some(cw.dropped_item_oid);
    for anchor in [holder, dropped].into_iter().flatten() {
        if crate::game_loop::death::teleport_to_object(world, gm_object_id, anchor) {
            return;
        }
    }
    let cw = &world.cursed_weapons[idx];
    let name = cw.name.clone();
    send_message(world, client_id, &format!("{name} isn't in the World."));
}

pub(super) fn admin_cw_remove(world: &mut World, client_id: u32, args: &[&str]) {
    let Some(idx) = resolve(world, client_id, args) else {
        return;
    };
    end_of_life(world, idx);
    redraw_panel(world, client_id);
}

fn redraw_panel(world: &mut World, client_id: u32) {
    admin_cw_info_menu(world, client_id);
}

pub(crate) fn admin_cw_add(world: &mut World, client_id: u32, gm_object_id: i32, args: &[&str]) {
    let Some(idx) = resolve(world, client_id, args) else {
        return;
    };
    if world.cursed_weapons[idx].is_active() {
        send_message(world, client_id, "This cursed weapon is already active.");
        return;
    }
    let target = target::current_player(world, gm_object_id).unwrap_or(gm_object_id);
    let item_id = world.cursed_weapons[idx].item_id;
    crate::game_loop::helpers::send_sm_to_player(
        world,
        target,
        sm_ids::YOU_HAVE_EARNED_S1,
        &[SmParam::ItemName(item_id)],
    );
    if world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.cursed_weapon_equipped_id != 0)
    {
        crate::game_loop::items::cursed_weapon::absorb_second_weapon(world, idx, target);
        redraw_panel(world, client_id);
        return;
    }
    if !crate::game_loop::items::cursed_weapon::set_down(world, target) {
        crate::game_loop::helpers::send_sm_to_player(
            world,
            target,
            sm_ids::YOU_HAVE_FAILED_TO_PICK_UP_S1,
            &[SmParam::ItemName(item_id)],
        );
        crate::game_loop::items::cursed_weapon::drop_at_feet(world, idx, target);
        // The GM-given weapon is treated as a dropped one, so its life task
        // clears the ground item; marking it activated with no wielder would
        // leave the item forever.
        let duration = i64::from(world.cursed_weapons[idx].duration);
        world.cursed_weapons[idx].end_time = now_millis() + duration * 60_000;
        super::super::items::cursed_weapon::arm_expiry(world, idx);
        redraw_panel(world, client_id);
        return;
    }
    activate(world, idx, target);
    let duration = i64::from(world.cursed_weapons[idx].duration);
    world.cursed_weapons[idx].end_time = now_millis() + duration * 60_000;
    save_data(world, idx);
    super::super::items::cursed_weapon::arm_expiry(world, idx);
    redraw_panel(world, client_id);
}

pub(crate) fn activate(world: &mut World, idx: usize, target: i32) {
    let (item_id, duration) = {
        let cw = &world.cursed_weapons[idx];
        (cw.item_id, cw.duration)
    };
    let target_client = super::helpers::client_for_player(world, target);

    let Some((saved_rep, saved_pk)) = get_killer_rep_and_pk(world, target) else {
        return;
    };
    let Some(item_oids) = inventory::add_inventory_item(world, target, item_id, 1) else {
        return;
    };
    let item_oid = item_oids[0];

    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.reputation = -9_999_999;
        p.pk_kills = 0;
        p.cursed_weapon_equipped_id = item_id;
    }

    if let Some(data::model::components::social::PartyRef(party_id)) = world
        .objects
        .get_component::<data::model::components::social::PartyRef>(&target)
        .copied()
    {
        crate::game_loop::party::remove_party_member(
            world,
            party_id,
            target,
            crate::game_loop::party::LeaveType::Expelled,
        );
    }

    crate::game_loop::items::cursed_weapon::do_transform(world, target, item_id);
    crate::game_loop::items::cursed_weapon::give_skill(world, idx, target);

    if let Some(tc) = target_client {
        crate::game_loop::items::use_equipable_item(world, tc, target, item_oid);
    }

    super::vitals::heal_creature(world, target);

    let social = server_packets::social_action(target, 17);
    broadcast_to_visible(world, target, &social);

    // Activation must not touch the end time: whoever put the weapon into the
    // world started its clock.
    {
        let cw = &mut world.cursed_weapons[idx];
        cw.is_activated = true;
        cw.is_dropped = false;
        cw.player_id = target;
        cw.player_reputation = saved_rep;
        cw.player_pk_kills = saved_pk;
        // The kill tally is kept: a weapon dropped by a dying wielder passes
        // its skill stage on.
    }
    let appeared = sm_ids::THE_OWNER_OF_S2_HAS_APPEARED_IN_THE_S1_REGION;
    save_and_announce_region(world, idx, target, appeared);
    // The caller arms the remove task, after the end time is set; armed here it
    // would fire at once.
    let _ = duration;
}

pub(crate) fn save_and_announce_region(world: &mut World, idx: usize, who: i32, message: i16) {
    save_data(world, idx);
    let item_id = world.cursed_weapons[idx].item_id;
    let (x, y, z) = world.comp_or(who, (0, 0, 0), |p: &Position| (p.x, p.y, p.z));
    let announce = server_packets::system_message_with(
        message,
        &[SmParam::ZoneName { x, y, z }, SmParam::ItemName(item_id)],
    );
    world.broadcast_to_all_online(&announce);
}

pub(crate) fn end_of_life(world: &mut World, idx: usize) {
    let (item_id, name, is_activated, player_id, saved_rep, saved_pk) = {
        let cw = &world.cursed_weapons[idx];
        (
            cw.item_id,
            cw.name.clone(),
            cw.is_activated,
            cw.player_id,
            cw.player_reputation,
            cw.player_pk_kills,
        )
    };

    if is_activated && world.objects.has_component::<Player>(&player_id) {
        let target_client = super::helpers::client_for_player(world, player_id);
        let skill_id = world.cursed_weapons[idx].skill_id;
        crate::game_loop::items::cursed_weapon::lift_curse(
            world,
            player_id,
            skill_id,
            (saved_rep, saved_pk),
        );

        crate::game_loop::items::destroy_item_by_id(world, player_id, item_id, 1);
        if let Some(tc) = target_client {
            send_inventory_item_list(world, player_id);
            // The bag list is not enough: without the equip update the client
            // keeps rendering the weapon.
            crate::game_loop::items::refresh_equip_state(world, tc, player_id);
        }
        crate::game_loop::character::player_info::broadcast_user_info(world, player_id);
    } else if is_activated {
        // An offline wielder is restored in the database. The curse skills are
        // deleted too: the `SkillBook` is persisted, so they would stay
        // forever.
        let skill_ids = curse_granted_skill_ids(world, idx, item_id);
        let _ = world.db.send(DbCommand::RestoreOfflineCursedOwner {
            char_id: player_id,
            item_id,
            reputation: saved_rep,
            pk_kills: saved_pk,
            skill_ids,
        });
    }

    let _ = world.db.send(DbCommand::RemoveCursedWeapon { item_id });
    let announce = server_packets::system_message_with(
        sm_ids::S1_HAS_DISAPPEARED,
        &[SmParam::ItemName(item_id)],
    );
    world.broadcast_to_all_online(&announce);
    let _ = name;

    world.cursed_weapons[idx].reset();
}

/// Includes both genders of the transform skills, since either may be stored.
pub(crate) fn curse_granted_skill_ids(world: &World, idx: usize, item_id: i32) -> Vec<i32> {
    let mut ids = vec![world.cursed_weapons[idx].skill_id];
    let transform_id = if item_id == 8689 { 302 } else { 301 };
    if let Some(tf) = world.data.transforms.get(transform_id) {
        for female in [false, true] {
            ids.extend(tf.template(female).all_skill_ids());
        }
    }
    ids.sort_unstable();
    ids.dedup();
    ids
}

fn broadcast_to_visible(world: &World, subject: i32, pkt: &[u8]) {
    let targets = std::iter::once(subject).chain(super::lookup::creatures_in_range(
        world, subject, 1400, true, false,
    ));
    for oid in targets {
        super::helpers::send_to_player(world, oid, pkt.to_vec());
    }
}
