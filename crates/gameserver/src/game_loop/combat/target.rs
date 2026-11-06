//! Target selection handlers (`Action`, `RequestTargetCanceld`), the
//! `Player.setTarget` port, and the click handlers `Action` dispatches to:
//! `PlayerClick`/`PlayerShiftClick`, `NpcClick`/`NpcShiftClick` with the NPC
//! classes' own `onAction` overrides, `PetClick`, `SummonClick` and
//! `SummonShiftClick` ([`npc_on_action`]).

use crate::game_loop::combat::pvp;
use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::maybe_position;
use crate::model::{components, npc};

use crate::game_loop::npc::{npc_template, teleporter, view};

use crate::network::client_packets as cp;
use crate::network::server_packets;
use crate::world::World;

use crate::game_loop::skills::cast::abort_cast;
use crate::model;

/// `Npc.INTERACTION_DISTANCE`.
pub(crate) const INTERACTION_DISTANCE: f64 = 250.0;

/// Java `WorldObject.isAutoAttackable(attacker)` dispatched over the object
/// kinds the port models — the single gate behind the click-to-attack cursor,
/// the melee attack path, and offensive skill targeting. Keeping it in one
/// place stops the melee and cast paths from drifting apart.
///
/// * **Player** → the PvP/karma relation (`Player.isAutoAttackable`).
/// * **Pet or servitor** → as its owner is (`Summon.isAutoAttackable`).
/// * **Door** → only a castle door during an active siege (`Door.isAuto
///   Attackable`; Interlude ships no always-`isAttackable` doors).
/// * **NPC** → an auto-attackable template (monsters), or a siege
///   control/flame tower, HQ flag, or stationed guard the attacker may engage —
///   *unless* the attacker is itself a wild monster, which sees other monsters
///   as friendly.
pub(crate) fn is_auto_attackable(world: &World, attacker_oid: i32, target_oid: i32) -> bool {
    if world.objects.has_component::<model::Player>(&target_oid) {
        return pvp::is_player_auto_attackable(world, attacker_oid, target_oid);
    }
    if world
        .objects
        .has_component::<model::door::Door>(&target_oid)
    {
        return crate::game_loop::siege::attackable_door(world, target_oid);
    }
    // `Shadow.isAutoAttackable`: never.
    if crate::game_loop::skills::shadow::is_shadow(world, target_oid) {
        return false;
    }
    // `Guardian.isAutoAttackable`: as its owner is.
    if let Some(owner) = crate::game_loop::skills::guardian::guardian_owner(world, target_oid) {
        return is_auto_attackable(world, attacker_oid, owner);
    }
    // `Summon.isAutoAttackable`: `_owner != null && _owner.isAutoAttackable
    // (attacker)` — a pet or servitor is as open as its owner.
    if world
        .objects
        .has_component::<components::summons::ServitorOf>(&target_oid)
    {
        return crate::game_loop::servitor::owner_of(world, target_oid)
            .is_some_and(|owner| is_auto_attackable(world, attacker_oid, owner));
    }
    // `FriendlyNpc.isAutoAttackable`: open to anything but a playable or
    // another friendly.
    let friendly =
        |oid: i32| npc_template(world, oid).is_some_and(|t| t.type_name == "FriendlyNpc");
    if friendly(target_oid) {
        return !helpers::is_playable(world, attacker_oid) && !friendly(attacker_oid);
    }
    // `Npc.setAutoAttackable(false)`: the `_isAutoAttackable` answer a
    // player gets (summons, guardians, shadows and attackables take the
    // branches before it in Java and are not affected).
    if world
        .objects
        .has_component::<components::combat::NotAutoAttackable>(&target_oid)
        && world.objects.has_component::<model::Player>(&attacker_oid)
    {
        return false;
    }
    // `Monster.isAutoAttackable`'s fake player arm: a fake monster is fair
    // game only with `FakePlayerAutoAttackable`, while it fights, to another
    // monster, or while flagged (its script value).
    if npc_template(world, target_oid).is_some_and(|t| t.is_monster())
        && let Some(npc) = world.objects.get_component::<npc::Npc>(&target_oid)
        && crate::game_loop::npc::fake_player::is_fake_player(world, target_oid)
    {
        return world.cfg.fake_players.auto_attackable
            || crate::game_loop::combat::has_attack_stance(world, target_oid)
            || npc_template(world, attacker_oid).is_some_and(|t| t.is_monster())
            || npc.script_value > 0;
    }
    // `Npc.isAutoAttackable`: a guardian or a shadow may attack any NPC.
    if (world
        .objects
        .has_component::<components::summons::Guardian>(&attacker_oid)
        || crate::game_loop::skills::shadow::is_shadow(world, attacker_oid))
        && npc_template(world, target_oid).is_some()
    {
        return true;
    }
    // `Monster.isAutoAttackable`: `if (attacker.isMonster()) return
    // attacker.isFakePlayer();` — for a plain monster attacker that is `false`,
    // and a fake one is no wild monster.
    // Only ever consulted for an NPC attacker, so no player path changes.
    //
    // This became reachable when NPC casts started resolving through the
    // target-type handlers (`skills::cast::resolve_handler_target`): `Enemy.java`
    // asks exactly this question, and without the rule a mob's offensive skill
    // would happily accept a faction-mate the AI handed it. Siege towers, HQ
    // flags and stationed guards keep their own relations below — Java gates
    // those through `Npc.isAutoAttackable`'s clan checks, not through
    // `Monster`.
    let attacker_is_wild_monster = npc_template(world, attacker_oid)
        .is_some_and(|t| t.is_monster())
        // A summon/pet is an NPC here but `isSummon()` in Java, and Java's
        // `Npc.isAutoAttackable` lets summons attack NPCs outright.
        && !world
            .objects
            .has_component::<components::summons::ServitorOf>(&attacker_oid)
        && !world
            .objects
            .has_component::<components::summons::PetOf>(&attacker_oid)
        && !crate::game_loop::npc::fake_player::is_fake_player(world, attacker_oid);

    // `Guard.isAutoAttackable`'s faction arm: a playable of the other side.
    if helpers::is_playable(world, attacker_oid)
        && npc_template(world, target_oid).is_some_and(|t| t.is_guard())
        && crate::game_loop::character::faction::guard_is_enemy(
            world,
            target_oid,
            pvp::acting_player(world, attacker_oid),
        )
    {
        return true;
    }

    (!attacker_is_wild_monster
        && npc_template(world, target_oid).is_some_and(|t| t.is_auto_attackable()))
        || crate::game_loop::siege::attackable_siege_tower(world, target_oid)
        || crate::game_loop::siege::attackable_siege_flag(world, target_oid)
        || crate::game_loop::siege::attackable_siege_guard(world, target_oid, attacker_oid)
}

/// Java `WorldObject.canBeAttacked()` for an NPC target — the gate
/// `Creature.onForcedAttack` checks on a Ctrl-attack:
/// `!target.canBeAttacked() && !getAccessLevel().allowPeaceAttack()` refuses.
///
/// - `Attackable` subtree (monsters, guards, defenders, …) → always `true`.
/// - `Tower` → only while its castle's siege runs, which
///   [`is_auto_attackable`] already answers, so `false` here.
/// - `Artefact` → `false`.
/// - Every other NPC (`Npc.canBeAttacked`) → `AltAttackableNpcs`.
///
/// Only the forced melee path consults this; Java's skill target handlers
/// (`Enemy.java`: `isAutoAttackable || forceUse`) never do.
pub(crate) fn npc_can_be_attacked(world: &World, target_oid: i32) -> bool {
    let Some(t) = npc_template(world, target_oid) else {
        return false;
    };
    if t.is_attackable_class() {
        return true;
    }
    match t.type_name.as_str() {
        "ControlTower" | "FlameTower" | "Artefact" => false,
        _ => world.cfg.npc.alt_attackable_npcs,
    }
}

/// `Npc.canInteract(player)`, in Java's order: not while casting, dead or
/// faking death, seated, or keeping a store; strictly inside
/// `INTERACTION_DISTANCE` in 3D; in the same instance. Shared by the interact
/// path here and the bypass router (Java re-checks it on every `npc_…`
/// bypass). Java's last term, `_isBusy`, is never set anywhere in this
/// revision, so it always passes.
///
/// A seated player is refused, and `combat::start_interact_intent` refuses
/// the walk-over a failed `canInteract` would otherwise start, so the click
/// is inert rather than an approach.
pub(crate) fn can_interact(world: &World, player_object_id: i32, npc_object_id: i32) -> bool {
    !world
        .objects
        .has_component::<components::combat::Casting>(&player_object_id)
        && !helpers::is_alike_dead(world, player_object_id)
        && !crate::game_loop::character::sit_stand::is_resting(world, player_object_id)
        && !helpers::is_in_store_mode(world, player_object_id)
        && crate::geo::distance::inside_radius_3d(
            world,
            player_object_id,
            npc_object_id,
            INTERACTION_DISTANCE,
        )
        && helpers::instance_of(world, player_object_id)
            == helpers::instance_of(world, npc_object_id)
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

/// `PlayerClick.onAction(player, target, interact)`:
/// - A control-blocked clicker does nothing.
/// - A taunted one may not click away from the taunter ("Failed to change
///   enmity").
/// - The first click selects.
/// - An interact click on the selected player walks over to a store and opens
///   it on arrival ([`do_interact_with_player`]).
/// - Otherwise it attacks an auto-attackable player, unless the cursed-weapon
///   level rule forbids it.
/// - Otherwise it follows them.
///
/// The `Action` packet's own `ActionFailed` closes every branch.
fn player_click(world: &mut World, client_id: u32, object_id: i32, target: i32, interact: bool) {
    if crate::game_loop::abnormal::is_control_blocked(world, object_id) {
        return;
    }
    if let Some(locked) = world
        .objects
        .get_component::<components::combat::LockedTarget>(&object_id)
        .map(|l| l.0)
        && locked != target
    {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            server_packets::sm_ids::FAILED_TO_CHANGE_ENMITY,
        );
        return;
    }
    if !is_targeting(world, object_id, target) {
        set_target(world, client_id, object_id, Some(target));
        return;
    }
    if !interact {
        return;
    }
    let in_store_mode = world
        .objects
        .get_component::<model::Player>(&target)
        .is_some_and(|p| p.store_type != 0);
    if in_store_mode {
        crate::game_loop::combat::start_interact_intent(world, object_id, target);
    } else if is_auto_attackable(world, object_id, target) {
        if !cursed_weapon_blocks_attack(world, object_id, target) {
            crate::game_loop::combat::start_attack_intent(world, client_id, object_id, target);
            crate::game_loop::combat::spawn_protection::on_action_request(
                world, client_id, object_id,
            );
        }
    } else {
        // "This Action Failed packet avoids player getting stuck when
        // clicking three or more times."
        helpers::send_action_failed(world, client_id);
        crate::game_loop::combat::start_follow_intent(world, client_id, object_id, target);
    }
}

/// `PlayerShiftClick` for a GM: select the player, then
/// `//character_info <name>`.
fn player_shift_click(world: &mut World, client_id: u32, object_id: i32, target: i32) {
    if !is_targeting(world, object_id, target) {
        set_target(world, client_id, object_id, Some(target));
    }
    let name = helpers::player_name_or_empty(world, target);
    crate::game_loop::admin::use_admin_command(
        world,
        client_id,
        &format!("admin_character_info {name}"),
        true,
    );
}

/// `Player.doInteract(target)` for a player target, once the interact walk
/// has arrived:
/// - A sell or package-sell store opens the buff menu when the **clicker**
///   sells buffs (Java reads `this._isSellingBuffs`), else
///   `PrivateStoreListSell`, which itself turns into the buff menu for a
///   seller who sells buffs. The buff menu needs the target to sell buffs,
///   so a clicker who sells buffs opens nothing at an ordinary store.
/// - A buy store opens `PrivateStoreListBuy`.
/// - A workshop opens `RecipeShopSellList`.
pub(crate) fn do_interact_with_player(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    target: i32,
) {
    use crate::game_loop::commerce::{crafting, private_store, sell_buffs};
    helpers::send_action_failed(world, client_id);
    let store_type = world
        .objects
        .get_component::<model::Player>(&target)
        .map_or(0, |p| p.store_type);
    if store_type == private_store::STORE_TYPE_SELL
        || store_type == private_store::STORE_TYPE_PACKAGE_SELL
    {
        if sell_buffs::is_selling(world, object_id) || sell_buffs::is_selling(world, target) {
            sell_buffs::send_buff_menu(world, client_id, object_id, target, 0);
        } else {
            private_store::open_buyer_view(world, client_id, object_id, target);
        }
    } else if store_type == private_store::STORE_TYPE_BUY {
        private_store::open_seller_view(world, client_id, object_id, target);
    } else if crafting::is_manufacture_owner(world, target) {
        crafting::open_sell_list(world, client_id, object_id, target);
    }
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

    // `Action.runImpl`: a spectator clicks nothing. The Broadcasting Tower's
    // free-look camera would otherwise let a viewer target and act on whatever
    // it is pointed at.
    if crate::game_loop::space::observation::is_observing(world, object_id) {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            server_packets::sm_ids::YOU_CANNOT_USE_THIS_FUNCTION_IN_THE_SPECTATOR_MODE,
            &[],
        );
        return;
    }
    // The bot-report penalty: a `BOT_PENALTY` effect refusing action -4.
    if crate::game_loop::moderation::bot_report::is_action_blocked(world, object_id, -4) {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            server_packets::sm_ids::YOU_HAVE_BEEN_REPORTED_AS_AN_ILLEGAL_PROGRAM_USER_SO_YOUR_ACTIONS_HAVE_BEEN_RESTRICTED,
            &[],
        );
        return;
    }
    let is_gm = helpers::is_gm(world, object_id);
    // `(!obj.isTargetable() || player.isTargetingDisabled()) && !player.isGM()`:
    // an NPC template's `targetable="false"` (the `Npc` constructor's
    // `setTargetable`), the runtime `setTargetable(false)` flag, and the
    // `UNTARGETABLE` effect on the clicked object; `TARGETING_DISABLED` on
    // the clicker.
    let untargetable = npc_template(world, pkt.object_id).is_some_and(|t| !t.targetable)
        || world
            .objects
            .get_component::<components::player::AdminFlags>(&pkt.object_id)
            .is_some_and(|f| f.untargetable)
        || crate::game_loop::abnormal::is_untargetable(world, pkt.object_id)
        || crate::game_loop::abnormal::is_targeting_disabled(world, object_id);
    // "Players can't interact with objects in the other instances."
    let other_instance =
        helpers::instance_of(world, pkt.object_id) != helpers::instance_of(world, object_id);
    // "Only GMs can directly interact with invisible characters." A player
    // also sees a hidden party member (`Player.isVisibleFor`).
    let hidden = crate::game_loop::space::visibility::is_hidden(world, pkt.object_id)
        && !is_gm
        && !crate::game_loop::party::same_party(world, object_id, pkt.object_id);
    // "Actions prohibited when in trade": a request waits for this player's
    // answer (`getActiveRequester`).
    let answering = world
        .objects
        .get_component::<components::social::PendingRequest>(&object_id)
        .is_some_and(|r| r.answerer);
    if (untargetable && !is_gm) || other_instance || hidden || answering {
        helpers::send_action_failed(world, client_id);
        return;
    }

    if world
        .objects
        .has_component::<components::commerce::GroundItem>(&pkt.object_id)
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
                .get_component::<components::space::Position>(&pkt.object_id)?;
            let castle_id = world.data.zone_data.siege_castle_at(pos.x, pos.y, pos.z)?;
            let item_id = world
                .objects
                .get_component::<components::commerce::GroundItem>(&pkt.object_id)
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
            helpers::send_sm_and_action_failed(
                world,
                client_id,
                server_packets::sm_ids::YOU_DO_NOT_HAVE_THE_AUTHORITY_TO_CANCEL_MERCENARY_POSITIONING,
                &[],
            );
        } else if !world
            .objects
            .get_component::<model::Player>(&object_id)
            .is_some_and(model::Player::is_flying)
        {
            crate::game_loop::combat::start_pickup_intent(world, object_id, pkt.object_id);
        }
    } else if world.objects.has_component::<model::Player>(&pkt.object_id) {
        // `Action` case 1: a GM's shift-click is `PlayerShiftClick`; anyone
        // else's is `onAction(player, false)`, a select.
        if shift && is_gm {
            player_shift_click(world, client_id, object_id, pkt.object_id);
        } else {
            player_click(world, client_id, object_id, pkt.object_id, !shift);
        }
    } else if world
        .objects
        .has_component::<components::summons::ServitorOf>(&pkt.object_id)
    {
        // A summon is no `Npc` in Java, so neither `NpcShiftClick` nor the
        // `AltGameViewNpc` view applies: a GM's shift-click is
        // `SummonShiftClick` (a pet has no shift handler of its own and finds
        // the `Summon` one up the instance-type chain), anyone else's is
        // `onAction(player, false)`.
        if shift && is_gm {
            if !is_targeting(world, object_id, pkt.object_id) {
                set_target(world, client_id, object_id, Some(pkt.object_id));
            }
            crate::game_loop::admin::use_admin_command(world, client_id, "admin_summon_info", true);
        } else {
            npc_on_action(world, client_id, object_id, pkt.object_id, !shift);
            return;
        }
    } else if world.objects.has_component::<npc::Npc>(&pkt.object_id) {
        let fake = crate::game_loop::npc::fake_player::is_fake_player(world, pkt.object_id);
        if shift && is_gm {
            // `NpcShiftClick`'s GM branch: select, then the admin
            // `npcinfo.htm`.
            set_target(world, client_id, object_id, Some(pkt.object_id));
            crate::game_loop::admin::npc_info::send_npc_info(
                world,
                client_id,
                object_id,
                pkt.object_id,
            );
        } else if shift && world.cfg.npc.alt_game_view_npc && !fake {
            // `NpcShiftClick`'s `AltGameViewNpc` branch: select, and show the
            // view only while the NPC lives. A fake player never gets here:
            // `Action` sends its shift-click to `onAction(player, false)`.
            set_target(world, client_id, object_id, Some(pkt.object_id));
            if !helpers::is_dead(world, pkt.object_id) {
                view::send_npc_view(world, client_id, pkt.object_id);
            }
        } else {
            npc_on_action(world, client_id, object_id, pkt.object_id, !shift);
            return;
        }
    } else if world
        .objects
        .has_component::<model::door::Door>(&pkt.object_id)
    {
        // `DoorAction.action`: the first click selects the door; a second click
        // (already targeted, non-shift `interact`) engages it when it's auto-
        // attackable — a castle gate during a siege — gated on the 400-unit
        // z-difference Java checks before `AI_INTENTION_ATTACK`.
        let already_targeted = is_targeting(world, object_id, pkt.object_id);
        let z_ok = matches!(
            (
                world.objects.get_component::<components::space::Position>(&object_id),
                world.objects.get_component::<components::space::Position>(&pkt.object_id),
            ),
            (Some(a), Some(d)) if (a.z - d.z).abs() < 400
        );
        if already_targeted && !shift && z_ok && is_auto_attackable(world, object_id, pkt.object_id)
        {
            // Java `PlayerAction`: a cursed-weapon wielder and anyone under
            // level 21 are mutually untouchable — the newbie can't attack the
            // demon, and the demon can't farm newbies. Java answers with a bare
            // ActionFailed (sent unconditionally at the end of this handler),
            // so the click is simply swallowed.
            if !cursed_weapon_blocks_attack(world, object_id, pkt.object_id) {
                crate::game_loop::combat::start_attack_intent(
                    world,
                    client_id,
                    object_id,
                    pkt.object_id,
                );
            }
        } else {
            set_target(world, client_id, object_id, Some(pkt.object_id));
        }
    } else if world
        .objects
        .has_component::<model::static_object::StaticObj>(&pkt.object_id)
    {
        // `StaticObjectClick`: the first click selects it. The second click's
        // signboard and town-map pages are not ported.
        set_target(world, client_id, object_id, Some(pkt.object_id));
    }
    helpers::send_action_failed(world, client_id);
}

/// Port of `clientpackets/RequestTargetCanceld.runImpl`: clear a queued
/// skill (`setQueuedSkill(null, …)`), abort an in-flight cast (Java
/// `abortAllSkillCasters`, regardless of the `targetLost` flag), then clear
/// the target if `targetLost`. The locked-target/air-ship guards are
/// features that don't exist yet.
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
    abort_cast(world, object_id);
    if !pkt.target_lost {
        return;
    }
    if matches!(
        world
            .objects
            .get_component::<components::combat::Intent>(&object_id),
        Some(components::combat::Intent(
            crate::model::PlayerIntent::Attack { .. }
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
    is_npc: bool,
    /// `MyTargetSelected`'s trailing `isDead` byte.
    dead: bool,
    heading: i32,
    x: i32,
    y: i32,
}

fn target_info(world: &World, viewer_level: i32, target_id: i32) -> Option<TargetInfo> {
    if world
        .objects
        .get_component::<model::Player>(&target_id)
        .is_some()
    {
        let pos = world
            .objects
            .get_component::<components::space::Position>(&target_id)?;
        let vitals = world
            .objects
            .get_component::<components::stats::Vitals>(&target_id)?;
        return Some(TargetInfo {
            z: pos.z,
            max_hp: vitals.max_hp,
            cur_hp: vitals.cur_hp as i32,
            color: 0,
            is_npc: false,
            dead: vitals.dead,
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
        let max_hp = world
            .data
            .door_data
            .get(door.door_id)
            .map(|t| t.hp_max)
            .unwrap_or(1);
        return Some(TargetInfo {
            z: pos.z,
            max_hp,
            cur_hp: door.current_hp,
            color: 0,
            is_npc: true,
            dead: door.current_hp <= 0,
            heading: pos.heading,
            x: pos.x,
            y: pos.y,
        });
    }
    if world
        .objects
        .has_component::<model::static_object::StaticObj>(&target_id)
    {
        // `StaticObject` is a creature on an empty template: no HP to show.
        let pos = world
            .objects
            .get_component::<components::space::Position>(&target_id)?;
        return Some(TargetInfo {
            z: pos.z,
            max_hp: 0,
            cur_hp: 0,
            color: 0,
            is_npc: true,
            dead: false,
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
    let t = npc.template(world)?;
    Some(TargetInfo {
        z: pos.z,
        max_hp: vitals.max_hp,
        cur_hp: vitals.cur_hp as i32,
        color: if t.is_auto_attackable() {
            (viewer_level - t.level) as i16
        } else {
            0
        },
        is_npc: true,
        dead: vitals.dead,
        heading: pos.heading,
        x: pos.x,
        y: pos.y,
    })
}

/// Port of `Player.setTarget`'s core over players and NPCs (no
/// vehicles/party checks yet). Same-target re-click is handled by the caller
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
    if previous == new_target {
        return;
    }
    let viewer_level = player.level;

    let Some(ppos) = maybe_position(world, object_id) else {
        return;
    };
    // Prevents /target exploiting: reject targets too far away in Z.
    let new_target = new_target.filter(|&t| {
        target_info(world, viewer_level, t)
            .map(|i| (i.z - ppos.z).abs() <= 1000)
            .unwrap_or(false)
    });
    if previous == new_target {
        return;
    }

    let (px, py, pz) = (ppos.x, ppos.y, ppos.z);
    if let Some(t) = new_target {
        let Some(info) = target_info(world, viewer_level, t) else {
            return;
        };
        // Java sends ValidateLocation for any creature target; the
        // player→player path predates it and skips the (cosmetic)
        // correction, so it stays NPC-only here.
        if info.is_npc {
            helpers::send_to_client(
                world,
                client_id,
                server_packets::validate_location(t, info.x, info.y, info.z, info.heading),
            );
        }
        helpers::send_to_client(
            world,
            client_id,
            server_packets::my_target_selected(t, info.color, info.dead),
        );
        helpers::send_to_client(
            world,
            client_id,
            server_packets::status_update(
                t,
                &[
                    (server_packets::status_update_type::MAX_HP, info.max_hp),
                    (server_packets::status_update_type::CUR_HP, info.cur_hp),
                ],
            ),
        );
        // Populate the target window's buff row if the new target already
        // carries (non-passive) buffs — Java sends this on the next
        // `updateEffectIcons`; we send it up front on select.
        let now = world.tick;
        if let Some(buffs) = world.objects.get_component::<components::skills::Buffs>(&t)
            && buffs.0.iter().any(|b| !b.passive)
        {
            helpers::send_to_client(
                world,
                client_id,
                crate::network::enter_world::ex_abnormal_status_update_from_target(t, buffs, now),
            );
        }
        broadcast::broadcast_to_others(
            world,
            object_id,
            &server_packets::target_selected(object_id, t, px, py, pz),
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
    if current(world, holder_object_id).is_none() {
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

/// Java `World.removeVisibleObject`'s selection sweep: release every player
/// holding `object_id` as their target, each through [`drop_target_notify`] so
/// the holder and its neighbours both see the `TargetUnselected`. The object
/// itself is skipped — Java walks the *other* visible objects, which matters
/// for a self-targeted GM going invisible (`WorldObject.setInvisible`).
///
/// Call this *before* broadcasting the object's `DeleteObject`, per
/// [`drop_target_notify`]'s contract. Shared by corpse decay / `//delete`
/// ([`npc::despawn_npc`]), NPC teleports ([`npc::relocate_npc`])
/// and `//invis`.
pub(crate) fn release_target_holders(world: &mut World, object_id: i32) {
    let mut holders: Vec<i32> = Vec::new();
    world
        .objects
        .for_each_mut::<(&model::Player, &components::combat::TargetRef)>(|(p, t)| {
            if t.0 == Some(object_id) && p.object_id != object_id {
                holders.push(p.object_id);
            }
        });
    for holder_oid in holders {
        drop_target_notify(world, holder_oid);
    }
}

/// `WorldObject.onAction(player, interact)` for an NPC or a summon: the
/// instance class's own `onAction` override when it has one, else the click
/// handler registered for its instance type, followed by `WorldObject`'s
/// trailing `ActionFailed`. The overrides send their own (or none), so the
/// `ActionFailed` count follows Java branch by branch.
///
/// Also `Player.doInteract`'s `target.onAction(this)`: an interact walk that
/// arrives re-runs the whole click.
///
/// | instance class | Java |
/// |---|---|
/// | Pet | `PetClick` |
/// | Servitor | `SummonClick` |
/// | Guard | `Guard.onAction` |
/// | Defender, FortCommander | `Defender.onAction` |
/// | ControlTower, FlameTower | `Tower.onAction` |
/// | TamedBeast, SiegeFlag | their identical `onAction` |
/// | FriendlyNpc | `FriendlyNpc.onAction` |
/// | TerrainObject, FlyTerrainObject, EffectPoint | a bare `ActionFailed` |
/// | Artefact | `ArtefactClick` |
/// | anything else | `NpcClick` |
pub(crate) fn npc_on_action(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    target: i32,
    interact: bool,
) {
    if world
        .objects
        .get_component::<model::Player>(&object_id)
        .is_none()
    {
        return;
    }
    if world
        .objects
        .has_component::<components::summons::ServitorOf>(&target)
    {
        if world
            .objects
            .has_component::<components::summons::PetOf>(&target)
        {
            pet_click(world, client_id, object_id, target, interact);
        } else {
            summon_click(world, client_id, object_id, target, interact);
        }
        helpers::send_action_failed(world, client_id);
        return;
    }
    let type_name = npc_template(world, target)
        .map(|t| t.type_name.clone())
        .unwrap_or_default();
    match type_name.as_str() {
        "TerrainObject" | "FlyTerrainObject" | "EffectPoint" => {
            helpers::send_action_failed(world, client_id);
        }
        "Guard" => guard_on_action(world, client_id, object_id, target, interact),
        "Defender" | "FortCommander" => {
            defender_on_action(world, client_id, object_id, target, interact);
        }
        "ControlTower" | "FlameTower" => {
            tower_on_action(world, client_id, object_id, target, interact);
        }
        "TamedBeast" | "SiegeFlag" => {
            beast_or_flag_on_action(world, client_id, object_id, target, interact);
        }
        "FriendlyNpc" => friendly_on_action(world, client_id, object_id, target, interact),
        "Artefact" => {
            artefact_click(world, client_id, object_id, target, interact);
            helpers::send_action_failed(world, client_id);
        }
        _ => {
            npc_click(world, client_id, object_id, target, interact);
            helpers::send_action_failed(world, client_id);
        }
    }
}

/// `Npc.canTarget(player)`: a control-blocked player gets an
/// `ActionFailed`; a taunted one may not click away from the taunter
/// ("Failed to change enmity" and an `ActionFailed`).
fn can_target(world: &World, client_id: u32, object_id: i32, npc: i32) -> bool {
    if crate::game_loop::abnormal::is_control_blocked(world, object_id) {
        helpers::send_action_failed(world, client_id);
        return false;
    }
    if locked_elsewhere(world, object_id, npc) {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            server_packets::sm_ids::FAILED_TO_CHANGE_ENMITY,
            &[],
        );
        return false;
    }
    true
}

/// `player.isLockedTarget() && player.getLockedTarget() != target`.
fn locked_elsewhere(world: &World, object_id: i32, target: i32) -> bool {
    world
        .objects
        .get_component::<components::combat::LockedTarget>(&object_id)
        .is_some_and(|l| l.0 != target)
}

/// `Math.abs(player.getZ() - npc.getZ())`; `i32::MAX` once either has left
/// the world, so every height gate fails.
fn z_gap(world: &World, a: i32, b: i32) -> i32 {
    match (
        crate::geo::distance::position_of(world, a),
        crate::geo::distance::position_of(world, b),
    ) {
        (Some((_, _, az)), Some((_, _, bz))) => (az - bz).abs(),
        _ => i32::MAX,
    }
}

/// The talk tail `NpcClick`, `Guard` and `FriendlyNpc` share: remember a
/// quest-start NPC (`setLastQuestNpcObject`), then an `ON_NPC_FIRST_TALK`
/// listener replaces the chat window outright. The listener check sits before
/// `showChatWindow`, so it also fires for a non-talkable NPC.
fn talk_to_npc(world: &mut World, client_id: u32, object_id: i32, npc: i32) {
    let Some(npc_id) = npc_template(world, npc).map(|t| t.id) else {
        return;
    };
    if world.quests.has_start_npc(npc_id) {
        world
            .objects
            .add_components(&object_id, components::player::LastQuestNpc(npc));
    }
    if !crate::game_loop::quests::notify_first_talk(world, client_id, object_id, npc, npc_id) {
        show_chat_window(world, client_id, npc, 0);
    }
}

/// `NpcClick.onAction(player, target, interact)`:
/// - `canTarget`, then every click records the NPC as the last folk NPC.
/// - The first click selects. Java also calls `npc.getAI()` on an
///   auto-attackable NPC to wake its AI; the port's NPC AI runs from spawn,
///   so there is nothing to wake.
/// - An interact click on the selected NPC attacks it when auto-attackable and
///   not alike-dead (a corpse gets nothing), and otherwise walks over
///   (`canInteract` fails) or talks.
/// - Talking: a moving player already inside the interaction distance stops
///   (`setIntentionActive`, which `PlayerAI` turns into idle); a moving NPC
///   makes the player `stopMove(null)` (a `StopMove` broadcast even for a
///   player standing still); the talk itself; `updateNotMoveUntil` when
///   `NpcTalkBlockingTime` is set; and a fake player in sight is followed.
fn npc_click(world: &mut World, client_id: u32, object_id: i32, npc: i32, interact: bool) {
    if !can_target(world, client_id, object_id, npc) {
        return;
    }
    world
        .objects
        .add_components(&object_id, components::player::LastFolkNpc(npc));
    if !is_targeting(world, object_id, npc) {
        set_target(world, client_id, object_id, Some(npc));
        return;
    }
    if !interact {
        return;
    }
    if is_auto_attackable(world, object_id, npc) {
        if !helpers::is_alike_dead(world, npc) {
            crate::game_loop::combat::start_attack_intent(world, client_id, object_id, npc);
        }
        return;
    }
    if !can_interact(world, object_id, npc) {
        crate::game_loop::combat::start_interact_intent(world, object_id, npc);
        return;
    }
    let moving = |world: &World, oid: i32| {
        world
            .objects
            .has_component::<components::space::Movement>(&oid)
    };
    if moving(world, object_id)
        && crate::geo::distance::inside_radius_3d(world, npc, object_id, INTERACTION_DISTANCE)
    {
        world
            .objects
            .remove_component::<components::combat::Intent>(&object_id);
        crate::game_loop::space::position::stop_movement(world, object_id);
    }
    if moving(world, npc) {
        world
            .objects
            .remove_component::<components::space::Movement>(&object_id);
        if let Some(pos) = maybe_position(world, object_id) {
            broadcast::broadcast_including_self(
                world,
                object_id,
                &server_packets::stop_move(object_id, pos.x, pos.y, pos.z, pos.heading),
            );
        }
    }
    talk_to_npc(world, client_id, object_id, npc);
    if world.cfg.character.player_movement_block_time_ms > 0 {
        crate::game_loop::space::position::update_not_move_until(world, object_id);
    }
    if crate::game_loop::npc::fake_player::is_fake_player(world, npc)
        && crate::geo::distance::can_see(world, object_id, npc)
    {
        crate::game_loop::combat::start_follow_intent(world, client_id, object_id, npc);
    }
}

/// `Guard.onAction`. A guard of the enemy faction, or a fake-player guard in
/// combat, is attacked on any click, the first included, and the click
/// stops counting as an interact. An interact click on the selected guard
/// attacks it while the clicker is on its aggro list, else walks over or
/// talks. Unlike `NpcClick`, the last folk NPC is recorded only on a talk.
fn guard_on_action(world: &mut World, client_id: u32, object_id: i32, guard: i32, interact: bool) {
    if !can_target(world, client_id, object_id, guard) {
        return;
    }
    let mut interact = interact;
    if crate::game_loop::character::faction::guard_is_enemy(world, guard, object_id) {
        interact = false;
        crate::game_loop::combat::start_attack_intent(world, client_id, object_id, guard);
    }
    if crate::game_loop::npc::fake_player::is_fake_player(world, guard)
        && crate::game_loop::client::user_commands::in_combat(world, guard)
    {
        interact = false;
        crate::game_loop::combat::start_attack_intent(world, client_id, object_id, guard);
    }
    if !is_targeting(world, object_id, guard) {
        set_target(world, client_id, object_id, Some(guard));
    } else if interact {
        let hated = world
            .objects
            .get_component::<npc::AggroList>(&guard)
            .is_some_and(|a| a.0.contains_key(&object_id));
        if hated {
            crate::game_loop::combat::start_attack_intent(world, client_id, object_id, guard);
        } else if !can_interact(world, object_id, guard) {
            crate::game_loop::combat::start_interact_intent(world, object_id, guard);
        } else {
            world
                .objects
                .add_components(&object_id, components::player::LastFolkNpc(guard));
            talk_to_npc(world, client_id, object_id, guard);
        }
    }
    helpers::send_action_failed(world, client_id);
}

/// `Defender.onAction` (and `FortCommander`, which inherits it). A failed
/// `canTarget` gets a second `ActionFailed`. An interact click on the selected
/// defender attacks it when auto-attackable, alive, and within 600 in height;
/// a peaceful one out of reach is walked to, and on arrival nothing happens:
/// a defender is never talked to.
fn defender_on_action(world: &mut World, client_id: u32, object_id: i32, npc: i32, interact: bool) {
    if !can_target(world, client_id, object_id, npc) {
        helpers::send_action_failed(world, client_id);
        return;
    }
    if !is_targeting(world, object_id, npc) {
        set_target(world, client_id, object_id, Some(npc));
    } else if interact {
        let auto = is_auto_attackable(world, object_id, npc);
        if auto && !helpers::is_alike_dead(world, npc) && z_gap(world, object_id, npc) < 600 {
            crate::game_loop::combat::start_attack_intent(world, client_id, object_id, npc);
        }
        if !auto && !can_interact(world, object_id, npc) {
            crate::game_loop::combat::start_interact_intent(world, object_id, npc);
        }
    }
    helpers::send_action_failed(world, client_id);
}

/// `Tower.onAction` (control and flame towers): an interact click on the
/// selected tower attacks it when auto-attackable, within 100 in height and in
/// sight.
fn tower_on_action(world: &mut World, client_id: u32, object_id: i32, npc: i32, interact: bool) {
    if !can_target(world, client_id, object_id, npc) {
        return;
    }
    if !is_targeting(world, object_id, npc) {
        set_target(world, client_id, object_id, Some(npc));
    } else if interact
        && is_auto_attackable(world, object_id, npc)
        && z_gap(world, object_id, npc) < 100
        && crate::geo::distance::can_see(world, object_id, npc)
    {
        crate::game_loop::combat::start_attack_intent(world, client_id, object_id, npc);
    }
    helpers::send_action_failed(world, client_id);
}

/// `TamedBeast.onAction` and `SiegeFlag.onAction`, the same code twice: an
/// interact click on the selected NPC attacks it when auto-attackable and
/// within 100 in height, else answers `ActionFailed`. Nothing else sends
/// one: a plain select gets none.
fn beast_or_flag_on_action(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    npc: i32,
    interact: bool,
) {
    if !can_target(world, client_id, object_id, npc) {
        return;
    }
    if !is_targeting(world, object_id, npc) {
        set_target(world, client_id, object_id, Some(npc));
    } else if interact {
        if is_auto_attackable(world, object_id, npc) && z_gap(world, object_id, npc) < 100 {
            crate::game_loop::combat::start_attack_intent(world, client_id, object_id, npc);
        } else {
            helpers::send_action_failed(world, client_id);
        }
    }
}

/// `FriendlyNpc.onAction`: never attacked from a click; an interact click
/// walks over or talks, recording the last folk NPC on the talk.
fn friendly_on_action(world: &mut World, client_id: u32, object_id: i32, npc: i32, interact: bool) {
    if !can_target(world, client_id, object_id, npc) {
        return;
    }
    if !is_targeting(world, object_id, npc) {
        set_target(world, client_id, object_id, Some(npc));
    } else if interact {
        if !can_interact(world, object_id, npc) {
            crate::game_loop::combat::start_interact_intent(world, object_id, npc);
        } else {
            world
                .objects
                .add_components(&object_id, components::player::LastFolkNpc(npc));
            talk_to_npc(world, client_id, object_id, npc);
        }
    }
    helpers::send_action_failed(world, client_id);
}

/// `ArtefactClick`: select, or walk over when out of reach. Arriving does
/// nothing; engraving is the `PossessHolything` skill.
fn artefact_click(world: &mut World, client_id: u32, object_id: i32, npc: i32, interact: bool) {
    if !can_target(world, client_id, object_id, npc) {
        return;
    }
    if !is_targeting(world, object_id, npc) {
        set_target(world, client_id, object_id, Some(npc));
    } else if interact && !can_interact(world, object_id, npc) {
        crate::game_loop::combat::start_interact_intent(world, object_id, npc);
    }
}

/// `isInsideRadius2D(other, 150)`, the summon clicks' reach.
fn within_summon_reach(world: &World, a: i32, b: i32) -> bool {
    crate::geo::distance::distance_2d(world, a, b).is_some_and(|d| d < 150.0)
}

/// `PetClick.onAction`. A taunted player gets "Failed to change enmity". The
/// first click selects. An interact click on the selected pet:
/// - attacks it when auto-attackable and not the clicker's own;
/// - otherwise, beyond 150 (2D), walks over;
/// - otherwise, for the owner, opens the status window (`PetStatusShow`) and
///   fires `ON_PLAYER_SUMMON_TALK`; for anyone, `updateNotMoveUntil`.
///
/// The attack and the walk also count as an action request (spawn
/// protection). Java's `updateRefOwner` re-points the pet at the clicking
/// `Player` object when the ids match; the port keys owners by id, so there
/// is nothing to re-point.
fn pet_click(world: &mut World, client_id: u32, object_id: i32, pet: i32, interact: bool) {
    if locked_elsewhere(world, object_id, pet) {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            server_packets::sm_ids::FAILED_TO_CHANGE_ENMITY,
        );
        return;
    }
    let is_owner = crate::game_loop::servitor::owner_of(world, pet) == Some(object_id);
    if !is_targeting(world, object_id, pet) {
        set_target(world, client_id, object_id, Some(pet));
        return;
    }
    if !interact {
        return;
    }
    if is_auto_attackable(world, object_id, pet) && !is_owner {
        crate::game_loop::combat::start_attack_intent(world, client_id, object_id, pet);
        crate::game_loop::combat::spawn_protection::on_action_request(world, client_id, object_id);
    } else if !within_summon_reach(world, pet, object_id) {
        crate::game_loop::combat::start_interact_intent(world, object_id, pet);
        crate::game_loop::combat::spawn_protection::on_action_request(world, client_id, object_id);
    } else {
        if is_owner {
            let summon_type = crate::game_loop::servitor::summon_type(world, pet);
            helpers::send_to_client(
                world,
                client_id,
                server_packets::pet_status_show(summon_type, pet),
            );
            crate::scripts::sin_eater::on_summon_talk(world, pet);
        }
        crate::game_loop::space::position::update_not_move_until(world, object_id);
    }
}

/// `SummonClick.onAction`. A taunted player gets "Failed to change enmity".
/// The owner clicking their selected servitor opens its status window, with
/// `updateNotMoveUntil`, an `ActionFailed`, and `ON_PLAYER_SUMMON_TALK`; that
/// branch comes first, so the owner never attacks or follows it. Otherwise
/// the first click selects, and an interact click attacks an auto-attackable
/// servitor (an action request too) or else answers `ActionFailed`, pins the
/// clicker within 150 (2D) with `updateNotMoveUntil`, and follows the
/// servitor.
fn summon_click(world: &mut World, client_id: u32, object_id: i32, summon: i32, interact: bool) {
    if locked_elsewhere(world, object_id, summon) {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            server_packets::sm_ids::FAILED_TO_CHANGE_ENMITY,
        );
        return;
    }
    let targeting = is_targeting(world, object_id, summon);
    if crate::game_loop::servitor::owner_of(world, summon) == Some(object_id) && targeting {
        let summon_type = crate::game_loop::servitor::summon_type(world, summon);
        helpers::send_to_client(
            world,
            client_id,
            server_packets::pet_status_show(summon_type, summon),
        );
        crate::game_loop::space::position::update_not_move_until(world, object_id);
        helpers::send_action_failed(world, client_id);
        crate::scripts::sin_eater::on_summon_talk(world, summon);
    } else if !targeting {
        set_target(world, client_id, object_id, Some(summon));
    } else if interact {
        if is_auto_attackable(world, object_id, summon) {
            crate::game_loop::combat::start_attack_intent(world, client_id, object_id, summon);
            crate::game_loop::combat::spawn_protection::on_action_request(
                world, client_id, object_id,
            );
        } else {
            // "This Action Failed packet avoids player getting stuck when
            // clicking three or more times."
            helpers::send_action_failed(world, client_id);
            if within_summon_reach(world, summon, object_id) {
                crate::game_loop::space::position::update_not_move_until(world, object_id);
            }
            crate::game_loop::combat::start_follow_intent(world, client_id, object_id, summon);
        }
    }
}

/// Port of `Npc.showChatWindow(player, value)`: send the NPC dialog page
/// `value` (0 = the NPC's landing page, N = the `<id>-<N>.htm` follow-up that
/// the `Chat N` bypass buttons walk to). Java also gates PK players out of
/// merchant/teleporter/warehouse dialogs via the `-pk.htm` pages
/// (`showPkDenyChatWindow`).
pub(crate) fn show_chat_window(world: &mut World, client_id: u32, npc_object_id: i32, value: i32) {
    let Some(npc) = world.objects.get_component::<npc::Npc>(&npc_object_id) else {
        return;
    };
    let Some(t) = npc.template(world) else { return };
    if !t.talkable {
        return;
    }
    // `showChatWindow`'s reputation gate, before anything else it does. Java
    // writes it as an `if / else if` chain over the config-and-type pairs, but
    // an NPC has exactly one type, so a match over the type is the same thing
    // and says so more plainly.
    let viewer_oid = match world.clients.get(&client_id) {
        Some(crate::session::ClientSession::InGame(s)) => s.player_object_id(),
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
            && let Some(html) = crate::data::htm_cache::read_htm_for_client(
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
            return;
        }
    }
    // Java bails on the landing page of an `Auctioneer`, and on the id ranges
    // that belong to NPCs driven entirely by their own script windows.
    if (t.type_name == "Auctioneer" && value == 0)
        || matches!(t.id, 31093..=31094 | 31172..=31201 | 31239..=31254)
    {
        return;
    }
    // `Teleporter.showChatWindow`: a gatekeeper standing on castle ground has
    // three landing pages — the owner clan's, the "busy" page while that
    // castle's siege runs, and the "no" page for everyone else.
    if t.type_name == "Teleporter"
        && value == 0
        && let Some(file) = teleporter::castle_landing_page(world, npc_object_id, viewer_oid)
    {
        teleporter::send_teleporter_html(world, client_id, npc_object_id, &file);
        return;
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
}

/// `getHtmlPath` across the instance classes this slice can meet: each
/// subclass roots its dialogs in its own `data/html/<dir>/` (no fallback —
/// Java shows the "text is missing" stub); plain `Folk`/`Npc` use
/// `data/html/default/` falling back to `npcdefault.htm`. Page `value` picks
/// `<id>.htm` (0) or `<id>-<value>.htm`. Read through `HtmCache`
/// ([`crate::data::htm_cache`]), so with the eager cache a missing page costs a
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
    let dir = match type_name {
        "Merchant" => Some("merchant"),
        "Fisherman" => Some("fisherman"),
        "Teleporter" => Some("teleporter"),
        "Warehouse" => Some("warehouse"),
        "Guard" => Some("guard"),
        "PetManager" => Some("petmanager"),
        t if crate::game_loop::npc::is_village_master_type(t) => Some("villagemaster"),
        _ => None,
    };
    let read = |p: String| crate::data::htm_cache::read_htm_for_client(world, client_id, p);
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
