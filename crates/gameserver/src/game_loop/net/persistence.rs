use crate::game_loop::clans::clan_of_or_zero;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use tracing::info;
pub(crate) fn store_and_remove_player(world: &mut World, player_object_id: i32) {
    crate::game_loop::fort::flags::drop_flag(world, player_object_id);
    // Events, vehicles, Olympiad and instances may move the leaver: all of that
    // must run before the position is saved.
    crate::game_loop::events::on_logout(world, player_object_id);
    crate::game_loop::space::airships::on_logout(world, player_object_id);
    crate::game_loop::space::shuttles::on_logout(world, player_object_id);
    crate::game_loop::space::sayune::on_logout(world, player_object_id);
    crate::game_loop::olympiad::matches::on_leave_world(world, player_object_id);
    crate::game_loop::space::instances::on_player_logout(world, player_object_id);
    crate::game_loop::space::zones::on_player_logout_inside(world, player_object_id);
    crate::game_loop::space::zones::leave_script_zones(world, player_object_id);
    crate::game_loop::quests::timers::drop_player_timer_holders(world, player_object_id);
    crate::game_loop::party::on_player_leave_world(world, player_object_id);
    crate::game_loop::party::rooms::on_player_leave_world(world, player_object_id);
    // The trade is cancelled even after acceptance has cleared the requester,
    // or an open trade would outlive the logout.
    crate::game_loop::character::requests::clear_active_request(world, player_object_id);
    crate::game_loop::commerce::trade::cancel_active_trade(world, player_object_id);
    crate::game_loop::social::chat::item_link::on_player_leave_world(world, player_object_id);
    crate::game_loop::servitor::on_owner_leave_world(world, player_object_id);
    crate::game_loop::admin::mounts::store_pet_food(world, player_object_id);
    crate::game_loop::skills::cubic::on_owner_leave_world(world, player_object_id);
    {
        let clan_id = clan_of_or_zero(world, player_object_id);
        crate::game_loop::clans::on_leave_world(world, player_object_id, clan_id);
    }
    crate::game_loop::clans::recruit::on_logout(world, player_object_id);
    crate::game_loop::social::mentoring::on_logout(world, player_object_id);
    crate::game_loop::space::visibility::on_leave_world(world, player_object_id);
    crate::game_loop::social::friends::on_leave_world(world, player_object_id);
    crate::game_loop::automation::potions::remove(world, player_object_id);
    // Must run before the save below gathers the player variables.
    crate::game_loop::automation::play::on_logout(world, player_object_id);
    crate::game_loop::automation::play::remove(world, player_object_id);
    crate::game_loop::commerce::sell_buffs::clear(world, player_object_id);
    world.player_autosave_due.remove(&player_object_id);
    world.teleport_watchdog_due.remove(&player_object_id);
    world.siege_fame_armed.remove(&player_object_id);
    // Must run before the despawn: it reads the inventory.
    crate::game_loop::items::item_mana::on_player_leave_world(world, player_object_id);
    crate::game_loop::items::life_time::on_player_leave_world(world, player_object_id);
    crate::game_loop::moderation::captcha::on_player_leave_world(world, player_object_id);
    // Gather before the despawn: components drop with the entity.
    if let Some(mut save) = build_save_data(world, player_object_id) {
        save.base.online = 0;
        // Unindex only on the branch that despawns, so a player left in the
        // world keeps receiving broadcasts.
        world.unindex_player(player_object_id);
        world.objects.despawn(&player_object_id);
        store_with_linked(world, save);
    }
}

fn store_with_linked(world: &mut World, save: db::PlayerSaveData) {
    let mut saves = linked_saves(world, save.base.object_id);
    saves.push(save);
    send_saves(world, saves);
}

fn linked_saves(world: &mut World, object_id: i32) -> Vec<db::PlayerSaveData> {
    let mut saves = Vec::new();
    for member in world.unsaved_moves.take(object_id) {
        if member == object_id || !world.objects.has_component::<data::model::Player>(&member) {
            continue;
        }
        crate::game_loop::servitor::sync_pet_row(world, member);
        saves.extend(build_save_data(world, member));
    }
    saves
}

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

/// Call before the ground item `object_id` is stored somewhere: it saves the
/// players tied to it.
pub(crate) fn store_linked_players(world: &mut World, object_id: i32) {
    let saves = linked_saves(world, object_id);
    send_saves(world, saves);
}

pub(crate) fn build_save_data(world: &World, object_id: i32) -> Option<db::PlayerSaveData> {
    use data::model::components::player::{Macros, Observing, OlympiadObserver, Shortcuts};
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
    if crate::game_loop::commerce::offline_trade::is_offline_trader(world, object_id) {
        base.online_time = p.online_time;
        base.online = 2;
    }
    // Observers, training camp and Olympiad fighters are saved where they came
    // from, not where they stand.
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

    // Every item container must be included: the save deletes any `items` row
    // that is not present.
    let mut items = world
        .objects
        .get_component::<Inventory>(&object_id)
        .map_or_default(Inventory::to_rows);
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
    // Pet-held items are saved as the owner's, in the same set.
    if let Some(pi) = world
        .objects
        .get_component::<data::model::inventory::PetInventory>(&object_id)
    {
        items.extend(pi.to_rows());
    }
    let skill_enchants = world
        .comp_opt::<data::model::components::skills::SkillEnchants>(object_id)
        .map_or_default(|e| e.0.clone());
    let transform_granted = world
        .objects
        .get_component::<data::model::components::skills::TransformGrantedSkills>(&object_id);
    let admin_session = world
        .objects
        .get_component::<data::model::components::skills::AdminSessionSkills>(&object_id);
    let skills = world
        .objects
        .get_component::<SkillBook>(&object_id)
        .map_or_default(|s| {
            s.0.iter()
                // Transform-only skills are session-only and must not be saved
                // as learned.
                .filter(|(id, _)| {
                    !world.data.transforms.is_transform_skill(**id)
                        && !world.data.armor_sets.is_armor_set_skill(**id)
                })
                // Skills granted at login (GM kit, hero, noble, certification,
                // mentoring) must not be saved, or they outlive the status that
                // gave them.
                .filter(|(id, _)| !world.data.skill_trees.is_gm_skill(**id))
                .filter(|(id, _)| !world.data.skill_trees.is_hero_or_noble_skill(**id))
                .filter(|(id, _)| !world.data.skill_trees.is_certification_skill(**id))
                .filter(|(id, _)| !crate::game_loop::social::mentoring::is_mentoring_skill(**id))
                // A skill replaced or raised for the session is saved at its
                // own level; one the session brought in is not saved.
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
        });
    let shortcuts = world
        .objects
        .get_component::<Shortcuts>(&object_id)
        .map_or_default(|s| s.0.values().copied().collect());
    let macros = world
        .objects
        .get_component::<Macros>(&object_id)
        .map_or_default(|m| m.entries.clone());
    let quests = world
        .objects
        .get_component::<Quests>(&object_id)
        .map_or_default(|q| q.0.clone());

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
        .map_or_default(henna_rows);

    let recipe_book = world
        .objects
        .get_component::<data::model::components::commerce::RecipeBook>(&object_id)
        .map_or_default(|rb| {
            rb.dwarven
                .iter()
                .map(|&id| (id, true))
                .chain(rb.common.iter().map(|&id| (id, false)))
                .collect()
        });

    let summons = world
        .objects
        .get_component::<data::model::components::summons::PlayerSummons>(&object_id)
        .map_or_default(|s| s.0.clone());

    let summon_effects = world
        .objects
        .get_component::<data::model::components::summons::StoredSummonEffects>(&object_id)
        .map_or_default(|e| e.0.clone());

    // `PlayerPets` must already hold the live pet's state: callers run
    // `servitor::sync_pet_row` first.
    let pets = world
        .objects
        .get_component::<data::model::components::summons::PlayerPets>(&object_id)
        .map_or_default(|p| p.0.values().cloned().collect());

    let variables = world
        .objects
        .get_component::<data::model::components::player::PlayerVariables>(&object_id)
        .map_or_default(|v| {
            v.0.iter()
                .map(|(k, val)| (k.clone(), val.clone()))
                .collect()
        });

    let (mut skills_by_index, mut hennas_by_index, mut shortcuts_by_index, class_index, subclasses) =
        world
            .objects
            .get_component::<data::model::Player>(&object_id)
            .map_or_default(|p| {
                (
                    p.skills_by_index.clone(),
                    p.hennas_by_index.clone(),
                    p.shortcuts_by_index.clone(),
                    p.class_index,
                    p.live_subclasses(),
                )
            });
    for book in skills_by_index.values_mut() {
        book.retain(|&(id, _, _)| {
            !world.data.transforms.is_transform_skill(id)
                && !world.data.armor_sets.is_armor_set_skill(id)
                && !world.data.skill_trees.is_certification_skill(id)
        });
    }
    // The banked maps are a login-time snapshot: for the active class the live
    // component wins, or removed skills, hennas and shortcuts come back.
    // Without the component the banked list must survive.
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
                systime_ms: now_ms + remaining_ticks.to_i64() * 100,
            })
        })
        .collect()
}

pub(super) fn henna_rows(henna: &data::model::components::skills::HennaSlots) -> Vec<(i32, i32)> {
    henna
        .0
        .iter()
        .enumerate()
        .filter_map(|(i, dye)| dye.map(|id| (i.to_i32() + 1, id)))
        .collect()
}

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
                systime_ms: now_ms + remaining_ticks.to_i64() * 100,
            })
        })
        .collect()
}

/// Saves the remaining seconds, not an end time: a buff's countdown is frozen
/// while offline, unlike a cooldown. -1 means no expiry.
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
        // A cancelled buff is stored too, with the time it stays off, or a
        // relog would lift the cancel.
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
            let remaining_time_secs = buff_secs_left(b.expires_at_tick, now_tick);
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

/// `u64::MAX` is the no-expiry sentinel.
pub(crate) fn buff_secs_left(expires_at_tick: u64, now_tick: u64) -> i32 {
    if expires_at_tick == u64::MAX {
        -1
    } else {
        (expires_at_tick.saturating_sub(now_tick) / 10).to_i32()
    }
}

/// The DB thread runs commands in order, so for a move to or from a container
/// written at once, send the side that loses the item first: a crash may then
/// lose it, never double it.
pub(crate) fn store_player_now(world: &mut World, player_object_id: i32) {
    crate::game_loop::servitor::sync_pet_row(world, player_object_id);
    if let Some(save) = build_save_data(world, player_object_id) {
        store_with_linked(world, save);
    }
}

/// Saves under the class index about to be left; buff rows only with
/// `SubclassStoreSkillCooltime`. Returns the `(buff rows, reuse rows)` written,
/// for the switch to bank in memory.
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
                crate::game_loop::servitor::sync_pet_row(world, oid);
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

pub(crate) fn autosave_tick(world: &mut World) {
    let interval = world.cfg.character.character_data_store_interval_ticks;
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
