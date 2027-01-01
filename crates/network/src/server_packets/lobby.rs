use super::opcodes;
use commons::network::{
    Field::{I32, U8},
    Opcode,
};
use commons::number::ToNumber;

use data::model::inventory::PaperdollSlot;

/// `result`: 1 protocol ok, 0 wrong protocol. No cipher key is sent: the
/// connection is under TLS.
#[must_use]
pub fn key_packet(
    result: u8,
    server_id: i32,
    is_classic: bool,
    features: &[(&str, bool)],
) -> Vec<u8> {
    let mut w = opcodes::VERSION_CHECK.writer();
    w.write_u8(result);
    w.write_i32(server_id);
    w.write_u8(u8::from(is_classic));
    // Not in the original packet, whose readers stop here.
    w.write_i32(features.len().to_i32());
    for (name, on) in features {
        w.write_string(name);
        w.write_u8(u8::from(*on));
    }
    w.into_bytes()
}

#[must_use]
pub fn login_fail(success: i32, reason: i32) -> Vec<u8> {
    opcodes::LOGIN_FAIL.ints(&[success, reason])
}

#[must_use]
pub fn login_success() -> Vec<u8> {
    login_fail(-1, 0)
}

/// This packet's own 33 slots: the five agathions are left out, and five other
/// ints are written where they would go.
const CHAR_SELECT_PAPERDOLL_ORDER: [PaperdollSlot; 33] = [
    PaperdollSlot::Under,
    PaperdollSlot::REar,
    PaperdollSlot::LEar,
    PaperdollSlot::Neck,
    PaperdollSlot::RFinger,
    PaperdollSlot::LFinger,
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
    PaperdollSlot::RBracelet,
    PaperdollSlot::LBracelet,
    PaperdollSlot::Deco1,
    PaperdollSlot::Deco2,
    PaperdollSlot::Deco3,
    PaperdollSlot::Deco4,
    PaperdollSlot::Deco5,
    PaperdollSlot::Deco6,
    PaperdollSlot::Belt,
    PaperdollSlot::Brooch,
    PaperdollSlot::BroochJewel1,
    PaperdollSlot::BroochJewel2,
    PaperdollSlot::BroochJewel3,
    PaperdollSlot::BroochJewel4,
    PaperdollSlot::BroochJewel5,
    PaperdollSlot::BroochJewel6,
];

const CHAR_SELECT_PAPERDOLL_VISUAL_ORDER: [PaperdollSlot; 9] = [
    PaperdollSlot::RHand,
    PaperdollSlot::LHand,
    PaperdollSlot::Gloves,
    PaperdollSlot::Chest,
    PaperdollSlot::Legs,
    PaperdollSlot::Feet,
    PaperdollSlot::RHand,
    PaperdollSlot::Hair,
    PaperdollSlot::Hair2,
];

const CHAR_SELECT_ENCHANT_ORDER: [PaperdollSlot; 5] = [
    PaperdollSlot::Chest,
    PaperdollSlot::Legs,
    PaperdollSlot::Head,
    PaperdollSlot::Gloves,
    PaperdollSlot::Feet,
];

/// The character with the highest `last_access` is highlighted; the first of
/// equal values wins, and -1 (none) if all are 0.
fn lobby_active_id(chars: &[data::model::char_data::CharData]) -> i32 {
    let mut last_access = 0;
    let mut active_id = -1;
    for (i, c) in chars.iter().enumerate() {
        if last_access < c.last_access {
            last_access = c.last_access;
            active_id = i.to_i32();
        }
    }
    active_id
}

pub struct CharSelectCtx<'a> {
    pub max_characters: i32,
    pub exp: &'a data::ExperienceData,
    pub olympiad: &'a data::model::olympiad::OlympiadState,
    pub rate_vitality_exp_multiplier: f64,
    pub balthus_knights: bool,
}

fn variable_bool(c: &data::model::char_data::CharData, key: &str, default: bool) -> bool {
    c.variables
        .iter()
        .find(|(k, _)| k == key)
        .map_or(default, |(_, v)| v.eq_ignore_ascii_case("true"))
}

fn variable_int(c: &data::model::char_data::CharData, key: &str, default: i32) -> i32 {
    c.variables
        .iter()
        .find(|(k, _)| k == key)
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(default)
}

#[must_use]
pub fn char_selection_info(
    login_name: &str,
    session_id: i32,
    chars: &[data::model::char_data::CharData],
    active_id: i32,
    ctx: &CharSelectCtx<'_>,
) -> Vec<u8> {
    let now = commons::util::now_millis();
    let mut w = opcodes::CHARACTER_SELECTION_INFO.writer();
    let size = chars.len().to_i32();
    w.write_i32(size);
    w.write_i32(ctx.max_characters);
    w.write_u8(u8::from(size == ctx.max_characters));
    w.write_u8(1); // 1 = can play free until level 85
    w.write_i32(2); // client region flag
    w.write_u8(0);
    w.write_u8(u8::from(ctx.balthus_knights));

    let active_id = if active_id == -1 {
        lobby_active_id(chars)
    } else {
        active_id
    };

    for (i, c) in chars.iter().enumerate() {
        use data::model::components::player::{
            VISUAL_FACE_ID, VISUAL_HAIR_COLOR_ID, VISUAL_HAIR_ID,
        };

        // A character on a subclass shows that class's exp, SP, level and
        // vitality.
        let active = (c.class_id != c.base_class_id)
            .then(|| c.subclasses.iter().find(|s| s.class_id == c.class_id))
            .flatten();
        let (exp, sp, level, vitality_points) = active
            .map_or((c.exp, c.sp, c.level, c.vitality_points), |s| {
                (s.exp, s.sp, s.level, s.vitality_points)
            });
        // A base class of 0 (old characters) shows the active class.
        let base_class_id = if c.base_class_id == 0 && c.class_id > 0 {
            c.class_id
        } else {
            c.base_class_id
        };
        w.write_string(&c.name);
        w.write_i32(c.object_id);
        w.write_string(login_name);
        w.write_i32(session_id);
        w.write_i32(0);
        w.write_i32(0);
        w.write_i32(c.sex);
        w.write_i32(c.race);
        w.write_i32(base_class_id);
        w.write_i32(1);
        w.write_i32(c.x);
        w.write_i32(c.y);
        w.write_i32(c.z);
        w.write_f64(c.cur_hp);
        w.write_f64(c.cur_mp);
        w.write_i64(sp);
        w.write_i64(exp);
        w.write_f64(exp_percent(ctx.exp, exp, level));
        w.write_i32(level);
        w.write_i32(c.reputation);
        w.write_i32(c.pk_kills);
        w.write_i32(c.pvp_kills);
        for _ in 0..9 {
            w.write_i32(0);
        }
        let inv = data::model::inventory::Inventory::from_rows(&c.items);
        for slot in CHAR_SELECT_PAPERDOLL_ORDER {
            let item_id = match inv.paperdoll_visual_id(slot) {
                0 => inv.paperdoll_item_id(slot),
                visual_id => visual_id,
            };
            w.write_i32(item_id);
        }
        for _ in 0..5 {
            w.write_i32(0);
        }
        for slot in CHAR_SELECT_PAPERDOLL_VISUAL_ORDER {
            let visual_id = inv.paperdoll_visual_id(slot);
            w.write_i32(visual_id);
        }
        for slot in CHAR_SELECT_ENCHANT_ORDER {
            let enchant = inv.paperdoll_enchant_level(slot);
            w.write_short(enchant);
        }
        w.write_i32(variable_int(c, VISUAL_HAIR_ID, c.hair_style));
        w.write_i32(variable_int(c, VISUAL_HAIR_COLOR_ID, c.hair_color));
        w.write_i32(variable_int(c, VISUAL_FACE_ID, c.face));
        w.write_f64(f64::from(c.max_hp));
        w.write_f64(f64::from(c.max_mp));
        w.write_i32(if c.access_level < 0 {
            -1
        } else if c.delete_time > 0 {
            ((c.delete_time - now) / 1000).to_i32()
        } else {
            0
        });
        w.write_i32(c.class_id);
        w.write_i32(i32::from(i.to_i32() == active_id));
        w.write_byte(inv.paperdoll_enchant_level(PaperdollSlot::RHand).min(127));
        let weapon = inv.paperdoll_item(PaperdollSlot::RHand);
        w.write_i32(weapon.map_or(0, |i| i.augment_option1));
        w.write_i32(weapon.map_or(0, |i| i.augment_option2));
        w.write_i32(0);
        w.write_i32(0);
        w.write_i32(0);
        w.write_i32(0);
        w.write_i32(0);
        w.write_f64(0.0);
        w.write_f64(0.0);
        w.write_i32(vitality_points);
        // The multiplier is truncated before the `* 100`, so 2.5 shows as 200.
        w.write_i32(
            ctx.rate_vitality_exp_multiplier
                .to_i32()
                .saturating_mul(100),
        );
        w.write_i32(variable_int(
            c,
            data::model::components::player::VITALITY_ITEMS_USED,
            0,
        ));
        w.write_i32(i32::from(c.access_level != -100));
        w.write_u8(u8::from(c.noble));
        w.write_u8(u8::from(ctx.olympiad.is_hero(c.object_id)));
        w.write_u8(u8::from(variable_bool(
            c,
            data::model::components::player::HAIR_ACCESSORY_ENABLED,
            true,
        )));
    }
    w.into_bytes()
}

fn exp_percent(exp: &data::ExperienceData, current_exp: i64, level: i32) -> f64 {
    let base = exp.exp_for_level(level);
    let next = exp.exp_for_level(level + 1);
    let denom = next - base;
    if denom <= 0 {
        0.0
    } else {
        f64::from((current_exp - base).to_f32() / denom.to_f32())
    }
}

/// `open_classes`: the classes the client shows on the class path.
#[must_use]
pub fn new_character_success(
    templates: &[(
        i32,
        data::enums::Race,
        &data::player_template::PlayerTemplate,
    )],
    open_classes: &[i32],
) -> Vec<u8> {
    let mut w = opcodes::NEW_CHARACTER_SUCCESS.writer();
    w.write_i32(templates.len().to_i32());
    for (class_id, race, t) in templates {
        w.write_i32(race.ordinal());
        w.write_i32(*class_id);
        w.write_i32(99);
        w.write_i32(t.base_str);
        w.write_i32(1);
        w.write_i32(99);
        w.write_i32(t.base_dex);
        w.write_i32(1);
        w.write_i32(99);
        w.write_i32(t.base_con);
        w.write_i32(1);
        w.write_i32(99);
        w.write_i32(t.base_int);
        w.write_i32(1);
        w.write_i32(99);
        w.write_i32(t.base_wit);
        w.write_i32(1);
        w.write_i32(99);
        w.write_i32(t.base_men);
        w.write_i32(1);
    }
    // Not in the original packet, whose readers stop at the templates.
    w.write_i32(open_classes.len().to_i32());
    for class_id in open_classes {
        w.write_i32(*class_id);
    }
    w.into_bytes()
}

#[must_use]
pub fn char_create_ok() -> Vec<u8> {
    opcodes::CHAR_CREATE_SUCCESS.ints(&[1])
}

#[must_use]
pub fn char_create_fail(reason: i32) -> Vec<u8> {
    opcodes::CHAR_CREATE_FAIL.ints(&[reason])
}

#[must_use]
pub fn char_delete_success() -> Vec<u8> {
    opcodes::CHAR_DELETE_SUCCESS.packet(&[])
}

#[must_use]
pub fn char_delete_fail(reason: i32) -> Vec<u8> {
    opcodes::CHAR_DELETE_FAIL.ints(&[reason])
}

/// `allowed`: -1 when the name may be used, 1..5 is the reason it may not.
#[must_use]
pub fn ex_is_char_name_creatable(allowed: i32) -> Vec<u8> {
    opcodes::EX_IS_CHAR_NAME_CREATABLE.ints(&[allowed])
}

/// `window_type`: 0 new PIN, 1 prompt, 2 ok.
#[must_use]
pub fn ex_2nd_password_check(window_type: i32) -> Vec<u8> {
    opcodes::EX_2ND_PASSWORD_CHECK.ints(&[window_type, 0])
}

/// `mode`: 0 ok, 1 wrong, 2 banned.
#[must_use]
pub fn ex_2nd_password_verify(mode: i32, wrong_tentatives: i32) -> Vec<u8> {
    opcodes::EX_2ND_PASSWORD_VERIFY.ints(&[mode, wrong_tentatives])
}

#[must_use]
pub fn ex_2nd_password_ack(status: u8, wrong_pattern: bool) -> Vec<u8> {
    opcodes::EX_2ND_PASSWORD_ACK.packet(&[U8(status), I32(i32::from(wrong_pattern)), I32(0)])
}

/// `game_time` is in game-minutes of the in-game day.
#[must_use]
pub fn char_selected(v: &data::model::PlayerView, session_id: i32, game_time: i32) -> Vec<u8> {
    let data::model::PlayerView { p, pos, vitals, .. } = v;
    let mut w = opcodes::CHAR_SELECTED.writer();
    w.write_string(&p.name);
    w.write_i32(p.object_id);
    w.write_string(&p.title);
    w.write_i32(session_id);
    w.write_i32(p.clan_id);
    w.write_i32(0);
    w.write_i32(i32::from(p.is_female));
    w.write_i32(p.race);
    w.write_i32(p.class_id);
    w.write_i32(1);
    w.write_i32(pos.x);
    w.write_i32(pos.y);
    w.write_i32(pos.z);
    w.write_f64(vitals.cur_hp);
    w.write_f64(vitals.cur_mp);
    w.write_i64(p.sp);
    w.write_i64(p.exp);
    w.write_i32(p.level);
    w.write_i32(p.reputation);
    w.write_i32(p.pk_kills);
    w.write_i32(game_time % (24 * 60));
    w.write_i32(0);
    w.write_i32(p.class_id);
    w.write_bytes(&[0u8; 16]);
    for _ in 0..9 {
        w.write_i32(0);
    }
    w.write_bytes(&[0u8; 28]);
    w.write_i32(0);
    w.into_bytes()
}

/// `true` sends the client back to character selection; a `CharSelectionInfo`
/// must follow.
#[must_use]
pub fn restart_response(result: bool) -> Vec<u8> {
    opcodes::RESTART_RESPONSE.ints(&[i32::from(result)])
}

#[must_use]
pub fn leave_world() -> Vec<u8> {
    opcodes::LOG_OUT_OK.packet(&[])
}

#[must_use]
pub fn server_close() -> Vec<u8> {
    opcodes::SEVER_CLOSE.packet(&[])
}

/// `game_time` is in game-minutes.
#[must_use]
pub fn net_ping(game_time: i32) -> Vec<u8> {
    opcodes::NET_PING.ints(&[game_time])
}

#[cfg(test)]
mod tests {
    use super::lobby_active_id;
    use data::model::attributes::ItemAttributes;
    use data::model::char_data::CharData;
    use data::model::inventory::ItemAppearance;

    fn chr(last_access: i64, delete_time: i64) -> CharData {
        CharData {
            last_access,
            delete_time,
            ..Default::default()
        }
    }

    #[test]
    fn active_id_is_the_first_most_recently_accessed() {
        let now = commons::util::now_millis();
        for (case, chars, active) in [
            // A character marked for deletion is still eligible.
            (
                "the first of equals",
                vec![chr(100, 0), chr(300, now), chr(300, 0)],
                1,
            ),
            ("nobody has logged in", vec![chr(0, 0), chr(0, 0)], -1),
            ("no characters", vec![], -1),
        ] {
            assert_eq!(lobby_active_id(&chars), active, "{case}");
        }
    }

    #[test]
    fn salvation_layout() {
        use commons::network::PacketReader;

        let banned_hero = CharData {
            object_id: 7,
            name: "Hero".into(),
            access_level: -1,
            delete_time: commons::util::now_millis() + 60_000,
            last_access: 5,
            variables: vec![("VITALITY_ITEMS_USED".into(), "3".into())],
            ..Default::default()
        };
        let mut olympiad = data::model::olympiad::OlympiadState::default();
        olympiad.heroes.push((7, 88));
        olympiad.claimed_heroes.insert(7);
        let exp = data::ExperienceData::from_table(vec![0, 0, 100], 2);
        let ctx = super::CharSelectCtx {
            max_characters: 7,
            exp: &exp,
            olympiad: &olympiad,
            rate_vitality_exp_multiplier: 2.5,
            balthus_knights: true,
        };
        let pkt = super::char_selection_info("acct", 9, &[banned_hero], -1, &ctx);

        let mut r = PacketReader::new(&pkt[1..]);
        assert_eq!(r.read_i32(), Some(1));
        assert_eq!(r.read_i32(), Some(7));
        assert_eq!(r.read_u8(), Some(0));
        assert_eq!(r.read_u8(), Some(1));
        assert_eq!(r.read_i32(), Some(2));
        assert_eq!(r.read_u8(), Some(0), "gift message");
        assert_eq!(r.read_u8(), Some(1), "Balthus Knights");

        assert_eq!(r.read_string().as_deref(), Some("Hero"));
        r.read_i32();
        assert_eq!(r.read_string().as_deref(), Some("acct"));
        r.read_bytes(4 * 10 + 8 * 2 + 8 * 3 + 4 * 4 + 4 * 9);
        let paperdoll = super::CHAR_SELECT_PAPERDOLL_ORDER.len();
        r.read_bytes(4 * paperdoll);
        assert_eq!(
            r.read_i32_array::<5>(),
            Some([0; 5]),
            "the five Salvation ints"
        );
        r.read_bytes(4 * 9 + 2 * 5 + 4 * 3 + 8 * 2);
        assert_eq!(
            r.read_i32(),
            Some(-1),
            "a banned character has no delete timer"
        );
        r.read_bytes(4 * 2 + 1 + 4 * 3 + 4 * 4 + 8 * 2 + 4);
        assert_eq!(
            r.read_i32(),
            Some(200),
            "the cast binds before the multiply"
        );
        assert_eq!(r.read_i32(), Some(3), "vitality items used");
        r.read_i32();
        r.read_u8();
        assert_eq!(r.read_u8(), Some(1), "hero glow is a bool");
        assert_eq!(r.read_u8(), Some(1), "hair accessory defaults to shown");
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn subclass_beauty_look_and_augmentation() {
        use commons::network::PacketReader;

        let sword = data::model::char_data::ItemRow {
            object_id: 900,
            item_id: 2369,
            count: 1,
            enchant_level: 0,
            loc: "PAPERDOLL".into(),
            loc_data: data::model::inventory::PaperdollSlot::RHand as i32,
            custom_type1: 0,
            custom_type2: 0,
            mana_left: -1,
            time: -1,
            augment_mineral: 8723,
            augment_option1: 11,
            augment_option2: 22,
            ensoul_options: [0; 2],
            ensoul_special_option: 0,
            appearance: ItemAppearance::default(),
            attributes: ItemAttributes::default(),
        };
        let c = CharData {
            object_id: 7,
            name: "Sub".into(),
            class_id: 12,
            base_class_id: 10,
            level: 40,
            exp: 9_000,
            sp: 1,
            vitality_points: 5,
            hair_style: 1,
            hair_color: 1,
            face: 1,
            subclasses: vec![data::model::SubClass {
                class_id: 12,
                class_index: 1,
                level: 1,
                exp: 50,
                sp: 7,
                vitality_points: 333,
                dual: false,
            }],
            variables: vec![
                ("visualHairId".into(), "4".into()),
                ("visualHairColorId".into(), "5".into()),
                ("visualFaceId".into(), "6".into()),
            ],
            items: vec![sword],
            ..Default::default()
        };
        let olympiad = data::model::olympiad::OlympiadState::default();
        let exp = data::ExperienceData::from_table(vec![0, 0, 100], 2);
        let ctx = super::CharSelectCtx {
            max_characters: 7,
            exp: &exp,
            olympiad: &olympiad,
            rate_vitality_exp_multiplier: 1.0,
            balthus_knights: false,
        };
        let pkt = super::char_selection_info("acct", 9, &[c], 0, &ctx);

        let mut r = PacketReader::new(&pkt[1..]);
        r.read_bytes(4 + 4 + 1 + 1 + 4 + 1 + 1);
        r.read_string();
        r.read_i32();
        r.read_string();
        r.read_bytes(4 * 5);
        assert_eq!(r.read_i32(), Some(10), "base class");
        r.read_bytes(4 * 4 + 8 * 2);
        assert_eq!(r.read_i64(), Some(7), "the subclass's SP");
        assert_eq!(r.read_i64(), Some(50), "…exp");
        assert_eq!(r.read_f64(), Some(0.5), "…and its share of the level");
        assert_eq!(r.read_i32(), Some(1), "…level");
        r.read_bytes(4 * 12);
        let paperdoll = super::CHAR_SELECT_PAPERDOLL_ORDER.len();
        r.read_bytes(4 * paperdoll + 4 * 5);
        r.read_bytes(4 * super::CHAR_SELECT_PAPERDOLL_VISUAL_ORDER.len());
        r.read_bytes(2 * super::CHAR_SELECT_ENCHANT_ORDER.len());
        assert_eq!(r.read_i32(), Some(4), "beauty hair");
        assert_eq!(r.read_i32(), Some(5), "beauty hair colour");
        assert_eq!(r.read_i32(), Some(6), "beauty face");
        r.read_bytes(8 * 2 + 4);
        assert_eq!(r.read_i32(), Some(12), "the active class");
        r.read_i32();
        r.read_u8();
        assert_eq!(r.read_i32(), Some(11), "augmentation option 1");
        assert_eq!(r.read_i32(), Some(22), "augmentation option 2");
        r.read_bytes(4 * 5 + 8 * 2);
        assert_eq!(r.read_i32(), Some(333), "the subclass's vitality");
    }
}
