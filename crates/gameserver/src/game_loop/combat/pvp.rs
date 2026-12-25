//! PvP flagging — the ported subset of `Player.updatePvPStatus` /
//! `updatePvPFlag` / `isAutoAttackable` plus the `PvpFlagTaskManager` sweep.
//!
//! Systems that don't exist yet (clans, parties, duels, olympiad, sieges,
//! faction, dark-side) are dropped from the ported checks, so the relations
//! reduce to karma (`Player.reputation`) + the runtime flag. PVP-zone (arena)
//! exemptions land with Phase 2, when those zones are loaded.

use crate::game_loop::character::inventory;
use crate::game_loop::clans::clan_of_or_zero;
use crate::model::Player;
use crate::model::components::combat::PvpState;
use crate::model::region::regions_adjacent;
use crate::network::server_packets;
use crate::session::ClientSession;
use crate::world::World;

use crate::game_loop::character::{good_evil, player_info};
use crate::game_loop::helpers::{client_for_player, send_sm_to_player, send_to_client};
use crate::game_loop::items::cursed_weapon;
use crate::game_loop::net::broadcast;
use crate::game_loop::party::command_channel;
use crate::game_loop::space::position::region_cell_of;
use crate::game_loop::{clans, combat, siege};

/// `RelationChanged.RELATION_INSIEGE` (0x200) — the "in a siege" bit.
pub(crate) const RELATION_INSIEGE: i32 = 0x200;
/// `RelationChanged.RELATION_ENEMY` (0x1000) — the red, attackable siege icon.
pub(crate) const RELATION_ENEMY: i32 = 0x1000;
/// `RelationChanged.RELATION_ALLY` (0x800) — the blue same-side siege icon.
pub(crate) const RELATION_ALLY: i32 = 0x800;
/// `RelationChanged.RELATION_ATTACKER` (0x400) — set on a besieger's own crown.
pub(crate) const RELATION_ATTACKER: i32 = 0x400;
/// `Player.getSiegeState()`'s attacker value.
const ATTACKER_SIDE: u8 = 1;

/// The flag blinks (value 2) over its final 20 s (`PvpFlagTaskManager`).
const PVP_BLINK_TICKS: u64 = 200;

/// Java `Player.reputation < 0` ⇒ the player is a PK (red name).
pub(crate) fn is_pk(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.reputation < 0)
}

pub(crate) fn flag_of(world: &World, oid: i32) -> u8 {
    world
        .objects
        .get_component::<PvpState>(&oid)
        .map_or(0, |s| s.flag)
}

/// `isInsideZone(PEACE) || isInsideZone(NO_PVP)`: a peace zone, or a
/// `NoPvPZone` past its `onEnter` gates.
fn in_peace(world: &World, oid: i32) -> bool {
    crate::game_loop::space::zones::has_zone_flag(
        world,
        oid,
        crate::data::zone_data::ZoneKind::Peace,
    ) || crate::game_loop::space::zones::in_no_pvp(world, oid)
}

/// In an `ArenaZone` (`ZoneId.PVP`): free-for-all, and hostile actions there
/// don't raise a flag. Java's `isInsideZone(PVP)` is false where a peace zone
/// overlaps the arena (`Creature.isInsideZone`: `PVP > 0 && PEACE == 0`).
pub(crate) fn in_pvp_zone(world: &World, oid: i32) -> bool {
    use crate::data::zone_data::ZoneKind;
    use crate::game_loop::space::zones::has_zone_flag;
    has_zone_flag(world, oid, ZoneKind::Pvp) && !has_zone_flag(world, oid, ZoneKind::Peace)
}

/// Java `isInsideZone(ZoneId.PVP)` in full: an arena, or a siege zone whose
/// siege is running — `SiegeZone.onEnter` sets `ZoneId.PVP` next to
/// `ZoneId.SIEGE`, and only when `isActiveSiege()`. This is what a death or a
/// kill reads; [`in_pvp_zone`] alone is the arena half. Either way
/// `Creature.isInsideZone(PVP)` is `PVP > 0 && PEACE == 0 && NO_PVP == 0`, so
/// a peace or `NoPvPZone` overlapping the running siege zone turns it off
/// (the arena half reads the cached mask, which already folds both in).
pub(crate) fn inside_pvp_zone(world: &World, oid: i32) -> bool {
    in_pvp_zone(world, oid)
        || (active_siege_residence(world, oid).is_some() && !in_peace(world, oid))
}

/// The castle id of the active siege zone the creature stands in, if any. A
/// `SiegeZone` is only "active" (PvP) while its castle's siege runs, so — unlike
/// the static arena flag — this is a position + siege-state lookup.
pub(crate) fn active_siege_residence(world: &World, oid: i32) -> Option<i32> {
    let pos = world
        .objects
        .get_component::<crate::model::components::space::Position>(&oid)?;
    siege::active_siege_residence_at(world, pos.x, pos.y, pos.z)
}

/// Java `Player.isInSiege()` as the UserInfo relation reads it: the player is a
/// registered participant of an active siege *and* stands in that castle's siege
/// zone. This sets the in-siege bit (0x80) that puts the siege crown on their
/// character — Java `Siege.updatePlayerSiegeStateFlags` does `setInSiege(true)`
/// only for attacker/defender clan members inside the zone (`checkIfInZone`).
/// Java `Player.getSiegeState() != 0` — **not** [`is_in_siege`].
///
/// The two differ in exactly one way, and it matters for `PeaceZoneMode = 1`.
/// `_siegeState` is set by `EnterWorld` for any member of a registered clan
/// while that castle's siege runs, and cleared by `Siege` when it ends — it is
/// **not** location-dependent. `isInSiege()` additionally requires standing in
/// the siege zone, which is what puts the crown on the character.
///
/// A siege participant standing in a *town* peace zone is therefore exempt
/// under mode 1 even though they are nowhere near the castle, which is the
/// behaviour the mode exists for ("PVP possible during siege, for siege
/// participants only") and which the zone-scoped predicate would not give.
pub(crate) fn has_siege_state(world: &World, oid: i32) -> bool {
    let clan_id = clan_of_or_zero(world, oid);
    clan_id != 0
        && world
            .sieges
            .values()
            .any(|s| s.in_progress && s.is_registered(clan_id))
}

pub(crate) fn is_in_siege(world: &World, oid: i32) -> bool {
    let Some(castle_id) = active_siege_residence(world, oid) else {
        return false;
    };
    let clan_id = clan_of_or_zero(world, oid);
    clan_id != 0
        && world
            .sieges
            .get(&castle_id)
            .is_some_and(|s| s.is_registered(clan_id))
}

/// Both creatures stand in the *same* castle's active siege zone (Java
/// `SiegeZone` active → siege PvP).
fn in_active_siege_together(world: &World, a_oid: i32, b_oid: i32) -> bool {
    matches!(
        (active_siege_residence(world, a_oid), active_siege_residence(world, b_oid)),
        (Some(a), Some(b)) if a == b
    )
}

/// Java `Player.isOnDarkSide()`: the player's clan owns a castle and that
/// castle is on the dark side.
pub(crate) fn is_on_dark_side(world: &World, object_id: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&object_id)
        .and_then(|p| world.clans.get(&p.clan_id))
        .filter(|c| c.castle_id != 0)
        .and_then(|c| world.castle(c.castle_id))
        .is_some_and(|c| c.side == crate::model::castle::CastleSide::Dark)
}

/// Java `Playable.checkIfPvP(target)`: is this a *legitimate* PvP engagement —
/// one that shortens the attacker's flag to `PVP_PVP_TIME`, and (on a kill)
/// costs them no karma?
///
/// True when the target is already "in PvP": a PK, currently flagged, or of a
/// clan whose castle is on the dark side. **Party mates are explicitly not**
/// — killing one is a PK. A MUTUAL clan war makes the kill lawful (the tail
/// below).
pub(crate) fn check_if_pvp(world: &World, self_oid: i32, target_oid: i32) -> bool {
    if self_oid == target_oid {
        return false;
    }
    if is_pk(world, target_oid)
        || flag_of(world, target_oid) > 0
        || is_on_dark_side(world, target_oid)
    {
        return true;
    }
    // Party mates are not PvP, whatever their clans are to each other.
    let party = |oid: i32| command_channel::party_id_of(world, oid);
    if party(self_oid).is_some() && party(self_oid) == party(target_oid) {
        return false;
    }
    // The clan-war leg (Java `Playable.checkIfPvP`'s tail): a MUTUAL war
    // between the clans makes the kill lawful.
    // Java skips the whole leg for academy members on either side
    // (`isAcademyMember`, pledge type -1).
    let clan_of = |oid: i32| {
        world
            .objects
            .get_component::<Player>(&oid)
            .filter(|p| p.pledge_type != -1)
            .map(|p| p.clan_id)
            .unwrap_or(0)
    };
    clans::mutual_war_between(world, clan_of(self_oid), clan_of(target_oid))
}

/// Both in a party, both parties in a command channel, and the *same* one —
/// Java's `getParty().getCommandChannel() == attacker.getParty().getCommandChannel()`
/// with all four null-guards. Two soloists are not friends; two parties with no
/// channel are not friends.
fn same_command_channel(world: &World, a_oid: i32, b_oid: i32) -> bool {
    let cc = |oid: i32| {
        command_channel::party_id_of(world, oid)
            .and_then(|pid| command_channel::cc_id_of_party(world, pid))
    };
    match (cc(a_oid), cc(b_oid)) {
        (Some(x), Some(y)) => x == y,
        _ => false,
    }
}

/// Java `Player.isAutoAttackable(attacker)`, in Java's order: may `attacker`
/// hit this player without Ctrl? `attacker` is whatever acts — a player, a
/// summon (Java's `attacker.asPlayer()` is its owner, but `isPlayer()`, the
/// party roster and the clan roster test the summon itself), or an NPC.
///
/// 1. An invisible or `UNTARGETABLE` player: no.
/// 2. Oneself, one's own pet or servitor: no. (**J** Java's servitor test is
///    `attacker.hasServitor(attacker.getObjectId())`, never true; the port
///    asks what it means, whether the attacker is this player's servitor.)
/// 3. A `FriendlyMob`: no. A monster: yes.
/// 4. A playable in the same running duel: yes.
/// 5. A party member: no.
/// 6. A player in the Olympiad: only its opponent once the battle is on.
/// 7. A player on an event: on a solo event yes, otherwise the other team.
/// 8. A playable: no in a peace or `NO_PVP` zone; no inside the same command channel
///    (`AltCommandChannelFriends`); the castle-siege sides (two defender
///    clans no, two attacker clans only after the first mid victory); the
///    clan war (MUTUAL, or a declaration whose declaring clan is this
///    player's — the declared-on side may strike back); an arena (both in a
///    PvP zone and not both in a siege zone); no for a clan mate or an
///    alliance mate; yes inside a running siege zone; yes for a player of
///    the other side of the Good-vs-Evil custom (`EnableFactionSystem`, off
///    on the dist).
/// 9. A siege `Defender`: if this player's clan is a besieger here. A town
///    `Guard`: a faction guard of the other side ([`faction_guard_hostile`]),
///    else a PK only.
/// 10. Anything else: a PK or a flagged player.
///
/// Left: `wantsPeace` (never set at this revision, always 0).
pub(crate) fn is_player_auto_attackable(world: &World, attacker_oid: i32, target_oid: i32) -> bool {
    use crate::game_loop::npc::npc_template;
    use crate::game_loop::servitor::owner_of;

    if world
        .objects
        .get_component::<crate::model::components::player::AdminFlags>(&target_oid)
        .is_some_and(|f| f.hidden)
        || crate::game_loop::skills::abnormal::is_untargetable(world, target_oid)
    {
        return false;
    }
    if attacker_oid == target_oid || owner_of(world, attacker_oid) == Some(target_oid) {
        return false;
    }
    let template = npc_template(world, attacker_oid);
    if template.is_some_and(|t| t.type_name == "FriendlyMob") {
        return false;
    }
    let playable = crate::game_loop::helpers::is_playable(world, attacker_oid);
    // An NPC without a template answers as a monster, as before.
    if !playable && combat::is_npc_oid(attacker_oid) && template.is_none_or(|t| t.is_monster()) {
        return true;
    }
    // `attacker.asPlayer()`: the player, or a summon's owner.
    let attacker_player = acting_player(world, attacker_oid);
    let attacker_is_player = world.objects.has_component::<Player>(&attacker_oid);
    if playable && combat::duel::duelling_each_other(world, target_oid, attacker_player) {
        return true;
    }
    let party = |oid: i32| command_channel::party_id_of(world, oid);
    if attacker_is_player && party(target_oid).is_some() && party(target_oid) == party(attacker_oid)
    {
        return false;
    }
    if attacker_is_player && crate::game_loop::olympiad::in_match(world, attacker_oid) {
        return crate::game_loop::olympiad::matches::is_fighting(world, target_oid)
            && crate::game_loop::olympiad::matches::same_match(world, attacker_oid, target_oid);
    }
    let team = |oid: i32| {
        world
            .objects
            .get_component::<Player>(&oid)
            .map_or(0, |p| p.team)
    };
    if crate::game_loop::events::tvt::is_on_event(world, target_oid) {
        let solo = world
            .objects
            .get_component::<Player>(&target_oid)
            .is_some_and(|p| p.on_solo_event);
        return solo || team(target_oid) != team(attacker_oid);
    }
    if playable {
        if in_peace(world, target_oid) {
            return false;
        }
        // A summon is in its owner's party (`Summon.getParty`).
        if world.cfg.character.alt_command_channel_friends
            && same_command_channel(world, attacker_player, target_oid)
        {
            return false;
        }
        let target_clan = clan_of_or_zero(world, target_oid);
        let attacker_clan = clan_of_or_zero(world, attacker_player);
        if target_clan != 0 && attacker_clan != 0 {
            // `SiegeManager.getSiege(x, y, z)`: a running castle siege where
            // this player stands, wherever the attacker is.
            if target_clan != attacker_clan
                && let Some(castle_id) = active_siege_residence(world, target_oid)
                    .filter(|&id| !crate::data::zone_data::is_fort(id))
                && let Some(siege) = world.sieges.get(&castle_id)
            {
                if siege.is_defender(attacker_clan) && siege.is_defender(target_clan) {
                    return false;
                }
                if siege.is_attacker(attacker_clan) && siege.is_attacker(target_clan) {
                    return world
                        .castles
                        .iter()
                        .find(|c| c.id == castle_id)
                        .is_some_and(|c| c.first_mid_victory);
                }
            }
            let academy = world
                .objects
                .get_component::<Player>(&target_oid)
                .is_some_and(|p| p.pledge_type == -1);
            if !academy
                && let Some(war) = clans::wars::war_between(world, attacker_clan, target_clan)
            {
                use crate::model::clan::ClanWarState;
                let declared = matches!(
                    war.state,
                    ClanWarState::Declaration | ClanWarState::BloodDeclaration
                );
                if war.state == ClanWarState::Mutual || (declared && war.attacker_id == target_clan)
                {
                    return true;
                }
            }
        }
        let in_siege = |oid: i32| active_siege_residence(world, oid).is_some();
        let both_pvp =
            inside_pvp_zone(world, target_oid) && inside_pvp_zone(world, attacker_player);
        let both_siege = in_siege(target_oid) && in_siege(attacker_player);
        if both_pvp && !both_siege {
            return true;
        }
        if attacker_is_player && target_clan != 0 && target_clan == attacker_clan {
            return false;
        }
        let ally = |oid: i32| {
            world
                .objects
                .get_component::<Player>(&oid)
                .map_or(0, |p| p.ally_id)
        };
        if attacker_is_player && ally(target_oid) != 0 && ally(target_oid) == ally(attacker_oid) {
            return false;
        }
        if both_pvp && both_siege {
            return true;
        }
        // `FACTION_SYSTEM_ENABLED && ((isGood() && attackerPlayer.isEvil()) ||
        // (isEvil() && attackerPlayer.isGood()))`: the other side is open.
        if good_evil::enabled(world) && good_evil::opposed(world, target_oid, attacker_player) {
            return true;
        }
    }
    if let Some(t) = template.filter(|_| !playable) {
        if t.type_name == "Defender" {
            let clan = clan_of_or_zero(world, target_oid);
            return clan != 0
                && active_siege_residence(world, target_oid)
                    .filter(|&id| !crate::data::zone_data::is_fort(id))
                    .and_then(|id| world.sieges.get(&id))
                    .is_some_and(|s| s.is_attacker(clan));
        }
        // `attacker instanceof Guard`: the faction guard of the other side
        // (`FactionSystem.ini`, off on the dist), then "Guards attack only PK
        // players".
        if t.is_guard() {
            return faction_guard_hostile(world, target_oid, attacker_oid)
                || is_pk(world, target_oid);
        }
    }
    is_pk(world, target_oid) || flag_of(world, target_oid) > 0
}

/// The faction-guard test of `Guard.isAutoAttackable`, `Guard.onAction` and
/// `Player.isAutoAttackable`'s `Guard` arm: with `EnableFactionSystem` and
/// `EnableFactionGuards`, a good player and a guard whose template is of the
/// evil team's clan (`isClan(FACTION_EVIL_TEAM_NAME)`, the generic `ALL` clan
/// included), or an evil player and a guard of the good team's. The caller
/// has checked the guard is a `Guard`. Off on this dist.
pub(crate) fn faction_guard_hostile(world: &World, player_oid: i32, guard_oid: i32) -> bool {
    let cfg = &world.cfg.custom_misc;
    if !cfg.faction_system_enabled || !cfg.faction_guards_enabled {
        return false;
    }
    let Some(player) = world.objects.get_component::<Player>(&player_oid) else {
        return false;
    };
    let Some(template) = crate::game_loop::npc::npc_template(world, guard_oid) else {
        return false;
    };
    (player.is_good && template.is_clan(std::slice::from_ref(&cfg.faction_evil_team_name)))
        || (player.is_evil && template.is_clan(std::slice::from_ref(&cfg.faction_good_team_name)))
}

/// Java `Creature.getActingPlayer()` — the player behind an actor.
///
/// A player is their own acting player; a **summon's** is its owner (Java
/// `Summon.getActingPlayer()` returns `_owner`). Everything else has none, and
/// is returned unchanged so caller guards still reject it.
///
/// The port had no equivalent, so every rule expressed in Java as "do X to
/// `getActingPlayer()`" silently skipped summons. PvP flagging was the case
/// with teeth: a player could attack through their pet and never go purple,
/// leaving the victim unable to retaliate without taking the karma.
/// Java `PlayableAI`'s Blessing of Protection pair, shared by the attack and
/// bad-cast intentions: a chaotic character 10+ levels above a blessed newbie
/// cannot touch them, and the blessed newbie cannot touch a chaotic character
/// 10+ levels above either. Both ends resolve through [`acting_player`] (a
/// summon fights with its owner's karma and blessing), the blessing is the
/// `PK_PROTECT` abnormal Blessing of Protection (5182) lands, and a PVP zone
/// on the target suspends the whole thing — exactly Java's four conditions.
pub(crate) fn protection_blessing_blocks(world: &World, actor: i32, target: i32) -> bool {
    let a = acting_player(world, actor);
    let t = acting_player(world, target);
    let (Some(ap), Some(tp)) = (
        world.objects.get_component::<Player>(&a),
        world.objects.get_component::<Player>(&t),
    ) else {
        return false;
    };
    if crate::game_loop::space::zones::has_zone_flag(
        world,
        t,
        crate::data::zone_data::ZoneKind::Pvp,
    ) {
        return false;
    }
    let blessed =
        |oid: i32| crate::game_loop::skills::abnormal::has_abnormal_type(world, oid, "PK_PROTECT");
    (blessed(t) && ap.level - tp.level >= 10 && ap.reputation < 0)
        || (blessed(a) && tp.level - ap.level >= 10 && tp.reputation < 0)
}

/// Java `PlayableAI`'s cursed-weapon refusals, run after the blessing pair
/// with the same INCORRECT_TARGET answer. Both ends resolve through
/// [`acting_player`]. The attack intention refuses a wielder's target at
/// level 20 or below and a level-20-or-below attacker of a wielder; the
/// bad-cast intention (`cast`) only knows the second case, but refuses it when
/// **either** side is at level 20 or below — Java's two methods differ, and
/// both are kept as written.
pub(crate) fn cursed_weapon_blocks(world: &World, actor: i32, target: i32, cast: bool) -> bool {
    let a = acting_player(world, actor);
    let t = acting_player(world, target);
    let (Some(ap), Some(tp)) = (
        world.objects.get_component::<Player>(&a),
        world.objects.get_component::<Player>(&t),
    ) else {
        return false;
    };
    let target_cursed = tp.cursed_weapon_equipped_id != 0;
    if cast {
        target_cursed && (ap.level <= 20 || tp.level <= 20)
    } else {
        (target_cursed && ap.level <= 20) || (ap.cursed_weapon_equipped_id != 0 && tp.level <= 20)
    }
}

pub(crate) fn acting_player(world: &World, object_id: i32) -> i32 {
    crate::game_loop::servitor::owner_of(world, object_id)
        // A symbol totem (`EffectPoint`) also acts as its summoner — Java's
        // `EffectPoint.getActingPlayer()` returns `_owner`.
        .or_else(|| {
            world
                .objects
                .get_component::<crate::model::components::summons::SummonerRef>(&object_id)
                .map(|s| s.0)
        })
        .unwrap_or(object_id)
}

/// Java `Player.updatePvPStatus()` (no target): self-flag from a "supporting"
/// action (buffing a monster or a flagged/PK player). No-op inside a PVP zone.
pub(crate) fn update_pvp_status(world: &mut World, object_id: i32) {
    // `if (isInsideZone(ZoneId.PVP)) return;` — no flag inside an arena, nor in
    // an active siege zone (siege participants use siege relations, not flags).
    if in_pvp_zone(world, object_id) || active_siege_residence(world, object_id).is_some() {
        return;
    }
    let ticks = world.cfg.pvp.normal_ticks();
    set_flag_lasts(world, object_id, ticks);
}

/// Java `Player.updatePvPStatus(Creature target)`: flag the actor for a hostile
/// action toward a player `target`. Duration is `PVP_PVP_TIME` when the target
/// is already in PvP (`checkIfPvP`), else `PVP_NORMAL_TIME`.
pub(crate) fn update_pvp_status_target(world: &mut World, object_id: i32, target_oid: i32) {
    // Java flags `getActingPlayer()`, and a `Summon`'s is its **owner** — so
    // setting your pet or servitor on another player flags *you*. Resolving
    // here rather than at each call site is what `getActingPlayer()` buys:
    // every flagging path gets the summon case for free.
    let object_id = acting_player(world, object_id);
    // `target.asPlayer()`: hitting another player's servitor or pet flags the
    // attacker exactly as hitting its owner would. The zone tests below stay
    // on the target itself, as in Java.
    let target_player = acting_player(world, target_oid);

    // The target must resolve to a player, and can't be the actor itself.
    if object_id == target_player || !world.objects.has_component::<Player>(&target_player) {
        return;
    }
    // `FACTION_SYSTEM_ENABLED && target.isPlayer()` and the two on opposite
    // sides: fighting the other side raises no flag. (Hitting its servitor
    // still does: Java tests the target itself.)
    if good_evil::enabled(world)
        && target_oid == target_player
        && good_evil::opposed(world, object_id, target_player)
    {
        return;
    }
    // `if (_isInDuel && (targetPlayer.getDuelId() == getDuelId())) return;`
    if combat::duel::are_dueling(world, object_id, target_player) {
        return;
    }
    // `(!isInsideZone(PVP) || !target.isInsideZone(PVP)) && target.reputation >= 0`:
    // no flag when both stand in an arena, and no flag for attacking a PK
    // (a PK is freely attackable). A summon carries no cached zone flags, so
    // its arena test asks the zone index.
    let target_in_arena = if target_oid == target_player {
        in_pvp_zone(world, target_oid)
    } else {
        crate::game_loop::space::zones::in_zone(
            world,
            target_oid,
            crate::data::zone_data::ZoneKind::Pvp,
        )
    };
    if in_pvp_zone(world, object_id) && target_in_arena {
        return;
    }
    // Same carve-out for a shared active siege zone.
    if in_active_siege_together(world, object_id, target_oid) {
        return;
    }
    if is_pk(world, target_player) {
        return;
    }
    let ticks = if check_if_pvp(world, object_id, target_player) {
        world.cfg.pvp.pvp_ticks()
    } else {
        world.cfg.pvp.normal_ticks()
    };
    set_flag_lasts(world, object_id, ticks);
}

/// Siege relation bits for `subject` as `other` sees them — Java
/// `Player.getRelation(target)`'s `_siegeState != 0` block, where `this` is the
/// subject the packet describes.
///
/// **Argument order is load-bearing.** The bits describe the *subject*: INSIEGE
/// appears only if the subject is a registered participant, ATTACKER only if
/// the subject is a besieger. Only the ENEMY-vs-ALLY choice is symmetric. The
/// previous zone-derived implementation *was* symmetric, so the call sites
/// could pass either order; they can't now.
fn siege_relation_bits(world: &World, subject_oid: i32, other_oid: i32) -> i32 {
    let subject_state = siege_state_of(world, subject_oid);
    if subject_state == 0 {
        return 0;
    }
    let mut bits = RELATION_INSIEGE;
    if subject_state == siege_state_of(world, other_oid) {
        bits |= RELATION_ALLY;
    } else {
        bits |= RELATION_ENEMY;
    }
    if subject_state == ATTACKER_SIDE {
        bits |= RELATION_ATTACKER;
    }
    bits
}

/// Java `Player.getSiegeState()`.
fn siege_state_of(world: &World, object_id: i32) -> u8 {
    world
        .objects
        .get_component::<Player>(&object_id)
        .map(|p| p.siege_state)
        .unwrap_or(0)
}

/// Java `Player.isSiegeFriend(target)`: both carry the same siege state for
/// the same castle, the asker stands on a running siege's field, and the two
/// are defenders — or attackers before the castle's first mid victory, or
/// attackers of a castle nobody owns.
pub(crate) fn is_siege_friend(world: &World, player_oid: i32, target_oid: i32) -> bool {
    let Some((state, side)) = world
        .objects
        .get_component::<Player>(&player_oid)
        .map(|p| (p.siege_state, p.siege_side))
    else {
        return false;
    };
    // "If i'm natural or not in siege zone, not friends."
    if state == 0 || active_siege_residence(world, player_oid).is_none() {
        return false;
    }
    // `CastleManager.getCastleById(_siegeSide)`: a fortress side has none.
    let Some(first_mid_victory) = world
        .castles
        .iter()
        .find(|c| c.id == side)
        .map(|c| c.first_mid_victory)
    else {
        return false;
    };
    if target_oid == player_oid {
        return false;
    }
    let Some(target) = world.objects.get_component::<Player>(&target_oid) else {
        return false;
    };
    // "If target isn't on same siege or not on same state, not friends."
    if target.siege_side != side || target.siege_state != state {
        return false;
    }
    if state == ATTACKER_SIDE {
        // "Check first castle mid victory."
        if !first_mid_victory {
            return true;
        }
        // "Attackers are considered friends only if castle has no owner."
        return siege::owner_clan_id_opt(world, side).is_none();
    }
    // "Both are defenders, friends."
    true
}

/// Java `Player.getRelation(viewer)` in full: the [`player_info::relation_to`]
/// bits plus the siege and clan-war bits it computes inline.
pub(crate) fn full_relation(world: &World, subject_oid: i32, viewer_oid: i32) -> i32 {
    player_info::relation_to(world, subject_oid, viewer_oid)
        | siege_relation_bits(world, subject_oid, viewer_oid)
        | clans::war_relation_bits(world, subject_oid, viewer_oid)
}

/// The `SEND_MULTI` `RelationChanged` Java builds for a player as one viewer
/// sees it: the player, then its pet, then its servitors (`rc.addRelation`
/// for each), all with the player's relation, attackability, reputation and
/// pvp flag — a summon reports its owner's (`Summon.getReputation` /
/// `getPvpFlag`). An invisible player is left out (`addRelation`'s skip),
/// which leaves its summons alone in the packet.
fn relation_packet(
    world: &World,
    subject_oid: i32,
    relation: i32,
    auto_attackable: bool,
) -> Vec<u8> {
    let (reputation, pvp_flag) = relation_parts(world, subject_oid);
    let hidden = world
        .objects
        .get_component::<crate::model::components::player::AdminFlags>(&subject_oid)
        .is_some_and(|f| f.hidden);
    let summons = crate::game_loop::servitor::pet::pet_of(world, subject_oid)
        .into_iter()
        .chain(crate::game_loop::servitor::servitors_of(world, subject_oid));
    let entries: Vec<server_packets::Relation> = (!hidden)
        .then_some(subject_oid)
        .into_iter()
        .chain(summons)
        .map(|object_id| server_packets::Relation {
            object_id,
            relation,
            auto_attackable,
            reputation,
            pvp_flag,
        })
        .collect();
    server_packets::relation_changed_multi(&entries)
}

/// Java `Player.sendInfo`'s `RelationChanged` half: how `subject` (and its
/// summons) relate to `viewer` right now — the clan-leader crown
/// (`RELATION_LEADER`), clan/party bits, the siege enemy state — plus whether
/// `subject` is attackable by `viewer`. Emitted next to every `CharInfo` so a
/// clan leader's crown shows the moment they come into view, not only inside a
/// siege zone (the crown rides `RelationChanged`, since `CharInfo` carries no
/// is-leader field).
pub(crate) fn sendinfo_relation_changed(
    world: &World,
    subject_oid: i32,
    viewer_oid: i32,
) -> Vec<u8> {
    relation_packet(
        world,
        subject_oid,
        full_relation(world, subject_oid, viewer_oid),
        is_player_auto_attackable(world, viewer_oid, subject_oid),
    )
}

/// The two viewer-**independent** halves of a `RelationChanged` — reputation
/// and pvp flag. The relation bitmask itself is not here: it depends on who is
/// looking (`player_info::relation_to`), so hoisting it out of a per-viewer loop is
/// what made every onlooker see a player's party membership.
fn relation_parts(world: &World, oid: i32) -> (i32, u8) {
    let Some(p) = world.objects.get_component::<Player>(&oid) else {
        return (0, 0);
    };
    (p.reputation, flag_of(world, oid))
}

/// Java `Player.broadcastRelationChanged`, for the siege case: refresh how
/// `object_id` and every nearby player relate now, per-viewer (siege enemy/ally
/// is viewer-dependent). Sent on siege-zone enter/exit so the client shows — or
/// clears — the attackable state that neither `CharInfo` nor the pvp-flag path
/// carries. Without it, a combatant entering the zone never appears attackable.
pub(crate) fn broadcast_siege_relation(world: &World, object_id: i32) {
    let Some(my_region) = region_cell_of(world, object_id) else {
        return;
    };
    let my_client = client_for_player(world, object_id);
    for cs in world.clients.values() {
        let ClientSession::InGame(s) = cs else {
            continue;
        };
        let viewer = s.player_object_id();
        if viewer == object_id {
            continue;
        }
        let Some(vr) = region_cell_of(world, viewer) else {
            continue;
        };
        if !regions_adjacent(my_region, vr) {
            continue;
        }
        // How `object_id` relates to (and is attackable by) this viewer.
        cs.send(sendinfo_relation_changed(world, object_id, viewer));
        // The reverse, so `object_id`'s own client sees the viewer too.
        if let Some(mc) = my_client {
            send_to_client(
                world,
                mc,
                sendinfo_relation_changed(world, viewer, object_id),
            );
        }
    }
}

/// Java `SiegeZone.onExit`'s `if (player.getPvpFlag() == 0) startPvPFlag()`:
/// leaving an active siege zone raises the flag on a currently-unflagged player
/// (for `PVP_NORMAL_TIME`), which the `PvpFlagTaskManager` then blinks out. An
/// already-flagged player keeps their existing (unrefreshed) timer.
pub(crate) fn start_pvp_flag_on_siege_exit(world: &mut World, object_id: i32) {
    if flag_of(world, object_id) == 0 {
        let ticks = world.cfg.pvp.normal_ticks();
        set_flag_lasts(world, object_id, ticks);
    }
}

/// Refresh the flag expiry to `now + ticks` and turn the flag on if it was off
/// (`setPvpFlagLasts` + `if (_pvpFlag == 0) startPvPFlag()`).
fn set_flag_lasts(world: &mut World, object_id: i32, ticks: u64) {
    let expires = world.tick + ticks;
    let Some(st) = world.objects.get_component_mut::<PvpState>(&object_id) else {
        return;
    };
    st.expires_tick = expires;
    if st.flag == 0 {
        update_pvp_flag(world, object_id, 1);
    }
}

/// Java `Player.updatePvPFlag(value)`: set the flag byte (if changed) and
/// broadcast the new state — `StatusUpdate(PVP_FLAG)` to self + nearby, and a
/// `RelationChanged` to nearby players so the name recolors. The per-viewer
/// `RelationCache` de-dup is skipped (flag changes are rare: on, 1→2, →0).
pub(crate) fn update_pvp_flag(world: &mut World, object_id: i32, value: u8) {
    {
        let Some(st) = world.objects.get_component_mut::<PvpState>(&object_id) else {
            return;
        };
        if st.flag == value {
            return;
        }
        st.flag = value;
    }
    crate::game_loop::npc::doppelganger::sync_pvp_flag(world, object_id, value);
    let reputation = world
        .objects
        .get_component::<Player>(&object_id)
        .map_or(0, |p| p.reputation);
    // StatusUpdate(PVP_FLAG) → self + everyone nearby.
    broadcast::broadcast_including_self(
        world,
        object_id,
        &server_packets::status_update(
            object_id,
            true,
            0,
            &[(server_packets::status_update_type::PVP_FLAG, value as i32)],
        ),
    );
    // `if (hasSummon())`: the owner's own client hears its summons' new flag
    // (`rc.addRelation(summon, getRelation(this), false)`).
    let own_summons: Vec<server_packets::Relation> =
        crate::game_loop::servitor::pet::pet_of(world, object_id)
            .into_iter()
            .chain(crate::game_loop::servitor::servitors_of(world, object_id))
            .map(|summon| server_packets::Relation {
                object_id: summon,
                relation: full_relation(world, object_id, object_id),
                auto_attackable: false,
                reputation,
                pvp_flag: value,
            })
            .collect();
    if !own_summons.is_empty() {
        crate::game_loop::helpers::send_to_player(
            world,
            object_id,
            server_packets::relation_changed_multi(&own_summons),
        );
    }
    // The visible-player loop: `isVisibleFor`, then the `RelationCache`
    // check, which also records what each onlooker now knows.
    crate::game_loop::character::player_info::refresh_relations_to_onlookers(world, object_id);
}

/// Java `PvpFlagTaskManager.run` (1 s cadence): expire flags whose time ran
/// out, and blink (value 2) those in their final 20 s. Presence-filtered to
/// players carrying a live flag.
pub(crate) fn pvp_flag_tick(world: &mut World) {
    let now = world.tick;
    let mut ended: Vec<i32> = Vec::new();
    let mut blink: Vec<i32> = Vec::new();
    let mut solid: Vec<i32> = Vec::new();
    world
        .objects
        .for_each_mut::<(&Player, &PvpState)>(|(p, st)| {
            if st.flag == 0 {
                return;
            }
            if now >= st.expires_tick {
                ended.push(p.object_id);
            } else if now >= st.expires_tick.saturating_sub(PVP_BLINK_TICKS) {
                if st.flag != 2 {
                    blink.push(p.object_id);
                }
            } else if st.flag != 1 {
                solid.push(p.object_id);
            }
        });
    for oid in ended {
        // stopPvPFlag → updatePvPFlag(0). The expiry stays; flag == 0 is the
        // "not flagged" state.
        update_pvp_flag(world, oid, 0);
    }
    for oid in blink {
        update_pvp_flag(world, oid, 2);
    }
    for oid in solid {
        update_pvp_flag(world, oid, 1);
    }
}

// ---------------------------------------------------------------------------
// Kill consequences (`Player.onKillUpdatePvPReputation`)
// ---------------------------------------------------------------------------

/// Java `Formulas.calculateKarmaGain(pkCount, isSummon)` — how much reputation
/// a player loses for an unlawful kill, the `isSummon == false` half: a flat
/// 43 200 above 180 kills, and the two rising brackets below that. The summon
/// half is [`calculate_summon_karma_gain`]. (Reputation is stored negative,
/// so the caller *subtracts* this.)
pub(crate) fn calculate_karma_gain(pk_count: i32) -> i32 {
    if pk_count < 99 {
        (((pk_count as f64 * 0.5) + 1.0) * 60.0 * 12.0) as i32
    } else if pk_count < 180 {
        (((pk_count as f64 * 0.125) + 37.75) * 60.0 * 12.0) as i32
    } else {
        43_200
    }
}

/// Java `Formulas.calculateKarmaGain(pkCount, true)` — the karma for killing
/// another player's servitor or pet: `((pkCount × 0.375) + 1) × 60 × 4 − 150`,
/// at most 10 800.
///
/// Fixed Java bug: Java computes this and then falls through into the player
/// brackets, which overwrite it (only a result above the 10 800 cap returns
/// early), so a slain summon cost as much as a slain player. The port keeps
/// the summon value.
pub(crate) fn calculate_summon_karma_gain(pk_count: i32) -> i32 {
    ((((pk_count as f64 * 0.375) + 1.0) * 60.0 * 4.0) as i32 - 150).min(10_800)
}

pub(crate) fn get_killer_rep_and_pk(world: &mut World, killer_oid: i32) -> Option<(i32, i32)> {
    let p = world.objects.get_component::<Player>(&killer_oid)?;
    Some((p.reputation, p.pk_kills))
}
/// `Player.onPlayerKill(Playable target)` — the counters and karma a kill
/// moves. Called from the victim's death path with their killer; the victim is
/// a player or another player's servitor or pet (`Playable.doDie`).
///
/// Three outcomes, in Java's order:
/// 1. a **legitimate PvP** kill (the victim's player was flagged or a PK) →
///    reputation back for killing a PK within ±10 levels, and `pvp_kills++`;
/// 2. otherwise, a killer with **positive reputation and no prior PKs** has it
///    reset to 0 — the "first offence" grace;
/// 3. otherwise a real **PK**: karma is added (reputation goes down) and
///    `pk_kills++`.
///
/// The counters and the title ladder move only when the victim is the player
/// itself (`target.isPlayer()`); a slain summon moves reputation alone.
///
/// Nothing happens at all in an Olympiad match, in a duel, or when either
/// side is inside a PVP zone — an arena or a running siege.
pub(crate) fn on_kill_update_pvp_reputation(world: &mut World, killer_oid: i32, victim_oid: i32) {
    // `killer.asPlayer()` and `target.asPlayer()`: a summon stands for its
    // owner on both sides.
    let killer_oid = acting_player(world, killer_oid);
    let target_is_player = world.objects.has_component::<Player>(&victim_oid);
    // `target.isPlayable()`: a player, or a servitor or pet.
    let killed_player = if target_is_player {
        victim_oid
    } else {
        match crate::game_loop::servitor::owner_of(world, victim_oid) {
            Some(owner) => owner,
            None => return,
        }
    };
    if killer_oid == killed_player
        || !world.objects.has_component::<Player>(&killer_oid)
        || !world.objects.has_component::<Player>(&killed_player)
    {
        return;
    }
    // Java `onPlayerKill`'s **first** branch, ahead of the olympiad, duel,
    // siege and PVP-zone bails: a cursed-weapon wielder scores the weapon and
    // `return`s, so the kill never awards pvp kills, never adds karma and
    // never counts as a PK. Placed here for that ordering — moving it below the
    // zone check would silently stop cursed kills scoring inside an arena.
    if cursed_weapon::on_player_kill(world, killer_oid, victim_oid) {
        return;
    }
    // "Olympiad support".
    if crate::game_loop::olympiad::in_match(world, killer_oid)
        || crate::game_loop::olympiad::in_match(world, killed_player)
    {
        return;
    }
    // "Duel support".
    if combat::duel::is_in_duel(world, killer_oid) && combat::duel::is_in_duel(world, killed_player)
    {
        return;
    }
    // "If both players are in SIEGE zone just increase siege kills/deaths."
    // `Clan.addSiegeKill` / `addSiegeDeath`, unless the two are siege friends
    // and only when both have a clan. The counters are the clans' own
    // (`World::siege_kill_counts`): which siege zone each stands in, and
    // whether either clan is registered for it, does not matter. A slain
    // summon skips this branch in Java and is stopped by the PVP test below,
    // which an active siege zone also satisfies.
    if target_is_player
        && active_siege_residence(world, killer_oid).is_some()
        && active_siege_residence(world, killed_player).is_some()
    {
        if !is_siege_friend(world, killer_oid, killed_player) {
            let (killer_clan, killed_clan) = (
                clan_of_or_zero(world, killer_oid),
                clan_of_or_zero(world, killed_player),
            );
            if killer_clan != 0 && killed_clan != 0 {
                // `_clan.addSiegeKill()` + `targetClan.addSiegeDeath()`.
                world.siege_kill_counts.entry(killer_clan).or_default().0 += 1;
                world.siege_kill_counts.entry(killed_clan).or_default().1 += 1;
            }
        }
        return;
    }
    // "Do nothing when in PVP zone." — the killer's player, and the target
    // itself. A summon carries no cached zone flags, so its arena test asks
    // the zone index.
    if inside_pvp_zone(world, killer_oid)
        || inside_pvp_zone(world, victim_oid)
        || (!target_is_player
            && crate::game_loop::space::zones::in_zone(
                world,
                victim_oid,
                crate::data::zone_data::ZoneKind::Pvp,
            ))
    {
        return;
    }

    let legitimate = check_if_pvp(world, killer_oid, killed_player);

    let Some((killer_rep, killer_pk)) = get_killer_rep_and_pk(world, killer_oid) else {
        return;
    };
    let victim_rep = world
        .objects
        .get_component::<Player>(&killed_player)
        .map_or(0, |p| p.reputation);
    let level_diff = {
        let v = world
            .objects
            .get_component::<Player>(&killed_player)
            .map_or(0, |p| p.level);
        let k = world
            .objects
            .get_component::<Player>(&killer_oid)
            .map_or(0, |p| p.level);
        v - k
    };

    // Every reputation change goes through `set_reputation`, Java's
    // `Player.setReputation`: it clamps to `Config.MAX_REPUTATION` (0 here,
    // which is what stops reputation ever going positive on this dist) and
    // tells the player the new value.
    let reputation_increase = world.cfg.pvp.reputation_increase;
    if legitimate {
        // Killing a PK within ±10 levels earns reputation back.
        if victim_rep < 0 && killer_rep >= 0 && level_diff < 11 && level_diff > -11 {
            set_reputation(world, killer_oid, killer_rep + reputation_increase);
        }
        if target_is_player {
            if let Some(p) = world.objects.get_component_mut::<Player>(&killer_oid) {
                p.pvp_kills += 1;
            }
            // `updatePvpTitleAndColor(true)` — the `Custom/PvpTitleColor.ini`
            // ladder, applied right after the counter moves so a player
            // crossing a threshold is renamed on the spot. Java calls it on
            // this arm only: a PK kill does not touch the title.
            update_pvp_title_and_color(world, killer_oid, false);
        }
    } else {
        let counts_as_pk = if killer_rep > 0 && killer_pk == 0 {
            // First offence with positive reputation: reset rather than punish.
            set_reputation(world, killer_oid, 0);
            true
        } else if !good_evil::enabled(world)
            || good_evil::same_side(world, killer_oid, killed_player)
        {
            let gain = if target_is_player {
                calculate_karma_gain(killer_pk)
            } else {
                calculate_summon_karma_gain(killer_pk)
            };
            set_reputation(world, killer_oid, killer_rep - gain);
            true
        } else {
            // With `EnableFactionSystem` (off on the dist) only a kill on
            // one's own side costs karma and counts as a PK: the other side,
            // and a player on no side, are fair game.
            false
        };
        if counts_as_pk
            && target_is_player
            && let Some(p) = world.objects.get_component_mut::<Player>(&killer_oid)
        {
            p.pk_kills += 1;
        }
    }

    // `broadcastUserInfo(UserInfoType.SOCIAL)` — the name/title colour and the
    // karma flag other clients draw come from here.
    player_info::broadcast_user_info_of(world, killer_oid, &[crate::enums::UserInfoType::Social]);

    // `onPlayerKill`'s last line: a fresh PK can push the killer past a
    // `pkCount` or `chaotic` gate on something they are wearing.
    crate::game_loop::items::check_item_restriction(world, killer_oid);
}

/// Java `Player.updatePvpTitleAndColor` — the five-rung ladder from
/// `Custom/PvpTitleColor.ini`. Java wraps each title in `®` and only ever
/// *raises* a player (there is no arm that clears the title back), so a
/// demotion is impossible and a player below the first rung keeps whatever
/// title they had.
///
/// `broadcast` mirrors Java's parameter: the kill path broadcasts through its
/// own `broadcastUserInfo` a line later, the enter-world path does not.
///
/// Off while `EnableFactionSystem` is on: the sides wear their own colours.
pub(crate) fn update_pvp_title_and_color(world: &mut World, player_oid: i32, broadcast: bool) {
    if good_evil::enabled(world) {
        return;
    }
    let Some(kills) = world
        .objects
        .get_component::<Player>(&player_oid)
        .map(|p| p.pvp_kills)
    else {
        return;
    };
    let Some(rank) = world.cfg.pvp_title_color.rank_for(kills) else {
        return;
    };
    let (title, color) = (
        crate::model::player_title(&format!("® {} ®", rank.title)),
        rank.color,
    );
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.title = title;
        p.title_color = color;
    }
    if broadcast {
        // `broadcastTitleInfo`: the CLAN block.
        player_info::broadcast_user_info_of(world, player_oid, &[crate::enums::UserInfoType::Clan]);
    }
}

/// Java `Player.doDie`'s reward block: on a PvP or PK kill the killer is paid a
/// configured item. **A sibling of the reputation update, not part of it** —
/// `on_kill_update_pvp_reputation` returns early inside a PvP zone, so hanging
/// the reward off it would make `DisableRewardsInPvpZones` unreachable and the
/// config key meaningless (which is exactly what a sabotage run caught). The victim's **flag** picks the arm — a flagged victim is a
/// PvP kill, an unflagged one makes the killer a PK — and one shared guard
/// covers both (`DisableRewardsInInstances` / `DisableRewardsInPvpZones`, both
/// on here, tested against the **victim**).
pub(crate) fn pay_kill_reward(world: &mut World, killer_oid: i32, victim_oid: i32) {
    let victim_flagged = world
        .objects
        .get_component::<PvpState>(&victim_oid)
        .is_some_and(|f| f.flag != 0);
    pay_kill_reward_item(world, killer_oid, victim_oid, victim_flagged);
}

/// The reward item of one arm — PvP (`pvp`) or PK — paid to `killer_oid` for
/// `victim_oid`, under the shared instance / PvP-zone guards tested against
/// the victim. Also `Npc.doDie`'s fake-player kill, whose arm is the fake
/// player's flag and reputation rather than a `PvpState`.
pub(crate) fn pay_kill_reward_item(world: &mut World, killer_oid: i32, victim_oid: i32, pvp: bool) {
    let cfg = world.cfg.pvp_reward.clone();
    if !cfg.reward_pvp && !cfg.reward_pk {
        return;
    }
    if cfg.disable_in_instances
        && world
            .objects
            .get_component::<crate::model::components::space::InstanceId>(&victim_oid)
            .is_some_and(|i| i.0 != 0)
    {
        return;
    }
    // `isInsideZone(ZoneId.PVP)`: an arena or a running siege.
    if cfg.disable_in_pvp_zones && inside_pvp_zone(world, victim_oid) {
        return;
    }
    let (enabled, item_id, amount, message) = if pvp {
        (
            cfg.reward_pvp,
            cfg.pvp_item_id,
            cfg.pvp_item_amount,
            cfg.pvp_message,
        )
    } else {
        (
            cfg.reward_pk,
            cfg.pk_item_id,
            cfg.pk_item_amount,
            cfg.pk_message,
        )
    };
    if !enabled || amount <= 0 {
        return;
    }
    inventory::add_inventory_item(world, killer_oid, item_id, amount);
    if message {
        send_sm_to_player(
            world,
            killer_oid,
            server_packets::sm_ids::YOU_HAVE_OBTAINED_S2_S1,
            &[
                server_packets::SmParam::ItemName(item_id),
                server_packets::SmParam::Long(amount),
            ],
        );
    }
}

/// `Custom/PvpAnnounce.ini` (`AnnouncePkPvP`, off on this dist): a PK
/// (`pk`) or PvP kill told to every player online — `Player.doDie` for a
/// player victim, `Npc.doDie` for a fake player — as the `$s1` system message,
/// or as an announcement line without `AnnouncePkPvPNormalMessage`. The
/// callers own Java's gates (the killer no GM).
pub(crate) fn announce_pk_pvp(world: &World, killer_name: &str, target_name: &str, pk: bool) {
    let cfg = &world.cfg.custom_misc;
    if !cfg.announce_pk_pvp {
        return;
    }
    let template = if pk {
        &cfg.announce_pk_msg
    } else {
        &cfg.announce_pvp_msg
    };
    let msg = template
        .replace("$killer", killer_name)
        .replace("$target", target_name);
    if cfg.announce_pk_pvp_normal_message {
        let sm = server_packets::system_message_with(
            server_packets::sm_ids::S1_3,
            &[server_packets::SmParam::Text(msg)],
        );
        world.broadcast_to_all_online(&sm);
    } else {
        // `Broadcast.toAllOnlinePlayers(msg, false)`: an ANNOUNCEMENT line.
        let say =
            server_packets::creature_say(0, crate::enums::ChatType::Announcement, "", &msg, None);
        world.broadcast_to_all_online(&say);
        crate::game_loop::social::chat::mirror_say_to_all_online(world, &say);
    }
}

/// Java `Player.setReputation`: clamped to `MaxReputation`, and announced
/// when it changes. The guards nearby turning on a player who just went
/// negative are not ported.
pub(crate) fn set_reputation(world: &mut World, oid: i32, value: i32) {
    let value = value.min(world.cfg.pvp.max_reputation);
    let Some(p) = world
        .objects
        .get_component_mut::<crate::model::Player>(&oid)
    else {
        return;
    };
    if p.reputation == value {
        return;
    }
    p.reputation = value;
    crate::game_loop::helpers::send_sm_to_player(
        world,
        oid,
        server_packets::sm_ids::YOUR_REPUTATION_HAS_BEEN_CHANGED_TO_S1,
        &[server_packets::SmParam::Int(value)],
    );
    crate::game_loop::character::player_info::broadcast_reputation(world, oid);
}
