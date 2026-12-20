//! The fortress' own NPC windows: Java `FortManager` (the foreman),
//! `FortLogistics`, `FortDoorman` and the plain `Doorman` they come from.
//! Each class overrides `showChatWindow` and `onBypassFeedback`.

use super::{is_under_siege, npcs, owner};
use crate::config::feature::FortFee;
use crate::data::item_data::ADENA_ID;
use crate::game_loop::character::inventory;
use crate::game_loop::clans::{self, clan_of_or_zero};
use crate::game_loop::helpers::{send_action_failed, send_to_client};
use crate::game_loop::npc::{self, teleporter};
use crate::game_loop::space::position::maybe_position;
use crate::model::clan::{CL_VIEW_WAREHOUSE, CS_DISMISS, CS_OPEN_DOOR, CS_SET_FUNCTIONS};
use crate::model::components::stats::Vitals;
use crate::model::fort::{FortNpc, STATE_CONTRACTED};
use crate::network::server_packets;
use crate::world::World;

/// `Fort.FUNC_*`.
pub(crate) const FUNC_TELEPORT: i32 = 1;
pub(crate) const FUNC_RESTORE_HP: i32 = 2;
pub(crate) const FUNC_RESTORE_MP: i32 = 3;
pub(crate) const FUNC_RESTORE_EXP: i32 = 4;
pub(crate) const FUNC_SUPPORT: i32 = 5;

const BLOOD_OATH: i32 = 9910;

/// `FortLogistics.SUPPLY_BOX_IDS`.
const SUPPLY_BOXES: [i32; 21] = [
    35665, 35697, 35734, 35766, 35803, 35834, 35866, 35903, 35935, 35973, 36010, 36042, 36080,
    36117, 36148, 36180, 36218, 36256, 36293, 36325, 36363,
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Desk {
    Doorman,
    FortDoorman,
    Manager,
    Logistics,
}

/// One click on one of these NPCs.
#[derive(Clone, Copy)]
struct Talk {
    client_id: u32,
    player: i32,
    npc: i32,
    npc_id: i32,
    fort_id: i32,
}

/// `Npc.getFort()`: the fortress an NPC belongs to.
pub(crate) fn fort_of_npc(world: &World, npc_oid: i32) -> Option<i32> {
    if let Some(npc) = world.objects.get_component::<FortNpc>(&npc_oid) {
        return Some(npc.fort_id);
    }
    let pos = maybe_position(world, npc_oid)?;
    world.data.zone_data.nearest_fort_at(pos.x, pos.y, pos.z)
}

fn desk(world: &World, client_id: u32, npc_oid: i32) -> Option<(Desk, Talk)> {
    let template = npc::npc_template(world, npc_oid)?;
    let desk = match template.type_name.as_str() {
        "Doorman" => Desk::Doorman,
        "FortDoorman" => Desk::FortDoorman,
        "FortManager" => Desk::Manager,
        "FortLogistics" => Desk::Logistics,
        _ => return None,
    };
    let talk = Talk {
        client_id,
        player: world.player_oid(client_id)?,
        npc: npc_oid,
        npc_id: template.id,
        fort_id: match desk {
            Desk::Doorman => 0,
            _ => fort_of_npc(world, npc_oid).unwrap_or(0),
        },
    };
    Some((desk, talk))
}

fn is_owner(world: &World, talk: Talk) -> bool {
    let clan = clan_of_or_zero(world, talk.player);
    clan != 0 && owner::fort_of(world, clan) == talk.fort_id
}

fn is_my_lord(world: &World, talk: Talk) -> bool {
    is_owner(world, talk) && clans::is_clan_leader(world, talk.player)
}

fn send_page(world: &World, talk: Talk, path: &str, values: &[(&str, String)]) {
    let mut html = crate::data::htm_cache::read_htm_for_client(
        world,
        talk.client_id,
        format!("{}data/html/{path}", world.data.root),
    )
    .unwrap_or_else(|| "<html><body>My Text is missing:<br></body></html>".to_string());
    for (key, value) in values {
        html = html.replace(key, value);
    }
    let html = html
        .replace("%objectId%", &talk.npc.to_string())
        .replace("%npcId%", &talk.npc_id.to_string())
        .replace("%npcname%", &npc::npc_name_or_empty(world, talk.npc));
    send_to_client(
        world,
        talk.client_id,
        server_packets::npc_html_message(talk.npc, &html),
    );
}

/// `showChatWindow(player, value)` of these classes. `false`: some other NPC.
pub(crate) fn show_window(world: &World, client_id: u32, npc_oid: i32, value: i32) -> bool {
    let Some((desk, talk)) = desk(world, client_id, npc_oid) else {
        return false;
    };
    send_action_failed(world, client_id);
    match desk {
        Desk::Doorman | Desk::FortDoorman => doorman_window(world, desk, talk),
        Desk::Manager => {
            let page = if clan_of_or_zero(world, talk.player) == 0 {
                "fortress/foreman-no.htm"
            } else if is_under_siege(world, talk.fort_id) {
                "fortress/foreman-busy.htm"
            } else if is_owner(world, talk) {
                "fortress/foreman.htm"
            } else {
                "fortress/foreman-no.htm"
            };
            send_page(world, talk, page, &[]);
        }
        Desk::Logistics => {
            let page = match value {
                0 => "fortress/logistics.htm".to_string(),
                n => format!("fortress/logistics-{n}.htm"),
            };
            let owner = world.forts.get(&talk.fort_id).map_or(0, |f| f.owner_id);
            let name = match owner {
                0 => "NPC".to_string(),
                clan => clans::clan_name_or_empty(world, clan),
            };
            send_page(world, talk, &page, &[("%clanname%", name)]);
        }
    }
    true
}

/// `onBypassFeedback`. `false`: the command goes on to the common handlers.
pub(crate) fn bypass(world: &mut World, client_id: u32, npc_oid: i32, command: &str) -> bool {
    let Some((desk, talk)) = desk(world, client_id, npc_oid) else {
        return false;
    };
    let words: Vec<&str> = command.split_whitespace().collect();
    let Some((&verb, args)) = words.split_first() else {
        return true;
    };
    match desk {
        Desk::Doorman | Desk::FortDoorman => doorman_bypass(world, desk, talk, command),
        Desk::Manager => {
            if is_under_siege(world, talk.fort_id) || !is_owner(world, talk) {
                return true;
            }
            manager_bypass(world, talk, &verb.to_ascii_lowercase(), args)
        }
        Desk::Logistics => logistics_bypass(world, talk, &verb.to_ascii_lowercase()),
    }
}

// ---------------------------------------------------------------------------
// Doormen
// ---------------------------------------------------------------------------

fn commands_doors(world: &World, desk: Desk, talk: Talk) -> bool {
    desk == Desk::Doorman || is_owner(world, talk)
}

fn doorman_window(world: &World, desk: Desk, talk: Talk) {
    let suffix = if !commands_doors(world, desk, talk) {
        "-no"
    } else if desk == Desk::FortDoorman && is_under_siege(world, talk.fort_id) {
        "-busy"
    } else {
        ""
    };
    send_page(
        world,
        talk,
        &format!("doorman/{}{suffix}.htm", talk.npc_id),
        &[],
    );
}

fn doorman_bypass(world: &mut World, desk: Desk, talk: Talk, command: &str) -> bool {
    if command.starts_with("Chat") {
        doorman_window(world, desk, talk);
        return true;
    }
    let doors = |list: &str| -> Vec<i32> {
        // The first number is the residence.
        list.split([',', ' '])
            .filter_map(|t| t.parse().ok())
            .skip(1)
            .collect()
    };
    let (open, doors) = if let Some(list) = command.strip_prefix("open_doors") {
        (true, doors(list))
    } else if let Some(list) = command.strip_prefix("close_doors") {
        (false, doors(list))
    } else if let Some(loc) = command.strip_prefix("tele") {
        if commands_doors(world, desk, talk) {
            teleporter::do_teleport(
                world,
                talk.client_id,
                talk.player,
                talk.npc,
                "OTHER",
                loc.trim().parse().ok(),
            );
        }
        return true;
    } else {
        return false;
    };
    if !commands_doors(world, desk, talk) {
        return true;
    }
    if desk == Desk::FortDoorman && is_under_siege(world, talk.fort_id) {
        send_action_failed(world, talk.client_id);
        send_page(
            world,
            talk,
            &format!("doorman/{}-busy.htm", talk.npc_id),
            &[],
        );
        return true;
    }
    for door in doors {
        if desk == Desk::FortDoorman {
            npcs::open_close_door(world, talk.player, talk.fort_id, door, open);
        } else if let Some(oid) = npc::doors::find_shared_door(world, door) {
            if open {
                npc::doors::open_door(world, oid);
            } else {
                npc::doors::close_door(world, oid);
            }
        }
    }
    true
}

// ---------------------------------------------------------------------------
// Logistics
// ---------------------------------------------------------------------------

fn logistics_bypass(world: &mut World, talk: Talk, verb: &str) -> bool {
    let my_lord = is_my_lord(world, talk);
    let clan_id = clan_of_or_zero(world, talk.player);
    let mut values = Vec::new();
    let page = match verb {
        "rewards" | "blood" | "supply" if !my_lord => "logistics-noprivs",
        "rewards" => {
            let count = world.clans.get(&clan_id).map_or(0, |c| c.blood_oath_count);
            values.push(("%bloodoath%", count.to_string()));
            "logistics-rewards"
        }
        "blood" => {
            let count = world.clans.get(&clan_id).map_or(0, |c| c.blood_oath_count);
            if count > 0 {
                inventory::give_item_with_earned_message(
                    world,
                    talk.client_id,
                    talk.player,
                    BLOOD_OATH,
                    i64::from(count),
                );
                owner::set_blood_oaths(world, clan_id, |_| 0);
                "logistics-blood"
            } else {
                "logistics-noblood"
            }
        }
        "supplylvl" => {
            let fort = world.forts.get(&talk.fort_id);
            if fort.is_none_or(|f| f.state != STATE_CONTRACTED) {
                "logistics-1"
            } else if clans::is_clan_leader(world, talk.player) {
                let level = fort.map_or(0, |f| f.supply_level);
                values.push(("%supplylvl%", level.to_string()));
                "logistics-supplylvl"
            } else {
                "logistics-noprivs"
            }
        }
        "supply" if is_under_siege(world, talk.fort_id) => "logistics-siege",
        "supply" => {
            let level = world.forts.get(&talk.fort_id).map_or(0, |f| f.supply_level);
            match (
                SUPPLY_BOXES.get((level - 1) as usize),
                maybe_position(world, talk.npc),
            ) {
                (Some(&supply_box), Some(at)) => {
                    npc::spawn_npc_at(world, supply_box, at.x - 23, at.y + 41, at.z, 0);
                    if let Some(fort) = world.forts.get_mut(&talk.fort_id) {
                        fort.supply_level = 0;
                    }
                    super::save(world, talk.fort_id);
                    "logistics-supply"
                }
                _ => "logistics-nosupply",
            }
        }
        _ => return false,
    };
    send_page(world, talk, &format!("fortress/{page}.htm"), &values);
    true
}

// ---------------------------------------------------------------------------
// The foreman
// ---------------------------------------------------------------------------

fn manager_bypass(world: &mut World, talk: Talk, verb: &str, args: &[&str]) -> bool {
    let first = args.first().copied().unwrap_or("").to_ascii_lowercase();
    let needed = match verb {
        "expel" | "banish_foreigner" => CS_DISMISS,
        "operate_door" => CS_OPEN_DOOR,
        "manage_vault" => CL_VIEW_WAREHOUSE,
        "manage" => CS_SET_FUNCTIONS,
        _ => 0,
    };
    if needed != 0 && !clans::has_clan_privilege(world, talk.player, needed) {
        send_page(world, talk, "fortress/foreman-noprivs.htm", &[]);
        return true;
    }
    match verb {
        "expel" => send_page(world, talk, "fortress/foreman-expel.htm", &[]),
        "banish_foreigner" => {
            banish_foreigners(world, talk.fort_id);
            send_page(world, talk, "fortress/foreman-expeled.htm", &[]);
        }
        "receive_report" => report(world, talk),
        "operate_door" if args.is_empty() => {
            let page = format!("fortress/{}-d.htm", talk.npc_id);
            send_page(world, talk, &page, &[]);
        }
        "operate_door" => {
            let open = first == "1";
            for door in args[1..].iter().filter_map(|d| d.parse().ok()) {
                npcs::open_close_door(world, talk.player, talk.fort_id, door, open);
            }
            let page = if open { "opened" } else { "closed" };
            send_page(world, talk, &format!("fortress/foreman-{page}.htm"), &[]);
        }
        "manage_vault" => match first.as_str() {
            "deposit" | "withdraw" => crate::game_loop::commerce::warehouse::open_clan(
                world,
                talk.client_id,
                talk.player,
                first == "withdraw",
            ),
            _ => send_page(world, talk, "fortress/foreman-vault.htm", &[]),
        },
        "functions" => functions(world, talk, &first),
        "manage" => manage(world, talk, &first, args.get(1..).unwrap_or(&[])),
        "support" => support(world, talk, args),
        "support_back" => support_page(world, talk),
        "goto" => goto(world, talk, &first),
        "chat" => {
            show_window(world, talk.client_id, talk.npc, 0);
        }
        _ => return false,
    }
    true
}

/// `Fort.banishForeigners`: everyone in the fortress who is not of the owner
/// clan is put outside.
fn banish_foreigners(world: &mut World, fort_id: i32) {
    let Some(owner) = world.forts.get(&fort_id).map(|f| f.owner_id) else {
        return;
    };
    let points = world
        .data
        .residence_restart_points
        .get(&fort_id)
        .map(|p| p.banish.clone())
        .unwrap_or_default();
    if points.is_empty() {
        return;
    }
    let foreigners: Vec<i32> = world
        .in_game_player_oids()
        .filter(|&oid| {
            clan_of_or_zero(world, oid) != owner
                && maybe_position(world, oid).is_some_and(|p| {
                    world.data.zone_data.fort_zone_at(p.x, p.y, p.z) == Some(fort_id)
                })
        })
        .collect();
    for oid in foreigners {
        let pick = world.roll(points.len() as i32) as usize;
        let (x, y, z) = points[pick];
        crate::game_loop::death::teleport_player(world, oid, x, y, z);
    }
}

fn report(world: &World, talk: Talk) {
    let split = |seconds: i64| {
        (
            (seconds / 3600).to_string(),
            (seconds % 3600 / 60).to_string(),
        )
    };
    let Some(fort) = world.forts.get(&talk.fort_id) else {
        return;
    };
    let held = if world.cfg.feature.fortress_max_own_hours > 0 {
        owner::seconds_till_rebels(world, talk.fort_id)
    } else {
        fort.owned_seconds(commons::util::now_millis())
    };
    let (hours, minutes) = split(i64::from(held));
    let mut values = vec![("%hr%", hours), ("%min%", minutes)];
    let page = if fort.state < STATE_CONTRACTED {
        "fortress/foreman-report.htm"
    } else {
        let (hours, minutes) = split(owner::seconds_till_next_update(world, talk.fort_id));
        let castle = world.castle(fort.castle_id);
        values.extend([
            ("%castle%", castle.map_or(String::new(), |c| c.name.clone())),
            ("%hr2%", hours),
            ("%min2%", minutes),
        ]);
        "fortress/foreman-castlereport.htm"
    };
    send_page(world, talk, page, &values);
}

fn function_level(world: &World, fort_id: i32, func: i32) -> i32 {
    world
        .forts
        .get(&fort_id)
        .and_then(|f| f.functions.get(&func))
        .map_or(0, |f| f.level)
}

fn functions(world: &World, talk: Talk, which: &str) {
    let level = |func| function_level(world, talk.fort_id, func);
    match which {
        "tele" => {
            let page = match level(FUNC_TELEPORT) {
                0 => "fortress/foreman-nac.htm".to_string(),
                n => format!("fortress/{}-t{n}.htm", talk.npc_id),
            };
            send_page(world, talk, &page, &[]);
        }
        "support" => support_page(world, talk),
        "back" => {
            show_window(world, talk.client_id, talk.npc, 0);
        }
        _ => send_page(
            world,
            talk,
            "fortress/foreman-functions.htm",
            &[
                ("%xp_regen%", level(FUNC_RESTORE_EXP).to_string()),
                ("%hp_regen%", level(FUNC_RESTORE_HP).to_string()),
                ("%mp_regen%", level(FUNC_RESTORE_MP).to_string()),
            ],
        ),
    }
}

/// What the `manage` pages say about one function.
struct Facility {
    func: i32,
    /// The page that lists it: `recovery` or `other`.
    menu: &'static str,
    key: &'static str,
    name: &'static str,
    levels: [i32; 2],
    /// The tags of its three table cells.
    tags: [&'static str; 3],
}

const FACILITIES: [Facility; 5] = [
    Facility {
        func: FUNC_RESTORE_HP,
        menu: "recovery",
        key: "hp",
        name: "(HP Recovery Device)",
        levels: [300, 400],
        tags: ["%hp_recovery%", "%hp_period%", "%change_hp%"],
    },
    Facility {
        func: FUNC_RESTORE_EXP,
        menu: "recovery",
        key: "exp",
        name: "(EXP Recovery Device)",
        levels: [45, 50],
        tags: ["%exp_recovery%", "%exp_period%", "%change_exp%"],
    },
    Facility {
        func: FUNC_RESTORE_MP,
        menu: "recovery",
        key: "mp",
        name: "(MP Recovery)",
        levels: [40, 50],
        tags: ["%mp_recovery%", "%mp_period%", "%change_mp%"],
    },
    Facility {
        func: FUNC_TELEPORT,
        menu: "other",
        key: "tele",
        name: "Mirror (Teleportation Device)",
        levels: [1, 2],
        tags: ["%tele%", "%tele_period%", "%change_tele%"],
    },
    Facility {
        func: FUNC_SUPPORT,
        menu: "other",
        key: "support",
        name: "Insignia (Supplementary Magic)",
        levels: [1, 2],
        tags: ["%support%", "%support_period%", "%change_support%"],
    },
];

impl Facility {
    fn level_text(&self, level: i32) -> String {
        if self.menu == "recovery" {
            format!("{level}%")
        } else {
            format!("Stage {level}")
        }
    }

    fn use_text(&self, level: i32) -> String {
        let blue = |text: String| format!("<font color=\"00FFFF\">{text}</font>");
        match self.func {
            FUNC_RESTORE_HP => format!(
                "Provides additional HP recovery for clan members in the fortress.{}",
                blue(format!("{level}%"))
            ),
            FUNC_RESTORE_MP => format!(
                "Provides additional MP recovery for clan members in the fortress.{}",
                blue(format!("{level}%"))
            ),
            FUNC_RESTORE_EXP => format!(
                "Restores the Exp of any clan member who is resurrected in the fortress.{}",
                blue(format!("{level}%"))
            ),
            FUNC_TELEPORT => format!(
                "Teleports clan members in a fort to the target {} staging area",
                blue(format!("Stage {level}"))
            ),
            _ => "Enables the use of supplementary magic.".to_string(),
        }
    }

    /// The price of `level`, when the fortress sells it.
    fn price(&self, fees: &[FortFee; 5], level: i32) -> Option<(i64, i64)> {
        let fee = &fees[(self.func - 1) as usize];
        let at = self.levels.iter().position(|&l| l == level)?;
        Some((fee.fee[at], fee.rate_ms))
    }
}

fn manage(world: &mut World, talk: Talk, menu: &str, args: &[&str]) {
    match menu {
        "recovery" | "other" => {}
        "back" => {
            show_window(world, talk.client_id, talk.npc, 0);
            return;
        }
        _ => {
            send_page(world, talk, "fortress/manage.htm", &[]);
            return;
        }
    }
    if let Some(action) = args.first() {
        let action = action.to_ascii_lowercase();
        for facility in FACILITIES.iter().filter(|f| f.menu == menu) {
            let level = args.get(1).and_then(|l| l.parse::<i32>().ok());
            if action == format!("{}_cancel", facility.key) {
                let apply = format!("{menu} {} 0", facility.key);
                let values = [("%apply%", apply)];
                send_page(world, talk, "fortress/functions-cancel.htm", &values);
                return;
            }
            if action == format!("edit_{}", facility.key) {
                if let Some(level) = level {
                    offer(world, talk, facility, level);
                }
                return;
            }
            if action == facility.key {
                if let Some(level) = level {
                    apply(world, talk, facility, level);
                }
                return;
            }
        }
    }
    let mut values = Vec::new();
    for facility in FACILITIES.iter().filter(|f| f.menu == menu) {
        values.extend(facility_cells(world, talk, facility));
    }
    send_page(world, talk, &format!("fortress/edit_{menu}.htm"), &values);
}

fn facility_cells(world: &World, talk: Talk, facility: &Facility) -> [(&'static str, String); 3] {
    let Facility { menu, key, .. } = facility;
    let mut links = String::new();
    for level in facility.levels {
        let label = if facility.menu == "recovery" {
            format!("{level}%")
        } else {
            format!("Level {level}")
        };
        links.push_str(&format!(
            "[<a action=\"bypass -h npc_%objectId%_manage {menu} edit_{key} {level}\">{label}</a>]"
        ));
    }
    let [state, period, change] = facility.tags;
    let func = world
        .forts
        .get(&talk.fort_id)
        .and_then(|f| f.functions.get(&facility.func));
    let Some(func) = func else {
        return [
            (state, "none".to_string()),
            (period, "none".to_string()),
            (change, links),
        ];
    };
    let (y, m, d, hh, mm, _) = commons::util::civil_from_millis(func.end_time);
    [
        (
            state,
            format!(
                "{}</font> (<font color=\"FFAABB\">{}</font>Adena /{} Day)",
                facility.level_text(func.level),
                func.lease,
                func.rate_ms / 86_400_000
            ),
        ),
        (
            period,
            format!("Withdraw the fee for the next time at {d:02}/{m:02}/{y} {hh:02}:{mm:02}"),
        ),
        (
            change,
            format!(
                "[<a action=\"bypass -h npc_%objectId%_manage {menu} {key}_cancel\">Deactivate</a>]{links}"
            ),
        ),
    ]
}

fn offer(world: &World, talk: Talk, facility: &Facility, level: i32) {
    let Some((cost, rate)) = facility.price(&world.cfg.feature.fortress_fees, level) else {
        return;
    };
    send_page(
        world,
        talk,
        "fortress/functions-apply.htm",
        &[
            ("%name%", facility.name.to_string()),
            (
                "%cost%",
                format!("{cost}</font>Adena /{} Day</font>)", rate / 86_400_000),
            ),
            ("%use%", facility.use_text(level)),
            (
                "%apply%",
                format!("{} {} {level}", facility.menu, facility.key),
            ),
        ],
    );
}

/// `Fort.updateFunctions` behind the Apply button; the player pays the first
/// period. F260: Java sent the low-adena page twice, and charged any unknown
/// level as the dearer one.
fn apply(world: &mut World, talk: Talk, facility: &Facility, level: i32) {
    let current = function_level(world, talk.fort_id, facility.func);
    if level == current {
        if level != 0 {
            let values = [("%val%", facility.level_text(level))];
            send_page(world, talk, "fortress/functions-used.htm", &values);
        }
        return;
    }
    let (fee, rate) = if level == 0 {
        (0, 0)
    } else {
        match facility.price(&world.cfg.feature.fortress_fees, level) {
            Some(price) => price,
            None => return,
        }
    };
    if fee > 0 && !inventory::take_items(world, talk.client_id, talk.player, ADENA_ID, fee) {
        send_page(world, talk, "fortress/low_adena.htm", &[]);
        return;
    }
    owner::update_function(world, talk.fort_id, facility.func, level, fee, rate);
    let page = if level == 0 {
        "fortress/functions-cancel_confirmed.htm"
    } else {
        "fortress/functions-apply_confirmed.htm"
    };
    send_page(world, talk, page, &[]);
}

fn mana(world: &World, npc_oid: i32) -> f64 {
    world
        .objects
        .get_component::<Vitals>(&npc_oid)
        .map_or(0.0, |v| v.cur_mp)
}

fn support_page(world: &World, talk: Talk) {
    let page = match function_level(world, talk.fort_id, FUNC_SUPPORT) {
        0 => "fortress/foreman-nac.htm".to_string(),
        n => format!("fortress/support{n}.htm"),
    };
    let mp = (mana(world, talk.npc) as i32).to_string();
    send_page(world, talk, &page, &[("%mp%", mp)]);
}

/// The spells `support<level>.htm` offers; nothing else is cast.
fn support(world: &mut World, talk: Talk, args: &[&str]) {
    let level = function_level(world, talk.fort_id, FUNC_SUPPORT);
    if level == 0 {
        return;
    }
    let [skill_id, skill_level] = args else {
        return;
    };
    let offered = crate::data::htm_cache::read_htm_for_client(
        world,
        talk.client_id,
        format!("{}data/html/fortress/support{level}.htm", world.data.root),
    )
    .is_some_and(|page| page.contains(&format!("_support {skill_id} {skill_level}\"")));
    let (Ok(skill_id), Ok(skill_level)) = (skill_id.parse(), skill_level.parse()) else {
        return;
    };
    let Some(cost) = world
        .data
        .skill_data
        .get(skill_id, skill_level)
        .filter(|_| offered)
        .map(|s| f64::from(s.mp_consume + s.mp_initial_consume))
    else {
        return;
    };
    let page = if cost <= mana(world, talk.npc) {
        npc::support_magic::cast_from_npc(world, talk.npc, talk.player, (skill_id, skill_level));
        crate::game_loop::helpers::spend_mp(world, talk.npc, cost);
        "fortress/support-done.htm"
    } else {
        "fortress/support-no_mana.htm"
    };
    let mp = (mana(world, talk.npc) as i32).to_string();
    send_page(world, talk, page, &[("%mp%", mp)]);
}

/// The teleport device. F260: the buttons send one number, where Java's
/// handler wants a list and a place in it, so in Java none of them works. The
/// buttons stand in the order of the `tel<level>` list.
fn goto(world: &mut World, talk: Talk, button: &str) {
    let level = function_level(world, talk.fort_id, FUNC_TELEPORT);
    if level == 0 {
        return;
    }
    let Some(page) = crate::data::htm_cache::read_htm_for_client(
        world,
        talk.client_id,
        format!(
            "{}data/html/fortress/{}-t{level}.htm",
            world.data.root, talk.npc_id
        ),
    ) else {
        return;
    };
    let Some(place) = page
        .split("_goto ")
        .skip(1)
        .position(|rest| rest.split('"').next() == Some(button))
    else {
        return;
    };
    teleporter::do_teleport(
        world,
        talk.client_id,
        talk.player,
        talk.npc,
        &format!("tel{level}"),
        Some(place),
    );
}
