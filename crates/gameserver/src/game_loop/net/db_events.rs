//! The DB event fan-out: route each boot-loaded table and query result to
//! its owning module.

use super::on_characters_loaded;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::world::World;
use db::CreateResult;
use db::DbEvent;
use network::loginlink::LoginLinkCommand;
use network::server_packets;
use tracing::info;
use tracing::warn;
/// One DB result: a boot-load table landing, or a mid-session read's
/// continuation (character list, name check, id block…).
pub(crate) fn handle_db_event(world: &mut World, event: DbEvent) {
    match event {
        event @ (DbEvent::CharactersLoaded { .. }
        | DbEvent::SelectedCharacterLoaded { .. }
        | DbEvent::CharacterCreated { .. }
        | DbEvent::CharCount { .. }
        | DbEvent::FreightPreviewLoaded { .. }
        | DbEvent::PetNameChecked { .. }
        | DbEvent::FreightRefused { .. }
        | DbEvent::OfflineCharacterMoved { .. }
        | DbEvent::CharDetailLoaded { .. }
        | DbEvent::SecondaryAuthLoaded { .. }
        | DbEvent::NameCreatable { .. }
        | DbEvent::IdBlock { .. }) => on_query_result(world, event),
        event @ (DbEvent::PremiumLoaded { .. }
        | DbEvent::MailLoaded { .. }
        | DbEvent::PunishmentsLoaded { .. }
        | DbEvent::MenteesLoaded { .. }
        | DbEvent::PartyMatchingHistoryLoaded { .. }
        | DbEvent::BotReportsLoaded { .. }
        | DbEvent::BufferSchemesLoaded { .. }
        | DbEvent::FavoritesLoaded { .. }
        | DbEvent::InstanceTimesLoaded { .. }
        | DbEvent::OfflineTradersLoaded { .. }
        | DbEvent::CustomMailLoaded { .. }
        | DbEvent::BirthdaysLoaded { .. }) => on_player_data_loaded(world, event),
        event @ (DbEvent::AnnouncementsLoaded { .. }
        | DbEvent::AirShipLicensesLoaded { .. }
        | DbEvent::GlobalVariablesLoaded { .. }
        | DbEvent::UndergroundColiseumLoaded { .. }
        | DbEvent::GroundItemsLoaded { .. }
        | DbEvent::MdtLoaded { .. }
        | DbEvent::ItemAuctionsLoaded { .. }
        | DbEvent::CommissionItemsLoaded { .. }
        | DbEvent::NpcRespawnsLoaded { .. }
        | DbEvent::GrandBossesLoaded { .. }
        | DbEvent::CursedWeaponsLoaded { .. }
        | DbEvent::BuyListStockLoaded { .. }) => on_world_data_loaded(world, event),
        event @ (DbEvent::ClanHallsLoaded { .. }
        | DbEvent::ClanHallBiddersLoaded { .. }
        | DbEvent::ClansLoaded { .. }) => on_clan_data_loaded(world, event),
        event @ (DbEvent::CastlesLoaded { .. }
        | DbEvent::SiegesLoaded { .. }
        | DbEvent::ManorLoaded { .. }
        | DbEvent::ResidenceFunctionsLoaded { .. }
        | DbEvent::MercenariesLoaded { .. }
        | DbEvent::SiegeGuardsLoaded { .. }
        | DbEvent::FortsLoaded { .. }) => on_residence_data_loaded(world, event),
        event @ (DbEvent::OlympiadLoaded { .. }
        | DbEvent::HeroesLoaded { .. }
        | DbEvent::HeroFightsLoaded { .. }) => on_olympiad_data_loaded(world, event),
    }
}

/// A mid-session read coming back: the character lobby, name and pet-name
/// checks, freight, character detail, the secondary password and id blocks.
fn on_query_result(world: &mut World, event: DbEvent) {
    match event {
        DbEvent::CharactersLoaded {
            client_id,
            account,
            chars,
            send_list,
        } => {
            on_characters_loaded(world, client_id, &account, chars, send_list);
        }
        DbEvent::SelectedCharacterLoaded {
            client_id,
            request,
            chr,
        } => {
            crate::game_loop::client::lobby::select::on_selected_character_loaded(
                world,
                client_id,
                request,
                chr.map(|c| *c),
            );
        }
        DbEvent::CharacterCreated { client_id, result } => {
            if matches!(result, CreateResult::Ok) {
                // `LOGGER_ACCOUNTING.info("Created new character, " + …)`.
                super::record_accounting(world, client_id, "char_create", None);
            }
            let body = match result {
                CreateResult::Ok => server_packets::char_create_ok(),
                // NAME_ALREADY_EXISTS=2, TOO_MANY=1, CREATION_FAILED=0.
                CreateResult::NameExists => server_packets::char_create_fail(2),
                CreateResult::TooMany => server_packets::char_create_fail(1),
                CreateResult::Fail => server_packets::char_create_fail(0),
            };
            send_to_client(world, client_id, body);
        }
        DbEvent::CharCount {
            account,
            count,
            del_times,
        } => {
            let _ = world.login.link.send(LoginLinkCommand::ReplyCharacters {
                account,
                chars: count,
                del_times,
            });
        }
        DbEvent::FreightPreviewLoaded {
            client_id,
            char_id,
            item_ids,
        } => crate::game_loop::commerce::warehouse::on_freight_preview(
            world, client_id, char_id, item_ids,
        ),
        DbEvent::PetNameChecked {
            client_id,
            name,
            exists,
        } => crate::game_loop::servitor::pet_name::on_pet_name_checked(
            world, client_id, name, exists,
        ),
        DbEvent::FreightRefused {
            sender_id,
            items,
            fee,
        } => {
            crate::game_loop::commerce::warehouse::on_freight_refused(
                world, sender_id, &items, fee,
            );
        }
        DbEvent::OfflineCharacterMoved {
            client_id,
            char_name,
            x,
            y,
            z,
            moved,
        } => crate::game_loop::admin::teleport::on_offline_character_moved(
            world,
            client_id,
            &char_name,
            (x, y, z),
            moved,
        ),
        DbEvent::CharDetailLoaded {
            client_id,
            name,
            detail,
        } => {
            crate::game_loop::social::friends::on_char_detail_loaded(
                world, client_id, name, detail,
            );
        }
        DbEvent::SecondaryAuthLoaded {
            client_id,
            password,
            wrong_attempts,
        } => crate::game_loop::client::secondary_auth::on_loaded(
            world,
            client_id,
            password,
            wrong_attempts,
        ),
        DbEvent::NameCreatable { client_id, result } => {
            send_to_client(
                world,
                client_id,
                server_packets::ex_is_char_name_creatable(result),
            );
        }
        DbEvent::IdBlock { start, end } => {
            world.id_pool = start..end;
        }
        _ => unreachable!("`handle_db_event` routed another event to `on_query_result`"),
    }
}

/// Boot loads of per-player and per-account tables: premium, mail,
/// punishments, mentoring, party-matching history, bot reports, buffer
/// schemes, favorites, instance times, offline traders, birthdays.
fn on_player_data_loaded(world: &mut World, event: DbEvent) {
    match event {
        DbEvent::PremiumLoaded { entries } => {
            info!("GameLoop: loaded {} premium accounts.", entries.len());
            world.premium = entries.into_iter().collect();
        }
        DbEvent::MailLoaded {
            messages,
            attachments,
            char_ids_by_name,
            block_lists,
        } => {
            crate::game_loop::mail::on_loaded(
                world,
                messages,
                attachments,
                char_ids_by_name,
                block_lists,
            );
        }
        DbEvent::PunishmentsLoaded {
            next_id,
            punishments,
        } => {
            crate::game_loop::moderation::punishment::on_loaded(world, next_id, punishments);
        }
        DbEvent::MenteesLoaded { pairs, infos } => {
            crate::game_loop::social::mentoring::on_loaded(world, pairs, infos);
        }
        DbEvent::PartyMatchingHistoryLoaded { rows } => {
            for (title, leader) in rows {
                world.matching_rooms.add_history(title, leader);
            }
        }
        DbEvent::BotReportsLoaded { rows } => {
            let last_reset = crate::game_loop::moderation::bot_report::last_reset_millis(
                &world.cfg.bot_report,
                commons::util::now_millis(),
            );
            crate::game_loop::moderation::bot_report::on_loaded(world, rows, last_reset);
        }
        DbEvent::BufferSchemesLoaded { entries } => {
            // Java `SchemeBufferTable.load` drops any saved skill id no longer
            // in `_availableBuffs`; the buffer table lives here on the game
            // thread, so the filter runs at insert time (like grand bosses).
            for (object_id, scheme_name, skills) in entries {
                let skills: Vec<i32> = skills
                    .into_iter()
                    .filter(|id| world.data.scheme_buffer.contains(*id))
                    .collect();
                world
                    .buffer_schemes
                    .entry(object_id)
                    .or_default()
                    .push((scheme_name, skills));
            }
            info!(
                "GameLoop: loaded buffer schemes for {} characters.",
                world.buffer_schemes.len()
            );
        }
        DbEvent::FavoritesLoaded { entries } => {
            // `favId` is a table-wide AUTOINCREMENT PK; seed the game-thread
            // allocator past the highest loaded id so new favorites stay unique.
            let mut max_id = 0;
            for (player_id, fav_id, title, bypass, add_date) in entries {
                max_id = max_id.max(fav_id);
                world.bbs_favorites.entry(player_id).or_default().push(
                    crate::game_loop::world::Favorite {
                        fav_id,
                        title,
                        bypass,
                        add_date,
                    },
                );
            }
            world.next_fav_id = max_id + 1;
            info!(
                "GameLoop: loaded favorites for {} characters.",
                world.bbs_favorites.len()
            );
        }
        DbEvent::InstanceTimesLoaded { rows } => {
            // `restoreInstanceTimes` keeps only the penalties still running.
            let now = commons::util::now_millis();
            for (char_id, template_id, time) in rows {
                if time > now {
                    world
                        .instances
                        .set_reenter_penalty(char_id, template_id, time);
                }
            }
        }
        DbEvent::OfflineTradersLoaded { traders } => {
            // `GameServer.main`'s `OfflineTraderTable.restoreOfflineTraders()`.
            crate::game_loop::commerce::offline_trade::restore_offline_traders(world, traders);
            world.boot_deliveries = Vec::new();
            // The offline traders are the last boot-load data (static datapack
            // already loaded synchronously at startup); release the login-link
            // task to connect now that the world is fully populated
            // (`LoginServerThread.start()` closes `GameServer`'s boot).
            if let Some(ready) = world.login.ready.take() {
                let _ = ready.send(());
            }
        }
        DbEvent::CustomMailLoaded { rows } => {
            crate::game_loop::mail::custom::apply_loaded(world, rows);
        }
        DbEvent::BirthdaysLoaded { rows } => {
            crate::game_loop::upkeep::birthday::apply_loaded(world, rows);
        }
        _ => unreachable!("`handle_db_event` routed another event to `on_player_data_loaded`"),
    }
}

/// Boot loads of world-wide tables: announcements, airship licenses, global
/// variables, the coliseum, ground items, the monster race, item auctions,
/// commission, NPC and grand-boss respawns, cursed weapons and buy-list stock.
fn on_world_data_loaded(world: &mut World, event: DbEvent) {
    match event {
        DbEvent::AnnouncementsLoaded { rows } => {
            info!("GameLoop: loaded {} announcements.", rows.len());
            crate::game_loop::upkeep::announcements::load(world, rows);
        }
        DbEvent::AirShipLicensesLoaded { entries } => {
            info!("GameLoop: loaded {} private airships.", entries.len());
            world.air_ship_licenses = entries.into_iter().collect();
        }
        DbEvent::GlobalVariablesLoaded { entries } => {
            info!("GameLoop: loaded {} global variables.", entries.len());
            world.global_vars = entries.into_iter().collect();
            for start in world.script_hooks.on_global_vars_loaded {
                start(world);
            }
            crate::game_loop::events::underground_coliseum::start(world);
            // Re-derive upgraded castle-door HP now that the ratios are known
            // (the doors spawned before this table landed) — Java's
            // `loadDoorUpgrade` at castle load.
            crate::game_loop::siege::treasury::apply_door_upgrades_at_boot(world);
        }
        DbEvent::UndergroundColiseumLoaded { best_teams } => {
            world.events.underground_coliseum.best_teams = best_teams
                .into_iter()
                .map(|(arena, leader, wins)| (arena, (leader, wins)))
                .collect();
        }
        DbEvent::GroundItemsLoaded { items } => {
            let n = crate::game_loop::items::ground_items::restore_from_db(world, &items);
            info!("GameLoop: restored {n} ground items.");
        }
        DbEvent::MdtLoaded { history, bets } => {
            crate::game_loop::activities::monster_race::on_mdt_loaded(world, history, bets);
        }
        DbEvent::ItemAuctionsLoaded {
            next_auction_id,
            auctions,
        } => {
            crate::game_loop::items::item_auction::on_loaded(world, next_auction_id, auctions);
        }
        DbEvent::CommissionItemsLoaded { rows } => {
            crate::game_loop::commerce::commission::on_loaded(world, rows);
        }
        DbEvent::NpcRespawnsLoaded { rows } => {
            // Settle the `dbSave` spawns the static pass deferred (Java's
            // `DBSpawnManager.load` + the `spawnNpc` hand-off).
            crate::game_loop::npc::bosses::boss_respawn::resolve_boot(world, &rows);
        }
        DbEvent::GrandBossesLoaded { bosses } => {
            // Java skips rows whose NPC template is missing (`NpcData
            // .getTemplate(bossId) != null`); the datapack lives here on the
            // game thread, so the filter runs at insert time.
            world.grand_bosses = bosses
                .into_iter()
                .filter(|b| world.data.npc_data.get(b.boss_id).is_some())
                .map(|b| (b.boss_id, b))
                .collect();
            info!(
                "GameLoop: loaded {} grand bosses.",
                world.grand_bosses.len()
            );
            // Spawn the ones that are up, arm timers for the rest, and
            // immediately respawn any whose window elapsed while the server
            // was down. Must run *here*, once the data has landed — the
            // static world (`spawn_all`, geo) is already up before the loop.
            crate::game_loop::npc::bosses::grand_boss::resolve_at_boot(world);
        }
        // `CursedWeaponsManager.load()` returns before reading anything when
        // `AllowCursedWeapons` is off, so the manager holds no weapons and the
        // drop/transfer paths have nothing to act on.
        DbEvent::CursedWeaponsLoaded { .. } if !world.cfg.general.allow_cursed_weapons => {
            info!("CursedWeaponsManager: disabled by AllowCursedWeapons.");
        }
        DbEvent::CursedWeaponsLoaded { rows } => {
            // Build from the XML config, compute each skill's max level, then
            // overlay the persisted wielder state (Java `restore` →
            // `reActivate`). The default table is empty, so both usually
            // start inactive.
            let mut weapons = crate::game_loop::items::cursed_weapon::from_config(&world.data);
            for cw in &mut weapons {
                if let Some(row) = rows.iter().find(|r| r.item_id == cw.item_id) {
                    cw.player_id = row.char_id;
                    cw.player_reputation = row.player_reputation;
                    cw.player_pk_kills = row.player_pk_kills;
                    cw.nb_kills = row.nb_kills;
                    cw.end_time = row.end_time;
                    cw.is_activated = true;
                }
            }
            info!("GameLoop: loaded {} cursed weapons.", weapons.len());
            world.cursed_weapons = weapons;
            // Java `restore()` → `reActivate()`: a weapon that survived a
            // restart gets its `RemoveTask` armed again. Without this the
            // restored curse is immortal — the wielder keeps it forever,
            // since only this timer ever calls `endOfLife`. One whose
            // deadline passed while the server was down fires immediately
            // (`arm_expiry` clamps the delay at 0, `handle_expiry`
            // re-checks `end_time`).
            for idx in 0..world.cursed_weapons.len() {
                if world.cursed_weapons[idx].is_activated {
                    crate::game_loop::items::cursed_weapon::arm_expiry(world, idx);
                } else {
                    // `controlPlayers`: a character still holding a weapon
                    // that is not activated loses it, with the weapon's
                    // stored reputation and pk-kills.
                    let cw = &world.cursed_weapons[idx];
                    let (item_id, reputation, pk_kills) =
                        (cw.item_id, cw.player_reputation, cw.player_pk_kills);
                    let skill_ids =
                        crate::game_loop::admin::cursed_weapons::curse_granted_skill_ids(
                            world, idx, item_id,
                        );
                    let _ = world.db.send(db::DbCommand::ControlCursedWeaponHolder {
                        item_id,
                        reputation,
                        pk_kills,
                        skill_ids,
                    });
                }
            }
        }
        // `BuyListData.load`'s restore loop and both its guards: a row whose
        // list or product the datapack no longer declares is warned about and
        // dropped, and `count < maxCount` skips a row that is already full —
        // which also discards its deadline, since a full product has no timer.
        //
        // That second check is what handles a row for a product that has since
        // *lost* its `count` attribute, too: an unlimited product's `maxCount`
        // is -1, so every saved count is `>=` it. No separate limited-stock
        // test is needed, and Java has none either.
        DbEvent::BuyListStockLoaded { rows } => {
            let mut restored = 0usize;
            for (list_id, item_id, count, next_restock_time) in rows {
                let Some(max_count) = world
                    .data
                    .buy_lists
                    .get(list_id)
                    .and_then(|l| l.product(item_id))
                    .map(|p| p.max_count)
                else {
                    warn!(
                        "BuyList stock found in database but not loaded from xml! \
                         BuyListId: {list_id} ItemId: {item_id}"
                    );
                    continue;
                };
                if count >= max_count {
                    continue;
                }
                world.buy_list_stock.insert(
                    (list_id, item_id),
                    crate::game_loop::commerce::shop::ProductStock {
                        count,
                        next_restock_time,
                    },
                );
                crate::game_loop::commerce::shop::restart_restock_task(
                    world,
                    list_id,
                    item_id,
                    next_restock_time,
                );
                restored += 1;
            }
            info!("BuyListData: Restored stock for {restored} products.");
        }
        _ => unreachable!("`handle_db_event` routed another event to `on_world_data_loaded`"),
    }
}

/// Boot loads of clans and clan halls.
fn on_clan_data_loaded(world: &mut World, event: DbEvent) {
    match event {
        DbEvent::ClanHallsLoaded { rows } => {
            // Start from the static defs, then overlay persisted ownership.
            let mut halls = (*world.data.clan_halls).clone();
            for row in &rows {
                if let Some(hall) = halls.get_mut(&row.id) {
                    hall.owner_id = row.owner_id;
                    hall.paid_until = row.paid_until;
                }
            }
            let owned = halls.values().filter(|h| h.owner_id != 0).count();
            info!(
                "GameLoop: loaded {} clan halls ({} owned).",
                halls.len(),
                owned
            );
            world.clan_halls = halls;
            // The lease checks (Java `ClanHall.setOwner` on load) are armed at
            // `ClansLoaded`: they pay from the owner's clan warehouse.
        }
        DbEvent::ClanHallBiddersLoaded { rows } => {
            use data::model::clan_hall::ClanHallBid;
            for row in &rows {
                world
                    .clan_hall_bids
                    .entry(row.clan_hall_id)
                    .or_default()
                    .insert(
                        row.clan_id,
                        ClanHallBid {
                            amount: row.bid,
                            bid_time: row.bid_time,
                        },
                    );
            }
            info!("GameLoop: loaded {} clan-hall auction bids.", rows.len());
            // Arm the weekly auction close now that the bids exist.
            crate::game_loop::clans::hall_auction::schedule_weekly_close(world);
        }
        DbEvent::ClansLoaded {
            clans,
            wars,
            crests,
            recruit_clans,
            recruit_waiting,
            recruit_applicants,
            notices,
        } => {
            world.clan_notices = notices
                .into_iter()
                .map(|(id, enabled, text)| (id, (enabled, text)))
                .collect();
            info!(
                "GameLoop: loaded {} clans, {} clan wars, {} crests, {} recruiting clans, \
                 {} waiting players, {} applications.",
                clans.len(),
                wars.len(),
                crests.len(),
                recruit_clans.len(),
                recruit_waiting.len(),
                recruit_applicants.iter().len()
            );
            world.clans = clans.into_iter().map(|c| (c.id, c)).collect();
            crate::game_loop::clans::clear_expired_penalties(world, commons::util::now_millis());
            // `scheduleAtFixedRate(this::updateClanRanks, 1000, 1200000)`.
            world.scheduler.schedule(
                world.tick + data::model::ticks::ms_to_ticks(1000),
                crate::game_loop::scheduler::ScheduledTask::UpdateClanRanks,
            );
            crate::game_loop::clans::mastery::restore_tasks(world);
            world.clan_wars = wars;
            crate::game_loop::clans::crests::load_crests(world, crests);
            crate::game_loop::clans::recruit::load_recruit_clans(world, recruit_clans);
            world.recruit_waiting = recruit_waiting
                .into_iter()
                .map(|w| (w.player_id, w))
                .collect();
            for a in recruit_applicants {
                world
                    .recruit_applicants
                    .entry(a.clan_id)
                    .or_default()
                    .insert(a.player_id, a);
            }
            crate::game_loop::clans::rearm_clan_wars_at_boot(world);
            // Re-arm pending dissolutions (Java `ClanTable`'s constructor:
            // past-due stamps fire immediately).
            let pending: Vec<(i32, i64)> = world
                .clans
                .values()
                .filter(|c| c.dissolving_expiry_time > 0)
                .map(|c| (c.id, c.dissolving_expiry_time))
                .collect();
            for (clan_id, due) in pending {
                crate::game_loop::clans::schedule_clan_dissolve(world, clan_id, due);
            }
            // `Siege.loadSiegeClan`'s owner line, which `startAutoTask` ran at
            // `SiegesLoaded` before the clans (and so the owners) were known.
            let castle_ids: Vec<i32> = world.castles.iter().map(|c| c.id).collect();
            for castle_id in castle_ids {
                crate::game_loop::siege::load_siege_clan(world, castle_id);
            }
            arm_residence_payments_at_boot(world);
        }
        _ => unreachable!("`handle_db_event` routed another event to `on_clan_data_loaded`"),
    }
}

/// Boot loads of castles, sieges, the manor, residence functions, hired
/// guards and forts.
fn on_residence_data_loaded(world: &mut World, event: DbEvent) {
    match event {
        DbEvent::CastlesLoaded { castles, functions } => {
            info!("GameLoop: loaded {} castles.", castles.len());
            world.castles = castles;
            // The renewals are armed at `ClansLoaded` (they pay from the
            // owning clan's warehouse).
            crate::game_loop::siege::treasury::store_castle_functions(world, functions);
            // Java's `Castle` constructor: `spawnSideNpcs()`.
            for castle_id in world.castles.iter().map(|c| c.id).collect::<Vec<_>>() {
                crate::game_loop::siege::side::spawn_side_npcs(world, castle_id);
            }
        }
        DbEvent::SiegesLoaded { rows } => {
            // One Siege per castle (Java creates a Siege for every castle),
            // then attach the registered clans from `siege_clans`.
            use data::model::siege::{Siege, SiegeClanType};
            let mut sieges: rustc_hash::FxHashMap<i32, Siege> = world
                .castles
                .iter()
                .map(|c| (c.id, Siege::new(c.id)))
                .collect();
            for row in &rows {
                if let (Some(siege), Some(kind)) = (
                    sieges.get_mut(&row.castle_id),
                    SiegeClanType::from_db(row.kind),
                ) {
                    siege.add_clan(row.clan_id, kind);
                }
            }
            info!(
                "GameLoop: loaded sieges for {} castles ({} registered clans).",
                sieges.len(),
                rows.len()
            );
            // The fortresses keep theirs beside the castles'.
            world.sieges.extend(sieges);
            // The per-castle Siege records now exist — arm the weekly
            // auto-start schedule (`SiegeSchedule.xml`).
            crate::game_loop::siege::schedule_all_at_boot(world);
        }
        DbEvent::ManorLoaded {
            production,
            procure,
        } => {
            // Group the rows by castle + period, dropping ids not in the
            // seed catalogue (Java's "Don't load unknown seeds/crops").
            use data::model::manor::{CropProcure, ManorState, SeedProduction};
            let mut manor = ManorState::default();
            let mut prod: rustc_hash::FxHashMap<(i32, bool), Vec<SeedProduction>> =
                rustc_hash::FxHashMap::default();
            let mut crops: rustc_hash::FxHashMap<(i32, bool), Vec<CropProcure>> =
                rustc_hash::FxHashMap::default();
            let mut skipped = 0;
            let (seed_rows, crop_rows) = (production.len(), procure.len());
            for r in production {
                if world.data.manor.seed_by_id(r.line.seed_id).is_none() {
                    skipped += 1;
                    continue;
                }
                let period = prod.entry((r.castle_id, r.next_period)).or_default();
                period.push(r.line);
            }
            for r in procure {
                if world.data.manor.seed_by_crop(r.line.crop_id).is_none() {
                    skipped += 1;
                    continue;
                }
                let period = crops.entry((r.castle_id, r.next_period)).or_default();
                period.push(r.line);
            }
            for ((castle_id, next), list) in prod {
                manor.set_seed_production(castle_id, next, list);
            }
            for ((castle_id, next), list) in crops {
                manor.set_crop_procure(castle_id, next, list);
            }
            info!(
                "GameLoop: loaded manor state ({seed_rows} production, {crop_rows} procure rows, {skipped} unknown skipped)."
            );
            world.manor = manor;
            // Set the initial period mode from the wall clock and arm the
            // first daily mode change (Java `CastleManorManager` init).
            crate::game_loop::manor::schedule_manor_at_boot(world);
        }
        DbEvent::ResidenceFunctionsLoaded { rows } => {
            use data::model::clan_hall::ActiveFunction;
            for row in &rows {
                world
                    .clan_hall_functions
                    .entry(row.residence_id)
                    .or_default()
                    .insert(
                        row.func_id,
                        ActiveFunction {
                            level: row.level,
                            expiration: row.expiration,
                        },
                    );
            }
            info!("GameLoop: loaded {} clan-hall functions.", rows.len());
            // Each function's expiry (Java `ResidenceFunction.init`) is armed
            // at `ClansLoaded`: a renewal pays from the owner's clan warehouse.
        }
        // The hired half of the siege-guard table. `Mercenary` carries the
        // ticket item id too, which the row does not: it is recovered from the
        // npc id through `CastleSiegeGuards`, the same lookup Java's
        // `getSiegeGuardByNpc` does at load.
        DbEvent::MercenariesLoaded { guards } => {
            let mut total = 0usize;
            for (castle_id, spawn) in guards {
                let item_id = world
                    .data
                    .castle_siege_guards
                    .by_npc(castle_id, spawn.npc_id)
                    .map_or(0, |h| h.item_id);
                world.mercenaries.entry(castle_id).or_default().push(
                    data::model::siege::Mercenary {
                        item_id,
                        npc_id: spawn.npc_id,
                        x: spawn.x,
                        y: spawn.y,
                        z: spawn.z,
                        heading: spawn.heading,
                        ticket_oid: 0,
                    },
                );
                total += 1;
            }
            info!("GameLoop: loaded {total} hired siege guard tickets.");
        }
        DbEvent::SiegeGuardsLoaded { guards } => {
            let mut by_castle: rustc_hash::FxHashMap<i32, Vec<data::model::siege::StationedGuard>> =
                rustc_hash::FxHashMap::default();
            for (castle_id, spawn) in guards {
                by_castle.entry(castle_id).or_default().push(spawn);
            }
            let total: usize = by_castle.values().map(std::vec::Vec::len).sum();
            info!(
                "GameLoop: loaded {total} siege guards for {} castles.",
                by_castle.len()
            );
            world.siege_guards = by_castle;
        }
        DbEvent::FortsLoaded { forts, clans } => {
            info!("GameLoop: loaded {} fortresses.", forts.len());
            crate::game_loop::fort::load(world, forts, &clans);
            crate::game_loop::upkeep::daily_tasks::catch_up_at_boot(world);
        }
        _ => unreachable!("`handle_db_event` routed another event to `on_residence_data_loaded`"),
    }
}

/// The Olympiad state, heroes and hero fight records.
///
/// With `OlympiadEnabled` off none of it is taken: Java's `Olympiad` and `Hero`
/// constructors load nothing then, and no season clock runs.
fn on_olympiad_data_loaded(world: &mut World, event: DbEvent) {
    if !world.cfg.olympiad.enabled {
        return;
    }
    match event {
        DbEvent::OlympiadLoaded {
            current_cycle,
            period,
            olympiad_end,
            validation_end,
            next_weekly_change,
            nobles,
            eom,
        } => {
            crate::game_loop::olympiad::apply_loaded(
                world,
                current_cycle,
                period,
                olympiad_end,
                validation_end,
                next_weekly_change,
                nobles,
                eom,
            );
            // `Olympiad.init` + `scheduleWeeklyChange`: arm the window and
            // weekly-refresh schedules now the persisted state is in place.
            crate::game_loop::olympiad::schedule_at_boot(world);
        }
        DbEvent::HeroesLoaded {
            heroes,
            counts,
            diary,
            fights,
        } => {
            crate::game_loop::olympiad::apply_heroes_loaded(world, &heroes, counts, diary, fights);
        }
        DbEvent::HeroFightsLoaded { fights } => {
            crate::game_loop::olympiad::apply_hero_fights(world, fights);
        }
        _ => unreachable!("`handle_db_event` routed another event to `on_olympiad_data_loaded`"),
    }
}

/// The residence payment timers the boot holds back until the clans are in:
/// castle function renewals, clan hall lease checks and clan hall function
/// expiries all pay from the owning clan's warehouse. Java loads `ClanTable`
/// before `ClanHallData` and `CastleManager`, so a payment already due at
/// boot finds the clan; armed earlier, one could fire on the port's game
/// loop before the clans' stream event and count as unpaid.
fn arm_residence_payments_at_boot(world: &mut World) {
    crate::game_loop::siege::treasury::arm_castle_function_renewals(world);
    let mut owned: Vec<i32> = world
        .clan_halls
        .values()
        .filter(|h| h.owner_id != 0)
        .map(|h| h.id)
        .collect();
    owned.sort_unstable();
    for hall_id in owned {
        crate::game_loop::clans::hall_auction::arm_lease_check(world, hall_id);
    }
    let mut funcs: Vec<(i32, i32)> = world
        .clan_hall_functions
        .iter()
        .flat_map(|(&hall, fs)| fs.keys().map(move |&f| (hall, f)))
        .collect();
    funcs.sort_unstable();
    for (hall_id, func_id) in funcs {
        crate::game_loop::clans::hall_function::arm_function_expiry(world, hall_id, func_id);
    }
}
