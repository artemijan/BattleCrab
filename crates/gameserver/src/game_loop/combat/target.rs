//! Target selection handlers (`Action`, `RequestTargetCanceld`) and the
//! `Player.setTarget` port. The attack/interact gates are in [`attackable`],
//! static-object and door clicks in [`doors`], and (G8) the `NpcAction`
//! interact path — talking to a targeted NPC opens its chat window — in
//! [`npc_chat`].

use crate::game_loop::combat::pvp;
use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::maybe_position;
use data::model::{components, npc};

use crate::game_loop::npc::{npc_template, view};

use crate::game_loop::world::World;
use network::client_packets as cp;
use network::server_packets;

use crate::game_loop::skills::cast::abort_all_skill_casters;
use data::model;

pub(crate) mod attackable;
pub(crate) mod doors;
pub(crate) mod npc_chat;
use attackable::{cursed_weapon_blocks_attack, is_auto_attackable, is_targeting};
use doors::{door_click_interact, read_static_object};
use npc_chat::interact_with_npc;

/// `Npc.INTERACTION_DISTANCE`.
pub(crate) const INTERACTION_DISTANCE: f64 = 250.0;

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
