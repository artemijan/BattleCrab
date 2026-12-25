//! `CharInfo` (how a player appears to others) and `DeleteObject`.

use commons::network::PacketWriter;

use super::opcodes;
use crate::model::inventory::PaperdollSlot;

/// Port of `serverpackets/ExNewSkillToLearnByLevelUp` — no body.
pub fn ex_new_skill_to_learn_by_level_up() -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_NEW_SKILL_TO_LEARN_BY_LEVEL_UP);
    w.into_bytes()
}

/// Port of `serverpackets/ExVoteSystemInfo` — the recommendation panel state.
/// The bonus fields (`bonusTime`/`bonusVal`/`bonusType`) are always 0, as
/// Java's constructor hard-codes them.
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
    w.write_u8(0); // c2
    w.into_bytes()
}

/// `CharInfo.PAPERDOLL_ORDER` — the 12-slot equipment view other clients get
/// (a subset of the 33-slot `UserInfo` order; `RHand` repeats for LRHAND).
const CHAR_INFO_PAPERDOLL_ORDER: [PaperdollSlot; 12] = [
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

/// `ServerPacket.PAPERDOLL_ORDER_AUGMENT`.
const CHAR_INFO_PAPERDOLL_ORDER_AUGMENT: [PaperdollSlot; 3] = [
    PaperdollSlot::RHand,
    PaperdollSlot::LHand,
    PaperdollSlot::RHand,
];

/// `ServerPacket.PAPERDOLL_ORDER_VISUAL_ID`.
pub const CHAR_INFO_PAPERDOLL_ORDER_VISUAL_ID: [PaperdollSlot; 9] = [
    PaperdollSlot::RHand,
    PaperdollSlot::LHand,
    PaperdollSlot::RHand,
    PaperdollSlot::Gloves,
    PaperdollSlot::Chest,
    PaperdollSlot::Legs,
    PaperdollSlot::Feet,
    PaperdollSlot::Hair,
    PaperdollSlot::Hair2,
];

/// The `CharInfo` fields Java reads off *managers* rather than off the player
/// inside the packet ctor — the clan, `CursedWeaponsManager.getLevel`,
/// `AttackStanceTaskManager` (`isInCombat`), death, and the fishing session.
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
    /// Java `isFishing()`.
    pub is_fishing: bool,
    /// Java `getFishing().getBaitLocation()`: the last bob, kept after the
    /// session ends (zeros before the first cast and after a cast that found
    /// no water).
    pub fishing_bait: (i32, i32, i32),
    /// Java `getInventory().getArmorMinEnchant()` — the worn armor sets' best
    /// enchant floor, which is what draws the +6 set glow on other players.
    /// Passed in rather than derived here because the packet builder has no
    /// `GameData` to reach `ArmorSetData` through.
    pub armor_min_enchant: u8,
    /// `getPaperdollItemVisualId` for [`CHAR_INFO_PAPERDOLL_ORDER_VISUAL_ID`]:
    /// the race check needs `AppearanceData`, which the builder has no path to.
    pub visual_ids: [i32; 9],
    /// Java `CharInfo(player, gmSeeInvis)`: the variant an invisible player is
    /// described with to a GM — title "Invisible" and the STEALTH glow added
    /// to the abnormal list. Per observer, unlike the rest of this struct.
    pub gm_see_invis: bool,
    /// Java `isInvisible()`, the byte after `isAlikeDead`.
    pub invisible: bool,
}

/// Port of `serverpackets/CharInfo` — how this player appears on *other*
/// players' clients (the counterpart of `UserInfo` for the owner). A rider is
/// placed by their seat on the vehicle. The GM-sees-invisible variant is
/// [`CharInfoState::gm_see_invis`]; who gets which is the callers'
/// (`visibility::char_info_sight`). `visuals` is the creature's
/// live abnormal-visual client-id list (`game_loop::abnormal::visual_effects`),
/// passed in rather than read off the view because `PlayerView` carries no
/// `Buffs`; `state` carries the manager-sourced fields ([`CharInfoState`]).
pub fn char_info(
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
    // Sized up front: CharInfo is the biggest packet the server broadcasts, and
    // a crowded region sends one per observer.
    let mut w = PacketWriter::with_capacity(512);
    w.write_u8(opcodes::CHAR_INFO);
    w.write_u8(0); // Grand Crusade
    match v.vehicle {
        Some(seat) => {
            w.write_i32(seat.seat_x);
            w.write_i32(seat.seat_y);
            w.write_i32(seat.seat_z);
            w.write_i32(seat.boat_object_id);
        }
        None => {
            w.write_i32(pos.x);
            w.write_i32(pos.y);
            w.write_i32(pos.z);
            w.write_i32(0);
        }
    }
    w.write_i32(p.object_id);
    w.write_string(p.shown_name());
    w.write_i16(p.race as i16);
    w.write_u8(p.is_female as u8);
    // `getBaseTemplate().getPlayerClass().getRootClass()`.
    w.write_i32(crate::model::class_names::root_class(
        p.base_template_class(),
    ));

    for slot in CHAR_INFO_PAPERDOLL_ORDER {
        let item_id = inventory.paperdoll_item_id(slot);
        w.write_i32(item_id);
    }
    for slot in CHAR_INFO_PAPERDOLL_ORDER_AUGMENT {
        let augment = inventory.paperdoll_augmentation(slot);
        w.write_i32(augment.map_or(0, |a| a.0));
        w.write_i32(augment.map_or(0, |a| a.1));
    }
    w.write_u8(state.armor_min_enchant);
    for visual_id in state.visual_ids {
        w.write_i32(visual_id);
    }

    w.write_u8(v.pvp_flag); // pvp flag (Java getPvpFlag) — the purple name
    w.write_i32(p.reputation);
    w.write_i32(combat.m_atk_spd);
    w.write_i32(combat.p_atk_spd);
    // Sent divided by the move multiplier (Java `_runSpd = round(getRunSpeed()
    // / _moveMultiplier)`); the client multiplies it back.
    let client_speeds = speeds.client_speed_fields();
    for spd in client_speeds {
        w.write_i16(spd);
    }
    // `_flyRunSpd/_flyWalkSpd = isFlying() ? run/walk : 0`, written twice
    // (Java sends the same pair for both fly slots) — onlookers' clients use
    // these to animate a wyvern rider's flight.
    let (fly_run, fly_walk) = if p.is_flying() {
        (client_speeds[0], client_speeds[1])
    } else {
        (0, 0)
    };
    w.write_i16(fly_run);
    w.write_i16(fly_walk);
    w.write_i16(fly_run);
    w.write_i16(fly_walk);
    w.write_f64(speeds.client_move_multiplier()); // Java getMovementSpeedMultiplier (leg-anim rate)
    w.write_f64(combat.client_atk_speed_multiplier()); // Java getAttackSpeedMultiplier (swing-anim rate)
    w.write_f64(collision.radius);
    w.write_f64(collision.height);
    let (hair, hair_color, face) = crate::network::user_info::visual_appearance(v);
    w.write_i32(hair);
    w.write_i32(hair_color);
    w.write_i32(face);
    // `_gmSeeInvis ? "Invisible" : getVisibleTitle()`
    w.write_string(if state.gm_see_invis {
        "Invisible"
    } else if p.visible_name.is_some() {
        ""
    } else {
        &p.title
    });
    // Java reads these through `PlayerAppearance.getVisible*`, which blanks the
    // whole pledge identity while a cursed weapon is held.
    w.write_i32(p.visible_clan_id());
    w.write_i32(p.visible_clan_crest_id());
    w.write_i32(p.visible_ally_id());
    w.write_i32(p.visible_ally_crest_id());
    w.write_u8(!p.sitting as u8); // Java `!isSitting()`
    w.write_u8(speeds.running as u8);
    w.write_u8(state.in_combat as u8); // Java isInCombat — sword drawn
    w.write_u8(state.alike_dead as u8); // Java !isInOlympiadMode() && isAlikeDead()
    w.write_u8(state.invisible as u8); // Java isInvisible()
    w.write_u8(p.mount_type); // mount type (1 strider, 2 wyvern, 3 wolf, 0 none)
    w.write_u8(p.store_type); // private store type
    // Cubic count then one short per cubic id. This was hard-coded to 0, so a
    // summoned cubic was invisible to every other player — the same shape as
    // the abnormal-visual-effect count before G19 fixed it.
    w.write_i16(cubics.len() as i16);
    for id in cubics {
        w.write_i16(*id as i16);
    }
    w.write_u8(v.in_matching_room as u8); // Java isInMatchingRoom (G30)
    // Java: `insideZone(WATER) ? 1 : isFlyingMounted() ? 2 : 0`, where
    // `isFlyingMounted()` is *transform*-based (a flying transform) — a
    // wyvern rider stays 0 even in Java (its flight renders via the mount npc
    // id + the fly speeds above).
    w.write_u8(crate::network::user_info::movement_kind(
        v.in_water,
        p.transform_flying,
    ));
    w.write_i16(p.rec_have as i16); // recom have
    w.write_i32(if p.mount_npc_id == 0 {
        0
    } else {
        p.mount_npc_id + 1_000_000
    }); // mount npc id
    w.write_i32(p.class_id);
    w.write_i32(0); // unknown field, labelled "Find me!" upstream — Java writes 0 too
    // Java: `isMounted() ? 0 : _enchantLevel` — no weapon glow on a mount.
    w.write_u8(if p.is_mounted() {
        0
    } else {
        inventory.paperdoll_enchant_level(PaperdollSlot::RHand) as u8
    });
    w.write_u8(v.p.team); // team aura (`//setteam`)
    w.write_i32(if p.hides_clan() {
        0 // `getVisibleClanLargeCrestId()` — blanked with the rest.
    } else {
        state.clan_crest_large_id
    });
    w.write_u8(p.is_noble as u8 + p.is_exalted as u8); // Java getNobleLevel — the nobless sparkle
    w.write_u8(p.hero_aura as u8); // hero (isHero || (isGM && GMHeroAura))
    let (bait_x, bait_y, bait_z) = state.fishing_bait;
    w.write_u8(state.is_fishing as u8); // Java isFishing
    w.write_i32(bait_x);
    w.write_i32(bait_y);
    w.write_i32(bait_z);
    w.write_i32(p.name_color); // name color (from access level)
    w.write_i32(pos.heading);
    w.write_u8(p.pledge_class); // clan rank → on-head crown (calculatePledgeClass)
    w.write_i16(p.pledge_type as i16); // Java getPledgeType (0 = main clan)
    w.write_i32(p.title_color); // title color (from access level)
    w.write_u8(state.cursed_weapon_level); // cursed-weapon glow stage
    w.write_i32(if p.visible_name.is_some() {
        0
    } else {
        state.clan_reputation
    });
    w.write_i32(p.transform_display_id); // transformation display id
    w.write_i32(p.agathion_id);
    w.write_u8(0); // nPvPRestrainStatus
    w.write_i32(pvitals.cur_cp.round() as i32);
    w.write_i32(vitals.max_hp);
    w.write_i32(vitals.cur_hp.round() as i32);
    w.write_i32(vitals.max_mp);
    w.write_i32(vitals.cur_mp.round() as i32);
    w.write_u8(0); // cBRLectureMark
    // `CharInfo`: the abnormal-visual list everyone nearby sees on this
    // character — the stun swirl, poison tint, silence mark — plus STEALTH
    // appended when a GM sees through invisibility (`_gmSeeInvis`). As on
    // `ExUserInfoAbnormalVisualEffect`, it is not written twice.
    use crate::model::skill::abnormal::STEALTH_CLIENT_ID;
    let stealth = state.gm_see_invis && !visuals.contains(&STEALTH_CLIENT_ID);
    w.write_i32((visuals.len() + usize::from(stealth)) as i32);
    for &id in visuals {
        w.write_i16(id);
    }
    if stealth {
        w.write_i16(STEALTH_CLIENT_ID);
    }
    w.write_u8(if p.true_hero { 100 } else { 0 }); // Java isTrueHero (//settruehero)
    w.write_u8(crate::network::user_info::hair_accessory_enabled(v) as u8);
    w.write_u8(v.ability_points_used() as u8); // used ability points
    w.into_bytes()
}

/// Port of `serverpackets/FakePlayerInfo` — a fake player's NPC drawn as a
/// player (`CHAR_INFO`), its equipment and appearance from the `<fakePlayer>`
/// holder and its state from the NPC. `collision` is the NPC's current
/// cylinder (`getCollisionRadius`/`Height`); `visuals` its abnormal visual
/// effects. Java writes the NPC's script value as the pvp flag.
pub fn fake_player_info(
    v: &crate::model::npc::NpcView,
    t: &crate::data::npc_data::NpcTemplate,
    fpc: &crate::data::fake_player_data::FakePlayerInfo,
    // `ClanTable.getClan(holder.getClanId())`.
    clan: Option<&crate::model::clan::Clan>,
    collision: (f64, f64),
    visuals: &[i16],
) -> Vec<u8> {
    let crate::model::npc::NpcView {
        npc,
        pos,
        vitals,
        speeds,
        in_combat,
        invisible,
        in_water,
        team,
        combat,
        ..
    } = v;
    let mut w = PacketWriter::with_capacity(512);
    w.write_u8(opcodes::CHAR_INFO);
    w.write_u8(0); // Grand Crusade
    w.write_i32(pos.x);
    w.write_i32(pos.y);
    w.write_i32(pos.z);
    w.write_i32(0); // vehicleId
    w.write_i32(npc.object_id);
    w.write_string(&t.name);
    w.write_i16(t.race.unwrap_or(0) as i16);
    w.write_u8(t.is_female as u8);
    w.write_i32(crate::model::class_names::root_class(fpc.class_id));
    w.write_i32(0); // Inventory.PAPERDOLL_UNDER
    for id in [
        fpc.equip_head,
        fpc.equip_rhand,
        fpc.equip_lhand,
        fpc.equip_gloves,
        fpc.equip_chest,
        fpc.equip_legs,
        fpc.equip_feet,
        fpc.equip_cloak,
        fpc.equip_rhand, // dual hand
        fpc.equip_hair,
        fpc.equip_hair2,
    ] {
        w.write_i32(id);
    }
    for _ in CHAR_INFO_PAPERDOLL_ORDER_AUGMENT {
        w.write_i32(0);
        w.write_i32(0);
    }
    w.write_u8(fpc.armor_enchant_level as u8);
    for _ in CHAR_INFO_PAPERDOLL_ORDER_VISUAL_ID {
        w.write_i32(0);
    }
    w.write_u8(npc.script_value as u8); // getPvpFlag()
    w.write_i32(0); // getReputation(): nothing sets an NPC's
    let (p_atk_spd, m_atk_spd) = combat.map_or((t.base_p_atk_spd as i32, t.base_m_atk_spd), |c| {
        (c.p_atk_spd, c.m_atk_spd)
    });
    w.write_i32(m_atk_spd);
    w.write_i32(p_atk_spd);
    let client_speeds = speeds.client_speed_fields();
    for spd in client_speeds {
        w.write_i16(spd);
    }
    let (fly_run, fly_walk) = if t.flying || npc.transform_flying {
        (client_speeds[0], client_speeds[1])
    } else {
        (0, 0)
    };
    w.write_i16(fly_run);
    w.write_i16(fly_walk);
    w.write_i16(fly_run);
    w.write_i16(fly_walk);
    w.write_f64(speeds.client_move_multiplier());
    w.write_f64(combat.map_or(1.0, |c| c.client_atk_speed_multiplier()));
    w.write_f64(collision.0);
    w.write_f64(collision.1);
    w.write_i32(fpc.hair);
    w.write_i32(fpc.hair_color);
    w.write_i32(fpc.face);
    w.write_string(&t.title);
    let field = |f: fn(&crate::model::clan::Clan) -> i32| clan.map_or(0, f);
    w.write_i32(field(|c| c.id));
    w.write_i32(field(|c| c.crest_id));
    w.write_i32(field(|c| c.ally_id));
    w.write_i32(field(|c| c.ally_crest_id));
    w.write_u8(!fpc.sitting as u8);
    w.write_u8(speeds.running as u8);
    w.write_u8(*in_combat as u8);
    w.write_u8(vitals.dead as u8); // isAlikeDead()
    w.write_u8(*invisible as u8);
    w.write_u8(0); // mount type
    w.write_u8(fpc.private_store_type as u8);
    w.write_i16(0); // cubics
    w.write_u8(0); // isInMatchingRoom
    w.write_u8(*in_water as u8);
    w.write_i16(fpc.recommends as i16);
    w.write_i32(0); // mount npc id
    w.write_i32(fpc.class_id);
    w.write_i32(0);
    w.write_u8(fpc.weapon_enchant_level as u8);
    w.write_u8(*team);
    w.write_i32(field(|c| c.crest_large_id));
    w.write_u8(fpc.noble_level as u8);
    w.write_u8(fpc.hero as u8);
    w.write_u8(fpc.fishing as u8);
    w.write_i32(fpc.bait_location.0);
    w.write_i32(fpc.bait_location.1);
    w.write_i32(fpc.bait_location.2);
    w.write_i32(fpc.name_color);
    w.write_i32(pos.heading);
    w.write_u8(fpc.pledge_status as u8);
    w.write_i16(0); // pledge type
    w.write_i32(fpc.title_color);
    w.write_u8(0); // cursed weapon
    w.write_i32(0); // clan reputation
    w.write_i32(0); // transformation display id
    w.write_i32(fpc.agathion_id);
    w.write_u8(0);
    w.write_i32(0); // current CP
    w.write_i32(vitals.max_hp);
    w.write_i32(vitals.cur_hp.round() as i32);
    w.write_i32(vitals.max_mp);
    w.write_i32(vitals.cur_mp.round() as i32);
    w.write_u8(0);
    use crate::model::skill::abnormal::STEALTH_CLIENT_ID;
    w.write_i32((visuals.len() + usize::from(*invisible)) as i32);
    for &id in visuals {
        w.write_i16(id);
    }
    if *invisible {
        w.write_i16(STEALTH_CLIENT_ID);
    }
    w.write_u8(0); // cocPlayer position
    w.write_u8((fpc.hair > 0 || fpc.equip_hair2 > 0) as u8);
    w.write_u8(0); // used ability points
    w.into_bytes()
}
