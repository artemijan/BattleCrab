//! Offline traders are the only players with no session: visibility scans add
//! them from `World::offline_traders`, and sends to them do nothing.

use crate::game_loop::commerce::private_store::store_type;
use crate::game_loop::helpers::player_name_or_empty;
use tracing::info;

use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::commerce::{ManufactureStore, PrivateBuyStore, PrivateStore};
use network::server_packets as sp;

pub(crate) const STORE_NONE: u8 = 0;
pub(crate) const STORE_SELL: u8 = 1;
pub(crate) const STORE_BUY: u8 = 3;
pub(crate) const STORE_MANUFACTURE: u8 = 5;
pub(crate) const STORE_PACKAGE_SELL: u8 = 8;
/// Never worn by a player, only written to the offline table to mark a buff
/// shop, whose item lines are `(skill id, 0, price)`.
pub(crate) const STORE_SELL_BUFFS: i32 = 9;

#[derive(Debug, Clone, Copy)]
pub struct OfflineTrader {
    /// Kept across restarts, so `OfflineMaxDays` counts from the first detach.
    pub start_time_millis: i64,
}

pub(crate) fn is_offline_trader(world: &World, object_id: i32) -> bool {
    world.offline_traders.contains_key(&object_id)
}

/// `MANUFACTURE` is gated by `OfflineTradeEnable`, not `OfflineCraftEnable`, on
/// purpose.
pub(crate) fn can_enter_offline_mode(world: &World, object_id: i32) -> bool {
    let cfg = &world.cfg.offline_trade;
    // Only an Olympiad match blocks this; a merely registered shop goes offline
    // and is unregistered.
    let in_olympiad = world.olympiad.is_in_competition(object_id)
        || crate::game_loop::olympiad::is_observing(world, object_id);
    let on_event = world.events.tvt.player_list.contains(&object_id);
    let jailed = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.jailed);
    if in_olympiad || on_event || jailed {
        return false;
    }
    let mut can_set_shop = match store_type(world, object_id) {
        STORE_SELL | STORE_PACKAGE_SELL | STORE_BUY | STORE_MANUFACTURE => cfg.trade_enable,
        _ => false,
    };
    if cfg.mode_in_peace_zone
        && !crate::game_loop::space::zones::has_zone_flag(
            world,
            object_id,
            data::zone_data::ZoneKind::Peace,
        )
    {
        can_set_shop = false;
    }
    can_set_shop
}

pub(crate) fn enter_offline_mode(world: &mut World, client_id: u32) -> bool {
    let Some(ClientSession::InGame(s)) = world.clients.get(&client_id) else {
        return false;
    };
    let object_id = s.player_object_id();
    if !can_enter_offline_mode(world, object_id) {
        return false;
    }

    crate::game_loop::net::record_accounting(world, client_id, "offline_mode", None);
    if let Some(ClientSession::InGame(s)) = world.clients.remove(&client_id) {
        s.send(sp::leave_world());
    }
    // The login server must still be told of the logout.
    crate::game_loop::net::release_account(world, client_id);

    crate::game_loop::party::on_player_leave_world(world, object_id);
    crate::game_loop::olympiad::unregister(world, object_id);
    crate::game_loop::servitor::on_owner_leave_world(world, object_id);
    crate::game_loop::skills::cubic::on_owner_leave_world(world, object_id);
    // No friend or clan "logged off" notice on purpose: the character still
    // counts as online.

    if world.cfg.offline_trade.set_name_color
        && let Some(p) = world.objects.get_component_mut::<Player>(&object_id)
    {
        p.name_color = world.cfg.offline_trade.name_color;
    }
    add_offline_abnormal_effect(world, object_id);
    crate::game_loop::space::visibility::refresh_char_info(world, object_id);

    crate::game_loop::character::sit_stand::sit_down(world, object_id);

    let start_time_millis = commons::util::now_millis();
    world
        .offline_traders
        .insert(object_id, OfflineTrader { start_time_millis });

    if world.cfg.offline_trade.store_in_realtime {
        store_trader(world, object_id);
    }
    crate::game_loop::net::store_player_now(world, object_id);

    let name = player_name_or_empty(world, object_id);
    info!("GameLoop: '{name}' entered offline shop mode.");
    true
}

fn add_offline_abnormal_effect(world: &mut World, object_id: i32) {
    if world.cfg.offline_trade.abnormal_effects.is_empty() {
        return;
    }
    let pick = *world.pick(&world.cfg.offline_trade.abnormal_effects);
    let mut visuals = world
        .objects
        .get_component::<data::model::components::player::AdminVisuals>(&object_id)
        .cloned()
        .unwrap_or_default();
    visuals.0.push(pick);
    world.objects.add_components(&object_id, visuals);
}

/// Safe to call for a player who is not an offline trader: it then only clears
/// stale rows.
pub(crate) fn remove_trader(world: &mut World, object_id: i32) {
    let was_offline = world.offline_traders.remove(&object_id).is_some();
    let _ = world
        .db
        .send(db::DbCommand::ClearOfflineTrader { char_id: object_id });
    if was_offline {
        crate::game_loop::net::store_and_remove_player(world, object_id);
    }
}

pub(crate) fn on_store_type_cleared(world: &mut World, object_id: i32) {
    if !is_offline_trader(world, object_id) {
        return;
    }
    if world.cfg.offline_trade.disconnect_finished {
        remove_trader(world, object_id);
    } else if world.cfg.offline_trade.store_in_realtime {
        let _ = world
            .db
            .send(db::DbCommand::ClearOfflineTrader { char_id: object_id });
    }
}

pub(crate) fn store_trader(world: &World, object_id: i32) {
    let Some(&OfflineTrader { start_time_millis }) = world.offline_traders.get(&object_id) else {
        return;
    };
    let store_type = store_type(world, object_id);
    let selling_buffs = crate::game_loop::commerce::sell_buffs::is_selling(world, object_id);
    let (title, items) = match store_type {
        STORE_PACKAGE_SELL if selling_buffs => {
            let title = world
                .objects
                .get_component::<PrivateStore>(&object_id)
                .map_or_default(|s| s.title.clone());
            let items = world
                .objects
                .get_component::<Player>(&object_id)
                .map_or_default(|p| {
                    p.sell_buff_list
                        .iter()
                        .map(|&(skill_id, price)| (skill_id, 0, price))
                        .collect()
                });
            (title, items)
        }
        STORE_SELL | STORE_PACKAGE_SELL => {
            let Some(store) = world.objects.get_component::<PrivateStore>(&object_id) else {
                return;
            };
            (
                store.title.clone(),
                // A sell line stores the object id (the exact instance on
                // offer), a buy line the item id.
                store
                    .items
                    .iter()
                    .map(|i| (i.object_id, i.count, i.price))
                    .collect(),
            )
        }
        STORE_BUY => {
            let Some(store) = world.objects.get_component::<PrivateBuyStore>(&object_id) else {
                return;
            };
            (
                store.title.clone(),
                store
                    .items
                    .iter()
                    .map(|i| (i.item_id, i.count, i.price))
                    .collect(),
            )
        }
        STORE_MANUFACTURE => {
            let Some(store) = world.objects.get_component::<ManufactureStore>(&object_id) else {
                return;
            };
            (
                store.title.clone(),
                store
                    .items
                    .iter()
                    .map(|&(recipe_id, cost)| (recipe_id, 0, cost))
                    .collect(),
            )
        }
        _ => return,
    };
    let _ = world.db.send(db::DbCommand::StoreOfflineTrader {
        char_id: object_id,
        time: start_time_millis,
        store_type: if selling_buffs {
            STORE_SELL_BUFFS
        } else {
            i32::from(store_type)
        },
        title,
        items,
    });
}

pub(crate) fn on_transaction(world: &mut World, object_id: i32) {
    if !is_offline_trader(world, object_id) || !world.cfg.offline_trade.store_in_realtime {
        return;
    }
    if store_type(world, object_id) == STORE_NONE {
        return;
    }
    store_trader(world, object_id);
}

pub(crate) fn on_enter_world(world: &mut World, object_id: i32) {
    if !world.cfg.offline_trade.any_enabled() {
        return;
    }
    let _ = world
        .db
        .send(db::DbCommand::ClearOfflineTrader { char_id: object_id });
}

/// Showing an account's character list evicts its unattended shops.
pub(crate) fn on_character_list(world: &mut World, char_ids: &[i32]) {
    if !world.cfg.offline_trade.disconnect_same_account {
        return;
    }
    for &char_id in char_ids {
        if is_offline_trader(world, char_id) {
            remove_trader(world, char_id);
        }
    }
}

pub(crate) fn store_offliners(world: &World) {
    let cfg = &world.cfg.offline_trade;
    if !cfg.any_enabled() || !cfg.restore_offliners || cfg.store_in_realtime {
        return;
    }
    let ids: Vec<i32> = world.offline_traders.keys().copied().collect();
    for id in &ids {
        store_trader(world, *id);
    }
    if !ids.is_empty() {
        info!("GameLoop: stored {} offline shop(s).", ids.len());
    }
}

pub(crate) fn handle_voiced_offline(world: &mut World, client_id: u32) {
    let cfg = &world.cfg.offline_trade;
    if !cfg.enable_offline_command || !cfg.any_enabled() {
        return;
    }
    let Some(ClientSession::InGame(s)) = world.clients.get(&client_id) else {
        return;
    };
    let object_id = s.player_object_id();
    if store_type(world, object_id) == STORE_NONE {
        s.send(sp::system_message_with(
            sp::sm_ids::PRIVATE_STORE_ALREADY_CLOSED,
            &[],
        ));
        s.send(sp::action_failed());
        return;
    }
    if !may_leave_for_offline(world, object_id) {
        s.send(sp::action_failed());
        return;
    }
    s.send(sp::confirm_dlg(i32::from(
        sp::sm_ids::DO_YOU_WISH_TO_EXIT_THE_GAME,
    )));
}

fn may_leave_for_offline(world: &World, object_id: i32) -> bool {
    crate::game_loop::helpers::instance_of(world, object_id) == 0
        && !world
            .objects
            .has_component::<data::model::boat::InVehicle>(&object_id)
        && crate::game_loop::net::can_logout(world, object_id)
}

/// Re-checks the gates, which may have changed while the dialog was open.
/// Returns `true` when the reply was this dialog's.
pub(crate) fn handle_exit_game_answer(world: &mut World, client_id: u32, yes: bool) -> bool {
    let cfg = &world.cfg.offline_trade;
    if !cfg.enable_offline_command || !cfg.any_enabled() {
        return false;
    }
    if !yes {
        return true;
    }
    let Some(ClientSession::InGame(s)) = world.clients.get(&client_id) else {
        return true;
    };
    let object_id = s.player_object_id();
    if store_type(world, object_id) == STORE_NONE {
        s.send(sp::system_message_with(
            sp::sm_ids::PRIVATE_STORE_ALREADY_CLOSED,
            &[],
        ));
        return true;
    }
    if !may_leave_for_offline(world, object_id) {
        return true;
    }
    crate::game_loop::olympiad::unregister(world, object_id);
    if !enter_offline_mode(world, client_id) {
        crate::game_loop::net::handle_logout(world, client_id);
    }
    true
}

/// Rows are always loaded, so this is also where they are cleared when the
/// feature is off.
pub(crate) fn restore_offline_traders(world: &mut World, traders: Vec<db::OfflineTraderRow>) {
    let cfg = world.cfg.offline_trade.clone();
    if !cfg.any_enabled() || !cfg.restore_offliners {
        return;
    }
    let now = commons::util::now_millis();
    let mut restored = 0usize;
    for row in traders {
        if cfg.max_days > 0 && row.time + i64::from(cfg.max_days) * 86_400_000 <= now {
            let _ = world.db.send(db::DbCommand::ClearOfflineTrader {
                char_id: row.char.object_id,
            });
            continue;
        }
        let sell_buffs = row.store_type == STORE_SELL_BUFFS;
        let store_type = if sell_buffs {
            STORE_PACKAGE_SELL
        } else {
            u8::try_from(row.store_type).unwrap_or(STORE_NONE)
        };
        if store_type == STORE_NONE {
            continue;
        }
        if restore_one(world, row, store_type, sell_buffs) {
            restored += 1;
        }
    }
    if restored > 0 {
        info!("GameLoop: restored {restored} offline shop(s).");
    }
}

fn restore_one(
    world: &mut World,
    mut row: db::OfflineTraderRow,
    store_type: u8,
    sell_buffs: bool,
) -> bool {
    use crate::game_loop::skills::expertise;
    use data::model::components::commerce::StoreItem;
    use data::model::inventory::Inventory;

    let object_id = row.char.object_id;
    if world.objects.get_component::<Player>(&object_id).is_some() {
        return false;
    }

    crate::game_loop::character::subclass::clamp_restored(world, &mut row.char.subclasses);
    crate::game_loop::items::unwear_hero_items_at_restore(world, &mut row.char);
    crate::game_loop::client::lobby::select::snap_restored_z(world, &mut row.char);
    let mut bundle = Player::from_char(&world.data, &row.char);
    bundle.restore_reuses(&row.char, world.tick, commons::util::now_millis());
    bundle.restore_item_reuses(
        &world.data,
        &row.char,
        world.tick,
        commons::util::now_millis(),
    );
    bundle.restore_buffs(&row.char);
    crate::game_loop::items::delivery::catch_up(world, &mut bundle);
    bundle.player.store_type = store_type;
    if world.cfg.offline_trade.set_name_color {
        bundle.player.name_color = world.cfg.offline_trade.name_color;
    }
    crate::game_loop::stats::weight::apply_at_load(world, &mut bundle);
    expertise::apply_at_load(world, &mut bundle);
    let pending_buffs = std::mem::take(&mut bundle.pending_buffs);
    crate::game_loop::client::lobby::enter_world::spawn_into(bundle, world);

    // Items, skills, stats and effects must all be restored, or the shop stands
    // with raw base stats.
    crate::game_loop::client::lobby::enter_world::restore_char_data(world, object_id);
    crate::game_loop::skills::effects::restore_persisted_buffs(world, object_id, &pending_buffs);
    crate::game_loop::space::zones::revalidate_zone(world, object_id, true);

    match store_type {
        STORE_PACKAGE_SELL if sell_buffs => {
            if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
                p.selling_buffs = true;
                p.sell_buff_list = row
                    .items
                    .iter()
                    .map(|&(skill_id, _, price)| (skill_id, price))
                    .collect();
            }
            world.objects.add_components(
                &object_id,
                PrivateStore {
                    items: Vec::new(),
                    title: row.title,
                    packaged: true,
                    locked: false,
                },
            );
        }
        STORE_SELL | STORE_PACKAGE_SELL => {
            let items: Vec<StoreItem> = row
                .items
                .iter()
                .filter_map(|&(object_id_of_line, count, price)| {
                    let inv = world.objects.get_component::<Inventory>(&object_id)?;
                    let it = inv.by_object_id(object_id_of_line)?;
                    Some(StoreItem {
                        object_id: it.object_id,
                        item_id: it.item_id,
                        count: count.min(it.count),
                        price,
                        enchant: it.enchant_level,
                    })
                })
                .collect();
            world.objects.add_components(
                &object_id,
                PrivateStore {
                    items,
                    title: row.title,
                    packaged: store_type == STORE_PACKAGE_SELL,
                    locked: false,
                },
            );
        }
        STORE_BUY => {
            let items = row
                .items
                .iter()
                .map(
                    |&(item_id, count, price)| data::model::components::commerce::WantedItem {
                        item_id,
                        count,
                        price,
                        enchant: 0,
                    },
                )
                .collect();
            world.objects.add_components(
                &object_id,
                PrivateBuyStore {
                    items,
                    title: row.title,
                    locked: false,
                },
            );
        }
        STORE_MANUFACTURE => {
            let items = row
                .items
                .iter()
                .map(|&(recipe_id, _, cost)| (recipe_id, cost))
                .collect();
            world.objects.add_components(
                &object_id,
                ManufactureStore {
                    items,
                    title: row.title,
                },
            );
        }
        _ => return false,
    }

    world.offline_traders.insert(
        object_id,
        OfflineTrader {
            start_time_millis: row.time,
        },
    );
    crate::game_loop::character::sit_stand::sit_down(world, object_id);
    add_offline_abnormal_effect(world, object_id);
    let due = world.tick + world.cfg.character.character_data_store_interval_ticks;
    world.player_autosave_due.insert(object_id, due);
    true
}

/// Narrower than the offline-entry list on purpose: a `PACKAGE_SELL` shop can
/// go offline but stays killable.
pub(crate) fn is_damage_immune(world: &World, object_id: i32) -> bool {
    let cfg = &world.cfg.offline_trade;
    if !cfg.mode_no_damage || !is_offline_trader(world, object_id) {
        return false;
    }
    match store_type(world, object_id) {
        STORE_SELL | STORE_BUY => cfg.trade_enable,
        STORE_MANUFACTURE => cfg.craft_enable,
        _ => false,
    }
}
