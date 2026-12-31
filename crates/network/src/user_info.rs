//! Port of `serverpackets/UserInfo` (protocol 140) — the masked, multi-block
//! packet that tells the client everything about its own character. A full
//! update sends **all 23 `UserInfoType` blocks** (Java `new UserInfo(player)`),
//! so the mask is `[0xFF, 0xFF, 0xFE]` (reversed bit order, see `masks`); a
//! partial one (`user_info_of`) only the blocks its caller names. The values Rust
//! cannot fill yet are the ones whose systems are unported: LUC/CHA (class
//! templates, S5) and item attributes, which leave the element blocks to the
//! stat modifiers alone.

use commons::network::{Opcode, PacketWriter};
use commons::unsigned::ToUnsigned;

use crate::masks::{build_mask, contains_mask};
use crate::server_packets::opcodes;
use data::GameData;
use data::enums::UserInfoType;
use data::item_data::kinds::CrystalType;
use data::model::components::stats::CombatStats;
use data::model::inventory::PaperdollSlot;
use data::model::skill::effects::SkillEffect;
use data::model::stats::Element;

pub const OPCODE_USER_INFO: u8 = 0x32;

use data::model::skill::abnormal::STEALTH_CLIENT_ID;

/// Port of `serverpackets/ExUserInfoAbnormalVisualEffect`. Carries the
/// transformation id (so the GM sees their own transformed model — `UserInfo` has
/// no transform field) and the abnormal-effect list, of which STEALTH
/// (GM invisibility) is the only one we model (Java appends STEALTH whenever
/// `isInvisible()`). Sent to the player's own client.
/// `ExUserInfoCubic` — sent to the owner: its cubic template ids and its
/// agathion's npc id.
#[must_use]
pub fn ex_user_info_cubic(object_id: i32, cubic_ids: &[i32], agathion_id: i32) -> Vec<u8> {
    let mut w = opcodes::EX_USER_INFO_CUBIC.writer();
    w.write_i32(object_id);
    w.write_i16(cubic_ids.len() as i16);
    for &id in cubic_ids {
        w.write_i16(id as i16);
    }
    w.write_i32(agathion_id);
    w.into_bytes()
}

#[must_use]
pub fn ex_user_info_abnormal_visual_effect(
    object_id: i32,
    invisible: bool,
    transform_id: i32,
    visuals: &[i16],
) -> Vec<u8> {
    let mut w = opcodes::EX_USER_INFO_ABNORMAL_VISUAL_EFFECT.writer();
    w.write_i32(object_id);
    // Java `getTransformationId()` — the transform's own id, not the display
    // id `CharInfo` carries.
    w.write_i32(transform_id);
    // The buff-driven visuals, plus STEALTH when GM-invisible (Java appends it
    // to the set rather than sending it alone).
    let stealth = invisible && !visuals.contains(&STEALTH_CLIENT_ID);
    write_abnormal_visuals(&mut w, visuals, stealth);
    w.into_bytes()
}

/// The counted list of abnormal visual effects, STEALTH last when `stealth`.
pub(crate) fn write_abnormal_visuals(w: &mut PacketWriter, visuals: &[i16], stealth: bool) {
    w.write_i32((visuals.len() + usize::from(stealth)) as i32);
    for &id in visuals {
        w.write_i16(id);
    }
    if stealth {
        w.write_i16(STEALTH_CLIENT_ID);
    }
}

/// The nine combat stats `UserInfo` and `GMViewCharacterInfo` open theirs
/// with; the magic defence ones follow, in each packet's own order.
pub(crate) fn write_combat_stats(w: &mut PacketWriter, combat: &CombatStats) {
    w.write_i32(combat.p_atk as i32);
    w.write_i32(combat.p_atk_spd);
    w.write_i32(combat.p_def as i32);
    w.write_i32(combat.evasion);
    w.write_i32(combat.accuracy);
    w.write_i32(combat.crit_hit as i32);
    w.write_i32(combat.m_atk as i32);
    w.write_i32(combat.m_atk_spd);
    w.write_i32(combat.p_atk_spd); // the client reads the physical speed twice
}

/// `Player.isHairAccessoryEnabled()`: the `HAIR_ACCESSORY_ENABLED`
/// variable, shown when absent.
pub(crate) fn hair_accessory_enabled(v: &data::model::PlayerView) -> bool {
    v.variables.is_none_or(|vars| {
        vars.get_bool(
            data::model::components::player::HAIR_ACCESSORY_ENABLED,
            true,
        )
    })
}

/// `Player.getVisualHair()`, `getVisualHairColor()`, `getVisualFace()`: the
/// Beauty Shop's look where one is set, the character's own otherwise.
pub(crate) fn visual_appearance(v: &data::model::PlayerView) -> (i32, i32, i32) {
    use data::model::components::player::{VISUAL_FACE_ID, VISUAL_HAIR_COLOR_ID, VISUAL_HAIR_ID};
    let get = |key, own| v.variables.map_or(own, |vars| vars.get_int(key, own));
    (
        get(VISUAL_HAIR_ID, v.p.hair_style),
        get(VISUAL_HAIR_COLOR_ID, v.p.hair_color),
        get(VISUAL_FACE_ID, v.p.face),
    )
}

/// The water/air byte `UserInfo` and `CharInfo` share:
/// `isInsideZone(WATER) ? 1 : isFlyingMounted() ? 2 : 0`.
#[must_use]
pub fn movement_kind(in_water: bool, transform_flying: bool) -> u8 {
    if in_water {
        1
    } else if transform_flying {
        2
    } else {
        0
    }
}

/// The APPAREANCE (sic) block.
fn write_appearance(w: &mut PacketWriter, v: &data::model::PlayerView) {
    w.write_i16(UserInfoType::Appearance.block_length() as i16);
    let (hair, hair_color, face) = visual_appearance(v);
    w.write_i32(hair);
    w.write_i32(hair_color);
    w.write_i32(face);
    w.write_u8(u8::from(hair_accessory_enabled(v)));
}

/// `new UserInfo(player)`: every block.
#[must_use]
pub fn user_info(
    v: &data::model::PlayerView,
    data: &GameData,
    cfg: &data::config::CharacterConfig,
    relation: i32,
) -> Vec<u8> {
    user_info_of(v, data, cfg, relation, &UserInfoType::VALUES)
}

/// `new UserInfo(player, false)` + `addComponentType(types)`: the header
/// and the requested blocks alone, in mask order, as
/// `broadcastUserInfo(UserInfoType...)` and `broadcastModifiedStats` send it.
/// A type named twice counts once (`addComponentType` skips a set bit).
#[must_use]
pub fn user_info_of(
    v: &data::model::PlayerView,
    data: &GameData,
    cfg: &data::config::CharacterConfig,
    relation: i32,
    types: &[UserInfoType],
) -> Vec<u8> {
    let masks = build_mask::<3>(types.iter().map(data::enums::UserInfoType::mask));
    let has = |t: UserInfoType| contains_mask(&masks, t.mask());
    let data::model::PlayerView {
        skills,
        p,
        pos,
        vitals,
        pvitals,
        base,
        speeds,
        collision,
        combat,
        inventory,
        ..
    } = v;
    let name_units = p.shown_name().encode_utf16().count() as i32;
    // `if (player.isGM() && player.isInvisible()) _title = "[Invisible]"`: a
    // hidden GM reads the state off their own title bar.
    let title: &str = if v.invisible && p.is_gm(data) {
        "[Invisible]"
    } else {
        &p.title
    };
    let title_units = title.encode_utf16().count() as i32;

    // Java `calcBlockSize`: 5 header bytes + each sent block's length, where
    // BASIC_INFO and CLAN additionally carry the name/title UTF-16 bytes.
    let init_size: i32 = 5 + UserInfoType::VALUES
        .iter()
        .filter(|&&t| has(t))
        .map(|t| {
            t.block_length()
                + match t {
                    UserInfoType::BasicInfo => name_units * 2,
                    UserInfoType::Clan => title_units * 2,
                    _ => 0,
                }
        })
        .sum::<i32>();

    // UserInfo carries the full masked stat block — sized up front so the
    // build never reallocates.
    let mut w = PacketWriter::with_capacity(512);
    w.write_u8(OPCODE_USER_INFO);
    w.write_i32(p.object_id);
    w.write_i32(init_size);
    // The mask-bit count: Salvation hardcodes 24 though `UserInfoType` still
    // has 23 entries in three mask bytes.
    w.write_i16(24);
    w.write_bytes(&masks);

    if has(UserInfoType::Relation) {
        // RELATION — party/clan bitmask (Java `calculateRelation`); the caller
        // computes it via `game_loop::character::player_info::calculate_relation`. Siege (0x80) is
        // unported and stays clear.
        w.write_i32(relation);
    }

    if has(UserInfoType::BasicInfo) {
        // BASIC_INFO (+ name*2)
        w.write_i16((UserInfoType::BasicInfo.block_length() + name_units * 2) as i16);
        w.write_sized_string(p.shown_name());
        w.write_u8(u8::from(p.is_gm(data))); // isGM — enables the client's `//command` bar
        w.write_u8(p.race.cast_unsigned() as u8);
        w.write_u8(u8::from(p.is_female));
        // `getBaseTemplate().getPlayerClass().getRootClass()`.
        w.write_i32(data::model::class_names::root_class(
            p.base_template_class(),
        ));
        w.write_i32(p.class_id);
        w.write_u8(p.level.cast_unsigned() as u8);
    }

    if has(UserInfoType::BaseStats) {
        // BASE_STATS
        w.write_i16(UserInfoType::BaseStats.block_length() as i16);
        w.write_i16(base.str_ as i16);
        w.write_i16(base.dex as i16);
        w.write_i16(base.con as i16);
        w.write_i16(base.int_ as i16);
        w.write_i16(base.wit as i16);
        w.write_i16(base.men as i16);
        w.write_i16(base.luc as i16);
        w.write_i16(base.cha as i16);
    }

    if has(UserInfoType::MaxHpCpMp) {
        // MAX_HPCPMP
        w.write_i16(UserInfoType::MaxHpCpMp.block_length() as i16);
        w.write_i32(vitals.max_hp);
        w.write_i32(vitals.max_mp);
        w.write_i32(pvitals.max_cp);
    }

    if has(UserInfoType::CurrentHpMpCpExpSp) {
        // CURRENT_HPMPCP_EXP_SP
        w.write_i16(UserInfoType::CurrentHpMpCpExpSp.block_length() as i16);
        w.write_i32(vitals.cur_hp.round() as i32);
        w.write_i32(vitals.cur_mp.round() as i32);
        w.write_i32(pvitals.cur_cp.round() as i32);
        w.write_i64(p.sp);
        w.write_i64(p.exp);
        w.write_f64(p.exp_percent(data));
    }

    if has(UserInfoType::EnchantLevel) {
        // ENCHANTLEVEL — weapon enchant (R-hand) then Java's `getArmorMinEnchant()`:
        // the best enchant *floor* across the worn armor sets. The name reads
        // backwards — it is a max over each set's minimum piece — and it is what
        // draws the +6 set glow.
        w.write_i16(UserInfoType::EnchantLevel.block_length() as i16);
        w.write_u8(
            inventory
                .paperdoll_enchant_level(PaperdollSlot::RHand)
                .cast_unsigned() as u8,
        );
        w.write_u8(
            data::model::armor_sets::max_set_enchant_for(&data.armor_sets, inventory).to_u8(),
        );
    }

    if has(UserInfoType::Appearance) {
        // APPAREANCE (sic)
        write_appearance(&mut w, v);
    }

    if has(UserInfoType::Status) {
        // STATUS
        w.write_i16(UserInfoType::Status.block_length() as i16);
        w.write_u8(p.mount_type); // mount type (0 none, 1 strider, 2 wyvern, 3 wolf)
        w.write_u8(p.store_type); // private store type
        // Java: `getCrystallizeGrade() != ItemGrade.NONE`. The grade is set by a
        // passive's `Crystallize` effect while the skill is known (`addSkill`
        // stops the old level's effects before it starts the new one's).
        let can_crystallize = skills.0.iter().any(|(&id, &lvl)| {
            data.skill_data.get(id, lvl).is_some_and(|s| {
                s.effects.iter().any(
                    |e| matches!(e, SkillEffect::Crystallize { grade } if *grade != CrystalType::None),
                )
            })
        });
        w.write_u8(u8::from(can_crystallize));
        // `getAbilityPoints() - getAbilityPointsUsed()`.
        w.write_u8((p.ability_points() - v.ability_points_used()).cast_unsigned() as u8);
    }

    if has(UserInfoType::Stats) {
        // STATS — the finalized combat stats.
        //
        // The leading short is Java's `getActiveWeaponItem() != null ? 40 : 20`.
        // A player bare-handed still has their fist template
        // (`findFistsWeaponItem`, set at restore), so it is always 40.
        w.write_i16(UserInfoType::Stats.block_length() as i16);
        w.write_i16(40);
        write_combat_stats(&mut w, combat);
        w.write_i32(combat.magic_evasion);
        w.write_i32(combat.m_def as i32);
        w.write_i32(combat.magic_accuracy);
        w.write_i32(combat.m_crit_hit as i32);
    }

    if has(UserInfoType::Elementals) {
        // ELEMENTALS — `getDefenseElementValue` for the six attributes in client
        // order: the worn armor's attributes and the modifiers.
        w.write_i16(UserInfoType::Elementals.block_length() as i16);
        for element in Element::ALL {
            w.write_i16(data::model::attributes::element_value(v.mods, element, true, 0.0) as i16);
        }
    }

    if has(UserInfoType::Position) {
        // POSITION
        w.write_i16(UserInfoType::Position.block_length() as i16);
        w.write_i32(pos.x);
        w.write_i32(pos.y);
        w.write_i32(pos.z);
        w.write_i32(v.vehicle.map_or(0, |seat| seat.boat_object_id));
    }

    if has(UserInfoType::Speed) {
        // SPEED — sent divided by the move multiplier (Java `_runSpd = round(
        // getRunSpeed() / _moveMultiplier)`); the client multiplies it back.
        w.write_i16(UserInfoType::Speed.block_length() as i16);
        for spd in speeds.client_speed_fields() {
            w.write_i16(spd);
        }
        w.write_i16(0); // _flRunSpd (never set in Java)
        w.write_i16(0); // _flWalkSpd (never set in Java)
        // `_flyRunSpd/_flyWalkSpd = isFlying() ? run/walk : 0` — a wyvern rider's
        // client uses these for the flight animation; zeros froze it mid-air.
        let [fly_run, fly_walk] = speeds.client_fly_speeds(p.is_flying());
        w.write_i16(fly_run);
        w.write_i16(fly_walk);
    }

    if has(UserInfoType::Multiplier) {
        // MULTIPLIER
        w.write_i16(UserInfoType::Multiplier.block_length() as i16);
        w.write_f64(speeds.client_move_multiplier()); // Java getMovementSpeedMultiplier (leg-anim rate)
        w.write_f64(combat.client_atk_speed_multiplier()); // Java getAttackSpeedMultiplier (swing-anim rate)
    }

    if has(UserInfoType::ColRadiusHeight) {
        // COL_RADIUS_HEIGHT
        w.write_i16(UserInfoType::ColRadiusHeight.block_length() as i16);
        w.write_f64(collision.radius);
        w.write_f64(collision.height);
    }

    if has(UserInfoType::AtkElemental) {
        // ATK_ELEMENTAL — `CreatureStat.getAttackElement`: the weapon's own
        // attribute, else the first attribute whose power is the strictly highest
        // above 0; NONE (client id -2), with value 0, when there is none.
        w.write_i16(UserInfoType::AtkElemental.block_length() as i16);
        let attack_element = data::model::attributes::attack_element(v.mods);
        w.write_u8(
            attack_element
                .map_or(-2i8, |el| el.index() as i8)
                .cast_unsigned(),
        );
        w.write_i16(attack_element.map_or(0, |el| {
            data::model::attributes::element_value(v.mods, el, false, 0.0)
        }) as i16);
    }

    if has(UserInfoType::Clan) {
        // CLAN (+ title*2). Java writes the player's **own** pledge here — the raw
        // `getClanId` / `getClanCrestId` / `getAllyId` getters, not the
        // appearance's visible ones — so a cursed-weapon wielder or a CoC
        // disguise still sees their own clan in the UI; only onlookers' `CharInfo`
        // hides it. The large crest is `getClanCrestLargeId`, which the view
        // resolves (castle or clan hall owners only).
        w.write_i16((UserInfoType::Clan.block_length() + title_units * 2) as i16);
        w.write_sized_string(title);
        w.write_i16(p.pledge_type as i16); // Java getPledgeType (0 = main clan)
        w.write_i32(p.clan_id);
        w.write_i32(v.clan_crest_large_id);
        w.write_i32(p.clan_crest_id); // Java getClanCrestId
        w.write_i32(p.clan_privs);
        w.write_u8(u8::from(p.clan_leader));
        w.write_i32(p.ally_id);
        w.write_i32(if p.ally_id == 0 { 0 } else { p.ally_crest_id });
        w.write_u8(u8::from(v.in_matching_room)); // isInMatchingRoom (G30)
    }

    if has(UserInfoType::Social) {
        // SOCIAL
        w.write_i16(UserInfoType::Social.block_length() as i16);
        w.write_u8(v.pvp_flag); // pvp flag
        w.write_i32(p.reputation);
        w.write_u8(u8::from(p.is_noble) + u8::from(p.is_exalted)); // Java getNobleLevel — the nobless sparkle
        w.write_u8(u8::from(p.hero_aura)); // hero (isHero || (isGM && GMHeroAura))
        w.write_u8(p.pledge_class); // clan rank → on-head crown (calculatePledgeClass)
        w.write_i32(p.pk_kills);
        w.write_i32(p.pvp_kills);
        w.write_i16(p.rec_left as i16); // recom left
        w.write_i16(p.rec_have as i16); // recom have
    }

    if has(UserInfoType::VitaFame) {
        // VITA_FAME
        w.write_i16(UserInfoType::VitaFame.block_length() as i16);
        w.write_i32(p.vitality_points);
        w.write_u8(0); // vita bonus
        w.write_i32(p.fame);
        w.write_i32(p.raidboss_points);
    }

    if has(UserInfoType::Slots) {
        // SLOTS, 11 bytes in protocol 140 (the init size above still counts
        // `UserInfoType`'s 9, as Java's does). Byte 3 is the team aura
        // (`//setteam`).
        let open = data::model::inventory::OpenSlots::of_player(p.entered_world, v.mods);
        w.write_i16(11);
        w.write_u8(open.talisman as u8);
        w.write_u8(open.brooch_jewel as u8);
        w.write_u8(p.team);
        w.write_i32(0);
        // Charm slots: the first agathion slot is the "main" one, so the client
        // gets a flag for it and a count of the rest.
        w.write_u8(u8::from(open.agathion > 0));
        w.write_u8(open.agathion.saturating_sub(1) as u8);
    }

    if has(UserInfoType::Movements) {
        // MOVEMENTS
        w.write_i16(UserInfoType::Movements.block_length() as i16);
        // Java: `insideZone(WATER) ? 1 : isFlyingMounted() ? 2 : 0`.
        // `isFlyingMounted()` is *transform*-based (a flying transform such as
        // the Gracia sky mounts); a wyvern rider is `isFlying()` but **not**
        // `isFlyingMounted()`, so Java writes 0 for them — their flight renders
        // from the mount npc id and the fly speeds.
        w.write_u8(movement_kind(v.in_water, p.transform_flying));
        w.write_u8(u8::from(speeds.running));
    }

    if has(UserInfoType::Color) {
        // COLOR
        w.write_i16(UserInfoType::Color.block_length() as i16);
        w.write_i32(v.p.name_color); // name color (from access level)
        w.write_i32(v.p.title_color); // title color (from access level)
    }

    if has(UserInfoType::InventoryLimit) {
        // INVENTORY_LIMIT
        w.write_i16(UserInfoType::InventoryLimit.block_length() as i16);
        w.write_i16(0);
        w.write_i16(0);
        w.write_i16(data::model::stat_finalize::finalize(
            v.mods,
            data::model::stats::Stat::InventoryNormal,
            f64::from(cfg.inventory_limit_for(p.race, p.is_gm(data))),
        ) as i16);
        // Java: `isCursedWeaponEquipped() ? getLevel(cursedWeaponEquippedId) : 0` —
        // the wielder's stage, which is what colours the name in the client.
        w.write_u8(v.cursed_weapon_level);
    }

    if has(UserInfoType::TrueHero) {
        // TRUE_HERO — Java `isTrueHero() ? 100 : 0`, a hero flag of its own
        // (`//settruehero`), independent of the SOCIAL glow byte above.
        w.write_i16(UserInfoType::TrueHero.block_length() as i16);
        w.write_i32(0);
        w.write_i16(0);
        w.write_u8(if p.true_hero { 100 } else { 0 });
    }

    w.into_bytes()
}
