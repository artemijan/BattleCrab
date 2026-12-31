use super::{INTERACTION_DISTANCE, current, is_targetable};
use crate::game_loop::combat::pvp;
use crate::game_loop::helpers;
use crate::game_loop::npc::npc_template;
use crate::game_loop::world::World;
use data::model;
use data::model::{components, npc};

const OPEN_TO_A_MONSTER: [&str; 5] = [
    "CommissionManager",
    "Warehouse",
    "Doorman",
    "FortDoorman",
    "VillageMaster",
];

pub(crate) fn is_auto_attackable(world: &World, attacker_oid: i32, target_oid: i32) -> bool {
    if world.objects.has_component::<model::Player>(&target_oid) {
        return pvp::is_player_auto_attackable(world, attacker_oid, target_oid);
    }
    if world
        .objects
        .has_component::<model::door::Door>(&target_oid)
    {
        return crate::game_loop::siege::attackable_door(world, attacker_oid, target_oid);
    }
    // A tower is open to everyone; its own team's hits are voided in
    // `npc_receive_damage`.
    if crate::game_loop::events::underground_coliseum::is_tower(world, target_oid) {
        return true;
    }
    // Must be asked before the template type: a siege flag is typed `Monster`.
    if crate::game_loop::siege::is_siege_flag(world, target_oid) {
        return crate::game_loop::siege::attackable_siege_flag(world, target_oid);
    }
    // These types must be answered before the hate leg below.
    match npc_template(world, target_oid).map(|t| t.type_name.as_str()) {
        Some("ControlTower" | "FlameTower") => {
            return crate::game_loop::siege::attackable_siege_tower(
                world,
                target_oid,
                attacker_oid,
            );
        }
        Some("Artefact") => return false,
        Some("Defender" | "FortCommander") => {
            return crate::game_loop::siege::attackable_siege_guard(
                world,
                target_oid,
                attacker_oid,
            );
        }
        _ => {}
    }
    if crate::game_loop::events::block_checker::is_block(world, target_oid) {
        return crate::game_loop::events::block_checker::block_attackable_by(world, attacker_oid);
    }
    if let Some(owner) = crate::game_loop::npc::doppelganger::owner_of(world, target_oid)
        .or_else(|| crate::game_loop::npc::decoy::owner_of(world, target_oid))
    {
        return is_auto_attackable(world, attacker_oid, owner);
    }
    // The only tamed beasts are Freya ones, which nothing auto-attacks; their
    // template type would otherwise count as a monster.
    if world
        .objects
        .has_component::<components::summons::TamedBeastOf>(&target_oid)
    {
        return false;
    }
    // NPC attackers only, so monsters can chase summons; playables use their
    // own relations.
    if !helpers::is_playable(world, attacker_oid)
        && let Some(owner) = crate::game_loop::servitor::owner_of(world, target_oid)
    {
        return is_auto_attackable(world, attacker_oid, owner);
    }
    if crate::game_loop::skills::trap::is_trap(world, target_oid) {
        return !crate::game_loop::skills::trap::can_be_seen(world, target_oid, attacker_oid);
    }
    let friendly =
        |oid: i32| npc_template(world, oid).is_some_and(|t| t.type_name == "FriendlyNpc");
    if friendly(target_oid) {
        return !helpers::is_playable(world, attacker_oid) && !friendly(attacker_oid);
    }
    // A monster's skills and retaliation may take a guard, though its aggro
    // scan never hates one.
    if npc_template(world, target_oid).is_some_and(data::npc_data::NpcTemplate::is_guard) {
        if npc_template(world, attacker_oid).is_some_and(data::npc_data::NpcTemplate::is_monster)
            && !crate::game_loop::npc::fake_player::is_fake(world, attacker_oid)
        {
            return true;
        }
        if helpers::is_playable(world, attacker_oid)
            && pvp::faction_guard_hostile(
                world,
                pvp::acting_player(world, attacker_oid),
                target_oid,
            )
        {
            return true;
        }
    }
    if (crate::game_loop::commerce::shop::is_merchant(world, target_oid)
        || npc_template(world, target_oid)
            .is_some_and(|t| OPEN_TO_A_MONSTER.contains(&t.type_name.as_str())))
        && npc_template(world, attacker_oid).is_some_and(data::npc_data::NpcTemplate::is_monster)
    {
        return true;
    }
    if let Some(open) =
        crate::game_loop::npc::fake_player::monster_auto_attackable(world, attacker_oid, target_oid)
    {
        return open;
    }
    let target_tpl = npc_template(world, target_oid);
    let attacker_tpl = npc_template(world, attacker_oid);
    let target_is_monster = target_tpl.is_some_and(data::npc_data::NpcTemplate::is_monster);
    if world.cfg.npc.guard_attack_aggro_mob
        && target_tpl.is_some_and(|t| t.is_monster() && t.is_aggressive)
        && attacker_tpl.is_some_and(data::npc_data::NpcTemplate::is_guard)
    {
        return true;
    }
    if target_tpl.is_some_and(|t| t.type_name == "FriendlyMob")
        && let Some(p) = world.objects.get_component::<model::Player>(&attacker_oid)
    {
        return p.reputation < 0;
    }
    // A summon is an NPC here but counts as neither a monster nor an
    // `Attackable`.
    let attacker_is_summon = world
        .objects
        .has_component::<components::summons::ServitorOf>(&attacker_oid)
        || world
            .objects
            .has_component::<components::summons::PetOf>(&attacker_oid);
    // Summons can attack any NPC not answered above, whatever its targetable
    // flag or template says.
    if attacker_is_summon
        && world.objects.has_component::<npc::Npc>(&target_oid)
        && !world
            .objects
            .has_component::<components::summons::ServitorOf>(&target_oid)
        && !world
            .objects
            .has_component::<components::summons::PetOf>(&target_oid)
    {
        return true;
    }
    if target_is_monster && !attacker_is_summon {
        if attacker_tpl.is_some_and(data::npc_data::NpcTemplate::is_monster) {
            return crate::game_loop::npc::fake_player::is_fake(world, attacker_oid);
        }
        // Monsters are friendly to all but players, the `Attackable` class
        // (friendly NPCs included), traps and effect points.
        if attacker_tpl.is_some_and(|t| !t.is_attackable_class() && t.type_name != "EffectPoint")
            && !helpers::is_playable(world, attacker_oid)
            && !crate::game_loop::skills::trap::is_trap(world, attacker_oid)
        {
            return false;
        }
    }

    let attacker_is_attackable = !attacker_is_summon
        && attacker_tpl.is_some_and(data::npc_data::NpcTemplate::is_attackable_class);
    if !is_targetable(world, target_oid) {
        return false;
    }
    if attacker_is_attackable {
        !in_my_clan(world, target_oid, attacker_oid)
            && crate::game_loop::npc::ai::hate::hating(world, attacker_oid, target_oid) > 0.0
    } else {
        target_tpl.is_some_and(data::npc_data::NpcTemplate::is_auto_attackable)
            || world
                .objects
                .has_component::<components::combat::AutoAttackableNpc>(&target_oid)
    }
}

pub(crate) fn in_my_clan(world: &World, npc_oid: i32, other: i32) -> bool {
    match (npc_template(world, npc_oid), npc_template(world, other)) {
        (Some(me), Some(them)) => me.is_clan(&them.clans),
        _ => false,
    }
}

/// Gates only the Ctrl-attack; skill targeting never asks it. Siege flags are
/// checked first because their template is typed `Monster`.
pub(crate) fn npc_can_be_attacked(world: &World, target_oid: i32) -> bool {
    if crate::game_loop::siege::is_siege_flag(world, target_oid) {
        return crate::game_loop::siege::attackable_siege_flag(world, target_oid);
    }
    let Some(t) = npc_template(world, target_oid) else {
        return false;
    };
    if t.is_attackable_class() {
        return true;
    }
    match t.type_name.as_str() {
        "ControlTower" | "FlameTower" => {
            crate::game_loop::siege::siege_tower_can_be_attacked(world, target_oid)
        }
        "Artefact" => false,
        "UCTower" => true,
        _ => world.cfg.npc.alt_attackable_npcs,
    }
}

pub(crate) fn near_last_folk(world: &World, player_object_id: i32) -> bool {
    use data::model::components::player::LastFolkNpc;
    world.comp_is::<LastFolkNpc>(player_object_id, |folk| {
        can_interact(world, player_object_id, folk.0)
    })
}

/// The Mystic Tavern globe (34200) is the one NPC that wants the player seated.
pub(crate) fn can_interact(world: &World, player_object_id: i32, npc_object_id: i32) -> bool {
    if world
        .objects
        .has_component::<components::combat::Casting>(&player_object_id)
    {
        return false;
    }
    if crate::game_loop::helpers::is_dead(world, player_object_id)
        || crate::game_loop::skills::abnormal::flags_of(world, player_object_id)
            & data::model::skill::effect_flag::FAKE_DEATH
            != 0
    {
        return false;
    }
    if crate::game_loop::character::sit_stand::is_resting(world, player_object_id)
        && crate::game_loop::npc::npc_template(world, npc_object_id).is_none_or(|t| t.id != 34200)
    {
        return false;
    }
    if world
        .objects
        .get_component::<data::model::Player>(&player_object_id)
        .is_some_and(|p| p.store_type != 0)
    {
        return false;
    }
    crate::game_loop::space::distance::within_3d(
        world,
        player_object_id,
        npc_object_id,
        INTERACTION_DISTANCE,
    ) && crate::game_loop::helpers::instance_of(world, player_object_id)
        == crate::game_loop::helpers::instance_of(world, npc_object_id)
}

/// Player versus player only: refused when one side wields a cursed weapon and
/// the other is below level 21.
pub(super) fn cursed_weapon_blocks_attack(world: &World, attacker: i32, target: i32) -> bool {
    const CURSED_WEAPON_VICTIM_MIN_LEVEL: i32 = 21;

    let Some(a) = world.objects.get_component::<model::Player>(&attacker) else {
        return false;
    };
    let Some(t) = world.objects.get_component::<model::Player>(&target) else {
        return false;
    };
    (t.cursed_weapon_equipped_id != 0 && a.level < CURSED_WEAPON_VICTIM_MIN_LEVEL)
        || (a.cursed_weapon_equipped_id != 0 && t.level < CURSED_WEAPON_VICTIM_MIN_LEVEL)
}

pub(super) fn is_targeting(world: &World, object_id: i32, other_object_id: i32) -> bool {
    current(world, object_id) == Some(other_object_id)
}
