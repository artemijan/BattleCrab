use commons::number::ToNumber;
use quick_xml::events::Event;
use std::collections::HashMap;
use tracing::info;

use super::spawn_data::Territory;
use crate::xml;
use crate::xml::{attr_i32, attr_str};

pub const ZONE_SHIFT: i32 = 15;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
pub enum ZoneKind {
    Peace,
    Water,
    NoRestart,
    NoLanding,
    #[strum(serialize = "Arena")]
    Pvp,
    Siege,
    Effect,
    Damage,
    Swamp,
    Script,
    Fishing,
    ClanHall,
    DerbyTrack,
    Jail,
    Hq,
    Tax,
    ResidenceTeleport,
    Castle,
    Fort,
    Condition,
    /// Its regen bonus is added before the sitting multiplier.
    MotherTree,
    NoStore,
    NoSummonFriend,
    /// Permits untransforming; [`ZoneKind::NoLanding`] is a different gate that
    /// refuses dismounting.
    Landing,
    Sayune,
    BalthusKnight,
    Teleport,
    #[strum(serialize = "NoPvP")]
    NoPvp,
}

impl ZoneKind {
    #[must_use]
    #[expect(
        clippy::match_same_arms,
        reason = "one row per zone kind, each with why it has no bit"
    )]
    pub fn bit(self) -> u8 {
        match self {
            ZoneKind::Peace => 1,
            ZoneKind::Water => 2,
            ZoneKind::NoRestart => 4,
            ZoneKind::Pvp => 8,
            ZoneKind::Siege => 16,
            // Nothing reads this bit; it keeps the membership mask complete so
            // enter/exit diffs work.
            ZoneKind::Effect => 32,
            ZoneKind::Damage => 64,
            ZoneKind::Script => 0,
            ZoneKind::Swamp => 128,
            ZoneKind::Fishing | ZoneKind::BalthusKnight => 0,
            ZoneKind::NoLanding => 0,
            // The `u8` mask is full: these kinds are queried by geometry and
            // claim no bit.
            ZoneKind::MotherTree
            | ZoneKind::NoStore
            | ZoneKind::NoSummonFriend
            | ZoneKind::Landing => 0,
            ZoneKind::ClanHall => 0,
            ZoneKind::DerbyTrack => 0,
            ZoneKind::Jail => 0,
            ZoneKind::ResidenceTeleport => 0,
            ZoneKind::Hq => 0,
            ZoneKind::Tax => 0,
            ZoneKind::Castle => 0,
            ZoneKind::Fort => 0,
            ZoneKind::Condition => 0,
            // The Sayune flag is set only for a player who qualified on entry,
            // so it lives on `ZoneFlags::sayune`, not in this mask.
            ZoneKind::Sayune => 0,
            ZoneKind::Teleport => 0,
            ZoneKind::NoPvp => 0,
        }
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Zone {
    /// 0 when the file omits it.
    pub id: i32,
    pub name: String,
    pub kind: ZoneKind,
    pub territory: Territory,
    /// 0 when the zone names no castle.
    pub castle_id: i32,
    pub clan_hall_id: i32,
    pub effect: Option<EffectZoneParams>,
    pub damage: Option<DamageZoneParams>,
    pub swamp: Option<SwampZoneParams>,
    pub condition: Option<ConditionZoneParams>,
    pub mother_tree: Option<MotherTreeParams>,
    /// -1 when unset.
    pub sayune_map_id: i32,
    /// The Sayune zone is shut until a script opens it in its instance.
    pub sayune_shut: bool,
    pub teleport: Option<TeleportZoneParams>,
    pub rules: ZoneRules,
}

/// `check_affected` is set by any `<stat>` the kind does not handle itself, and
/// always for effect and damage zones. Only then does the zone filter whom it
/// affects, and it then affects nobody in an instance unless `instanceId` names
/// that instance's template.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ZoneRules {
    pub check_affected: bool,
    /// 0 = the open world.
    pub instance_template_id: i32,
    /// Empty means any race.
    pub races: Vec<i32>,
    pub min_level: i32,
    pub max_level: i32,
    pub disabled: bool,
    pub no_store: bool,
    pub restart_time_ms: i64,
    pub restart_allowed_time_ms: i64,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct TeleportZoneParams {
    pub to: (i32, i32, i32),
    /// 0 = the open world.
    pub template_id: i32,
}

#[derive(Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
pub struct MotherTreeParams {
    pub hp_regen_bonus: i32,
    pub mp_regen_bonus: i32,
    /// 0 when the zone declares none.
    pub enter_msg_id: i32,
    pub leave_msg_id: i32,
}

#[derive(Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
pub struct ConditionZoneParams {
    pub no_item_drop: bool,
    pub no_bookmark: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DamageZoneParams {
    pub hp_per_tick: i32,
    pub mp_per_tick: i32,
    /// In ms.
    pub initial_delay: i32,
    /// In ms.
    pub reuse: i32,
    pub enabled: bool,
    /// A castle trap: live only while that castle's siege runs, and never
    /// against its defenders.
    pub castle_id: i32,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SwampZoneParams {
    pub move_bonus: f64,
    pub enabled: bool,
    pub castle_id: i32,
    /// 0 for none.
    pub event_id: i32,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one field per boolean `<stat>` of an `EffectZone`"
)]
pub struct EffectZoneParams {
    /// All cast together.
    pub skills: Vec<(i32, i32)>,
    /// Rolled once per creature per tick, not per skill.
    pub chance: i32,
    /// In ms.
    pub initial_delay: i32,
    /// In ms.
    pub reuse: i32,
    pub enabled: bool,
    /// False for `targetClass="Npc"` zones, which therefore cast on nobody.
    pub casts_on_players: bool,
    pub remove_effects_on_exit: bool,
    pub show_danger_icon: bool,
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct ZoneData {
    pub zones: Vec<Zone>,
    /// Zone-grid cell -> indices into `zones`.
    grid: rustc_hash::FxHashMap<(i32, i32), Vec<u32>>,
    residence_teleport_spawns: rustc_hash::FxHashMap<i32, Vec<(i32, i32, i32)>>,
}

impl ZoneData {
    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(file_path: &str) -> Self {
        let mut zones = Vec::new();
        let mut residence_teleport_spawns = rustc_hash::FxHashMap::default();
        for (file, kind) in [
            ("peace.xml", ZoneKind::Peace),
            ("water.xml", ZoneKind::Water),
            ("fishing.xml", ZoneKind::Fishing),
            ("no_restart.xml", ZoneKind::NoRestart),
            ("no_landing.xml", ZoneKind::NoLanding),
            ("pvp.xml", ZoneKind::Pvp),
            ("castle_siege.xml", ZoneKind::Siege),
            ("fortress_siege.xml", ZoneKind::Siege),
            ("effect.xml", ZoneKind::Effect),
            ("cleft.xml", ZoneKind::Effect),
            ("devil_isle.xml", ZoneKind::Effect),
            ("plains_of_the_lizardmen.xml", ZoneKind::Effect),
            ("zone.xml", ZoneKind::Effect),
            ("underground_coliseum.xml", ZoneKind::Effect),
            // Script zones have no behaviour of their own but must be loaded:
            // scripts look them up by id.
            ("custom_script.xml", ZoneKind::Script),
            ("dummy.xml", ZoneKind::Script),
            ("damage.xml", ZoneKind::Damage),
            ("castle_trap.xml", ZoneKind::Damage),
            ("swamp.xml", ZoneKind::Swamp),
            ("clan_hall.xml", ZoneKind::ClanHall),
            ("gm_room.xml", ZoneKind::Jail),
            ("castle_teleport.xml", ZoneKind::ResidenceTeleport),
            ("tax.xml", ZoneKind::Tax),
            ("castle_hq.xml", ZoneKind::Hq),
            ("fortress_hq.xml", ZoneKind::Hq),
            ("territory_war_hq.xml", ZoneKind::Hq),
            ("castle_hall.xml", ZoneKind::Castle),
            ("fortress_hall.xml", ZoneKind::Fort),
            ("no_drop_item.xml", ZoneKind::Condition),
            ("no_bookmark.xml", ZoneKind::Condition),
            ("elven_mother_tree.xml", ZoneKind::MotherTree),
            ("custom_no_store.xml", ZoneKind::NoStore),
            ("no_summon_friend.xml", ZoneKind::NoSummonFriend),
            ("landing.xml", ZoneKind::Landing),
            ("sayune_zones.xml", ZoneKind::Sayune),
            ("teleportzones.xml", ZoneKind::Teleport),
            ("balthus_knight.xml", ZoneKind::BalthusKnight),
            ("krateis_cube.xml", ZoneKind::Peace),
            ("ctf_event_zone.xml", ZoneKind::Pvp),
            ("ssq.xml", ZoneKind::NoRestart),
        ] {
            let Ok(content) = std::fs::read_to_string(format!("{file_path}data/zones/{file}"))
            else {
                continue;
            };
            add_file(&content, kind, &mut zones, &mut residence_teleport_spawns);
        }
        let mut data = Self {
            zones,
            grid: HashMap::default(),
            residence_teleport_spawns,
        };
        data.build_grid();
        let effects = data
            .zones
            .iter()
            .filter(|z| z.kind == ZoneKind::Effect)
            .count();
        info!(
            "ZoneData: Loaded {} zones ({effects} effect).",
            data.zones.len()
        );
        data
    }

    #[doc(hidden)]
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, zone: Zone) {
        self.zones.push(zone);
        self.build_grid();
    }

    fn build_grid(&mut self) {
        self.grid.clear();
        for (i, zone) in self.zones.iter().enumerate() {
            let (x1, x2, y1, y2) = zone.territory.bounds();
            for cx in (x1 >> ZONE_SHIFT)..=(x2 >> ZONE_SHIFT) {
                for cy in (y1 >> ZONE_SHIFT)..=(y2 >> ZONE_SHIFT) {
                    self.grid.entry((cx, cy)).or_default().push(i.to_u32());
                }
            }
        }
    }

    pub fn zones_at(&self, x: i32, y: i32, z: i32) -> impl Iterator<Item = &Zone> {
        self.zones_at_xy(x, y)
            .filter(move |zn| z >= zn.territory.min_z && z <= zn.territory.max_z)
    }

    pub fn zones_at_xy(&self, x: i32, y: i32) -> impl Iterator<Item = &Zone> {
        self.grid
            .get(&(x >> ZONE_SHIFT, y >> ZONE_SHIFT))
            .into_iter()
            .flatten()
            .map(|&i| &self.zones[i as usize])
            .filter(move |zn| zn.territory.contains_2d(x, y))
    }

    pub fn zone_indices_at(&self, x: i32, y: i32, z: i32) -> impl Iterator<Item = usize> + '_ {
        self.grid
            .get(&(x >> ZONE_SHIFT, y >> ZONE_SHIFT))
            .into_iter()
            .flatten()
            .map(|&i| i as usize)
            .filter(move |&i| {
                let zn = &self.zones[i];
                z >= zn.territory.min_z && z <= zn.territory.max_z && zn.territory.contains_2d(x, y)
            })
    }

    /// A siege zone of no residence adds no bit.
    #[must_use]
    pub fn mask_at(&self, x: i32, y: i32, z: i32) -> u8 {
        self.zones_at(x, y, z)
            .filter(|zn| !is_castleless_siege(zn))
            .fold(0, |m, zn| m | zn.kind.bit())
    }

    fn of_kind_at(&self, kind: ZoneKind, x: i32, y: i32, z: i32) -> impl Iterator<Item = &Zone> {
        self.zones_at(x, y, z).filter(move |zn| zn.kind == kind)
    }

    fn in_kind(&self, kind: ZoneKind, x: i32, y: i32, z: i32) -> bool {
        self.of_kind_at(kind, x, y, z).next().is_some()
    }

    fn residences_at(&self, kind: ZoneKind, x: i32, y: i32, z: i32) -> impl Iterator<Item = i32> {
        self.of_kind_at(kind, x, y, z)
            .map(|zn| zn.castle_id)
            .filter(|&id| id > 0)
    }

    #[must_use]
    pub fn siege_castle_at(&self, x: i32, y: i32, z: i32) -> Option<i32> {
        self.siege_residences_at(x, y, z).find(|&id| !is_fort(id))
    }

    #[must_use]
    pub fn siege_fort_at(&self, x: i32, y: i32, z: i32) -> Option<i32> {
        self.siege_residences_at(x, y, z).find(|&id| is_fort(id))
    }

    pub fn siege_residences_at(&self, x: i32, y: i32, z: i32) -> impl Iterator<Item = i32> {
        self.residences_at(ZoneKind::Siege, x, y, z)
    }

    #[must_use]
    pub fn fort_zone_at(&self, x: i32, y: i32, z: i32) -> Option<i32> {
        let fort = self.of_kind_at(ZoneKind::Fort, x, y, z).next()?;
        Some(fort.castle_id)
    }

    #[must_use]
    pub fn nearest_fort_at(&self, x: i32, y: i32, z: i32) -> Option<i32> {
        self.siege_fort_at(x, y, z)
            .or_else(|| self.nearest_siege_zone(x, y, is_fort))
    }

    fn nearest_siege_zone(&self, x: i32, y: i32, wanted: fn(i32) -> bool) -> Option<i32> {
        // Residences are visited in id order and the best distance is truncated
        // to an integer, so a later one less than a unit nearer is not taken.
        let mut zones: Vec<&Zone> = self
            .zones
            .iter()
            .filter(|zn| zn.kind == ZoneKind::Siege && wanted(zn.castle_id))
            .collect();
        zones.sort_by_key(|zn| zn.castle_id);
        let (mut best, mut max_distance) = (None, i64::MAX);
        for zn in zones {
            let distance = zn.territory.distance_to_zone_2d(x, y);
            if max_distance.to_f64() > distance {
                max_distance = distance.to_i64();
                best = Some(zn.castle_id);
            }
        }
        best
    }

    /// The castle whose siege zone covers the point, else the closest one (2D,
    /// to the nearest corner). Zones with no `castle_id` are skipped.
    #[must_use]
    pub fn nearest_castle_at(&self, x: i32, y: i32, z: i32) -> Option<i32> {
        if let Some(id) = self.siege_castle_at(x, y, z) {
            return Some(id);
        }
        self.nearest_siege_zone(x, y, |id| id > 0 && !is_fort(id))
    }

    #[must_use]
    pub fn residence_teleport_zone(&self, castle_id: i32) -> Option<&Zone> {
        self.zones
            .iter()
            .find(|zn| zn.kind == ZoneKind::ResidenceTeleport && zn.castle_id == castle_id)
    }

    #[must_use]
    pub fn residence_teleport_spawns(&self, castle_id: i32) -> &[(i32, i32, i32)] {
        self.residence_teleport_spawns
            .get(&castle_id)
            .map_or(&[][..], |v| v.as_slice())
    }

    #[must_use]
    pub fn clan_hall_at(&self, x: i32, y: i32, z: i32) -> Option<i32> {
        let hall = self.of_kind_at(ZoneKind::ClanHall, x, y, z).next()?;
        Some(hall.clan_hall_id)
    }

    /// A castle moat keeps geodata and pathfinding on: the water movement
    /// branch applies only to `WATER && !CASTLE`.
    #[must_use]
    pub fn in_castle_zone(&self, x: i32, y: i32, z: i32) -> bool {
        self.in_kind(ZoneKind::Castle, x, y, z)
    }

    #[must_use]
    pub fn castle_zone_at(&self, x: i32, y: i32, z: i32) -> Option<i32> {
        self.residences_at(ZoneKind::Castle, x, y, z).next()
    }

    #[must_use]
    pub fn in_no_landing_zone(&self, x: i32, y: i32, z: i32) -> bool {
        self.in_kind(ZoneKind::NoLanding, x, y, z)
    }

    #[must_use]
    pub fn in_jail_zone(&self, x: i32, y: i32, z: i32) -> bool {
        self.in_kind(ZoneKind::Jail, x, y, z)
    }

    /// 1 = blue, 2 = red, 0 = neither.
    #[must_use]
    pub fn tvt_hq_zone_at(&self, x: i32, y: i32, z: i32) -> u8 {
        self.zones_at(x, y, z)
            .find_map(|zn| match zn.name.as_str() {
                "colosseum_peace1" => Some(1),
                "colosseum_peace2" => Some(2),
                _ => None,
            })
            .unwrap_or(0)
    }

    #[must_use]
    pub fn tax_castle_at(&self, x: i32, y: i32, z: i32) -> Option<i32> {
        let tax = self.of_kind_at(ZoneKind::Tax, x, y, z).next()?;
        Some(tax.castle_id)
    }

    /// Java `isInsideZone(ZoneId.NO_SUMMON_FRIEND)` from the zones that always
    /// set it: a `NoSummonFriendZone` and a `ResidenceTeleportZone` (its
    /// "FIXME: Custom ?" flag). An active `SiegeZone` adds it too, which needs
    /// the siege state (`zones::in_no_summon_friend`).
    #[must_use]
    pub fn in_no_summon_friend_zone(&self, x: i32, y: i32, z: i32) -> bool {
        self.zones_at(x, y, z).any(|zn| {
            matches!(
                zn.kind,
                ZoneKind::NoSummonFriend | ZoneKind::ResidenceTeleport
            )
        })
    }

    #[must_use]
    pub fn sayune_zone_at(&self, x: i32, y: i32, z: i32) -> Option<usize> {
        self.zone_indices_at(x, y, z)
            .find(|&i| self.zones[i].kind == ZoneKind::Sayune)
    }

    #[must_use]
    pub fn in_landing_zone(&self, x: i32, y: i32, z: i32) -> bool {
        self.in_kind(ZoneKind::Landing, x, y, z)
    }

    #[must_use]
    pub fn in_hq_zone(&self, x: i32, y: i32, z: i32) -> bool {
        self.in_kind(ZoneKind::Hq, x, y, z)
    }

    #[must_use]
    pub fn no_bookmark_at(&self, x: i32, y: i32, z: i32) -> bool {
        self.zones_at(x, y, z)
            .any(|zn| zn.condition.is_some_and(|c| c.no_bookmark))
    }

    #[must_use]
    pub fn no_item_drop_at(&self, x: i32, y: i32, z: i32) -> bool {
        self.zones_at(x, y, z)
            .any(|zn| zn.condition.is_some_and(|c| c.no_item_drop))
    }
}

/// Castles are residences 1 to 9, fortresses 101 to 121.
#[must_use]
pub fn is_fort(residence_id: i32) -> bool {
    residence_id > 100
}

fn is_castleless_siege(zone: &Zone) -> bool {
    zone.kind == ZoneKind::Siege && zone.castle_id == 0
}

fn kind_from_type(ty: &str) -> Option<ZoneKind> {
    ty.strip_suffix("Zone")?.parse().ok()
}

/// A `<stat>` the kind does not handle itself sets `check_affected`.
fn kind_handles_stat(kind: ZoneKind, name: &str) -> bool {
    let ci = |names: &[&str]| names.iter().any(|n| n.eq_ignore_ascii_case(name));
    match kind {
        ZoneKind::NoRestart => ci(&["restartAllowedTime", "restartTime", "instanceId"]),
        ZoneKind::Siege => matches!(name, "castleId" | "fortId"),
        ZoneKind::Castle => name == "castleId",
        ZoneKind::Fort => name == "fortId",
        ZoneKind::ClanHall => name == "clanHallId",
        ZoneKind::Hq => matches!(name, "castleId" | "fortId" | "clanHallId" | "territoryId"),
        ZoneKind::Effect => matches!(
            name,
            "chance"
                | "initialDelay"
                | "reuse"
                | "bypassSkillConditions"
                | "maxDynamicSkillCount"
                | "showDangerIcon"
                | "skillIdLvl"
                | "removeEffectsOnExit"
        ),
        ZoneKind::Damage => {
            matches!(name, "dmgHPSec" | "dmgMPSec" | "castleId") || ci(&["initialDelay", "reuse"])
        }
        ZoneKind::Swamp => matches!(name, "move_bonus" | "castleId" | "eventId"),
        ZoneKind::Tax => ci(&["domainId"]),
        ZoneKind::Condition => ci(&["NoBookmark", "NoItemDrop"]),
        ZoneKind::MotherTree => matches!(
            name,
            "enterMsgId" | "leaveMsgId" | "MpRegenBonus" | "HpRegenBonus"
        ),
        ZoneKind::Sayune => name == "mapId",
        ZoneKind::Teleport => matches!(name, "oustX" | "oustY" | "oustZ"),
        ZoneKind::ResidenceTeleport => name == "residenceId",
        ZoneKind::NoLanding => name == "dismountDelay",
        _ => false,
    }
}

fn parse_skill_id_lvl(raw: &str) -> Vec<(i32, i32)> {
    raw.split(';')
        .filter_map(|pair| {
            let (id, lvl) = pair.trim().split_once('-')?;
            Some((id.trim().parse().ok()?, lvl.trim().parse().ok()?))
        })
        .collect()
}

fn add_file(
    content: &str,
    kind: ZoneKind,
    zones: &mut Vec<Zone>,
    residence_teleport_spawns: &mut rustc_hash::FxHashMap<i32, Vec<(i32, i32, i32)>>,
) {
    let before = zones.len();
    parse_str(content, kind, zones, residence_teleport_spawns);
    // The script-zone files load only their script zones and Gainak's siege
    // zone: a file loaded for one kind must not change another's behaviour.
    if kind == ZoneKind::Script {
        let kept: Vec<Zone> = zones
            .split_off(before)
            .into_iter()
            .filter(|z| z.kind == ZoneKind::Script || is_castleless_siege(z))
            .collect();
        zones.extend(kept);
    }
}

/// `kind` is the filename fallback; a zone's own `type=` always wins.
fn parse_str(
    content: &str,
    kind: ZoneKind,
    out: &mut Vec<Zone>,
    spawns_out: &mut rustc_hash::FxHashMap<i32, Vec<(i32, i32, i32)>>,
) {
    #[expect(
        clippy::struct_excessive_bools,
        reason = "the boolean `<stat>`s of every zone type, read before the type is known"
    )]
    struct Pending {
        id: i32,
        name: String,
        shape: String,
        min_z: i32,
        max_z: i32,
        rad: Option<i32>,
        xs: Vec<i32>,
        ys: Vec<i32>,
        castle_id: i32,
        clan_hall_id: i32,
        kind: ZoneKind,
        skills: Vec<(i32, i32)>,
        chance: i32,
        initial_delay: i32,
        reuse: i32,
        enabled: bool,
        casts_on_players: bool,
        remove_effects_on_exit: bool,
        show_danger_icon: bool,
        dmg_hp: i32,
        dmg_mp: i32,
        move_bonus: f64,
        event_id: i32,
        spawns: Vec<(i32, i32, i32)>,
        no_item_drop: bool,
        no_bookmark: bool,
        hp_regen_bonus: i32,
        mp_regen_bonus: i32,
        enter_msg_id: i32,
        leave_msg_id: i32,
        sayune_map_id: i32,
        oust: (i32, i32, i32),
        template_id: i32,
        rules: ZoneRules,
    }
    let mut cur: Option<Pending> = None;

    for event in xml::events(content) {
        let e = match event {
            Event::Start(e) | Event::Empty(e) => e,
            Event::End(e) => {
                if e.name().as_ref() == "zone"
                    && let Some(p) = cur.take()
                    && let Some(form) =
                        super::spawn_data::build_zone_form(&p.shape, p.xs, p.ys, p.rad)
                {
                    let effect = (p.kind == ZoneKind::Effect).then_some(EffectZoneParams {
                        skills: p.skills,
                        chance: p.chance,
                        initial_delay: p.initial_delay,
                        reuse: p.reuse,
                        enabled: p.enabled,
                        casts_on_players: p.casts_on_players,
                        remove_effects_on_exit: p.remove_effects_on_exit,
                        show_danger_icon: p.show_danger_icon,
                    });
                    let damage = (p.kind == ZoneKind::Damage).then_some(DamageZoneParams {
                        hp_per_tick: p.dmg_hp,
                        mp_per_tick: p.dmg_mp,
                        initial_delay: p.initial_delay,
                        reuse: p.reuse,
                        enabled: p.enabled,
                        castle_id: p.castle_id,
                    });
                    let swamp = (p.kind == ZoneKind::Swamp).then_some(SwampZoneParams {
                        move_bonus: p.move_bonus,
                        enabled: p.enabled,
                        castle_id: p.castle_id,
                        event_id: p.event_id,
                    });
                    let condition =
                        (p.kind == ZoneKind::Condition).then_some(ConditionZoneParams {
                            no_item_drop: p.no_item_drop,
                            no_bookmark: p.no_bookmark,
                        });
                    let mother_tree =
                        (p.kind == ZoneKind::MotherTree).then_some(MotherTreeParams {
                            hp_regen_bonus: p.hp_regen_bonus,
                            mp_regen_bonus: p.mp_regen_bonus,
                            enter_msg_id: p.enter_msg_id,
                            leave_msg_id: p.leave_msg_id,
                        });
                    if p.kind == ZoneKind::ResidenceTeleport && p.castle_id > 0 {
                        spawns_out.insert(p.castle_id, p.spawns.clone());
                    }
                    out.push(Zone {
                        id: p.id,
                        name: p.name,
                        kind: p.kind,
                        territory: {
                            // Some zones have min and max z swapped; every
                            // shape but the cylinder sorts them.
                            let (min_z, max_z) = if p.shape == "Cylinder" {
                                (p.min_z, p.max_z)
                            } else {
                                (p.min_z.min(p.max_z), p.min_z.max(p.max_z))
                            };
                            Territory { form, min_z, max_z }
                        },
                        castle_id: p.castle_id,
                        clan_hall_id: p.clan_hall_id,
                        effect,
                        damage,
                        swamp,
                        condition,
                        mother_tree,
                        sayune_map_id: p.sayune_map_id,
                        sayune_shut: p.kind == ZoneKind::Sayune && !p.enabled,
                        teleport: (p.kind == ZoneKind::Teleport).then_some(TeleportZoneParams {
                            to: p.oust,
                            template_id: p.template_id,
                        }),
                        rules: p.rules,
                    });
                }
                continue;
            }
            _ => continue,
        };
        match e.name().as_ref() {
            "list" if attr_str(&e, "enabled").as_deref() == Some("false") => return,
            "zone" => {
                let min_z = attr_i32(&e, "minZ").unwrap_or(i32::MIN);
                let max_z = attr_i32(&e, "maxZ").unwrap_or(i32::MAX);
                let kind = attr_str(&e, "type")
                    .as_deref()
                    .and_then(kind_from_type)
                    .unwrap_or(kind);
                let (initial_delay, reuse) = match kind {
                    ZoneKind::Damage => (10, 5_000),
                    _ => (0, 30_000),
                };
                cur = Some(Pending {
                    id: attr_i32(&e, "id").unwrap_or(0),
                    name: attr_str(&e, "name").unwrap_or_default(),
                    shape: attr_str(&e, "shape").unwrap_or_else(|| "NPoly".to_string()),
                    min_z: min_z.min(max_z),
                    max_z: min_z.max(max_z),
                    rad: attr_i32(&e, "rad"),
                    xs: Vec::new(),
                    ys: Vec::new(),
                    castle_id: 0,
                    clan_hall_id: 0,
                    kind,
                    skills: Vec::new(),
                    chance: 100,
                    initial_delay,
                    reuse,
                    enabled: true,
                    casts_on_players: true,
                    remove_effects_on_exit: false,
                    show_danger_icon: true,
                    dmg_hp: 200,
                    dmg_mp: 0,
                    move_bonus: 0.5,
                    event_id: 0,
                    spawns: Vec::new(),
                    no_item_drop: false,
                    no_bookmark: false,
                    hp_regen_bonus: 0,
                    mp_regen_bonus: 0,
                    enter_msg_id: 0,
                    leave_msg_id: 0,
                    sayune_map_id: -1,
                    oust: (-1, -1, -1),
                    template_id: 0,
                    rules: ZoneRules {
                        max_level: 255,
                        ..ZoneRules::default()
                    },
                });
                if let Some(p) = cur.as_mut()
                    && matches!(p.kind, ZoneKind::Effect | ZoneKind::Damage)
                {
                    p.rules.check_affected = true;
                }
                if let Some(ty) = attr_str(&e, "type")
                    && kind_from_type(&ty).is_none()
                {
                    cur = None;
                }
            }
            "spawn" => {
                if let Some(p) = cur.as_mut() {
                    p.spawns.push((
                        attr_i32(&e, "X").or_else(|| attr_i32(&e, "x")).unwrap_or(0),
                        attr_i32(&e, "Y").or_else(|| attr_i32(&e, "y")).unwrap_or(0),
                        attr_i32(&e, "Z").or_else(|| attr_i32(&e, "z")).unwrap_or(0),
                    ));
                }
            }
            "node" => {
                if let Some(p) = cur.as_mut() {
                    p.xs.push(attr_i32(&e, "X").or_else(|| attr_i32(&e, "x")).unwrap_or(0));
                    p.ys.push(attr_i32(&e, "Y").or_else(|| attr_i32(&e, "y")).unwrap_or(0));
                }
            }
            "stat" => {
                let (Some(p), Some(name)) = (cur.as_mut(), attr_str(&e, "name")) else {
                    continue;
                };
                let val = attr_str(&e, "val").unwrap_or_default();
                if !kind_handles_stat(p.kind, &name) {
                    p.rules.check_affected = true;
                    match name.as_str() {
                        "affectedRace" => p.rules.races.extend(val.parse::<i32>().ok()),
                        "affectedLvlMin" => p.rules.min_level = val.parse().unwrap_or(0),
                        "affectedLvlMax" => p.rules.max_level = val.parse().unwrap_or(255),
                        "allowStore" => p.rules.no_store = !val.eq_ignore_ascii_case("true"),
                        "instanceId" => p.rules.instance_template_id = val.parse().unwrap_or(0),
                        "default_enabled" => p.rules.disabled = !val.eq_ignore_ascii_case("true"),
                        _ => {}
                    }
                }
                match name.as_str() {
                    "castleId" | "fortId" => p.castle_id = val.parse().unwrap_or(0),
                    "eventId" if p.kind == ZoneKind::Swamp => {
                        p.event_id = val.parse().unwrap_or(0);
                    }
                    "residenceId" if p.kind == ZoneKind::ResidenceTeleport => {
                        p.castle_id = val.parse().unwrap_or(0);
                    }
                    "domainId" if p.kind == ZoneKind::Tax => {
                        p.castle_id = val.parse().unwrap_or(0);
                    }
                    "clanHallId" => p.clan_hall_id = val.parse().unwrap_or(0),
                    "skillIdLvl" => p.skills = parse_skill_id_lvl(&val),
                    "chance" => p.chance = val.parse().unwrap_or(p.chance),
                    "initialDelay" => p.initial_delay = val.parse().unwrap_or(p.initial_delay),
                    "reuse" => p.reuse = val.parse().unwrap_or(p.reuse),
                    "default_enabled" => p.enabled = val == "true",
                    "targetClass" => p.casts_on_players = val != "Npc",
                    "removeEffectsOnExit" => p.remove_effects_on_exit = val == "true",
                    "showDangerIcon" => p.show_danger_icon = val.eq_ignore_ascii_case("true"),
                    "dmgHPSec" if p.kind == ZoneKind::Damage => {
                        p.dmg_hp = val.parse().unwrap_or(p.dmg_hp);
                    }
                    "dmgMPSec" if p.kind == ZoneKind::Damage => {
                        p.dmg_mp = val.parse().unwrap_or(p.dmg_mp);
                    }
                    "restartTime" if p.kind == ZoneKind::NoRestart => {
                        p.rules.restart_time_ms = val.parse::<i64>().unwrap_or(0) * 1000;
                    }
                    "restartAllowedTime" if p.kind == ZoneKind::NoRestart => {
                        p.rules.restart_allowed_time_ms = val.parse::<i64>().unwrap_or(0) * 1000;
                    }
                    "HpRegenBonus" => p.hp_regen_bonus = val.parse().unwrap_or(0),
                    "MpRegenBonus" => p.mp_regen_bonus = val.parse().unwrap_or(0),
                    "enterMsgId" => p.enter_msg_id = val.parse().unwrap_or(0),
                    "leaveMsgId" => p.leave_msg_id = val.parse().unwrap_or(0),
                    "move_bonus" => p.move_bonus = val.parse().unwrap_or(p.move_bonus),
                    "NoItemDrop" => p.no_item_drop = val.eq_ignore_ascii_case("true"),
                    "NoBookmark" => p.no_bookmark = val.eq_ignore_ascii_case("true"),
                    "oustX" => p.oust.0 = val.parse().unwrap_or(-1),
                    "oustY" => p.oust.1 = val.parse().unwrap_or(-1),
                    "oustZ" => p.oust.2 = val.parse().unwrap_or(-1),
                    "instanceId" => p.template_id = val.parse().unwrap_or(0),
                    "mapId" if p.kind == ZoneKind::Sayune => {
                        p.sayune_map_id = val.parse().unwrap_or(-1);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

impl ZoneData {
    /// Linear scan: not for per-tick use.
    #[must_use]
    pub fn by_id(&self, id: i32) -> Option<&Zone> {
        self.zones.iter().find(|z| z.id == id)
    }
}

impl Zone {
    #[must_use]
    pub fn contains(&self, x: i32, y: i32, z: i32) -> bool {
        z >= self.territory.min_z && z <= self.territory.max_z && self.territory.contains_2d(x, y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spawn_data::ZoneForm;
    use std::fmt::Write as _;

    fn load(kind: ZoneKind, xml: &str) -> ZoneData {
        let mut data = ZoneData::empty();
        add_file(
            xml,
            kind,
            &mut data.zones,
            &mut data.residence_teleport_spawns,
        );
        data.build_grid();
        data
    }

    fn square(id: i32, ty: &str, x: i32, stats: &[(&str, &str)]) -> String {
        let stats = stats.iter().fold(String::new(), |mut out, (name, val)| {
            let _ = write!(out, r#"<stat name="{name}" val="{val}" />"#);
            out
        });
        format!(
            r#"<zone id="{id}" type="{ty}" shape="Cuboid" minZ="-100" maxZ="100">{stats}
                <node X="{x}" Y="0" /><node X="{}" Y="100" />
            </zone>"#,
            x + 100
        )
    }

    fn zone(ty: &str, stats: &[(&str, &str)]) -> Zone {
        let data = load(ZoneKind::Peace, &square(1, ty, 0, stats));
        data.by_id(1).expect("zone 1").clone()
    }

    #[test]
    fn grid_and_mask_on_synthetic_zone() {
        let mut data = ZoneData::empty();
        data.insert(Zone {
            id: 0,
            name: "test_peace".into(),
            kind: ZoneKind::Peace,
            territory: Territory {
                form: ZoneForm::Cuboid {
                    x1: 0,
                    x2: 1000,
                    y1: 0,
                    y2: 1000,
                },
                min_z: -100,
                max_z: 100,
            },
            castle_id: 0,
            clan_hall_id: 0,
            effect: None,
            damage: None,
            swamp: None,
            condition: None,
            mother_tree: None,
            sayune_map_id: -1,
            sayune_shut: false,
            rules: ZoneRules::default(),
            teleport: None,
        });
        assert_eq!(data.mask_at(500, 500, 0), ZoneKind::Peace.bit());
        assert_eq!(data.mask_at(1500, 500, 0), 0);
        assert_eq!(data.mask_at(500, 500, 200), 0);
    }

    #[test]
    fn a_point_is_in_every_zone_whose_shape_and_z_band_hold_it() {
        let data = load(
            ZoneKind::Peace,
            r#"<list>
                <zone id="1" type="PeaceZone" shape="Cuboid" minZ="50" maxZ="-50">
                    <node X="100" Y="100" /><node X="0" Y="0" />
                </zone>
                <zone id="2" type="WaterZone" shape="Cuboid">
                    <node x="-40000" y="-40000" /><node x="40000" y="40000" />
                </zone>
                <zone id="3" type="ArenaZone" shape="Cylinder" rad="10" minZ="0" maxZ="10">
                    <node X="100000" Y="0" />
                </zone>
                <zone id="4" type="NoRestartZone" minZ="0" maxZ="10">
                    <node X="200000" Y="0" /><node X="200100" Y="0" /><node X="200000" Y="100" />
                </zone>
                <zone id="5" type="PeaceZone">
                    <node X="200000" Y="0" /><node X="200100" Y="0" />
                </zone>
            </list>"#,
        );
        assert_eq!(data.zones.len(), 4, "a polygon of two nodes is dropped");
        let (peace, water) = (ZoneKind::Peace.bit(), ZoneKind::Water.bit());
        assert_eq!(data.mask_at(50, 50, 0), peace | water);
        assert_eq!(data.mask_at(50, 50, 50), peace | water, "z is inclusive");
        assert_eq!(data.mask_at(50, 50, 51), water, "no z: any height");
        assert_eq!(data.mask_at(100, 50, 0), water, "the far edge is outside");
        assert_eq!(data.mask_at(-35_000, 35_000, 0), water, "another grid cell");
        assert_eq!(data.mask_at(-41_000, 0, 0), 0);

        assert_eq!(data.mask_at(100_010, 0, 5), ZoneKind::Pvp.bit());
        assert_eq!(data.mask_at(100_011, 0, 5), 0);
        assert_eq!(data.mask_at(200_010, 10, 5), ZoneKind::NoRestart.bit());
        assert_eq!(data.mask_at(200_090, 90, 5), 0, "past the slope");

        let at_any_height: Vec<i32> = data.zones_at_xy(50, 50).map(|z| z.id).collect();
        assert_eq!(at_any_height, [1, 2]);
        let first = data.by_id(1).expect("zone 1");
        assert!(first.contains(50, 50, 0) && !first.contains(50, 50, 51));
        assert!(data.by_id(9).is_none());
    }

    #[test]
    fn a_zones_type_wins_over_its_files_kind() {
        let kinds = |file_kind, xml: &str| -> Vec<(i32, ZoneKind)> {
            load(file_kind, xml)
                .zones
                .iter()
                .map(|z| (z.id, z.kind))
                .collect()
        };
        let untyped = r#"<zone id="1" shape="Cylinder" rad="5"><node X="0" Y="0" /></zone>"#;
        let mixed = format!(
            "<list>{untyped}{}{}</list>",
            square(2, "ArenaZone", 0, &[]),
            square(3, "UnknownZone", 0, &[])
        );
        assert_eq!(
            kinds(ZoneKind::Water, &mixed),
            [(1, ZoneKind::Water), (2, ZoneKind::Pvp)]
        );
        let off = mixed.replace("<list>", r#"<list enabled="false">"#);
        commons::assert_empty!(kinds(ZoneKind::Water, &off));
    }

    #[test]
    fn a_script_file_adds_only_script_zones_and_gainaks_siege() {
        let xml = [
            square(1, "ScriptZone", 0, &[]),
            square(2, "PeaceZone", 0, &[]),
            square(3, "SiegeZone", 0, &[]),
            square(4, "SiegeZone", 0, &[("castleId", "1")]),
        ]
        .concat();
        let data = load(ZoneKind::Script, &xml);
        let ids: Vec<i32> = data.zones.iter().map(|z| z.id).collect();
        assert_eq!(ids, [1, 3]);
        assert_eq!(data.mask_at(50, 50, 0), 0);
        assert_eq!(data.siege_castle_at(50, 50, 0), None);

        let siege_file = load(ZoneKind::Siege, &xml);
        assert_eq!(siege_file.zones.len(), 4, "only a script file is filtered");
        assert_eq!(siege_file.siege_castle_at(50, 50, 0), Some(1));
    }

    #[test]
    fn an_effect_zone_reads_its_stats_or_javas_defaults() {
        let bare = zone("EffectZone", &[]);
        assert!(bare.damage.is_none() && bare.swamp.is_none());
        let p = bare.effect.expect("an effect zone carries params");
        commons::assert_empty!(p.skills);
        assert_eq!((p.chance, p.initial_delay, p.reuse), (100, 0, 30_000));
        assert!(p.enabled && p.casts_on_players && p.show_danger_icon);
        assert!(!p.remove_effects_on_exit);

        let p = zone(
            "EffectZone",
            &[
                ("skillIdLvl", "4150-7; 4148-1;broken;"),
                ("chance", "50"),
                ("initialDelay", "1000"),
                ("reuse", "9000"),
                ("default_enabled", "false"),
                ("targetClass", "Npc"),
                ("removeEffectsOnExit", "true"),
                ("showDangerIcon", "false"),
            ],
        )
        .effect
        .expect("params");
        assert_eq!(p.skills, [(4150, 7), (4148, 1)]);
        assert_eq!((p.chance, p.initial_delay, p.reuse), (50, 1000, 9000));
        assert!(!p.enabled && !p.casts_on_players && !p.show_danger_icon);
        assert!(p.remove_effects_on_exit);

        assert!(zone("PeaceZone", &[("chance", "50")]).effect.is_none());
    }

    #[test]
    fn damage_and_swamp_zones_read_their_stats_or_javas_defaults() {
        let p = zone("DamageZone", &[]).damage.expect("params");
        assert_eq!((p.hp_per_tick, p.mp_per_tick, p.reuse), (200, 0, 5000));
        assert_eq!(p.castle_id, 0);
        assert!(p.enabled);
        let p = zone(
            "DamageZone",
            &[
                ("dmgHPSec", "18"),
                ("dmgMPSec", "3"),
                ("initialDelay", "700"),
                ("reuse", "9000"),
                ("castleId", "4"),
                ("default_enabled", "false"),
            ],
        )
        .damage
        .expect("params");
        assert_eq!((p.hp_per_tick, p.mp_per_tick), (18, 3));
        assert_eq!((p.initial_delay, p.reuse, p.castle_id), (700, 9000, 4));
        assert!(!p.enabled);

        let p = zone("SwampZone", &[]).swamp.expect("params");
        assert_eq!((p.move_bonus, p.castle_id, p.event_id), (0.5, 0, 0));
        let p = zone(
            "SwampZone",
            &[("move_bonus", "0.2"), ("castleId", "4"), ("eventId", "77")],
        )
        .swamp
        .expect("params");
        assert_eq!((p.move_bonus, p.castle_id, p.event_id), (0.2, 4, 77));
    }

    #[test]
    fn a_damage_zone_keeps_its_own_timers() {
        let timers = |stats: &[(&str, &str)]| {
            let p = zone("DamageZone", stats).damage.expect("params");
            (p.initial_delay, p.reuse)
        };
        assert_eq!(timers(&[("reuse", "30000")]).1, 30_000);
        assert_eq!(timers(&[]), (10, 5000));
    }

    #[test]
    fn the_other_kinds_read_their_own_stats() {
        let c = zone("ConditionZone", &[("NoItemDrop", "TRUE")]);
        assert!(
            c.condition
                .is_some_and(|c| c.no_item_drop && !c.no_bookmark)
        );
        let c = zone("ConditionZone", &[("NoBookmark", "true")]);
        assert!(
            c.condition
                .is_some_and(|c| c.no_bookmark && !c.no_item_drop)
        );

        let tree = zone(
            "MotherTreeZone",
            &[
                ("HpRegenBonus", "2"),
                ("MpRegenBonus", "1"),
                ("enterMsgId", "1053"),
                ("leaveMsgId", "1054"),
            ],
        )
        .mother_tree
        .expect("params");
        assert_eq!((tree.hp_regen_bonus, tree.mp_regen_bonus), (2, 1));
        assert_eq!((tree.enter_msg_id, tree.leave_msg_id), (1053, 1054));

        let teleport = zone(
            "TeleportZone",
            &[("oustX", "7"), ("oustY", "8"), ("instanceId", "9")],
        )
        .teleport
        .expect("params");
        assert_eq!((teleport.to, teleport.template_id), ((7, 8, -1), 9));

        let sayune = zone(
            "SayuneZone",
            &[("mapId", "4"), ("default_enabled", "false")],
        );
        assert_eq!((sayune.sayune_map_id, sayune.sayune_shut), (4, true));
        let peace = zone("PeaceZone", &[("mapId", "4"), ("default_enabled", "false")]);
        assert_eq!((peace.sayune_map_id, peace.sayune_shut), (-1, false));
        assert!(peace.condition.is_none() && peace.mother_tree.is_none());
        assert!(peace.teleport.is_none());
    }

    #[test]
    fn only_a_base_parameter_makes_a_zone_check_who_it_affects() {
        assert!(!zone("PeaceZone", &[]).rules.check_affected);
        assert!(zone("EffectZone", &[]).rules.check_affected);
        assert!(zone("DamageZone", &[]).rules.check_affected);
        assert!(!zone("SiegeZone", &[("castleId", "1")]).rules.check_affected);

        let tree = zone(
            "MotherTreeZone",
            &[
                ("affectedRace", "1"),
                ("affectedRace", "2"),
                ("affectedLvlMin", "10"),
            ],
        )
        .rules;
        assert!(tree.check_affected);
        assert_eq!(tree.races, [1, 2]);
        assert_eq!((tree.min_level, tree.max_level), (10, 255));

        let no_restart = zone(
            "NoRestartZone",
            &[
                ("restartTime", "60"),
                ("restartAllowedTime", "120"),
                ("instanceId", "5"),
            ],
        )
        .rules;
        assert_eq!(no_restart.restart_time_ms, 60_000);
        assert_eq!(no_restart.restart_allowed_time_ms, 120_000);
        assert!(!no_restart.check_affected);
        assert_eq!(no_restart.instance_template_id, 0);
        let peace = zone("PeaceZone", &[("instanceId", "5"), ("allowStore", "false")]).rules;
        assert_eq!(peace.instance_template_id, 5);
        assert!(peace.no_store && !peace.disabled);
        assert!(
            zone("ScriptZone", &[("default_enabled", "false")])
                .rules
                .disabled
        );
    }

    #[test]
    fn residence_zones_answer_with_their_ids() {
        let xml = [
            square(1, "SiegeZone", 0, &[("castleId", "3")]),
            square(2, "SiegeZone", 1000, &[("fortId", "101")]),
            square(3, "CastleZone", 0, &[("castleId", "3")]),
            square(4, "FortZone", 1000, &[("fortId", "101")]),
            square(5, "TaxZone", 0, &[("domainId", "4")]),
            square(6, "ClanHallZone", 2000, &[("clanHallId", "36")]),
            square(7, "HqZone", 3000, &[("castleId", "3")]),
            square(8, "HqZone", 4000, &[("territoryId", "81")]),
        ]
        .concat();
        let data = load(ZoneKind::Peace, &xml);
        assert_eq!(data.siege_castle_at(50, 50, 0), Some(3));
        assert_eq!(data.siege_fort_at(50, 50, 0), None);
        assert_eq!(data.siege_castle_at(1050, 50, 0), None);
        assert_eq!(data.siege_fort_at(1050, 50, 0), Some(101));
        assert_eq!(data.castle_zone_at(50, 50, 0), Some(3));
        assert!(data.in_castle_zone(50, 50, 0) && !data.in_castle_zone(1050, 50, 0));
        assert_eq!(data.fort_zone_at(1050, 50, 0), Some(101));
        assert_eq!(data.fort_zone_at(50, 50, 0), None);
        assert_eq!(data.tax_castle_at(50, 50, 0), Some(4));
        assert_eq!(data.tax_castle_at(1050, 50, 0), None);
        assert_eq!(data.clan_hall_at(2050, 50, 0), Some(36));
        assert_eq!(data.clan_hall_at(50, 50, 0), None);

        assert_eq!(data.by_id(7).map(|z| z.castle_id), Some(3));
        assert_eq!(
            data.by_id(8).map(|z| z.castle_id),
            Some(0),
            "of no residence"
        );
        assert!(data.in_hq_zone(3050, 50, 0) && data.in_hq_zone(4050, 50, 0));
        assert!(!data.in_hq_zone(50, 50, 0));
    }

    #[test]
    fn the_nearest_castle_is_measured_to_its_siege_zones_corners() {
        let xml = [
            square(1, "SiegeZone", 5000, &[("castleId", "2")]),
            square(2, "SiegeZone", 1000, &[("castleId", "1")]),
            square(3, "SiegeZone", 3000, &[("fortId", "101")]),
            square(4, "SiegeZone", 3000, &[]),
        ]
        .concat();
        let data = load(ZoneKind::Siege, &xml);
        assert_eq!(data.nearest_castle_at(5050, 50, 0), Some(2));
        assert_eq!(data.nearest_castle_at(2000, 50, 0), Some(1));
        assert_eq!(data.nearest_castle_at(4000, 50, 0), Some(2));
        assert_eq!(data.nearest_castle_at(3050, 50, 0), Some(1), "a tie");
        assert_eq!(data.nearest_fort_at(0, 50, 0), Some(101));
        assert_eq!(ZoneData::empty().nearest_castle_at(0, 0, 0), None);
    }

    #[test]
    fn a_residence_teleport_zone_keeps_its_spawns() {
        let xml = square(1, "ResidenceTeleportZone", 0, &[("residenceId", "3")]).replace(
            "</zone>",
            r#"<spawn X="1" Y="2" Z="3" /><spawn X="4" Y="5" Z="6" /></zone>"#,
        );
        let data = load(ZoneKind::ResidenceTeleport, &xml);
        assert_eq!(data.residence_teleport_zone(3).map(|z| z.id), Some(1));
        assert!(data.residence_teleport_zone(4).is_none());
        assert_eq!(data.residence_teleport_spawns(3), [(1, 2, 3), (4, 5, 6)]);
        commons::assert_empty!(data.residence_teleport_spawns(4));
        assert!(data.in_no_summon_friend_zone(50, 50, 0));
    }
}
