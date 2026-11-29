//! Port of `serverpackets/UserInfo` (Essence, protocol 542) — the masked,
//! multi-block packet that tells the client everything about its own
//! character. We send **all 30 `UserInfoType` blocks** (Java `new
//! UserInfo(player)`), so the mask is `[0xFF, 0xFF, 0xFF, 0xFC]` (reversed bit
//! order, see `masks`). Essence writes the element blocks, fame and raid
//! points as 0. The values Rust cannot fill yet are the ones whose systems are
//! unported: the weapon-bonus and artifact-slot stats (E5's stat keys),
//! elemental spirits and the ranking.

use commons::network::PacketWriter;

use crate::data::GameData;
use crate::enums::UserInfoType;
use crate::model::components::player::ELIXIRS_AVAILABLE;
use crate::model::inventory::PaperdollSlot;
use crate::model::stat_finalize::finalize;
use crate::model::stats::Stat;
use crate::network::masks::build_mask;
use crate::network::server_packets::opcodes;

pub(crate) const OPCODE_USER_INFO: u8 = 0x32;

use crate::model::skill::abnormal::STEALTH_CLIENT_ID;

/// Port of `serverpackets/ExUserInfoAbnormalVisualEffect`. Carries the
/// transformation id (so the GM sees their own transformed model — UserInfo has
/// no transform field) and the abnormal-effect list, of which STEALTH
/// (GM invisibility) is the only one we model (Java appends STEALTH whenever
/// `isInvisible()`). Sent to the player's own client.
pub fn ex_user_info_abnormal_visual_effect(
    object_id: i32,
    invisible: bool,
    transform_display_id: i32,
    visuals: &[i16],
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_USER_INFO_ABNORMAL_VISUAL_EFFECT);
    w.write_i32(object_id);
    w.write_i32(transform_display_id); // transformation id
    // The buff-driven visuals, plus STEALTH when invisible — appended even when the
    // set already holds it, so a hidden player with the stealth visual lists it twice.
    let extra = usize::from(invisible);
    w.write_i32((visuals.len() + extra) as i32);
    for &id in visuals {
        w.write_i16(id);
    }
    if extra == 1 {
        w.write_i16(STEALTH_CLIENT_ID);
    }
    w.into_bytes()
}

/// Port of `serverpackets/ExUserInfoCubic` — the owner's own view of their
/// agathion and cubics (`UserInfo` carries neither). The agathion id is
/// followed by an empty sub-agathion list; with no agathion both are 0.
pub fn ex_user_info_cubic(object_id: i32, agathion_id: i32, cubics: &[i32]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_USER_INFO_CUBIC);
    w.write_i32(object_id);
    if agathion_id > 0 {
        w.write_i32(agathion_id);
        w.write_i32(0); // sub-agathion count
    } else {
        w.write_i32(0);
        w.write_i32(0);
    }
    w.write_i32(cubics.len() as i32);
    for &id in cubics {
        w.write_i32(id);
    }
    w.into_bytes()
}

/// `CommonSkill.CRYSTALLIZE`.
const CRYSTALLIZE_SKILL_ID: i32 = 248;
/// `CommonSkill.CREATE_DWARVEN`, the skill behind `hasDwarvenCraft()`.
const CREATE_DWARVEN_SKILL_ID: i32 = 172;

/// `Player.isHairAccessoryEnabled()`: the `HAIR_ACCESSORY_ENABLED`
/// variable, shown when absent.
pub(crate) fn hair_accessory_enabled(v: &crate::model::PlayerView) -> bool {
    v.variables.is_none_or(|vars| {
        vars.get_bool(
            crate::model::components::player::HAIR_ACCESSORY_ENABLED,
            true,
        )
    })
}

pub fn user_info(
    v: &crate::model::PlayerView,
    data: &GameData,
    cfg: &crate::config::CharacterConfig,
    relation: i32,
) -> Vec<u8> {
    let crate::model::PlayerView {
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
    let name_units = v.shown_name().encode_utf16().count() as i32;
    let title = if v.invisible_gm {
        "[Invisible]"
    } else {
        p.title.as_str()
    };
    let title_units = title.encode_utf16().count() as i32;

    // Java `calcBlockSize`: 5 header bytes + every block's length, where
    // BASIC_INFO and CLAN additionally carry the name/title UTF-16 bytes.
    let init_size: i32 = 5 + UserInfoType::VALUES
        .iter()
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
    w.write_i16(30); // mask-bit count
    w.write_bytes(&build_mask::<4>(
        UserInfoType::VALUES.iter().map(|t| t.mask()),
    ));

    // RELATION — party/clan bitmask (Java `calculateRelation`); the caller
    // computes it via `game_loop::character::player_info::calculate_relation`. Siege (0x80) is
    // unported and stays clear.
    w.write_i32(relation);

    // BASIC_INFO (+ name*2)
    w.write_i16((UserInfoType::BasicInfo.block_length() + name_units * 2) as i16);
    w.write_sized_string(v.shown_name());
    w.write_u8(p.is_gm(data) as u8); // isGM — enables the client's `//command` bar
    w.write_u8(p.race as u8);
    w.write_u8(p.is_female as u8);
    w.write_i32(crate::model::class_names::root(p.base_class_id));
    w.write_i32(p.class_id);
    w.write_i32(p.level);
    w.write_i32(p.class_id);

    // BASE_STATS
    w.write_i16(UserInfoType::BaseStats.block_length() as i16);
    w.write_i16(base.str_ as i16);
    w.write_i16(base.dex as i16);
    w.write_i16(base.con as i16);
    w.write_i16(base.int_ as i16);
    w.write_i16(base.wit as i16);
    w.write_i16(base.men as i16);
    w.write_i16(0); // LUC
    w.write_i16(0); // CHA

    // MAX_HPCPMP
    w.write_i16(UserInfoType::MaxHpCpMp.block_length() as i16);
    w.write_i32(vitals.max_hp);
    w.write_i32(vitals.max_mp);
    w.write_i32(pvitals.max_cp);

    // CURRENT_HPMPCP_EXP_SP
    w.write_i16(UserInfoType::CurrentHpMpCpExpSp.block_length() as i16);
    w.write_i32(vitals.cur_hp.round() as i32);
    w.write_i32(vitals.cur_mp.round() as i32);
    w.write_i32(pvitals.cur_cp.round() as i32);
    w.write_i64(p.sp);
    w.write_i64(p.exp);
    w.write_f64(p.exp_percent(data));
    w.write_u8(0);

    // ENCHANTLEVEL — weapon enchant (R-hand) then Java's `getArmorMinEnchant()`:
    // the best enchant *floor* across the worn armor sets. The name reads
    // backwards — it is a max over each set's minimum piece — and it is what
    // draws the +6 set glow.
    w.write_i16(UserInfoType::EnchantLevel.block_length() as i16);
    w.write_u8(inventory.paperdoll_enchant_level(PaperdollSlot::RHand) as u8);
    w.write_u8(
        crate::game_loop::items::armor_sets::max_set_enchant_for(&data.armor_sets, inventory)
            .clamp(0, u8::MAX as i32) as u8,
    );
    w.write_u8(0);
    w.write_u8(0);
    w.write_u8(0);

    // APPAREANCE (sic)
    w.write_i16(UserInfoType::Appearance.block_length() as i16);
    // The beauty shop's look first (`getVisualHair` and so on).
    w.write_i32(v.visual_hair());
    w.write_i32(v.visual_hair_color());
    w.write_i32(v.visual_face());
    w.write_u8(hair_accessory_enabled(v) as u8);
    // The Warg and Blood Rose lines count hair colours from the other end, as
    // in `CharSelectionInfo`.
    w.write_i32(if (247..=254).contains(&p.base_class_id) {
        v.visual_hair_color() - 1
    } else {
        v.visual_hair_color() + 1
    });

    // STATUS
    w.write_i16(UserInfoType::Status.block_length() as i16);
    w.write_u8(p.mount_type); // mount type (0 none, 1 strider, 2 wyvern, 3 wolf)
    w.write_u8(p.store_type); // private store type
    // Java: `hasDwarvenCraft() || getSkillLevel(248) > 0`.
    let knows = |id| skills.0.get(&id).is_some_and(|&lvl| lvl > 0);
    w.write_u8((knows(CREATE_DWARVEN_SKILL_ID) || knows(CRYSTALLIZE_SKILL_ID)) as u8);
    w.write_u8(0);

    // STATS — the finalized combat stats.
    //
    // The leading short is Java's `getActiveWeaponItem() != null ? 40 : 20`:
    // the character's physical attack range, which the client uses to decide
    // how close to walk before swinging. `Player.getActiveWeaponItem()` never
    // returns null: with nothing in the right hand it returns the class's fist
    // item (`_fistsWeaponItem`, set at load), so a player always reports 40.
    w.write_i16(UserInfoType::Stats.block_length() as i16);
    w.write_i16(40);
    w.write_i64(combat.p_atk as i64);
    w.write_i32(combat.p_atk_spd);
    w.write_i32(combat.p_def as i32);
    w.write_i32(combat.evasion);
    w.write_i32(combat.accuracy);
    w.write_i32(combat.crit_hit as i32);
    w.write_i64(combat.m_atk as i64);
    w.write_i32(combat.m_atk_spd);
    w.write_i32(combat.p_atk_spd); // atk speed - 1 (client quirk)
    w.write_i32(combat.magic_evasion);
    w.write_i32(combat.m_def as i32);
    w.write_i32(combat.magic_accuracy);
    w.write_i32(combat.m_crit_hit as i32);
    // `getWeaponBonusPAtk()`/`getWeaponBonusMAtk()`: their stat keys arrive
    // with E5, so nothing raises them yet.
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(combat.p_skill_crit_rate as i32); // getPSkillCriticalRate

    // ELEMENTALS — Essence writes six zeros.
    w.write_i16(UserInfoType::Elementals.block_length() as i16);
    for _ in 0..6 {
        w.write_i16(0);
    }

    // POSITION
    w.write_i16(UserInfoType::Position.block_length() as i16);
    w.write_i32(pos.x);
    w.write_i32(pos.y);
    w.write_i32(pos.z);
    w.write_i32(v.vehicle.map_or(0, |iv| iv.boat_object_id));

    // SPEED — sent divided by the move multiplier (Java `_runSpd = round(
    // getRunSpeed() / _moveMultiplier)`); the client multiplies it back.
    w.write_i16(UserInfoType::Speed.block_length() as i16);
    let client_speeds = speeds.client_speed_fields();
    for spd in client_speeds {
        w.write_i16(spd);
    }
    w.write_i16(0); // _flRunSpd (never set in Java)
    w.write_i16(0); // _flWalkSpd (never set in Java)
    // `_flyRunSpd/_flyWalkSpd = isFlying() ? run/walk : 0` — a wyvern rider's
    // client uses these for the flight animation; zeros froze it mid-air.
    let (fly_run, fly_walk) = if p.is_flying() {
        (client_speeds[0], client_speeds[1])
    } else {
        (0, 0)
    };
    w.write_i16(fly_run);
    w.write_i16(fly_walk);

    // MULTIPLIER
    w.write_i16(UserInfoType::Multiplier.block_length() as i16);
    w.write_f64(speeds.client_move_multiplier()); // Java getMovementSpeedMultiplier (leg-anim rate)
    w.write_f64(combat.client_atk_speed_multiplier()); // Java getAttackSpeedMultiplier (swing-anim rate)

    // COL_RADIUS_HEIGHT
    w.write_i16(UserInfoType::ColRadiusHeight.block_length() as i16);
    w.write_f64(collision.radius);
    w.write_f64(collision.height);

    // ATK_ELEMENTAL — Essence writes zeros.
    w.write_i16(UserInfoType::AtkElemental.block_length() as i16);
    w.write_u8(0);
    w.write_i16(0);

    // CLAN (+ title*2). The large crest is mirrored onto the player at
    // enter-world (and on every crest change), because this builder has no
    // access to `World.clans` — the same reason `clan_crest_id` lives there.
    w.write_i16((UserInfoType::Clan.block_length() + title_units * 2) as i16);
    w.write_sized_string(title);
    w.write_i16(p.pledge_type as i16); // Java getPledgeType (0 = main clan)
    w.write_i32(p.visible_clan_id());
    w.write_i32(p.visible_clan_crest_large_id());
    w.write_i32(p.visible_clan_crest_id()); // Java getClanCrestId
    w.write_i32(p.clan_privs);
    w.write_u8(p.clan_leader as u8);
    w.write_i32(p.visible_ally_id());
    w.write_i32(p.visible_ally_crest_id());
    w.write_u8(v.in_matching_room as u8); // isInMatchingRoom (G30)

    // SOCIAL
    w.write_i16(UserInfoType::Social.block_length() as i16);
    w.write_u8(v.pvp_flag); // pvp flag
    w.write_i32(p.reputation);
    w.write_u8(p.is_noble as u8); // noble (Java isNoble) — the nobless sparkle
    // hero (isHero || (isGM && GMHeroAura)): 2 lights the glow.
    w.write_u8(if p.hero_aura { 2 } else { 0 });
    w.write_u8(p.pledge_class); // clan rank → on-head crown (calculatePledgeClass)
    w.write_i32(p.pk_kills);
    w.write_i32(p.pvp_kills);
    w.write_i16(p.rec_left as i16); // recom left
    w.write_i16(p.rec_have as i16); // recom have
    w.write_i32(v.afk_animation);
    w.write_i32(0);
    w.write_i32(0);

    // VITA_FAME
    w.write_i16(UserInfoType::VitaFame.block_length() as i16);
    w.write_i32(p.vitality_points);
    w.write_u8(0); // vita bonus
    w.write_i32(0); // fame: Essence writes 0
    w.write_i32(0); // raid points: Essence writes 0
    w.write_u8(0);
    w.write_i16(0); // henna seal engraving gauge
    w.write_u8(0);

    // SLOTS. Byte 3 is the team aura (`//setteam`).
    let open = crate::model::inventory::OpenSlots::of_player(p.entered_world, v.mods);
    w.write_i16(UserInfoType::Slots.block_length() as i16);
    w.write_u8(open.talisman as u8);
    w.write_u8(open.brooch_jewel as u8);
    w.write_u8(p.team);
    w.write_i32(0);
    // Charm slots: the first agathion slot is the "main" one, so the client
    // gets a flag for it and a count of the rest.
    w.write_u8(u8::from(open.agathion > 0));
    w.write_u8(open.agathion.saturating_sub(1) as u8);
    w.write_u8(crate::model::inventory::OpenSlots::artifact_slots(p.entered_world) as u8);
    w.write_i32(0);

    // MOVEMENTS
    w.write_i16(UserInfoType::Movements.block_length() as i16);
    // Java: `insideZone(WATER) ? 1 : isFlyingMounted() ? 2 : 0`.
    //
    // The `2` arm stays unreachable on purpose: `isFlyingMounted()` is
    // *transform*-based (Gracia sky mounts), and a wyvern rider is
    // `isFlying()` but **not** `isFlyingMounted()`, so Java writes 0 for them
    // here too — their flight renders from the mount npc id and the fly speeds.
    w.write_u8(u8::from(v.in_water));
    w.write_u8(speeds.running as u8);

    // COLOR
    w.write_i16(UserInfoType::Color.block_length() as i16);
    w.write_i32(v.p.name_color); // name color (from access level)
    w.write_i32(v.p.title_color); // title color (from access level)

    // INVENTORY_LIMIT
    w.write_i16(UserInfoType::InventoryLimit.block_length() as i16);
    w.write_i16(0);
    w.write_i32(finalize(
        v.mods,
        Stat::InventoryNormal,
        cfg.inventory_limit_for(p.race, p.is_gm(data)) as f64,
    ) as i32);
    // Java: `isCursedWeaponEquipped() ? getLevel(cursedWeaponEquippedId) : 0` —
    // the wielder's stage, which is what colours the name in the client.
    w.write_u8(v.cursed_weapon_level);
    w.write_i32(0);
    w.write_i32(0);

    // TRUE_HERO — Java `isTrueHero() ? 100 : 0`, a hero flag of its own
    // (`//settruehero`), independent of the SOCIAL glow byte above.
    w.write_i16(UserInfoType::TrueHero.block_length() as i16);
    w.write_i32(0);
    w.write_i16(0);
    w.write_u8(if p.true_hero { 100 } else { 0 });

    // ATT_SPIRITS — fire, water, wind, earth attack then defence: each
    // element's stat over its spirit's own value (0 without one).
    w.write_i16(UserInfoType::AttSpirits.block_length() as i16);
    for attack in [true, false] {
        for element in 1..=4 {
            let spirit = v.spirits.and_then(|s| s.get(element));
            let (stat, base) = if attack {
                (
                    Stat::spirit_attack(element),
                    spirit.map_or(0, |s| data.elemental_spirits.attack(s)),
                )
            } else {
                (
                    Stat::spirit_defense(element),
                    spirit.map_or(0, |s| data.elemental_spirits.defense(s)),
                )
            };
            let value = stat.map_or(0.0, |stat| finalize(v.mods, stat, f64::from(base)));
            w.write_i32(value as i32);
        }
    }

    // RANKING — 1 for the global #1, 2 for a race #1.
    w.write_i16(UserInfoType::Ranking.block_length() as i16);
    w.write_i32(v.rank_crown);

    // STAT_POINTS — the usable points (one per level past 75, plus the
    // elixirs), then the points spent per stat, twice.
    let var = |key| v.variables.map_or(0, |vars| vars.get_int(key, 0));
    let spent = v
        .variables
        .map(crate::model::stat_finalize::stat_points)
        .unwrap_or_default();
    let elixirs = var(ELIXIRS_AVAILABLE);
    w.write_i16(UserInfoType::StatPoints.block_length() as i16);
    w.write_i16(if p.level < 76 {
        0
    } else {
        p.level - 75 + elixirs
    } as i16);
    for _ in 0..2 {
        for points in spent {
            w.write_i16(points as i16);
        }
    }

    // STAT_ABILITIES — each stat less the class template's base and the spent
    // points, then two zeros.
    let template = data.player_templates.get(p.class_id);
    let template_base = template.map_or([0; 6], |t| {
        [
            t.base_str, t.base_dex, t.base_con, t.base_int, t.base_wit, t.base_men,
        ]
    });
    let current = [base.str_, base.dex, base.con, base.int_, base.wit, base.men];
    w.write_i16(UserInfoType::StatAbilities.block_length() as i16);
    for i in 0..6 {
        w.write_i16((current[i] - template_base[i] - spent[i]) as i16);
    }
    w.write_i16(0);
    w.write_i16(0);

    // ELIXIR_USED — no length prefix.
    w.write_i16(elixirs as i16);
    w.write_i16(0);

    // VANGUARD_MOUNT — no length prefix: the class tier + 1.
    w.write_u8((crate::model::class_names::level(p.class_id) + 1) as u8);

    // UNK_414 is in the mask and the size, but Java writes nothing for it.

    w.into_bytes()
}

/// A `UserInfo` carrying only some blocks, cut from a full one — Java's
/// `new UserInfo(player, false)` plus `addComponentType(types)`. The header
/// (object id, the size, the mask-bit count) and the mask follow the blocks kept;
/// each block's bytes are the full packet's, so a partial can never disagree
/// with it.
pub fn user_info_partial(full: &[u8], keep: &[UserInfoType]) -> Vec<u8> {
    let mut at = 15;
    let mut blocks: Vec<(UserInfoType, &[u8])> = Vec::new();
    for t in UserInfoType::VALUES.iter().copied() {
        // `Relation`, `ElixirUsed` and `VanguardMount` carry no length prefix.
        let len = match t {
            UserInfoType::Relation | UserInfoType::ElixirUsed => 4,
            UserInfoType::VanguardMount => 1,
            UserInfoType::Unk414 => 0,
            _ => u16::from_le_bytes([full[at], full[at + 1]]) as usize,
        };
        blocks.push((t, &full[at..at + len]));
        at += len;
    }
    let kept: Vec<&(UserInfoType, &[u8])> =
        blocks.iter().filter(|(t, _)| keep.contains(t)).collect();
    let size = 5 + kept.iter().map(|(_, b)| b.len()).sum::<usize>();
    let mut w = PacketWriter::with_capacity(size + 10);
    w.write_u8(OPCODE_USER_INFO);
    w.write_bytes(&full[1..5]); // object id
    w.write_i32(size as i32);
    w.write_i16(30);
    w.write_bytes(&build_mask::<4>(kept.iter().map(|(t, _)| t.mask())));
    for (_, b) in kept {
        w.write_bytes(b);
    }
    w.into_bytes()
}

/// `ExUserViewInfoParameter` (0xFE:0x2B0): `count`, then each value with its
/// running index as a short.
pub fn ex_user_view_info_parameter(count: i32, values: &[i32]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(0xFE);
    w.write_i16(0x2B0);
    w.write_i32(count);
    for (index, &value) in values.iter().enumerate() {
        w.write_i16(index as i16);
        w.write_i32(value);
    }
    w.into_bytes()
}

/// `ExUserInfoAddPDefend` (0xFE:0x34D) / `ExUserInfoAddMDefend` (0xFE:0x34E):
/// the object, the enum's length, a 0xFF flag short, then one int per
/// defence type.
pub fn ex_user_info_add_defend(magical: bool, object_id: i32, types: &[i32]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(0xFE);
    w.write_i16(if magical { 0x34E } else { 0x34D });
    w.write_i32(object_id);
    w.write_i16(types.len() as i16);
    w.write_i16(0xFF);
    for &v in types {
        w.write_i32(v);
    }
    w.into_bytes()
}
