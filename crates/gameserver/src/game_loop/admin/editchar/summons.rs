use crate::game_loop::helpers::send_message;
use crate::game_loop::{helpers, npc};
use commons::number::ToNumber;
use data::model::components;

use data::model::Player;

use super::{carried_load, summon_intention_name};
use crate::game_loop::combat::target;
use crate::game_loop::world::World;

fn targeted_summon(world: &World, object_id: i32) -> Option<(i32, i32)> {
    let target = target::current(world, object_id)?;
    let owner = crate::game_loop::servitor::owner_of(world, target)?;
    Some((target, owner))
}

pub(in crate::game_loop::admin) fn admin_unsummon(
    world: &mut World,
    client_id: u32,
    object_id: i32,
) {
    let Some((summon, owner)) = targeted_summon(world, object_id) else {
        send_message(world, client_id, "Usable only with Pets/Summons");
        return;
    };
    if crate::game_loop::servitor::pet_of(world, owner) == Some(summon) {
        crate::game_loop::servitor::sync_pet_row(world, owner);
    }
    crate::game_loop::servitor::unsummon(world, summon);
}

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
    let (name, npc_level, race) =
        npc.and_then(|n| n.template(&world.data))
            .map_or((String::new(), 0, "null"), |t| {
                (
                    t.name.clone(),
                    t.level,
                    crate::game_loop::admin::npc_info::race_name(t),
                )
            });
    let pet = world
        .objects
        .get_component::<components::summons::PetOf>(&summon_oid)
        .copied();
    let (cur_hp, max_hp, cur_mana, max_mana) = world
        .objects
        .get_component::<components::stats::Vitals>(&summon_oid)
        .map_or((0, 0, 0, 0), |v| {
            (v.cur_hp.to_i32(), v.max_hp, v.cur_mp.to_i32(), v.max_mp)
        });
    let owner_name = helpers::player_name_or_empty(world, owner);
    let (level, exp) = pet.map_or((npc_level, 0), |p| (p.level, p.exp));
    // The owner's object id: `//show_pet_inv` finds the pet through it.
    let (class, inv, food, load) = if let Some(p) = pet {
        let load = carried_load(world, summon_oid);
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
            ("mp", format!("{cur_mana}/{max_mana}")),
            (
                "karma",
                world
                    .objects
                    .get_component::<Player>(&owner)
                    .map_or(0, |p| p.reputation)
                    .to_string(),
            ),
            ("race", race.to_string()),
            ("inv", inv),
            ("food", food),
            ("load", load),
        ],
    );
}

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
    crate::game_loop::servitor::set_pet_level(world, pet_oid, level, exp, max_fed);
    crate::game_loop::servitor::sync_collar_enchant(world, owner, pet_oid);
}

pub(in crate::game_loop::admin) fn admin_show_pet_inv(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) {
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
    let limit = world.cfg.npc.inventory_maximum_pet.to_i32();
    let Some(inv) = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&pet_oid)
    else {
        return;
    };
    let owner = crate::game_loop::servitor::owner_of(world, pet_oid).unwrap_or(0);
    let rows = crate::game_loop::items::conditions::pet_owner_rows(world, owner, inv.items());
    let pkt = network::enter_world::gm_view_item_list(1, &name, inv, &world.data, limit, &rows);
    helpers::send_to_client(world, client_id, pkt);
}
