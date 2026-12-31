use super::opcodes;
use commons::network::{
    Field::{I32, Str, U8},
    Opcode, PacketWriter,
};
use commons::number::ToNumber;

use crate::masks;
use data::enums::NpcInfoType;
use data::model::components::space::Position;
use data::model::components::stats::Vitals;
use data::model::inventory::PaperdollSlot;
use data::npc_data::NpcTemplate;

#[must_use]
pub fn npc_say(npc_object_id: i32, npc_id: i32, npc_string_id: i32) -> Vec<u8> {
    npc_say_typed(npc_object_id, npc_id, 22, npc_string_id)
}

/// `chat_type` is the client's id: 22 NPC talk, 23 NPC shout, 2 whisper.
#[must_use]
pub fn npc_say_typed(
    npc_object_id: i32,
    npc_id: i32,
    chat_type: i32,
    npc_string_id: i32,
) -> Vec<u8> {
    opcodes::NPC_SAY.ints(&[npc_object_id, chat_type, 1_000_000 + npc_id, npc_string_id])
}

#[must_use]
pub fn npc_say_param(npc_object_id: i32, npc_id: i32, npc_string_id: i32, param: &str) -> Vec<u8> {
    npc_say_param_typed(npc_object_id, npc_id, 22, npc_string_id, param)
}

#[must_use]
pub fn npc_say_params(
    npc_object_id: i32,
    npc_id: i32,
    npc_string_id: i32,
    params: &[&str],
) -> Vec<u8> {
    let mut w = opcodes::NPC_SAY.writer();
    w.write_i32(npc_object_id);
    w.write_i32(22);
    w.write_i32(1_000_000 + npc_id);
    w.write_i32(npc_string_id);
    for param in params {
        w.write_string(param);
    }
    w.into_bytes()
}

#[must_use]
pub fn npc_say_param_typed(
    npc_object_id: i32,
    npc_id: i32,
    chat_type: i32,
    npc_string_id: i32,
    param: &str,
) -> Vec<u8> {
    opcodes::NPC_SAY.packet(&[
        I32(npc_object_id),
        I32(chat_type),
        I32(1_000_000 + npc_id),
        I32(npc_string_id),
        Str(param),
    ])
}

/// Literal text instead of a client string id: the id goes out as -1.
#[must_use]
pub fn npc_say_text(npc_object_id: i32, npc_id: i32, text: &str) -> Vec<u8> {
    opcodes::NPC_SAY.packet(&[
        I32(npc_object_id),
        I32(22),
        I32(1_000_000 + npc_id),
        I32(-1),
        Str(text),
    ])
}

const TEAM_NONE: u8 = 0;
const TEAM_RED: u8 = 2;

/// A monster's title is `Lv <level>`, `[A]` if aggressive, `[G]` if it calls
/// clan help, then `base_title`. `champion_title` prefixes that decorated
/// title, but replaces a plain one outright.
#[must_use]
pub fn npc_title(
    t: &NpcTemplate,
    base_title: &str,
    cfg: &data::config::NpcConfig,
    champion_title: Option<&str>,
    pacified: bool,
) -> String {
    if !t.is_monster() || (!cfg.show_npc_level && !cfg.show_npc_aggression) {
        if let Some(champ) = champion_title {
            return champ.to_string();
        }
        return base_title.to_string();
    }
    let mut title = String::new();
    if cfg.show_npc_level {
        title.push_str("Lv ");
        title.push_str(&t.level.to_string());
    }
    if cfg.show_npc_aggression {
        // The space stays even with no flag after it ("Lv 20 ").
        if !title.is_empty() {
            title.push(' ');
        }
        if t.is_aggressive && !pacified {
            title.push_str("[A]");
        }
        if !t.clans.is_empty() && t.clan_help_range > 0 {
            title.push_str("[G]");
        }
    }
    if !base_title.is_empty() {
        title.push(' ');
        title.push_str(base_title);
    }
    if let Some(champ) = champion_title {
        return format!("{champ} {title}");
    }
    title
}

/// The two block sizes must agree with the mask and with what is written, or
/// the client reads the next NPC's bytes as this one's.
struct Blocks<'a> {
    mask_bytes: [u8; 5],
    init_size: i32,
    block_size: i32,
    title: &'a str,
    name: &'a str,
}

impl<'a> Blocks<'a> {
    /// Two unnamed component pairs (0x0C/0x0D and 0x14/0x15) are always set.
    fn new(title: &'a str, name: &'a str) -> Self {
        Self {
            mask_bytes: [0x00, 0x0C, 0x0C, 0x00, 0x00],
            init_size: 0,
            block_size: 0,
            title,
            name,
        }
    }

    fn add_vitals(&mut self, vitals: &Vitals) {
        use NpcInfoType as T;
        if vitals.max_hp > 0 {
            self.add(T::MaxHp);
        }
        if vitals.max_mp > 0 {
            self.add(T::MaxMp);
        }
        if vitals.cur_hp <= f64::from(vitals.max_hp) {
            self.add(T::CurrentHp);
        }
        if vitals.cur_mp <= f64::from(vitals.max_mp) {
            self.add(T::CurrentMp);
        }
    }

    fn write_vitals(&self, w: &mut PacketWriter, vitals: &Vitals) {
        use NpcInfoType as T;
        if self.contains(T::CurrentHp) {
            w.write_i32(vitals.cur_hp.to_i32());
        }
        if self.contains(T::CurrentMp) {
            w.write_i32(vitals.cur_mp.to_i32());
        }
        if self.contains(T::MaxHp) {
            w.write_i32(vitals.max_hp);
        }
        if self.contains(T::MaxMp) {
            w.write_i32(vitals.max_mp);
        }
    }

    fn write_model_and_place(&self, w: &mut PacketWriter, t: &NpcTemplate, pos: &Position) {
        use NpcInfoType as T;
        w.write_short(self.block_size);
        w.write_i32(t.display_id + 1_000_000);
        w.write_i32(pos.x);
        w.write_i32(pos.y);
        w.write_i32(pos.z);
        if self.contains(T::Heading) {
            w.write_i32(pos.heading);
        }
    }

    fn add(&mut self, ty: NpcInfoType) {
        use NpcInfoType as T;
        masks::add_mask(&mut self.mask_bytes, ty.mask());
        match ty {
            T::Attackable | T::Relations => self.init_size += ty.block_length(),
            // The size counts UTF-16 units, not UTF-8 bytes.
            T::Title => {
                self.init_size +=
                    ty.block_length() + self.title.encode_utf16().count().to_i32() * 2;
            }
            T::Name => {
                self.block_size +=
                    ty.block_length() + self.name.encode_utf16().count().to_i32() * 2;
            }
            _ => self.block_size += ty.block_length(),
        }
    }

    fn contains(&self, ty: NpcInfoType) -> bool {
        masks::contains_mask(&self.mask_bytes, ty.mask())
    }
}

#[must_use]
pub fn npc_info(
    v: &data::model::npc::NpcView,
    t: &NpcTemplate,
    cfg: &data::config::NpcConfig,
    champion_cfg: &data::config::ChampionConfig,
    abnormal_visuals: &[i16],
    // `[clanId, crestId, largeCrestId, allyId, allyCrestId]`.
    clan_block: Option<[i32; 5]>,
) -> Vec<u8> {
    use NpcInfoType as T;

    let data::model::npc::NpcView {
        npc,
        pos,
        vitals,
        speeds,
        untargetable,
        in_combat,
        invisible,
        in_water,
        team,
        pacified,
        combat,
    } = v;

    let is_champion = npc.champion && champion_cfg.enable;
    let champion_title = is_champion.then_some(champion_cfg.title.as_str());
    let team = if is_champion && champion_cfg.aura {
        TEAM_RED
    } else {
        *team
    };

    let title = npc_title(
        t,
        npc.title_override.as_deref().unwrap_or(&t.title),
        cfg,
        champion_title,
        *pacified,
    );

    let mut b = Blocks::new(&title, &t.name);

    b.add(T::Attackable);
    b.add(T::Id);
    b.add(T::Position);
    b.add(T::StopMode);
    b.add(T::MoveMode);
    if pos.heading > 0 {
        b.add(T::Heading);
    }
    let (p_atk_spd, m_atk_spd) = combat
        .map_or((t.base_p_atk_spd.to_i32(), t.base_m_atk_spd), |c| {
            (c.p_atk_spd, c.m_atk_spd)
        });
    if p_atk_spd > 0 || m_atk_spd > 0 {
        b.add(T::AtkCastSpeed);
    }
    if speeds.run_spd > 0.0 {
        b.add(T::SpeedMultiplier);
    }
    let rhand = npc.rhand_override.unwrap_or(t.rhand);
    let lhand = npc.lhand_override.unwrap_or(t.lhand);
    if rhand > 0 || lhand > 0 {
        b.add(T::Equipped);
    }
    b.add_vitals(vitals);
    if t.server_side_name {
        b.add(T::Name);
    }
    // A champion needs the TITLE component even with both `ShowNpc*` options
    // off, or its title is never sent.
    if t.server_side_title
        || (t.is_monster() && (cfg.show_npc_level || cfg.show_npc_aggression))
        || is_champion
    {
        b.add(T::Title);
    }
    if npc.name_string > 0 {
        b.add(T::NameNpcStringId);
    }
    if npc.title_string > 0 {
        b.add(T::TitleNpcStringId);
    }
    if npc.enchant_effect > 0 {
        b.add(T::Enchant);
    }
    if npc.clone_object_id > 0 {
        b.add(T::CloneObj);
    }
    if npc.show_summon_animation {
        b.add(T::Summoned);
    }
    if team != TEAM_NONE {
        b.add(T::Team);
    }
    if npc.display_effect > 0 {
        b.add(T::DisplayEffect);
    }
    if npc.transform_display_id > 0 {
        b.add(T::Transformation);
    }
    let flying = t.flying || npc.transform_flying;
    if *in_water || flying {
        b.add(T::SwimOrFly);
    }
    if flying {
        b.add(T::Flying);
    }
    if clan_block.is_some() {
        b.add(T::Clan);
    }
    if npc.pvp_flag > 0 {
        b.add(T::PvpFlag);
    }
    // Status mask: 0x01 in combat, 0x02 dead, 0x04 targetable, 0x08 show name.
    let mut status_mask = 0u8;
    if *in_combat {
        status_mask |= 0x01;
    }
    if vitals.dead {
        status_mask |= 0x02;
    }
    if t.targetable && !untargetable {
        status_mask |= 0x04;
    }
    if t.show_name {
        status_mask |= 0x08;
    }
    if !abnormal_visuals.is_empty() || *invisible {
        b.add(T::Abnormals);
    }
    if status_mask != 0 {
        b.add(T::VisualState);
    }

    let mut w = PacketWriter::with_capacity(256);
    w.write_u8(opcodes::NPC_INFO);
    w.write_i32(npc.object_id);
    // 0 teleported, 1 default, 2 summoned.
    w.write_u8(if npc.show_summon_animation { 2 } else { 0 });
    w.write_i16(37);
    w.write_bytes(&b.mask_bytes);

    w.write_byte(b.init_size);
    w.write_u8(u8::from(t.is_attackable_class() && t.type_name != "Guard"));
    if b.contains(T::Title) {
        w.write_string(&title);
    }

    b.write_model_and_place(&mut w, t, pos);
    if b.contains(T::AtkCastSpeed) {
        w.write_i32(p_atk_spd);
        w.write_i32(m_atk_spd);
    }
    if b.contains(T::SpeedMultiplier) {
        w.write_f32(speeds.client_move_multiplier().to_f32());
        w.write_f32(
            combat
                .map_or(
                    1.0,
                    data::model::components::stats::CombatStats::client_atk_speed_multiplier,
                )
                .to_f32(),
        );
    }
    if b.contains(T::Equipped) {
        w.write_i32(rhand);
        w.write_i32(0);
        w.write_i32(lhand);
    }
    w.write_u8(u8::from(!vitals.dead));
    w.write_u8(u8::from(speeds.running));
    // The client reads these by position: SWIM_OR_FLY, TEAM, ENCHANT, FLYING,
    // CLONE, DISPLAY_EFFECT.
    if b.contains(T::SwimOrFly) {
        w.write_u8(if *in_water { 1 } else { 2 });
    }
    if b.contains(T::Team) {
        w.write_u8(team);
    }
    if b.contains(T::Enchant) {
        w.write_i32(npc.enchant_effect);
    }
    if b.contains(T::Flying) {
        w.write_i32(1);
    }
    if b.contains(T::CloneObj) {
        w.write_i32(npc.clone_object_id);
    }
    if b.contains(T::DisplayEffect) {
        w.write_i32(npc.display_effect);
    }
    if b.contains(T::Transformation) {
        w.write_i32(npc.transform_display_id);
    }
    b.write_vitals(&mut w, vitals);
    if b.contains(T::Summoned) {
        w.write_u8(0);
    }
    if b.contains(T::Name) {
        w.write_string(&t.name);
    }
    if b.contains(T::NameNpcStringId) {
        w.write_i32(npc.name_string);
    }
    if b.contains(T::TitleNpcStringId) {
        w.write_i32(npc.title_string);
    }
    if b.contains(T::PvpFlag) {
        w.write_u8(npc.pvp_flag);
    }
    if b.contains(T::Clan) {
        for v in clan_block.unwrap_or_default() {
            w.write_i32(v);
        }
    }
    // VISUAL_STATE is written before ABNORMALS.
    if b.contains(T::VisualState) {
        w.write_u8(status_mask);
    }
    if b.contains(T::Abnormals) {
        w.write_i16((abnormal_visuals.len() + usize::from(*invisible)).to_i16());
        for id in abnormal_visuals {
            w.write_i16(*id);
        }
        if *invisible {
            w.write_i16(data::model::skill::abnormal::STEALTH_CLIENT_ID);
        }
    }
    w.into_bytes()
}

#[must_use]
pub fn npc_html_message(npc_object_id: i32, html: &str) -> Vec<u8> {
    npc_html_message_item(npc_object_id, 0, html)
}

/// A non-zero `item_id` keeps the window open when a bypass button is clicked.
#[must_use]
pub fn npc_html_message_item(npc_object_id: i32, item_id: i32, html: &str) -> Vec<u8> {
    opcodes::NPC_HTML_MESSAGE.packet(&[
        I32(npc_object_id),
        Str(&set_html(html)),
        I32(item_id),
        I32(0),
    ])
}

/// The client crashes on an oversized dialog, so anything past 17200 chars is
/// clipped; a shorter body with no `<html` that is not a client page (`..\L2…`)
/// is wrapped in `<html><body>`. An empty `html` stays empty.
pub(super) fn set_html(html: &str) -> std::borrow::Cow<'_, str> {
    const HTML_MAX_CHARS: usize = 17200;
    if let Some((cut, _)) = html.char_indices().nth(HTML_MAX_CHARS) {
        tracing::warn!(
            "NpcHtmlMessage: html is too long ({} chars)! this will crash the client!",
            html.chars().count()
        );
        return std::borrow::Cow::Borrowed(&html[..cut]);
    }
    if html.is_empty() || html.contains("<html") || html.starts_with("..\\L2") {
        std::borrow::Cow::Borrowed(html)
    } else {
        std::borrow::Cow::Owned(format!("<html><body>{html}</body></html>"))
    }
}

/// One summon as one viewer sees it: attackability and relation depend on the
/// viewer.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a field of the packet"
)]
pub struct SummonInfoView<'a> {
    pub object_id: i32,
    pub t: &'a NpcTemplate,
    pub pos: &'a data::model::components::space::Position,
    pub vitals: &'a data::model::components::stats::Vitals,
    pub speeds: &'a data::model::components::stats::Speeds,
    pub combat: &'a data::model::components::stats::CombatStats,
    pub owner_name: &'a str,
    /// A pet's own name; a servitor uses the template's.
    pub name: &'a str,
    /// 0 for the first info and the spawn broadcast, 1 for a status update.
    pub value: u8,
    pub show_summon_animation: bool,
    pub auto_attackable: bool,
    pub relation: i32,
    pub in_combat: bool,
    pub in_water: bool,
    pub transformation_display_id: i32,
    pub pvp_flag: u8,
    pub reputation: i32,
    pub team: u8,
    /// `[clanId, crestId, largeCrestId, allyId, allyCrestId]`; `None` when the
    /// owner has no clan.
    pub clan: Option<[i32; 5]>,
    /// A pet's worn right hand and chest item ids; 0 for a servitor.
    pub weapon: i32,
    pub armor: i32,
    pub abnormal_visuals: &'a [i16],
    pub pet: bool,
}

/// For players other than the owner; with `pet` set only the header changes, to
/// `EX_PET_INFO`. The weapon glow is the template's, not a per-instance roll,
/// and a transformed summon never gets `FLYING`.
#[must_use]
pub fn summon_info(v: &SummonInfoView) -> Vec<u8> {
    use NpcInfoType as T;
    let SummonInfoView {
        object_id,
        t,
        pos,
        vitals,
        speeds,
        combat,
        owner_name,
        name,
        value,
        show_summon_animation,
        auto_attackable,
        relation,
        in_combat,
        in_water,
        transformation_display_id,
        pvp_flag,
        reputation,
        team,
        clan,
        weapon,
        armor,
        abnormal_visuals,
        pet,
    } = *v;

    let mut b = Blocks::new(owner_name, name);

    if t.display_id != t.id {
        b.add(T::Name);
    }
    b.add(T::Attackable);
    b.add(T::Relations);
    b.add(T::Title);
    b.add(T::Id);
    b.add(T::Position);
    b.add(T::StopMode);
    b.add(T::MoveMode);
    b.add(T::PvpFlag);
    if pos.heading > 0 {
        b.add(T::Heading);
    }
    if combat.p_atk_spd > 0 || combat.m_atk_spd > 0 {
        b.add(T::AtkCastSpeed);
    }
    if speeds.run_spd > 0.0 {
        b.add(T::SpeedMultiplier);
    }
    if weapon > 0 || armor > 0 {
        b.add(T::Equipped);
    }
    if team != TEAM_NONE {
        b.add(T::Team);
    }
    if in_water {
        b.add(T::SwimOrFly);
    }
    b.add_vitals(vitals);
    if !abnormal_visuals.is_empty() {
        b.add(T::Abnormals);
    }
    if t.weapon_enchant > 0 {
        b.add(T::Enchant);
    }
    if transformation_display_id > 0 {
        b.add(T::Transformation);
    }
    if show_summon_animation {
        b.add(T::Summoned);
    }
    if reputation != 0 {
        b.add(T::Reputation);
    }
    if clan.is_some() {
        b.add(T::Clan);
    }
    b.add(T::PetEvolutionId);
    // 0x01 in combat, 0x02 dead, 0x04 targetable, 0x08 always.
    let mut status_mask = 0x08_u8;
    if in_combat {
        status_mask |= 0x01;
    }
    if vitals.dead {
        status_mask |= 0x02;
    }
    if t.targetable {
        status_mask |= 0x04;
    }
    b.add(T::VisualState);

    let mut w = if pet {
        opcodes::EX_PET_INFO.writer()
    } else {
        opcodes::SUMMON_INFO.writer()
    };
    w.write_i32(object_id);
    w.write_u8(value); // 0 teleported, 1 default, 2 summoned.
    w.write_i16(37);
    w.write_bytes(&b.mask_bytes);

    w.write_byte(b.init_size);
    w.write_u8(u8::from(auto_attackable));
    w.write_i32(relation);
    w.write_string(owner_name);

    b.write_model_and_place(&mut w, t, pos);
    if b.contains(T::AtkCastSpeed) {
        w.write_i32(combat.p_atk_spd);
        w.write_i32(combat.m_atk_spd);
    }
    if b.contains(T::SpeedMultiplier) {
        w.write_f32(speeds.client_move_multiplier().to_f32());
        w.write_f32(combat.client_atk_speed_multiplier().to_f32());
    }
    if b.contains(T::Equipped) {
        w.write_i32(weapon);
        w.write_i32(armor);
        w.write_i32(0);
    }
    w.write_u8(u8::from(!vitals.dead));
    w.write_u8(u8::from(speeds.running));
    if b.contains(T::SwimOrFly) {
        w.write_u8(1);
    }
    if b.contains(T::Team) {
        w.write_u8(team);
    }
    if b.contains(T::Enchant) {
        w.write_i32(t.weapon_enchant);
    }
    w.write_i32(0);
    if b.contains(T::Transformation) {
        w.write_i32(transformation_display_id);
    }
    b.write_vitals(&mut w, vitals);
    if b.contains(T::Summoned) {
        w.write_u8(2);
    }
    if b.contains(T::Name) {
        w.write_string(name);
    }
    w.write_u8(pvp_flag);
    if b.contains(T::Reputation) {
        w.write_i32(reputation);
    }
    if let Some(clan) = clan {
        for value in clan {
            w.write_i32(value);
        }
    }
    w.write_u8(status_mask);
    if b.contains(T::Abnormals) {
        w.write_i16(abnormal_visuals.len().to_i16());
        for &id in abnormal_visuals {
            w.write_i16(id);
        }
    }
    w.into_bytes()
}

#[must_use]
pub fn set_summon_remain_time(max_time: i32, remaining: i32) -> Vec<u8> {
    opcodes::SET_SUMMON_REMAIN_TIME.ints(&[max_time, remaining])
}

#[must_use]
pub fn pet_delete(summon_type: i32, object_id: i32) -> Vec<u8> {
    opcodes::PET_DELETE.ints(&[summon_type, object_id])
}

#[must_use]
pub fn pet_status_show(summon_type: i32, object_id: i32) -> Vec<u8> {
    opcodes::PET_STATUS_SHOW.ints(&[summon_type, object_id])
}

#[derive(Debug, Clone)]
pub struct PetStatusView {
    pub summon_type: i32,
    pub object_id: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub title: String,
    /// A pet's food; a servitor's remaining and full lifetime.
    pub cur_fed: i32,
    pub max_fed: i32,
    pub cur_hp: i32,
    pub max_hp: i32,
    pub cur_mp: i32,
    pub max_mp: i32,
    pub level: i32,
    pub exp: i64,
    pub exp_this_level: i64,
    pub exp_next_level: i64,
}

#[must_use]
pub fn pet_status_update(v: &PetStatusView) -> Vec<u8> {
    let mut w = opcodes::PET_STATUS_UPDATE.writer();
    w.write_i32(v.summon_type);
    w.write_i32(v.object_id);
    w.write_i32(v.x);
    w.write_i32(v.y);
    w.write_i32(v.z);
    w.write_string(&v.title);
    w.write_i32(v.cur_fed);
    w.write_i32(v.max_fed);
    w.write_i32(v.cur_hp);
    w.write_i32(v.max_hp);
    w.write_i32(v.cur_mp);
    w.write_i32(v.max_mp);
    w.write_i32(v.level);
    w.write_i64(v.exp);
    w.write_i64(v.exp_this_level);
    w.write_i64(v.exp_next_level);
    // 3 shows the MP gained, 5 the experience gained; anything else only
    // refreshes the window.
    w.write_i32(1);
    w.into_bytes()
}

#[must_use]
pub fn ex_party_pet_window(
    add: bool,
    object_id: i32,
    display_id: i32,
    summon_type: u8,
    owner_object_id: i32,
    vitals: &data::model::components::stats::Vitals,
) -> Vec<u8> {
    let opcode = if add {
        opcodes::EX_PARTY_PET_WINDOW_ADD
    } else {
        opcodes::EX_PARTY_PET_WINDOW_UPDATE
    };
    opcode.packet(&[
        I32(object_id),
        I32(display_id + 1_000_000),
        U8(summon_type),
        I32(owner_object_id),
        I32(vitals.cur_hp.to_i32()),
        I32(vitals.max_hp),
        I32(vitals.cur_mp.to_i32()),
        I32(vitals.max_mp),
    ])
}

#[must_use]
pub fn ex_party_pet_window_delete(
    object_id: i32,
    summon_type: u8,
    owner_object_id: i32,
) -> Vec<u8> {
    opcodes::EX_PARTY_PET_WINDOW_DELETE.packet(&[
        I32(object_id),
        U8(summon_type),
        I32(owner_object_id),
    ])
}

#[must_use]
pub fn pet_item_list(
    inventory: &data::model::inventory::Inventory,
    data: &data::GameData,
    owner: &crate::enter_world::OwnerRows,
) -> Vec<u8> {
    let entries: Vec<_> = crate::enter_world::templated_items(inventory, data).collect();

    let mut w = 0xB3_u8.writer();
    w.write_i16(entries.len().to_i16());
    for (item, template) in &entries {
        let equipped = inventory.paperdoll_slot_of(item.object_id).is_some();
        crate::enter_world::write_item_row(&mut w, item, template, equipped, owner);
    }
    w.into_bytes()
}

/// `range` is not sent: the packet carries eleven ints.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn special_camera(
    object_id: i32,
    force: i32,
    angle1: i32,
    angle2: i32,
    time: i32,
    _range: i32,
    duration: i32,
    rel_yaw: i32,
    rel_pitch: i32,
    is_wide: i32,
    rel_angle: i32,
    unk: i32,
) -> Vec<u8> {
    0xD6_u8.ints(&[
        object_id, force, angle1, angle2, time, duration, rel_yaw, rel_pitch, is_wide, rel_angle,
        unk,
    ])
}

#[must_use]
pub fn nickname_changed(object_id: i32, title: &str) -> Vec<u8> {
    opcodes::NICK_NAME_CHANGED.packet(&[I32(object_id), Str(title)])
}

/// `slots` is the previewed item id per paperdoll slot, 0 where nothing is
/// previewed. The packet leads with 37 but carries only 19 ints, with the right
/// hand written twice: the client reads exactly that.
#[must_use]
#[expect(
    clippy::implicit_hasher,
    reason = "its caller collects into this map, which a free hasher would leave open"
)]
pub fn shop_preview_info(slots: &rustc_hash::FxHashMap<PaperdollSlot, i32>) -> Vec<u8> {
    use PaperdollSlot as P;
    let mut w = opcodes::SHOP_PREVIEW_INFO.writer();
    w.write_i32(data::model::inventory::PAPERDOLL_TOTAL_SLOTS.to_i32());
    let at = |s: PaperdollSlot| slots.get(&s).copied().unwrap_or(0);
    for slot in [
        P::Under,
        P::REar,
        P::LEar,
        P::Neck,
        P::RFinger,
        P::LFinger,
        P::Head,
        P::RHand,
        P::LHand,
        P::Gloves,
        P::Chest,
        P::Legs,
        P::Feet,
        P::Cloak,
        P::RHand,
        P::Hair,
        P::Hair2,
        P::RBracelet,
        P::LBracelet,
    ] {
        w.write_i32(at(slot));
    }
    w.into_bytes()
}

#[must_use]
pub fn ex_change_nickname_ncolor(item_id: i32) -> Vec<u8> {
    opcodes::EX_CHANGE_NICKNAME_NCOLOR.ints(&[item_id])
}

/// `ids` are the asked bosses that are alive.
#[must_use]
pub fn ex_raid_boss_spawn_info(ids: &[i32]) -> Vec<u8> {
    opcodes::EX_RAID_BOSS_SPAWN_INFO.rows(ids, |&id| [I32(id)])
}

#[must_use]
pub fn ex_get_crystalizing_estimation(items: &[data::item_crystallization::ChanceItem]) -> Vec<u8> {
    let mut w = opcodes::EX_GET_CRYSTALIZING_ESTIMATION.writer();
    w.write_i32(items.len().to_i32());
    for i in items {
        w.write_i32(i.id);
        w.write_i64(i.count);
        w.write_f64(i.chance);
    }
    w.into_bytes()
}

#[must_use]
pub fn ex_get_premium_item_list(
    items: &std::collections::BTreeMap<i32, data::model::components::social::PremiumItem>,
) -> Vec<u8> {
    let mut w = opcodes::EX_GET_PREMIUM_ITEM_LIST.writer();
    w.write_i32(items.len().to_i32());
    for (num, item) in items {
        w.write_i64(i64::from(*num));
        w.write_i32(item.item_id);
        w.write_i64(item.count);
        w.write_i32(0);
        w.write_string(&item.sender);
    }
    w.into_bytes()
}

#[must_use]
pub fn ex_notify_premium_item() -> Vec<u8> {
    opcodes::EX_NOTIFY_PREMIUM_ITEM.packet(&[])
}

/// Shown instead of `NpcInfo` for an NPC whose run speed is 0. `attackable` is
/// per viewer and also gates the HP pair; `collision` is `(radius, height)`.
#[must_use]
pub fn server_object_info(
    v: &data::model::npc::NpcView,
    t: &NpcTemplate,
    attackable: bool,
    collision: (f64, f64),
) -> Vec<u8> {
    let mut w = opcodes::SERVER_OBJECT_INFO.writer();
    w.write_i32(v.npc.object_id);
    w.write_i32(t.display_id + 1_000_000);
    w.write_string(if t.server_side_name { &t.name } else { "" });
    w.write_i32(i32::from(attackable));
    w.write_i32(v.pos.x);
    w.write_i32(v.pos.y);
    w.write_i32(v.pos.z);
    w.write_i32(v.pos.heading);
    w.write_f64(1.0);
    w.write_f64(1.0);
    w.write_f64(collision.0);
    w.write_f64(collision.1);
    w.write_i32(if attackable {
        v.vitals.cur_hp.to_i32()
    } else {
        0
    });
    w.write_i32(if attackable { v.vitals.max_hp } else { 0 });
    w.write_i32(1);
    w.write_i32(0);
    w.into_bytes()
}

#[must_use]
pub fn npc_info_abnormal_visual_effect(
    object_id: i32,
    transformation_display_id: i32,
    abnormal_visuals: &[i16],
) -> Vec<u8> {
    let mut w = opcodes::NPC_INFO_ABNORMAL_VISUAL_EFFECT.writer();
    w.write_i32(object_id);
    w.write_i32(transformation_display_id);
    w.write_i16(abnormal_visuals.len().to_i16());
    for &id in abnormal_visuals {
        w.write_i16(id);
    }
    w.into_bytes()
}

#[cfg(test)]
mod tests {
    use commons::network::PacketWriter;
    use commons::number::ToNumber;

    struct Shown {
        t: data::npc_data::NpcTemplate,
        npc: data::model::npc::Npc,
        pos: data::model::components::space::Position,
        vitals: data::model::components::stats::Vitals,
        speeds: data::model::components::stats::Speeds,
        combat: Option<data::model::components::stats::CombatStats>,
        in_combat: bool,
    }

    fn npc_info_of(change: impl FnOnce(&mut Shown)) -> Vec<u8> {
        let mut t = data::npc_data::default_template(30001);
        t.name = "Gina".into();
        t.server_side_name = true;
        t.level = 5;
        t.base_hp_max = 100.0;
        t.base_mp_max = 50.0;
        let (npc, (mut pos, _region, vitals, speeds, _collision, _attack, _ai, _aggro, _buffs)) =
            data::model::npc::Npc::for_test(0x4000_0001, 30001, 100, 200, -300, 100, 50);
        pos.heading = 4000;
        let mut shown = Shown {
            t,
            npc,
            pos,
            vitals,
            speeds,
            combat: None,
            in_combat: false,
        };
        change(&mut shown);
        super::npc_info(
            &data::model::npc::NpcView {
                npc: &shown.npc,
                pos: &shown.pos,
                vitals: &shown.vitals,
                speeds: &shown.speeds,
                untargetable: false,
                in_combat: shown.in_combat,
                invisible: false,
                in_water: false,
                team: 0,
                pacified: false,
                combat: shown.combat.as_ref(),
            },
            &shown.t,
            &data::config::NpcConfig::default(),
            &data::config::ChampionConfig::default(),
            &[],
            None,
        )
    }

    #[test]
    fn npc_info_layout() {
        let mut w = PacketWriter::new();
        w.write_u8(0x0C);
        w.write_i32(0x4000_0001);
        w.write_u8(0);
        w.write_i16(37);
        // Components: Id, Attackable, Name, Position, Heading, AtkCastSpeed |
        // SpeedMultiplier, StopMode, MoveMode (+ 0x0C/0x0D) | 0x14/0x15 |
        // CurrentHp, CurrentMp, MaxHp, MaxMp | VisualState (37).
        w.write_bytes(&[0xDD, 0xBC, 0x0C, 0xF0, 0x04]);
        w.write_u8(1);
        w.write_u8(0);
        w.write_i16(65);
        w.write_i32(1_030_001); // Display id + 1000000.
        w.write_i32(100);
        w.write_i32(200);
        w.write_i32(-300);
        w.write_i32(4000);
        w.write_i32(300);
        w.write_i32(333);
        w.write_f32(1.0);
        w.write_f32(1.0);
        w.write_u8(1);
        w.write_u8(0);
        w.write_i32(100);
        w.write_i32(50);
        w.write_i32(100);
        w.write_i32(50);
        w.write_string("Gina");
        w.write_u8(0x0C);
        let mut expected = w.into_bytes();
        assert_eq!(npc_info_of(|_| ()), expected);

        // A glowing weapon adds component 0x10 (high bit of mask byte 2) and
        // writes the level between `MOVE_MODE` and the HP.
        expected[10] |= 0x80;
        expected[15] += 4;
        drop(expected.splice(55..55, 12i32.to_le_bytes()));
        assert_eq!(npc_info_of(|s| s.npc.enchant_effect = 12), expected, "glow");
    }

    #[test]
    fn npc_info_says_dead_and_in_combat() {
        let alive = npc_info_of(|_| ());
        let fighting = npc_info_of(|s| s.in_combat = true);
        let dead = npc_info_of(|s| s.vitals.dead = true);
        let status = |pkt: &[u8]| *pkt.last().unwrap();
        assert_eq!(
            (status(&alive), status(&fighting), status(&dead)),
            (0x0C, 0x0D, 0x0E)
        );
        let differ = alive.iter().zip(&dead).filter(|(a, b)| a != b).count();
        assert_eq!(differ, 2);
    }

    #[test]
    fn npc_info_carries_the_flying_state() {
        let grounded = npc_info_of(|_| ());
        let flying = npc_info_of(|s| s.t.flying = true);
        assert_eq!(flying.len(), grounded.len() + 5);
        assert_eq!((grounded[9] & 0x02, grounded[10] & 0x40), (0, 0));
        assert_eq!(
            (flying[9], flying[10]),
            (grounded[9] | 0x02, grounded[10] | 0x40)
        );
    }

    #[test]
    fn npc_title_level_and_aggression_flags() {
        let mut t = data::npc_data::default_template(20001);
        t.type_name = "Monster".into();
        t.level = 20;
        t.is_aggressive = true;
        t.clans = vec!["ORC_CLAN".into()];
        t.clan_help_range = 300;

        let mut cfg = data::config::NpcConfig::default();
        assert_eq!(super::npc_title(&t, &t.title, &cfg, None, false), "");
        cfg.show_npc_level = true;
        cfg.show_npc_aggression = true;
        assert_eq!(
            super::npc_title(&t, &t.title, &cfg, None, false),
            "Lv 20 [A][G]"
        );

        t.is_aggressive = false;
        t.clan_help_range = 0;
        assert_eq!(super::npc_title(&t, &t.title, &cfg, None, false), "Lv 20 ");

        cfg.show_npc_level = false;
        t.is_aggressive = true;
        t.title = "Raid Fighter".into();
        assert_eq!(
            super::npc_title(&t, &t.title, &cfg, None, false),
            "[A] Raid Fighter"
        );
        assert_eq!(
            super::npc_title(&t, "Kaira", &cfg, None, false),
            "[A] Kaira"
        );

        t.type_name = "Folk".into();
        assert_eq!(
            super::npc_title(&t, &t.title, &cfg, None, false),
            "Raid Fighter"
        );
    }
    #[test]
    fn npc_info_reports_live_speeds_and_multipliers() {
        let pkt = npc_info_of(|s| {
            s.speeds.walk_spd = 90.0;
            s.combat = Some(data::model::components::stats::CombatStats {
                p_atk_spd: 666,
                m_atk_spd: 500,
                ..Default::default()
            });
        });
        let int = |at: usize| i32::from_le_bytes(pkt[at..at + 4].try_into().unwrap());
        let float = |at: usize| f32::from_le_bytes(pkt[at..at + 4].try_into().unwrap());
        assert_eq!((int(37), int(41)), (666, 500), "p/m atk spd");
        assert_eq!(float(45), 1.5, "movement multiplier");
        assert_eq!(
            float(49),
            (666.0f64 / 333.0).to_f32(),
            "attack speed multiplier"
        );
    }

    #[test]
    fn npc_info_sizes_names_in_utf16_units() {
        let block2 = |name: &str| {
            let pkt = npc_info_of(|s| s.t.name = name.into());
            // Header 13 bytes, then block 1 (size byte + 1), then block 2's
            // size.
            i16::from_le_bytes(pkt[15..17].try_into().unwrap())
        };
        assert_eq!(block2("Ги"), block2("Gi"));
    }
    fn summon_info_of(change: impl FnOnce(&mut super::SummonInfoView)) -> Vec<u8> {
        let t = data::npc_data::default_template(30001);
        let (_npc, (pos, _region, vitals, speeds, _collision, _attack, _ai, _aggro, _buffs)) =
            data::model::npc::Npc::for_test(0x4000_0002, 30001, 100, 200, -300, 100, 50);
        let combat = data::model::components::stats::CombatStats::default();
        let mut view = super::SummonInfoView {
            object_id: 0x4000_0002,
            t: &t,
            pos: &pos,
            vitals: &vitals,
            speeds: &speeds,
            combat: &combat,
            owner_name: "Owner",
            name: "Pet",
            value: 0,
            show_summon_animation: false,
            auto_attackable: false,
            relation: 0,
            in_combat: false,
            in_water: false,
            transformation_display_id: 0,
            pvp_flag: 0,
            reputation: 0,
            team: 0,
            clan: None,
            weapon: 0,
            armor: 0,
            abnormal_visuals: &[],
            pet: false,
        };
        change(&mut view);
        super::summon_info(&view)
    }

    #[test]
    fn summon_info_carries_the_viewer_and_owner_state() {
        let pkt = summon_info_of(|v| {
            v.value = 1;
            v.auto_attackable = true;
            v.relation = 0x80;
            v.in_combat = true;
            v.pvp_flag = 1;
            v.reputation = -720;
            v.clan = Some([11, 12, 13, 14, 15]);
            v.abnormal_visuals = &[21];
        });
        assert_eq!(pkt[0], super::opcodes::SUMMON_INFO);
        assert_eq!(pkt[5], 1, "value: a status update");
        assert_eq!(pkt[14], 1, "auto-attackable by this viewer");
        assert_eq!(i32::from_le_bytes(pkt[15..19].try_into().unwrap()), 0x80);

        let mut tail = PacketWriter::new();
        tail.write_u8(1);
        tail.write_i32(-720);
        for v in [11, 12, 13, 14, 15] {
            tail.write_i32(v);
        }
        tail.write_u8(0x08 | 0x04 | 0x01);
        tail.write_i16(1);
        tail.write_i16(21);
        let tail = tail.into_bytes();
        assert_eq!(pkt[pkt.len() - tail.len()..], tail[..]);
    }

    #[test]
    fn summon_info_shows_a_pets_equipment() {
        let bare = summon_info_of(|v| v.pet = true);
        let geared = summon_info_of(|v| {
            v.pet = true;
            (v.weapon, v.armor) = (6644, 6646);
        });
        assert_eq!(geared.len(), bare.len() + 12, "the 3-int EQUIPPED block");
        let block = [6644, 6646, 0].map(i32::to_le_bytes).concat();
        assert!(
            geared.windows(12).any(|w| w == block.as_slice()),
            "weapon, armor, 0"
        );
    }
}
