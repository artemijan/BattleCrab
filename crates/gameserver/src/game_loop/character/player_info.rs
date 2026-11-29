//! Player-info views shared far beyond the party system: the UserInfo/CharInfo
//! relation bitmask, the broadcast helpers that push a changed player to
//! everyone who can see them, and the CharInfo state block. Extracted from
//! `party.rs`, whose 30+ external callers only ever wanted these.

use crate::game_loop::combat::pvp;
use crate::game_loop::helpers::{is_dead, send_to_player};
use crate::game_loop::net::broadcast;
use crate::model::Player;
use crate::model::components::social::PartyRef;
use crate::network::server_packets;
use crate::scheduler::ScheduledTask;
use crate::world::World;
/// Java `UserInfo.calculateRelation` — the party/clan/siege relation bitmask the
/// `UserInfo` RELATION block carries. Party membership comes off the
/// `PartyRef` component (absent → not in a party), clan off the `Player`.
/// Takes `&Player` so the clan bits are correct even before the object is
/// registered (the enter-world burst).
pub(crate) fn calculate_relation(world: &World, player: &Player) -> i32 {
    let mut relation = 0;
    if let Some(PartyRef(pid)) = world
        .objects
        .get_component::<PartyRef>(&player.object_id)
        .copied()
        && let Some(party) = world.parties.get(&pid)
    {
        relation |= 0x08; // party member
        if party.is_leader(player.object_id) {
            relation |= 0x10; // party leader
        }
    }
    if player.clan_id > 0 {
        relation |= 0x20; // clan member
        if player.clan_leader {
            relation |= 0x40; // clan leader
        }
    }
    if pvp::is_in_siege(world, player.object_id) {
        relation |= 0x80; // in siege — draws the siege crown (Java `isInSiege()`)
    }
    relation
}

/// Java `Player.getRelation(target)` — the bitmask the **`RelationChanged`**
/// packet carries, as `subject` appears *to* `viewer`.
///
/// A different layout from [`calculate_relation`] (which is `UserInfo`'s): here
/// clan member is `0x40` and the clan-leader bit (the one that draws the on-head
/// crown) is `0x80`. The siege enemy/ally and clan-war bits are folded in by the
/// caller; everything Java computes inside `getRelation` itself is here.
///
/// **It is viewer-dependent, and three of the bits are not obvious about it.**
/// `RELATION_HAS_PARTY` and the whole party-slot block only appear when
/// `party == target.getParty()` — the same party, not merely *a* party — so a
/// stranger never learns you are grouped. `RELATION_CLAN_MATE` compares the two
/// clans. `RELATION_ALLY_MEMBER` is the odd one out: it sits inside the
/// `clan != null` branch but asks only whether **the subject** has an ally, so it
/// is the same for every viewer.
pub(crate) fn relation_to(world: &World, subject_oid: i32, viewer_oid: i32) -> i32 {
    const RELATION_HAS_PARTY: i32 = 0x20;
    const RELATION_CLAN_MEMBER: i32 = 0x40;
    const RELATION_LEADER: i32 = 0x80;
    const RELATION_CLAN_MATE: i32 = 0x100;
    const RELATION_ALLY_MEMBER: i32 = 0x10000;

    let Some(p) = world.objects.get_component::<Player>(&subject_oid) else {
        return 0;
    };
    let mut relation = 0;
    if p.clan_id > 0 {
        relation |= RELATION_CLAN_MEMBER;
        if world
            .objects
            .get_component::<Player>(&viewer_oid)
            .is_some_and(|v| v.clan_id == p.clan_id)
        {
            relation |= RELATION_CLAN_MATE;
        }
        if p.ally_id != 0 {
            relation |= RELATION_ALLY_MEMBER;
        }
    }
    if p.clan_leader {
        relation |= RELATION_LEADER;
    }
    // Java: `(party != null) && (party == target.getParty())`.
    let party_of = |oid: i32| {
        world
            .objects
            .get_component::<PartyRef>(&oid)
            .map(|PartyRef(pid)| *pid)
    };
    if let Some(pid) = party_of(subject_oid)
        && party_of(viewer_oid) == Some(pid)
        && let Some(party) = world.parties.get(&pid)
    {
        relation |= RELATION_HAS_PARTY;
        if let Some(i) = party.members.iter().position(|&m| m == subject_oid) {
            relation |= party_slot_bits(i);
        }
    }
    // `target.getSurveillanceList().contains(getObjectId())`: the viewer
    // watches the subject.
    if crate::game_loop::social::surveillance::watches(world, viewer_oid, subject_oid) {
        relation |= crate::game_loop::social::surveillance::RELATION_SURVEILLANCE;
    }
    relation
}

/// Java `getRelation`'s party-index `switch` — the client reads the member's
/// position in the party out of these low bits.
///
/// The encoding is not an index and not a bitfield: slot 0 is the leader flag
/// `0x10`, and slots 1..=8 count **down** from `0x8` to `0x1`, so member *i*
/// carries the value `9 - i`. Java spells all nine cases out longhand with the
/// values written as sums (`PARTY3 + PARTY2 + PARTY1` for 7), which hides the
/// arithmetic; the switch and this expression agree on every case, and slots
/// past 8 fall through to no bits at all in both (an Interlude party caps at 9).
pub(crate) fn party_slot_bits(index: usize) -> i32 {
    const RELATION_PARTYLEADER: i32 = 0x10;
    match index {
        0 => RELATION_PARTYLEADER,
        1..=8 => 9 - index as i32,
        _ => 0,
    }
}

/// Build the player's own fresh `UserInfo` packet — the self half of
/// [`broadcast_user_info`], for callers that send it alongside other packets.
/// `None` when the player has no live view (mid-teleport, logging out).
pub(crate) fn user_info_packet(world: &World, object_id: i32) -> Option<Vec<u8>> {
    let v = crate::model::PlayerView::of_world(world, object_id)?;
    let relation = calculate_relation(world, v.p);
    Some(crate::network::user_info::user_info(
        &v,
        &world.data,
        &world.cfg.character,
        relation,
    ))
}

/// Send the player their own fresh `UserInfo` — Java's plain
/// `sendPacket(new UserInfo(player))`, without [`broadcast_user_info`]'s
/// CharInfo half.
pub(crate) fn send_user_info(world: &mut World, object_id: i32) {
    if let Some(pkt) = user_info_packet(world, object_id) {
        send_to_player(world, object_id, pkt);
        // `UserInfo.runImpl`: a packet with the `VITA_FAME` block, which every
        // full one has, sends the boost stats once it is out.
        crate::game_loop::character::vitality::send_user_boost_stat(world, object_id);
    }
}

/// Java `Player.updateUserInfo()`: the player's own `UserInfo`, then
/// `ExUserViewInfoParameter`, `ExUserInfoAddPDefend` and
/// `ExUserInfoAddMDefend`. No `CharInfo` — that is `broadcastUserInfo`.
pub(crate) fn update_user_info(world: &mut World, object_id: i32) {
    send_user_info(world, object_id);
    send_user_info_extras(world, object_id);
}

/// What `updateUserInfo` sends after the `UserInfo`.
fn send_user_info_extras(world: &World, object_id: i32) {
    use crate::game_loop::character::user_view_info;
    if let Some(values) = user_view_info::values(world, object_id) {
        send_to_player(
            world,
            object_id,
            crate::network::user_info::ex_user_view_info_parameter(
                user_view_info::PARAMETER_COUNT,
                &values,
            ),
        );
    }
    if let Some(mods) = world
        .objects
        .get_component::<crate::model::components::stats::StatModifiers>(&object_id)
    {
        for (magical, types) in [
            (false, &mods.physical_defence_types[..]),
            (true, &mods.magical_defence_types[..]),
        ] {
            send_to_player(
                world,
                object_id,
                crate::network::user_info::ex_user_info_add_defend(magical, object_id, types),
            );
        }
    }
}

/// `CreatureStat.recalculateStats`' tail for a player: an
/// `ExUserInfoAddPDefend` when the physical defence types moved, an
/// `ExUserInfoAddMDefend` when the magical ones did.
pub(crate) fn send_defence_type_changes(world: &mut World, object_id: i32) {
    use crate::model::components::stats::{DefenceTypesSeen, StatModifiers};
    if !world.objects.has_component::<Player>(&object_id) {
        return;
    }
    let Some((physical, magical)) = world
        .objects
        .get_component::<StatModifiers>(&object_id)
        .map(|m| (m.physical_defence_types, m.magical_defence_types))
    else {
        return;
    };
    let seen = world
        .objects
        .get_component::<DefenceTypesSeen>(&object_id)
        .copied()
        .unwrap_or_default();
    if seen.physical != physical {
        send_to_player(
            world,
            object_id,
            crate::network::user_info::ex_user_info_add_defend(false, object_id, &physical),
        );
    }
    if seen.magical != magical {
        send_to_player(
            world,
            object_id,
            crate::network::user_info::ex_user_info_add_defend(true, object_id, &magical),
        );
    }
    world
        .objects
        .add_components(&object_id, DefenceTypesSeen { physical, magical });
}

/// `HairAccessorySet.instant`: between live players, flip the effected's
/// `HAIR_ACCESSORY_ENABLED` (absent = shown), broadcast the new look and say
/// which way it went.
pub(crate) fn toggle_hair_accessory(world: &mut World, effector: i32, effected: i32) {
    use crate::model::components::player::{HAIR_ACCESSORY_ENABLED, PlayerVariables};
    if !world
        .objects
        .has_component::<crate::model::Player>(&effector)
        || !world
            .objects
            .has_component::<crate::model::Player>(&effected)
        || crate::game_loop::helpers::is_alike_dead(world, effected)
    {
        return;
    }
    if !world.objects.has_component::<PlayerVariables>(&effected) {
        world
            .objects
            .add_components(&effected, PlayerVariables::default());
    }
    let Some(enabled) = world
        .objects
        .get_component_mut::<PlayerVariables>(&effected)
        .map(|vars| {
            let enabled = !vars.get_bool(HAIR_ACCESSORY_ENABLED, true);
            vars.set(HAIR_ACCESSORY_ENABLED, enabled);
            enabled
        })
    else {
        return;
    };
    broadcast_user_info(world, effected);
    crate::game_loop::helpers::send_sm_bare_to_player(
        world,
        effected,
        if enabled {
            server_packets::sm_ids::HEAD_ACCESSORIES_ARE_VISIBLE_FROM_NOW_ON
        } else {
            server_packets::sm_ids::HEAD_ACCESSORIES_ARE_NO_LONGER_SHOWN
        },
    );
}

/// `Player.broadcastTitleInfo`: the wearer's `UserInfo` (Java's `CLAN`
/// block; the port sends the whole packet) and a `NicknameChanged` to
/// everyone who can see them, the wearer included.
pub(crate) fn broadcast_title_info(world: &mut World, object_id: i32) {
    broadcast_user_info_types(world, object_id, &[crate::enums::UserInfoType::Clan]);
    let title = world
        .objects
        .get_component::<Player>(&object_id)
        .map(|p| p.title.clone())
        .unwrap_or_default();
    broadcast::broadcast_including_self(
        world,
        object_id,
        &server_packets::nickname_changed(object_id, &title),
    );
}

/// `Player.broadcastUserInfo(UserInfoType...)`: a `UserInfo` of just those
/// blocks to the player, then the coalesced `CharInfo`.
pub(crate) fn broadcast_user_info_types(
    world: &mut World,
    object_id: i32,
    types: &[crate::enums::UserInfoType],
) {
    if let Some(full) = user_info_packet(world, object_id) {
        send_to_player(
            world,
            object_id,
            crate::network::user_info::user_info_partial(&full, types),
        );
    }
    broadcast_char_info(world, object_id);
}

/// `Player.broadcastUserInfo()` — `updateUserInfo` (a fresh `UserInfo` and
/// what follows it) to self, and Java's
/// **coalesced** `CharInfo` to everyone who can see them:
/// `broadcastCharInfo` never sends inline, it schedules
/// `_broadcastCharInfoTask` 50 ms out and folds every call made in that
/// window into one packet — which both spares onlookers a `CharInfo` per
/// update in a burst and lands the packet *after* whatever actor swap (a
/// `Ride`, a transform) preceded it.
pub(crate) fn broadcast_user_info(world: &mut World, object_id: i32) {
    update_user_info(world, object_id);
    broadcast_char_info(world, object_id);
}

/// `Creature.broadcastModifiedStats(changed)` for a player: a `UserInfo` of the
/// blocks the stat changes touch, then the coalesced `CharInfo`. Java asks which
/// stats moved, but its test counts a stat whose add or multiplier still sits at
/// the reset value as moved — nearly every stat — so every stat block goes out
/// each time, with the always-present `SLOTS` and `ENCHANTLEVEL`. Not sent
/// before the character has entered the world (Java's "don't broadcast modified
/// stats on login").
pub(crate) fn broadcast_modified_stats(world: &mut World, object_id: i32) {
    use crate::enums::UserInfoType as T;
    if !world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.entered_world)
    {
        return;
    }
    let Some(full) = user_info_packet(world, object_id) else {
        return;
    };
    let partial = crate::network::user_info::user_info_partial(
        &full,
        &[
            T::BaseStats,
            T::MaxHpCpMp,
            T::CurrentHpMpCpExpSp,
            T::EnchantLevel,
            T::Stats,
            T::Elementals,
            T::Multiplier,
            T::AtkElemental,
            T::Slots,
            T::AttSpirits,
        ],
    );
    send_to_player(world, object_id, partial);
    broadcast_char_info(world, object_id);
}

/// `Player.broadcastCharInfo()` — the coalesced `CharInfo` alone, for the
/// changes the owner learns of by another packet (`ExUserInfoCubic`).
pub(crate) fn broadcast_char_info(world: &mut World, object_id: i32) {
    // `if (_broadcastCharInfoTask == null) { schedule(50ms) }`.
    let pending = world
        .objects
        .get_component::<Player>(&object_id)
        .is_none_or(|p| p.char_info_pending);
    if pending {
        return;
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.char_info_pending = true;
    }
    world.scheduler.schedule(
        world.tick + crate::scheduler::ms_to_ticks(50),
        ScheduledTask::BroadcastCharInfo { object_id },
    );
}

/// The `_broadcastCharInfoTask` body: build the `CharInfo` **now** (state can
/// have moved since the calls that scheduled it) and send it to onlookers.
pub(crate) fn broadcast_char_info_now(world: &mut World, object_id: i32) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.char_info_pending = false;
    }
    let Some(v) = crate::model::PlayerView::of_world(world, object_id) else {
        return;
    };
    let cubics = world
        .objects
        .get_component::<crate::game_loop::skills::cubic::Cubics>(&object_id)
        .map(|c| c.ids())
        .unwrap_or_default();
    // A hidden GM's CharInfo must not reach other players: Java's
    // `broadcastCharInfo` checks `isVisibleFor` per recipient; the port
    // suppresses wholesale, same as `visibility::send_char_info` (the
    // `isGM()` and same-party arms aren't modeled). Without this gate any
    // UserInfo-broadcasting action (transform, title, store, buff…) popped a
    // hidden GM back onto every nearby client.
    if world
        .objects
        .get_component::<crate::model::components::player::AdminFlags>(&object_id)
        .is_some_and(|f| f.hidden)
    {
        return;
    }
    let char_info = server_packets::ex_char_info(
        &v,
        &crate::game_loop::abnormal::visual_effects(world, object_id),
        &cubics,
        &char_info_state(world, object_id),
    );
    broadcast::broadcast_to_others(world, object_id, &char_info);
}

/// Gather the manager-sourced `ExCharInfo` fields Java reads inside the packet
/// ctor (`CursedWeaponsManager`, `AttackStanceTaskManager`, the clan, death,
/// the fishing session) — see [`server_packets::CharInfoState`].
pub(crate) fn char_info_state(world: &World, object_id: i32) -> server_packets::CharInfoState {
    let p = world.objects.get_component::<Player>(&object_id);
    let clan = p
        .filter(|p| p.clan_id != 0)
        .and_then(|p| world.clans.get(&p.clan_id));
    server_packets::CharInfoState {
        transmog: world.cfg.transmog.enabled,
        style: crate::game_loop::character::character_style::style_look(world, object_id),
        in_combat: crate::game_loop::combat::has_attack_stance(world, object_id),
        // Java gates the byte on `!isInOlympiadMode()` so a downed Olympiad
        // fighter keeps standing until the match ends.
        alike_dead: !crate::game_loop::olympiad::in_match(world, object_id)
            && is_dead(world, object_id),
        cursed_weapon_level: p
            .filter(|p| p.cursed_weapon_equipped_id != 0)
            .and_then(|p| {
                world
                    .cursed_weapons
                    .iter()
                    .find(|w| w.item_id == p.cursed_weapon_equipped_id)
            })
            .map_or(0, |w| w.level() as u8),
        clan_crest_large_id: clan.map_or(0, |c| c.crest_large_id),
        clan_reputation: clan.map_or(0, |c| c.reputation_score),
        fishing_bait: world
            .objects
            .get_component::<crate::model::components::player::FishingSession>(&object_id)
            .filter(|f| f.is_fishing)
            .map(|f| (f.bait_x, f.bait_y, f.bait_z)),
        armor_set_enchant: crate::game_loop::items::armor_sets::max_set_enchant(world, object_id)
            .clamp(0, u8::MAX as i32) as u8,
        server_id: world.login.server_id.unwrap_or_default(),
        team_aves: world.cfg.general.team_abnormal_effects(),
    }
}
