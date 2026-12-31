//! Who may attack or interact with whom: `isAutoAttackable` over the object
//! kinds, the NPC-clan and `canBeAttacked` gates, and `canInteract`.

use super::{INTERACTION_DISTANCE, current, is_targetable};
use crate::game_loop::combat::pvp;
use crate::game_loop::helpers;
use crate::game_loop::npc::npc_template;
use crate::game_loop::world::World;
use data::model;
use data::model::{components, npc};

/// The folk outside the `Merchant` subtree whose `isAutoAttackable` opens with
/// `if (attacker.isMonster()) return true;`.
const OPEN_TO_A_MONSTER: [&str; 5] = [
    "CommissionManager",
    "Warehouse",
    "Doorman",
    "FortDoorman",
    "VillageMaster",
];

/// Java `WorldObject.isAutoAttackable(attacker)` dispatched over the object
/// kinds the port models — the single gate behind the click-to-attack cursor,
/// the melee attack path, and offensive skill targeting. Keeping it in one
/// place stops the melee and cast paths from drifting apart.
///
/// * **Player** → the PvP/karma relation (`Player.isAutoAttackable`).
/// * **Door** → a castle door during an active siege, or one a script flagged
///   with `setIsAttackableDoor` (`Door.isAutoAttackable`; no door in
///   `DoorData.xml` declares `attackable`).
/// * **NPC** → an auto-attackable template (monsters), or a siege
///   control/flame tower, HQ flag, or stationed guard the attacker may engage —
///   *unless* the attacker is itself a wild monster, which sees other monsters
///   as friendly. An `Attackable` attacker (guard, friendly NPC, …) instead
///   takes what it hates outside its NPC clans (`Npc.isAutoAttackable`).
pub(crate) fn is_auto_attackable(world: &World, attacker_oid: i32, target_oid: i32) -> bool {
    if world.objects.has_component::<model::Player>(&target_oid) {
        return pvp::is_player_auto_attackable(world, attacker_oid, target_oid);
    }
    if world
        .objects
        .has_component::<model::door::Door>(&target_oid)
    {
        // `Door.isAutoAttackable`: "Doors can`t be attacked by NPCs" — the
        // leg that keeps a monster's `NOT_FRIEND` area skill off a siege gate.
        return crate::game_loop::siege::attackable_door(world, attacker_oid, target_oid);
    }
    // `UCTower.isAutoAttackable`: `return true`. Its own team's hits come to
    // nothing in `reduceCurrentHp` (`combat::npc_receive_damage`). Round 50:
    // the port opened it only to the other team's fighters.
    if crate::game_loop::events::underground_coliseum::is_tower(world, target_oid) {
        return true;
    }
    // `SiegeFlag.isAutoAttackable`: `!isInvul()`, for anyone. Round 50: the
    // port answered "its siege runs" at the end, after its template's
    // `Monster` type had shut a monster attacker out.
    if crate::game_loop::siege::is_siege_flag(world, target_oid) {
        return crate::game_loop::siege::attackable_siege_flag(world, target_oid);
    }
    // The overrides that answer without `super`: `Tower` (control and flame
    // towers), `Artefact` (`return false`), `Defender` and `FortCommander`.
    // Round 50: the port asked them after `Npc.isAutoAttackable`'s hate leg,
    // so an `Attackable` that hated one found it open.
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
    // `Block.isAutoAttackable`: a player only from inside a match.
    if crate::game_loop::events::block_checker::is_block(world, target_oid) {
        return crate::game_loop::events::block_checker::block_attackable_by(world, attacker_oid);
    }
    // `Doppelganger.isAutoAttackable` and `Decoy.isAutoAttackable`: whatever
    // its summoner is.
    if let Some(owner) = crate::game_loop::npc::doppelganger::owner_of(world, target_oid)
        .or_else(|| crate::game_loop::npc::decoy::owner_of(world, target_oid))
    {
        return is_auto_attackable(world, attacker_oid, owner);
    }
    // `TamedBeast.isAutoAttackable`: `!_isFreyaBeast` — and the Beast Farm's
    // Freya beasts are the only tamed beasts Salvation makes, so nothing
    // auto-attacks one (its `TamedBeast` template type would otherwise count
    // as a monster below).
    if world
        .objects
        .has_component::<components::summons::TamedBeastOf>(&target_oid)
    {
        return false;
    }
    // `Summon.isAutoAttackable`: whatever its owner is — asked here for an NPC
    // attacker only, which is what lets a monster chase (`checkTarget`) or
    // reconsider onto a servitor or pet. Playable attackers keep the
    // relations their own paths give a summon.
    if !helpers::is_playable(world, attacker_oid)
        && let Some(owner) = crate::game_loop::servitor::owner_of(world, target_oid)
    {
        return is_auto_attackable(world, attacker_oid, owner);
    }
    // `Trap.isAutoAttackable`: open to whoever cannot see it.
    if crate::game_loop::skills::trap::is_trap(world, target_oid) {
        return !crate::game_loop::skills::trap::can_be_seen(world, target_oid, attacker_oid);
    }
    // `FriendlyNpc.isAutoAttackable`: open to anything but a playable or
    // another friendly.
    let friendly =
        |oid: i32| npc_template(world, oid).is_some_and(|t| t.type_name == "FriendlyNpc");
    if friendly(target_oid) {
        return !helpers::is_playable(world, attacker_oid) && !friendly(attacker_oid);
    }
    // `Guard.isAutoAttackable`: `attacker.isMonster() && !attacker.isFakePlayer()`
    // → open: a monster's offensive skills take a guard, and a monster a guard
    // struck keeps the guard as its target (`checkTarget`) and fights back.
    // Its aggro scan still seeds no hate on one — Java's scan hates only fake
    // players, playables and (with `GuardAttackAggroMob`) monsters.
    if npc_template(world, target_oid).is_some_and(data::npc_data::NpcTemplate::is_guard) {
        if npc_template(world, attacker_oid).is_some_and(data::npc_data::NpcTemplate::is_monster)
            && !crate::game_loop::npc::fake_player::is_fake(world, attacker_oid)
        {
            return true;
        }
        // The faction leg (`FactionSystem.ini`, off on the dist): a playable
        // whose player (`asPlayer`, a summon's owner) is of the other side
        // than the guard's clan.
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
    // `CommissionManager.isAutoAttackable`, `Merchant.isAutoAttackable` (and
    // so its subclasses Fisherman, PetManager, Teleporter, FortLogistics,
    // FortManager) and `Warehouse.isAutoAttackable`: open to a monster,
    // otherwise the plain NPC's answer below. Round 17: only the commission
    // manager had it, so a monster's area skill passed over the others.
    // `Doorman.isAutoAttackable` (and `FortDoorman`, its subclass) and
    // `VillageMaster.isAutoAttackable` (round 50) are the same.
    if (crate::game_loop::commerce::shop::is_merchant(world, target_oid)
        || npc_template(world, target_oid)
            .is_some_and(|t| OPEN_TO_A_MONSTER.contains(&t.type_name.as_str())))
        && npc_template(world, attacker_oid).is_some_and(data::npc_data::NpcTemplate::is_monster)
    {
        return true;
    }
    // `Monster.isAutoAttackable`'s first arm: a fake player of a monster type
    // is open with `FakePlayerAutoAttackable`, while it fights, to a monster,
    // or while flagged (its script value).
    if let Some(open) =
        crate::game_loop::npc::fake_player::monster_auto_attackable(world, attacker_oid, target_oid)
    {
        return open;
    }
    // `Monster.isAutoAttackable`'s second arm: with `GuardAttackAggroMob`
    // (False on the dist) an aggressive monster is open to a town guard.
    let target_tpl = npc_template(world, target_oid);
    let attacker_tpl = npc_template(world, attacker_oid);
    let target_is_monster = target_tpl.is_some_and(data::npc_data::NpcTemplate::is_monster);
    if world.cfg.npc.guard_attack_aggro_mob
        && target_tpl.is_some_and(|t| t.is_monster() && t.is_aggressive)
        && attacker_tpl.is_some_and(data::npc_data::NpcTemplate::is_guard)
    {
        return true;
    }
    // `FriendlyMob.isAutoAttackable`: a player only while its reputation is
    // below zero; anyone else gets `super`'s answer. Round 50: the port gave
    // every player `_isAutoAttackable` (false), so a PK's click on a quest
    // pixie selected it without attacking.
    if target_tpl.is_some_and(|t| t.type_name == "FriendlyMob")
        && let Some(p) = world.objects.get_component::<model::Player>(&attacker_oid)
    {
        return p.reputation < 0;
    }
    // A summon/pet is an NPC here but `isSummon()` in Java: neither a monster
    // nor an `Attackable`.
    let attacker_is_summon = world
        .objects
        .has_component::<components::summons::ServitorOf>(&attacker_oid)
        || world
            .objects
            .has_component::<components::summons::PetOf>(&attacker_oid);
    // `Npc.isAutoAttackable`'s "Summons can attack NPCs.": `attacker.isSummon()`
    // → true, ahead of `isTargetable` and the template's flag, for every NPC
    // whose class reaches it — a monster (`Monster.isAutoAttackable` passes a
    // playable on to `super`), a guard, a merchant, a gatekeeper, any folk.
    // The classes that answer without `super` (towers, artefacts, defenders,
    // fortress commanders, HQ flags) have answered above; a summon target is
    // its owner's answer, which the summon's own paths give. Round 49: the
    // port answered the template's flag, so a summon's offensive skill and
    // `NOT_FRIEND` area passed over every non-monster NPC.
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
        // `if (attacker.isMonster()) return attacker.isFakePlayer();`
        //
        // This became reachable when NPC casts started resolving through the
        // target-type handlers (`skills::cast::resolve_handler_target`):
        // `Enemy.java` asks exactly this question, and without the rule a
        // mob's offensive skill would happily accept a faction-mate the AI
        // handed it.
        if attacker_tpl.is_some_and(data::npc_data::NpcTemplate::is_monster) {
            return crate::game_loop::npc::fake_player::is_fake(world, attacker_oid);
        }
        // "Anything considers monsters friendly except Players, Attackables
        // (Guards, Friendly NPC), Traps and EffectPoints." J, fixed: Java
        // tests `attacker.isAttackable()`, which `FriendlyNpc` overrides to
        // false, so its code shuts a friendly NPC out against its own
        // comment; the port lets the `Attackable` class (friendly NPCs
        // included) through, here and in the hate leg below.
        if attacker_tpl.is_some_and(|t| !t.is_attackable_class() && t.type_name != "EffectPoint")
            && !helpers::is_playable(world, attacker_oid)
            && !crate::game_loop::skills::trap::is_trap(world, attacker_oid)
        {
            return false;
        }
    }

    // `Npc.isAutoAttackable`. An `Attackable` attacker (a guard, a friendly
    // NPC, … — a monster already answered above for a monster target) takes
    // what it does not share a clan with and hates: `!isTargetable()` false;
    // `isInMyClan(attacker)` false; a chaos template (`isChaos`, which no
    // template of the dist sets, so the port reads none) true; else
    // `getHating(this) > 0`. Round 48: the port answered the template's
    // `_isAutoAttackable` here, which let a guard's offensive skills and
    // `checkTarget` take any monster.
    let attacker_is_attackable = !attacker_is_summon
        && attacker_tpl.is_some_and(data::npc_data::NpcTemplate::is_attackable_class);
    // Round 50: `!isTargetable()` closes the `_isAutoAttackable` leg too —
    // the port asked it of an `Attackable` attacker only, so a player's
    // area skill swept up an untargetable monster.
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

/// `Npc.isInMyClan(npc)`: `getTemplate().isClan(npc.getTemplate().getClans())`
/// — `npc_oid`'s template is in one of `other`'s clans (or declares `ALL`).
pub(crate) fn in_my_clan(world: &World, npc_oid: i32, other: i32) -> bool {
    match (npc_template(world, npc_oid), npc_template(world, other)) {
        (Some(me), Some(them)) => me.is_clan(&them.clans),
        _ => false,
    }
}

/// Java `WorldObject.canBeAttacked()` for an NPC target — the gate
/// `Creature.onForcedAttack` checks on a Ctrl-attack:
/// `!target.canBeAttacked() && !getAccessLevel().allowPeaceAttack()` refuses.
///
/// - `SiegeFlag` → `!isInvul()` (its template is typed `Monster`, so it is
///   asked first).
/// - `Attackable` subtree (monsters, guards, defenders, …) → always `true`.
/// - `Tower` → while its castle's siege runs, for anyone. Round 50: the port
///   answered `false`, so a defender's Ctrl-attack on a tower was refused.
/// - `Artefact` → `false`.
/// - `UCTower` → `true`. Round 50: the port answered `AltAttackableNpcs`.
/// - Every other NPC (`Npc.canBeAttacked`) → `AltAttackableNpcs`.
///
/// Only the forced melee path consults this; Java's skill target handlers
/// (`Enemy.java`: `isAutoAttackable || forceUse`) never do.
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

/// Whether the folk NPC the player last talked to is still in talk range.
pub(crate) fn near_last_folk(world: &World, player_object_id: i32) -> bool {
    use data::model::components::player::LastFolkNpc;
    world.comp_is::<LastFolkNpc>(player_object_id, |folk| {
        can_interact(world, player_object_id, folk.0)
    })
}

/// `Npc.canInteract(player)`, in Java's order: the player is not casting,
/// not dead or faking death, not seated (except at the Mystic Tavern globe,
/// 34200, which wants them seated), not running a private store, within
/// `INTERACTION_DISTANCE` in 3D, and in the NPC's instance. (Java's last
/// term, the NPC's `_isBusy`, is only ever set by the Chamber of Delusion and
/// Q00450 scripts, neither of which is ported.) Shared by the interact path
/// here and the bypass router (Java re-checks it on every `npc_…` bypass).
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
    // `combat::start_interact_intent` refuses the walk-over that a failed
    // `canInteract` would otherwise trigger, so a click from a chair is inert
    // rather than turning into an approach.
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

/// Port of `clientpackets/Action.runImpl`, now resolving both players and NPCs.
/// Java's dispatch: a click on something that isn't your target selects it
/// (`Player.setTarget`); a second click on an NPC target interacts
/// (`NpcAction` — attack for monsters (G9), chat window for the rest).
///
/// `action_id == 1` is a **shift-click**. Java's dispatch is
/// `if (!player.isGM() && (!(obj.isNpc() && ALT_GAME_VIEWNPC) || obj.isFakePlayer()))
/// obj.onAction(player, false); else obj.onActionShift(player);` — so a GM gets
/// the admin `npcinfo.htm` window, `ALT_GAME_VIEWNPC` gets the `NpcViewMod`
/// player view, and everyone else falls back to `onAction` with **interact
/// false**: a plain select. Note what that fallback skips — the entire
/// `else if (interact)` arm, which is where attacking and talking live. A
/// shift-click is therefore never an attack, let alone "an attack that refuses
/// to move" (there is no melee `dontMove` anywhere in Java). Always terminates
/// with `ActionFailed`, matching `WorldObject.onAction`.
///
/// Java `PlayerAction`'s `CURSED_WEAPON_VICTIM_MIN_LEVEL` pair: an attack is
/// refused when either side wields a cursed weapon and the *other* is below
/// level 21. Only applies player-vs-player; a monster has no such protection.
pub(super) fn cursed_weapon_blocks_attack(world: &World, attacker: i32, target: i32) -> bool {
    /// `PlayerAction.CURSED_WEAPON_VICTIM_MIN_LEVEL`.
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

/// Java's `player.getTarget() == this` — the test that turns the *second*
/// click on an already-selected object into the interaction (open the store,
/// talk to the NPC, engage the door) rather than another select.
pub(super) fn is_targeting(world: &World, object_id: i32, other_object_id: i32) -> bool {
    current(world, object_id) == Some(other_object_id)
}
