//! NPC packets: `NpcInfo`, `NpcHtmlMessage`, and the `NpcSay` chat bubble.

use commons::network::PacketWriter;

use super::opcodes;
use crate::data::npc_data::NpcTemplate;
use crate::enums::NpcInfoType;
use crate::model::inventory::PaperdollSlot;
use crate::network::masks;

/// Port of `serverpackets/NpcSay`'s npc-string shape (`new NpcSay(npc,
/// NPC_GENERAL, npcStringId)`): chat bubble over an NPC with a client-side
/// localized string (no parameters).
pub fn npc_say(npc_object_id: i32, npc_id: i32, npc_string_id: i32) -> Vec<u8> {
    npc_say_typed(npc_object_id, npc_id, 22, npc_string_id) // ChatType.NPC_GENERAL
}

/// [`npc_say`] with an explicit `ChatType` client id (`NPC_SHOUT` 23,
/// `WHISPER` 2, …).
pub fn npc_say_typed(
    npc_object_id: i32,
    npc_id: i32,
    chat_type: i32,
    npc_string_id: i32,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::NPC_SAY);
    w.write_i32(npc_object_id);
    w.write_i32(chat_type);
    w.write_i32(1_000_000 + npc_id);
    w.write_i32(npc_string_id);
    w.into_bytes()
}

/// The npc-string shape **with one `$s1` parameter** (Java `NpcSay` +
/// `addStringParameter`) — "$s1! How dare you interrupt our fight!" with the
/// attacker's name filled in client-side.
pub fn npc_say_param(npc_object_id: i32, npc_id: i32, npc_string_id: i32, param: &str) -> Vec<u8> {
    npc_say_param_typed(npc_object_id, npc_id, 22, npc_string_id, param)
}

/// [`npc_say`] with several `$s` parameters.
pub fn npc_say_params(
    npc_object_id: i32,
    npc_id: i32,
    npc_string_id: i32,
    params: &[&str],
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::NPC_SAY);
    w.write_i32(npc_object_id);
    w.write_i32(22); // ChatType.NPC_GENERAL
    w.write_i32(1_000_000 + npc_id);
    w.write_i32(npc_string_id);
    for param in params {
        w.write_string(param);
    }
    w.into_bytes()
}

/// [`npc_say_param`] with an explicit `ChatType` client id — the castle mass
/// gatekeeper shouts (`NPC_SHOUT`, 23) rather than talking.
pub fn npc_say_param_typed(
    npc_object_id: i32,
    npc_id: i32,
    chat_type: i32,
    npc_string_id: i32,
    param: &str,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::NPC_SAY);
    w.write_i32(npc_object_id);
    w.write_i32(chat_type);
    w.write_i32(1_000_000 + npc_id);
    w.write_i32(npc_string_id);
    w.write_string(param);
    w.into_bytes()
}

/// `NpcSay(npc, NPC_GENERAL, String)` — the **literal-text** variant: Java
/// writes `_npcString = -1` then the string, which is what
/// `broadcastSay(type, "some English line")` sends (Dr. Chaos's paranoid
/// barks are literal, not client-localized string ids).
pub fn npc_say_text(npc_object_id: i32, npc_id: i32, text: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::NPC_SAY);
    w.write_i32(npc_object_id);
    w.write_i32(22); // ChatType.NPC_GENERAL
    w.write_i32(1_000_000 + npc_id);
    w.write_i32(-1); // literal string follows
    w.write_string(text);
    w.into_bytes()
}

/// Java `enums/Team`: `NONE(0)`, `BLUE(1)`, `RED(2)`. Only the two the
/// champion aura needs are named here.
const TEAM_NONE: u8 = 0;
const TEAM_RED: u8 = 2;

/// Port of `Creature.getTitle()`'s monster branch: with `ShowNpcLevel` /
/// `ShowNpcAggression` on, a monster's title becomes `Lv <level>` plus `[A]`
/// (template aggressive) / `[G]` (has a clan list and a clan-help range, i.e.
/// calls faction help), with the creature's own title (`base_title`: a
/// per-instance `setTitle`, else the template's) appended after. The trap
/// branch is skipped — traps are not modeled.
///
/// `champion_title` is `Some(ChampionTitle)` for a champion and `None`
/// otherwise — the config string travels in rather than the flag, because the
/// title lives in `ChampionMonsters.ini` while `cfg` here is `NpcConfig`.
/// Java has **two** champion arms and they
/// behave differently: inside the decorated-monster branch the title is
/// `"Champion " + decorated`, but the plain branch *replaces* the title with
/// `CHAMP_TITLE` outright rather than prefixing it. Both are reproduced.
pub fn npc_title(
    t: &NpcTemplate,
    base_title: &str,
    cfg: &crate::config::NpcConfig,
    champion_title: Option<&str>,
    pacified: bool,
) -> String {
    if !t.is_monster() || (!cfg.show_npc_level && !cfg.show_npc_aggression) {
        // Java: `if (isChampion()) return Config.CHAMP_TITLE;` — the template
        // title is dropped, not prefixed.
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
        // Java appends the separator space before checking the flags, so a
        // calm loner still gets "Lv 20 " — kept for byte parity.
        if !title.is_empty() {
            title.push(' ');
        }
        // `Monster.isAggressive()`: the template flag, off under PASSIVE.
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
    // Java: `return isChampion() ? Config.CHAMP_TITLE + " " + t1 : t1;` — here
    // it *is* a prefix, unlike the plain branch above.
    if let Some(champ) = champion_title {
        return format!("{champ} {title}");
    }
    title
}

/// The mask bytes and the two block sizes of a masked `NpcInfoType` packet,
/// grown together as the components are selected.
///
/// Java's `NpcInfo` and `SummonInfo` both call `addComponentType` and then
/// `calcBlockSize` on every type they set; the two block sizes have to agree
/// with the mask and with what is actually written, or the client reads the
/// next NPC's bytes as this one's. Keeping the three in one place is what makes
/// them agree by construction — [`npc_info`] and [`summon_info`] carried a copy
/// of the same arithmetic each.
struct Blocks<'a> {
    mask_bytes: [u8; 5],
    /// Block 1: ATTACKABLE, RELATIONS, TITLE.
    init_size: i32,
    /// Block 2: everything else.
    block_size: i32,
    /// What TITLE writes — the decorated npc title, or a servitor's owner.
    title: &'a str,
    /// What NAME writes.
    name: &'a str,
}

impl<'a> Blocks<'a> {
    /// Java `NpcInfo._masks` starts with the two unnamed always-on component
    /// pairs (0x0C/0x0D and 0x14/0x15) pre-set.
    fn new(title: &'a str, name: &'a str) -> Self {
        Self {
            mask_bytes: [0x00, 0x0C, 0x0C, 0x00, 0x00],
            init_size: 0,
            block_size: 0,
            title,
            name,
        }
    }

    /// `addComponentType` + `calcBlockSize`: ATTACKABLE/RELATIONS/TITLE go in
    /// block 1, the rest in block 2; the string components add their chars on
    /// top.
    fn add(&mut self, ty: NpcInfoType) {
        use NpcInfoType as T;
        masks::add_mask(&mut self.mask_bytes, ty.mask());
        match ty {
            T::Attackable | T::Relations => self.init_size += ty.block_length(),
            // Java's `String.length()` counts UTF-16 units, not UTF-8 bytes —
            // a Korean or accented title would otherwise oversize the block.
            T::Title => {
                self.init_size += ty.block_length() + self.title.encode_utf16().count() as i32 * 2
            }
            T::Name => {
                self.block_size += ty.block_length() + self.name.encode_utf16().count() as i32 * 2
            }
            _ => self.block_size += ty.block_length(),
        }
    }

    fn contains(&self, ty: NpcInfoType) -> bool {
        masks::contains_mask(&self.mask_bytes, ty.mask())
    }
}

/// Port of `serverpackets/NpcInfo` (masked, 5 mask bytes / "mask_bits_37").
/// Component selection follows the Java constructor with the not-yet-modeled
/// state at its defaults: no summon animation, no water/clone,
/// no clan, reputation 0, pvp flag 0. The localisation
/// pass (`MULTILANG_ENABLE`) is skipped.
/// `abnormal_visuals` are the mob's live `AbnormalVisualEffect` client ids
/// (`abnormal::visual_effects`). Java adds the `ABNORMALS` component whenever
/// that list is non-empty, and the block is a count plus one short each — the
/// same shape `CharInfo` needed before a stunned *player* was visible.
pub fn npc_info(
    v: &crate::model::npc::NpcView,
    t: &NpcTemplate,
    cfg: &crate::config::NpcConfig,
    champion_cfg: &crate::config::ChampionConfig,
    abnormal_visuals: &[i16],
    // `[clanId, crestId, largeCrestId, allyId, allyCrestId]` — the CLAN
    // component, resolved by `visibility::npc_clan_block` (the tax-zone
    // castle-owner crest; `None` for the overwhelming case of no crest).
    clan_block: Option<[i32; 5]>,
) -> Vec<u8> {
    let crate::model::npc::NpcView {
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
    use NpcInfoType as T;

    // `Config.CHAMPION_ENABLE && isChampion()` — every champion consumer in
    // Java repeats the master gate rather than trusting the stored flag.
    let is_champion = npc.champion && champion_cfg.enable;
    let champion_title = is_champion.then_some(champion_cfg.title.as_str());
    // `Attackable.onRespawn`: `setTeam(champion ? RED : NONE)`, and only when
    // `ChampionAura` is on — an operator can run champions invisibly. The
    // champion aura *overrides* the stored `Npc.team` (what `//setteam` writes)
    // rather than living beside it, so the byte has one source.
    let team = if is_champion && champion_cfg.aura {
        TEAM_RED
    } else {
        *team
    };

    // A per-instance `setTitle` (an EffectPoint seal naming its caster)
    // replaces `_title`, which `getTitle()` still decorates.
    let title = npc_title(
        t,
        npc.title_override.as_deref().unwrap_or(&t.title),
        cfg,
        champion_title,
        *pacified,
    );

    let mut b = Blocks::new(&title, &t.name);

    b.add(T::Attackable);
    b.add(T::Relations);
    b.add(T::Id);
    b.add(T::Position);
    b.add(T::StopMode);
    b.add(T::MoveMode);
    if pos.heading > 0 {
        b.add(T::Heading);
    }
    // `getStat().getPAtkSpd()` / `getMAtkSpd()`: the live values, so a
    // hasted or champion mob swings at its real cadence on every client.
    let (p_atk_spd, m_atk_spd) = combat.map_or((t.base_p_atk_spd as i32, t.base_m_atk_spd), |c| {
        (c.p_atk_spd, c.m_atk_spd)
    });
    if p_atk_spd > 0 || m_atk_spd > 0 {
        b.add(T::AtkCastSpeed);
    }
    // `npc.getRunSpeed() > 0`.
    if speeds.run_spd > 0.0 {
        b.add(T::SpeedMultiplier);
    }
    let rhand = npc.rhand_override.unwrap_or(t.rhand);
    let lhand = npc.lhand_override.unwrap_or(t.lhand);
    if rhand > 0 || lhand > 0 {
        b.add(T::Equipped);
    }
    if vitals.max_hp > 0 {
        b.add(T::MaxHp);
    }
    if vitals.max_mp > 0 {
        b.add(T::MaxMp);
    }
    if vitals.cur_hp <= vitals.max_hp as f64 {
        b.add(T::CurrentHp);
    }
    if vitals.cur_mp <= vitals.max_mp as f64 {
        b.add(T::CurrentMp);
    }
    if t.server_side_name {
        b.add(T::Name);
    }
    // Java: `isUsingServerSideTitle() || (isMonster() && (SHOW_NPC_LEVEL ||
    // SHOW_NPC_AGGRESSION)) || npc.isChampion() || npc.isTrap()`. The champion
    // arm is load-bearing on its own: `npc_title` above has already resolved
    // the `Champion` prefix, but without the component the string is never
    // written, so an operator who turns both `ShowNpc*` flags off gets
    // champions that are mechanically 10×-tough yet titled like any other mob.
    // (`isTrap()` has no counterpart — traps are not modelled.)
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
    // Java `if (npc.getEnchantEffect() > 0)` — the weapon glow. Rolled per
    // instance at spawn (`EnableRandomEnchantEffect`), so it rides along on
    // every `NpcInfo` for this NPC's whole life.
    if npc.enchant_effect > 0 {
        b.add(T::Enchant);
    }
    if npc.clone_object_id > 0 {
        b.add(T::CloneObj);
    }
    if npc.show_summon_animation {
        b.add(T::Summoned);
    }
    // Java `if (npc.getTeam() != Team.NONE)` / `if (npc.getDisplayEffect() > 0)`
    // — the aura and the model's visual state. Both are *stored* on the NPC, so
    // an observer who arrives later still sees them; broadcasting only the
    // change packet would leave them out of sync.
    if team != TEAM_NONE {
        b.add(T::Team);
    }
    if npc.display_effect > 0 {
        b.add(T::DisplayEffect);
    }
    // `if (npc.getTransformationDisplayId() > 0)` (round 25).
    if npc.transform_display_id > 0 {
        b.add(T::Transformation);
    }
    // Java `if (isInsideZone(WATER) || isFlying()) SWIM_OR_FLY` and
    // `if (isFlying()) FLYING` (the template's `<status flying>`, or a flying
    // transform's `setFlying(true)`).
    let flying = t.flying || npc.transform_flying;
    if *in_water || flying {
        b.add(T::SwimOrFly);
    }
    if flying {
        b.add(T::Flying);
    }
    // Java `if (npc.getClanId() > 0)` + its non-monster/peace-zone gate —
    // both already resolved into `clan_block` by the caller.
    if clan_block.is_some() {
        b.add(T::Clan);
    }
    b.add(T::PetEvolutionId);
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
    // Java: `if (!_abnormalVisualEffects.isEmpty() || npc.isInvisible())`.
    // The mask bit is the same whatever order it is added in; what the client
    // reads positionally is the write order below, VISUAL_STATE first.
    if !abnormal_visuals.is_empty() || *invisible {
        b.add(T::Abnormals);
    }
    if status_mask != 0 {
        b.add(T::VisualState);
    }

    // One per NPC entering a player's 3×3×3 block, so a region crossing sends
    // a burst of them — sized up front.
    let mut w = PacketWriter::with_capacity(256);
    w.write_u8(opcodes::NPC_INFO);
    w.write_i32(npc.object_id);
    // 0=teleported 1=default 2=summoned
    w.write_u8(if npc.show_summon_animation { 2 } else { 0 });
    w.write_i16(37); // mask_bits_37
    w.write_bytes(&b.mask_bytes);

    // Block 1.
    w.write_u8(b.init_size as u8);
    w.write_u8(u8::from(t.is_attackable_class() && t.type_name != "Guard"));
    w.write_i32(0); // relations
    if b.contains(T::Title) {
        w.write_string(&title);
    }

    // Block 2.
    w.write_i16(b.block_size as i16);
    w.write_i32(t.display_id + 1_000_000);
    w.write_i32(pos.x);
    w.write_i32(pos.y);
    w.write_i32(pos.z);
    if b.contains(T::Heading) {
        w.write_i32(pos.heading);
    }
    if b.contains(T::AtkCastSpeed) {
        w.write_i32(p_atk_spd);
        w.write_i32(m_atk_spd);
    }
    if b.contains(T::SpeedMultiplier) {
        // `getMovementSpeedMultiplier()` / `getAttackSpeedMultiplier()`: the
        // client's leg and swing animation rates — a slowed or hasted mob.
        w.write_f32(speeds.client_move_multiplier() as f32);
        w.write_f32(combat.map_or(1.0, |c| c.client_atk_speed_multiplier()) as f32);
    }
    if b.contains(T::Equipped) {
        w.write_i32(rhand);
        w.write_i32(0); // armor id (Java writes 0)
        w.write_i32(lhand);
    }
    w.write_u8(u8::from(!vitals.dead)); // STOP_MODE
    w.write_u8(speeds.running as u8); // MOVE_MODE
    // Java's write order through here: SWIM_OR_FLY, TEAM, ENCHANT, FLYING,
    // CLONE, PET_EVOLUTION_ID, DISPLAY_EFFECT. The client reads them
    // positionally, so the order matters more than the individual fields.
    if b.contains(T::SwimOrFly) {
        // `isInsideZone(WATER) ? 1 : isFlying() ? 2 : 0`
        w.write_u8(if *in_water { 1 } else { 2 });
    }
    if b.contains(T::Team) {
        w.write_u8(team);
    }
    if b.contains(T::Enchant) {
        w.write_i32(npc.enchant_effect);
    }
    if b.contains(T::Flying) {
        w.write_i32(1); // `isFlying()`
    }
    if b.contains(T::CloneObj) {
        w.write_i32(npc.clone_object_id); // the player the clone looks like
    }
    w.write_i32(0); // PET_EVOLUTION_ID
    if b.contains(T::DisplayEffect) {
        w.write_i32(npc.display_effect);
    }
    if b.contains(T::Transformation) {
        w.write_i32(npc.transform_display_id);
    }
    if b.contains(T::CurrentHp) {
        w.write_i32(vitals.cur_hp as i32);
    }
    if b.contains(T::CurrentMp) {
        w.write_i32(vitals.cur_mp as i32);
    }
    if b.contains(T::MaxHp) {
        w.write_i32(vitals.max_hp);
    }
    if b.contains(T::MaxMp) {
        w.write_i32(vitals.max_mp);
    }
    if b.contains(T::Summoned) {
        w.write_u8(0); // Java writes 0 here ("2 - do some animation on spawn")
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
        // clanId, clanCrest, clanLargeCrest, allyId, allyCrest.
        for v in clan_block.unwrap_or_default() {
            w.write_i32(v);
        }
    }
    // Java writes VISUAL_STATE, then ABNORMALS.
    if b.contains(T::VisualState) {
        w.write_u8(status_mask);
    }
    if b.contains(T::Abnormals) {
        // `_abnormalVisualEffects.size() + (isInvisible() ? 1 : 0)`, STEALTH
        // last.
        w.write_i16((abnormal_visuals.len() + usize::from(*invisible)) as i16);
        for id in abnormal_visuals {
            w.write_i16(*id);
        }
        if *invisible {
            w.write_i16(crate::model::skill::abnormal::STEALTH_CLIENT_ID);
        }
    }
    w.into_bytes()
}

/// Port of `serverpackets/NpcHtmlMessage` — the NPC dialog window. `item_id`
/// stays 0: the window is replaced by the next html (or closed) on click.
pub fn npc_html_message(npc_object_id: i32, html: &str) -> Vec<u8> {
    npc_html_message_item(npc_object_id, 0, html)
}

/// `NpcHtmlMessage(npcObjId, itemId)`: a non-zero `item_id` marks the dialog
/// as item-bound, which the client does NOT close when a bypass button is
/// clicked — Java's `AdminHtml` sends every admin page as
/// `NpcHtmlMessage(0, 1)` so the GM menu survives its own buttons.
pub fn npc_html_message_item(npc_object_id: i32, item_id: i32, html: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::NPC_HTML_MESSAGE);
    w.write_i32(npc_object_id);
    w.write_string(&set_html(html));
    w.write_i32(item_id);
    w.write_i32(0); // show common board
    w.into_bytes()
}

/// Port of `AbstractHtmlPacket.setHtml`: the client *crashes* on an
/// oversized dialog, so Java clips anything past 17 200 chars with a warning
/// (counted in chars like Java's `substring`, never mid-UTF-8); a shorter body
/// that is no html document (`<html` nowhere in it) and no client page
/// (`..\L2…`) is wrapped in `<html><body>…</body></html>`. The clip skips the
/// wrap, as in Java.
///
/// An empty `html` stays empty: it stands for Java's never-set (null) html,
/// which goes out as an empty string.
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

/// What `SummonInfo` / `ExPetInfo` writes for one summon **as one viewer
/// sees it** — Java builds the packet per recipient (`new SummonInfo(this,
/// player, value)`), because attackability and the relation are the viewer's.
/// Gathered by `game_loop::servitor::summon_info_packet`.
pub struct SummonInfoView<'a> {
    pub object_id: i32,
    pub t: &'a NpcTemplate,
    pub pos: &'a crate::model::components::space::Position,
    pub vitals: &'a crate::model::components::stats::Vitals,
    pub speeds: &'a crate::model::components::stats::Speeds,
    pub combat: &'a crate::model::components::stats::CombatStats,
    /// `_title`: the owner's name while the owner is online.
    pub owner_name: &'a str,
    /// `Summon.getName()` for the `NAME` block: a pet's own name; a servitor
    /// (never named) the template's.
    pub name: &'a str,
    /// `_value`: 0 for `sendInfo` and the spawn broadcast, 1 for a status
    /// update (`updateAndBroadcastStatus(1)`).
    pub value: u8,
    /// `isShowSummonAnimation()` — only while the spawn broadcast goes out.
    pub show_summon_animation: bool,
    /// `isAutoAttackable(viewer)` — the owner's (`Summon.isAutoAttackable`).
    pub auto_attackable: bool,
    /// `getOwner().getRelation(viewer)`.
    pub relation: i32,
    /// `isInCombat()` — the summon's own attack stance; status bit 0x01.
    pub in_combat: bool,
    /// `isInsideZone(ZoneId.WATER)`: `SWIM_OR_FLY` with 1. (A summon is no
    /// `Npc`: a transform gives it no template, so it never flies.)
    pub in_water: bool,
    /// `getTransformationDisplayId()`: the `TRANSFORMATION` block when > 0.
    pub transformation_display_id: i32,
    /// `getPvpFlag()` / `getReputation()` / `getTeam()` — all the owner's.
    pub pvp_flag: u8,
    pub reputation: i32,
    pub team: u8,
    /// The owner's visible pledge, `[clanId, crestId, largeCrestId, allyId,
    /// allyCrestId]`; `None` when the owner has no clan.
    pub clan: Option<[i32; 5]>,
    /// `getWeapon()` / `getArmor()`: a pet's worn right hand and chest item
    /// ids; 0 for a servitor.
    pub weapon: i32,
    pub armor: i32,
    /// `getEffectList().getCurrentAbnormalVisualEffects()` client ids.
    pub abnormal_visuals: &'a [i16],
    /// `Summon.isPet()` — `ExPetInfo` rather than `SummonInfo`.
    pub pet: bool,
}

/// Port of `serverpackets/SummonInfo` (masked, same 37-bit `NpcInfoType`
/// format as [`npc_info`]) — a summon as seen by players **other than** its
/// owner. The owner gets `PetSummonInfo` (`PET_INFO`) instead, which is a flat
/// packet with the fed/lifetime bar.
///
/// With `pet` set it is `serverpackets/ExPetInfo` instead: Java's
/// `Summon.sendInfo` / `broadcastNpcInfo` / `updateAbnormalVisualEffects`
/// send that one for a pet. Its body is `SummonInfo`'s byte for byte (the two
/// Java classes differ only in the opcode, an owner null check and whether the
/// speed multipliers are read through `getStat()`), so only the header
/// changes: `0xFE` + `EX_PET_INFO` in place of `SUMMON_INFO`.
///
/// The differences from `npc_info` are all summon-specific:
/// * `TITLE` is always present and carries the **owner's name**, which is what
///   draws "Servitor of X" under the model;
/// * `PVP_FLAG` is always present (Java adds it unconditionally);
/// * `NAME` rides along when the template's display id differs from its own id
///   (Java also sets `_masks[2] |= 0x10` there, which is the `NAME` bit
///   itself, so the size is counted once);
/// * `SUMMONED` marks the spawn animation;
/// * reputation, team and the clan block are the owner's.
///
/// Java's `CLAN` block swaps the ally id and the ally crest (`_allyCrest =
/// getVisibleAllyId()`, `_allyId = getVisibleAllyCrestId()`); the port writes
/// them the right way round, as `CharInfo` and `NpcInfo` do. A summon in water
/// carries `SWIM_OR_FLY`; a transformed one the `TRANSFORMATION` block (a
/// transform never makes a summon fly, so `FLYING` is not written). The weapon glow reads the
/// **template's** `weaponEnchant` — Java's `SummonInfo` does not use the
/// random per-instance roll `NpcInfo` does.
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
    // Java's unconditional set for a summon.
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
    if vitals.max_hp > 0 {
        b.add(T::MaxHp);
    }
    if vitals.max_mp > 0 {
        b.add(T::MaxMp);
    }
    if vitals.cur_hp <= vitals.max_hp as f64 {
        b.add(T::CurrentHp);
    }
    if vitals.cur_mp <= vitals.max_mp as f64 {
        b.add(T::CurrentMp);
    }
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
    let mut status_mask = 0x08u8;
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
        super::ex(opcodes::EX_PET_INFO)
    } else {
        let mut w = PacketWriter::new();
        w.write_u8(opcodes::SUMMON_INFO);
        w
    };
    w.write_i32(object_id);
    w.write_u8(value); // 0=teleported 1=default 2=summoned
    w.write_i16(37); // mask_bits_37
    w.write_bytes(&b.mask_bytes);

    // Block 1.
    w.write_u8(b.init_size as u8);
    w.write_u8(auto_attackable as u8);
    w.write_i32(relation);
    w.write_string(owner_name);

    // Block 2.
    w.write_i16(b.block_size as i16);
    w.write_i32(t.display_id + 1_000_000);
    w.write_i32(pos.x);
    w.write_i32(pos.y);
    w.write_i32(pos.z);
    if b.contains(T::Heading) {
        w.write_i32(pos.heading);
    }
    if b.contains(T::AtkCastSpeed) {
        w.write_i32(combat.p_atk_spd);
        w.write_i32(combat.m_atk_spd);
    }
    if b.contains(T::SpeedMultiplier) {
        // `getMovementSpeedMultiplier()` / `getAttackSpeedMultiplier()`.
        w.write_f32(speeds.client_move_multiplier() as f32);
        w.write_f32(combat.client_atk_speed_multiplier() as f32);
    }
    if b.contains(T::Equipped) {
        w.write_i32(weapon);
        w.write_i32(armor);
        w.write_i32(0);
    }
    w.write_u8(u8::from(!vitals.dead)); // STOP_MODE
    w.write_u8(speeds.running as u8); // MOVE_MODE
    if b.contains(T::SwimOrFly) {
        w.write_u8(1); // `isInsideZone(WATER) ? 1 : isFlying() ? 2 : 0`
    }
    if b.contains(T::Team) {
        w.write_u8(team);
    }
    if b.contains(T::Enchant) {
        w.write_i32(t.weapon_enchant);
    }
    w.write_i32(0); // PET_EVOLUTION_ID
    if b.contains(T::Transformation) {
        w.write_i32(transformation_display_id);
    }
    if b.contains(T::CurrentHp) {
        w.write_i32(vitals.cur_hp as i32);
    }
    if b.contains(T::CurrentMp) {
        w.write_i32(vitals.cur_mp as i32);
    }
    if b.contains(T::MaxHp) {
        w.write_i32(vitals.max_hp);
    }
    if b.contains(T::MaxMp) {
        w.write_i32(vitals.max_mp);
    }
    if b.contains(T::Summoned) {
        w.write_u8(2); // "do some animation on spawn"
    }
    if b.contains(T::Name) {
        w.write_string(name);
    }
    w.write_u8(pvp_flag); // PVP_FLAG
    if b.contains(T::Reputation) {
        w.write_i32(reputation);
    }
    if let Some(clan) = clan {
        for value in clan {
            w.write_i32(value);
        }
    }
    w.write_u8(status_mask); // VISUAL_STATE
    if b.contains(T::Abnormals) {
        w.write_i16(abnormal_visuals.len() as i16);
        for &id in abnormal_visuals {
            w.write_i16(id);
        }
    }
    w.into_bytes()
}

/// Port of `serverpackets/SetSummonRemainTime` — refreshes the summon's
/// remaining-lifetime bar. Sent on every upkeep tick.
pub fn set_summon_remain_time(max_time: i32, remaining: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::SET_SUMMON_REMAIN_TIME);
    w.write_i32(max_time);
    w.write_i32(remaining);
    w.into_bytes()
}

/// `serverpackets/PetDelete` (0xB7) — `Summon.unSummon` / `deleteMe` tell the
/// owner's client to close the pet/servitor status window.
pub fn pet_delete(summon_type: i32, object_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::PET_DELETE);
    w.write_i32(summon_type);
    w.write_i32(object_id);
    w.into_bytes()
}

/// `serverpackets/PetStatusShow` (0xB1) — `PetClick` / `SummonClick` open the
/// summon's status window when its owner clicks it while it is the target.
pub fn pet_status_show(summon_type: i32, object_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::PET_STATUS_SHOW);
    w.write_i32(summon_type);
    w.write_i32(object_id);
    w.into_bytes()
}

/// What `PetStatusUpdate` writes, gathered by `game_loop::servitor`.
#[derive(Debug, Clone)]
pub struct PetStatusView {
    pub summon_type: i32,
    pub object_id: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    /// `Summon.getTitle()` — the owner's name.
    pub title: String,
    /// A pet's food pair; a servitor's remaining / full lifetime.
    pub cur_fed: i32,
    pub max_fed: i32,
    pub cur_hp: i32,
    pub max_hp: i32,
    pub cur_mp: i32,
    pub max_mp: i32,
    pub level: i32,
    pub exp: i64,
    /// `getExpForThisLevel()` / `getExpForNextLevel()`.
    pub exp_this_level: i64,
    pub exp_next_level: i64,
}

/// `serverpackets/PetStatusUpdate` (0xB6) — the owner's status window, sent
/// with every `PetSummonInfo` by `Summon.updateAndBroadcastStatus`.
pub fn pet_status_update(v: &PetStatusView) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::PET_STATUS_UPDATE);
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
    w.write_i32(1); // Java: "TODO: Find me!"
    w.into_bytes()
}

/// The body `ExPartyPetWindowAdd` and `ExPartyPetWindowUpdate` share.
#[allow(clippy::too_many_arguments)]
fn ex_party_pet_window(
    sub: i16,
    object_id: i32,
    display_id: i32,
    summon_type: u8,
    owner_object_id: i32,
    cur_hp: i32,
    max_hp: i32,
    cur_mp: i32,
    max_mp: i32,
) -> Vec<u8> {
    let mut w = super::ex(sub);
    w.write_i32(object_id);
    w.write_i32(display_id + 1_000_000);
    w.write_u8(summon_type);
    w.write_i32(owner_object_id);
    w.write_i32(cur_hp);
    w.write_i32(max_hp);
    w.write_i32(cur_mp);
    w.write_i32(max_mp);
    w.into_bytes()
}

/// `serverpackets/ExPartyPetWindowAdd` (0xFE:0x18) — a party member's summon
/// appears in the others' party window.
#[allow(clippy::too_many_arguments)]
pub fn ex_party_pet_window_add(
    object_id: i32,
    display_id: i32,
    summon_type: u8,
    owner_object_id: i32,
    cur_hp: i32,
    max_hp: i32,
    cur_mp: i32,
    max_mp: i32,
) -> Vec<u8> {
    ex_party_pet_window(
        opcodes::EX_PARTY_PET_WINDOW_ADD,
        object_id,
        display_id,
        summon_type,
        owner_object_id,
        cur_hp,
        max_hp,
        cur_mp,
        max_mp,
    )
}

/// `serverpackets/ExPartyPetWindowUpdate` (0xFE:0x19) — its bars changed.
#[allow(clippy::too_many_arguments)]
pub fn ex_party_pet_window_update(
    object_id: i32,
    display_id: i32,
    summon_type: u8,
    owner_object_id: i32,
    cur_hp: i32,
    max_hp: i32,
    cur_mp: i32,
    max_mp: i32,
) -> Vec<u8> {
    ex_party_pet_window(
        opcodes::EX_PARTY_PET_WINDOW_UPDATE,
        object_id,
        display_id,
        summon_type,
        owner_object_id,
        cur_hp,
        max_hp,
        cur_mp,
        max_mp,
    )
}

/// `serverpackets/ExPartyPetWindowDelete` (0xFE:0x6B) — it is gone.
pub fn ex_party_pet_window_delete(
    object_id: i32,
    summon_type: u8,
    owner_object_id: i32,
) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_PARTY_PET_WINDOW_DELETE);
    w.write_i32(object_id);
    w.write_u8(summon_type);
    w.write_i32(owner_object_id);
    w.into_bytes()
}

/// `PetItemList` (0xB3) — the contents of the pet's own inventory.
///
/// Just a count and the standard item entries; unlike the player's
/// `ItemList` (0x11) there is no "open window" flag or trailing block. A
/// piece the pet wears is written equipped (`ItemInfo`'s `isEquipped()`).
/// `owner` is the pet owner's [`OwnerRows`] (see `conditions::pet_owner_rows`).
///
/// [`OwnerRows`]: crate::network::enter_world::OwnerRows
pub fn pet_item_list(
    inventory: &crate::model::inventory::Inventory,
    data: &crate::data::GameData,
    owner: &crate::network::enter_world::OwnerRows,
) -> Vec<u8> {
    let entries: Vec<_> = crate::network::enter_world::templated_items(inventory, data).collect();

    let mut w = PacketWriter::new();
    w.write_u8(0xB3);
    w.write_i16(entries.len() as i16);
    for (item, template) in &entries {
        let equipped = inventory.paperdoll_slot_of(item.object_id).is_some();
        crate::network::enter_world::write_item_row(&mut w, item, template, equipped, owner);
    }
    w.into_bytes()
}

/// `SpecialCamera` (0xD6) — the cinematic camera, used by the grand-boss
/// entry sequences (Valakas 19 times, Antharas 7).
///
/// **`range` is accepted and dropped.** Java's canonical constructor takes it,
/// stores every other parameter, and never assigns it — the wire carries eleven
/// ints and `range` is not one of them. It is kept in the signature so call
/// sites transcribe the Java argument list literally rather than silently
/// shifting every following parameter by one.
///
/// Java also ships an 11-arg overload, used by `LastImperialTomb` and Beleth,
/// whose callers write the wire's own order without a `range`; it passes them
/// on one place off (F232). Those two leave `range` at 0 here.
#[allow(clippy::too_many_arguments)]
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
    let mut w = PacketWriter::new();
    w.write_u8(0xD6);
    w.write_i32(object_id);
    w.write_i32(force);
    w.write_i32(angle1);
    w.write_i32(angle2);
    w.write_i32(time);
    w.write_i32(duration);
    w.write_i32(rel_yaw);
    w.write_i32(rel_pitch);
    w.write_i32(is_wide);
    w.write_i32(rel_angle);
    w.write_i32(unk);
    w.into_bytes()
}

/// Port of `serverpackets/NicknameChanged` — `object_id`'s title is now
/// `title`. Broadcast beside a `UserInfo` so onlookers redraw the plate
/// without a full re-spawn.
pub fn nickname_changed(object_id: i32, title: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::NICK_NAME_CHANGED);
    w.write_i32(object_id);
    w.write_string(title);
    w.into_bytes()
}

/// Port of `serverpackets/ShopPreviewInfo` — the "try on" outfit.
///
/// `slots` is the previewed item id per paperdoll slot; anything absent is 0
/// (the client draws what the character actually wears there).
///
/// The wire layout is Java's, quirks included: it leads with
/// `PAPERDOLL_TOTALSLOTS` (**37**) but then writes only **19** ints, and the
/// right hand is written **twice** — at the r-hand position and again where a
/// second weapon slot would go. Neither is a transcription slip; the client
/// reads a fixed 19 and this is the order it reads them in.
pub fn shop_preview_info(slots: &std::collections::HashMap<PaperdollSlot, i32>) -> Vec<u8> {
    use PaperdollSlot as P;
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::SHOP_PREVIEW_INFO);
    w.write_i32(crate::model::inventory::PAPERDOLL_TOTAL_SLOTS as i32); // not the count that follows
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
        P::RHand, // written twice, as Java does
        P::Hair,
        P::Hair2,
        P::RBracelet,
        P::LBracelet,
    ] {
        w.write_i32(at(slot));
    }
    w.into_bytes()
}

/// `ExRequestChangeNicknameColor`: open the title-color dialog for an item.
pub fn ex_change_nickname_ncolor(item_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_CHANGE_NICKNAME_NCOLOR);
    w.write_i32(item_id);
    w.into_bytes()
}

/// `ExRaidBossSpawnInfo`: the ids of the asked bosses that are alive.
pub fn ex_raid_boss_spawn_info(ids: &[i32]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_RAID_BOSS_SPAWN_INFO);
    w.write_i32(ids.len() as i32);
    for id in ids {
        w.write_i32(*id);
    }
    w.into_bytes()
}

/// `ExGetCrystalizingEstimation`: what crystallizing an item may yield.
pub fn ex_get_crystalizing_estimation(
    items: &[crate::data::item_crystallization::ChanceItem],
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_GET_CRYSTALIZING_ESTIMATION);
    w.write_i32(items.len() as i32);
    for i in items {
        w.write_i32(i.id);
        w.write_i64(i.count);
        w.write_f64(i.chance);
    }
    w.into_bytes()
}

/// `ExGetPremiumItemList`: the Dimensional Merchant's waiting items.
pub fn ex_get_premium_item_list(
    items: &std::collections::BTreeMap<i32, crate::model::components::social::PremiumItem>,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_GET_PREMIUM_ITEM_LIST);
    w.write_i32(items.len() as i32);
    for (num, item) in items {
        w.write_i64(i64::from(*num));
        w.write_i32(item.item_id);
        w.write_i64(item.count);
        w.write_i32(0);
        w.write_string(&item.sender);
    }
    w.into_bytes()
}

/// `ExNotifyPremiumItem`: the login notice that Dimensional Merchant items
/// are waiting. Header only.
pub fn ex_notify_premium_item() -> Vec<u8> {
    super::ex(opcodes::EX_NOTIFY_PREMIUM_ITEM).into_bytes()
}

/// `ServerObjectInfo` (0x92): how a player is shown an NPC whose run speed is
/// 0, in place of `NpcInfo`. Per viewer: `attackable` is
/// `npc.isAutoAttackable(viewer)`, which also gates the HP pair. `collision`
/// is the NPC's current `(radius, height)`.
pub fn server_object_info(
    v: &crate::model::npc::NpcView,
    t: &NpcTemplate,
    attackable: bool,
    collision: (f64, f64),
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::SERVER_OBJECT_INFO);
    w.write_i32(v.npc.object_id);
    w.write_i32(t.display_id + 1_000_000);
    w.write_string(if t.server_side_name { &t.name } else { "" });
    w.write_i32(i32::from(attackable));
    w.write_i32(v.pos.x);
    w.write_i32(v.pos.y);
    w.write_i32(v.pos.z);
    w.write_i32(v.pos.heading);
    w.write_f64(1.0); // movement multiplier
    w.write_f64(1.0); // attack speed multiplier
    w.write_f64(collision.0);
    w.write_f64(collision.1);
    w.write_i32(if attackable {
        v.vitals.cur_hp as i32
    } else {
        0
    });
    w.write_i32(if attackable { v.vitals.max_hp } else { 0 });
    w.write_i32(1); // object type
    w.write_i32(0); // special effects
    w.into_bytes()
}

/// `NpcInfoAbnormalVisualEffect` (0x4B): an NPC's abnormal visual effects
/// alone, sent when they change (`Npc.updateAbnormalVisualEffects`).
pub fn npc_info_abnormal_visual_effect(
    object_id: i32,
    transformation_display_id: i32,
    abnormal_visuals: &[i16],
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::NPC_INFO_ABNORMAL_VISUAL_EFFECT);
    w.write_i32(object_id);
    w.write_i32(transformation_display_id);
    w.write_i16(abnormal_visuals.len() as i16);
    for &id in abnormal_visuals {
        w.write_i16(id);
    }
    w.into_bytes()
}

#[cfg(test)]
mod tests {
    use commons::network::PacketWriter;

    /// `NpcInfo` byte layout, hand-computed against the Java constructor +
    /// `writeImpl` (no client capture available for NPCs yet, unlike the
    /// UserInfo test — the mask math is shared with that byte-verified path).
    #[test]
    fn npc_info_layout_matches_java() {
        let mut t = crate::data::npc_data::default_template(30001);
        t.name = "Gina".into();
        t.server_side_name = true;
        t.level = 5;
        t.base_hp_max = 100.0;
        t.base_mp_max = 50.0;
        // Defaults keep: p_atk_spd 300, m_atk_spd 333, run 120, rhand/lhand 0,
        // targetable + show_name true (→ status mask 0x0C), type Folk.
        let (npc, (mut pos, _region, vitals, speeds, _collision, _attack, _ai, _aggro, _buffs)) =
            crate::model::npc::Npc::for_test(0x4000_0001, 30001, 100, 200, -300, 100, 50);
        pos.heading = 4000;
        let v = crate::model::npc::NpcView {
            npc: &npc,
            pos: &pos,
            vitals: &vitals,
            speeds: &speeds,
            untargetable: false,
            in_combat: false,
            invisible: false,
            in_water: false,
            team: 0,
            pacified: false,
            combat: None,
        };

        let mut w = PacketWriter::new();
        w.write_u8(0x0C); // NPC_INFO
        w.write_i32(0x4000_0001);
        w.write_u8(0); // no summon animation
        w.write_i16(37);
        // Components: Id, Attackable, Relations, Name, Position, Heading,
        // AtkCastSpeed | SpeedMultiplier, StopMode, MoveMode (+ pre-set
        // 0x0C/0x0D) | PetEvolutionId (+ pre-set 0x14/0x15) | CurrentHp,
        // CurrentMp, MaxHp, MaxMp | VisualState(37).
        w.write_bytes(&[0xFD, 0xBC, 0x1C, 0xF0, 0x04]);
        w.write_u8(5); // init size: attackable(1) + relations(4)
        w.write_u8(0); // Folk is not in the Attackable subtree
        w.write_i32(0); // relations
        w.write_i16(69); // block 2 size
        w.write_i32(1_030_001); // display id + 1000000
        w.write_i32(100);
        w.write_i32(200);
        w.write_i32(-300);
        w.write_i32(4000); // heading
        w.write_i32(300); // p atk spd
        w.write_i32(333); // m atk spd
        w.write_f32(1.0); // movement multiplier
        w.write_f32(1.0); // attack speed multiplier
        w.write_u8(1); // stop mode: alive
        w.write_u8(0); // move mode: walking
        w.write_i32(0); // pet evolution id
        w.write_i32(100); // cur hp
        w.write_i32(50); // cur mp
        w.write_i32(100); // max hp
        w.write_i32(50); // max mp
        w.write_string("Gina");
        w.write_u8(0x0C); // visual state: targetable | show name
        let expected = w.into_bytes();

        assert_eq!(
            super::npc_info(
                &v,
                &t,
                &crate::config::NpcConfig::default(),
                &crate::config::ChampionConfig::default(),
                &[],
                None
            ),
            expected
        );
    }

    /// Whoever arrives late must see a corpse lying and a fighter fighting.
    #[test]
    fn npc_info_says_dead_and_in_combat() {
        let t = crate::data::npc_data::default_template(30001);
        let (npc, (pos, _region, mut vitals, speeds, _collision, _attack, _ai, _aggro, _buffs)) =
            crate::model::npc::Npc::for_test(0x4000_0001, 30001, 100, 200, -300, 100, 50);
        let info = |vitals: &crate::model::components::stats::Vitals, in_combat| {
            super::npc_info(
                &crate::model::npc::NpcView {
                    npc: &npc,
                    pos: &pos,
                    vitals,
                    speeds: &speeds,
                    untargetable: false,
                    in_combat,
                    invisible: false,
                    in_water: false,
                    team: 0,
                    pacified: false,
                    combat: None,
                },
                &t,
                &crate::config::NpcConfig::default(),
                &crate::config::ChampionConfig::default(),
                &[],
                None,
            )
        };
        let alive = info(&vitals, false);
        assert_eq!(*info(&vitals, true).last().unwrap(), 0x0D);
        vitals.dead = true;
        let dead = info(&vitals, false);
        assert_eq!(
            (*alive.last().unwrap(), *dead.last().unwrap()),
            (0x0C, 0x0E)
        );
        // The stop mode is the one other byte that says it.
        let differ = alive.iter().zip(&dead).filter(|(a, b)| a != b).count();
        assert_eq!(differ, 2);
    }

    /// A `<status flying>` template (Holiday Sled 105 and 54 more) raises
    /// Java's SWIM_OR_FLY (component 0x0E: byte 1, 0x02) and FLYING (0x11:
    /// byte 2, 0x40) and writes their 1 + 4 bytes; nothing else changes.
    #[test]
    fn npc_info_carries_the_flying_state() {
        let mut t = crate::data::npc_data::default_template(30001);
        let (npc, (pos, _region, vitals, speeds, _collision, _attack, _ai, _aggro, _buffs)) =
            crate::model::npc::Npc::for_test(0x4000_0001, 30001, 100, 200, -300, 100, 50);
        let mut info = |flying| {
            t.flying = flying;
            super::npc_info(
                &crate::model::npc::NpcView {
                    npc: &npc,
                    pos: &pos,
                    vitals: &vitals,
                    speeds: &speeds,
                    untargetable: false,
                    in_combat: false,
                    invisible: false,
                    in_water: false,
                    team: 0,
                    pacified: false,
                    combat: None,
                },
                &t,
                &crate::config::NpcConfig::default(),
                &crate::config::ChampionConfig::default(),
                &[],
                None,
            )
        };
        let grounded = info(false);
        let flying = info(true);
        assert_eq!(flying.len(), grounded.len() + 5);
        assert_eq!((grounded[9] & 0x02, grounded[10] & 0x40), (0, 0));
        assert_eq!(
            (flying[9], flying[10]),
            (grounded[9] | 0x02, grounded[10] | 0x40)
        );
    }

    /// `EnableRandomEnchantEffect`: an NPC whose weapon glows adds Java's
    /// `ENCHANT` block (component 0x10 → high bit of mask byte 2) and writes
    /// the level between `MOVE_MODE` and `PET_EVOLUTION_ID`. Same NPC as
    /// [`npc_info_layout_matches_java`], so the diff is only the glow.
    #[test]
    fn npc_info_carries_the_weapon_enchant_glow() {
        let mut t = crate::data::npc_data::default_template(30001);
        t.name = "Gina".into();
        t.server_side_name = true;
        t.level = 5;
        t.base_hp_max = 100.0;
        t.base_mp_max = 50.0;
        let (mut npc, (mut pos, _region, vitals, speeds, _collision, _attack, _ai, _aggro, _buffs)) =
            crate::model::npc::Npc::for_test(0x4000_0001, 30001, 100, 200, -300, 100, 50);
        pos.heading = 4000;
        npc.enchant_effect = 12;
        let v = crate::model::npc::NpcView {
            npc: &npc,
            pos: &pos,
            vitals: &vitals,
            speeds: &speeds,
            untargetable: false,
            in_combat: false,
            invisible: false,
            in_water: false,
            team: 0,
            pacified: false,
            combat: None,
        };

        let mut w = PacketWriter::new();
        w.write_u8(0x0C); // NPC_INFO
        w.write_i32(0x4000_0001);
        w.write_u8(0);
        w.write_i16(37);
        // Byte 2 gains 0x80 over the no-glow layout: ENCHANT is component
        // 0x10, i.e. bit 0 of byte 2, and the mask order is reversed.
        w.write_bytes(&[0xFD, 0xBC, 0x9C, 0xF0, 0x04]);
        w.write_u8(5);
        w.write_u8(0);
        w.write_i32(0);
        w.write_i16(73); // block 2 size: 69 + the 4-byte ENCHANT block
        w.write_i32(1_030_001);
        w.write_i32(100);
        w.write_i32(200);
        w.write_i32(-300);
        w.write_i32(4000);
        w.write_i32(300);
        w.write_i32(333);
        w.write_f32(1.0);
        w.write_f32(1.0);
        w.write_u8(1); // stop mode
        w.write_u8(0); // move mode
        w.write_i32(12); // ENCHANT — before pet evolution id, like Java
        w.write_i32(0); // pet evolution id
        w.write_i32(100);
        w.write_i32(50);
        w.write_i32(100);
        w.write_i32(50);
        w.write_string("Gina");
        w.write_u8(0x0C);
        let expected = w.into_bytes();

        assert_eq!(
            super::npc_info(
                &v,
                &t,
                &crate::config::NpcConfig::default(),
                &crate::config::ChampionConfig::default(),
                &[],
                None
            ),
            expected
        );
    }

    /// `Creature.getTitle()` monster branch, per config combination.
    #[test]
    fn npc_title_level_and_aggression_flags() {
        let mut t = crate::data::npc_data::default_template(20001);
        t.type_name = "Monster".into();
        t.level = 20;
        t.is_aggressive = true;
        t.clans = vec!["ORC_CLAN".into()];
        t.clan_help_range = 300;

        let mut cfg = crate::config::NpcConfig::default();
        assert_eq!(super::npc_title(&t, &t.title, &cfg, None, false), ""); // both off → template title
        cfg.show_npc_level = true;
        cfg.show_npc_aggression = true;
        assert_eq!(
            super::npc_title(&t, &t.title, &cfg, None, false),
            "Lv 20 [A][G]"
        );

        t.is_aggressive = false;
        t.clan_help_range = 0;
        // Java writes the separator space even when no flag follows.
        assert_eq!(super::npc_title(&t, &t.title, &cfg, None, false), "Lv 20 ");

        cfg.show_npc_level = false;
        t.is_aggressive = true;
        t.title = "Raid Fighter".into();
        assert_eq!(
            super::npc_title(&t, &t.title, &cfg, None, false),
            "[A] Raid Fighter"
        );
        // A per-instance `setTitle` replaces `_title`, and `getTitle()` still
        // decorates it.
        assert_eq!(
            super::npc_title(&t, "Kaira", &cfg, None, false),
            "[A] Kaira"
        );

        // Non-monsters keep their template title untouched.
        t.type_name = "Folk".into();
        assert_eq!(
            super::npc_title(&t, &t.title, &cfg, None, false),
            "Raid Fighter"
        );
    }
    /// `NpcInfo` reports the **live** attack/cast speeds (`getStat()`) and
    /// the two animation multipliers — a hasted mob swings at its real
    /// cadence; the template base was sent before. Same NPC as
    /// [`npc_info_layout_matches_java`], whose offsets these are.
    #[test]
    fn npc_info_reports_live_speeds_and_multipliers() {
        let mut t = crate::data::npc_data::default_template(30001);
        t.name = "Gina".into();
        t.server_side_name = true;
        t.base_hp_max = 100.0;
        t.base_mp_max = 50.0;
        let (npc, (mut pos, _region, vitals, mut speeds, _collision, _attack, _ai, _aggro, _buffs)) =
            crate::model::npc::Npc::for_test(0x4000_0001, 30001, 100, 200, -300, 100, 50);
        pos.heading = 4000;
        // Walking at 90 against a 60 base: legs at 1.5×.
        speeds.walk_spd = 90.0;
        let combat = crate::model::components::stats::CombatStats {
            p_atk_spd: 666,
            m_atk_spd: 500,
            ..Default::default()
        };
        let pkt = super::npc_info(
            &crate::model::npc::NpcView {
                npc: &npc,
                pos: &pos,
                vitals: &vitals,
                speeds: &speeds,
                untargetable: false,
                in_combat: false,
                invisible: false,
                in_water: false,
                team: 0,
                pacified: false,
                combat: Some(&combat),
            },
            &t,
            &crate::config::NpcConfig::default(),
            &crate::config::ChampionConfig::default(),
            &[],
            None,
        );
        let int = |at: usize| i32::from_le_bytes(pkt[at..at + 4].try_into().unwrap());
        let float = |at: usize| f32::from_le_bytes(pkt[at..at + 4].try_into().unwrap());
        assert_eq!((int(41), int(45)), (666, 500), "p/m atk spd");
        assert_eq!(float(49), 1.5, "movement multiplier");
        assert_eq!(
            float(53),
            (666.0f64 / 333.0) as f32,
            "attack speed multiplier"
        );
    }

    /// The NAME/TITLE block sizes count characters the way Java's
    /// `String.length()` does — UTF-16 units — not UTF-8 bytes: a Cyrillic
    /// name sizes block 2 exactly like a Latin one of the same length.
    #[test]
    fn npc_info_sizes_names_in_utf16_units() {
        let mut t = crate::data::npc_data::default_template(30001);
        t.server_side_name = true;
        let (npc, (pos, _region, vitals, speeds, _collision, _attack, _ai, _aggro, _buffs)) =
            crate::model::npc::Npc::for_test(0x4000_0001, 30001, 100, 200, -300, 100, 50);
        let mut block2 = |name: &str| {
            t.name = name.into();
            let pkt = super::npc_info(
                &crate::model::npc::NpcView {
                    npc: &npc,
                    pos: &pos,
                    vitals: &vitals,
                    speeds: &speeds,
                    untargetable: false,
                    in_combat: false,
                    invisible: false,
                    in_water: false,
                    team: 0,
                    pacified: false,
                    combat: None,
                },
                &t,
                &crate::config::NpcConfig::default(),
                &crate::config::ChampionConfig::default(),
                &[],
                None,
            );
            // Header 13 bytes, then block 1 (size byte + 5), then block 2's size.
            i16::from_le_bytes(pkt[19..21].try_into().unwrap())
        };
        assert_eq!(block2("Ги"), block2("Gi"));
    }
    /// `SummonInfo` as one viewer sees it: attackability and relation in
    /// block 1, then the owner's pvp flag, reputation and pledge, the
    /// summon's own combat bit and its abnormal visuals at the tail —
    /// Java's write order (PVP_FLAG, REPUTATION, CLAN, VISUAL_STATE,
    /// ABNORMALS). The pledge is written ally id before ally crest, the order
    /// Java's swapped fields meant.
    #[test]
    fn summon_info_carries_the_viewer_and_owner_state() {
        let t = crate::data::npc_data::default_template(30001);
        let (_npc, (pos, _region, vitals, speeds, _collision, _attack, _ai, _aggro, _buffs)) =
            crate::model::npc::Npc::for_test(0x4000_0002, 30001, 100, 200, -300, 100, 50);
        let combat = crate::model::components::stats::CombatStats::default();
        let pkt = super::summon_info(&super::SummonInfoView {
            object_id: 0x4000_0002,
            t: &t,
            pos: &pos,
            vitals: &vitals,
            speeds: &speeds,
            combat: &combat,
            owner_name: "Owner",
            name: "Pet",
            value: 1,
            show_summon_animation: false,
            auto_attackable: true,
            relation: 0x80,
            in_combat: true,
            in_water: false,
            transformation_display_id: 0,
            pvp_flag: 1,
            reputation: -720,
            team: 0,
            clan: Some([11, 12, 13, 14, 15]),
            weapon: 0,
            armor: 0,
            abnormal_visuals: &[21],
            pet: false,
        });
        assert_eq!(pkt[0], super::opcodes::SUMMON_INFO);
        assert_eq!(pkt[5], 1, "value: a status update");
        assert_eq!(pkt[14], 1, "auto-attackable by this viewer");
        assert_eq!(i32::from_le_bytes(pkt[15..19].try_into().unwrap()), 0x80);

        let mut tail = PacketWriter::new();
        tail.write_u8(1); // PVP_FLAG — the owner's
        tail.write_i32(-720); // REPUTATION — the owner's
        for v in [11, 12, 13, 14, 15] {
            tail.write_i32(v); // CLAN: id, crest, large crest, ally id, ally crest
        }
        tail.write_u8(0x08 | 0x04 | 0x01); // VISUAL_STATE: always | targetable | in combat
        tail.write_i16(1); // ABNORMALS
        tail.write_i16(21);
        let tail = tail.into_bytes();
        assert_eq!(pkt[pkt.len() - tail.len()..], tail[..]);
    }

    /// A pet's worn weapon and chest ride in the EQUIPPED block (`Pet.getWeapon`
    /// / `getArmor`), after the speed multipliers.
    #[test]
    fn summon_info_shows_a_pets_equipment() {
        let t = crate::data::npc_data::default_template(30001);
        let (_npc, (pos, _region, vitals, speeds, _collision, _attack, _ai, _aggro, _buffs)) =
            crate::model::npc::Npc::for_test(0x4000_0002, 30001, 100, 200, -300, 100, 50);
        let combat = crate::model::components::stats::CombatStats::default();
        let view = |weapon, armor| super::SummonInfoView {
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
            weapon,
            armor,
            abnormal_visuals: &[],
            pet: true,
        };
        let bare = super::summon_info(&view(0, 0));
        let geared = super::summon_info(&view(6644, 6646));
        assert_eq!(geared.len(), bare.len() + 12, "the 3-int EQUIPPED block");
        let mut eq = PacketWriter::new();
        eq.write_i32(6644);
        eq.write_i32(6646);
        eq.write_i32(0);
        let eq = eq.into_bytes();
        assert!(
            geared.windows(12).any(|w| w == eq.as_slice()),
            "weapon, armor, 0"
        );
    }
}
