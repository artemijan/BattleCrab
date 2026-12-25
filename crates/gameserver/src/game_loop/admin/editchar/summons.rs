//! Summon and pet commands: unsummon, summon info, set level and the pet
//! inventory view.

use crate::game_loop::helpers::send_message;
use crate::game_loop::{helpers, npc};
use data::model::components;

use data::model::Player;

use super::summon_intention_name;
use crate::game_loop::combat::target;
use crate::game_loop::world::World;

/// The targeted summon's (npc_oid, owner_oid), if the target is one.
fn targeted_summon(world: &World, object_id: i32) -> Option<(i32, i32)> {
    let target = target::current(world, object_id)?;
    let owner = crate::game_loop::servitor::owner_of(world, target)?;
    Some((target, owner))
}

/// `//unsummon` — dismiss the targeted pet/servitor (Java
/// `Summon.unSummon(owner)`).
pub(in crate::game_loop::admin) fn admin_unsummon(
    world: &mut World,
    client_id: u32,
    object_id: i32,
) {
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
pub(in crate::game_loop::admin) fn admin_summon_info(
    world: &mut World,
    client_id: u32,
    object_id: i32,
) {
    let Some((summon_oid, owner)) = targeted_summon(world, object_id) else {
        send_message(world, client_id, "Invalid target.");
        return;
    };
    let npc = world
        .objects
        .get_component::<data::model::npc::Npc>(&summon_oid);
    let (name, npc_level, race) = npc
        .and_then(|n| n.template(&world.data))
        .map(|t| {
            (
                t.name.clone(),
                t.level,
                crate::game_loop::admin::npc_info::race_name(t),
            )
        })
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
            .get_component::<data::model::inventory::Inventory>(&summon_oid)
            .map_or(0, |inv| {
                data::model::inventory::total_load(inv, &world.data)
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
    crate::game_loop::admin::menu::show_admin_html_replace(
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
pub(in crate::game_loop::admin) fn admin_summon_setlvl(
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
pub(in crate::game_loop::admin) fn admin_show_pet_inv(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) {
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
        .get_component::<data::model::inventory::Inventory>(&pet_oid)
    else {
        return;
    };
    // The pet's items belong to its owner (`PetInventory.getOwnerId`).
    let owner = crate::game_loop::servitor::owner_of(world, pet_oid).unwrap_or(0);
    let rows = crate::game_loop::items::conditions::pet_owner_rows(world, owner, inv.items());
    let pkt = network::enter_world::gm_view_item_list(1, &name, inv, &world.data, limit, &rows);
    helpers::send_to_client(world, client_id, pkt);
}

// ---------------------------------------------------------------------------
// Quest admin (`AdminShowQuests` / `AdminQuest`, category-4 sweep)
// ---------------------------------------------------------------------------
