//! Player persistence: the World → PlayerSaveData serialization, immediate
//! and shutdown saves, and the store-then-remove leave path.

use crate::game_loop::clans::clan_of_or_zero;
use crate::game_loop::world::World;
use tracing::info;
/// Take the player out of the world and persist them — Java
/// `Disconnection.storeMe().deleteMe()`. Shared by restart, logout, and
/// unexpected disconnects. Scheduled tasks holding the dead object id no-op.
pub(crate) fn store_and_remove_player(world: &mut World, player_object_id: i32) {
    crate::game_loop::fort::flags::drop_flag(world, player_object_id);
    // `Player.deleteMe` → `HandysBlockCheckerManager.onDisconnect`, first, so
    // the position saved below is Handy's. The other arenas likewise.
    crate::game_loop::events::on_logout(world, player_object_id);
    // `deleteMe` → `getVehicle().oustPlayer(this)`: an airship rider wakes up
    // at its oust point.
    crate::game_loop::space::airships::on_logout(world, player_object_id);
    crate::game_loop::space::shuttles::on_logout(world, player_object_id);
    // `SayuneRequest.onLogout`: a jumper mid-flight is set down on the path.
    crate::game_loop::space::sayune::on_logout(world, player_object_id);
    // `OlympiadManager.removeDisconnectedCompetitor` and the end of observer
    // mode, also before the position is saved.
    crate::game_loop::olympiad::matches::on_leave_world(world, player_object_id);
    // `Instance.onPlayerLogout`: with `RestorePlayerInstance` on, remember the
    // instance in a player variable so the next login puts them back in it;
    // with it off, Java moves them to the instance's exit location instead so
    // they do not wake up inside a world that no longer exists.
    crate::game_loop::space::instances::on_player_logout(world, player_object_id);
    // `Player.deleteMe`: the zones' `onPlayerLogoutInside` (a siege zone sends
    // a stranger to town), `removeFromZones`, then the timer-holder loop.
    crate::game_loop::space::zones::on_player_logout_inside(world, player_object_id);
    crate::game_loop::space::zones::leave_script_zones(world, player_object_id);
    crate::game_loop::quests::timers::drop_player_timer_holders(world, player_object_id);
    // deleteMe → leaveParty (DISCONNECTED semantics: leadership transfers)
    // + pending party/friend request cleanup on both sides.
    crate::game_loop::party::on_player_leave_world(world, player_object_id);
    crate::game_loop::party::rooms::on_player_leave_world(world, player_object_id);
    // deleteMe: "deals with sudden exit in the middle of transaction" — a
    // request waiting on the leaver is dropped and their trade cancelled.
    // Java cancels only while a requester is still set, which the trade's
    // own acceptance has cleared: an open trade outlived the logout. Here it
    // is cancelled either way.
    crate::game_loop::character::requests::clear_active_request(world, player_object_id);
    crate::game_loop::commerce::trade::cancel_active_trade(world, player_object_id);
    // The `Item._published` flags of this player's items die with the `Item`
    // instances, so their chat links stop resolving (Java: the objects leave
    // the world with them).
    crate::game_loop::social::chat::item_link::on_player_leave_world(world, player_object_id);
    // A servitor does not outlive its owner's session. Java stores it in
    // `CharSummonTable` for `RestoreServitorOnReconnect`; persistence is a
    // later slice, so for now it simply goes away with them — which is at
    // least better than leaking an ownerless NPC into the world.
    crate::game_loop::servitor::on_owner_leave_world(world, player_object_id);
    // `deleteMe` → `stopAllTimers` → `storePetFood`: a rider who logs out
    // mounted keeps the pet's drained food.
    crate::game_loop::admin::mounts::store_pet_food(world, player_object_id);
    // Cubics do not outlive their owner; nothing persists them.
    crate::game_loop::skills::cubic::on_owner_leave_world(world, player_object_id);
    // deleteMe → clan.broadcastToOnlineMembers(PledgeShowMemberListUpdate offline).
    {
        let clan_id = clan_of_or_zero(world, player_object_id);
        crate::game_loop::clans::on_leave_world(world, player_object_id, clan_id);
    }
    // The recruitment rows keep the last-seen name, level and class.
    crate::game_loop::clans::recruit::on_logout(world, player_object_id);
    // deleteMe → `OnPlayerMenteeStatus` / `OnPlayerMentorStatus` (offline).
    crate::game_loop::social::mentoring::on_logout(world, player_object_id);
    // deleteMe → World.removeVisibleObject: DeleteObject to everyone watching.
    crate::game_loop::space::visibility::on_leave_world(world, player_object_id);
    // deleteMe → notifyFriends(MODE_OFFLINE): after `decayMe`, the clan's
    // `PledgeShowMemberListUpdate` and the mentee/mentor status, as in Java.
    crate::game_loop::social::friends::on_leave_world(world, player_object_id);
    // `.apon` does not survive a logout — Java's task manager holds `Player`
    // references and drops anyone offline on its next sweep.
    crate::game_loop::automation::potions::remove(world, player_object_id);
    // `AutoPlay`'s `ON_PLAYER_LOGOUT`: the panel into `PlayerVariables`,
    // before the save below gathers them.
    crate::game_loop::automation::play::on_logout(world, player_object_id);
    crate::game_loop::automation::play::remove(world, player_object_id);
    // A buff shop dies with its seller — the flag also gates `canOpenPrivateStore`,
    // so a stale one would follow the character into their next session.
    crate::game_loop::commerce::sell_buffs::clear(world, player_object_id);
    // Stop tracking the player for the periodic autosave; the logout flush below
    // is the final save.
    world.player_autosave_due.remove(&player_object_id);
    // Java `Player.stopAllTasks()` cancels `_teleportWatchdog` on disconnection:
    // a teleport still in flight dies with the session rather than firing at a
    // despawned (or re-used) object id.
    world.teleport_watchdog_due.remove(&player_object_id);
    // `stopAllTasks` → `stopFameTask`: the siege fame chain ends with the
    // session; the next login's zone entry arms a new one at full delay.
    world.siege_fame_armed.remove(&player_object_id);
    // Shadow-item `_consumingMana` is a field on Java's `Item`, and the logout
    // throws every one of those away; ours is keyed by an object id the next
    // login reads straight back out of the `items` table, so it has to be
    // dropped by hand or the weapon's 60 s beat never re-arms again. Runs
    // before the despawn below — it reads the inventory.
    crate::game_loop::items::item_mana::on_player_leave_world(world, player_object_id);
    crate::game_loop::items::life_time::on_player_leave_world(world, player_object_id);
    crate::game_loop::moderation::captcha::on_player_leave_world(world, player_object_id);
    // Gather everything persistence needs before despawn — components drop
    // with the entity (PLAN_ECS_STAGE2 §7 risk 3).
    if let Some(mut save) = build_save_data(world, player_object_id) {
        // `deleteMe` → `setOnlineStatus(false, true)`.
        save.base.online = 0;
        // Index entry goes just before the despawn, while the `RegionCell` is
        // still there to locate it — and only on the branch that actually
        // despawns, so a player left in the world keeps receiving broadcasts.
        world.unindex_player(player_object_id);
        world.objects.despawn(&player_object_id);
        store_with_linked(world, save);
    }
}

/// Queue `save` together with everyone its player exchanged items with since
/// their last save ([`UnsavedMoves`](super::unsaved_moves::UnsavedMoves)).
fn store_with_linked(world: &mut World, save: db::PlayerSaveData) {
    let mut saves = linked_saves(world, save.base.object_id);
    saves.push(save);
    send_saves(world, saves);
}

/// Untie `object_id`'s group and gather the saves of the *other* players in it.
/// One who is no longer in the world has been saved on the way out, which
/// untied them.
fn linked_saves(world: &mut World, object_id: i32) -> Vec<db::PlayerSaveData> {
    let mut saves = Vec::new();
    for member in world.unsaved_moves.take(object_id) {
        // The group also holds the ids of dropped items.
        if member == object_id || !world.objects.has_component::<data::model::Player>(&member) {
            continue;
        }
        crate::game_loop::servitor::sync_pet_row(world, member);
        saves.extend(build_save_data(world, member));
    }
    saves
}

/// Queue `saves` as one transaction.
fn send_saves(world: &World, mut saves: Vec<db::PlayerSaveData>) {
    let command = match saves.len() {
        0 => return,
        1 => db::DbCommand::StorePlayer {
            save: Box::new(saves.swap_remove(0)),
        },
        _ => db::DbCommand::StorePlayers { saves },
    };
    let _ = world.db.send(command);
}

/// Save the players tied to `object_id`, an item on the ground, before the item
/// itself is stored somewhere.
pub(crate) fn store_linked_players(world: &mut World, object_id: i32) {
    let saves = linked_saves(world, object_id);
    send_saves(world, saves);
}

/// Gather a player's full persistable state into a [`db::PlayerSaveData`] for a
/// flush — the char row plus every in-memory child collection (inventory,
/// skills, shortcuts, macros, quests). `None` when the core components are
/// missing (not a live player); absent child collections default to empty. This
/// is the single gather point for all four flush triggers: the periodic
/// autosave, logout, class-transfer, and shutdown save-all. Because gameplay
/// only mutates these components (never the DB directly), one flush captures
/// everything the player did since the last one.
pub(crate) fn build_save_data(world: &World, object_id: i32) -> Option<db::PlayerSaveData> {
    use data::model::components::player::{Macros, Shortcuts};
    use data::model::components::skills::SkillBook;
    use data::model::components::social::Quests;
    use data::model::components::space::Position;
    use data::model::components::stats::{PlayerVitals, Vitals};
    use data::model::inventory::Inventory;

    let p = world
        .objects
        .get_component::<data::model::Player>(&object_id)?;
    let pos = world.objects.get_component::<Position>(&object_id)?;
    let vitals = world.objects.get_component::<Vitals>(&object_id)?;
    let pvitals = world.objects.get_component::<PlayerVitals>(&object_id)?;
    let mut base = db::PlayerSnapshot::of(p, pos, vitals, pvitals);
    // `_offlineShopStart > 0 ? _onlineTime : totalOnlineTime`, and a detached
    // client reads as 2 in `isOnlineInt()`.
    if crate::game_loop::commerce::offline_trade::is_offline_trader(world, object_id) {
        base.online_time = p.online_time;
        base.online = 2;
    }
    // Java saves `_lastLoc` while it is set: a character in the training
    // camp is saved where it entered from, and an observer (the Broadcasting
    // Tower's seats, an Olympiad spectator: `enterObserverMode` /
    // `enterOlympiadObserverMode` call `setLastLocation()`) where it sat down
    // to watch, not at the camera's spot; an Olympiad fighter where it was
    // before the arena.
    use data::model::components::player::{Observing, OlympiadObserver};
    let observing = world.objects.get_component::<Observing>(&object_id);
    let watching_olympiad = world.objects.get_component::<OlympiadObserver>(&object_id);
    let last_loc = crate::game_loop::character::training_camp::saved_position(world, object_id)
        .or(observing.map(|o| o.return_pos))
        .or(watching_olympiad.map(|o| o.return_pos))
        .or_else(|| crate::game_loop::olympiad::matches::saved_position(world, object_id));
    if let Some((x, y, z)) = last_loc {
        (base.x, base.y, base.z) = (x, y, z);
    }
    let bookmarks = p.bookmarks.values().cloned().collect();

    // The whole persisted item set = inventory + warehouse + freight (the save
    // deletes any `items` row not present, so every container must be included).
    let mut items = world
        .objects
        .get_component::<Inventory>(&object_id)
        .map(Inventory::to_rows)
        .unwrap_or_default();
    if let Some(wh) = world
        .objects
        .get_component::<data::model::inventory::Warehouse>(&object_id)
    {
        items.extend(wh.to_rows());
    }
    if let Some(fr) = world
        .objects
        .get_component::<data::model::inventory::Freight>(&object_id)
    {
        items.extend(fr.to_rows());
    }
    // Pet-held items persist against the player (Java `PetInventory.getOwnerId`
    // returns the *owner's* id), so they join the same reconciled set.
    if let Some(pi) = world
        .objects
        .get_component::<data::model::inventory::PetInventory>(&object_id)
    {
        items.extend(pi.to_rows());
    }
    let skill_enchants = world
        .objects
        .get_component::<data::model::components::skills::SkillEnchants>(&object_id)
        .map(|e| e.0.clone())
        .unwrap_or_default();
    let transform_granted = world
        .objects
        .get_component::<data::model::components::skills::TransformGrantedSkills>(&object_id);
    let admin_session = world
        .objects
        .get_component::<data::model::components::skills::AdminSessionSkills>(&object_id);
    let skills = world
        .objects
        .get_component::<SkillBook>(&object_id)
        .map(|s| {
            s.0.iter()
                // Transform-only skills (Dismount 839, Dissonance 5437, …)
                // sit in the live book while transformed but are session-only
                // (Java `_transformSkills`, never written by `storeSkills`) —
                // a flush mid-transform must not turn them into learned rows.
                // A learnable id the transform overrode is saved at its
                // pre-transform level below (`TransformGrantedSkills`).
                .filter(|(id, _)| {
                    !world.data.transforms.is_transform_skill(**id)
                        && !world.data.armor_sets.is_armor_set_skill(**id)
                })
                // The GM convenience kits are the same shape: granted at
                // enter-world with Java's `addSkill(skill, false)`, so they
                // must not survive as learned rows — otherwise turning
                // `GMGiveSpecialSkills` back off leaves every GM who ever
                // logged in still holding Super Haste.
                .filter(|(id, _)| !world.data.skill_trees.is_gm_skill(**id))
                // Hero and noble skills are the same shape again, and Java
                // says so in a comment at the grant site ("Don't persist hero
                // skills into database"). Both are re-derived on the way in —
                // hero from the `heroes` table at enter-world, nobless from the
                // `nobless` column in `from_char` — so a row here would
                // outlive the status that justified it.
                .filter(|(id, _)| !world.data.skill_trees.is_hero_or_noble_skill(**id))
                // Sub- and dual-class certification skills: `addSkill(skill,
                // false)`, granted again from their lists at login.
                .filter(|(id, _)| !world.data.skill_trees.is_certification_skill(**id))
                // The mentoring skills: MentorGuide's `addSkill(skill, false)`,
                // granted again at login while the bond lasts.
                .filter(|(id, _)| !crate::game_loop::social::mentoring::is_mentoring_skill(**id))
                // A `ReplaceSkillBySkill` replacement is session-only: Java
                // adds it with `store = false` and never deletes the
                // original's row, so the row stays the original's.
                //
                // An `AddSkillBySkill` raise is the same: the row keeps the
                // level from before it, and a skill it brought in has none.
                .filter_map(|(id, lvl)| {
                    let lvl = admin_session.map_or(Some(*lvl), |g| g.saved_level(*id, *lvl))?;
                    let lvl = transform_granted.map_or(Some(lvl), |g| g.stored_level(*id, lvl))?;
                    let lvl =
                        crate::game_loop::skills::added::saved_level(world, object_id, *id, lvl)?;
                    let id =
                        crate::game_loop::skills::replace::original_skill(world, object_id, *id);
                    Some((id, lvl, skill_enchants.get(&id).copied().unwrap_or(0)))
                })
                .collect()
        })
        .unwrap_or_default();
    let shortcuts = world
        .objects
        .get_component::<Shortcuts>(&object_id)
        .map(|s| s.0.values().cloned().collect())
        .unwrap_or_default();
    let macros = world
        .objects
        .get_component::<Macros>(&object_id)
        .map(|m| m.entries.clone())
        .unwrap_or_default();
    let quests = world
        .objects
        .get_component::<Quests>(&object_id)
        .map(|q| q.0.clone())
        .unwrap_or_default();

    let skill_reuses = reuses_to_save(
        world,
        world
            .objects
            .get_component::<data::model::components::skills::Reuses>(&object_id),
    );
    let skill_buffs = buffs_to_save(
        world,
        world
            .objects
            .get_component::<data::model::components::skills::Buffs>(&object_id),
        world
            .objects
            .get_component::<data::model::components::skills::SuppressedBuffs>(&object_id),
    );

    let hennas = world
        .objects
        .get_component::<data::model::components::skills::HennaSlots>(&object_id)
        .map(henna_rows)
        .unwrap_or_default();

    // Registered recipes as (list_id, is_dwarven) — the component already keeps
    // the two books split, so the flag is known without a RecipeData lookup.
    let recipe_book = world
        .objects
        .get_component::<data::model::components::commerce::RecipeBook>(&object_id)
        .map(|rb| {
            rb.dwarven
                .iter()
                .map(|&id| (id, true))
                .chain(rb.common.iter().map(|&id| (id, false)))
                .collect()
        })
        .unwrap_or_default();

    // A live servitor's row is captured the same way the pet's is: by the
    // caller, before the summon leaves the world.
    let summons = world
        .objects
        .get_component::<data::model::components::summons::PlayerSummons>(&object_id)
        .map(|s| s.0.clone())
        .unwrap_or_default();

    // What the summons were put away with (`Summon.storeEffect`, written at
    // each unsummon — the logout one included — into the component).
    let summon_effects = world
        .objects
        .get_component::<data::model::components::summons::StoredSummonEffects>(&object_id)
        .map(|e| e.0.clone())
        .unwrap_or_default();

    // `PlayerPets` is expected to already carry the live pet's state: callers
    // run `servitor::sync_pet_row` first (it needs `&mut World` for the store
    // sweep, which this read-only builder does not have).
    let pets = world
        .objects
        .get_component::<data::model::components::summons::PlayerPets>(&object_id)
        .map(|p| p.0.values().cloned().collect())
        .unwrap_or_default();

    // `PlayerVariables.storeMe` — the whole map, flushed with the character.
    let variables = world
        .objects
        .get_component::<data::model::components::player::PlayerVariables>(&object_id)
        .map(|v| {
            v.0.iter()
                .map(|(k, val)| (k.clone(), val.clone()))
                .collect()
        })
        .unwrap_or_default();

    let (mut skills_by_index, mut hennas_by_index, mut shortcuts_by_index, class_index, subclasses) =
        world
            .objects
            .get_component::<data::model::Player>(&object_id)
            .map(|p| {
                (
                    p.skills_by_index.clone(),
                    p.hennas_by_index.clone(),
                    p.shortcuts_by_index.clone(),
                    p.class_index,
                    p.live_subclasses(),
                )
            })
            .unwrap_or_default();
    // Same session-only filter as the active book above, for banked subclass
    // books (rows an older build leaked; a subclass switch is refused while
    // transformed, so no live transform skill is ever banked).
    for book in skills_by_index.values_mut() {
        book.retain(|&(id, _, _)| {
            !world.data.transforms.is_transform_skill(id)
                && !world.data.armor_sets.is_armor_set_skill(id)
                && !world.data.skill_trees.is_certification_skill(id)
        });
    }
    // The banked maps are a **login-time** snapshot, refreshed only when a
    // subclass swap banks the outgoing slot (`subclass::do_switch`) — so the
    // entry for the class currently being played is stale from the moment
    // anything changes. `store_player` sweeps the child tables and then inserts
    // *both* lists, so a stale entry silently re-adds whatever the live
    // component no longer has: the cursed-weapon passive after `//cw_remove`
    // (`3629` came back with its `MaxCp` pump on the next relog), a skill lost
    // to a delevel, a cleared henna slot, a deleted shortcut. The live
    // component is authoritative for the active index — drop the banked copy
    // whenever that component is actually present (absent, the banked list is
    // all we have and must survive).
    if world.objects.has_component::<SkillBook>(&object_id) {
        skills_by_index.remove(&class_index);
    }
    if world
        .objects
        .has_component::<data::model::components::skills::HennaSlots>(&object_id)
    {
        hennas_by_index.remove(&class_index);
    }
    if world.objects.has_component::<Shortcuts>(&object_id) {
        shortcuts_by_index.remove(&class_index);
    }

    Some(db::PlayerSaveData {
        // `Config.UPDATE_ITEMS_ON_CHAR_STORE` — Java's `autoSave` gate on
        // `getInventory()/getWarehouse()/getFreight().updateDatabase()`.
        store_items: world.cfg.general.update_items_on_char_store,
        base,
        pets,
        summons,
        summon_effects,
        items,
        skills,
        skills_by_index,
        hennas_by_index,
        shortcuts_by_index,
        class_index,
        subclasses,
        hennas,
        recipe_book,
        variables,
        shortcuts,
        macros,
        bookmarks,
        quests,
        skill_reuses,
        skill_buffs,
        item_reuses: item_reuses_to_save(
            world,
            world
                .objects
                .get_component::<data::model::components::skills::ItemReuses>(&object_id),
        ),
    })
}

/// Java `storeItemReuseDelay`: every stamp with time left, as an absolute end.
pub(super) fn item_reuses_to_save(
    world: &World,
    reuses: Option<&data::model::components::skills::ItemReuses>,
) -> Vec<data::model::rows::ItemReuseRow> {
    let Some(reuses) = reuses else {
        return Vec::new();
    };
    let now_ms = commons::util::now_millis();
    reuses
        .0
        .iter()
        .filter_map(|(&item_object_id, s)| {
            let remaining_ticks = s.until_tick.saturating_sub(world.tick);
            (remaining_ticks > 0).then_some(data::model::rows::ItemReuseRow {
                item_id: s.item_id,
                item_object_id,
                reuse_delay: s.total_ms,
                systime_ms: now_ms + remaining_ticks as i64 * 100,
            })
        })
        .collect()
}

/// Worn henna dyes → `character_hennas` rows as `(slot 1-3, dye_id)`.
pub(super) fn henna_rows(henna: &data::model::components::skills::HennaSlots) -> Vec<(i32, i32)> {
    henna
        .0
        .iter()
        .enumerate()
        .filter_map(|(i, dye)| dye.map(|id| (i as i32 + 1, id)))
        .collect()
}

/// Skill reuse cooldowns → `character_skills_save` rows (Java `storeEffect`,
/// reuse half), gated by `StoreSkillCooltime`. `until_tick` is server-uptime
/// relative, so persist an absolute wall-clock end time that survives a
/// relog/restart; only cooldowns with time still left are written. Empty (which
/// clears the DB rows on flush) when the config is off or there's no map.
pub(super) fn reuses_to_save(
    world: &World,
    reuses: Option<&data::model::components::skills::Reuses>,
) -> Vec<data::model::rows::SkillReuseRow> {
    let Some(reuses) = reuses.filter(|_| world.cfg.character.store_skill_cooltime) else {
        return Vec::new();
    };
    let now_tick = world.tick;
    let now_ms = commons::util::now_millis();
    reuses
        .0
        .iter()
        .filter_map(|(&reuse_key, sr)| {
            let remaining_ticks = sr.until_tick.saturating_sub(now_tick);
            (remaining_ticks > 0).then_some(data::model::rows::SkillReuseRow {
                reuse_key,
                skill_level: sr.skill_level,
                reuse_delay: sr.total_ms,
                systime_ms: now_ms + remaining_ticks as i64 * 100,
            })
        })
        .collect()
}

/// Active buffs → `character_skills_save` rows (Java `storeEffect`, buff half),
/// gated by `StoreSkillCooltime` like the reuse half.
///
/// Stores the **remaining seconds**, not an end instant: a buff's countdown is
/// frozen while the character is offline (Java's `restoreEffects` hands this
/// value straight to `applyEffects` as a custom `abnormalTime`), unlike a
/// cooldown, which keeps decaying. Java's skip list is reproduced here:
///
/// * dances/songs, unless `AltStoreDances` — not kept in retail;
/// * toggles, unless `AltStoreToggles` or the toggle is a necessary one
///   (`isToggle() && !isNecessaryToggle()`): the Feoh elemental stances and
///   the Holy/Dark Stances come back switched on. A buff with no expiry is
///   stored with `-1`, which `restoreEffects` hands to `applyEffects` and
///   which, not being positive, leaves the skill's own duration in place;
/// * `LIFE_FORCE_OTHERS` — Java refuses to persist heal-over-time herbs;
/// * `isMentoring` skills — the mentoring buffs, which login re-grants;
/// * Clan Advent, which login re-grants while the leader is online (J, fixed:
///   Java stores it before `ClanMaster`'s logout listener strips it, so a
///   member logging in with the leader away kept the aura);
/// * one row per skill id, first occurrence wins (Java dedupes on
///   `getReuseHashCode()`).
///
/// Passive stand-in entries (the grade-penalty pumps) are skipped too: they
/// carry no real buff, and enter-world re-derives them via
/// `refresh_expertise_penalty` — persisting them would double-apply the pump.
///
/// `isDeleteAbnormalOnLeave()` skills are skipped first, as Java does.
fn buffs_to_save(
    world: &World,
    buffs: Option<&data::model::components::skills::Buffs>,
    suppressed: Option<&data::model::components::skills::SuppressedBuffs>,
) -> Vec<data::model::rows::SkillBuffRow> {
    use data::model::skill::BuffSlot;
    let Some(buffs) = buffs.filter(|_| world.cfg.character.store_skill_cooltime) else {
        return Vec::new();
    };
    let now_tick = world.tick;
    let mut seen = rustc_hash::FxHashSet::default();
    buffs
        .0
        .iter()
        .map(|b| (b, 0))
        // A cancelled buff is still the player's: it is stored with the rest,
        // and with the time it stays off, or a relog would lift the cancel.
        .chain(
            suppressed
                .into_iter()
                .flat_map(|s| s.0.iter().map(|s| (&s.buff, s.secs_left(now_tick)))),
        )
        .filter(|(b, _)| !b.passive)
        .filter(|(b, _)| b.slot != BuffSlot::Dance || world.cfg.character.alt_store_dances)
        .filter(|(b, _)| b.abnormal_type != "LIFE_FORCE_OTHERS")
        .filter(|(b, _)| b.skill_id != crate::game_loop::clans::CLAN_ADVENT_SKILL_ID)
        .filter(|(b, _)| {
            let skill = world.data.skill_data.get(b.skill_id, b.skill_level);
            let skipped_toggle = !world.cfg.character.alt_store_toggles
                && skill.is_some_and(|s| {
                    s.operate_type == data::model::skill::target::OperateType::Toggle
                        && !s.necessary_toggle
                });
            !skipped_toggle && !skill.is_some_and(|s| s.is_mentoring || s.delete_abnormal_on_leave)
        })
        .filter_map(|(b, suppressed_secs)| {
            // `u64::MAX` is the no-expiry sentinel: there is no remaining time,
            // and Java's `getTime()` is negative for such a buff.
            let remaining_time_secs = if b.expires_at_tick == u64::MAX {
                -1
            } else {
                (b.expires_at_tick.saturating_sub(now_tick) / 10) as i32
            };
            if (remaining_time_secs == 0 && suppressed_secs == 0) || !seen.insert(b.skill_id) {
                return None;
            }
            Some(data::model::rows::SkillBuffRow {
                skill_id: b.skill_id,
                skill_level: b.skill_level,
                remaining_time_secs,
                suppressed_secs,
            })
        })
        .collect()
}

/// Flush a player who stays in the world — the periodic autosave and changes
/// that shouldn't wait for logout (class transfers).
///
/// Also the player's half of a move to or from a container that is written the
/// moment it changes (clan warehouse, mail, auction house, offline freight).
/// The DB thread runs commands in order, so the order they are sent in decides
/// what a crash between the two leaves behind: **the side that loses the item
/// is written first**. Into a container that is this save, out of one it is the
/// container. The item can then be lost, never doubled.
pub(crate) fn store_player_now(world: &mut World, player_object_id: i32) {
    // Fold the live pet's state into `PlayerPets` before the snapshot, or the
    // autosave persists the row as it was at summon time and discards
    // everything the pet did this session.
    crate::game_loop::servitor::sync_pet_row(world, player_object_id);
    if let Some(save) = build_save_data(world, player_object_id) {
        store_with_linked(world, save);
    }
}

/// `Player.setActiveClass`'s `store(SUBCLASS_STORE_SKILL_COOLTIME)`: flush the
/// character under the class index it is about to leave, so that index's
/// `character_skills_save` rows and dwarven recipe book are in the database
/// before the switch. The reuse rows are always written; the buff rows only
/// with `SubclassStoreSkillCooltime` (Java's `storeEffect(false)` deletes the
/// index's rows and writes the reuses alone).
///
/// Returns the `(buff rows, reuse rows)` it wrote, for the switch to bank in
/// memory: they are what Java's `restoreEffects` finds on the way back.
pub(crate) fn store_player_for_class_switch(
    world: &mut World,
    player_object_id: i32,
) -> (
    Vec<data::model::rows::SkillBuffRow>,
    Vec<data::model::rows::SkillReuseRow>,
) {
    crate::game_loop::servitor::sync_pet_row(world, player_object_id);
    let Some(mut save) = build_save_data(world, player_object_id) else {
        return (Vec::new(), Vec::new());
    };
    if !world.cfg.character.subclass_store_skill_cooltime {
        save.skill_buffs.clear();
    }
    let written = (save.skill_buffs.clone(), save.skill_reuses.clone());
    store_with_linked(world, save);
    written
}

/// Server-shutdown save-all (Java `Shutdown` → `GameServer` disconnect-all →
/// `Disconnection.storeMe()` for every online player). In the memory-first model
/// all character state (level/exp/position/vitals, items, skills, shortcuts,
/// macros, quests) lives only in memory between the periodic autosave flushes,
/// so this final full flush is what keeps a restart from reverting everyone to
/// their last autosave/logout. Runs once after the game loop stops; the DB
/// thread drains these before it's told to shut down (`main` sends
/// `DbCommand::Shutdown` only after this thread joins).
pub(crate) fn save_all_players(world: &mut World) {
    let mut ids = Vec::new();
    world
        .objects
        .for_each_mut::<&data::model::Player>(|p| ids.push(p.object_id));
    let count = ids.len();
    let mut saves = std::collections::BTreeMap::new();
    for oid in ids {
        // Guarded one by one: a character that cannot be saved must not cost
        // the others their save.
        crate::game_loop::panic_guard::contain(
            world,
            || format!("the shutdown save of player {oid}"),
            |world| {
                // As `store_player_now`, but nobody is online once the server
                // is down (Java's shutdown disconnects every character first).
                crate::game_loop::servitor::sync_pet_row(world, oid);
                // Shutdown logs every character out: the pet that is out comes
                // back.
                crate::game_loop::servitor::pet::mark_pet_for_restore(world, oid);
                if let Some(mut save) = build_save_data(world, oid) {
                    save.base.online = 0;
                    saves.insert(oid, save);
                }
            },
        );
    }
    while let Some((oid, save)) = saves.pop_first() {
        let mut together = vec![save];
        for member in world.unsaved_moves.take(oid) {
            together.extend(saves.remove(&member));
        }
        send_saves(world, together);
    }
    if count > 0 {
        info!("GameLoop: saved {count} online player(s) on shutdown.");
    }
}

/// Staggered periodic player flush — the port of `PlayerAutoSaveTaskManager.run`
/// and the timer half of the memory-first model. Flushes **at most one** due
/// player per sweep (Java's `break; // Prevent SQL flood`) and reschedules it
/// one `CharacterDataStoreInterval` out. Because gameplay only mutates in-memory
/// components, this — together with the logout and shutdown flushes — is the
/// sole writer of character state, so no packet flood can become a DB flood.
pub(crate) fn autosave_tick(world: &mut World) {
    let interval = world.cfg.character.character_data_store_interval_ticks;
    // The single due player this sweep (lowest object id = deterministic).
    let due = world
        .player_autosave_due
        .iter()
        .filter(|&(_, &due)| world.tick >= due)
        .map(|(&oid, _)| oid)
        .min();
    if let Some(oid) = due {
        world.player_autosave_due.insert(oid, world.tick + interval);
        store_player_now(world, oid);
    }
}
