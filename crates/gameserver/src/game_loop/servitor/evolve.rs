use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{send_sm_bare_to_player, send_sm_to_player, send_to_client};
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::inventory::Inventory;
use network::server_packets::{self, sm_ids};
use tracing::warn;

const SUMMON_ANIMATION_SKILL: i32 = 2046;

/// (button, ticket item, collar item)
const EXCHANGE: [(i32, i32, i32); 3] = [(1, 7585, 6650), (2, 7583, 6648), (3, 7584, 6649)];

const EVOLVE: [(i32, i32, i32, i32); 5] = [
    (1, 2375, 9882, 55),  // Wolf → Great Wolf
    (2, 9882, 10426, 70), // Great Wolf → Fenrir
    (3, 6648, 10311, 55), // Baby Buffalo → Improved
    (4, 6650, 10313, 55), // Baby Kookaburra → Improved
    (5, 6649, 10312, 55), // Baby Cougar → Improved
];

/// (button, collar taken, collar given, min level)
const RESTORE: [(i32, i32, i32, i32); 5] = [
    (1, 10307, 9882, 55),  // Great Snow Wolf → Great Wolf
    (2, 10611, 10426, 70), // Snow Fenrir → Fenrir
    (3, 10308, 4422, 55),  // Red Wind Strider → Wind Strider
    (4, 10309, 4423, 55),  // Red Star Strider → Star Strider
    (5, 10310, 4424, 55),  // Red Twilight Strider → Twilight Strider
];

/// Both placeholders must be filled, or every button on the returned page is
/// dead.
fn refuse(world: &mut World, client_id: u32, npc_object_id: i32, file: &str) {
    let npc_name = crate::game_loop::npc::npc_template(world, npc_object_id)
        .map_or_default(|t| t.name.clone());
    let html = crate::game_loop::helpers::read_htm_for_client(
        world,
        client_id,
        format!("{}data/html/{file}", world.data.root),
    )
    .map_or_default(|c| {
        c.replace("%objectId%", &npc_object_id.to_string())
            .replace("%npcname%", &npc_name)
    });
    send_to_client(
        world,
        client_id,
        server_packets::npc_html_message(npc_object_id, &html),
    );
}

fn button_of(command: &str) -> Option<i32> {
    command
        .split_whitespace()
        .nth(1)
        .and_then(|t| t.parse::<i32>().ok())
}

fn manager_button(world: &World, npc_object_id: i32, command: &str) -> Option<i32> {
    if crate::game_loop::npc::npc_template(world, npc_object_id)
        .is_none_or(|t| t.type_name != "PetManager")
    {
        return None;
    }
    let button = button_of(command);
    if button.is_none() {
        warn!("PetManager: bad command [{command}].");
    }
    button
}

pub(crate) fn handle_exchange(
    world: &mut World,
    client_id: u32,
    player_oid: i32,
    npc_object_id: i32,
    command: &str,
) {
    let Some(button) = manager_button(world, npc_object_id, command) else {
        return;
    };
    let Some(&(_, ticket, collar)) = EXCHANGE.iter().find(|(b, ..)| *b == button) else {
        return;
    };
    if !inventory::destroy_item_by_item_id(world, player_oid, ticket, 1) {
        refuse(
            world,
            client_id,
            npc_object_id,
            "petmanager/exchange_no.htm",
        );
        return;
    }
    let src = data::model::inventory::ItemInstance::detached(0, collar, 1, 0);
    let sm = server_packets::system_message_with(
        sm_ids::YOU_HAVE_OBTAINED_S1,
        &[server_packets::SmParam::ItemName(collar)],
    );
    inventory::give_item_carrying(world, client_id, player_oid, collar, 1, &src, sm);
    let npc_id = crate::game_loop::npc::npc_template(world, npc_object_id).map_or(0, |t| t.id);
    refuse(
        world,
        client_id,
        npc_object_id,
        &format!("petmanager/{npc_id}.htm"),
    );
}

pub(crate) fn handle_evolve_or_restore(
    world: &mut World,
    client_id: u32,
    player_oid: i32,
    npc_object_id: i32,
    command: &str,
) {
    let table = if command.starts_with("restore") {
        (
            &RESTORE[..],
            do_restore as Swap,
            "petmanager/restore_no.htm",
        )
    } else {
        (&EVOLVE[..], do_evolve as Swap, "petmanager/evolve_no.htm")
    };
    run_table(
        world,
        client_id,
        (player_oid, npc_object_id),
        command,
        table,
    );
}

type Swap = fn(&mut World, i32, i32, i32, i32, i32) -> bool;

fn run_table(
    world: &mut World,
    client_id: u32,
    (player_oid, npc_object_id): (i32, i32),
    command: &str,
    (table, swap, refusal): (&[(i32, i32, i32, i32)], Swap, &str),
) {
    let Some(button) = manager_button(world, npc_object_id, command) else {
        return;
    };
    let Some(&(_, take, give, min_level)) = table.iter().find(|(b, ..)| *b == button) else {
        return;
    };
    if !swap(world, player_oid, npc_object_id, take, give, min_level) {
        refuse(world, client_id, npc_object_id, refusal);
    }
}

fn add_collar(world: &mut World, player_oid: i32, collar_item_id: i32) -> Option<i32> {
    inventory::add_inventory_item(world, player_oid, collar_item_id, 1)?
        .first()
        .copied()
}

fn exp_at_level(world: &World, collar_item_id: i32, level: i32) -> i64 {
    world
        .data
        .pet_data
        .by_item_id(collar_item_id)
        .map_or(0, |t| t.exp_for_level(level))
}

fn do_evolve(
    world: &mut World,
    player_oid: i32,
    npc_object_id: i32,
    take: i32,
    give: i32,
    min_level: i32,
) -> bool {
    let Some(pet_oid) = crate::game_loop::servitor::pet_of(world, player_oid) else {
        return false;
    };
    if world
        .objects
        .get_component::<data::model::components::stats::Vitals>(&pet_oid)
        .is_some_and(|v| v.dead)
    {
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            player_oid,
            &format!("Player {player_oid} tried to use death pet exploit!"),
        );
        return false;
    }

    let (old_npc_id, old_level, old_exp, collar_object_id) = {
        let Some(pet) = world
            .objects
            .get_component::<data::model::components::summons::PetOf>(&pet_oid)
        else {
            return false;
        };
        let Some(npc) = world
            .objects
            .get_component::<data::model::npc::Npc>(&pet_oid)
        else {
            return false;
        };
        (npc.npc_id, pet.level, pet.exp, pet.collar_object_id)
    };
    let Some(from) = world.data.pet_data.by_item_id(take) else {
        return false;
    };
    if old_level < min_level || old_npc_id != from.npc_id {
        return false;
    }
    if world.data.pet_data.by_item_id(give).is_none() {
        return false;
    }
    let old_name = world
        .objects
        .get_component::<data::model::components::summons::PlayerPets>(&player_oid)
        .and_then(|p| p.0.get(&collar_object_id).and_then(|r| r.name.clone()));
    let old_pos = maybe_position(world, pet_oid);

    // The old collar and its saved row both go, or the evolved pet would
    // inherit the old pet's stored state.
    crate::game_loop::servitor::unsummon(world, pet_oid);
    destroy_collar(world, player_oid, collar_object_id);

    let Some(new_collar) = add_collar(world, player_oid, give) else {
        return false;
    };
    // Floor the carried exp at the new species' exp for `min_level`: the curves
    // differ, and the pet must not drop below that level.
    let floor = exp_at_level(world, give, min_level);
    summon_evolved(
        world,
        player_oid,
        npc_object_id,
        new_collar,
        old_exp.max(floor),
        old_name,
        old_pos,
    )
}

fn do_restore(
    world: &mut World,
    player_oid: i32,
    npc_object_id: i32,
    take: i32,
    give: i32,
    min_level: i32,
) -> bool {
    let Some((collar_object_id, enchant)) = world
        .objects
        .get_component::<Inventory>(&player_oid)
        .and_then(|inv| {
            inv.first_of_item(take)
                .map(|i| (i.object_id, i.enchant_level))
        })
    else {
        return false;
    };
    if world.data.pet_data.by_item_id(take).is_none()
        || world.data.pet_data.by_item_id(give).is_none()
    {
        return false;
    }
    // The collar's enchant level is the pet's level.
    let level = enchant.max(min_level);

    destroy_collar(world, player_oid, collar_object_id);
    send_sm_to_player(
        world,
        player_oid,
        sm_ids::S1_DISAPPEARED,
        &[server_packets::SmParam::ItemName(take)],
    );
    let Some(new_collar) = add_collar(world, player_oid, give) else {
        return false;
    };
    let exp = exp_at_level(world, give, level);
    summon_evolved(
        world,
        player_oid,
        npc_object_id,
        new_collar,
        exp,
        None,
        None,
    )
}

fn destroy_collar(world: &mut World, player_oid: i32, collar_object_id: i32) {
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player_oid) {
        inv.remove_by_object_id(collar_object_id, 1);
    }
    world
        .objects
        .get_component_mut::<data::model::components::summons::PlayerPets>(&player_oid)
        .map(|p| p.0.remove(&collar_object_id));
    let _ = world
        .db
        .send(db::DbCommand::DeletePetRow { collar_object_id });
    inventory::send_inventory_item_list(world, player_oid);
}

/// Seeds the saved row first, so the normal summon path brings the new pet up
/// at the carried experience.
fn summon_evolved(
    world: &mut World,
    player_oid: i32,
    npc_object_id: i32,
    collar_object_id: i32,
    exp: i64,
    name: Option<String>,
    at: Option<data::model::components::space::Position>,
) -> bool {
    let level = level_for_exp(world, player_oid, collar_object_id, exp);
    if let Some(pets) = world
        .objects
        .get_component_mut::<data::model::components::summons::PlayerPets>(&player_oid)
    {
        pets.0.insert(
            collar_object_id,
            data::model::rows::PetRow {
                collar_object_id,
                name,
                level,
                // `summon_pet` clamps these to the maxima, so this means full.
                cur_hp: f64::MAX,
                cur_mp: f64::MAX,
                exp,
                sp: 0,
                fed: i32::MAX,
                restore: true,
            },
        );
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.pending_pet_collar = Some(collar_object_id);
    }
    let Some(pet_oid) = crate::game_loop::servitor::summon_pet(world, player_oid) else {
        return false;
    };
    // The new pet appears where the old one stood; the region index must follow
    // the move.
    if let Some(pos) = at {
        if let Some(p) = world
            .objects
            .get_component_mut::<data::model::components::space::Position>(&pet_oid)
        {
            *p = pos;
        }
        crate::game_loop::space::visibility::update_npc_region(world, pet_oid);
    }
    crate::game_loop::servitor::sync_collar_enchant(world, player_oid, pet_oid);

    if let Some(npc_pos) = maybe_position(world, npc_object_id) {
        let anim = server_packets::magic_skill_use_raw(
            (npc_object_id, npc_pos.x, npc_pos.y, npc_pos.z),
            (npc_object_id, npc_pos.x, npc_pos.y, npc_pos.z),
            SUMMON_ANIMATION_SKILL,
            1,
            1000,
            600_000,
            None,
        );
        if let Some(cid) = crate::game_loop::helpers::client_for_player(world, player_oid) {
            send_to_client(world, cid, anim);
        }
    }
    send_sm_bare_to_player(world, player_oid, sm_ids::SUMMONING_YOUR_PET);
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(EVOLVE_FINALIZER_MS),
        crate::game_loop::scheduler::ScheduledTask::PetEvolveFinalizer { player_oid },
    );
    true
}

const EVOLVE_FINALIZER_MS: i32 = 900;

pub(crate) fn evolve_finalizer(world: &mut World, player_oid: i32) {
    if let Some(cid) = crate::game_loop::helpers::client_for_player(world, player_oid) {
        send_to_client(
            world,
            cid,
            server_packets::magic_skill_launched(
                player_oid,
                SUMMON_ANIMATION_SKILL,
                1,
                &[player_oid],
            ),
        );
    }
}

/// The seeded row needs the level that matches `exp`, or `summon_pet` floors
/// the exp back down to the row's level.
fn level_for_exp(world: &World, player_oid: i32, collar_object_id: i32, exp: i64) -> i32 {
    let Some(item_id) = inventory::item_id_of(world, player_oid, collar_object_id) else {
        return 1;
    };
    let Some(t) = world.data.pet_data.by_item_id(item_id) else {
        return 1;
    };
    // Not a `level_row(level + 1).is_some()` walk: `level_row` clamps up and
    // `exp_for_level` returns 0 for a missing level, so that never ends.
    t.levels
        .iter()
        .filter(|(_, row)| row.exp <= exp)
        .map(|(&lvl, _)| lvl)
        .max()
        .unwrap_or_else(|| t.min_level())
        .max(t.min_level())
}
