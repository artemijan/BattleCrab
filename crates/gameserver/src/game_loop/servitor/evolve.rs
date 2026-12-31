//! Pet evolution / exchange / restore — the Pet Manager's three bypass verbs
//! (`model/actor/instance/PetManager.onBypassFeedback` + `util/Evolve`).
//!
//! Found by the 2026-07-31 milestone verification pass: the port already served
//! `petmanager/evolve.htm` and `exchange.htm` through the `Link` whitelist, so
//! the buttons rendered — and did nothing, because no handler claimed the
//! `evolve` / `exchange` / `restore` verbs. Serving a page is not the same as
//! implementing the verb behind it.
//!
//! - **`exchange <n>`** — hand in a Pet Exchange Ticket, get the matching pet
//!   collar. Three pairs, no level or pet requirement.
//! - **`evolve <n>`** — a *summoned, living* pet of the right species and level
//!   becomes its evolved form: the old collar is destroyed with its saved row,
//!   a new collar is added, and the new pet is summoned carrying the old one's
//!   experience and name.
//! - **`restore <n>`** — the reverse, and it works on an **item in the
//!   inventory** rather than a live pet: a seasonal/evolved collar is swapped
//!   back for its base form and the pet is summoned at the level the collar's
//!   enchant recorded.
//!
//! **Java's exp handling is the load-bearing part.** `doEvolve` carries the old
//! pet's exp across but floors it at the *new* species' exp-for-`petminLevel`
//! ("fix for non-linear baby pet exp"), so a level-55 Wolf becomes a Great Wolf
//! at level 55 rather than dropping to the new curve's level 1. `doRestore`
//! reads the level out of the **collar's enchant level** — which is where the
//! summon path stamps it — and floors that at `petminLevel` the same way.
//!
//! **Dist finding:** only `evolve` and `exchange` are reachable on this dist.
//! Their pages hang off Lundy (30827), who is spawned; `restore`'s page is
//! `36478.htm` and **npc 36478 has no spawn anywhere in `data/spawns`**. The
//! verb is ported anyway — it lives on the shared `PetManager` class, so any
//! pet manager would accept it, and leaving it out would be a silent gap if the
//! NPC is ever spawned.

use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{send_sm_bare_to_player, send_sm_to_player, send_to_client};
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::inventory::Inventory;
use network::server_packets::{self, sm_ids};
use tracing::warn;

/// `MagicSkillUse(npc, 2046, 1, 1000, 600000)` — the summoning animation Java
/// plays from the *manager*, not the player.
const SUMMON_ANIMATION_SKILL: i32 = 2046;

/// `PetManager`'s `exchange` table: ticket item → collar item.
const EXCHANGE: [(i32, i32, i32); 3] = [(1, 7585, 6650), (2, 7583, 6648), (3, 7584, 6649)];

/// `PetManager`'s `evolve` table: `(button, take, give, min level)`.
const EVOLVE: [(i32, i32, i32, i32); 5] = [
    (1, 2375, 9882, 55),  // Wolf → Great Wolf
    (2, 9882, 10426, 70), // Great Wolf → Fenrir
    (3, 6648, 10311, 55), // Baby Buffalo → Improved
    (4, 6650, 10313, 55), // Baby Kookaburra → Improved
    (5, 6649, 10312, 55), // Baby Cougar → Improved
];

/// `PetManager`'s `restore` table, same shape.
const RESTORE: [(i32, i32, i32, i32); 5] = [
    (1, 10307, 9882, 55),  // Great Snow Wolf → Great Wolf
    (2, 10611, 10426, 70), // Snow Fenrir → Fenrir
    (3, 10308, 4422, 55),  // Red Wind Strider → Wind Strider
    (4, 10309, 4423, 55),  // Red Star Strider → Star Strider
    (5, 10310, 4424, 55),  // Red Twilight Strider → Twilight Strider
];

/// Serve one of the manager's pages: a refusal (`evolve_no.htm` /
/// `restore_no.htm` / `exchange_no.htm`, Java's answer to every failed
/// attempt, with no system message of its own) or, after an exchange, its own
/// `petmanager/<npcId>.htm`.
///
/// **J, fixed:** Java's `NpcHtmlMessage` here replaces nothing, so the
/// exchange's return page goes out with its `npc_%objectId%_…` links
/// unfilled and every button on it is dead. Both placeholders are filled,
/// as `showChatWindow` does.
fn refuse(world: &mut World, client_id: u32, npc_object_id: i32, file: &str) {
    let npc_name = crate::game_loop::npc::npc_template(world, npc_object_id)
        .map(|t| t.name.clone())
        .unwrap_or_default();
    let html = crate::game_loop::helpers::read_htm_for_client(
        world,
        client_id,
        format!("{}data/html/{file}", world.data.root),
    )
    .map(|c| {
        c.replace("%objectId%", &npc_object_id.to_string())
            .replace("%npcname%", &npc_name)
    })
    .unwrap_or_default();
    send_to_client(
        world,
        client_id,
        server_packets::npc_html_message(npc_object_id, &html),
    );
}

/// The numeric argument of `evolve 3` / `exchange 1` / `restore 2`. Java parses
/// it with `Integer.parseInt` and lets a bad value throw (the bypass dies); the
/// port drops the command with a log line instead.
fn button_of(command: &str) -> Option<i32> {
    command
        .split_whitespace()
        .nth(1)
        .and_then(|t| t.parse::<i32>().ok())
}

/// The button of a `exchange <n>` / `evolve <n>` / `restore <n>` command,
/// asked of a pet manager. The three verbs live on
/// `PetManager.onBypassFeedback` alone: on any other NPC Java hands them to
/// `Npc.onBypassFeedback`, where nothing claims them.
fn manager_button(world: &World, npc_object_id: i32, command: &str) -> Option<i32> {
    if !crate::game_loop::npc::npc_template(world, npc_object_id)
        .is_some_and(|t| t.type_name == "PetManager")
    {
        return None;
    }
    let button = button_of(command);
    if button.is_none() {
        warn!("PetManager: bad command [{command}].");
    }
    button
}

/// `PetManager.onBypassFeedback`'s `exchange` branch: destroy the ticket, add
/// the collar. Java's `exchange` helper takes exactly one ticket.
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
        return; // Java's switch has no default — nothing happens.
    };
    // `player.destroyItemByItemId(null, take, 1, this, true)`: the
    // disappear message, or `INCORRECT_ITEM_COUNT_2` without a ticket.
    if !inventory::destroy_item_by_item_id(world, player_oid, ticket, 1) {
        refuse(
            world,
            client_id,
            npc_object_id,
            "petmanager/exchange_no.htm",
        );
        return;
    }
    // `player.addItem(NONE, give, 1, this, true)`: "You have obtained $s1."
    let src = data::model::inventory::ItemInstance::detached(0, collar, 1, 0);
    let sm = server_packets::system_message_with(
        sm_ids::YOU_HAVE_OBTAINED_S1,
        &[server_packets::SmParam::ItemName(collar)],
    );
    inventory::give_item_carrying(world, client_id, player_oid, collar, 1, &src, sm);
    // Then the manager's own page again.
    let npc_id = crate::game_loop::npc::npc_template(world, npc_object_id).map_or(0, |t| t.id);
    refuse(
        world,
        client_id,
        npc_object_id,
        &format!("petmanager/{npc_id}.htm"),
    );
}

/// `PetManager.onBypassFeedback`'s `evolve` and `restore` branches, told
/// apart by the command's prefix as Java does: `evolve` (`Evolve.doEvolve`)
/// turns the summoned pet into its evolved form; `restore`
/// (`Evolve.doRestore`) swaps an evolved/seasonal collar in the inventory back
/// for its base form and summons it.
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

/// `do_evolve` / `do_restore`: `(player, npc, take, give, min level)`.
type Swap = fn(&mut World, i32, i32, i32, i32, i32) -> bool;

/// The `evolve`/`restore` switch: the button's `(take, give, min level)` row
/// handed to the swap, and the refusal page when it fails. A bad command or a
/// button the switch has no case for does nothing (Java's switch has no
/// default).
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

/// Put the new pet's collar into the player's bag: its object id.
fn add_collar(world: &mut World, player_oid: i32, collar_item_id: i32) -> Option<i32> {
    inventory::add_inventory_item(world, player_oid, collar_item_id, 1)?
        .first()
        .copied()
}

/// The exp at which the species that `collar_item_id` summons reaches `level`.
fn exp_at_level(world: &World, collar_item_id: i32, level: i32) -> i64 {
    world
        .data
        .pet_data
        .by_item_id(collar_item_id)
        .map_or(0, |t| t.exp_for_level(level))
}

/// Port of `Evolve.doEvolve`. `false` on any refusal, which the caller turns
/// into `evolve_no.htm` — Java has no per-reason message here.
fn do_evolve(
    world: &mut World,
    player_oid: i32,
    npc_object_id: i32,
    take: i32,
    give: i32,
    min_level: i32,
) -> bool {
    // A pet must be **out**: evolution reads its live exp and species.
    let Some(pet_oid) = crate::game_loop::servitor::pet_of(world, player_oid) else {
        return false;
    };
    // Java `Evolve` calls a dead pet here an exploit attempt and punishes
    // with `DEFAULT_PUNISH`.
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
    // The species must match the button's "from" collar, and the pet must be
    // high enough.
    let Some(from) = world.data.pet_data.by_item_id(take) else {
        return false;
    };
    if old_level < min_level || old_npc_id != from.npc_id {
        return false;
    }
    if world.data.pet_data.by_item_id(give).is_none() {
        return false;
    }
    // Java keeps the pet's *name* across the evolution (the html says so).
    let old_name = world
        .objects
        .get_component::<data::model::components::summons::PlayerPets>(&player_oid)
        .and_then(|p| p.0.get(&collar_object_id).and_then(|r| r.name.clone()));
    let old_pos = maybe_position(world, pet_oid);

    // `unSummon` then `destroyControlItem(player, true)`: the old collar and
    // its saved row both go, or the evolved pet would inherit the old one's
    // stored state on the next summon.
    crate::game_loop::servitor::unsummon(world, pet_oid);
    destroy_collar(world, player_oid, collar_object_id);

    let Some(new_collar) = add_collar(world, player_oid, give) else {
        return false;
    };
    // "Fix for non-linear baby pet exp": floor the carried exp at the *new*
    // species' exp for `min_level`, so a qualifying pet never lands below the
    // level it evolved at.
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

/// Port of `Evolve.doRestore`.
fn do_restore(
    world: &mut World,
    player_oid: i32,
    npc_object_id: i32,
    take: i32,
    give: i32,
    min_level: i32,
) -> bool {
    // Unlike evolve this works off an *item*, and Java does not require (or
    // check) a summoned pet — the collar carries everything it needs.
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
    // The collar's **enchant level is the pet's level** (the summon path stamps
    // it there), floored at `petminLevel`.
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

/// Drop a collar and the pet row keyed to it (Java
/// `Pet.destroyControlItem(owner, evolve = true)` — the `true` is what also
/// deletes the `pets` row, so the new pet starts clean).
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

/// The shared tail of both flows: seed the saved row so the normal summon path
/// brings the new pet up at the carried experience, summon it, and play Java's
/// manager-cast animation.
///
/// Seeding the row rather than post-patching the live pet is what keeps this
/// consistent with every other summon: `summon_pet` reads the row for level,
/// exp, HP/MP and food, so the evolved pet is built exactly like a re-summoned
/// one instead of by a parallel construction that could drift.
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
                // Java sets the new pet to full HP/MP/food; `summon_pet` clamps
                // these to the recomputed maxima, so "very large" is simply
                // "full" without having to know the new species' stats here.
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
    // `petSummon.spawnMe(oldX, oldY, oldZ)` — the new pet appears where the old
    // one stood, not beside the owner. The region index has to follow the move
    // or the pet would stay listed in the cell `spawn_npc_at` chose.
    if let Some(pos) = at {
        if let Some(p) = world
            .objects
            .get_component_mut::<data::model::components::space::Position>(&pet_oid)
        {
            *p = pos;
        }
        crate::game_loop::space::visibility::update_npc_region(world, pet_oid);
    }
    // `item.setEnchantLevel(petSummon.getLevel())` — the collar records the
    // level, which is what a later `restore` reads back out.
    crate::game_loop::servitor::sync_collar_enchant(world, player_oid, pet_oid);

    // `MagicSkillUse(npc, 2046, …)` is cast **by the manager**, plus the
    // summoning system message.
    if let Some(npc_pos) = maybe_position(world, npc_object_id) {
        let anim = server_packets::magic_skill_use_raw(
            (npc_object_id, npc_pos.x, npc_pos.y, npc_pos.z),
            (npc_object_id, npc_pos.x, npc_pos.y, npc_pos.z),
            SUMMON_ANIMATION_SKILL,
            1,
            1000,
            600000,
            None,
        );
        if let Some(cid) = crate::game_loop::helpers::client_for_player(world, player_oid) {
            send_to_client(world, cid, anim);
        }
    }
    send_sm_bare_to_player(world, player_oid, sm_ids::SUMMONING_YOUR_PET);
    // `ThreadPool.schedule(new EvolveFinalizer(player, petSummon), 900)`.
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(EVOLVE_FINALIZER_MS),
        crate::game_loop::scheduler::ScheduledTask::PetEvolveFinalizer { player_oid },
    );
    true
}

/// `EvolveFinalizer`'s delay.
const EVOLVE_FINALIZER_MS: i32 = 900;

/// `EvolveFinalizer.run`: the second half of the summoning animation,
/// `MagicSkillLaunched(player, 2046, 1)` to the owner alone (its target list
/// is the player). Java's `setFollowStatus(true)` is the port pet's default,
/// and its `setShowSummonAnimation(false)` the servitor's own flag already.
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

/// The level whose exp bracket `exp` falls in, for the species the collar
/// names. Without this the seeded row would say "level 1" and `summon_pet`
/// would floor the carried exp back down to it, losing the whole point of the
/// evolution.
fn level_for_exp(world: &World, player_oid: i32, collar_object_id: i32, exp: i64) -> i32 {
    let Some(item_id) = inventory::item_id_of(world, player_oid, collar_object_id) else {
        return 1;
    };
    let Some(t) = world.data.pet_data.by_item_id(item_id) else {
        return 1;
    };
    // The highest level in the species' own table whose exp floor `exp` still
    // covers (Java `PetStat.addExp` → the level the pet ends on).
    //
    // **Not a `while level_row(level + 1).is_some()` walk**: `level_row`
    // deliberately clamps *up* — past the top row it keeps returning the top —
    // while `exp_for_level` is an exact lookup returning 0 for a missing level,
    // so `0 <= exp` holds forever and such a loop never terminates. That hang
    // was real; it cost a test run.
    t.levels
        .iter()
        .filter(|(_, row)| row.exp <= exp)
        .map(|(&lvl, _)| lvl)
        .max()
        .unwrap_or_else(|| t.min_level())
        .max(t.min_level())
}
