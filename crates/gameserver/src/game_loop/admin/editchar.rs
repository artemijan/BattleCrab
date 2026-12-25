//! `AdminEditChar` — the character info/search windows, rename, party info,
//! pvp flag, clan penalty, fixed stats and the pet/summon subcommands. The
//! IP/dualbox tools (`//find_ip`, `//find_dualbox`, `//tracert`) live in
//! [`super::moderation`]; the field setters (`//setreputation`, `//setpk`,
//! `//setclass`, `//settitle`, …) in [`super::character`].
//!
//! Round 18 compared each command against Java: parsing (`command.substring`
//! where Java uses it, so names keep their spaces), the target gates and the
//! replies are Java's.

use crate::game_loop::admin::find_online_player;
use crate::game_loop::helpers::{send_message, send_sm_bare_to_client};
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::{helpers, npc};
use crate::model::components;

use crate::model::Player;

use crate::game_loop::combat::target;
use crate::network::server_packets::sm_ids;
use crate::world::World;

/// Java `World.getPlayers()`: every player object, offline shops included,
/// name-sorted for a stable listing. (Java sorts by `getUptime`; the port
/// keeps no login stamp, so the order is by name.)
pub(super) fn online_players(world: &World) -> Vec<i32> {
    let mut ids: Vec<i32> = world
        .in_game_player_oids()
        .chain(world.offline_traders.keys().copied())
        .collect();
    ids.sort_by_key(|oid| {
        world
            .objects
            .get_component::<Player>(oid)
            .map(|p| p.name.clone())
            .unwrap_or_default()
    });
    ids.dedup();
    ids
}

/// `ClassListData.getClass(id).getClassName()`, the id itself if the table
/// lacks it.
pub(super) fn class_name(world: &World, class_id: i32) -> String {
    world
        .data
        .class_list
        .class_name(class_id)
        .map_or_else(|| class_id.to_string(), str::to_string)
}

/// HP/MP and CP for an admin read-out, zeroed when the object carries neither
/// component. A panel renders what it can rather than bailing, so both
/// fallbacks are display defaults — never write them back onto a character.
fn panel_vitals(
    world: &World,
    target: i32,
) -> (components::stats::Vitals, components::stats::PlayerVitals) {
    let vit = world
        .objects
        .get_component::<components::stats::Vitals>(&target)
        .copied()
        .unwrap_or(components::stats::Vitals {
            max_hp: 0,
            cur_hp: 0.0,
            max_mp: 0,
            cur_mp: 0.0,
            dead: false,
        });
    let cp = world
        .objects
        .get_component::<components::stats::PlayerVitals>(&target)
        .copied()
        .unwrap_or(components::stats::PlayerVitals {
            max_cp: 0,
            cur_cp: 0.0,
        });
    (vit, cp)
}

/// `AdminEditChar`'s `//fullfood` — fill the targeted **pet**'s food bar.
///
/// Java's gate is `target.isPet()`, which is narrower than "an owned summon": a
/// skill-summoned servitor has no food bar at all (its `PetInfo` fed slot
/// carries its remaining lifetime instead), so targeting one is `INVALID_TARGET`
/// exactly like targeting a player.
pub(super) fn admin_fullfood(world: &mut World, client_id: u32, gm_object_id: i32) {
    let pet = target::current(world, gm_object_id).filter(|oid| {
        world
            .objects
            .has_component::<components::summons::PetOf>(oid)
    });
    let Some(pet_oid) = pet else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };

    // Java `setCurrentFed(getMaxFed())`.
    let owner = {
        let Some(p) = world
            .objects
            .get_component_mut::<components::summons::PetOf>(&pet_oid)
        else {
            send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
            return;
        };
        p.fed = p.max_fed;
        crate::game_loop::servitor::owner_of(world, pet_oid)
    };

    // Java `broadcastStatusUpdate()`. The food bar rides in `PetInfo`, not in a
    // `StatusUpdate`, and only the owner has a pet window to refresh — so this
    // is the packet that actually moves the bar the GM just filled.
    if let Some(owner_oid) = owner {
        crate::game_loop::servitor::send_pet_info(
            world,
            owner_oid,
            pet_oid,
            crate::game_loop::servitor::PetInfoKind::Default,
        );
    }
}

/// `//current_player` (the GM himself) and `//character_info [name]`.
///
/// Java `showCharacterInfo`: a name (`split(" ")[1]`) or `//current_player`
/// names the player explicitly and also runs `activeChar.setTarget(player)`,
/// so the buttons of `charinfo.htm` act on him; a bare `//character_info`
/// describes the selected player and leaves the target alone, or answers
/// `INVALID_TARGET`. A name that is not online falls back to the GM's player
/// target (`showCharacterInfo(activeChar, null)`) and is silent without one.
pub(super) fn admin_character_info(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
    self_only: bool,
) {
    let (target, retarget) = if self_only {
        (object_id, true)
    } else if let Some(name) = args.first() {
        match find_online_player(world, name) {
            Some(t) => (t, true),
            None => match target::current_player(world, object_id) {
                Some(t) => (t, false),
                None => return,
            },
        }
    } else {
        match target::current_player(world, object_id) {
            Some(t) => (t, false),
            None => {
                send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
                return;
            }
        }
    };
    if retarget {
        crate::game_loop::combat::target::set_target(world, client_id, object_id, Some(target));
    }
    gather_character_info(world, client_id, target, "charinfo.htm");
}

/// Java `gatherCharacterInfo(activeChar, player, filename)` — fills
/// `charinfo.htm` or `charedit.htm` (each uses the tokens it has).
fn gather_character_info(world: &mut World, client_id: u32, target: i32, file: &str) {
    let Some(p) = world.objects.get_component::<Player>(&target).cloned() else {
        return;
    };
    // The IP/HWID come off the target's `GameClient`, "N/A"/"Unknown" when
    // there is none, and the GM is told which case it was. An offline trader
    // is the port's detached client — its session is gone but the `Player`
    // stays.
    let (ip, hwid, protocol) = match helpers::client_for_player(world, target) {
        Some(cid) => (
            world
                .clients
                .get(&cid)
                .map(|cs| cs.addr().ip().to_string())
                .unwrap_or_else(|| "N/A".into()),
            world
                .hwids
                .get(&cid)
                .map(|h| h.mac_address.clone())
                .unwrap_or_else(|| "Unknown".into()),
            world
                .protocol_versions
                .get(&cid)
                .copied()
                .unwrap_or(0)
                .to_string(),
        ),
        None => {
            let detached = super::super::commerce::offline_trade::is_offline_trader(world, target);
            send_message(
                world,
                client_id,
                if detached {
                    "Client is detached."
                } else {
                    "Client is null."
                },
            );
            ("N/A".to_string(), "Unknown".to_string(), "NULL".to_string())
        }
    };
    let pos = maybe_position(world, target).unwrap_or(components::space::Position {
        x: 0,
        y: 0,
        z: 0,
        heading: 0,
    });
    let (vit, cp) = panel_vitals(world, target);
    let cs = world
        .objects
        .get_component::<components::stats::CombatStats>(&target)
        .copied()
        .unwrap_or_default();
    let (mp_regen, cp_regen) = crate::game_loop::stats::regen::mp_cp_regen_rates(world, target);
    let spd = world
        .objects
        .get_component::<components::stats::Speeds>(&target)
        .map(|s| s.run_spd)
        .unwrap_or(0.0);
    let pvp_flag = world
        .objects
        .get_component::<components::combat::PvpState>(&target)
        .map(|s| s.flag)
        .unwrap_or(0);
    // `"<a action=\"bypass -h admin_clan_info " + objectId + "\">" + name +
    // "</a>"`, or Java's `String.valueOf(null)`.
    let clan = world
        .clans
        .get(&p.clan_id)
        .filter(|_| p.clan_id != 0)
        .map_or_else(
            || "null".to_string(),
            |c| {
                format!(
                    "<a action=\"bypass -h admin_clan_info {target}\">{}</a>",
                    c.name
                )
            },
        );
    let (load, max_load) = (
        world
            .objects
            .get_component::<crate::model::inventory::Inventory>(&target)
            .map_or(0, |inv| {
                crate::model::inventory::total_load(inv, &world.data)
            }),
        crate::game_loop::stats::weight::max_load(world, target),
    );
    let percent = if max_load > 0 {
        format!("{:.2}", load as f32 / max_load as f32 * 100.0)
    } else {
        "0.00".to_string()
    };
    let al = world.data.admin.access_level(p.access_level);
    let access = format!("{} ({})", al.level, al.name);
    let instance_id = helpers::instance_of(world, target);
    let inst = if instance_id > 0 {
        let name = world
            .instances
            .get(instance_id)
            .and_then(|i| world.data.instance_templates.get(i.template_id))
            .and_then(|t| t.name.clone())
            .unwrap_or_else(|| "UnknownInstance".to_string());
        format!(
            " {name}</td><td><button value=\"Go\" action=\"bypass -h admin_instanceteleport {instance_id}\"width=60 height=20 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\">"
        )
    } else {
        "NONE".to_string()
    };
    let noblesse = if p.is_exalted {
        "Exalted"
    } else if p.is_noble {
        "Noble"
    } else {
        "No"
    };
    let r: Vec<(&str, String)> = vec![
        ("name", p.name.clone()),
        ("level", p.level.to_string()),
        ("clan", clan),
        ("xp", p.exp.to_string()),
        ("sp", p.sp.to_string()),
        ("class", class_name(world, p.class_id)),
        ("ordinal", p.class_id.to_string()),
        ("baseclass", class_name(world, p.base_class_id)),
        ("x", pos.x.to_string()),
        ("y", pos.y.to_string()),
        ("z", pos.z.to_string()),
        ("heading", pos.heading.to_string()),
        ("currenthp", (vit.cur_hp as i64).to_string()),
        ("maxhp", vit.max_hp.to_string()),
        ("reputation", p.reputation.to_string()),
        ("currentmp", (vit.cur_mp as i64).to_string()),
        ("maxmp", vit.max_mp.to_string()),
        ("pvpflag", pvp_flag.to_string()),
        ("currentcp", (cp.cur_cp as i64).to_string()),
        ("maxcp", cp.max_cp.to_string()),
        ("pvpkills", p.pvp_kills.to_string()),
        ("pkkills", p.pk_kills.to_string()),
        ("currentload", load.to_string()),
        ("maxload", max_load.to_string()),
        ("percent", percent),
        ("patk", (cs.p_atk as i64).to_string()),
        ("matk", (cs.m_atk as i64).to_string()),
        ("pdef", (cs.p_def as i64).to_string()),
        ("mdef", (cs.m_def as i64).to_string()),
        ("accuracy", cs.accuracy.to_string()),
        ("evasion", cs.evasion.to_string()),
        ("critical", (cs.crit_hit as i64).to_string()),
        // `getRunSpeed()` is a double: "180.0".
        ("runspeed", format!("{spd:?}")),
        ("patkspd", cs.p_atk_spd.to_string()),
        ("matkspd", cs.m_atk_spd.to_string()),
        // `String.valueOf(double)`: "3.0", not "3".
        (
            "hpregen",
            format!(
                "{:?}",
                crate::game_loop::stats::regen::hp_regen_rate(world, target)
            ),
        ),
        ("mpregen", format!("{mp_regen:?}")),
        ("cpregen", format!("{cp_regen:?}")),
        ("access", access),
        ("account", p.account.clone()),
        ("ip", ip),
        ("protocol", protocol),
        ("hwid", hwid),
        ("ai", player_intention_name(world, target).into()),
        (
            "autoplay",
            if !world.cfg.auto_play.enabled {
                String::new()
            } else if crate::game_loop::automation::play::is_auto_playing(world, target) {
                "<br1>AutoPlay: Enabled".into()
            } else {
                "<br1>AutoPlay: Disabled".into()
            },
        ),
        ("inst", inst),
        ("noblesse", noblesse.to_string()),
    ];
    super::menu::show_admin_html_replace(world, client_id, file, &r);
}

/// One `charlist`/`charfind`/`ipfind` table row: a name link to
/// `admin_character_info` (greyed for an offline shop), class name, level.
pub(super) fn char_row(world: &World, p: &Player) -> String {
    let shown = if super::super::commerce::offline_trade::is_offline_trader(world, p.object_id) {
        format!("<font color=\"808080\">{}</font>", p.name)
    } else {
        p.name.clone()
    };
    format!(
        "<tr><td width=80><a action=\"bypass -h admin_character_info {}\">{shown}</a></td><td width=110>{}</td><td width=40>{}</td></tr>",
        p.name,
        class_name(world, p.class_id),
        p.level
    )
}

/// `//character_list` and `//show_characters <page>` (`substring(22)`, a
/// `page=` prefix stripped): the paginated roster on `charlist.htm`, 20 a
/// page (Java `listCharacters`). `//show_characters` without a page is the
/// usage line; a page that is not a number is Java's uncaught
/// `NumberFormatException` — nothing.
pub(super) fn admin_show_characters(world: &mut World, client_id: u32, full: &str) {
    let Some(val) = full.get(22..) else {
        send_message(world, client_id, "Usage: //show_characters <page_number>");
        return;
    };
    let Ok(page) = val.replace("page=", "").parse::<i32>() else {
        return;
    };
    admin_character_list(world, client_id, page);
}

/// Java `listCharacters(activeChar, page)`, through `PageBuilder`: a page past
/// the end shows the last one, and the pager only appears past one page.
pub(super) fn admin_character_list(world: &mut World, client_id: u32, page: i32) {
    const PER_PAGE: usize = 20;
    let ids = online_players(world);
    let pages = ids.len().div_ceil(PER_PAGE) as i32;
    let page = page.clamp(0, (pages - 1).max(0)) as usize;
    let players: String = ids
        .iter()
        .skip(page * PER_PAGE)
        .take(PER_PAGE)
        .filter_map(|oid| world.objects.get_component::<Player>(oid))
        .map(|p| char_row(world, p))
        .collect();
    let pages_block = if pages > 1 {
        format!(
            "<table width=280 cellspacing=0><tr>{}</tr></table>",
            super::spawn::next_prev_pager(
                "bypass -h admin_show_characters",
                page as i32,
                pages,
                " page="
            )
        )
    } else {
        String::new()
    };
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "charlist.htm",
        &[("players", players), ("pages", pages_block)],
    );
}

/// `//find_character <name>` (`substring(21)`) — case-insensitive substring
/// match on `charfind.htm`, at most 21 rows (Java `findCharacter`).
///
/// The main menu's "Find" button is `admin_find_character $qbox`, so an empty
/// quick box arrives with no argument and [`super::quick_box_player_name`]
/// stands the targeted player in for the missing name. With nothing targeted
/// this keeps Java's usage line + full character list.
pub(super) fn admin_find_character(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let typed: Vec<&str> = full.get(21..).map_or(Vec::new(), |s| vec![s]);
    let Some(needle) = super::quick_box_player_name(world, object_id, &typed) else {
        send_message(world, client_id, "Usage: //find_character <character_name>");
        admin_character_list(world, client_id, 0);
        return;
    };
    let mut rows = String::new();
    let mut found = 0;
    for oid in online_players(world) {
        let Some(p) = world.objects.get_component::<Player>(&oid) else {
            continue;
        };
        if p.name.to_lowercase().contains(&needle) {
            rows.push_str(&char_row(world, p));
            found += 1;
        }
        if found > 20 {
            break;
        }
    }
    let (number, end) = match found {
        0 => ("0".to_string(), "s. Please try again."),
        n if n > 20 => (
            " more than 20".to_string(),
            "s.<br>Please refine your search to see all of the results.",
        ),
        1 => ("1".to_string(), "."),
        n => (n.to_string(), "s."),
    };
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "charfind.htm",
        &[
            ("results", rows),
            ("number", number),
            ("end", end.to_string()),
        ],
    );
}

/// `//find_account <name>` (`substring(19)`) — the named online player's
/// account and every character on it (`getAccountChars`, offline ones
/// included) on `accountinfo.htm`. An unknown name is Java's caught
/// exception: the usage line and the character list.
pub(super) fn admin_find_account(world: &mut World, client_id: u32, full: &str) {
    let Some((name, target)) = full
        .get(19..)
        .and_then(|name| find_online_player(world, name).map(|t| (name, t)))
    else {
        send_message(world, client_id, "Usage: //find_account <player_name>");
        admin_character_list(world, client_id, 0);
        return;
    };
    let Some(account) = world
        .objects
        .get_component::<Player>(&target)
        .map(|p| p.account.clone())
    else {
        return;
    };
    // `Player.getAccountChars()`: the account's other characters, as the
    // session read them at login.
    let mut chars: Vec<(i32, String)> = helpers::client_for_player(world, target)
        .and_then(|cid| match world.clients.get(&cid) {
            Some(crate::session::ClientSession::InGame(s)) => Some(s.account_chars().to_vec()),
            _ => None,
        })
        .unwrap_or_default();
    chars.sort();
    let characters = chars
        .into_iter()
        .map(|(_, n)| n)
        .collect::<Vec<_>>()
        .join("<br1>");
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "accountinfo.htm",
        &[
            ("account", account),
            ("player", name.to_string()),
            ("characters", characters),
        ],
    );
}

/// `//edit_character [name]` — `charedit.htm` for the named online player or
/// the targeted one (Java `editCharacter`); a name not online is silent, no
/// name and no player target is `INVALID_TARGET`.
pub(super) fn admin_edit_character(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) {
    let target = match args.first() {
        Some(name) => find_online_player(world, name),
        None => match target::current_player(world, object_id) {
            Some(t) => Some(t),
            None => {
                send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
                return;
            }
        },
    };
    if let Some(target) = target {
        gather_character_info(world, client_id, target, "charedit.htm");
    }
}

/// `//changename <newname>` (`substring(17)`, spaces kept) — rename the
/// targeted player. No player target is silent; a taken name (online or
/// not) is refused.
pub(super) fn admin_changename(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let Some(new_name) = full.get(17..).map(str::to_string) else {
        send_message(world, client_id, "Usage: //setname new_name_for_target");
        return;
    };
    let Some(target) = target::current_player(world, object_id) else {
        return;
    };
    if crate::game_loop::character::rename::name_exists(world, &new_name) {
        send_message(
            world,
            client_id,
            &format!("Warning, player {new_name} already exists"),
        );
        return;
    }
    crate::game_loop::character::rename::rename(world, target, &new_name);
    send_message(world, client_id, &format!("Changed name to {new_name}"));
    if let Some(target_client) = crate::game_loop::helpers::client_for_player(world, target) {
        send_message(world, target_client, "Your name has been changed by a GM.");
    }
    // CharInfo to nearby so the new name shows on other clients too.
    super::visibility::update_region(world, target);
}

/// `//set_pvp_flag` — toggle the target **playable**'s PvP flag (Java
/// `updatePvPFlag(abs(flag - 1))`; a summon flags its owner).
pub(super) fn admin_set_pvp_flag(world: &mut World, client_id: u32, object_id: i32) {
    let Some(target) =
        target::current(world, object_id).filter(|&t| helpers::is_playable(world, t))
    else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    // A summon's flag is its owner's (`Summon.getPvpFlag`/`updatePvPFlag`).
    let flagged = crate::game_loop::servitor::owner_of(world, target).unwrap_or(target);
    let cur = world
        .objects
        .get_component::<components::combat::PvpState>(&flagged)
        .map_or(0, |s| s.flag);
    let next = (cur as i32 - 1).unsigned_abs() as u8;
    crate::game_loop::combat::pvp::update_pvp_flag(world, flagged, next);
}

/// `//partyinfo [name]` (`substring(16)`) — the named or targeted player's
/// party on `partyinfo.htm` (Java `gatherPartyInfo`).
pub(super) fn admin_partyinfo(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let target = full
        .get(16..)
        .and_then(|name| find_online_player(world, name))
        .or_else(|| target::current(world, object_id));
    let Some(target) = target.filter(|t| world.objects.has_component::<Player>(t)) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let target_name = helpers::player_name_or_empty(world, target);
    let Some(components::social::PartyRef(pid)) = world
        .objects
        .get_component::<components::social::PartyRef>(&target)
        .copied()
    else {
        send_message(
            world,
            client_id,
            &format!("{target_name} is not in a party."),
        );
        return;
    };
    let Some(party) = world.parties.get(&pid) else {
        return;
    };
    let members = party.members.clone();
    let leader = members.first().copied();
    // `PartyDistributionType.name().replace('_', ' ')`.
    let loot = {
        use crate::model::party::LootRule;
        match party.distribution {
            LootRule::FindersKeepers => "FINDERS KEEPERS",
            LootRule::Random => "RANDOM",
            LootRule::RandomIncludingSpoil => "RANDOM INCLUDING SPOIL",
            LootRule::ByTurn => "BY TURN",
            LootRule::ByTurnIncludingSpoil => "BY TURN INCLUDING SPOIL",
        }
    };
    let mut text = String::from(
        "<tr><td><table width=290 border=0 cellpadding=2 bgcolor=333333><tr>\
         <td width=30 align=center><font color=\"LEVEL\">Lvl</font></td><td width=20></td>\
         <td width=110><font color=\"LEVEL\">Name</font></td>\
         <td width=110 align=center><font color=\"LEVEL\">Class</font></td>\
         </tr></table></td></tr>",
    );
    let mut color = true;
    for oid in members {
        let Some(p) = world.objects.get_component::<Player>(&oid) else {
            continue;
        };
        text.push_str(&format!(
            "<tr><td><table width=290 border=0 {}cellpadding=2><tr><td width=30 align=center>{}</td>",
            if color { "bgcolor=000000 " } else { "" },
            p.level
        ));
        if Some(oid) == leader {
            text.push_str("<td width=20 align=center><img src=\"L2UI_CH3.party_leadericon\" width=12 height=12></td>");
        } else {
            text.push_str("<td width=20></td>");
        }
        text.push_str(&format!(
            "<td width=110><a action=\"bypass -h admin_character_info {0}\">{0}</a></td><td width=110 align=center>{1}</td></tr></table></td></tr>",
            p.name,
            class_name(world, p.class_id)
        ));
        color = !color;
    }
    let loot_info = format!(
        "<tr><td><table width=290 border=0 cellpadding=0 bgcolor=000000><tr><td align=center><font color=\"LEVEL\">Loot:</font> {loot}</td></tr></table></td></tr>"
    );
    let recall = format!(
        "<button value=\"Recall Party\" action=\"bypass -h admin_recall_party_menu {target_name}\" width=\"80\" height=\"27\" back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\">"
    );
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "partyinfo.htm",
        &[
            ("party_loot", loot_info),
            ("player", target_name),
            ("party", text),
            ("recall_party", recall),
        ],
    );
}

/// `AdminEditChar`'s `//setparam <stat> <value>` / `//unsetparam <stat>` — set
/// or clear a fixed-value override on one of the target creature's stats
/// (Java `CreatureStat.addFixedValue`/`removeFixedValue`), then recompute.
/// `maxHp`/`maxMp` compute on a separate path and aren't overridable here.
pub(super) fn admin_setparam(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
    set: bool,
) {
    let syntax = if set {
        "Syntax: //setparam <stat> <value>"
    } else {
        "Syntax: //unsetparam <stat>"
    };
    // Java: no creature target → INVALID_TARGET, before any parsing.
    let Some(target) = target::current(world, object_id).filter(|oid| {
        world
            .objects
            .has_component::<components::stats::StatModifiers>(oid)
    }) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let Some(&name) = args.first() else {
        send_message(world, client_id, syntax);
        return;
    };
    if set && args.len() < 2 {
        send_message(world, client_id, syntax);
        return;
    }
    let Some(stat) = stat_from_name(name) else {
        send_message(world, client_id, "Couldn't find such stat!");
        return;
    };
    if set {
        let Some(value) = helpers::nth_arg::<f64>(args, 1) else {
            send_message(world, client_id, syntax);
            return;
        };
        if value < 0.0 {
            send_message(world, client_id, "Non negative values are only allowed!");
            return;
        }
        if let Some(m) = world
            .objects
            .get_component_mut::<components::stats::StatModifiers>(&target)
        {
            m.fixed.insert(stat, value);
        }
        send_message(
            world,
            client_id,
            &format!("Fixed stat: {} has been set to {value:?}", stat_label(stat)),
        );
    } else {
        if let Some(m) = world
            .objects
            .get_component_mut::<components::stats::StatModifiers>(&target)
        {
            m.fixed.remove(&stat);
        }
        send_message(
            world,
            client_id,
            &format!("Fixed stat: {} has been removed.", stat_label(stat)),
        );
    }
    helpers::recalculate_player_stats_and_vitals(world, target);
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
}

/// The settable stats: `(Stat, enum name, xml value)`. Java matches either
/// spelling case-insensitively and prints the enum name.
const SETTABLE_STATS: [(crate::model::stats::Stat, &str, &str); 14] = {
    use crate::model::stats::Stat;
    [
        (Stat::PhysicalAttack, "PHYSICAL_ATTACK", "pAtk"),
        (Stat::PhysicalDefence, "PHYSICAL_DEFENCE", "pDef"),
        (Stat::MagicalAttack, "MAGIC_ATTACK", "mAtk"),
        (Stat::MagicalDefence, "MAGICAL_DEFENCE", "mDef"),
        (
            Stat::PhysicalAttackSpeed,
            "PHYSICAL_ATTACK_SPEED",
            "pAtkSpd",
        ),
        (Stat::MagicAttackSpeed, "MAGIC_ATTACK_SPEED", "mAtkSpd"),
        (Stat::CriticalRate, "CRITICAL_RATE", "critRate"),
        (Stat::MagicCriticalRate, "MAGIC_CRITICAL_RATE", "mCritRate"),
        (Stat::AccuracyCombat, "ACCURACY_COMBAT", "accCombat"),
        (Stat::AccuracyMagic, "ACCURACY_MAGIC", "accMagic"),
        (Stat::EvasionRate, "EVASION_RATE", "rEvas"),
        (Stat::MagicEvasionRate, "MAGIC_EVASION_RATE", "mEvas"),
        (Stat::RunSpeed, "RUN_SPEED", "runSpd"),
        (Stat::WalkSpeed, "WALK_SPEED", "walkSpd"),
    ]
};

/// `player.getAI().getIntention().name()` read off the port's player state:
/// a cast in flight (`CAST`, `useMagic`'s intention; the port keeps the one
/// the cast resumes as the `Intent`), else the standing intent (attack /
/// cast / interact / pick-up / follow), else the ordered walk (`MOVE_TO`,
/// [`crate::game_loop::space::position::is_move_to_intention`]), sitting
/// (`REST`), else `IDLE`. A follow or a walk no intention ordered is not an
/// intention of its own: a walk-to-cast's follow left running and a move the
/// AI made show the intention as it is. A player's AI is never `ACTIVE`: it
/// starts `IDLE` (`AbstractAI._intention`), and `PlayerAI.onIntentionActive`
/// is `setIntention(IDLE)`, so every `setIntention(ACTIVE)` that ends a move
/// (`onActionArrived`), a teleport or a lost target lands on `IDLE` too.
pub(crate) fn player_intention_name(world: &World, oid: i32) -> &'static str {
    use crate::model::PlayerIntent;
    if world
        .objects
        .has_component::<components::combat::Casting>(&oid)
    {
        return "CAST";
    }
    if let Some(intent) = world
        .objects
        .get_component::<components::combat::Intent>(&oid)
    {
        return match intent.0 {
            PlayerIntent::Attack { .. } => "ATTACK",
            PlayerIntent::Cast { .. } => "CAST",
            PlayerIntent::Interact { .. } => "INTERACT",
            PlayerIntent::PickUp { .. } => "PICK_UP",
            PlayerIntent::Follow { .. } => "FOLLOW",
        };
    }
    if crate::game_loop::space::position::is_move_to_intention(world, oid) {
        return "MOVE_TO";
    }
    if world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.sitting)
    {
        return "REST";
    }
    "IDLE"
}

/// `target.getAI().getIntention().name()` for a summon, read off the port's
/// summon state: an owner-ordered cast still walking in (`CAST`), a pick-up
/// order (`PICK_UP`), the AI's attack, the follow, a move under way
/// (`MOVE_TO`), Hold (`setFollowStatus(false)` is `setIntention(IDLE)`), else
/// `ACTIVE`.
fn summon_intention_name(world: &World, oid: i32) -> &'static str {
    use crate::model::npc::{NpcAi, NpcIntention};
    if world
        .objects
        .has_component::<components::summons::SummonCastOrder>(&oid)
    {
        return "CAST";
    }
    if world
        .objects
        .has_component::<components::summons::SummonPickup>(&oid)
    {
        return "PICK_UP";
    }
    if world
        .objects
        .get_component::<NpcAi>(&oid)
        .is_some_and(|ai| ai.intention == NpcIntention::Attack)
    {
        return "ATTACK";
    }
    if world
        .objects
        .get_component::<components::summons::ServitorOf>(&oid)
        .is_some_and(|s| s.following)
    {
        return "FOLLOW";
    }
    if world
        .objects
        .has_component::<components::space::Movement>(&oid)
    {
        return "MOVE_TO";
    }
    if world
        .objects
        .has_component::<components::summons::SummonHold>(&oid)
    {
        return "IDLE";
    }
    "ACTIVE"
}

/// Map a `//setparam` stat token to the engine [`Stat`](crate::model::stats::Stat).
fn stat_from_name(name: &str) -> Option<crate::model::stats::Stat> {
    SETTABLE_STATS
        .iter()
        .find(|(_, e, v)| name.eq_ignore_ascii_case(e) || name.eq_ignore_ascii_case(v))
        .map(|(s, ..)| *s)
}

fn stat_label(stat: crate::model::stats::Stat) -> &'static str {
    SETTABLE_STATS
        .iter()
        .find(|(s, ..)| *s == stat)
        .map_or("", |(_, e, _)| e)
}

/// `//remove_clan_penalty join|create <name>` — clear a clan cooldown on the
/// named character: in memory when online, else on the `characters` row.
/// Exactly three tokens, else the usage line.
///
/// **J, fixed:** Java's offline `UPDATE characters SET clan_create_expiry_time
/// WHERE …` has no `= 0`, so it is an SQL error and the penalty stays, while
/// the GM is still told it was removed. The port writes the `0`.
pub(super) fn admin_remove_clan_penalty(world: &mut World, client_id: u32, args: &[&str]) {
    let [kind, name] = args else {
        send_message(
            world,
            client_id,
            "Usage: //remove_clan_penalty join|create charname",
        );
        return;
    };
    let create = kind.eq_ignore_ascii_case("create");
    if let Some(target) = find_online_player(world, name) {
        if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
            if create {
                p.clan_create_expiry_time = 0;
            } else {
                p.clan_join_expiry_time = 0;
            }
        }
    } else if let Some(char_id) = crate::game_loop::mail::char_id_by_name(world, name) {
        let cmd = if create {
            crate::db::DbCommand::UpdateCharClanCreateExpiry { char_id, expiry: 0 }
        } else {
            crate::db::DbCommand::UpdateCharClanJoinExpiry { char_id, expiry: 0 }
        };
        let _ = world.db.send(cmd);
    }
    send_message(
        world,
        client_id,
        &format!("Clan penalty successfully removed to character: {name}"),
    );
}

// ---------------------------------------------------------------------------
// Pet / summon subcommands + `//rec`
// ---------------------------------------------------------------------------

/// `//rec <n>` (`substring(10)`) — set the targeted player's Recommend count
/// (Java `setRecomHave` + `broadcastUserInfo` + both messages). Java's
/// try/catch prints the usage line for a bad number *and* for no target at
/// all (the null target throws); a non-player target is `INVALID_TARGET`.
pub(super) fn admin_rec(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let usage = "Usage: //rec number";
    let Some(val) = args.first().and_then(|a| a.parse::<i32>().ok()) else {
        send_message(world, client_id, usage);
        return;
    };
    let Some(target) = target::current(world, object_id) else {
        send_message(world, client_id, usage);
        return;
    };
    if !world.objects.has_component::<Player>(&target) {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    }
    // Java clamps inside the setter — `setRecomHave` is
    // `Math.min(Math.max(value, 0), 255)` — so `//rec 99999` lands on 255 and
    // `//rec -5` on 0 rather than storing the number typed (GitHub #7).
    let val = crate::game_loop::character::reco::clamp_reco(val);
    let name = world
        .objects
        .get_component_mut::<Player>(&target)
        .map(|p| {
            p.rec_have = val;
            p.name.clone()
        })
        .unwrap_or_default();
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
    if let Some(cid) = helpers::client_for_player(world, target) {
        send_message(
            world,
            cid,
            &format!("A GM changed your Recommend points to {val}"),
        );
    }
    send_message(
        world,
        client_id,
        &format!("{name}'s Recommend changed to {val}"),
    );
}

/// The targeted summon's (npc_oid, owner_oid), if the target is one.
fn targeted_summon(world: &World, object_id: i32) -> Option<(i32, i32)> {
    let target = target::current(world, object_id)?;
    let owner = crate::game_loop::servitor::owner_of(world, target)?;
    Some((target, owner))
}

/// `//unsummon` — dismiss the targeted pet/servitor (Java
/// `Summon.unSummon(owner)`).
pub(super) fn admin_unsummon(world: &mut World, client_id: u32, object_id: i32) {
    let Some((summon, owner)) = targeted_summon(world, object_id) else {
        send_message(world, client_id, "Usable only with Pets/Summons");
        return;
    };
    // Capture a pet's state first (Java `unSummon` → `storeMe`); no-op for a
    // servitor.
    if crate::game_loop::servitor::pet_of(world, owner) == Some(summon) {
        crate::game_loop::servitor::sync_pet_row(world, owner);
    }
    crate::game_loop::servitor::unsummon(world, summon);
}

/// `//summon_info` — the `petinfo.htm` state dump for the targeted summon
/// (Java `gatherSummonInfo`).
pub(super) fn admin_summon_info(world: &mut World, client_id: u32, object_id: i32) {
    let Some((summon_oid, owner)) = targeted_summon(world, object_id) else {
        send_message(world, client_id, "Invalid target.");
        return;
    };
    let npc = world
        .objects
        .get_component::<crate::model::npc::Npc>(&summon_oid);
    let (name, npc_level, race) = npc
        .and_then(|n| n.template(&world.data))
        .map(|t| (t.name.clone(), t.level, super::npc_info::race_name(t)))
        .unwrap_or(("".into(), 0, "null"));
    let pet = world
        .objects
        .get_component::<components::summons::PetOf>(&summon_oid)
        .copied();
    let (cur_hp, max_hp, cur_mp, max_mp) = world
        .objects
        .get_component::<components::stats::Vitals>(&summon_oid)
        .map_or((0, 0, 0, 0), |v| {
            (v.cur_hp as i32, v.max_hp, v.cur_mp as i32, v.max_mp)
        });
    let owner_name = helpers::player_name_or_empty(world, owner);
    let (level, exp) = pet.map_or((npc_level, 0), |p| (p.level, p.exp));
    // The owner's object id: Java's `target.asPlayer().getObjectId()`, which
    // `//show_pet_inv` resolves back through `World.getPet(ownerId)`.
    let (class, inv, food, load) = if let Some(p) = pet {
        let load = world
            .objects
            .get_component::<crate::model::inventory::Inventory>(&summon_oid)
            .map_or(0, |inv| {
                crate::model::inventory::total_load(inv, &world.data)
            });
        (
            "Pet",
            format!(" <a action=\"bypass admin_show_pet_inv {owner}\">view</a>"),
            format!("{}/{}", p.fed, p.max_fed),
            format!(
                "{load}/{}",
                crate::game_loop::stats::weight::max_load(world, summon_oid)
            ),
        )
    } else {
        (
            "Servitor",
            "none".to_string(),
            "N/A".to_string(),
            "N/A".to_string(),
        )
    };
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "petinfo.htm",
        &[
            ("name", name),
            ("level", level.to_string()),
            ("exp", exp.to_string()),
            (
                "owner",
                format!(
                    " <a action=\"bypass -h admin_character_info {owner_name}\">{owner_name}</a>"
                ),
            ),
            ("class", class.to_string()),
            ("ai", summon_intention_name(world, summon_oid).to_string()),
            ("hp", format!("{cur_hp}/{max_hp}")),
            ("mp", format!("{cur_mp}/{max_mp}")),
            // A summon's reputation is its owner's (`Summon.getReputation`).
            (
                "karma",
                world
                    .objects
                    .get_component::<Player>(&owner)
                    .map_or(0, |p| p.reputation)
                    .to_string(),
            ),
            // `getTemplate().getRace().toString()`.
            ("race", race.to_string()),
            ("inv", inv),
            ("food", food),
            ("load", load),
        ],
    );
}

/// `//summon_setlvl <n>` (`substring(20)`) — set the targeted *pet*'s level by
/// moving its exp to `exp_for_level(n)` (Java add/removeExp), then re-run the
/// per-level stat row and the collar-enchant sync. Java swallows every
/// parse error and unknown level silently.
pub(super) fn admin_summon_setlvl(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) {
    let Some((pet_oid, owner)) = targeted_summon(world, object_id).filter(|(oid, _)| {
        world
            .objects
            .has_component::<components::summons::PetOf>(oid)
    }) else {
        send_message(world, client_id, "Usable only with Pets");
        return;
    };
    let Some(level) = args.first().and_then(|a| a.parse::<i32>().ok()) else {
        return;
    };
    let npc_id = npc::npc_id_of(world, pet_oid).unwrap_or(0);
    let Some((exp, max_fed)) = world.data.pet_data.get(npc_id).and_then(|t| {
        t.level_row(level)
            .map(|_| (t.exp_for_level(level), t.max_meal(level)))
    }) else {
        return;
    };
    if let Some(p) = world
        .objects
        .get_component_mut::<components::summons::PetOf>(&pet_oid)
    {
        p.level = level;
        p.exp = exp;
        p.max_fed = max_fed;
        p.fed = p.fed.min(max_fed);
    }
    crate::game_loop::servitor::recalculate_pet_stats(world, pet_oid);
    crate::game_loop::servitor::sync_collar_enchant(world, owner, pet_oid);
}

/// `//show_pet_inv [ownerObjectId]` — `GMViewItemList` of the targeted pet's
/// own inventory (or the pet of the player with the given object id).
pub(super) fn admin_show_pet_inv(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    // Java's argument is the *owner's* object id (`World.getPet(ownerId)`); a
    // missing or bad one falls back to the target.
    let pet_oid = match helpers::nth_arg::<i32>(args, 0) {
        Some(owner) => crate::game_loop::servitor::pet_of(world, owner),
        None => targeted_summon(world, object_id)
            .map(|(oid, _)| oid)
            .filter(|oid| {
                world
                    .objects
                    .has_component::<components::summons::PetOf>(oid)
            }),
    };
    let Some(pet_oid) = pet_oid else {
        send_message(world, client_id, "Usable only with Pets");
        return;
    };
    let name = npc::npc_name_or_empty(world, pet_oid);
    // Java's `GMViewItemList(Pet)` ctor: `cha.getInventoryLimit()`, which for a
    // pet is `Config.INVENTORY_MAXIMUM_PET`.
    let limit = world.cfg.npc.inventory_maximum_pet as i32;
    let Some(inv) = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&pet_oid)
    else {
        return;
    };
    // The pet's items belong to its owner (`PetInventory.getOwnerId`).
    let owner = crate::game_loop::servitor::owner_of(world, pet_oid).unwrap_or(0);
    let rows = crate::game_loop::items::conditions::pet_owner_rows(world, owner, inv.items());
    let pkt =
        crate::network::enter_world::gm_view_item_list(1, &name, inv, &world.data, limit, &rows);
    helpers::send_to_client(world, client_id, pkt);
}

// ---------------------------------------------------------------------------
// Quest admin (`AdminShowQuests` / `AdminQuest`, category-4 sweep)
// ---------------------------------------------------------------------------

/// `AdminShowQuests`' target: the named online player when a name was given,
/// else the current target when it is a player. Round 21: the port fell back
/// to the target when the name missed, and to the GM himself; Java answers
/// `INVALID_TARGET`.
fn quest_target(world: &World, object_id: i32, args: &[&str]) -> Option<i32> {
    match args.first() {
        Some(name) => find_online_player(world, name),
        None => target::current_player(world, object_id),
    }
}

/// `State` → the editor's `_states` (`CREATED`/`STARTED`/`COMPLETED`).
fn state_label(state: u8) -> &'static str {
    match state {
        crate::model::quest::state::STARTED => "STARTED",
        crate::model::quest::state::COMPLETED => "COMPLETED",
        _ => "CREATED",
    }
}

/// `AdminShowQuests`' `//charquestmenu` — **three pages**, not one table.
///
/// * `//charquestmenu [<player>]` — the menu: Main/Back, then CREATED /
///   STARTED / COMPLETED / All buttons and a "by quest number" edit box.
/// * `//charquestmenu <player> 0|1|2` — the quests in that state, each a link;
///   `3` is the full list.
/// * `//charquestmenu <player> <quest_name>` — the editor for one quest: its
///   state, every var with its own Set/Del buttons, the two "Quest Complete"
///   buttons (repeatable and not) and a delete.
/// * `//charquestmenu <player> <quest_id> custom` — the same by quest number,
///   or the Create buttons when the player has no state for it.
///
/// Java tells the modes apart by the argument: `0`/`1`/`2`/`3` are numbers,
/// anything containing `_` is a quest name, and a trailing `custom` the
/// by-number page; anything else is the menu.
///
/// The data comes from the live `Quests` component rather than Java's
/// `character_quests` query, so an unsaved change shows immediately.
pub(super) fn admin_charquestmenu(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) {
    let Some(target) = quest_target(world, object_id, args) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let name = helpers::player_name_or_empty(world, target);
    // `cmdParams[2]`, and `cmdParams[3] == "custom"`.
    let mode = args.get(1).copied();
    let custom = args.get(2).is_some_and(|a| *a == "custom");
    let html = match mode {
        Some(m) if custom => match m.parse::<i32>() {
            Ok(number) => quest_by_number(world, target, &name, number),
            Err(_) => {
                send_message(world, client_id, "There was an error.");
                return;
            }
        },
        Some("0") => quest_state_list(
            world,
            target,
            &name,
            Some(crate::model::quest::state::CREATED),
        ),
        Some("1") => quest_state_list(
            world,
            target,
            &name,
            Some(crate::model::quest::state::STARTED),
        ),
        Some("2") => quest_state_list(
            world,
            target,
            &name,
            Some(crate::model::quest::state::COMPLETED),
        ),
        Some("3") => quest_state_list(world, target, &name, None),
        Some(quest) if quest.contains('_') => quest_editor(world, target, &name, quest),
        _ => quest_first_menu(&name, target),
    };
    super::menu::send_admin_html_content(world, client_id, &html);
}

/// `showFirstQuestMenu` — the landing page.
fn quest_first_menu(name: &str, target: i32) -> String {
    let button = |label: &str, arg: &str| {
        format!(
            "<tr><td><button value=\"{label}\" action=\"bypass -h admin_charquestmenu {name} {arg}\" \
             width=85 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr>"
        )
    };
    format!(
        "<html><body>\
         <table width=270>\
         <tr><td width=45><button value=\"Main\" action=\"bypass admin_admin\" width=45 height=21 \
         back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td>\
         <td width=180><center>Player: {name}</center></td>\
         <td width=45><button value=\"Back\" action=\"bypass admin_admin6\" width=45 height=21 \
         back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr></table>\
         Quest Menu for <font color=\"LEVEL\">{name}</font> (ID:{target})<br><center>\
         <table width=250>{created}{started}{completed}{all}\
         <tr><td><br><br>Manual Edit by Quest number:<br></td></tr>\
         <tr><td><edit var=\"qn\" width=50 height=15><br>\
         <button value=\"Edit\" action=\"bypass -h admin_charquestmenu {name} $qn custom\" width=50 \
         height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr>\
         </table></center></body></html>",
        created = button("CREATED", "0"),
        started = button("STARTED", "1"),
        completed = button("COMPLETED", "2"),
        all = button("All", "3"),
    )
}

/// `showQuestMenu`'s `var` and `full` arms — the quests in one state, or all of
/// them, each linking to its editor.
fn quest_state_list(world: &World, target: i32, name: &str, state: Option<u8>) -> String {
    let mut rows = String::new();
    if let Some(q) = world
        .objects
        .get_component::<components::social::Quests>(&target)
    {
        let mut entries: Vec<_> =
            q.0.iter()
                .filter(|(_, st)| state.is_none_or(|want| st.state == want))
                .collect();
        entries.sort_by(|a, b| a.0.cmp(b.0));
        for (quest, _) in entries {
            rows.push_str(&format!(
                "<tr><td><a action=\"bypass -h admin_charquestmenu {name} {quest}\">{quest}</a></td></tr>"
            ));
        }
    }
    let header = match state {
        None => format!(
            "<table width=250><tr><td>Full Quest List for <font color=\"LEVEL\">{name}</font> \
             (ID:{target})</td></tr>"
        ),
        Some(s) => format!(
            "Character: <font color=\"LEVEL\">{name}</font><br>Quests with state: \
             <font color=\"LEVEL\">{}</font><br><table width=250>",
            crate::model::quest::state::name(s)
        ),
    };
    format!("<html><body>{header}{rows}</table></body></html>")
}

/// `showQuestMenu`'s `name` arm — the per-quest editor.
fn quest_editor(world: &World, target: i32, name: &str, quest: &str) -> String {
    let st = world
        .objects
        .get_component::<components::social::Quests>(&target)
        .and_then(|q| q.0.get(quest).cloned());
    quest_editor_page(name, quest, st.as_ref(), 120)
}

/// The editor of one quest; Java draws its buttons 120 wide on the by-name
/// page and 100 on the by-number one.
fn quest_editor_page(
    name: &str,
    quest: &str,
    st: Option<&crate::model::quest::QuestState>,
    width: i32,
) -> String {
    // Round 21: a CREATED quest read "START" (the DB name upper-cased).
    let state = st.map_or("CREATED", |s| state_label(s.state));
    let rows = quest_var_rows(st, name, quest);
    format!(
        "<html><body>\
         Character: <font color=\"LEVEL\">{name}</font><br>\
         Quest: <font color=\"LEVEL\">{quest}</font><br>\
         State: <font color=\"LEVEL\">{state}</font><br><br>\
         <center><table width=250>\
         <tr><td>Var</td><td>Value</td><td>New Value</td><td>&nbsp;</td></tr>{rows}{}",
        quest_editor_buttons(name, quest, width)
    )
}

/// The editor's var rows, each with its Set and Del buttons.
fn quest_var_rows(st: Option<&crate::model::quest::QuestState>, name: &str, quest: &str) -> String {
    let mut rows = String::new();
    if let Some(st) = st {
        let mut vars: Vec<_> = st.vars.iter().collect();
        vars.sort_by(|a, b| a.0.cmp(b.0));
        for (var, value) in vars {
            rows.push_str(&format!(
                "<tr><td>{var}</td><td>{value}</td>\
                 <td><edit var=\"var{var}\" width=80 height=15></td>\
                 <td><button value=\"Set\" action=\"bypass -h admin_setcharquest {name} {quest} {var} $var{var}\" \
                 width=30 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td>\
                 <td><button value=\"Del\" action=\"bypass -h admin_setcharquest {name} {quest} {var} delete\" \
                 width=30 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr>"
            ));
        }
    }
    rows
}

/// The editor's two "Quest Complete" buttons and its delete.
fn quest_editor_buttons(name: &str, quest: &str, width: i32) -> String {
    format!(
        "</table>\
         <br><br><table width=250>\
         <tr><td>Repeatable quest:</td><td>Unrepeatable quest:</td></tr>\
         <tr><td><button value=\"Quest Complete\" action=\"bypass -h admin_setcharquest {name} {quest} state COMPLETED 1\" \
         width={width} height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td>\
         <td><button value=\"Quest Complete\" action=\"bypass -h admin_setcharquest {name} {quest} state COMPLETED 0\" \
         width={width} height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr></table>\
         <br><br><font color=\"ff0000\">Delete Quest from DB:</font><br>\
         <button value=\"Quest Delete\" action=\"bypass -h admin_setcharquest {name} {quest} state DELETE\" \
         width={width} height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\">\
         </center></body></html>"
    )
}

/// `showQuestMenu`'s `custom` arm: the quest with this number — its editor
/// when the player has a state for it, else the Create buttons.
fn quest_by_number(world: &World, target: i32, name: &str, number: i32) -> String {
    let Some(script) = world.quests.by_id(number) else {
        return format!(
            "<html><body><center><font color=\"ee0000\">Quest with number </font><font color=\"LEVEL\">{number}</font>\
             <font color=\"ee0000\"> doesn't exist!</font></center></body></html>"
        );
    };
    let quest = script.name();
    let st = world
        .objects
        .get_component::<components::social::Quests>(&target)
        .and_then(|q| q.0.get(quest).cloned());
    let Some(st) = st else {
        return format!(
            "<html><body>Character: <font color=\"LEVEL\">{name}</font><br>Quest: <font color=\"LEVEL\">{quest}</font><br>\
             State: <font color=\"LEVEL\">N/A</font><br><br><center>Start this Quest for player:<br>\
             <button value=\"Create Quest\" action=\"bypass -h admin_setcharquest {name} {number} state CREATE\" \
             width=100 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"><br><br>\
             <font color=\"ee0000\">Only for Unrepeateble quests:</font><br>\
             <button value=\"Create & Complete\" action=\"bypass -h admin_setcharquest {name} {number} state CC\" \
             width=130 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"><br><br>\
             </center></body></html>"
        );
    };
    quest_editor_page(name, quest, Some(&st), 100)
}

/// `AdminShowQuests`' `//setcharquest <player> <quest> <var> <value> [flag]`
/// (Java `setQuestVar`), behind the editor's buttons:
///
/// * `state COMPLETED 1|0` — `exitQuest`, repeatable or one-time;
/// * `state DELETE` — the quest gone from the player (and so from the DB);
/// * `<quest id> state CREATE` / `state CC` — a new state, started at cond 1,
///   or completed at once;
/// * `<var> delete` — the var unset; `<var> <value>` — the var set.
///
/// Then an empty system message and the quest's editor, as Java.
///
/// Round 21: a missing argument answered a usage line and an offline name a
/// port-made line (Java: silence, and `INVALID_TARGET`); `state` took
/// `CREATED|STARTED|COMPLETED` as values to store and `COMPLETED` skipped
/// `exitQuest`, so the quest items stayed and a repeatable quest was never
/// forgotten; Create and Create & Complete did not exist; a GM's own target
/// stood in when no name was given and found nothing.
pub(super) fn admin_setcharquest(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some(target) = quest_target(world, object_id, args) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    // `cmdParams.length >= 5`, else nothing; the flag only when there are six.
    let [_, quest, var, value, rest @ ..] = args else {
        return;
    };
    let flag = match rest {
        [flag] => Some(*flag),
        _ => None,
    };
    let full = format!("admin_setcharquest {}", args.join(" "));
    let target_cid = helpers::client_for_player(world, target).unwrap_or(0);
    let edited = if *var == "state" && matches!(*value, "CREATE" | "CC") {
        // J, fixed: Java reads the state of the quest *number* first
        // (`getQuestState(val[0])`), finds none and throws, so neither button
        // ever worked; and `exitQuest` on the new CREATED state of "Create &
        // Complete" would have done nothing.
        let Ok(number) = quest.parse::<i32>() else {
            super::grand_boss::exec_exception_nfe(
                world,
                client_id,
                "admin_setcharquest",
                args,
                quest,
            );
            return;
        };
        let Some(script) = world.quests.by_id(number) else {
            exec_exception_npe(world, client_id, &full);
            return;
        };
        let quest_name = script.name();
        // `newQuestState` replaces whatever state the player had.
        if let Some(quests) = world
            .objects
            .get_component_mut::<components::social::Quests>(&target)
        {
            quests.0.remove(quest_name);
        }
        let mut ctx =
            crate::game_loop::quests::QuestCtx::outside_event(world, target_cid, target, script);
        ctx.ensure_qs();
        if *value == "CREATE" {
            ctx.set_state(crate::model::quest::state::STARTED);
            ctx.set_cond(1, false);
        } else {
            ctx.set_state(crate::model::quest::state::COMPLETED);
        }
        refresh_quest_journal(world, target, quest_name);
        quest_name.to_string()
    } else {
        // `target.getQuestState(val[0])`, which Java uses unchecked.
        let has_state = world
            .objects
            .get_component::<components::social::Quests>(&target)
            .is_some_and(|q| q.0.contains_key(*quest));
        let Some(script) = world.quests.by_name(quest).filter(|_| has_state) else {
            exec_exception_npe(world, client_id, &full);
            return;
        };
        let mut ctx =
            crate::game_loop::quests::QuestCtx::outside_event(world, target_cid, target, script);
        match (*var, *value) {
            ("state", "COMPLETED") => {
                let Some(flag) = flag else {
                    exec_exception_npe(world, client_id, &full);
                    return;
                };
                let kind = if flag == "1" {
                    crate::game_loop::quests::QuestType::Repeatable
                } else {
                    crate::game_loop::quests::QuestType::OneTime
                };
                ctx.exit_quest_type(kind, false);
            }
            ("state", "DELETE") => {
                // `deleteQuestInDb` + `exitQuest(REPEATABLE)`: the rows go
                // whatever the state, which here is the state itself.
                ctx.exit_quest(true, false);
                if let Some(quests) = world
                    .objects
                    .get_component_mut::<components::social::Quests>(&target)
                {
                    quests.0.remove(*quest);
                }
                refresh_quest_journal(world, target, quest);
            }
            ("state", _) => {}
            (_, "delete") => {
                ctx.unset(var);
                refresh_quest_journal(world, target, quest);
            }
            _ => {
                ctx.set_var(var, *value);
                refresh_quest_journal(world, target, quest);
            }
        }
        quest.to_string()
    };
    send_message(world, client_id, "");
    let name = helpers::player_name_or_empty(world, target);
    let html = quest_editor(world, target, &name, &edited);
    super::menu::send_admin_html_content(world, client_id, &html);
}

/// `AdminCommandHandler`'s `catch (RuntimeException)` line for a
/// `NullPointerException` (two spaces after "of", as Java prints it).
fn exec_exception_npe(world: &World, client_id: u32, full: &str) {
    send_message(
        world,
        client_id,
        &format!("Exception during execution of  '{full}': java.lang.NullPointerException"),
    );
}

/// Java's `AdminShowQuests.setQuestVar` closes every branch with `QuestList` +
/// `ExShowQuestMark` on the *edited* player, so the journal reflects the edit
/// immediately. The port set the vars in memory and sent nothing, which left
/// the client showing the step it had before — a `//setcharquest … cond 28`
/// looked like it had done nothing until the next relog rebuilt the journal.
fn refresh_quest_journal(world: &mut World, target: i32, quest: &str) {
    let Some(target_cid) = helpers::client_for_player(world, target) else {
        return;
    };
    let Some(quests) = world
        .objects
        .get_component::<components::social::Quests>(&target)
    else {
        return;
    };
    let list = crate::network::enter_world::quest_list(quests, |name| world.quests.quest_id(name));
    // Java passes `qs.getCond()`; ExShowQuestMark is skipped for a custom quest
    // (id 0) and while the cond is still 0, as in `QuestState.setCond`.
    let cond = quests.0.get(quest).map(|qs| qs.cond()).unwrap_or(0);
    let mark = world
        .quests
        .quest_id(quest)
        .filter(|&id| id > 0 && cond > 0)
        .map(|id| crate::network::server_packets::ex_show_quest_mark(id, cond));
    helpers::send_to_client(world, target_cid, list);
    if let Some(mark) = mark {
        helpers::send_to_client(world, target_cid, mark);
    }
}
