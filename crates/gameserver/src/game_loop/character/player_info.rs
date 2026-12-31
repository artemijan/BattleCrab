//! Player-info views shared far beyond the party system: the UserInfo/CharInfo
//! relation bitmask, the broadcast helpers that push a changed player to
//! everyone who can see them, and the `CharInfo` state block. Extracted from
//! `party.rs`, whose 30+ external callers only ever wanted these.

use crate::game_loop::combat::pvp;
use crate::game_loop::helpers::{is_dead, send_any_to_player, send_to_player};
use crate::game_loop::net::broadcast;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use commons::unsigned::ToUnsigned;
use data::enums::UserInfoType;
use data::model::Player;
use data::model::components::social::PartyRef;
use network::server_packets;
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
    let party_of = |oid: i32| world.comp_opt::<PartyRef>(oid).map(|PartyRef(pid)| *pid);
    if let Some(pid) = party_of(subject_oid)
        && party_of(viewer_oid) == Some(pid)
        && let Some(party) = world.parties.get(&pid)
    {
        relation |= RELATION_HAS_PARTY;
        if let Some(i) = party.members.iter().position(|&m| m == subject_oid) {
            relation |= party_slot_bits(i);
        }
    }
    relation | crate::game_loop::events::block_checker::relation_bits(world, subject_oid)
}

/// Java `getRelation`'s party-index `switch` — the client reads the member's
/// position in the party out of these low bits.
///
/// The encoding is not an index and not a bitfield: slot 0 is the leader flag
/// `0x10`, and slots 1..=8 count **down** from `0x8` to `0x1`, so member *i*
/// carries the value `9 - i`. Java spells all nine cases out longhand with the
/// values written as sums (`PARTY3 + PARTY2 + PARTY1` for 7), which hides the
/// arithmetic; the switch and this expression agree on every case, and slots
/// past 8 fall through to no bits at all in both (`AltPartyMaxMembers` is 7, so a
/// party never gets that far).
pub(crate) fn party_slot_bits(index: usize) -> i32 {
    const RELATION_PARTYLEADER: i32 = 0x10;
    match index {
        0 => RELATION_PARTYLEADER,
        1..=8 => 9 - index as i32,
        _ => 0,
    }
}

/// [`PlayerView::of`](data::model::PlayerView::of) plus the fields that need the world rather than the entity
/// store: the cursed-weapon stage (`World.cursed_weapons`) and the
/// water-zone flag (`World.data.zone_data`).
///
/// Every `UserInfo` builder goes through this; `of` alone would silently
/// report an unwielded weapon.
pub(crate) fn player_view(world: &World, object_id: i32) -> Option<data::model::PlayerView<'_>> {
    let mut v = data::model::PlayerView::of(&world.objects, object_id)?;
    let equipped = v.p.cursed_weapon_equipped_id;
    if equipped != 0 {
        v.cursed_weapon_level = world
            .cursed_weapons
            .iter()
            .find(|c| c.item_id == equipped)
            .map_or(0, |c| c.level().to_u8());
    }
    v.in_water = crate::game_loop::space::position::move_to::is_in_water(world, object_id);
    v.clan_crest_large_id = clan_crest_large_id(world, v.p.clan_id);
    Some(v)
}

/// Build the player's own fresh `UserInfo` packet — the self half of
/// [`broadcast_user_info`], for callers that send it alongside other packets.
/// `None` when the player has no live view (mid-teleport, logging out).
pub(crate) fn user_info_packet(world: &World, object_id: i32) -> Option<Vec<u8>> {
    let v = player_view(world, object_id)?;
    let relation = calculate_relation(world, v.p);
    Some(network::user_info::user_info(
        &v,
        &world.data,
        &world.cfg.character,
        relation,
    ))
}

/// Send the player their `ExUserInfoEquipSlot`: the one paperdoll slot
/// `only`, or all of them.
pub(crate) fn send_user_info_equip_slot(world: &World, object_id: i32, only: Option<usize>) {
    let (Some(inventory), Some(player)) = (
        world
            .objects
            .get_component::<data::model::inventory::Inventory>(&object_id),
        world.objects.get_component::<Player>(&object_id),
    ) else {
        return;
    };
    crate::game_loop::helpers::send_to_player(
        world,
        object_id,
        network::enter_world::ex_user_info_equip_slot(
            object_id,
            inventory,
            &world.data.appearance,
            player.race,
            only,
        ),
    );
}

/// Send the player their own fresh `UserInfo` — Java's plain
/// `sendPacket(new UserInfo(player))`, without [`broadcast_user_info`]'s
/// `CharInfo` half.
pub(crate) fn send_user_info(world: &World, object_id: i32) {
    send_any_to_player(world, object_id, user_info_packet(world, object_id));
}

/// Changes something about the player that others see, and shows it at once.
pub(crate) fn edit_shown(world: &mut World, object_id: i32, edit: impl FnOnce(&mut Player)) {
    world.comp_edit(object_id, edit);
    broadcast_user_info(world, object_id);
}

/// `Player.broadcastUserInfo()` — fresh `UserInfo` to self, and Java's
/// **coalesced** `CharInfo` to everyone who can see them:
/// `broadcastCharInfo` never sends inline, it schedules
/// `_broadcastCharInfoTask` 100 ms out and folds every call made in that
/// window into one packet — which both spares onlookers a `CharInfo` per
/// update in a burst and lands the packet *after* whatever actor swap (a
/// `Ride`, a transform) preceded it.
///
/// Every stat recompute on this port ends here, so this also carries the tail
/// of `PlayerStat.onRecalculateStats`: an owner under an `ABILITY_CHANGE`
/// buff recomputes its servitors, whose share follows its stats.
/// `HairAccessorySet.instant`: between live players, flip the effected's
/// `HAIR_ACCESSORY_ENABLED` (absent = shown), broadcast the new look and say
/// which way it went.
pub(crate) fn toggle_hair_accessory(world: &mut World, effector: i32, effected: i32) {
    use data::model::components::player::{HAIR_ACCESSORY_ENABLED, PlayerVariables};
    if !world.objects.has_component::<Player>(&effector)
        || !world.objects.has_component::<Player>(&effected)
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
            vars.set_bool(HAIR_ACCESSORY_ENABLED, enabled);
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
            server_packets::sm_ids::HAIR_ACCESSORIES_WILL_BE_DISPLAYED_FROM_NOW_ON
        } else {
            server_packets::sm_ids::HAIR_ACCESSORIES_WILL_NO_LONGER_BE_DISPLAYED
        },
    );
}

pub(crate) fn broadcast_user_info(world: &mut World, object_id: i32) {
    broadcast_user_info_of(world, object_id, &UserInfoType::VALUES);
}

/// `Player.broadcastUserInfo(UserInfoType...)`: the masked `UserInfo`
/// carrying only `types` to self, and the coalesced `CharInfo` to onlookers.
/// The full form is a superset of it; the partial one spares the bytes.
pub(crate) fn broadcast_user_info_of(world: &mut World, object_id: i32, types: &[UserInfoType]) {
    let Some(v) = player_view(world, object_id) else {
        return;
    };
    let relation = calculate_relation(world, v.p);
    let pkt =
        network::user_info::user_info_of(&v, &world.data, &world.cfg.character, relation, types);
    send_to_player(world, object_id, pkt);
    recompute_shared_servitors(world, object_id);
    schedule_char_info(world, object_id);
}

/// The tail of `PlayerStat.onRecalculateStats`: an owner under an
/// `ABILITY_CHANGE` buff recomputes its servitors, whose share follows its
/// stats.
fn recompute_shared_servitors(world: &mut World, object_id: i32) {
    if crate::game_loop::skills::effects::has_any_abnormal(
        world,
        object_id,
        &["ABILITY_CHANGE".to_string()],
    ) {
        crate::game_loop::servitor::recompute_servitors(world, object_id);
    }
}

/// A player's stat modifier maps (Java `CreatureStat._statsAdd` /
/// `_statsMul`) copied before a stat change, for
/// [`broadcast_modified_stats`] to diff against.
pub(crate) struct StatSnapshot {
    add: rustc_hash::FxHashMap<data::model::stats::Stat, f64>,
    mul: rustc_hash::FxHashMap<data::model::stats::Stat, f64>,
}

/// `recalculateStats(true)`'s "Copy old data before wiping it out": the
/// player's modifier maps now. `None` for anything that is not a player.
pub(crate) fn stat_snapshot(world: &World, object_id: i32) -> Option<StatSnapshot> {
    if !world.objects.has_component::<Player>(&object_id) {
        return None;
    }
    let mods = world
        .objects
        .get_component::<data::model::components::stats::StatModifiers>(&object_id)?;
    Some(StatSnapshot {
        add: mods.add.clone(),
        mul: mods.mul.clone(),
    })
}

/// The `UserInfo` blocks `broadcastModifiedStats` adds for one changed stat.
/// The weight stats add none; they refresh the overload instead.
fn modified_stat_blocks(stat: data::model::stats::Stat) -> &'static [UserInfoType] {
    use data::model::stats::Stat;
    match stat {
        Stat::RunSpeed | Stat::WalkSpeed | Stat::SwimRunSpeed | Stat::SwimWalkSpeed => {
            &[UserInfoType::Multiplier]
        }
        Stat::PhysicalAttackSpeed => &[UserInfoType::Multiplier, UserInfoType::Stats],
        Stat::PhysicalAttack
        | Stat::PhysicalDefence
        | Stat::EvasionRate
        | Stat::AccuracyCombat
        | Stat::CriticalRate
        | Stat::MagicCriticalRate
        | Stat::MagicEvasionRate
        | Stat::AccuracyMagic
        | Stat::MagicalAttack
        | Stat::MagicAttackSpeed
        | Stat::MagicalDefence => &[UserInfoType::Stats],
        Stat::MaxCp | Stat::MaxHp | Stat::MaxMp => &[UserInfoType::MaxHpCpMp],
        Stat::StatStr
        | Stat::StatCon
        | Stat::StatDex
        | Stat::StatInt
        | Stat::StatWit
        | Stat::StatMen => &[UserInfoType::BaseStats],
        Stat::FireRes
        | Stat::WaterRes
        | Stat::WindRes
        | Stat::EarthRes
        | Stat::HolyRes
        | Stat::DarkRes => &[UserInfoType::Elementals],
        Stat::FirePower
        | Stat::WaterPower
        | Stat::WindPower
        | Stat::EarthPower
        | Stat::HolyPower
        | Stat::DarkPower => &[UserInfoType::AtkElemental],
        _ => &[],
    }
}

/// Whether `stat` moves the weight (`updateWeight` in `broadcastModifiedStats`):
/// a base stat (CON carries the load) or a weight stat.
fn modified_stat_moves_weight(stat: data::model::stats::Stat) -> bool {
    use data::model::stats::Stat;
    matches!(
        stat,
        Stat::StatStr
            | Stat::StatCon
            | Stat::StatDex
            | Stat::StatInt
            | Stat::StatWit
            | Stat::StatMen
            | Stat::WeightLimit
            | Stat::WeightPenalty
    )
}

/// Java `Creature.broadcastModifiedStats(changed)` for a player, `changed`
/// being the stats whose add or mul moved since `before`
/// (`CreatureStat.recalculateStats`' diff of the old and new maps):
/// - nothing changed, nothing is sent;
/// - otherwise `UserInfo` with SLOTS + ENCHANTLEVEL and each changed stat's
///   blocks, the overload refreshed when a base or weight stat moved, the
///   expertise penalty refreshed, and the coalesced `CharInfo` to onlookers
///   (through [`broadcast_user_info_of`], which also covers the
///   `ABILITY_CHANGE` servitor refresh).
///
/// J, fixed: Java's diff also counts every stat whose old add **or** old mul
/// was at its reset value (`addsValue.equals(reset) || mulsValue.equals(reset)
/// || …`), which is nearly every stat, so its mask is close to full and its
/// empty-set early-out never fires. The port counts a stat whose add or mul
/// actually changed.
///
/// The `isMoving() && getMoveSpeed() <= 0` stop runs in the port's stat
/// recompute (`recalculate_player_stats`), ahead of this.
#[expect(
    clippy::float_cmp,
    reason = "whether a stat changed at all, by however little"
)]
pub(crate) fn broadcast_modified_stats(
    world: &mut World,
    object_id: i32,
    before: Option<StatSnapshot>,
) {
    let Some(before) = before else {
        return;
    };
    let Some(mods) = world
        .objects
        .get_component::<data::model::components::stats::StatModifiers>(&object_id)
    else {
        return;
    };
    let mut types = vec![UserInfoType::Slots, UserInfoType::EnchantLevel];
    let mut any_changed = false;
    let mut update_weight = false;
    let mut mark = |stat: data::model::stats::Stat| {
        any_changed = true;
        update_weight |= modified_stat_moves_weight(stat);
        for &t in modified_stat_blocks(stat) {
            if !types.contains(&t) {
                types.push(t);
            }
        }
    };
    let pairs = [(&before.add, &mods.add, 0.0), (&before.mul, &mods.mul, 1.0)];
    for (old, new, reset) in pairs {
        for (&stat, &value) in new {
            if old.get(&stat).copied().unwrap_or(reset) != value {
                mark(stat);
            }
        }
        for (&stat, &value) in old {
            if !new.contains_key(&stat) && value != reset {
                mark(stat);
            }
        }
    }
    if !any_changed {
        // `PlayerStat.onRecalculateStats` runs on every recompute, whether
        // or not a stat moved: an owner under an `ABILITY_CHANGE` buff (a
        // Servitor Share that changes none of its own stats) still carries
        // its servitors along.
        recompute_shared_servitors(world, object_id);
        return;
    }
    if update_weight {
        crate::game_loop::stats::weight::refresh_weight_penalty(world, object_id);
    }
    crate::game_loop::skills::expertise::refresh_expertise_penalty(world, object_id);
    broadcast_user_info_of(world, object_id, &types);
}

/// `Player.broadcastCharInfo`.
fn schedule_char_info(world: &mut World, object_id: i32) {
    // `if (_broadcastCharInfoTask == null) { schedule(100ms) }`.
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
        world.tick + data::model::ticks::ms_to_ticks(100),
        ScheduledTask::BroadcastCharInfo { object_id },
    );
}

/// The `_broadcastCharInfoTask` body: build the `CharInfo` **now** (state can
/// have moved since the calls that scheduled it) and send it to onlookers.
///
/// Java checks `isVisibleFor` per recipient, so a hidden player still reaches
/// GMs (with the see-invisible variant) and their own party — see
/// [`visibility::char_info_sight`]. Without that gate any `UserInfo`-
/// broadcasting action (transform, title, store, buff…) popped a hidden GM
/// back onto every nearby client.
///
/// [`visibility::char_info_sight`]: crate::game_loop::space::visibility::char_info_sight
pub(crate) fn broadcast_char_info_now(world: &mut World, object_id: i32) {
    use crate::game_loop::space::visibility;
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.char_info_pending = false;
    }
    let viewers = {
        let world: &World = world;
        let Some(char_info) = visibility::char_info_bytes(world, object_id, false) else {
            return;
        };
        let hidden = world
            .objects
            .get_component::<data::model::components::player::AdminFlags>(&object_id)
            .is_some_and(|f| f.hidden);
        if hidden {
            let Some(region) = crate::game_loop::space::position::region_cell_of(world, object_id)
            else {
                return;
            };
            let mut see_invisible = None;
            let mut sent_to = Vec::new();
            for viewer in world.in_game_players_visible_from(region) {
                if viewer == object_id {
                    continue;
                }
                let Some(gm_variant) = visibility::char_info_sight(world, object_id, viewer) else {
                    continue;
                };
                let Some(cs) = world.clients.session_of_player(viewer) else {
                    continue;
                };
                if gm_variant {
                    let packet = see_invisible
                        .get_or_insert_with(|| visibility::char_info_bytes(world, object_id, true));
                    if let Some(packet) = packet {
                        cs.send(packet.clone());
                    }
                } else {
                    cs.send(char_info.clone());
                }
                sent_to.push(viewer);
            }
            sent_to
        } else {
            broadcast::broadcast_to_others(world, object_id, &char_info);
            onlookers(world, object_id)
        }
    };
    // "Update relation": each onlooker that got the `CharInfo` also gets a
    // `RelationChanged` when the relation or attackability moved since the
    // last one it was sent.
    for viewer in viewers {
        refresh_known_relation(world, object_id, viewer);
    }
}

/// The players `forEachVisibleObject(this, Player.class, …)` with
/// `isVisibleFor(player)` reaches for a visible player: the onlookers in the
/// 3×3×3 block, in the same instance, with a session — the set
/// [`broadcast::broadcast_to_others`] sends to. For a hidden player, those
/// [`char_info_sight`](crate::game_loop::space::visibility::char_info_sight)
/// lets see it.
fn onlookers(world: &World, object_id: i32) -> Vec<i32> {
    let Some(region) = crate::game_loop::space::position::region_cell_of(world, object_id) else {
        return Vec::new();
    };
    let instance = crate::game_loop::helpers::instance_of(world, object_id);
    world
        .in_game_players_visible_from(region)
        .filter(|&viewer| {
            viewer != object_id
                && crate::game_loop::helpers::instance_of(world, viewer) == instance
                && crate::game_loop::space::visibility::char_info_sight(world, object_id, viewer)
                    .is_some()
        })
        .collect()
}

/// Java's `RelationCache` check, shared by `broadcastCharInfo` and
/// `broadcastReputation`: `viewer` gets a `RelationChanged` for `object_id`
/// (and its summons) only when `getRelation(viewer)` or
/// `isAutoAttackable(viewer)` differs from what `getKnownRelations()` holds
/// for it, and the new pair is remembered.
fn refresh_known_relation(world: &mut World, object_id: i32, viewer: i32) {
    let relation = pvp::full_relation(world, object_id, viewer);
    let auto_attackable = pvp::is_player_auto_attackable(world, viewer, object_id);
    let known = world
        .objects
        .get_component::<Player>(&object_id)
        .and_then(|p| p.known_relations.get(&viewer).copied());
    if known == Some((relation, auto_attackable)) {
        return;
    }
    if let Some(cs) = world.clients.session_of_player(viewer) {
        cs.send(pvp::sendinfo_relation_changed(world, object_id, viewer));
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.known_relations
            .insert(viewer, (relation, auto_attackable));
    }
}

/// Java `Player.broadcastReputation()`, `setReputation`'s broadcast:
/// `broadcastUserInfo(SOCIAL)`, then a `RelationChanged` at once to every
/// onlooker whose relation or attackability moved — a karma player turns
/// attackable for everyone the moment it goes negative, not when the next
/// `CharInfo` lands.
pub(crate) fn broadcast_reputation(world: &mut World, object_id: i32) {
    broadcast_user_info_of(world, object_id, &[UserInfoType::Social]);
    refresh_relations_to_onlookers(world, object_id);
}

/// The visible-player loop `broadcastReputation` and `updatePvPFlag` share:
/// every onlooker `isVisibleFor` lets see `object_id` (a hidden GM's summons
/// reach nobody else either) gets the `RelationCache`-checked
/// `RelationChanged`.
pub(crate) fn refresh_relations_to_onlookers(world: &mut World, object_id: i32) {
    for viewer in onlookers(world, object_id) {
        refresh_known_relation(world, object_id, viewer);
    }
}

/// Java `Player.getClanCrestLargeId()`: the large crest shows only while the
/// clan holds a castle or a clan hall (`getCastleId() != 0 ||
/// getHideoutId() != 0`); 0 otherwise and without a clan.
pub(crate) fn clan_crest_large_id(world: &World, clan_id: i32) -> i32 {
    world
        .clans
        .get(&clan_id)
        .filter(|c| c.castle_id != 0 || crate::game_loop::clans::hideout_of(world, c.id) != 0)
        .map_or(0, |c| c.crest_large_id)
}

/// Gather the manager-sourced `CharInfo` fields Java reads inside the packet
/// ctor (`CursedWeaponsManager`, `AttackStanceTaskManager`, the clan, death,
/// the fishing session) — see [`server_packets::CharInfoState`].
pub(crate) fn char_info_state(world: &World, object_id: i32) -> server_packets::CharInfoState {
    let p = world.objects.get_component::<Player>(&object_id);
    let clan = p
        .filter(|p| p.clan_id != 0)
        .and_then(|p| world.clans.get(&p.clan_id));
    let fishing = world
        .objects
        .get_component::<data::model::components::player::FishingSession>(&object_id);
    server_packets::CharInfoState {
        in_combat: crate::game_loop::combat::has_attack_stance(world, object_id),
        // Java gates the byte on `!isInOlympiadMode()` so a downed Olympiad
        // fighter keeps standing until the match ends.
        alike_dead: !world.olympiad.is_in_mode(object_id) && is_dead(world, object_id),
        cursed_weapon_level: p
            .filter(|p| p.cursed_weapon_equipped_id != 0)
            .and_then(|p| {
                world
                    .cursed_weapons
                    .iter()
                    .find(|w| w.item_id == p.cursed_weapon_equipped_id)
            })
            .map_or(0, |w| w.level().to_u8()),
        clan_crest_large_id: p.map_or(0, |p| clan_crest_large_id(world, p.clan_id)),
        clan_reputation: clan.map_or(0, |c| c.reputation_score),
        is_fishing: fishing.is_some_and(|f| f.is_fishing),
        fishing_bait: fishing.map_or((0, 0, 0), |f| (f.bait_x, f.bait_y, f.bait_z)),
        armor_min_enchant: crate::game_loop::items::armor_sets::max_set_enchant(world, object_id)
            .to_u8(),
        visual_ids: world
            .objects
            .get_component::<data::model::inventory::Inventory>(&object_id)
            .map_or_default(|inv| {
                server_packets::CHAR_INFO_PAPERDOLL_ORDER_VISUAL_ID.map(|slot| {
                    world
                        .data
                        .appearance
                        .visual_id(&inv.paperdoll_appearance(slot), p.map_or(0, |p| p.race))
                })
            }),
        gm_see_invis: false,
        invisible: world
            .objects
            .get_component::<data::model::components::player::AdminFlags>(&object_id)
            .is_some_and(|f| f.hidden),
    }
}

/// `ExStorageMaxCount`: the capacities of the player's bag, warehouse and
/// stores.
pub(crate) fn send_storage_max_count(world: &World, object_id: i32) {
    if let Some(v) = player_view(world, object_id) {
        let packet = storage_max_count(world, &v);
        crate::game_loop::helpers::send_to_player(world, object_id, packet);
    }
}

pub(super) fn storage_max_count(world: &World, v: &data::model::PlayerView<'_>) -> Vec<u8> {
    network::enter_world::ex_storage_max_count(
        v.p.race,
        v.p.is_gm(&world.data),
        &world.cfg.character,
        v.mods,
    )
}
