//! `AdminCastle` — the Game panel's "Castle" button (`//castlemanage`). The
//! castle roster + per-castle status page, the ownership actions (set/take
//! owner, switch side), and the siege *registration + state* actions
//! (add/remove attacker/defender, start/stop siege) over the
//! [`crate::model::siege`] slice. The siege *combat* — control towers, flags,
//! guards, zone PvP, teleport, the timed window and ownership-on-victory — has
//! since landed, and the castle-crest bookkeeping (`setShowNpcCrest`) is
//! wired through `siege::set_show_npc_crest`.

use crate::db::DbCommand;
use crate::game_loop::clans::clan_of_or_zero;
use crate::game_loop::combat::target;
use crate::game_loop::helpers;
use crate::model::Player;
use crate::model::castle::CastleSide;
use crate::model::siege::SiegeClanType;
use crate::network::server_packets::sm_ids;
use crate::world::World;

/// Resolve the `<castleId[1-9] | castleName>` argument to an index into
/// `world.castles` (Java: digits → `getCastleById(parseInt)`, else
/// `getCastle(name)`). `Err` carries the digits `parseInt` can't hold.
fn resolve<'a>(world: &World, param: &'a str) -> Result<Option<usize>, &'a str> {
    if !param.is_empty() && param.chars().all(|c| c.is_ascii_digit()) {
        let id: i32 = param.parse().map_err(|_| param)?;
        Ok(world.castles.iter().position(|c| c.id == id))
    } else {
        Ok(world
            .castles
            .iter()
            .position(|c| c.name.eq_ignore_ascii_case(param)))
    }
}

/// The clan id that owns `castle_id` (the clan whose `castle_id` matches), or
/// `None` for an unowned castle.
fn owner_clan(world: &World, castle_id: i32) -> Option<i32> {
    world
        .clans
        .values()
        .find(|c| c.castle_id == castle_id)
        .map(|c| c.id)
}

/// Java `checkTarget`: the GM's target is a player that belongs to a clan.
fn clanned_target(world: &World, gm_object_id: i32) -> Option<i32> {
    let target = target::current(world, gm_object_id)?;
    world
        .objects
        .get_component::<Player>(&target)
        .filter(|p| p.clan_id != 0)
        .map(|_| target)
}

/// `//castlemanage` — no arg opens the roster; `<id|name>` shows one castle's
/// page; `<id|name> <action> …` runs an action.
pub(super) fn admin_castlemanage(world: &mut World, client_id: u32, gm_object_id: i32, full: &str) {
    let args: Vec<&str> = full.split(' ').filter(|t| !t.is_empty()).skip(1).collect();
    let Some(param) = args.first() else {
        super::menu::show_admin_html(world, client_id, "castlemanage.htm");
        return;
    };
    let idx = match resolve(world, param) {
        Ok(idx) => idx,
        Err(token) => return super::handler_nfe(world, client_id, full, token),
    };
    let Some(idx) = idx else {
        helpers::send_sys_message(
            world,
            client_id,
            "Invalid parameters! Usage: //castlemanage <castleId[1-9] / castleName>",
        );
        return;
    };
    match args.get(1) {
        None => show_castle_menu(world, client_id, idx),
        Some(&action) => castle_action(
            world,
            client_id,
            gm_object_id,
            full,
            idx,
            action,
            &args[2..],
        ),
    }
}

/// Java `showCastleMenu`: render `castlemanage_selected.htm` for one castle.
fn show_castle_menu(world: &mut World, client_id: u32, idx: usize) {
    let (castle_id, name, side) = {
        let c = &world.castles[idx];
        (c.id, c.name.clone(), c.side)
    };
    let (owner_name, owner_clan) =
        match owner_clan(world, castle_id).and_then(|cid| world.clans.get(&cid)) {
            Some(clan) => (clan.leader_name().to_string(), clan.name.clone()),
            None => ("NPC".to_string(), "NPC".to_string()),
        };
    let r: Vec<(&str, String)> = vec![
        ("castleId", castle_id.to_string()),
        ("castleName", name),
        ("ownerName", owner_name),
        ("ownerClan", owner_clan),
        ("castleSide", side.display().to_string()),
    ];
    super::menu::show_admin_html_replace(world, client_id, "castlemanage_selected.htm", &r);
}

fn castle_action(
    world: &mut World,
    client_id: u32,
    gm_object_id: i32,
    full: &str,
    idx: usize,
    action: &str,
    rest: &[&str],
) {
    match action {
        "switchSide" => switch_side(world, client_id, idx),
        "setOwner" => set_owner(world, client_id, gm_object_id, full, idx, rest),
        "takeCastle" => take_castle(world, client_id, idx),
        // --- Siege registration + state (AdminCastle's siege actions) ---
        "showRegWindow" => show_reg_window(world, client_id, gm_object_id, idx),
        "addAttacker" => siege_register(world, client_id, gm_object_id, idx, true),
        "addDeffender" => siege_register(world, client_id, gm_object_id, idx, false),
        // Java quirk: removeAttacker strips the *GM's own* clan, removeDeffender
        // the target's (both through `removeSiegeClan`, gated on a clanned
        // target).
        "removeAttacker" => siege_remove(world, client_id, gm_object_id, idx, true),
        "removeDeffender" => siege_remove(world, client_id, gm_object_id, idx, false),
        "startSiege" => start_siege(world, client_id, idx),
        "stopSiege" => stop_siege(world, client_id, idx),
        _ => {}
    }
}

/// Java `switchSide`: DARK↔LIGHT (a neutral castle can't switch).
fn switch_side(world: &mut World, client_id: u32, idx: usize) {
    let next = match world.castles[idx].side {
        CastleSide::Dark => Some(CastleSide::Light),
        CastleSide::Light => Some(CastleSide::Dark),
        CastleSide::Neutral => None,
    };
    match next {
        Some(side) => {
            world.castles[idx].side = side;
            let castle_id = world.castles[idx].id;
            let _ = world.db.send(DbCommand::UpdateCastleSide {
                castle_id,
                side: side.as_db().to_string(),
            });
        }
        None => helpers::send_sys_message(
            world,
            client_id,
            "You can't switch sides when is castle neutral!",
        ),
    }
    show_castle_menu(world, client_id, idx);
}

/// Java `setOwner`: give the castle to the targeted clanned player's clan (on a
/// chosen side) — ownership + side, the residential skills, and the crest
/// reset.
fn set_owner(
    world: &mut World,
    client_id: u32,
    gm_object_id: i32,
    full: &str,
    idx: usize,
    rest: &[&str],
) {
    let castle_id = world.castles[idx].id;
    let Some(target) = clanned_target(world, gm_object_id) else {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        show_castle_menu(world, client_id, idx);
        return;
    };
    let target_clan_id = clan_of_or_zero(world, target);
    if world
        .clans
        .get(&target_clan_id)
        .is_some_and(|c| c.castle_id > 0)
    {
        helpers::send_sys_message(world, client_id, "This clan already have castle!");
        show_castle_menu(world, client_id, idx);
        return;
    }
    if owner_clan(world, castle_id).is_some() {
        helpers::send_sys_message(
            world,
            client_id,
            "This castle is already taken by another clan!",
        );
        show_castle_menu(world, client_id, idx);
        return;
    }
    let Some(token) = rest.first() else {
        helpers::send_sys_message(world, client_id, "Invalid parameters!!");
        show_castle_menu(world, client_id, idx);
        return;
    };
    // `Enum.valueOf` throws out of the handler for any other word.
    let Some(side) = CastleSide::from_string(token) else {
        super::handler_exception(
            world,
            client_id,
            full,
            &format!(
                "java.lang.IllegalArgumentException: No enum constant org.l2jmobius.gameserver.mechanics.siege.CastleSide.{}",
                token.to_uppercase()
            ),
        );
        return;
    };
    // castle.setSide(side) + castle.setOwner(clan).
    world.castles[idx].side = side;
    let _ = world.db.send(DbCommand::UpdateCastleSide {
        castle_id,
        side: side.as_db().to_string(),
    });
    if let Some(clan) = world.clans.get_mut(&target_clan_id) {
        clan.castle_id = castle_id;
    }
    let _ = world.db.send(DbCommand::UpdateClanCastle {
        clan_id: target_clan_id,
        castle_id,
    });
    // `Castle.setOwner`: reset the crest display, then the skill half — the
    // new owner's online members get the castle's residential skills at once.
    super::super::siege::set_show_npc_crest(world, castle_id, false);
    super::super::clans::grant_residential_skills_to_clan(world, target_clan_id, castle_id);
    show_castle_menu(world, client_id, idx);
}

/// Java `takeCastle`: strip the current owner (`Castle.removeOwner`).
fn take_castle(world: &mut World, client_id: u32, idx: usize) {
    let castle_id = world.castles[idx].id;
    match owner_clan(world, castle_id) {
        Some(clan_id) => {
            if let Some(clan) = world.clans.get_mut(&clan_id) {
                clan.castle_id = 0;
            }
            let _ = world.db.send(DbCommand::UpdateClanCastle {
                clan_id,
                castle_id: 0,
            });
            // Java `removeOwner` reverts the castle to NEUTRAL (`setSide`).
            world.castles[idx].side = CastleSide::Neutral;
            let _ = world.db.send(DbCommand::UpdateCastleSide {
                castle_id,
                side: CastleSide::Neutral.as_db().to_string(),
            });
            // `Castle.removeOwner` → `setOwner(null)`: the crest display
            // resets, then the skill half.
            super::super::siege::set_show_npc_crest(world, castle_id, false);
            super::super::clans::strip_residential_skills_from_clan(world, clan_id, castle_id);
            // `removeOwner` also calls `removeCirclet(clan, residenceId)`.
            super::super::siege::treasury::remove_circlets_from_clan(world, clan_id, castle_id);
        }
        None => helpers::send_sys_message(world, client_id, "Error during removing castle!"),
    }
    show_castle_menu(world, client_id, idx);
}

/// `showRegWindow` → `Siege.listRegisterClan(gm)`: the `SiegeInfo` window.
fn show_reg_window(world: &mut World, client_id: u32, gm_object_id: i32, idx: usize) {
    let castle_id = world.castles[idx].id;
    super::super::siege::list_register_clan(world, client_id, gm_object_id, castle_id);
}

/// `addAttacker`/`addDeffender` → `registerAttacker`/`registerDefender(target,
/// force = true)`, behind a clanned target (`checkTarget`). The refusals go
/// to the target, not the GM: a defender for an NPC-held castle, and a clan
/// already registered. `saveSiegeClan` then skips a castle-owning clan or a
/// full side silently.
fn siege_register(
    world: &mut World,
    client_id: u32,
    gm_object_id: i32,
    idx: usize,
    attacker: bool,
) {
    let Some(target) = clanned_target(world, gm_object_id) else {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let castle_id = world.castles[idx].id;
    let clan_id = clan_of_or_zero(world, target);
    if !attacker && owner_clan(world, castle_id).is_none() {
        let name = world.castles[idx].name.clone();
        if let Some(cid) = helpers::client_for_player(world, target) {
            helpers::send_message(
                world,
                cid,
                &format!("You cannot register as a defender because {name} is owned by NPC."),
            );
        }
        return;
    }
    if world
        .sieges
        .get(&castle_id)
        .is_some_and(|s| s.is_registered(clan_id))
    {
        helpers::send_sm_bare_to_player(
            world,
            target,
            sm_ids::YOU_HAVE_ALREADY_REQUESTED_A_CASTLE_SIEGE,
        );
        return;
    }
    let kind = if attacker {
        SiegeClanType::Attacker
    } else {
        SiegeClanType::DefenderPending
    };
    crate::game_loop::siege::save_siege_clan(world, castle_id, clan_id, kind);
}

/// `removeAttacker`/`removeDeffender` → `removeSiegeClan(Clan)`, behind a
/// clanned target. `removeAttacker` passes the GM's own clan, `removeDeffender`
/// the target's (Java's quirk). Nothing for no clan, the castle's own owner
/// or a clan not registered here.
fn siege_remove(world: &mut World, client_id: u32, gm_object_id: i32, idx: usize, attacker: bool) {
    let Some(target) = clanned_target(world, gm_object_id) else {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let castle_id = world.castles[idx].id;
    let clan_id = clan_of_or_zero(world, if attacker { gm_object_id } else { target });
    if clan_id <= 0
        || world
            .clans
            .get(&clan_id)
            .is_some_and(|c| c.castle_id == castle_id)
    {
        return;
    }
    crate::game_loop::siege::remove_registration(world, castle_id, clan_id);
}

/// `startSiege` → `Siege.startSiege` (needs a registered attacker); the lifecycle
/// (announce, auto-end schedule) lives in [`crate::game_loop::siege`].
fn start_siege(world: &mut World, client_id: u32, idx: usize) {
    let castle_id = world.castles[idx].id;
    if world
        .sieges
        .get(&castle_id)
        .is_some_and(|s| s.has_attackers())
    {
        crate::game_loop::siege::start_siege(world, castle_id);
    } else {
        helpers::send_sys_message(
            world,
            client_id,
            "There is currently not registered any clan for castle siege!",
        );
    }
}

/// `stopSiege` → `Siege.endSiege` (only while in progress).
fn stop_siege(world: &mut World, client_id: u32, idx: usize) {
    let castle_id = world.castles[idx].id;
    if world.sieges.get(&castle_id).is_some_and(|s| s.in_progress) {
        crate::game_loop::siege::end_siege(world, castle_id);
    } else {
        helpers::send_sys_message(
            world,
            client_id,
            "Castle siege is not currently in progress!",
        );
    }
    show_castle_menu(world, client_id, idx);
}

// ---------------------------------------------------------------------------
// `AdminManor` — `//manor`
// ---------------------------------------------------------------------------

/// Port of `admincommandhandlers/AdminManor`: a read-only status page — the
/// manor's current period mode, when it next changes, and each castle's current
/// and next-period seed/crop cost.
///
/// Java builds the castle block into a `StringBuilder` and drops it into
/// `%castleInfo%`; the four `<tr>` rows per castle (name, current cost, next
/// cost, separator) are reproduced verbatim, colours included, because the page
/// is a fixed-width table and the client renders it as authored.
pub(super) fn admin_manor(world: &mut World, client_id: u32) {
    use crate::model::manor::ManorMode;

    let now = commons::util::now_millis();
    // Java `getCurrentModeName()` is `ManorMode.toString()` — the bare enum
    // constant, upper-case.
    let status = match world.manor.mode() {
        ManorMode::Disabled => "DISABLED",
        ManorMode::Modifiable => "MODIFIABLE",
        ManorMode::Maintenance => "MAINTENANCE",
        ManorMode::Approved => "APPROVED",
    };
    // `getNextModeChange()` formats `_nextModeChange` as `dd/MM HH:mm:ss`.
    let change =
        commons::util::format_day_month_time(super::super::manor::next_mode_change_at(world, now));

    // Java iterates `CastleManager.getCastles()`, which is id-ordered.
    let mut castles: Vec<(i32, String)> = world
        .castles
        .iter()
        .map(|c| (c.id, c.name.clone()))
        .collect();
    castles.sort_by_key(|(id, _)| *id);

    let mut info = String::with_capacity(3400);
    for (castle_id, name) in castles {
        let current = super::super::manor::manor_cost(world, castle_id, false);
        let next = super::super::manor::manor_cost(world, castle_id, true);
        info.push_str(&format!(
            "<tr><td>Name:</td><td><font color=008000>{name}</font></td></tr>"
        ));
        info.push_str(&format!(
            "<tr><td>Current period cost:</td><td><font color=FF9900>{} Adena</font></td></tr>",
            helpers::format_amount(current)
        ));
        info.push_str(&format!(
            "<tr><td>Next period cost:</td><td><font color=FF9900>{} Adena</font></td></tr>",
            helpers::format_amount(next)
        ));
        info.push_str(
            "<tr><td><font color=808080>--------------------------</font></td>\
             <td><font color=808080>--------------------------</font></td></tr>",
        );
    }

    super::menu::show_admin_html_replace(
        world,
        client_id,
        "manor.htm",
        &[
            ("status", status.to_string()),
            ("change", change),
            ("castleInfo", info),
        ],
    );
}
