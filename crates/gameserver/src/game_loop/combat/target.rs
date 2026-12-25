//! Target selection handlers (`Action`, `RequestTargetCanceld`), the
//! `Player.setTarget` port, and (G8) the `NpcAction` interact path — talking
//! to a targeted NPC opens its chat window.

use crate::game_loop::combat::pvp;
use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::maybe_position;
use data::model::{components, npc};

use crate::game_loop::npc::{npc_template, teleporter, view};

use crate::game_loop::world::World;
use network::client_packets as cp;
use network::server_packets;

use crate::game_loop::skills::cast::abort_all_skill_casters;
use data::model;

/// `Npc.INTERACTION_DISTANCE`.
pub(crate) const INTERACTION_DISTANCE: f64 = 250.0;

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
    if npc_template(world, target_oid).is_some_and(|t| t.is_guard()) {
        if npc_template(world, attacker_oid).is_some_and(|t| t.is_monster())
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
        && npc_template(world, attacker_oid).is_some_and(|t| t.is_monster())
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
    let target_is_monster = target_tpl.is_some_and(|t| t.is_monster());
    if world.cfg.npc.guard_attack_aggro_mob
        && target_tpl.is_some_and(|t| t.is_monster() && t.is_aggressive)
        && attacker_tpl.is_some_and(|t| t.is_guard())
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
        if attacker_tpl.is_some_and(|t| t.is_monster()) {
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
    let attacker_is_attackable =
        !attacker_is_summon && attacker_tpl.is_some_and(|t| t.is_attackable_class());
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
        target_tpl.is_some_and(|t| t.is_auto_attackable())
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
fn cursed_weapon_blocks_attack(world: &World, attacker: i32, target: i32) -> bool {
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
fn is_targeting(world: &World, object_id: i32, other_object_id: i32) -> bool {
    current(world, object_id) == Some(other_object_id)
}

pub(crate) fn handle_action(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::combat::Action::read(body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    let shift = pkt.action_id == 1;

    // `Action.runImpl`: a spectator clicks nothing, and is told so. The
    // Broadcasting Tower's free-look camera would otherwise let a viewer
    // target and act on whatever it is pointed at. `inObserverMode()` is the
    // Olympiad's spectator too.
    if crate::game_loop::space::observation::is_observing(world, object_id)
        || crate::game_loop::olympiad::is_observing(world, object_id)
    {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            server_packets::sm_ids::OBSERVERS_CANNOT_PARTICIPATE,
            &[],
        );
        return;
    }

    // The bot-report penalty: a `BOT_PENALTY` buff whose `BlockAction` lists
    // -4 (`checkCondition(-4)`) refuses every click.
    if crate::game_loop::moderation::bot_report::is_action_blocked(world, object_id, -4) {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            server_packets::sm_ids::YOU_HAVE_BEEN_REPORTED_AS_AN_ILLEGAL_PROGRAM_USER_SO_YOUR_ACTIONS_HAVE_BEEN_RESTRICTED,
            &[],
        );
        return;
    }

    // `player.isInAirShip() && getAirShip().getHelmObjectId() == _objectId`:
    // the helm, which is no object of its own, stands for the ship.
    let helm_ship = crate::game_loop::space::airships::helm_ship(world, object_id, pkt.object_id);
    let clicked = helm_ship.unwrap_or(pkt.object_id);

    // `if (obj == null)`: nothing in the world by that id.
    if maybe_position(world, clicked).is_none() {
        helpers::send_action_failed(world, client_id);
        return;
    }

    // `if ((!obj.isTargetable() || player.isTargetingDisabled()) &&
    // !player.isGM())` — for every kind of object, ground items included: the
    // `//settargetable` flag and the `UNTARGETABLE` effect on the clicked
    // object, `TARGETING_DISABLED` on the clicker (G34 S3). An NPC
    // template's `targetable="false"` is `Npc.isTargetable`'s other half and
    // is handled in the NPC branch below, where a GM is refused too.
    if (world
        .objects
        .get_component::<components::player::AdminFlags>(&clicked)
        .is_some_and(|f| f.untargetable)
        || crate::game_loop::skills::abnormal::is_untargetable(world, clicked)
        || crate::game_loop::skills::abnormal::is_targeting_disabled(world, object_id))
        && !helpers::is_gm(world, object_id)
    {
        helpers::send_action_failed(world, client_id);
        return;
    }

    // "Players can't interact with objects in the other instances", and
    // "Only GMs can directly interact with invisible characters"
    // (`isVisibleFor`: a hidden player is seen by GMs and its party).
    if helpers::instance_of(world, clicked) != helpers::instance_of(world, object_id)
        || (world.objects.has_component::<model::Player>(&clicked)
            && crate::game_loop::space::visibility::char_info_sight(world, clicked, object_id)
                .is_none())
    {
        helpers::send_action_failed(world, client_id);
        return;
    }

    // `player.getActiveRequester() != null`: a player with a request waiting
    // on them clicks nothing.
    if crate::game_loop::character::requests::active_requester(world, object_id).is_some() {
        helpers::send_action_failed(world, client_id);
        return;
    }

    // `player.onActionRequest()`, after every gate above: a refused click
    // leaves the spawn protection up.
    crate::game_loop::combat::spawn_protection::on_action_request(world, client_id, object_id);

    // The ship has no click handler (`WorldObject.onAction`): a bare
    // ActionFailed once `onActionRequest` has run.
    if helm_ship.is_some() {
        helpers::send_action_failed(world, client_id);
        return;
    }

    // `switch (_actionId)`: 0 is a click, 1 a shift-click; anything else is
    // logged as a cheat and answered with a bare ActionFailed.
    if pkt.action_id > 1 {
        helpers::send_action_failed(world, client_id);
        return;
    }

    // `Action` case 1 for a GM → `WorldObject.onActionShift`: the door, item,
    // player, static-object and summon windows. An NPC falls through to its
    // own branch below (`NpcShiftClick`).
    if shift
        && helpers::is_gm(world, object_id)
        && crate::game_loop::admin::shift_click::on_action_shift(
            world,
            client_id,
            object_id,
            pkt.object_id,
        )
    {
        helpers::send_action_failed(world, client_id);
        return;
    }

    on_action(world, client_id, object_id, pkt.object_id, shift);
}

/// `WorldObject.onAction(player, interact)`: what a click does to the clicked
/// object once the `Action` packet's own gates have passed — select an
/// unselected object, interact with (talk to, attack, open) a selected one.
/// `AttackRequest` on an unselected target reaches it too (`target.onAction`,
/// an interact click). `shift` is `interact == false`. Ends with the handlers'
/// `ActionFailed` unless a chat window stood for it.
pub(crate) fn on_action(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    target: i32,
    shift: bool,
) {
    let clicked_npc = world.objects.has_component::<npc::Npc>(&target);
    let clicked_player = world.objects.has_component::<model::Player>(&target);
    // `Npc.canTarget` and `PlayerClick`: a confused or feared player
    // (`isControlBlocked`) clicks no NPC and no player. `PetClick`,
    // `SummonClick`, `TrapClick` and `DecoyClick` do not ask.
    if crate::game_loop::skills::abnormal::is_control_blocked(world, object_id)
        && (clicked_player
            || (clicked_npc
                && crate::game_loop::servitor::owner_of(world, target).is_none()
                && crate::game_loop::npc::decoy::owner_of(world, target).is_none()
                && !crate::game_loop::skills::trap::is_trap(world, target)))
    {
        helpers::send_action_failed(world, client_id);
        return;
    }
    // `Npc.canTarget`: `if (player.isLockedTarget() && getLockedTarget() != this)`
    // — a taunted playable may not click *away* from the taunter. Java
    // refuses with "Failed to change enmity" and an ActionFailed. Besides
    // `Npc.canTarget`, `PlayerClick`, `PetClick`, `SummonClick`, `TrapClick`
    // and `DecoyClick` ask it too, so only items, doors and static objects
    // escape it (G34 S4).
    if let Some(locked) = world
        .objects
        .get_component::<components::combat::LockedTarget>(&object_id)
        .map(|l| l.0)
        && locked != target
        && (clicked_npc || clicked_player)
    {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            server_packets::sm_ids::FAILED_TO_CHANGE_ENMITY,
            &[],
        );
        return;
    }
    let mut chat_terminated = false;
    if world
        .objects
        .has_component::<components::commerce::GroundItem>(&target)
    {
        // `handlers.actionhandlers.ItemAction`: `if (!player.isFlying())
        // player.getAI().setIntention(AI_INTENTION_PICK_UP, target)`. The click
        // does *not* pick the item up — it starts a walk to it, and
        // `PlayerAI.thinkPickUp` lifts it once inside `maybeMoveToPawn(target,
        // 36)`. A wyvern rider gets nothing at all (no ActionFailed either;
        // the handler returns `true` having done nothing).
        //
        // First, though, `ItemAction` refuses a mercenary posting ticket lying
        // inside a castle's zone (`CastleManager.getCastle` = the siege zone)
        // to anyone who is not in the owning clan with `CS_MERCENARIES` — the
        // hiring system isn't modelled, but a bought ticket dropped on castle
        // grounds must still be protected. No siege-active check, as in Java.
        let ticket_refused = (|| {
            let pos = world
                .objects
                .get_component::<components::space::Position>(&target)?;
            let castle_id = world.data.zone_data.siege_castle_at(pos.x, pos.y, pos.z)?;
            let item_id = world
                .objects
                .get_component::<components::commerce::GroundItem>(&target)
                .map(|g| g.item_id)?;
            if !world
                .data
                .castle_siege_guards
                .is_ticket_of(castle_id, item_id)
            {
                return None;
            }
            let clan_id = world
                .objects
                .get_component::<model::Player>(&object_id)
                .map(|p| p.clan_id)?;
            let owns = clan_id != 0
                && world
                    .clans
                    .get(&clan_id)
                    .is_some_and(|c| c.castle_id == castle_id);
            let privileged = owns
                && crate::game_loop::clans::has_clan_privilege(
                    world,
                    object_id,
                    model::clan::CS_MERCENARIES,
                );
            (!privileged).then_some(())
        })()
        .is_some();
        if ticket_refused {
            helpers::send_sm_to_client(
                world,
                client_id,
                server_packets::sm_ids::YOU_DO_NOT_HAVE_THE_AUTHORITY_TO_CANCEL_MERCENARY_POSITIONING,
                &[],
            );
            // `player.setTarget(item)`. Java's `Player.setTarget` first drops
            // a target more than 3000 away in Z (then the old selection goes
            // with `TargetUnselected`). The same item again is no change:
            // only `ValidateLocation(item)`. A new item target sends nothing
            // at all — no `MyTargetSelected` for a non-creature — and the old
            // target is released silently; it is held in `ItemTargetRef`.
            let item_pos = world
                .objects
                .get_component::<components::space::Position>(&target)
                .map(|p| (p.x, p.y, p.z, p.heading));
            let player_z = maybe_position(world, object_id).map(|p| p.z);
            match (item_pos, player_z) {
                (Some((ix, iy, iz, heading)), Some(pz)) if (iz - pz).abs() <= 3000 => {
                    let same = world
                        .objects
                        .get_component::<components::combat::ItemTargetRef>(&object_id)
                        .is_some_and(|t| t.0 == target);
                    if same {
                        helpers::send_to_client(
                            world,
                            client_id,
                            server_packets::validate_location(target, ix, iy, iz, heading),
                        );
                    } else {
                        set_ref(world, object_id, None);
                        world
                            .objects
                            .add_components(&object_id, components::combat::ItemTargetRef(target));
                    }
                }
                _ => drop_target_notify(world, object_id),
            }
            helpers::send_action_failed(world, client_id);
            // `player.getAI().setIntention(IDLE)`.
            crate::game_loop::combat::set_player_idle_intention(world, object_id);
        } else if !world
            .objects
            .get_component::<model::Player>(&object_id)
            .is_some_and(model::Player::is_flying)
        {
            crate::game_loop::combat::start_pickup_intent(world, object_id, target);
        }
    } else if world.objects.has_component::<model::Player>(&target) {
        // A player running a private store, clicked while already targeted, opens
        // their store window for the customer (Java `Player.onAction`).
        let already_targeted = is_targeting(world, object_id, target);
        // Java `Player.onActionRequest` tests the sell-buff shop *before* the
        // ordinary store, because a buff seller wears the `PACKAGE_SELL` type
        // and would otherwise open an empty package-sale window.
        if already_targeted
            && target != object_id
            && crate::game_loop::commerce::sell_buffs::on_action(
                world, client_id, object_id, target,
            )
        {
            // handled — the buff menu went out
        } else if already_targeted
            && target != object_id
            && !shift
            && (crate::game_loop::commerce::private_store::sell::is_store_owner(world, target)
                || crate::game_loop::commerce::private_store::buy::is_buy_store_owner(
                    world, target,
                )
                || crate::game_loop::commerce::crafting::is_manufacture_owner(world, target))
        {
            // `PlayerClick`: `if (targetPlayer.isInStoreMode())
            // player.getAI().setIntention(Intention.INTERACT, target)` — the
            // customer walks up first, and `PlayerAI.thinkInteract` opens the
            // store through `Player.doInteract` on arrival
            // (`interact_with_npc`'s player branch).
            crate::game_loop::combat::start_interact_intent(world, object_id, target);
        } else if already_targeted
            && target != object_id
            && !shift
            && is_auto_attackable(world, object_id, target)
        {
            // `PlayerClick`'s second click on a player it may attack: the
            // attack, unless the cursed-weapon level rule forbids it, which
            // leaves only the `ActionFailed` sent below.
            if !cursed_weapon_blocks_attack(world, object_id, target) {
                crate::game_loop::combat::start_attack_intent(world, client_id, object_id, target);
            }
        } else if already_targeted && target != object_id && !shift {
            // `PlayerClick`'s second click on a player it may not attack: an
            // `ActionFailed` "avoids player getting stuck", then
            // `setIntention(FOLLOW, target)`. That ActionFailed stands for
            // the tail one.
            helpers::send_action_failed(world, client_id);
            chat_terminated = true;
            crate::game_loop::combat::start_follow_intent(world, object_id, target);
        } else {
            set_target(world, client_id, object_id, Some(target));
        }
    } else if let Some(npc) = world.objects.get_component::<npc::Npc>(&target) {
        // Java `Npc.canTarget` → `WorldObject.isTargetable` (template flag).
        let targetable = npc.template(&world.data).is_none_or(|t| t.targetable);
        let effect_point = npc
            .template(&world.data)
            .is_some_and(|t| t.type_name == "EffectPoint");
        if effect_point {
            // `EffectPoint.onAction`/`onActionShift`: a symbol totem answers
            // every click, shift and GM included, with `ActionFailed` alone.
            helpers::send_action_failed(world, client_id);
        } else if crate::game_loop::skills::trap::is_trap(world, target)
            || crate::game_loop::npc::decoy::owner_of(world, target).is_some()
        {
            // `TrapClick` / `DecoyClick`: select it, nothing more, whatever
            // the click (a decoy is a `Creature`, not an `Npc`).
            set_target(world, client_id, object_id, Some(target));
        } else if npc
            .template(&world.data)
            .is_some_and(|t| matches!(t.type_name.as_str(), "TerrainObject" | "FlyTerrainObject"))
            && !(shift && helpers::is_gm(world, object_id))
        {
            // `TerrainObject.onAction` / `FlyTerrainObject.onAction`: nothing
            // but an `ActionFailed` — no selection, no talk. Only a GM's
            // shift-click reaches `super.onActionShift`.
            helpers::send_action_failed(world, client_id);
        } else if targetable {
            // `NpcAction.action`: every click on an NPC records it as the
            // player's last folk NPC (bare-bypass origin resolution).
            world
                .objects
                .add_components(&object_id, components::player::LastFolkNpc(target));
            // `Action` case 1 → `Npc.onActionShift` → `NpcActionShift`: a GM
            // always gets the admin `npcinfo.htm` window (whatever
            // `AltGameViewNpc` says), everyone else only the player-facing
            // view, and only when that config is on.
            let is_gm = world
                .objects
                .get_component::<model::Player>(&object_id)
                .is_some_and(|p| p.is_gm(&world.data));
            if shift && is_gm {
                set_target(world, client_id, object_id, Some(target));
                crate::game_loop::admin::npc_info::send_npc_info(
                    world, client_id, object_id, target,
                );
            } else if shift
                && world.cfg.npc.alt_game_view_npc
                // A summon is no `Npc` in Java, and neither is a decoy
                // (`Decoy extends Creature`), so `Action` sends a player's
                // shift-click on either to `onAction(player, false)`.
                && crate::game_loop::servitor::owner_of(world, target).is_none()
                && crate::game_loop::npc::decoy::owner_of(world, target).is_none()
                // `|| obj.isFakePlayer()`: a fake player is never viewed.
                && crate::game_loop::npc::fake_player::info(world, target).is_none()
            {
                // `NpcActionShift`: set the target, then open the info window
                // ("Only show view if NPC is alive").
                set_target(world, client_id, object_id, Some(target));
                if !helpers::is_dead(world, target) {
                    view::send_npc_view(world, client_id, target);
                }
            } else {
                let already_targeted = is_targeting(world, object_id, target);
                // `NpcAction.action(player, target, interact)`: an unselected
                // NPC is selected, and only an **interact** click goes on to
                // attack or talk (`else if (interact)`). A shift-click that
                // misses both `onActionShift` branches lands here through
                // `Action`'s own `obj.onAction(player, false)` — select only,
                // never an attack. So shift is not "an attack that refuses to
                // move"; it is not an attack at all.
                // `SummonClick` opens the owner's status window on any click
                // of the targeted servitor, shift or not (`PetClick` wants
                // an interact click, like every other NPC).
                let own_servitor = crate::game_loop::servitor::owner_of(world, target)
                    == Some(object_id)
                    && !world
                        .objects
                        .has_component::<components::summons::PetOf>(&target);
                // `DecoyClick`: a plain `setTarget` on every click.
                let decoy = crate::game_loop::npc::decoy::owner_of(world, target).is_some();
                // `Guard.onAction`'s `isFakePlayer() && isInCombat()`: the
                // attack intention on any click — the selecting one (ahead of
                // `setTarget`) and a shift-click (`onAction(player, false)`,
                // a fake player is never viewed) included. An interact click
                // on the selected guard talks no more (`interact = false`),
                // which `interact_with_npc`'s guard arm answers with the same
                // attack.
                // The faction arm ahead of it (`FactionSystem.ini`, off on the
                // dist) does the same for a guard of the other side.
                if (!already_targeted || shift)
                    && npc_template(world, target).is_some_and(|t| t.is_guard())
                    && ((crate::game_loop::npc::fake_player::is_fake(world, target)
                        && crate::game_loop::combat::has_attack_stance(world, target))
                        || pvp::faction_guard_hostile(world, object_id, target))
                {
                    crate::game_loop::combat::attack_intent(
                        world, client_id, object_id, target, true,
                    );
                }
                if !already_targeted || decoy {
                    set_target(world, client_id, object_id, Some(target));
                } else if !shift || own_servitor {
                    // `showChatWindow` ends with its own ActionFailed, which
                    // stands for this handler's tail one.
                    chat_terminated = interact_with_npc(world, client_id, object_id, target);
                }
            }
        }
    } else if world
        .objects
        .has_component::<model::static_object::StaticObj>(&target)
    {
        if !is_targeting(world, object_id, target) {
            set_target(world, client_id, object_id, Some(target));
        } else if !shift {
            let near = matches!(
                (
                    maybe_position(world, object_id),
                    maybe_position(world, target),
                ),
                (Some(a), Some(b)) if f64::from(a.x - b.x).hypot(f64::from(a.y - b.y))
                    <= INTERACTION_DISTANCE
            );
            if near {
                read_static_object(world, client_id, target);
            } else {
                crate::game_loop::combat::start_interact_intent(world, object_id, target);
            }
        }
    } else if world.objects.has_component::<model::door::Door>(&target) {
        // `DoorAction.action`: the first click selects the door; a second click
        // (already targeted, non-shift `interact`) engages it when it's auto-
        // attackable — a castle gate during a siege — gated on the 400-unit
        // z-difference Java checks before `AI_INTENTION_ATTACK`; any other
        // door goes to the clan-hall / fortress owner's open-close confirm.
        let already_targeted = is_targeting(world, object_id, target);
        let z_ok = matches!(
            (
                world.objects.get_component::<components::space::Position>(&object_id),
                world.objects.get_component::<components::space::Position>(&target),
            ),
            (Some(a), Some(d)) if (a.z - d.z).abs() < 400
        );
        if !already_targeted {
            set_target(world, client_id, object_id, Some(target));
        } else if !shift {
            if is_auto_attackable(world, object_id, target) {
                // Java `PlayerAction`: a cursed-weapon wielder and anyone under
                // level 21 are mutually untouchable — the newbie can't attack
                // the demon, and the demon can't farm newbies. Java answers
                // with a bare ActionFailed (sent unconditionally at the end of
                // this handler), so the click is simply swallowed.
                if z_ok && !cursed_weapon_blocks_attack(world, object_id, target) {
                    crate::game_loop::combat::start_attack_intent(
                        world, client_id, object_id, target,
                    );
                }
            } else {
                door_click_interact(world, client_id, object_id, target);
            }
        }
    }
    if !chat_terminated {
        helpers::send_action_failed(world, client_id);
    }
}

/// `StaticObjectClick`'s second click within reach: a map or a sign. From
/// afar the player walks there first (`AI_INTENTION_INTERACT`), and reads it
/// on arrival.
pub(crate) fn read_static_object(world: &World, client_id: u32, object_id: i32) {
    let Some(object) = world
        .objects
        .get_component::<model::static_object::StaticObj>(&object_id)
        .and_then(|s| world.data.static_object_data.get(s.static_id))
    else {
        return;
    };
    const CRYSTAL_GOLEM_TOMB: i32 = 24230101;
    match object.kind {
        0 => helpers::send_to_client(
            world,
            client_id,
            server_packets::show_town_map(&object.texture, object.map.0, object.map.1),
        ),
        2 => {
            let page = if object.id == CRYSTAL_GOLEM_TOMB {
                "tomb_of_crystalgolem.htm"
            } else {
                "pvp_signboard.htm"
            };
            // A missing page still opens, saying so (`setHtml("Signboard is
            // missing")`).
            let html = crate::game_loop::helpers::read_htm_for_client(
                world,
                client_id,
                format!("{}data/html/signboard/{page}", world.data.root),
            )
            .unwrap_or_else(|| {
                format!(
                    "<html><body>Signboard is missing:<br>data/html/signboard/{page}</body></html>"
                )
            });
            helpers::send_to_client(
                world,
                client_id,
                server_packets::npc_html_message(object_id, &html),
            );
        }
        _ => {}
    }
}

/// `DoorClick`'s second click on a door nobody may attack: a member of the
/// clan that owns the door's clan hall — or the fortress, for a door opened by
/// skill while no siege runs there — is asked whether to open or close it
/// (`ConfirmDlg` 1140 / 1141, answered in [`answer_door_request`]). From
/// beyond `INTERACTION_DISTANCE` the player walks up first, and the walk's
/// arrival comes back here (`Player.doInteract`).
pub(crate) fn door_click_interact(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    door_oid: i32,
) {
    let Some(door_id) = world
        .objects
        .get_component::<model::door::Door>(&door_oid)
        .map(|d| d.door_id)
    else {
        return;
    };
    // `clan != null`.
    let clan_id = world
        .objects
        .get_component::<model::Player>(&object_id)
        .map_or(0, |p| p.clan_id);
    if clan_id == 0 {
        return;
    }
    // `ClanHallData.getClanHallByDoorId(door.getId())`, owned by the clan.
    let hall_owner = world
        .clan_halls
        .values()
        .find(|h| h.doors.contains(&door_id))
        .is_some_and(|h| h.owner_id == clan_id);
    // `door.getFort()` (the fortress whose siege zone holds the door), owned
    // by the clan, the door `isOpenableBySkill()`, and no siege running.
    let fort_owner = !hall_owner
        && (|| {
            let pos = world
                .objects
                .get_component::<components::space::Position>(&door_oid)?;
            let fort_id = world.data.zone_data.siege_fort_at(pos.x, pos.y, pos.z)?;
            let owner = world.forts.get(&fort_id)?.owner_id;
            let by_skill = world
                .data
                .door_data
                .get(door_id)
                .is_some_and(|t| t.open_method == data::door_data::DoorOpenMethod::BySkill);
            Some(
                owner == clan_id
                    && by_skill
                    && !crate::game_loop::fort::is_under_siege(world, fort_id),
            )
        })()
        .unwrap_or(false);
    if !hall_owner && !fort_owner {
        return;
    }
    if !crate::game_loop::space::distance::within_2d(
        world,
        object_id,
        door_oid,
        INTERACTION_DISTANCE,
    ) {
        crate::game_loop::combat::start_interact_intent(world, object_id, door_oid);
        return;
    }
    // `player.addScript(new DoorRequestHolder(door))`, then the question that
    // fits the door's state.
    world
        .objects
        .add_components(&object_id, components::player::DoorRequest(door_oid));
    let sm = if crate::game_loop::npc::doors::door_open_state(world, door_oid, door_id) {
        server_packets::sm_ids::WOULD_YOU_LIKE_TO_CLOSE_THE_GATE
    } else {
        server_packets::sm_ids::WOULD_YOU_LIKE_TO_OPEN_THE_GATE
    };
    helpers::send_to_client(
        world,
        client_id,
        server_packets::confirm_dlg_with(i32::from(sm), &[], 0, 0),
    );
}

/// `DlgAnswer` on `WOULD_YOU_LIKE_TO_OPEN_THE_GATE` / `_CLOSE_THE_GATE`: the
/// pending door request is taken, and a yes opens (or closes) the door if it
/// is still the player's target. The message id alone decides open or close,
/// as in Java. Always claims the answer.
pub(crate) fn answer_door_request(
    world: &mut World,
    object_id: i32,
    open: bool,
    yes: bool,
) -> bool {
    let request = world
        .objects
        .remove_component::<components::player::DoorRequest>(&object_id);
    if let Some(components::player::DoorRequest(door_oid)) = request
        && yes
        && current(world, object_id) == Some(door_oid)
    {
        if open {
            crate::game_loop::npc::doors::open_door(world, door_oid);
        } else {
            crate::game_loop::npc::doors::close_door(world, door_oid);
        }
    }
    true
}

/// Port of `clientpackets/RequestTargetCanceld.runImpl`: a taunt-locked
/// player is refused with "Failed to remove enmity." and nothing else;
/// otherwise clear a queued skill (`setQueuedSkill(null, …)`), abort every
/// running cast (Java `abortAllSkillCasters`: no `canAbortCast` gate, so a
/// launched cast stops too, and regardless of the `targetLost` flag), then
/// clear the target if `targetLost`, and on an airship tell everyone the
/// target is dropped.
///
/// The client sends this packet on a plain target *switch* too, not just
/// Esc — Java's handler never touches the AI intention, so a walk-to-cast
/// must survive it (`thinkCast` drives the intention's snapshotted cast
/// target, not the player's current one). Only the attack loop ends, and
/// only when the target is actually cleared: Java's `thinkAttack` follows
/// the *current* target, which `setTarget(null)` just removed — our `Attack`
/// intent snapshots the target, so drop it explicitly to match.
pub(crate) fn handle_request_target_canceld(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::combat::RequestTargetCanceld::read(body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    // `if (player.isLockedTarget())`: no ActionFailed, the target stays.
    if world
        .objects
        .has_component::<components::combat::LockedTarget>(&object_id)
    {
        helpers::send_sm_to_client(
            world,
            client_id,
            server_packets::sm_ids::FAILED_TO_REMOVE_ENMITY,
            &[],
        );
        return;
    }
    if matches!(
        world
            .objects
            .get_component::<components::combat::QueuedAction>(&object_id),
        Some(components::combat::QueuedAction::Skill { .. })
    ) {
        world
            .objects
            .remove_component::<components::combat::QueuedAction>(&object_id);
    }
    abort_all_skill_casters(world, object_id);
    if pkt.target_lost {
        drop_target(world, client_id, object_id);
    }
    // `if (player.isInAirShip()) broadcastPacket(new TargetUnselected(player))`.
    if crate::game_loop::space::airships::in_air_ship(world, object_id)
        && let Some(p) = crate::game_loop::space::position::maybe_position(world, object_id)
    {
        crate::game_loop::net::broadcast::broadcast_including_self(
            world,
            object_id,
            &network::server_packets::target_unselected(object_id, p.x, p.y, p.z),
        );
    }
}

/// `setTarget(null)` for the target-cancel request; it also ends an attack
/// loop on the old target.
fn drop_target(world: &mut World, client_id: u32, object_id: i32) {
    if matches!(
        world
            .objects
            .get_component::<components::combat::Intent>(&object_id),
        Some(components::combat::Intent(
            data::model::PlayerIntent::Attack { .. }
        ))
    ) {
        world
            .objects
            .remove_component::<components::combat::Intent>(&object_id);
    }
    set_target(world, client_id, object_id, None);
}

/// What `set_target` needs to know about a prospective target, whichever
/// world registry it lives in.
struct TargetInfo {
    z: i32,
    max_hp: i32,
    cur_hp: i32,
    /// `MyTargetSelected` color: level diff for auto-attackable targets.
    color: i16,
    heading: i32,
    x: i32,
    y: i32,
}

fn target_info(
    world: &World,
    viewer_oid: i32,
    viewer_level: i32,
    target_id: i32,
) -> Option<TargetInfo> {
    if let Some(target) = world.objects.get_component::<model::Player>(&target_id) {
        let pos = world
            .objects
            .get_component::<components::space::Position>(&target_id)?;
        let vitals = world
            .objects
            .get_component::<components::stats::Vitals>(&target_id)?;
        // `MyTargetSelected`: `target.isAutoAttackable(player) ?
        // (player.getLevel() - target.getLevel()) : 0`, players included.
        let color = if crate::game_loop::combat::pvp::is_player_auto_attackable(
            world, viewer_oid, target_id,
        ) {
            (viewer_level - target.level) as i16
        } else {
            0
        };
        return Some(TargetInfo {
            z: pos.z,
            max_hp: vitals.max_hp,
            cur_hp: vitals.cur_hp as i32,
            color,
            heading: pos.heading,
            x: pos.x,
            y: pos.y,
        });
    }
    if let Some(door) = world.objects.get_component::<model::door::Door>(&target_id) {
        // Doors validate-location and show an HP bar like NPCs (the siege attack
        // gate lives in the attack path, not here).
        let pos = world
            .objects
            .get_component::<components::space::Position>(&target_id)?;
        // `Door.getMaxHp()`, the castle upgrade included.
        let max_hp = crate::game_loop::npc::doors::door_max_hp(world, door);
        return Some(TargetInfo {
            z: pos.z,
            max_hp,
            cur_hp: door.current_hp,
            // `MyTargetSelected`: the level gap when `Door.isAutoAttackable`
            // (a siege gate); a door's level is its template's `level`, which
            // no door of `DoorData.xml` sets (0).
            color: if is_auto_attackable(world, viewer_oid, target_id) {
                viewer_level as i16
            } else {
                0
            },
            heading: pos.heading,
            x: pos.x,
            y: pos.y,
        });
    }
    // A static object is a creature of one hit point that nothing touches.
    if world
        .objects
        .has_component::<model::static_object::StaticObj>(&target_id)
    {
        let pos = world
            .objects
            .get_component::<components::space::Position>(&target_id)?;
        return Some(TargetInfo {
            z: pos.z,
            max_hp: 1,
            cur_hp: 1,
            color: 0,
            heading: pos.heading,
            x: pos.x,
            y: pos.y,
        });
    }
    let npc = world.objects.get_component::<npc::Npc>(&target_id)?;
    let pos = world
        .objects
        .get_component::<components::space::Position>(&target_id)?;
    let vitals = world
        .objects
        .get_component::<components::stats::Vitals>(&target_id)?;
    let t = npc.template(&world.data)?;
    Some(TargetInfo {
        z: pos.z,
        max_hp: vitals.max_hp,
        cur_hp: vitals.cur_hp as i32,
        color: if is_auto_attackable(world, viewer_oid, target_id) {
            (viewer_level - t.level) as i16
        } else {
            0
        },
        heading: pos.heading,
        x: pos.x,
        y: pos.y,
    })
}

/// Port of `Player.setTarget`'s core over players and NPCs (vehicles are not
/// targetable objects here). Same-target re-click is handled by the caller
/// (`handle_action` routes it to the interact path for NPCs; for players
/// Java only re-sends `ValidateLocation`, which we skip).
pub(crate) fn set_target(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    new_target: Option<i32>,
) {
    let Some(player) = world.objects.get_component::<model::Player>(&object_id) else {
        return;
    };
    let previous = current(world, object_id);
    let viewer_level = player.level;

    let Some(ppos) = maybe_position(world, object_id) else {
        return;
    };
    // "Prevents /target exploiting": a target more than 3000 away in Z is
    // dropped, unless it is a member of the player's own party
    // (`!isInParty && (Math.abs(newTarget.getZ() - getZ()) > 3000)`).
    let new_target = new_target.filter(|&t| {
        let party_member = t != object_id
            && world.objects.has_component::<model::Player>(&t)
            && crate::game_loop::party::same_party(world, object_id, t);
        target_info(world, object_id, viewer_level, t)
            .is_some_and(|i| party_member || (i.z - ppos.z).abs() <= 3000)
    });
    if previous == new_target {
        // "no target change?": Java still validates the target's location.
        if let Some(t) = new_target.filter(|&t| t != object_id)
            && let Some(info) = target_info(world, object_id, viewer_level, t)
        {
            helpers::send_to_client(
                world,
                client_id,
                server_packets::validate_location(t, info.x, info.y, info.z, info.heading),
            );
        }
        return;
    }

    let (px, py, pz) = (ppos.x, ppos.y, ppos.z);
    if let Some(t) = new_target {
        let Some(info) = target_info(world, object_id, viewer_level, t) else {
            return;
        };
        // `if (newTarget.getObjectId() != getObjectId()) sendPacket(new
        // ValidateLocation(target))`: any creature but oneself.
        if t != object_id {
            helpers::send_to_client(
                world,
                client_id,
                server_packets::validate_location(t, info.x, info.y, info.z, info.heading),
            );
        }
        helpers::send_to_client(
            world,
            client_id,
            server_packets::my_target_selected(t, info.color),
        );
        helpers::send_to_client(
            world,
            client_id,
            server_packets::status_update(
                t,
                helpers::is_playable(world, t),
                0,
                &[
                    (server_packets::status_update_type::MAX_HP, info.max_hp),
                    (server_packets::status_update_type::CUR_HP, info.cur_hp),
                ],
            ),
        );
        broadcast::broadcast_to_others(
            world,
            object_id,
            &server_packets::target_selected(object_id, t, px, py, pz),
        );
        // "Send buffs": `ExAbnormalStatusUpdateFromTarget(target)` on every
        // select, an empty one included — it is what clears the previous
        // target's buff row from the target window.
        let now = world.tick;
        let empty = components::skills::Buffs::default();
        let buffs = world
            .objects
            .get_component::<components::skills::Buffs>(&t)
            .unwrap_or(&empty);
        helpers::send_to_client(
            world,
            client_id,
            network::enter_world::ex_abnormal_status_update_from_target(
                t,
                buffs,
                &world.data.skill_data,
                now,
            ),
        );
    } else {
        // Java's clear path uses broadcastPacket(includeSelf=true): the
        // deselecting client must get TargetUnselected too, or its UI keeps
        // the target locked.
        let pkt = server_packets::target_unselected(object_id, px, py, pz);
        helpers::send_to_client(world, client_id, pkt.clone());
        broadcast::broadcast_to_others(world, object_id, &pkt);
    }

    set_ref(world, object_id, new_target);
}

/// Server-initiated `Player.setTarget(null)` (target left the 3×3 visibility
/// block, logged out, …): clear `TargetRef` and broadcast `TargetUnselected`
/// **including the holder's own client** — Java's `broadcastPacket` defaults
/// to includeSelf, and the self-directed copy is load-bearing: our client
/// keeps a deleted object id locked as its selection, so the ground ring
/// re-attaches when the same id comes back via `NpcInfo`/`CharInfo`. Callers
/// must invoke this *before* sending the target's `DeleteObject`, matching
/// Java `World.switchRegion` (`setTarget(null)` runs first).
pub(crate) fn drop_target_notify(world: &mut World, holder_object_id: i32) {
    // An item target counts: Java's `getTarget() != null`.
    if current(world, holder_object_id).is_none()
        && !world
            .objects
            .has_component::<components::combat::ItemTargetRef>(&holder_object_id)
    {
        return;
    }
    set_ref(world, holder_object_id, None);
    let Some(pos) = maybe_position(world, holder_object_id) else {
        return;
    };
    let pkt = server_packets::target_unselected(holder_object_id, pos.x, pos.y, pos.z);
    helpers::send_to_player(world, holder_object_id, pkt.clone());
    broadcast::broadcast_to_others(world, holder_object_id, &pkt);
}

/// Every player holding `object_id` as their target. A ground item held as
/// the target sits in `ItemTargetRef` instead, and counts the same (Java's
/// `getTarget() == object`).
pub(crate) fn players_targeting(world: &mut World, object_id: i32) -> Vec<i32> {
    let mut holders: Vec<i32> = Vec::new();
    world.objects.for_each_mut::<(
        &model::Player,
        Option<&components::combat::TargetRef>,
        Option<&components::combat::ItemTargetRef>,
    )>(|(p, t, item)| {
        if t.is_some_and(|t| t.0 == Some(object_id)) || item.is_some_and(|i| i.0 == object_id) {
            holders.push(p.object_id);
        }
    });
    holders
}

/// Release every player holding `object_id` as their target, wherever they
/// stand, each through [`drop_target_notify`] so the holder and its
/// neighbours both see the `TargetUnselected`. The object itself is skipped
/// — Java walks the *other* objects, which matters for a self-targeted GM
/// going invisible (`WorldObject.setInvisible`).
///
/// Call this *before* broadcasting the object's `DeleteObject`, per
/// [`drop_target_notify`]'s contract. Shared by `//invis`, `Untargetable`
/// and `npc.setTargetable(false)`; an object leaving the world goes through
/// [`release_target_holders_around`].
pub(crate) fn release_target_holders(world: &mut World, object_id: i32) -> Vec<i32> {
    let mut holders = players_targeting(world, object_id);
    holders.retain(|&h| h != object_id);
    for &holder_oid in &holders {
        drop_target_notify(world, holder_oid);
    }
    holders
}

/// [`release_target_holders`] for an object leaving the world
/// (`World.removeVisibleObject(object, oldRegion)`): only a holder in a
/// region around `view_region` is released (`setTarget(null)` runs in
/// `oldRegion.getSurroundingRegions()` alone); one farther away keeps the
/// gone object selected. A holder outside the region index (no `RegionCell`)
/// counts as around, as in [`crate::game_loop::combat::players_forget_object`].
pub(crate) fn release_target_holders_around(
    world: &mut World,
    object_id: i32,
    view_region: data::model::region::RegionKey,
) -> Vec<i32> {
    let mut holders = players_targeting(world, object_id);
    holders.retain(|&h| {
        h != object_id
            && crate::game_loop::space::position::region_cell_of(world, h)
                .is_none_or(|r| data::model::region::regions_adjacent(view_region, r))
    });
    for &holder_oid in &holders {
        drop_target_notify(world, holder_oid);
    }
    holders
}

/// The `NpcAction` interact branch (second click on the current NPC target):
/// monsters start the auto-attack loop (G9); everything else in interaction
/// range opens its chat window (`Npc.showChatWindow`). Out of range, the
/// player walks in first (`combat::start_interact_intent`, Java's
/// `AI_INTENTION_INTERACT`) and this function is re-entered on arrival —
/// matching Java's `Player.doInteract` re-dispatching `onAction`.
pub(crate) fn interact_with_npc(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    npc_object_id: i32,
) -> bool {
    if world
        .objects
        .get_component::<model::Player>(&object_id)
        .is_none()
    {
        return false;
    }
    // `PetClick`/`SummonClick`: the owner interacting with their **own**
    // summon never reaches the NPC talk/attack flow — Java shows the status
    // window (`PetStatusShow`) and fires `ON_PLAYER_SUMMON_TALK`, whose only
    // listener on this dist is the Sin Eater's grumbling.
    if crate::game_loop::servitor::owner_of(world, npc_object_id) == Some(object_id) {
        let is_pet = world
            .objects
            .has_component::<components::summons::PetOf>(&npc_object_id);
        // `PetClick`: beyond 150 the owner walks up first
        // (`Intention.INTERACT`), which re-enters here on arrival.
        // `SummonClick` has no range check.
        if is_pet
            && !crate::game_loop::space::distance::within_2d(world, object_id, npc_object_id, 150.0)
        {
            crate::game_loop::combat::start_interact_intent(world, object_id, npc_object_id);
            return false;
        }
        let summon_type = i32::from(crate::game_loop::servitor::summon_type(
            world,
            npc_object_id,
        ));
        helpers::send_to_client(
            world,
            client_id,
            server_packets::pet_status_show(summon_type, npc_object_id),
        );
        crate::game_loop::space::position::requests::update_not_move_until(world, object_id);
        // Only `SummonClick` follows it with an `ActionFailed`.
        if !is_pet {
            helpers::send_action_failed(world, client_id);
        }
        (world.script_hooks.on_summon_talk)(world, npc_object_id);
        return false;
    }
    // `PetClick`/`SummonClick` on **someone else's** summon: a summon is no
    // `Npc` in Java, so it never talks. It is attacked when its owner may be
    // (`Summon.isAutoAttackable`); otherwise a pet beyond 150 is walked up
    // to and a near one does nothing, and a servitor gets an `ActionFailed`
    // and is followed (`setIntention(FOLLOW, target)`).
    if let Some(owner) = crate::game_loop::servitor::owner_of(world, npc_object_id) {
        let is_pet = world
            .objects
            .has_component::<components::summons::PetOf>(&npc_object_id);
        if pvp::is_player_auto_attackable(world, object_id, owner) {
            crate::game_loop::combat::start_attack_intent(
                world,
                client_id,
                object_id,
                npc_object_id,
            );
        } else if is_pet {
            if !crate::game_loop::space::distance::within_2d(world, object_id, npc_object_id, 150.0)
            {
                crate::game_loop::combat::start_interact_intent(world, object_id, npc_object_id);
            } else {
                crate::game_loop::space::position::requests::update_not_move_until(
                    world, object_id,
                );
            }
        } else {
            helpers::send_action_failed(world, client_id);
            if crate::game_loop::space::distance::within_2d(world, object_id, npc_object_id, 150.0)
            {
                crate::game_loop::space::position::requests::update_not_move_until(
                    world, object_id,
                );
            }
            crate::game_loop::combat::start_follow_intent(world, object_id, npc_object_id);
        }
        return false;
    }
    // `Player.doInteract` on a player (the arrival of the walk a click on a
    // store owner starts): an `ActionFailed`, then the window of whichever
    // store they keep — `PrivateStoreListSell` for SELL and PACKAGE_SELL,
    // `PrivateStoreListBuy` for BUY, `RecipeShopSellList` for MANUFACTURE.
    if world.objects.has_component::<model::Player>(&npc_object_id) {
        helpers::send_action_failed(world, client_id);
        if crate::game_loop::commerce::private_store::sell::is_store_owner(world, npc_object_id) {
            crate::game_loop::commerce::private_store::sell::open_buyer_view(
                world,
                client_id,
                object_id,
                npc_object_id,
            );
        } else if crate::game_loop::commerce::private_store::buy::is_buy_store_owner(
            world,
            npc_object_id,
        ) {
            // A buy store reads the other way round: the clicker is the seller.
            crate::game_loop::commerce::private_store::buy::open_seller_view(
                world,
                client_id,
                object_id,
                npc_object_id,
            );
        } else if crate::game_loop::commerce::crafting::is_manufacture_owner(world, npc_object_id) {
            crate::game_loop::commerce::crafting::open_sell_list(
                world,
                client_id,
                object_id,
                npc_object_id,
            );
        }
        return false;
    }
    let Some(npc) = world.objects.get_component::<npc::Npc>(&npc_object_id) else {
        return false;
    };
    let Some(t) = npc.template(&world.data) else {
        return false;
    };
    // `Block.onAction`: a block is only ever selected; the second click does
    // nothing.
    if t.type_name == "Block" {
        helpers::send_action_failed(world, client_id);
        return false;
    }
    // `TamedBeast.onAction` / `SiegeFlag.onAction`: the second click attacks
    // when the beast (the flag) is auto-attackable and within 100 in height,
    // otherwise it is an `ActionFailed` — neither ever talks.
    if matches!(t.type_name.as_str(), "TamedBeast" | "SiegeFlag") {
        let z_ok = matches!(
            (
                maybe_position(world, object_id),
                maybe_position(world, npc_object_id),
            ),
            (Some(a), Some(b)) if (a.z - b.z).abs() < 100
        );
        if z_ok && is_auto_attackable(world, object_id, npc_object_id) {
            crate::game_loop::combat::start_attack_intent(
                world,
                client_id,
                object_id,
                npc_object_id,
            );
        } else {
            helpers::send_action_failed(world, client_id);
        }
        return false;
    }
    // `Tower.onAction`: the second click attacks when the tower is open to
    // the player, within 100 in height and in sight; a tower never talks.
    if matches!(t.type_name.as_str(), "ControlTower" | "FlameTower") {
        if let (Some(p), Some(n)) = (
            maybe_position(world, object_id),
            maybe_position(world, npc_object_id),
        ) && (p.z - n.z).abs() < 100
            && is_auto_attackable(world, object_id, npc_object_id)
            && crate::game_loop::space::position::can_see_object(
                world,
                object_id,
                &p,
                npc_object_id,
                &n,
            )
        {
            crate::game_loop::combat::start_attack_intent(
                world,
                client_id,
                object_id,
                npc_object_id,
            );
        }
        helpers::send_action_failed(world, client_id);
        return false;
    }
    // `ArtefactClick`: no attack and no talk — out of reach the player walks
    // up, and that is all.
    if t.type_name == "Artefact" {
        if !can_interact(world, object_id, npc_object_id) {
            crate::game_loop::combat::start_interact_intent(world, object_id, npc_object_id);
        }
        return false;
    }
    // `Defender.onAction` (a fortress commander's too): the second click
    // attacks when the guard is open to the player, standing and within 600 in
    // height; otherwise the player walks up, and that is all — a siege guard
    // never talks. The port attacked at any height and opened a chat window.
    if model::npc::is_defender_type(&t.type_name) {
        let z_ok = matches!(
            (
                maybe_position(world, object_id),
                maybe_position(world, npc_object_id),
            ),
            (Some(a), Some(b)) if (a.z - b.z).abs() < 600
        );
        let attackable = is_auto_attackable(world, object_id, npc_object_id);
        if attackable && z_ok && !helpers::is_alike_dead(world, npc_object_id) {
            crate::game_loop::combat::start_attack_intent(
                world,
                client_id,
                object_id,
                npc_object_id,
            );
        }
        if !attackable && !can_interact(world, object_id, npc_object_id) {
            crate::game_loop::combat::start_interact_intent(world, object_id, npc_object_id);
        }
        helpers::send_action_failed(world, client_id);
        return false;
    }
    // Everything below hands `world` out mutably, so take what we need off the
    // template first.
    let npc_id = t.id;
    // `Guard.onAction`: a player on the guard's aggro list (one who struck it)
    // is attacked on the second click rather than talked to.
    // A fake player guard fighting anyone is attacked the same way
    // (`isFakePlayer() && isInCombat()`).
    let guard_hates_clicker = t.is_guard()
        && (world
            .objects
            .get_component::<npc::AggroList>(&npc_object_id)
            .is_some_and(|a| a.0.contains_key(&object_id))
            || (crate::game_loop::npc::fake_player::is_fake(world, npc_object_id)
                && crate::game_loop::combat::has_attack_stance(world, npc_object_id)));
    // `NpcClick`: `isAutoAttackable(player) && !isAlikeDead()` attacks — a
    // monster, a siege guard to an attacker, a siege tower or flag while its
    // siege runs. An auto-attackable corpse gets nothing at all.
    if is_auto_attackable(world, object_id, npc_object_id) {
        if !helpers::is_alike_dead(world, npc_object_id) {
            // No dontMove for melee: Java's `onAction` path has no shift
            // to carry (case 1 goes to `onActionShift`), and `AttackRequest`
            // reads its shift byte only to discard it.
            crate::game_loop::combat::start_attack_intent(
                world,
                client_id,
                object_id,
                npc_object_id,
            );
        }
        return false;
    }
    if guard_hates_clicker {
        crate::game_loop::combat::attack_intent(world, client_id, object_id, npc_object_id, true);
        return false;
    }
    if !can_interact(world, object_id, npc_object_id) {
        crate::game_loop::combat::start_interact_intent(world, object_id, npc_object_id);
        return false;
    }
    // `player.sendPacket(new MoveToPawn(player, npc, 100))` turns the player
    // to the NPC, except at the Mystic Tavern globe and while seated.
    if npc_id != 34200
        && !crate::game_loop::character::sit_stand::is_sitting(world, object_id)
        && let (Some(p), Some(n)) = (
            maybe_position(world, object_id),
            maybe_position(world, npc_object_id),
        )
    {
        helpers::send_to_client(
            world,
            client_id,
            server_packets::move_to_pawn(
                object_id,
                npc_object_id,
                100,
                p.x,
                p.y,
                p.z,
                n.x,
                n.y,
                n.z,
            ),
        );
        crate::game_loop::npc::ai::animate_on_talk(world, npc_object_id);
    }
    // `isMoving()` on both sides, so a path search still out counts. A
    // player still moving inside the interaction distance gets
    // `setIntention(ACTIVE)`, which for a player is IDLE: the follow, the
    // intention and a held-back move go, and the walk stops.
    if crate::game_loop::space::position::is_moving(world, object_id) {
        crate::game_loop::combat::set_player_idle_intention(world, object_id);
    }
    // Talking to a moving NPC is `player.stopMove(null)`: unconditional, so a
    // standing player's `StopMove` goes out too, and `_move = null` drops a
    // search still out.
    if crate::game_loop::space::position::is_moving(world, npc_object_id) {
        world
            .objects
            .remove_component::<components::space::PathWait>(&object_id);
        crate::game_loop::space::position::stop_move_at(world, object_id, None);
    }
    if world.quests.has_start_npc(npc_id) {
        world
            .objects
            .add_components(&object_id, components::player::LastQuestNpc(npc_object_id));
    }
    // `NpcAction`: an `ON_NPC_FIRST_TALK` listener replaces the chat window
    // outright. The check sits *before* `showChatWindow` in Java, so it also
    // fires for a non-talkable NPC (where `showChatWindow` would have bailed).
    let shown = !crate::game_loop::quests::notify_first_talk(
        world,
        client_id,
        object_id,
        npc_object_id,
        npc_id,
    ) && show_chat_window(world, client_id, npc_object_id, 0);
    // `if (PLAYER_MOVEMENT_BLOCK_TIME > 0) player.updateNotMoveUntil()`.
    if world.cfg.character.player_movement_block_time_ms > 0 {
        crate::game_loop::space::position::requests::update_not_move_until(world, object_id);
    }
    // `if (npc.isFakePlayer() && GeoEngine.canSeeTarget(player, npc))
    // player.getAI().setIntention(FOLLOW, npc)`: talking to a fake player
    // walks after it.
    if crate::game_loop::npc::fake_player::is_fake(world, npc_object_id)
        && let (Some(from), Some(to)) = (
            maybe_position(world, object_id),
            maybe_position(world, npc_object_id),
        )
        && crate::game_loop::space::position::can_see_object(
            world,
            object_id,
            &from,
            npc_object_id,
            &to,
        )
    {
        crate::game_loop::combat::start_follow_intent(world, object_id, npc_object_id);
    }
    shown
}

/// Port of `Npc.showChatWindow(player, value)`: send the NPC dialog page
/// `value` (0 = the NPC's landing page, N = the `<id>-<N>.htm` follow-up that
/// the `Chat N` bypass buttons walk to). Java also gates PK players out of
/// merchant/teleporter/warehouse dialogs via the `-pk.htm` pages
/// (`showPkDenyChatWindow`).
///
/// Returns whether it ended with Java's `ActionFailed`: after the page, after
/// a `-pk.htm` refusal and for a non-talkable NPC — not on the castle
/// gatekeeper and broadcasting tower overrides, nor on the pages Java skips.
pub(crate) fn show_chat_window(
    world: &mut World,
    client_id: u32,
    npc_object_id: i32,
    value: i32,
) -> bool {
    let Some(npc) = world.objects.get_component::<npc::Npc>(&npc_object_id) else {
        return false;
    };
    let Some(t) = npc.template(&world.data) else {
        return false;
    };
    let talkable = world
        .objects
        .get_component::<npc::Talkable>(&npc_object_id)
        .map_or(t.talkable, |own| own.0);
    if !talkable {
        helpers::send_action_failed(world, client_id);
        return true;
    }
    if crate::game_loop::fort::console::show_window(world, client_id, npc_object_id, value) {
        return false;
    }
    // `showChatWindow`'s reputation gate, before anything else it does. Java
    // writes it as an `if / else if` chain over the config-and-type pairs, but
    // an NPC has exactly one type, so a match over the type is the same thing
    // and says so more plainly.
    let viewer_oid = match world.clients.get(&client_id) {
        Some(crate::game_loop::session::ClientSession::InGame(s)) => s.player_object_id(),
        _ => 0,
    };
    let reputation = world
        .objects
        .get_component::<model::Player>(&viewer_oid)
        .map_or(0, |p| p.reputation);
    if reputation < 0 {
        let cfg = &world.cfg.character;
        let denied_dir = match t.type_name.as_str() {
            "Merchant" if !cfg.alt_karma_player_can_shop => Some("merchant"),
            "Teleporter" if !cfg.alt_karma_player_can_use_gk => Some("teleporter"),
            "Warehouse" if !cfg.alt_karma_player_can_use_warehouse => Some("warehouse"),
            "Fisherman" if !cfg.alt_karma_player_can_shop => Some("fisherman"),
            _ => None,
        };
        // `showPkDenyChatWindow` returns false when the page is absent, and
        // Java then falls through to the ordinary dialog — so a criminal is
        // refused only at the NPCs the datapack wrote a refusal for.
        if let Some(dir) = denied_dir
            && let Some(html) = crate::game_loop::helpers::read_htm_for_client(
                world,
                client_id,
                format!("{}data/html/{dir}/{}-pk.htm", world.data.root, t.id),
            )
        {
            let html = html.replace("%objectId%", &npc_object_id.to_string());
            helpers::send_to_client(
                world,
                client_id,
                server_packets::npc_html_message(npc_object_id, &html),
            );
            helpers::send_action_failed(world, client_id);
            return true;
        }
    }
    // Java bails on the landing page of an `Auctioneer`, and on the id ranges
    // that belong to NPCs driven entirely by their own script windows.
    if (t.type_name == "Auctioneer" && value == 0)
        || matches!(t.id, 31093..=31094 | 31172..=31201 | 31239..=31254)
    {
        return false;
    }
    // `Teleporter.showChatWindow`: a gatekeeper standing on castle ground has
    // three landing pages — the owner clan's, the "busy" page while that
    // castle's siege runs, and the "no" page for everyone else.
    if t.type_name == "Teleporter"
        && value == 0
        && let Some(file) = teleporter::castle_landing_page(world, npc_object_id, viewer_oid)
    {
        teleporter::send_teleporter_html(world, client_id, npc_object_id, &file);
        return false;
    }
    // `Teleporter.getHtmlPath`: on the landing page, a gatekeeper of a basic
    // mission the player is on recommends that quest instead.
    if t.type_name == "Teleporter"
        && value == 0
        && let Some(page) = teleporter::quest_recommendation_page(world, t.id, viewer_oid)
    {
        // `getHtmlPath` inside `Npc.showChatWindow`, so the tail follows.
        teleporter::send_teleporter_html(world, client_id, npc_object_id, &format!("{page}.htm"));
        helpers::send_action_failed(world, client_id);
        return true;
    }
    if t.type_name == "BroadcastingTower" {
        let page =
            crate::game_loop::space::observation::tower_page(world, npc_object_id, t.id, value);
        let html = crate::game_loop::helpers::read_htm_for_client(
            world,
            client_id,
            format!("{}data/html/{page}", world.data.root),
        )
        .unwrap_or_else(|| "<html><body>My Text is missing:<br></body></html>".to_string())
        .replace("%objectId%", &npc_object_id.to_string());
        helpers::send_to_client(
            world,
            client_id,
            server_packets::npc_html_message(npc_object_id, &html),
        );
        return false;
    }
    let html = load_chat_window_html(world, client_id, &t.type_name, t.id, value)
        .unwrap_or_else(|| "<html><body>My Text is missing:<br></body></html>".to_string())
        .replace("%objectId%", &npc_object_id.to_string())
        .replace("%npcname%", &t.name);
    helpers::send_to_client(
        world,
        client_id,
        server_packets::npc_html_message(npc_object_id, &html),
    );
    // "Send a Server->Client ActionFailed to the Player in order to avoid
    // that the client wait another packet".
    helpers::send_action_failed(world, client_id);
    true
}

/// `getHtmlPath` across the instance classes this slice can meet: each
/// subclass roots its dialogs in its own `data/html/<dir>/` (no fallback —
/// Java shows the "text is missing" stub); plain `Folk`/`Npc` use
/// `data/html/default/` falling back to `npcdefault.htm`. Page `value` picks
/// `<id>.htm` (0) or `<id>-<value>.htm`. Read through `HtmCache`
/// ([`data::htm_cache`]), so with the eager cache a missing page costs a
/// map lookup, not a disk probe.
fn load_chat_window_html(
    world: &World,
    client_id: u32,
    type_name: &str,
    npc_id: i32,
    value: i32,
) -> Option<String> {
    let root = &world.data.root;
    let pom = if value == 0 {
        npc_id.to_string()
    } else {
        format!("{npc_id}-{value}")
    };
    let read = |p: String| crate::game_loop::helpers::read_htm_for_client(world, client_id, p);
    match type_name {
        "KrateisCubeManager" | "KrateisMatchManager" => {
            let page = crate::game_loop::events::krateis_cube::page(npc_id, value);
            return read(format!("{root}data/html/{page}"));
        }
        "UCManager" | "UCHelper" => {
            let page = crate::game_loop::events::underground_coliseum::page(npc_id, value);
            return read(format!("{root}data/html/{page}"));
        }
        _ => {}
    }
    let dir = match type_name {
        "Merchant" => Some("merchant"),
        "Fisherman" => Some("fisherman"),
        "Teleporter" => Some("teleporter"),
        "Warehouse" => Some("warehouse"),
        "Guard" => Some("guard"),
        "PetManager" => Some("petmanager"),
        "VillageMaster" => Some("villagemaster"),
        _ => None,
    };
    match dir {
        Some(dir) => read(format!("{root}data/html/{dir}/{pom}.htm")),
        None => read(format!("{root}data/html/default/{pom}.htm"))
            .or_else(|| read(format!("{root}data/html/npcdefault.htm"))),
    }
}

/// The object id this creature currently has selected, if any.
pub(crate) fn current(world: &World, object_id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<components::combat::TargetRef>(&object_id)
        .and_then(|t| t.0)
}

/// Raw `TargetRef` write with no client notification — Java's bare
/// `_target = …` field assignment. Callers that must tell the client use
/// [`set_target`] / [`drop_target_notify`] instead.
pub(in crate::game_loop) fn set_ref(world: &mut World, object_id: i32, new_target: Option<i32>) {
    world
        .objects
        .remove_component::<components::combat::ItemTargetRef>(&object_id);
    if let Some(t) = world
        .objects
        .get_component_mut::<components::combat::TargetRef>(&object_id)
    {
        t.0 = new_target;
    }
}

/// The current target, but only when it is a player — Java's
/// `target == null || !target.isPlayer()` guard in one call.
pub(crate) fn current_player(world: &World, object_id: i32) -> Option<i32> {
    current(world, object_id).filter(|oid| world.objects.has_component::<model::Player>(oid))
}

/// The current target, but only when it is an NPC.
pub(crate) fn current_npc(world: &World, object_id: i32) -> Option<i32> {
    current(world, object_id).filter(|oid| world.objects.has_component::<npc::Npc>(oid))
}

/// `RequestTargetActionMenu`: target a visible object the player could attack
/// (the client's "next target" menu). The first visible object with that id
/// decides; none sends `ActionFailed`.
pub(crate) fn handle_request_target_action_menu(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(target) = commons::network::PacketReader::new(body).read_i32() else {
        return;
    };
    if crate::game_loop::skills::abnormal::is_targeting_disabled(world, player) {
        helpers::send_action_failed(world, client_id);
        return;
    }
    let Some(cell) = crate::game_loop::space::position::region_cell_of(world, player) else {
        return;
    };
    // `getVisibleObjects(player, WorldObject.class)`: a siege door is in the
    // scan too (its `isAutoAttackable` is the siege's answer).
    let visible = target != player
        && (world
            .players_visible_from(cell)
            .chain(world.npcs_visible_from(cell))
            .any(|oid| oid == target)
            || world.doors_visible_from(cell).contains(&target));
    if !visible {
        helpers::send_action_failed(world, client_id);
        return;
    }
    if is_targetable(world, target) && is_auto_attackable(world, player, target) {
        set_target(world, client_id, player, Some(target));
    }
}

/// Java `WorldObject.isTargetable()`: the `//settargetable` flag, the
/// `UNTARGETABLE` effect, and an NPC template's `targetable`.
pub(crate) fn is_targetable(world: &World, object_id: i32) -> bool {
    let flags = world
        .objects
        .get_component::<components::player::AdminFlags>(&object_id);
    let flagged = flags.is_some_and(|f| f.untargetable);
    let template_off = !flags.is_some_and(|f| f.targetable_forced)
        && world
            .objects
            .get_component::<npc::Npc>(&object_id)
            .is_some_and(|n| n.template(&world.data).is_some_and(|t| !t.targetable));
    !flagged
        && !template_off
        && !crate::game_loop::skills::abnormal::is_untargetable(world, object_id)
}
