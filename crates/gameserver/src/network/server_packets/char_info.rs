//! `ExCharInfo` (how a player appears to others) and `DeleteObject`.

use commons::network::PacketWriter;

use super::opcodes;
use crate::model::inventory::PaperdollSlot;

/// Port of `serverpackets/ExVoteSystemInfo` — the recommendation panel state.
/// The bonus fields (`bonusTime`/`bonusVal`/`bonusType`) are always 0 in
/// Interlude Classic, matching Java's hardcoded ctor.
pub fn ex_vote_system_info(rec_left: i32, rec_have: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_VOTE_SYSTEM_INFO);
    w.write_i32(rec_left);
    w.write_i32(rec_have);
    w.write_i32(0); // bonus time
    w.write_i32(0); // bonus value
    w.write_i32(0); // bonus type
    w.into_bytes()
}

/// Port of `serverpackets/DeleteObject` — removes an object from the client's
/// screen when it leaves the observer's known area.
pub fn delete_object(object_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::DELETE_OBJECT);
    w.write_i32(object_id);
    w.write_u8(1); // c2: 1 makes a mounted object disappear rather than dismount
    w.into_bytes()
}

/// `ExCharInfo.PAPERDOLL_ITEM_SLOTS` — the 12-slot equipment view other
/// clients get (`RHand` repeats for LRHAND).
const PAPERDOLL_ITEM_SLOTS: [PaperdollSlot; 12] = [
    PaperdollSlot::Under,
    PaperdollSlot::Head,
    PaperdollSlot::RHand,
    PaperdollSlot::LHand,
    PaperdollSlot::Gloves,
    PaperdollSlot::Chest,
    PaperdollSlot::Legs,
    PaperdollSlot::Feet,
    PaperdollSlot::Cloak,
    PaperdollSlot::RHand,
    PaperdollSlot::Hair,
    PaperdollSlot::Hair2,
];

/// `ExCharInfo.PAPERDOLL_VARIATION_SLOTS`.
const PAPERDOLL_VARIATION_SLOTS: [PaperdollSlot; 6] = [
    PaperdollSlot::RHand,
    PaperdollSlot::LHand,
    PaperdollSlot::RHand,
    PaperdollSlot::Hair,
    PaperdollSlot::Hair2,
    PaperdollSlot::Cloak,
];

/// `ExCharInfo.PAPERDOLL_VISUAL_SLOTS`.
const PAPERDOLL_VISUAL_SLOTS: [PaperdollSlot; 10] = [
    PaperdollSlot::RHand,
    PaperdollSlot::LHand,
    PaperdollSlot::RHand,
    PaperdollSlot::Gloves,
    PaperdollSlot::Chest,
    PaperdollSlot::Legs,
    PaperdollSlot::Feet,
    PaperdollSlot::Hair,
    PaperdollSlot::Hair2,
    PaperdollSlot::Cloak,
];

/// The `ExCharInfo` fields Java reads off *managers* or config rather than off
/// the player inside the packet ctor — the clan, `CursedWeaponsManager.getLevel`,
/// `AttackStanceTaskManager` (`isInCombat`), death, the fishing session.
/// `PlayerView` cannot reach any of them (it is built from the entity store
/// alone), so callers pass them in. Every one of these bytes used to be
/// hard-coded to 0 here, which is what made a sitting / flagged / dead /
/// fishing player render on *other* clients as standing, unflagged, alive and
/// idle — their own client learns those states from dedicated packets, so the
/// gap only showed to onlookers (worst on someone who walks up afterwards and
/// gets nothing but this packet).
#[derive(Default, Clone, Copy)]
pub struct CharInfoState {
    /// Java `isInCombat()` — `AttackStanceTaskManager.hasAttackStanceTask`.
    pub in_combat: bool,
    /// Java `!isInOlympiadMode() && isAlikeDead()`.
    pub alike_dead: bool,
    /// Java `CursedWeaponsManager.getLevel(getCursedWeaponEquippedId())`; 0
    /// when none is equipped.
    pub cursed_weapon_level: u8,
    /// Java `getClanCrestLargeId()`.
    pub clan_crest_large_id: i32,
    /// Java `_clan.getReputationScore()`; 0 without a clan.
    pub clan_reputation: i32,
    /// Java `getFishing().getBaitLocation()`, `Some` only while fishing.
    pub fishing_bait: Option<(i32, i32, i32)>,
    /// Java `getInventory().getArmorSetEnchant()` — the worn armor sets' best
    /// enchant, which is what draws the +6 set glow on other players.
    /// Passed in rather than derived here because the packet builder has no
    /// `GameData` to reach `ArmorSetData` through.
    pub armor_set_enchant: u8,
    /// `ServerConfig.SERVER_ID`.
    pub server_id: i32,
    /// `GeneralConfig::team_abnormal_effects`: with both set, the team is sent
    /// (byte and abnormal visual effect); without them, team NONE.
    pub team_aves: Option<[i16; 2]>,
    /// `TransmogConfig.ENABLE_TRANSMOG`: the paperdoll shows transmog looks.
    pub transmog: bool,
}

/// Port of `serverpackets/ExCharInfo` — how this player appears on *other*
/// players' clients (the counterpart of `UserInfo` for the owner): a
/// "cached parameters" block and a "realtime parameters" block, each behind
/// its own length. The vehicle branch and the GM-sees-invisible variant are
/// skipped (no boats here; hidden GMs are suppressed wholesale by the
/// callers). `visuals` is the creature's live abnormal-visual client-id list
/// (`game_loop::abnormal::visual_effects`), passed in rather than read off the
/// view because `PlayerView` carries no `Buffs`; `state` carries the
/// manager-sourced fields ([`CharInfoState`]).
pub fn ex_char_info(
    v: &crate::model::PlayerView,
    visuals: &[i16],
    cubics: &[i32],
    state: &CharInfoState,
) -> Vec<u8> {
    let crate::model::PlayerView {
        p,
        pos,
        vitals,
        pvitals,
        speeds,
        collision,
        combat,
        inventory,
        ..
    } = v;
    // `_team` is the player's team only when both team effects are set.
    let team = if state.team_aves.is_some() { p.team } else { 0 };
    // The team's effect rides as an extra entry unless already shown.
    let team_ave = state
        .team_aves
        .and_then(|[blue, red]| match team {
            1 => Some(blue),
            2 => Some(red),
            _ => None,
        })
        .filter(|id| !visuals.contains(id));
    let ave_count = visuals.len() + usize::from(team_ave.is_some());

    // Sized up front: ExCharInfo is the biggest packet the server broadcasts,
    // and a crowded region sends one per observer.
    let mut w = PacketWriter::with_capacity(512);
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_CHAR_INFO);

    // CachedParameters, its length counting itself.
    w.write_i16(
        (417 + p.title.encode_utf16().count() * 2 + cubics.len() * 2 + ave_count * 2) as i16,
    );
    w.write_i32(p.object_id);
    w.write_i16(p.race as i16);
    w.write_u8(p.is_female as u8);
    w.write_i32(crate::model::class_names::root(p.base_class_id));

    w.write_i16(50); // (12 * 4) + 2
    // `getPaperdollItemDisplayId`, the transmog look first.
    for slot in PAPERDOLL_ITEM_SLOTS {
        w.write_i32(inventory.paperdoll_display_id(slot, state.transmog));
    }
    for slot in PAPERDOLL_VARIATION_SLOTS {
        w.write_i16(14); // (3 * 4) + 2
        for option in inventory.paperdoll_augmentation(slot).unwrap_or_default() {
            w.write_i32(option);
        }
    }
    w.write_u8(state.armor_set_enchant);
    w.write_i16(42); // (10 * 4) + 2
    for slot in PAPERDOLL_VISUAL_SLOTS {
        w.write_i32(inventory.paperdoll_visual_id(slot));
    }

    w.write_u8(v.pvp_flag); // pvp flag (Java getPvpFlag) — the purple name
    w.write_i32(p.reputation);
    w.write_i32(combat.m_atk_spd);
    w.write_i32(combat.p_atk_spd);
    // Sent divided by the move multiplier (Java `_runSpd = round(getRunSpeed()
    // / _moveMultiplier)`); the client multiplies it back.
    let client_speeds = speeds.client_speed_fields();
    for spd in client_speeds {
        w.write_i32(spd as i32);
    }
    // `_flyRunSpd/_flyWalkSpd = isFlying() ? run/walk : 0`, written twice
    // (Java sends the same pair for both fly slots) — onlookers' clients use
    // these to animate a wyvern rider's flight.
    let (fly_run, fly_walk) = if p.is_flying() {
        (client_speeds[0], client_speeds[1])
    } else {
        (0, 0)
    };
    for spd in [fly_run, fly_walk, fly_run, fly_walk] {
        w.write_i32(spd as i32);
    }
    w.write_f32(speeds.client_move_multiplier() as f32); // leg-anim rate
    w.write_f32(combat.client_atk_speed_multiplier() as f32); // swing-anim rate
    w.write_f32(collision.radius as f32);
    w.write_f32(collision.height as f32);
    w.write_i32(p.hair_style); // visual hair
    w.write_i32(p.hair_color);
    w.write_i32(p.face);
    w.write_sized_string(&p.title);
    // Java reads these through `PlayerAppearance.getVisible*`, which blanks the
    // whole pledge identity while a cursed weapon is held.
    w.write_i32(p.visible_clan_id());
    w.write_i32(p.visible_clan_crest_id());
    w.write_i32(p.visible_ally_id());
    w.write_i32(p.visible_ally_crest_id());
    w.write_u8(!p.sitting as u8); // Java `!isSitting()`
    w.write_u8(speeds.running as u8);
    w.write_u8(state.in_combat as u8); // Java isInCombat — sword drawn
    // Java `isMounted() ? 0 : getMountType().ordinal()` — 0 either way.
    w.write_u8(if p.is_mounted() { 0 } else { p.mount_type });
    w.write_u8(p.store_type); // private store type
    w.write_i32(cubics.len() as i32);
    for id in cubics {
        w.write_i16(*id as i16);
    }
    w.write_u8(v.in_matching_room as u8); // Java isInMatchingRoom (G30)
    // Java: `insideZone(WATER) ? 1 : isFlyingMounted() ? 2 : 0`, where
    // `isFlyingMounted()` is *transform*-based (Gracia sky mounts) — a wyvern
    // rider stays 0 even in Java (its flight renders via the mount npc id +
    // the fly speeds above), so the `2` arm is unreachable here.
    w.write_u8(u8::from(v.in_water));
    w.write_i16(p.rec_have as i16); // recom have
    w.write_i32(if p.mount_npc_id == 0 {
        0
    } else {
        p.mount_npc_id + 1_000_000
    }); // mount npc id
    w.write_i32(p.class_id);
    w.write_i32(0); // nFootEffect
    // Java: `isMounted() ? 0 : _enchantLevel` — no weapon glow on a mount.
    w.write_u8(if p.is_mounted() {
        0
    } else {
        inventory.paperdoll_enchant_level(PaperdollSlot::RHand) as u8
    });
    w.write_u8(0); // cBackEnchant
    w.write_u8(0); // cHairEnchant
    w.write_u8(0); // cHair2Enchant
    w.write_u8(team); // cEventMatchTeamID
    w.write_i32(if p.cursed_weapon_equipped_id != 0 {
        0 // `getVisibleClanLargeCrestId()` — blanked with the rest.
    } else {
        state.clan_crest_large_id
    });
    w.write_u8(p.is_noble as u8); // noble (Java isNoble) — the nobless sparkle
    w.write_u8(if p.hero_aura { 2 } else { 0 }); // isHero || (isGM && GMHeroAura)
    let (bait_x, bait_y, bait_z) = state.fishing_bait.unwrap_or((0, 0, 0));
    w.write_u8(state.fishing_bait.is_some() as u8); // Java isFishing
    w.write_i32(bait_x);
    w.write_i32(bait_y);
    w.write_i32(bait_z);
    w.write_i32(p.name_color); // name color (from access level)
    w.write_i32(pos.heading);
    w.write_u8(p.pledge_class); // clan rank → on-head crown (calculatePledgeClass)
    w.write_i16(p.pledge_type as i16); // Java getPledgeType (0 = main clan)
    w.write_i32(p.title_color); // title color (from access level)
    w.write_u8(state.cursed_weapon_level); // cursed-weapon glow stage
    w.write_i32(state.clan_reputation);
    w.write_i32(p.transform_display_id); // transformation display id
    w.write_i32(0); // agathion id
    w.write_u8(0); // nPvPRestrainStatus
    w.write_i32(pvitals.cur_cp.round() as i32);
    w.write_i32(vitals.cur_hp.round() as i32);
    w.write_i32(vitals.max_hp);
    w.write_i32(vitals.cur_mp.round() as i32);
    w.write_i32(vitals.max_mp);
    w.write_u8(0); // cBRLectureMark
    // The abnormal-visual list everyone nearby sees on this character — the
    // stun swirl, poison tint, silence mark — then the team's effect.
    w.write_i32(ave_count as i32);
    for &id in visuals {
        w.write_i16(id);
    }
    if let Some(id) = team_ave {
        w.write_i16(id);
    }
    w.write_u8(if p.true_hero { 100 } else { 0 }); // Java isTrueHero (//settruehero)
    w.write_u8(crate::network::user_info::hair_accessory_enabled(v) as u8);
    w.write_u8(0); // used ability points
    w.write_i32(0); // nCursedWeaponClassId
    w.write_i32(v.afk_animation);
    w.write_i32(v.rank_crown); // rank
    w.write_i16(0); // fame
    w.write_i32(p.class_id);
    // Hair colour shifted by one: down for the Warg and Blood Rose lines.
    w.write_i32(if (247..=254).contains(&p.base_class_id) {
        p.hair_color - 1
    } else {
        p.hair_color + 1
    });
    w.write_i32(state.server_id);
    w.write_i32(0); // subAgathionList

    // RealtimeParameters, its length counting itself.
    w.write_i16((32 + p.name.encode_utf16().count() * 2) as i16);
    w.write_u8(0); // cCreateOrUpdate
    w.write_u8(0); // cShowSpawnEvent
    w.write_i32(pos.x);
    w.write_i32(pos.y);
    w.write_i32(pos.z);
    w.write_i32(0); // vehicle object id
    w.write_sized_string(&p.name);
    w.write_u8(state.alike_dead as u8); // Java !isInOlympiadMode() && isAlikeDead()
    w.write_u8((crate::model::class_names::level(p.class_id) + 1) as u8); // Vanguard mount
    w.write_i32(0); // nlastDeadStatus
    w.write_i32(0); // nEnemyKillCount
    w.into_bytes()
}
