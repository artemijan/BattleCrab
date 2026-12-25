//! The castle-manor menu, driven by the `manor_menu_select` client bypass —
//! port of `CastleChamberlain.onNpcManorBypass` (the `ON_NPC_MANOR_BYPASS`
//! listener). The chamberlain's `manor` html button opens `manor.html`, whose
//! buttons send `manor_menu_select?ask=<request>&state=<manorId>&time=<0|1>`;
//! this routes each request to its `ExShow*` display packet.
//!
//! Wired requests: 3 (`ExShowSeedInfo`) / 4 (`ExShowCropInfo`) show the
//! castle's live production/procure ([`data::model::manor::ManorState`]); 5
//! (`ExShowManorDefaultInfo`) the static catalogue reference table; 7
//! (`ExShowSeedSetting`) / 8 (`ExShowCropSetting`) the owner's editable setup,
//! plus the `RequestSetSeed`/`RequestSetCrop` write path back into the
//! next-period state ([`handle_request_set_seed`]/[`handle_request_set_crop`]).
//!
//! The setup path is gated to the manor's **modifiable** period. The wall-clock
//! period scheduler ([`schedule_manor_at_boot`] + [`advance_manor_mode`]) drives
//! the mode through APPROVED → MAINTENANCE → MODIFIABLE → APPROVED on the daily
//! `AltManor*` cutover times, runs the production rollover **and its economic
//! settlement** (crops sold are paid into the owner clan's warehouse, unspent
//! crop reservations return to the castle treasury, the next period is gated on
//! and charged to that treasury, and the state is written back with
//! `storeMe`).
//!
//! The Manor Managers answer the same bypass (`ManorManager.onNpcManorBypass`):
//! their seed shop (`BuyListSeed`), crop sale (`ExShowSellCropList`), the
//! harvester buylist and every castle's procure of a crop
//! (`ExShowProcureCropDetail`). The purchases themselves are
//! [`handle_request_buy_seed`] (`RequestBuySeed`) and
//! [`handle_request_procure_crop_list`] (`RequestProcureCropList`, sell crops
//! for the crop's reward item, with a 5 % adena fee across castles).

use crate::game_loop::helpers::send_to_client;
#[cfg(test)]
use crate::game_loop::time::{MILLIS_PER_DAY, MILLIS_PER_HOUR, MILLIS_PER_MINUTE};
#[cfg(test)]
use data::model::manor::ManorMode;
#[cfg(test)]
use schedule::{ModeTimes, boot_mode, next_mode_change_millis};

use tracing::warn;

use data::model::components::player::LastFolkNpc;

use crate::game_loop::world::World;
use network::server_packets::{self, sm_ids};

use crate::game_loop::npc::npc_id_of;

/// The clan that owns `castle_id`, if any (Java `Castle.getOwnerId()`), re-
/// exported so scripts outside `game_loop` can gate on castle ownership without
/// reaching into the private `siege` module.
pub(crate) fn castle_owner_clan_id(world: &World, castle_id: i32) -> Option<i32> {
    super::siege::owner_clan_id_opt(world, castle_id)
}

/// Chamberlain (of Light / of Darkness) NPC template id → the castle it serves.
/// Java resolves `npc.getCastle()` by zone; every chamberlain id belongs to
/// exactly one castle, so the mapping from `CastleChamberlain.NPC` (the paired
/// light/dark ids per castle) is exact.
pub(crate) fn chamberlain_castle_id(npc_id: i32) -> Option<i32> {
    Some(match npc_id {
        35100 | 36653 => 1, // Gludio
        35142 | 36654 => 2, // Dion
        35184 | 36655 => 3, // Giran
        35226 | 36656 => 4, // Oren
        35274 | 36657 => 5, // Aden
        35316 | 36658 => 6, // Innadril
        35363 | 36659 => 7, // Goddard
        35509 | 36660 => 8, // Rune
        35555 | 36661 => 9, // Schuttgart
        _ => return None,
    })
}

/// Port of `RequestBypassToServer`'s `manor_menu_select` branch: the
/// `ON_NPC_MANOR_BYPASS` listeners of `CastleChamberlain` and
/// `ManorManager`. Parses `ask=<request>&state=<manorId>&time=<0|1>` off the
/// command and dispatches it to the player's last folk NPC.
pub(crate) fn handle_manor_menu_select(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    command: &str,
) {
    // Java gate: `Config.ALLOW_MANOR && lastNpc != null && canInteract && has
    // manor listener`.
    if !world.cfg.general.allow_manor {
        return;
    }
    let Some((request, manor_id, next_period)) = parse_manor_select(command) else {
        crate::game_loop::client::dispatch::report_refused(
            world,
            client_id,
            "manor",
            &format!("Manor: malformed manor_menu_select [{command}]."),
        );
        return;
    };
    let Some(&LastFolkNpc(npc_object_id)) = world.objects.get_component::<LastFolkNpc>(&object_id)
    else {
        return;
    };
    if !crate::game_loop::combat::target::attackable::can_interact(world, object_id, npc_object_id)
    {
        return;
    }
    let Some(npc_id) = npc_id_of(world, npc_object_id) else {
        return;
    };
    let request = ManorRequest {
        client_id,
        player: object_id,
        npc: npc_object_id,
        request,
        manor_id,
        next_period,
    };
    if let Some(castle) = chamberlain_castle_id(npc_id) {
        chamberlain_manor_bypass(world, &request, castle);
    } else if MANOR_MANAGERS.contains(&npc_id) {
        manager_manor_bypass(world, &request, npc_id);
    }
}

/// `ManorManager.NPC`: the castles' Manor Managers.
pub(crate) const MANOR_MANAGERS: [i32; 14] = [
    35644, 35645, 35319, 35366, 36456, 35512, 35558, 35229, 35230, 35231, 35277, 35103, 35145,
    35187,
];

/// One `OnNpcManorBypass` event.
struct ManorRequest {
    client_id: u32,
    player: i32,
    npc: i32,
    request: i32,
    manor_id: i32,
    next_period: bool,
}

fn send_sm(world: &mut World, client_id: u32, id: i16) {
    send_to_client(
        world,
        client_id,
        server_packets::system_message_with(id, &[]),
    );
}

/// `new ExShowSeedInfo(castleId, nextPeriod, hideButtons)`: no list for the
/// next period until the manor is approved.
fn send_seed_info(world: &mut World, client_id: u32, castle_id: i32, next: bool, hide: bool) {
    let seeds = (!next || world.manor.is_manor_approved())
        .then(|| seed_info_entries(world, castle_id, next));
    send_to_client(
        world,
        client_id,
        server_packets::ex_show_seed_info(castle_id, hide, seeds.as_deref()),
    );
}

/// `new ExShowCropInfo(castleId, nextPeriod, hideButtons)`.
fn send_crop_info(world: &mut World, client_id: u32, castle_id: i32, next: bool, hide: bool) {
    let crops = (!next || world.manor.is_manor_approved())
        .then(|| crop_info_entries(world, castle_id, next));
    send_to_client(
        world,
        client_id,
        server_packets::ex_show_crop_info(castle_id, hide, crops.as_deref()),
    );
}

fn send_default_info(world: &mut World, client_id: u32, hide: bool) {
    let crops = default_entries(world);
    send_to_client(
        world,
        client_id,
        server_packets::ex_show_manor_default_info(&crops, hide),
    );
}

/// `CastleChamberlain.onNpcManorBypass`: the castle owner's manor views and
/// setup. `-1` manor id falls back to the chamberlain's own castle.
fn chamberlain_manor_bypass(world: &mut World, r: &ManorRequest, npc_castle: i32) {
    // `isOwner`: a GM, or a member of the clan holding the castle.
    let owner = world
        .objects
        .get_component::<data::model::Player>(&r.player)
        .is_some_and(|p| {
            p.is_gm(&world.data)
                || (p.clan_id != 0 && castle_owner_clan_id(world, npc_castle) == Some(p.clan_id))
        });
    if !owner {
        return;
    }
    let client_id = r.client_id;
    if world.manor.is_under_maintenance() {
        send_sm(
            world,
            client_id,
            sm_ids::THE_MANOR_SYSTEM_IS_CURRENTLY_UNDER_MAINTENANCE,
        );
        return;
    }
    let castle_id = if r.manor_id == -1 {
        npc_castle
    } else {
        r.manor_id
    };

    match r.request {
        3 => send_seed_info(world, client_id, castle_id, r.next_period, true),
        4 => send_crop_info(world, client_id, castle_id, r.next_period, true),
        5 => send_default_info(world, client_id, true),
        // The owner's "Edit Seed Setup" view (`ExShowSeedSetting`), only in
        // the modifiable period.
        7 => {
            if world.manor.is_manor_approved() {
                send_sm(
                    world,
                    client_id,
                    sm_ids::A_MANOR_CANNOT_BE_SET_UP_BETWEEN_4_30_AM_AND_8_PM,
                );
                return;
            }
            let seeds = seed_setting_entries(world, castle_id);
            send_to_client(
                world,
                client_id,
                server_packets::ex_show_seed_setting(castle_id, &seeds),
            );
        }
        // "Edit Crop Setup" (`ExShowCropSetting`).
        8 => {
            if world.manor.is_manor_approved() {
                send_sm(
                    world,
                    client_id,
                    sm_ids::A_MANOR_CANNOT_BE_SET_UP_BETWEEN_4_30_AM_AND_8_PM,
                );
                return;
            }
            let crops = crop_setting_entries(world, castle_id);
            send_to_client(
                world,
                client_id,
                server_packets::ex_show_crop_setting(castle_id, &crops),
            );
        }
        other => warn!("Manor: unknown chamberlain manor request {other}."),
    }
}

/// `ManorManager.onNpcManorBypass`: the trader's seed shop, crop sale,
/// manor views and harvester shop, for the castle in its `manor_id`
/// parameter.
fn manager_manor_bypass(world: &mut World, r: &ManorRequest, npc_id: i32) {
    let client_id = r.client_id;
    if world.manor.is_under_maintenance() {
        send_sm(
            world,
            client_id,
            sm_ids::THE_MANOR_SYSTEM_IS_CURRENTLY_UNDER_MAINTENANCE,
        );
        return;
    }
    let template_id = crate::game_loop::npc::npc_template(world, r.npc)
        .map_or(-1, |t| t.ai_param_i32("manor_id", -1));
    let castle_id = if r.manor_id == -1 {
        template_id
    } else {
        r.manor_id
    };
    match r.request {
        // Seed purchase: only this manager's own castle.
        1 => {
            if template_id != castle_id {
                send_to_client(
                    world,
                    client_id,
                    server_packets::system_message_with(
                        sm_ids::HERE_YOU_CAN_BUY_ONLY_SEEDS_OF_S1_MANOR,
                        &[server_packets::SmParam::CastleName(template_id)],
                    ),
                );
                return;
            }
            let seeds: Vec<server_packets::SeedForSale> = world
                .manor
                .seed_production(castle_id, false)
                .iter()
                .filter(|s| s.amount > 0 && s.price > 0)
                .map(|s| (s.seed_id, s.amount, s.price))
                .collect();
            let money = crate::game_loop::character::inventory::adena(world, r.player);
            send_to_client(
                world,
                client_id,
                server_packets::buy_list_seed(money, castle_id, &seeds),
            );
        }
        // Crop sales: the crops in the bag and this manor's procure.
        2 => {
            let crops = sell_crop_entries(world, r.player, castle_id);
            send_to_client(
                world,
                client_id,
                server_packets::ex_show_sell_crop_list(castle_id, &crops),
            );
        }
        3 => send_seed_info(world, client_id, castle_id, r.next_period, false),
        4 => send_crop_info(world, client_id, castle_id, r.next_period, false),
        5 => send_default_info(world, client_id, false),
        // Buy harvester: the manager's own buylist.
        6 => crate::game_loop::commerce::shop::show_buy_window(
            world,
            client_id,
            r.player,
            r.npc,
            300_000 + npc_id,
        ),
        // Every castle's procure of one crop; `state` carries the crop id.
        9 => {
            let crop_id = r.manor_id;
            let castle_ids: Vec<i32> = world.castles.iter().map(|c| c.id).collect();
            let castles: Vec<(i32, i64, i64, u8)> = castle_ids
                .into_iter()
                .filter_map(|castle| {
                    world
                        .manor
                        .crop_procure_for(castle, crop_id, false)
                        .filter(|c| c.amount > 0)
                        .map(|c| (castle, c.amount, c.price, c.reward_type as u8))
                })
                .collect();
            send_to_client(
                world,
                client_id,
                server_packets::ex_show_procure_crop_detail(crop_id, &castles),
            );
        }
        other => warn!("Manor: unknown manor manager request {other}."),
    }
}

/// `ExShowSellCropList`'s list: one line per crop id the player carries (the
/// first stack of it), with the manor's procure if it buys any.
fn sell_crop_entries(
    world: &World,
    player: i32,
    castle_id: i32,
) -> Vec<server_packets::SellCropEntry> {
    let Some(inventory) = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&player)
    else {
        return Vec::new();
    };
    let mut crops = world.data.manor.all_crops();
    crops.sort_by_key(|s| s.crop_id);
    crops
        .into_iter()
        .filter_map(|seed| {
            let item = inventory.first_of_item(seed.crop_id)?;
            let procure = world
                .manor
                .crop_procure_for(castle_id, seed.crop_id, false)
                .filter(|c| c.amount > 0)
                .map(|c| (c.amount, c.price, c.reward_type as u8));
            Some(server_packets::SellCropEntry {
                object_id: item.object_id,
                crop_id: seed.crop_id,
                seed_level: seed.level,
                reward1_item_id: seed.reward1,
                reward2_item_id: seed.reward2,
                procure,
                count: item.count,
            })
        })
        .collect()
}

mod entries;
mod packets;
mod persist;
mod schedule;
mod settlement;

use entries::{
    crop_info_entries, crop_setting_entries, default_entries, reference_price, seed_info_entries,
    seed_setting_entries,
};
pub(crate) use packets::{
    handle_request_buy_seed, handle_request_procure_crop_list, handle_request_set_crop,
    handle_request_set_seed,
};

pub(crate) use persist::{arm_autosave, handle_autosave, reset_manor_data, save_all_on_shutdown};

pub(crate) use schedule::{advance_manor_mode, next_mode_change_at, schedule_manor_at_boot};

pub(crate) use settlement::manor_cost;

/// Parse `…?ask=<int>&state=<int>&time=<0|1>` (Java splits on `?`, then `&`,
/// each `key=value` on `=`, and `time` is `.equals("1")`).
fn parse_manor_select(command: &str) -> Option<(i32, i32, bool)> {
    let query = command.split_once('?')?.1;
    let mut ask = None;
    let mut state = None;
    let mut time = None;
    for pair in query.split('&') {
        let (key, value) = pair.split_once('=')?;
        match key {
            "ask" => ask = value.parse().ok(),
            "state" => state = value.parse().ok(),
            "time" => time = Some(value == "1"),
            _ => {}
        }
    }
    Some((ask?, state?, time?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_manor_menu_select() {
        assert_eq!(
            parse_manor_select("manor_menu_select?ask=3&state=-1&time=0"),
            Some((3, -1, false))
        );
        assert_eq!(
            parse_manor_select("manor_menu_select?ask=7&state=5&time=1"),
            Some((7, 5, true))
        );
        assert_eq!(parse_manor_select("manor_menu_select"), None);
    }

    #[test]
    fn maps_every_chamberlain_to_its_castle() {
        // Both the light and the dark chamberlain of each castle resolve to it.
        assert_eq!(chamberlain_castle_id(35100), Some(1));
        assert_eq!(chamberlain_castle_id(36653), Some(1));
        assert_eq!(chamberlain_castle_id(35555), Some(9));
        assert_eq!(chamberlain_castle_id(36661), Some(9));
        assert_eq!(chamberlain_castle_id(30001), None);
    }

    // The dist cutover times: refresh 20:00, maintenance 6 min, approve 04:30.
    const DIST_TIMES: ModeTimes = ModeTimes {
        refresh_h: 20,
        refresh_m: 0,
        maintenance_m: 6,
        approve_h: 4,
        approve_m: 30,
    };

    fn at(day: i64, hour: i32, min: i32) -> i64 {
        day * MILLIS_PER_DAY + hour as i64 * MILLIS_PER_HOUR + min as i64 * MILLIS_PER_MINUTE
    }

    #[test]
    fn boot_mode_matches_java_windows() {
        let d = 20_000;
        // Daytime (04:30–20:00) is the settled, approved period.
        assert_eq!(boot_mode(at(d, 10, 0), DIST_TIMES), ManorMode::Approved);
        assert_eq!(boot_mode(at(d, 4, 45), DIST_TIMES), ManorMode::Approved);
        // Overnight (past 20:06, before 04:30) is the editable period.
        assert_eq!(boot_mode(at(d, 2, 0), DIST_TIMES), ManorMode::Modifiable);
        assert_eq!(boot_mode(at(d, 4, 15), DIST_TIMES), ManorMode::Modifiable);
        assert_eq!(boot_mode(at(d, 20, 10), DIST_TIMES), ManorMode::Modifiable);
        // The 6-minute maintenance window right at refresh time.
        assert_eq!(boot_mode(at(d, 20, 3), DIST_TIMES), ManorMode::Maintenance);
        // Late evening at a minute below the maintenance length is the editable
        // period too (Java's hour-blind test guesses APPROVED here).
        assert_eq!(boot_mode(at(d, 22, 0), DIST_TIMES), ManorMode::Modifiable);
        assert_eq!(boot_mode(at(d, 21, 5), DIST_TIMES), ManorMode::Modifiable);
        // The approve minute itself already belongs to the approved period
        // (Java's `min <= approveMin` keeps it editable for another day).
        assert_eq!(boot_mode(at(d, 4, 30), DIST_TIMES), ManorMode::Approved);
        assert_eq!(boot_mode(at(d, 4, 29), DIST_TIMES), ManorMode::Modifiable);
    }

    #[test]
    fn next_mode_change_times() {
        let d = 20_000;
        // APPROVED → today's refresh (20:00).
        assert_eq!(
            next_mode_change_millis(ManorMode::Approved, at(d, 10, 0), DIST_TIMES),
            at(d, 20, 0)
        );
        assert_eq!(
            next_mode_change_millis(ManorMode::Approved, at(d, 21, 0), DIST_TIMES),
            at(d + 1, 20, 0),
            "a past refresh time rolls to tomorrow, as in Java"
        );
        assert_eq!(
            next_mode_change_millis(ManorMode::Maintenance, at(d, 20, 10), DIST_TIMES),
            at(d + 1, 20, 6),
            "so does a past end of maintenance"
        );
        // MAINTENANCE → refresh + maintenance (20:06).
        assert_eq!(
            next_mode_change_millis(ManorMode::Maintenance, at(d, 20, 3), DIST_TIMES),
            at(d, 20, 6)
        );
        // MODIFIABLE → next approve time (04:30), +1 day when already past.
        assert_eq!(
            next_mode_change_millis(ManorMode::Modifiable, at(d, 2, 0), DIST_TIMES),
            at(d, 4, 30)
        );
        assert_eq!(
            next_mode_change_millis(ManorMode::Modifiable, at(d, 5, 0), DIST_TIMES),
            at(d + 1, 4, 30),
            "a past approve time rolls to tomorrow"
        );
    }
}
