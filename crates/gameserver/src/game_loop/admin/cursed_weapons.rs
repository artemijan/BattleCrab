//! `AdminCursedWeapons` — the Game panel's "Cursed Weapons" buttons plus the
//! `//cw_*` bar commands. Drives the [`data::model::cursed_weapon`] slice: the
//! read-only status views (`//cw_info` / `//cw_info_menu`), the config reload
//! (`//cw_reload`), the GM teleport (`//cw_goto`), and the give/remove pair
//! (`//cw_add` / `//cw_remove`) with the activate / end-of-life lifecycle.
//!
//! The autonomous half of the system — drop-from-monster, pickup, and the
//! expiry `RemoveTask` — now lives in [`crate::game_loop::items::cursed_weapon`] (G28),
//! which calls back into `activate` / `end_of_life` here, and owns the login
//! restore (`on_enter_world`). All three items this header listed as deferred
//! have since landed or turned out not to exist: drop-on-PK-death is
//! `cursed_weapon::on_wielder_death`, the per-kill time decay is the
//! `end_time -= durationLost` tail of `increase_kills`, and the
//! "already wields another" branch is `cursed_weapon::absorb_second_weapon`,
//! shared by the pickup and `//cw_add`. Java has **no** HP drain on a
//! cursed weapon at all — its only HP touch is the full heal on pickup.

use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{send_message, send_to_client};
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::space::Position;
use db::DbCommand;
use network::server_packets::{self, SmParam, sm_ids};
use std::fmt::Write as _;

use crate::game_loop::combat::pvp::get_killer_rep_and_pk;
use crate::game_loop::combat::target;
// Re-exported rather than redefined: `cursed_weapon.rs` imports `now_millis`
// from here alongside the rest of this module's surface.
use crate::game_loop::character::inventory::send_inventory_item_list;
pub(crate) use commons::util::now_millis;

/// `CursedWeapon.saveData` — delete this weapon's row, then write the
/// wielder's back only while `_isActivated`. Java calls it from `activate`,
/// `increaseKills` and `CursedWeaponsManager.saveData` (the shutdown hook), so
/// it is shared rather than inlined at the one site.
///
/// Round 13: the port upserted whatever the state, so a weapon lying on the
/// ground at shutdown (or just dropped by its dying wielder) came back at boot
/// as activated, held by char 0 or by the dead wielder, who was re-cursed at
/// the next login with no item.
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

/// The index of the cursed weapon with `item_id`, if this dist has it.
pub(crate) fn idx_by_item(world: &World, item_id: i32) -> Option<usize> {
    world
        .cursed_weapons
        .iter()
        .position(|cw| cw.item_id == item_id)
}

/// Resolve the `<itemid|name>` argument of `//cw_remove|goto|add` to a
/// cursed-weapon index (Java: digits → item id, else the first weapon whose
/// name contains it, `_` read as a space, case ignored). Java's two lines:
/// a missing (or unparsable) argument is the usage line *and* "Unknown cursed
/// weapon ID.", one that names no weapon only the latter.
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

/// The wielder's name, Java's "null" while they are offline.
fn holder_name(world: &World, player_id: i32) -> String {
    crate::game_loop::helpers::player_name(world, player_id).unwrap_or_else(|| "null".to_string())
}

/// `//cw_info` — the plain-text status dump (Java `AdminCursedWeapons`,
/// non-menu branch).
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

/// `//cw_info_menu` — the `cwinfo.htm` status/action panel (Java builds the
/// per-weapon rows in a `StringBuilder`).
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

/// `//cw_reload` — re-read `CursedWeapons.xml` config (Java `cwm.load()`),
/// refreshing the config fields on the live weapons and preserving runtime
/// state. Java builds fresh weapons and re-reads the `cursed_weapons` rows,
/// which `save_data` writes on activation and each kill, as Java does, so
/// the state comes out the same — except a weapon lying on the ground, which
/// has no row: Java's fresh object forgets it (the item stays, unowned and
/// with its old remove task still running). J, fixed: the port keeps it.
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

/// `//cw_goto <id|name>` — teleport the GM to the weapon (Java `cw.goTo`).
///
/// Both of Java's branches: to the wielder while the weapon is carried, and to
/// the item itself while it lies on the ground waiting to be picked up. The
/// second is the one a GM actually needs — a carried weapon announces its
/// holder, an un-grabbed drop is silent.
pub(super) fn admin_cw_goto(world: &mut World, client_id: u32, gm_object_id: i32, args: &[&str]) {
    let Some(idx) = resolve(world, client_id, args) else {
        return;
    };
    // Read the row's fields out before teleporting: the anchors are `world`
    // data and the teleport needs `&mut world`.
    let cw = &world.cursed_weapons[idx];
    let holder = cw.is_activated.then_some(cw.player_id);
    let dropped = (cw.is_dropped && cw.dropped_item_oid != 0).then_some(cw.dropped_item_oid);
    // `_isActivated && _player != null` — go to the holder, else the ground item.
    for anchor in [holder, dropped].into_iter().flatten() {
        if crate::game_loop::death::teleport_to_object(world, gm_object_id, anchor) {
            return;
        }
    }
    let cw = &world.cursed_weapons[idx];
    let name = cw.name.clone();
    send_message(world, client_id, &format!("{name} isn't in the World."));
}

/// `//cw_remove <id|name>` — Java `cw.endOfLife()`, narrowed to the online
/// wielder / not-in-world cases the admin path reaches.
pub(super) fn admin_cw_remove(world: &mut World, client_id: u32, args: &[&str]) {
    let Some(idx) = resolve(world, client_id, args) else {
        return;
    };
    end_of_life(world, idx);
    redraw_panel(world, client_id);
}

/// Re-send `cwinfo.htm` after a command that changed a weapon's state (J,
/// fixed). Java returns from `useAdminCommand` without touching the window,
/// but its buttons are drawn from the state (`Give to Target` while the
/// weapon is nowhere, `Remove`/`Go` once live): after a give it still offers
/// `Give to Target` and cannot remove what it just handed out, so the GM has
/// to re-open `//cw_info_menu`. Sent for the typed commands too: the
/// dispatcher cannot tell them from the panel's buttons. `//cw_goto` changes
/// no state and is left alone.
fn redraw_panel(world: &mut World, client_id: u32) {
    admin_cw_info_menu(world, client_id);
}

/// `//cw_add <id|name>` — give the weapon to the GM's target (or the GM) and
/// activate it (Java: `addItem` → `CursedWeaponsManager.activate`, then
/// `setEndTime` + `reActivate`).
///
/// Round 21: a target already cursed was refused here, on the belief that
/// Java's `addItem` skips the manager; it does not, so the held weapon takes
/// the stage bonus and the new one is erased, as on a pickup. The panel is
/// redrawn after a give (see [`redraw_panel`]).
pub(crate) fn admin_cw_add(world: &mut World, client_id: u32, gm_object_id: i32, args: &[&str]) {
    let Some(idx) = resolve(world, client_id, args) else {
        return;
    };
    if world.cursed_weapons[idx].is_active() {
        send_message(world, client_id, "This cursed weapon is already active.");
        return;
    }
    // Target the selected player, else the GM (Java falls back to activeChar).
    let target = target::current_player(world, gm_object_id).unwrap_or(gm_object_id);
    let item_id = world.cursed_weapons[idx].item_id;
    // `addItem(QUEST, id, 1, target, true)`: "You have earned $s1." first.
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
        // J, fixed: Java's `reActivate` then flags the erased weapon activated
        // again, with nobody holding it; nothing follows the erasure here.
        crate::game_loop::items::cursed_weapon::absorb_second_weapon(world, idx, target);
        redraw_panel(world, client_id);
        return;
    }
    // `CursedWeapon.activate`: a mounted target is set down first; a refused
    // dismount (a wyvern in mid-air) fails the pick-up and the weapon is
    // dropped at the target's feet (`dropItem(DROP, item, null, true)`).
    if !crate::game_loop::items::cursed_weapon::set_down(world, target) {
        crate::game_loop::helpers::send_sm_to_player(
            world,
            target,
            sm_ids::YOU_HAVE_FAILED_TO_PICK_UP_S1,
            &[SmParam::ItemName(item_id)],
        );
        crate::game_loop::items::cursed_weapon::drop_at_feet(world, idx, target);
        // `cw.setEndTime(now + duration*60000); cw.reActivate();` follow.
        // J, fixed: Java's `reActivate` marks the weapon *activated* with
        // nobody holding it, so its end of life takes the "removed offline"
        // branch and leaves the item on the ground for good; it is a dropped
        // weapon here, whose life task clears the ground item.
        let duration = i64::from(world.cursed_weapons[idx].duration);
        world.cursed_weapons[idx].end_time = now_millis() + duration * 60_000;
        super::super::items::cursed_weapon::arm_expiry(world, idx);
        redraw_panel(world, client_id);
        return;
    }
    activate(world, idx, target);
    // Java `//cw_add`: `cw.setEndTime(now + duration*60000); cw.reActivate();`
    // — a GM-granted weapon starts a full-length life of its own.
    let duration = i64::from(world.cursed_weapons[idx].duration);
    world.cursed_weapons[idx].end_time = now_millis() + duration * 60_000;
    save_data(world, idx);
    super::super::items::cursed_weapon::arm_expiry(world, idx);
    redraw_panel(world, client_id);
}

/// Port of `CursedWeapon.activate` (via `addItem`) + the admin `setEndTime`/
/// `reActivate` tail. `target` holds no cursed weapon (checked by the caller).
pub(crate) fn activate(world: &mut World, idx: usize, target: i32) {
    let (item_id, duration) = {
        let cw = &world.cursed_weapons[idx];
        (cw.item_id, cw.duration)
    };
    let target_client = super::helpers::client_for_player(world, target);

    // Save the wielder's current reputation/pk-kills (restored on end-of-life).
    let Some((saved_rep, saved_pk)) = get_killer_rep_and_pk(world, target) else {
        return;
    };
    // addItem — give the weapon.
    let Some(item_oids) = inventory::add_inventory_item(world, target, item_id, 1) else {
        return;
    };
    let item_oid = item_oids[0];

    // Change wielder stats (Java: reputation = -9999999, pkKills = 0).
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.reputation = -9_999_999;
        p.pk_kills = 0;
        p.cursed_weapon_equipped_id = item_id;
    }

    // Java `activate`: `if (_player.isInParty()) getParty().removePartyMember(
    // _player, PartyMessageType.EXPELLED)` — the curse is a solo affair, so the
    // new wielder is thrown out of their group the moment they pick it up.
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

    // doTransform + giveSkill — shared with the login restore
    // (`cursed_weapon::on_enter_world`), which runs the same two Java calls.
    // `nb_kills` is still whatever the caller left on the weapon (0 on a fresh
    // grant), so `give_skill` picks Java's level for it either way.
    crate::game_loop::items::cursed_weapon::do_transform(world, target, item_id);
    crate::game_loop::items::cursed_weapon::give_skill(world, idx, target);

    // Equip the weapon (recalc + broadcast) — the freshly-added item is
    // unequipped, so `use_equipable_item` equips it.
    if let Some(tc) = target_client {
        // Java's `equipItem` + `EQUIPPED_S1`: the equip path sends that line.
        crate::game_loop::items::use_equipable_item(world, tc, target, item_oid);
    }

    // Fully heal (Java `setCurrentHpMp/Cp(max)`), refresh UI.
    super::vitals::heal_creature(world, target);

    // SocialAction(17) — the levelup-style pose Java broadcasts on activation.
    let social = server_packets::social_action(target, 17);
    broadcast_to_visible(world, target, &social);

    // Java `activate` deliberately does **not** touch `_endTime`: the clock was
    // started by whoever put the weapon into the world. A mob drop set it in
    // `checkDrop` (now + full duration), so a player who picks the sword up
    // inherits however much of that life is left rather than resetting it —
    // leaving a weapon on the ground does not buy the next owner a fresh 300
    // minutes. `//cw_add` is the one caller that sets it, right after this.
    {
        let cw = &mut world.cursed_weapons[idx];
        cw.is_activated = true;
        cw.is_dropped = false;
        cw.player_id = target;
        cw.player_reputation = saved_rep;
        cw.player_pk_kills = saved_pk;
        // Java `activate` keeps `_nbKills`: a weapon a dying wielder dropped
        // passes its tally (and skill stage) to the next one; a fresh drop
        // already has 0 from `reset`. Round 13: the port zeroed it here.
    }
    // Java's `addZoneName`: the region the new owner is standing in.
    let appeared = sm_ids::THE_OWNER_OF_S2_HAS_APPEARED_IN_THE_S1_REGION;
    save_and_announce_region(world, idx, target, appeared);
    // Arming the `RemoveTask` is the caller's job (Java `reActivate`), since it
    // must happen *after* `//cw_add` has set the end time — arming here would
    // schedule against a stale (or zero) deadline and fire immediately.
    let _ = duration;
}

/// Saves the weapon and tells everyone online the region where `who`, its new
/// or its last wielder, stands (Java `addZoneName`). `message` takes the region
/// and the weapon.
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

/// Port of `CursedWeapon.endOfLife` for an activated (online) or not-in-world
/// weapon: restore the wielder, strip the weapon, announce, clear the DB row,
/// and reset the state.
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
        // Restore reputation/pk-kills, clear the cursed-weapon flag.
        if let Some(p) = world.objects.get_component_mut::<Player>(&player_id) {
            p.reputation = saved_rep;
            p.pk_kills = saved_pk;
            p.cursed_weapon_equipped_id = 0;
        }
        // removeSkill: drop the cursed-weapon skill + untransform. The skill is
        // a passive, so Java's `removeSkill` unmerges its stat pumps through
        // `EffectList.stopSkillEffects` — take the book entry alone and the
        // freed player keeps the curse's `MaxCp`/`PAtk`/defence bonuses (the
        // reported "still MAX CP 3844 after losing Akamanah").
        let skill_id = world.cursed_weapons[idx].skill_id;
        crate::game_loop::skills::remove_player_skill(world, player_id, skill_id);
        super::transforms::remove_transform(world, player_id);
        super::skills::refresh_skill_list(world, player_id);

        // Destroy the weapon item and refresh the inventory. The weapon is
        // worn, so this runs the destroy protocol (paperdoll, options, stats).
        crate::game_loop::items::destroy_item_by_id(world, player_id, item_id, 1);
        if let Some(tc) = target_client {
            send_inventory_item_list(world, player_id);
            // The bag list is only half of `unEquipItemInBodySlot` +
            // `destroyItemByItemId`: the client's own paperdoll rides
            // `ExUserInfoEquipSlot`, so without this the freed player keeps
            // rendering the weapon that was just taken away.
            crate::game_loop::items::refresh_equip_state(world, tc, player_id);
        }
        crate::game_loop::character::player_info::broadcast_user_info(world, player_id);
    } else if is_activated {
        // Java's offline branch of `endOfLife`: the wielder isn't logged in, so
        // the restore happens straight in the database — otherwise they come
        // back still holding the sword with reputation pinned at -9999999,
        // which nothing later would ever undo. Reachable since the expiry task
        // is armed at boot, so a curse really can run out while its owner is
        // away.
        //
        // The skill list is a Rust-only addition to Java's two statements:
        // Java grants the cursed and transform skills with `addSkill(…, false)`
        // / `addTransformSkill`, which never touch the DB, whereas here the
        // `SkillBook` is persisted wholesale — so they have to be deleted or
        // the freed character keeps the weapon's skill and Void Burst forever.
        let skill_ids = curse_granted_skill_ids(world, idx, item_id);
        let _ = world.db.send(DbCommand::RestoreOfflineCursedOwner {
            char_id: player_id,
            item_id,
            reputation: saved_rep,
            pk_kills: saved_pk,
            skill_ids,
        });
    }

    // Drop the DB row + announce the disappearance to everyone.
    let _ = world.db.send(DbCommand::RemoveCursedWeapon { item_id });
    let announce = server_packets::system_message_with(
        sm_ids::S1_HAS_DISAPPEARED,
        &[SmParam::ItemName(item_id)],
    );
    world.broadcast_to_all_online(&announce);
    let _ = name;

    world.cursed_weapons[idx].reset();
}

/// Every skill wearing the curse hands out: the weapon's own skill plus the
/// 301/302 transform template's (Void Burst / Void Flow and the demon attacks),
/// both genders since only the wielder's is granted but either may be stored.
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

/// Send `pkt` to the subject's own client plus every player in visibility range
/// (Java `broadcastPacket`).
fn broadcast_to_visible(world: &World, subject: i32, pkt: &[u8]) {
    let targets = std::iter::once(subject).chain(super::lookup::creatures_in_range(
        world, subject, 1400, true, false,
    ));
    for oid in targets {
        super::helpers::send_to_player(world, oid, pkt.to_vec());
    }
}
