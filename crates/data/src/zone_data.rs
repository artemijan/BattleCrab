//! Port of `instancemanager/ZoneManager` narrowed to the G12 slice: only
//! `data/zones/peace.xml`, `water.xml` and `no_restart.xml` load (the three
//! zone families whose consumers exist — the other ~37 files/32 types are
//! gated on systems like sieges/castles/olympiad and stay in G14). Shapes
//! reuse the `ZoneForm`/`Territory` geometry already ported for spawn
//! territories (Java shares `ZoneForm` between `ZoneManager` and `SpawnData`
//! the same way).
//!
//! Spatial index: Java buckets zones into a `ZoneRegion[][]` grid of
//! `SHIFT_BY = 15` cells (32768 units — one map tile), each region holding
//! every zone whose bounding box overlaps it; a point query walks its cell's
//! (few) zones. Same structure here as a FxHashMap keyed by cell coordinate.
//!
//! `NoRestartZone`'s `restartTime`/`restartAllowedTime` `<stat>`s are not
//! stored: their only Java consumer is `onPlayerLoginInside`'s
//! "teleport home if you were away too long" — deferred with the flag's
//! other consumers (nothing in this Mobius version reads `ZoneId.NO_RESTART`
//! after it's set), so the zone only tracks membership for now.

use quick_xml::events::Event;
use tracing::info;

use super::spawn_data::Territory;
use crate::xml;
use crate::xml::{attr_i32, attr_str};

/// Java `ZoneManager.SHIFT_BY` (15) — zone-grid cells are one map tile, not
/// the 2048-unit visibility cells (`World::REGION_SHIFT` = 11).
pub const ZONE_SHIFT: i32 = 15;

/// The zone families this slice loads (3 of Java's 35 `ZoneType` classes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ZoneKind {
    Peace,
    Water,
    NoRestart,
    /// Java `NoLandingZone` → `ZoneId.NO_LANDING` (`no_landing.xml`): airspace
    /// a wyvern rider may not put down in.
    NoLanding,
    /// Java `ArenaZone` → `ZoneId.PVP`: free-for-all areas where players are
    /// auto-attackable and hostile actions don't raise a flag.
    Pvp,
    /// Java `SiegeZone` → `ZoneId.SIEGE`: a castle's battlefield. Only "active"
    /// (auto-attackable) while that castle's siege is in progress; the
    /// [`Zone::castle_id`] ties the zone to its siege.
    Siege,
    /// Java `EffectZone`: periodically casts a fixed skill list on the players
    /// standing in it — the Blazing Swamp's fire, Sea of Spores' poison, the
    /// Hot Springs buff trio. See [`Zone::effect`].
    Effect,
    /// Java `DamageZone`: flat HP/MP loss per tick. Devil's Isle lava plus the
    /// castle traps (which only bite during their castle's siege).
    Damage,
    /// Java `SwampZone`: multiplies a playable's move speed while inside.
    Swamp,
    /// Java `ScriptZone` — a named region a script addresses by id.
    Script,
    /// Java `FishingZone` → `ZoneId.FISHING`: where a rod may be cast. Queried
    /// by geometry (`zones_at`), never by membership mask, so it claims no bit.
    Fishing,
    /// Java `ClanHallZone`: the interior of a clan hall, tying a position to its
    /// `clanHallId` (banish scope, owner-member regen). Queried by geometry
    /// (`clan_hall_at`), never by membership mask, so it claims no bit.
    ClanHall,
    /// Java `DerbyTrackZone`: the Monster Race Track spectator area (G26.5). The
    /// race manager broadcasts board/animation packets to everyone standing in
    /// it. Queried by geometry (`zones_at`), never by membership mask — the u8
    /// mask is full — so it claims no bit.
    DerbyTrack,
    /// Java `JailZone` → `ZoneId.JAIL`: the GM prison (`gm_room.xml`). A jailed
    /// player is confined here — leaving triggers a teleport back (G31). Queried
    /// by geometry (`jail_zone_at`), never by membership mask — the u8 mask is
    /// full — so it claims no bit.
    Jail,
    /// Java `HqZone` → `ZoneId.HQ` (`castle_hq.xml`): the marked-out patches of
    /// a castle's battlefield where an attacking clan may plant its
    /// headquarters. `BuildCampSkillCondition` refuses the cast anywhere else,
    /// so without these a base camp could go up in the middle of the courtyard.
    /// Its `<stat name="castleId">` is held in [`Zone::castle_id`]; queried by
    /// geometry (`in_hq_zone`), so it claims no membership bit.
    Hq,
    /// Java `TaxZone` (`tax.xml`): the territory whose merchant trade feeds a
    /// castle's treasury. Its `<stat name="domainId">` is the castle id, held in
    /// [`Zone::castle_id`]. Java latches the zone onto every NPC standing in it
    /// (`Npc.setTaxZone`) and reads it back at sale time; the port queries it by
    /// geometry (`tax_castle_at`), so it claims no membership bit.
    Tax,
    /// Java `ResidenceTeleportZone` (`castle_teleport.xml`): the castle's
    /// owner-restart territory, whose `<spawn>` is where
    /// `Castle.oustAllPlayers` (the mass gatekeeper's `MASS_TELEPORT`) drops
    /// everyone standing in it. Queried by geometry, never by membership mask
    /// — the u8 mask is full — so it claims no bit.
    ResidenceTeleport,
    /// Java `CastleZone` → `ZoneId.CASTLE` (the 9 `CastleZone`s inside
    /// `castle_hall.xml`): the castle grounds. Read by `Creature.moveToLocation`
    /// as the *exception* to the water-movement branch — `isInWater` is
    /// `WATER && !CASTLE`, so a castle moat does not disable geodata or clamp
    /// the click distance the way open sea does. Queried by geometry, never by
    /// membership mask — the u8 mask is full — so it claims no bit.
    Castle,
    /// Java `FortZone` → `ZoneId.FORT` (`fortress_hall.xml`): a fortress'
    /// grounds, its id held in [`Zone::castle_id`]. Queried by geometry
    /// (`fort_zone_at`).
    Fort,
    /// Java `ConditionZone` (`no_drop_item.xml`, `no_bookmark.xml`): a zone
    /// whose whole behaviour is a pair of boolean `<stat>`s it latches onto the
    /// players inside — `NoItemDrop` (`ZoneId.NO_ITEM_DROP`, read by
    /// `RequestDropItem`) and `NoBookmark` (`ZoneId.NO_BOOKMARK`, read by My
    /// Teleports). The flags live in [`Zone::condition`]; queried by
    /// geometry (`no_item_drop_at`), never by membership mask — the u8 mask is
    /// full — so it claims no bit.
    Condition,
    /// Java `MotherTreeZone` → `ZoneId.MOTHER_TREE`: the Elven Village nursery
    /// and Devil's Isle healing pool. Carries its own HP/MP regen bonus, which
    /// the regen finalizers add *before* the sitting multiplier.
    MotherTree,
    /// Java `NoStoreZone` → `ZoneId.NO_STORE`: no private store, buy store,
    /// manufacture shop or buff shop may open here.
    NoStore,
    /// Java `NoSummonFriendZone` → `ZoneId.NO_SUMMON_FRIEND`: Summon Friend
    /// and its relatives refuse to reach into (or out of) this area.
    NoSummonFriend,
    /// Java `LandingZone` → `ZoneId.LANDING`: where a wyvern rider is low
    /// enough to dismiss their transform. The inverse of [`ZoneKind::NoLanding`],
    /// and a different gate — that one refuses *dismounting*, this one permits
    /// *untransforming*.
    Landing,
    /// Java `SayuneZone` (`sayune_zones.xml`): a Sayune jump point. Its
    /// `<stat name="mapId">` is held in [`Zone::sayune_map_id`].
    Sayune,
    /// Java `BalthusKnightZone` (`balthus_knight.xml`): a Balthus Knight who
    /// logs in here wakes in the camp instead.
    BalthusKnight,
    /// Java `TeleportZone` (`teleportzones.xml`): sends whoever steps in to a
    /// point of its own, held in [`Zone::teleport`].
    Teleport,
    /// Java `NoPvPZone` → `ZoneId.NO_PVP`: no player-versus-player fighting,
    /// like a peace zone but without a peace zone's other rules. The datapack
    /// ships none (the type is in `zones.xsd`). Queried by geometry
    /// (`space::zones::in_no_pvp`), no membership bit (mask full).
    NoPvp,
}

impl ZoneKind {
    /// Bit in a [`ZoneData::mask_at`] / `ZoneFlags` membership mask.
    pub fn bit(self) -> u8 {
        match self {
            ZoneKind::Peace => 1,
            ZoneKind::Water => 2,
            ZoneKind::NoRestart => 4,
            ZoneKind::Pvp => 8,
            ZoneKind::Siege => 16,
            // `ZoneId.ALTERED` — Java sets it on any player inside an
            // EffectZone. Nothing reads it yet, but the bit keeps the
            // membership mask complete so enter/exit diffs work.
            ZoneKind::Effect => 32,
            ZoneKind::Damage => 64,
            // `ScriptZone` has no `ZoneId` of its own in Java — it is addressed
            // by id, never by membership mask — so it claims no bit.
            ZoneKind::Script => 0,
            // `ZoneId.SWAMP` — read by the speed finalizer.
            ZoneKind::Swamp => 128,
            // Queried by geometry, not membership — no bit (like `Script`).
            ZoneKind::Fishing | ZoneKind::BalthusKnight => 0,
            // Same: the dismount gate asks "is this point inside one", and the
            // u8 mask has no free bit left anyway.
            ZoneKind::NoLanding => 0,
            // All four of row 10's kinds are asked "is this point inside one"
            // at the moment of the action (open a store, cast Summon Friend,
            // untransform) or need the *zone* rather than the flag (the mother
            // tree's regen bonus), so none of them claims a bit — which is just
            // as well, since the `u8` mask has been full since `Swamp` took the
            // last one.
            ZoneKind::MotherTree
            | ZoneKind::NoStore
            | ZoneKind::NoSummonFriend
            | ZoneKind::Landing => 0,
            // Queried by geometry (`clan_hall_at`), no membership bit.
            ZoneKind::ClanHall => 0,
            // Queried by geometry (`zones_at`), no membership bit (u8 mask full).
            ZoneKind::DerbyTrack => 0,
            // Queried by geometry (`jail_zone_at`), no membership bit (mask full).
            ZoneKind::Jail => 0,
            // Queried by geometry (`residence_teleport_zone`), no bit (mask full).
            ZoneKind::ResidenceTeleport => 0,
            // Queried by geometry (`in_hq_zone`), no membership bit (mask full).
            ZoneKind::Hq => 0,
            // Queried by geometry (`tax_castle_at`), no bit (mask full).
            ZoneKind::Tax => 0,
            // Queried by geometry (`in_castle_zone`), no bit (mask full).
            ZoneKind::Castle => 0,
            // Queried by geometry (`fort_zone_at`), no bit (mask full).
            ZoneKind::Fort => 0,
            // Queried by geometry (`no_item_drop_at`), no bit (mask full).
            ZoneKind::Condition => 0,
            // `ZoneId.SAYUNE` is set only for a player who qualified on entry,
            // so it lives on `ZoneFlags::sayune`, not in the geometry mask.
            ZoneKind::Sayune => 0,
            // Its members are on `TeleportZones`.
            ZoneKind::Teleport => 0,
            // Queried by geometry (`in_no_pvp`), no bit (mask full).
            ZoneKind::NoPvp => 0,
        }
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Zone {
    /// `<zone id="…">`. Scripts address zones by this (`getZoneById(12012)` is
    /// Queen Ant's lair), so it is kept even though the spatial lookups don't
    /// need it. `0` when the file omits it.
    pub id: i32,
    pub name: String,
    pub kind: ZoneKind,
    pub territory: Territory,
    /// `<stat name="castleId">` for `SiegeZone`s; 0 otherwise.
    pub castle_id: i32,
    /// `<stat name="clanHallId">` for `ClanHallZone`s; 0 otherwise.
    pub clan_hall_id: i32,
    /// `EffectZone` parameters; `None` for every other kind.
    pub effect: Option<EffectZoneParams>,
    /// `DamageZone` parameters; `None` for every other kind.
    pub damage: Option<DamageZoneParams>,
    /// `SwampZone` move-speed multiplier; `None` for every other kind.
    pub swamp: Option<SwampZoneParams>,
    /// `ConditionZone` flags; `None` for every other kind.
    pub condition: Option<ConditionZoneParams>,
    /// `MotherTreeZone` parameters; `None` for every other kind.
    pub mother_tree: Option<MotherTreeParams>,
    /// `SayuneZone`'s `mapId` (`-1` unset, Java's default).
    pub sayune_map_id: i32,
    /// `default_enabled` false on a `SayuneZone`: shut until a script opens it
    /// in its instance.
    pub sayune_shut: bool,
    /// `TeleportZone` parameters; `None` for every other kind.
    pub teleport: Option<TeleportZoneParams>,
    /// The base `ZoneType` parameters (`isAffected`) and the few per-kind
    /// flags that have no params struct of their own.
    pub rules: ZoneRules,
}

/// Java `ZoneType`'s own parameters, which gate `revalidateInZone` through
/// `isAffected`, plus the per-kind flags that need no struct of their own.
///
/// `check_affected` is Java's `_checkAffected`: set by any `<stat>` that
/// reaches `ZoneType.setParameter` (a kind's own parameters do not), and by
/// the `EffectZone`/`DamageZone` constructors' `setTargetType(Playable)`. Only
/// a zone that has it filters who it affects — and one that does affects no
/// creature in an instance unless its `instanceId` names that instance's
/// template.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ZoneRules {
    pub check_affected: bool,
    /// `instanceId` as `ZoneType` reads it (0: the open world).
    pub instance_template_id: i32,
    /// `affectedRace` (Java `Race` ordinals); empty for any race.
    pub races: Vec<i32>,
    /// `affectedLvlMin` / `affectedLvlMax` (Java defaults 0 and 255).
    pub min_level: i32,
    pub max_level: i32,
    /// `default_enabled = false` on a kind with no params struct of its own
    /// (`NoRestartZone`, `ScriptZone`).
    pub disabled: bool,
    /// `PeaceZone`'s `allowStore = false`: the zone also hands out NO_STORE.
    pub no_store: bool,
    /// `NoRestartZone`'s `restartTime` and `restartAllowedTime`, in ms.
    pub restart_time_ms: i64,
    pub restart_allowed_time_ms: i64,
}

/// Java `TeleportZone`'s `<stat>`s.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct TeleportZoneParams {
    /// `oustX`, `oustY`, `oustZ`.
    pub to: (i32, i32, i32),
    /// `instanceId`: the instance template it works in, 0 for the open world.
    pub template_id: i32,
}

/// Java `MotherTreeZone`'s four `<stat>`s. The regen pair is what the HP/MP
/// finalizers add; the message pair fires on the zone boundary.
///
/// `affectedRace` on the Elven Village zones is not one of them: it falls
/// through to `ZoneType.setParameter` ([`ZoneRules::races`]), and `isAffected`
/// then lists elves only — a dwarf in the nursery gets neither the messages nor
/// the bonus.
#[derive(Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
pub struct MotherTreeParams {
    pub hp_regen_bonus: i32,
    pub mp_regen_bonus: i32,
    /// `enterMsgId` / `leaveMsgId`; 0 when the zone declares none.
    pub enter_msg_id: i32,
    pub leave_msg_id: i32,
}

/// Java `ConditionZone`'s two `<stat>`s. Both default to **false** (the Java
/// field initialisers), so a `ConditionZone` that declares neither latches
/// nothing — the file decides which flag the zone carries.
#[derive(Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
pub struct ConditionZoneParams {
    /// `NoItemDrop` → `ZoneId.NO_ITEM_DROP`: `RequestDropItem` refuses the
    /// drop with `THAT_ITEM_CANNOT_BE_DISCARDED` while standing here.
    pub no_item_drop: bool,
    /// `NoBookmark` → `ZoneId.NO_BOOKMARK`: My Teleports can neither save
    /// nor use a location here (`Player.teleportBookmarkCondition`).
    pub no_bookmark: bool,
}

/// Java `DamageZone`'s `<stat>` block. Defaults are the Java field
/// initialisers — note **`damageHPPerSec` defaults to 200 and no zone in this
/// dist overrides it**, so every damage zone here hits for 200.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DamageZoneParams {
    pub hp_per_tick: i32,
    pub mp_per_tick: i32,
    /// `initialDelay` (Java `_startTask`, default 10 ms).
    pub initial_delay: i32,
    /// `reuse` (Java `_reuseTask`, default 5000 ms).
    pub reuse: i32,
    pub enabled: bool,
    /// `castleId` — a castle trap, live only while that castle's siege runs
    /// (and never against that castle's own defenders).
    pub castle_id: i32,
}

/// Java `SwampZone`. `move_bonus` defaults to 0.5; this dist uses 0.2.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SwampZoneParams {
    pub move_bonus: f64,
    pub enabled: bool,
    pub castle_id: i32,
    /// `eventId`: the `OnEventTrigger` a player is sent on entering (on) and
    /// leaving (off); 0 for none. Only the castle swamps set it.
    pub event_id: i32,
}

/// Java `EffectZone`'s `<stat>` block. Defaults are the Java field
/// initialisers (`_chance = 100`, `_initialDelay = 0`, `_reuse = 30000`).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct EffectZoneParams {
    /// `skillIdLvl` — `id-lvl;id-lvl;` pairs, all cast together.
    pub skills: Vec<(i32, i32)>,
    /// `chance` — rolled per creature per tick, not per skill.
    pub chance: i32,
    /// `initialDelay` (ms) before the zone's first tick.
    pub initial_delay: i32,
    /// `reuse` (ms) between ticks.
    pub reuse: i32,
    /// `default_enabled` — a disabled zone ticks nothing until something
    /// enables it (siege scripts). Java's `_enabled` defaults to **true**.
    pub enabled: bool,
    /// Derived from `targetClass`: does this zone's tick reach players at all?
    ///
    /// Java tracks only creatures of `targetClass` (default `Creature`, i.e.
    /// everyone) as being "inside", and the tick *additionally* requires
    /// `isPlayer()`. So the 27 zones declaring `targetClass="Npc"` cast on
    /// **nobody**. Kept explicit so that stays true here rather than being
    /// accidentally revived.
    pub casts_on_players: bool,
    /// `removeEffectsOnExit` — strip the zone's own skills when leaving.
    pub remove_effects_on_exit: bool,
    /// `showDangerIcon` (Java `_isShowDangerIcon`, default **true**): standing
    /// inside lights the danger-area icon (`ZoneId.DANGER_AREA`, the 0x02 bit
    /// of `EtcStatusUpdate`).
    pub show_danger_icon: bool,
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct ZoneData {
    pub zones: Vec<Zone>,
    /// Zone-grid cell → indexes into `zones` whose bounds overlap the cell.
    grid: rustc_hash::FxHashMap<(i32, i32), Vec<u32>>,
    /// castle id → its `ResidenceTeleportZone`'s `<spawn>` points (Java
    /// `ZoneRespawn._spawnLocs`), kept beside the zones because only this one
    /// kind carries them.
    residence_teleport_spawns: rustc_hash::FxHashMap<i32, Vec<(i32, i32, i32)>>,
}

impl ZoneData {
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
            // `no_landing.xml` is uniformly `NoLandingZone` — where a wyvern
            // rider is refused a dismount.
            ("no_landing.xml", ZoneKind::NoLanding),
            // `pvp.xml` is uniformly `ArenaZone`, so the filename→kind mapping
            // is correct. `underground_coliseum.xml` mixes zone types and needs
            // per-zone `type=` parsing before it can be loaded — deferred.
            ("pvp.xml", ZoneKind::Pvp),
            // `castle_siege.xml` is uniformly `SiegeZone`; each zone's `castleId`
            // stat ties it to its castle's siege.
            ("castle_siege.xml", ZoneKind::Siege),
            // `fortress_siege.xml` is the same for the fortresses (`fortId`).
            ("fortress_siege.xml", ZoneKind::Siege),
            // Files carrying `EffectZone`s. Several mix zone types, which is
            // why the parser now reads each zone's own `type=` and skips the
            // kinds that aren't ported — the mapping below is only a fallback.
            ("effect.xml", ZoneKind::Effect),
            ("cleft.xml", ZoneKind::Effect),
            ("devil_isle.xml", ZoneKind::Effect),
            ("plains_of_the_lizardmen.xml", ZoneKind::Effect),
            ("zone.xml", ZoneKind::Effect),
            ("underground_coliseum.xml", ZoneKind::Effect),
            // `ScriptZone` files. These carry no behaviour of their own — the
            // zones exist to be addressed by id from a script — but they must
            // be *loaded* or `by_id` finds nothing, which is how zone 12012
            // (Queen Ant's lair) was missing on the first run of this slice.
            ("custom_script.xml", ZoneKind::Script),
            ("dummy.xml", ZoneKind::Script),
            ("damage.xml", ZoneKind::Damage),
            ("castle_trap.xml", ZoneKind::Damage),
            ("swamp.xml", ZoneKind::Swamp),
            // `clan_hall.xml` is uniformly `ClanHallZone`; each zone's
            // `clanHallId` stat ties it to its residence.
            ("clan_hall.xml", ZoneKind::ClanHall),
            // `gm_room.xml` is uniformly `JailZone` — the GM prison a jailed
            // player is confined to (G31).
            ("gm_room.xml", ZoneKind::Jail),
            // `castle_teleport.xml` is uniformly `ResidenceTeleportZone` — the
            // owner-restart territory the mass gatekeeper ousts people from
            // (`territory_war_teleport.xml` is the later-chronicle sibling and
            // is deliberately not loaded).
            ("castle_teleport.xml", ZoneKind::ResidenceTeleport),
            // `tax.xml` is uniformly `TaxZone` — the trade territory whose
            // purchases pay tax into `domainId`'s castle treasury.
            ("tax.xml", ZoneKind::Tax),
            // `castle_hq.xml` is uniformly `HqZone` — the patches of each
            // battlefield where an attacker may plant its headquarters.
            // `fortress_hq.xml` is the fortresses' sibling; the territory-war
            // one (`territory_war_hq.xml`) has no war to serve.
            ("castle_hq.xml", ZoneKind::Hq),
            ("fortress_hq.xml", ZoneKind::Hq),
            // Java loads every file, so `territory_war_hq.xml`'s 19 `HqZone`s
            // hand out `ZoneId.HQ` too (their `territoryId` is swallowed).
            ("territory_war_hq.xml", ZoneKind::Hq),
            // `castle_hall.xml` is uniformly `CastleZone` (9 of them, one per
            // castle) — `ZoneId.CASTLE`, which `Creature.moveToLocation` reads
            // as the exception to its water branch. Its `<spawn>` list is the
            // owner/other restart points, which nothing consumes yet.
            ("castle_hall.xml", ZoneKind::Castle),
            // `fortress_hall.xml` is uniformly `FortZone` — `ZoneId.FORT`.
            ("fortress_hall.xml", ZoneKind::Fort),
            // `no_drop_item.xml` is uniformly `ConditionZone` carrying
            // `NoItemDrop` — the areas (bascule bridge, Underground Coliseum,
            // …) where `RequestDropItem` must refuse. `no_bookmark.xml` is the
            // sibling file carrying `NoBookmark`, which My Teleports refuse.
            ("no_drop_item.xml", ZoneKind::Condition),
            ("no_bookmark.xml", ZoneKind::Condition),
            // Row 10's four kinds, each in a file of its own bar the mother
            // trees, which `ssq.xml` also carries.
            ("elven_mother_tree.xml", ZoneKind::MotherTree),
            // `<list enabled="false">`: Java loads none of its 18 NoStore
            // zones, and neither does `parse_str`.
            ("custom_no_store.xml", ZoneKind::NoStore),
            ("no_summon_friend.xml", ZoneKind::NoSummonFriend),
            ("landing.xml", ZoneKind::Landing),
            ("sayune_zones.xml", ZoneKind::Sayune),
            ("teleportzones.xml", ZoneKind::Teleport),
            ("balthus_knight.xml", ZoneKind::BalthusKnight),
            // Java loads every file of `data/zones`. These three mix kinds
            // (each zone's own `type=` wins): Krateis Cube's 3 peace, 3 arena
            // and 3 no-restart zones; the CTF event's 2 arenas; and the Seven
            // Signs main event's 30 no-restart, 6 peace and 10 mother-tree
            // zones, which Java has whether or not the event runs.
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
            grid: Default::default(),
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
    pub fn empty() -> Self {
        Self::default()
    }

    /// Test/synthetic hook: register a zone directly and re-index.
    pub fn insert(&mut self, zone: Zone) {
        self.zones.push(zone);
        self.build_grid();
    }

    /// Java `ZoneManager` registration: each zone lands in every grid cell
    /// its bounding box overlaps.
    fn build_grid(&mut self) {
        self.grid.clear();
        for (i, zone) in self.zones.iter().enumerate() {
            let (x1, x2, y1, y2) = zone.territory.bounds();
            for cx in (x1 >> ZONE_SHIFT)..=(x2 >> ZONE_SHIFT) {
                for cy in (y1 >> ZONE_SHIFT)..=(y2 >> ZONE_SHIFT) {
                    self.grid.entry((cx, cy)).or_default().push(i as u32);
                }
            }
        }
    }

    /// Every loaded zone containing the point (`ZoneRegion.getZones` +
    /// `ZoneType.isInsideZone(x, y, z)` — 2D shape + the z band).
    pub fn zones_at(&self, x: i32, y: i32, z: i32) -> impl Iterator<Item = &Zone> {
        self.zones_at_xy(x, y)
            .filter(move |zn| z >= zn.territory.min_z && z <= zn.territory.max_z)
    }

    /// Java `ZoneManager.getZones(x, y)`: every zone whose 2D shape holds the
    /// point. `ZoneType.isInsideZone(x, y)` tests at the zone's own high z, so
    /// the z band never excludes anything.
    pub fn zones_at_xy(&self, x: i32, y: i32) -> impl Iterator<Item = &Zone> {
        self.grid
            .get(&(x >> ZONE_SHIFT, y >> ZONE_SHIFT))
            .into_iter()
            .flatten()
            .map(|&i| &self.zones[i as usize])
            .filter(move |zn| zn.territory.contains_2d(x, y))
    }

    /// Indices (into [`Self::zones`]) of every zone containing the point.
    /// The effect-zone tick needs the index, not just the zone, so it can key
    /// each zone's own reuse timer.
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

    /// `ZoneKind` membership bits at a point — what `revalidate_zones` diffs.
    /// A siege zone of no residence (Gainak's) adds nothing: Java's
    /// `SiegeZone.onEnter` sets no flag while its siege is off, and the
    /// `GainakSiege` script's war is applied with the zone config.
    pub fn mask_at(&self, x: i32, y: i32, z: i32) -> u8 {
        self.zones_at(x, y, z)
            .filter(|zn| !is_castleless_siege(zn))
            .fold(0, |m, zn| m | zn.kind.bit())
    }

    /// The castle id of the `SiegeZone` covering the point, if any (Java
    /// `getZone(x, y, z, SiegeZone.class).getSiege().getCastle()`).
    pub fn siege_castle_at(&self, x: i32, y: i32, z: i32) -> Option<i32> {
        self.zones_at(x, y, z)
            .find(|zn| zn.kind == ZoneKind::Siege && zn.castle_id > 0 && !is_fort(zn.castle_id))
            .map(|zn| zn.castle_id)
    }

    /// Java `FortManager.getFort(x, y, z)`: the fortress whose `SiegeZone`
    /// covers the point.
    pub fn siege_fort_at(&self, x: i32, y: i32, z: i32) -> Option<i32> {
        self.zones_at(x, y, z)
            .find(|zn| zn.kind == ZoneKind::Siege && is_fort(zn.castle_id))
            .map(|zn| zn.castle_id)
    }

    /// Every castle and fortress whose `SiegeZone` covers the point.
    pub fn siege_residences_at(&self, x: i32, y: i32, z: i32) -> impl Iterator<Item = i32> {
        self.zones_at(x, y, z)
            .filter(|zn| zn.kind == ZoneKind::Siege && zn.castle_id > 0)
            .map(|zn| zn.castle_id)
    }

    /// The fortress whose grounds (`FortZone`) cover the point.
    pub fn fort_zone_at(&self, x: i32, y: i32, z: i32) -> Option<i32> {
        self.zones_at(x, y, z)
            .find(|zn| zn.kind == ZoneKind::Fort)
            .map(|zn| zn.castle_id)
    }

    /// Java `FortManager.findNearestFort(obj)` — `Npc.getFort()`.
    pub fn nearest_fort_at(&self, x: i32, y: i32, z: i32) -> Option<i32> {
        self.siege_fort_at(x, y, z)
            .or_else(|| self.nearest_siege_zone(x, y, is_fort))
    }

    fn nearest_siege_zone(&self, x: i32, y: i32, wanted: fn(i32) -> bool) -> Option<i32> {
        // Java walks its residences by id (`ConcurrentSkipListMap`) and keeps
        // the best distance as a `long`: `if (maxDistance > distance)
        // maxDistance = (long) distance`. So a later residence less than a
        // unit nearer than the truncated best is not taken.
        let mut zones: Vec<&Zone> = self
            .zones
            .iter()
            .filter(|zn| zn.kind == ZoneKind::Siege && wanted(zn.castle_id))
            .collect();
        zones.sort_by_key(|zn| zn.castle_id);
        let (mut best, mut max_distance) = (None, i64::MAX);
        for zn in zones {
            let distance = zn.territory.distance_to_zone_2d(x, y);
            if (max_distance as f64) > distance {
                max_distance = distance as i64;
                best = Some(zn.castle_id);
            }
        }
        best
    }

    /// Java `CastleManager.findNearestCastle(obj)` — the castle whose
    /// `SiegeZone` covers the point, else the castle whose zone is closest by
    /// `Castle.getDistance` (`ZoneForm.getDistanceToZone`: 2D, corner-distance).
    /// `Npc.getCastle()` resolves through here, so this is what names the
    /// castle in the Mammon spawn announce and gates the castle-service NPCs.
    ///
    /// Zones carrying no `castleId` (Gainak's, which `GainakSiege` runs)
    /// belong to no castle and are skipped — Java iterates castles, not zones.
    pub fn nearest_castle_at(&self, x: i32, y: i32, z: i32) -> Option<i32> {
        if let Some(id) = self.siege_castle_at(x, y, z) {
            return Some(id);
        }
        self.nearest_siege_zone(x, y, |id| id > 0 && !is_fort(id))
    }

    /// A castle's `ResidenceTeleportZone` (Java `Castle.getTeleZone()`) — the
    /// owner-restart territory the mass gatekeeper ousts players from.
    pub fn residence_teleport_zone(&self, castle_id: i32) -> Option<&Zone> {
        self.zones
            .iter()
            .find(|zn| zn.kind == ZoneKind::ResidenceTeleport && zn.castle_id == castle_id)
    }

    /// That zone's `<spawn>` points — where the ousted land
    /// (`ZoneRespawn.getSpawnLoc()` picks one at random).
    pub fn residence_teleport_spawns(&self, castle_id: i32) -> &[(i32, i32, i32)] {
        self.residence_teleport_spawns
            .get(&castle_id)
            .map_or(&[][..], |v| v.as_slice())
    }

    /// The clan hall whose interior contains `(x, y, z)` (Java
    /// `ClanHallZone.getResidenceId` via `ZoneManager`), if any.
    pub fn clan_hall_at(&self, x: i32, y: i32, z: i32) -> Option<i32> {
        self.zones_at(x, y, z)
            .find(|zn| zn.kind == ZoneKind::ClanHall)
            .map(|zn| zn.clan_hall_id)
    }

    /// Whether `(x, y, z)` is inside a `CastleZone` (Java
    /// `isInsideZone(ZoneId.CASTLE)`). Read by the movement code as the
    /// exception to the water branch: `isInWater = WATER && !CASTLE`, so a
    /// castle's moat still slows you down (that's the plain WATER bit) but
    /// keeps geodata and pathfinding on.
    pub fn in_castle_zone(&self, x: i32, y: i32, z: i32) -> bool {
        self.zones_at(x, y, z).any(|zn| zn.kind == ZoneKind::Castle)
    }

    /// The castle whose residence `CastleZone` contains `(x, y, z)`, if any
    /// (Java `ZoneManager.getZone(player, CastleZone.class).getResidenceId()`).
    pub fn castle_zone_at(&self, x: i32, y: i32, z: i32) -> Option<i32> {
        self.zones_at(x, y, z)
            .find(|zn| zn.kind == ZoneKind::Castle && zn.castle_id > 0)
            .map(|zn| zn.castle_id)
    }

    /// Whether `(x, y, z)` is inside a `NoLandingZone` (Java
    /// `isInsideZone(ZoneId.NO_LANDING)`) — a wyvern rider cannot dismount
    /// here.
    pub fn in_no_landing_zone(&self, x: i32, y: i32, z: i32) -> bool {
        self.zones_at(x, y, z)
            .any(|zn| zn.kind == ZoneKind::NoLanding)
    }

    /// Whether `(x, y, z)` is inside a `JailZone` (Java `isInsideZone(ZoneId
    /// .JAIL)`) — the confinement check for jailed players (G31).
    pub fn in_jail_zone(&self, x: i32, y: i32, z: i32) -> bool {
        self.zones_at(x, y, z).any(|zn| zn.kind == ZoneKind::Jail)
    }

    /// Which TvT headquarters peace zone covers `(x, y, z)` — `1` for
    /// `colosseum_peace1` (blue), `2` for `colosseum_peace2` (red), `0` for
    /// neither. Java holds the two `ZoneType`s by name and compares identity;
    /// the port resolves the same two names by geometry.
    pub fn tvt_hq_zone_at(&self, x: i32, y: i32, z: i32) -> u8 {
        self.zones_at(x, y, z)
            .find_map(|zn| match zn.name.as_str() {
                "colosseum_peace1" => Some(1),
                "colosseum_peace2" => Some(2),
                _ => None,
            })
            .unwrap_or(0)
    }

    /// The castle whose `TaxZone` covers `(x, y, z)` — Java `Npc.getTaxCastle()`
    /// via the zone the NPC stands in. `None` outside every tax zone, which is
    /// where most of the map is (only the nine castle territories are covered).
    pub fn tax_castle_at(&self, x: i32, y: i32, z: i32) -> Option<i32> {
        self.zones_at(x, y, z)
            .find(|zn| zn.kind == ZoneKind::Tax)
            .map(|zn| zn.castle_id)
    }

    /// Java `isInsideZone(ZoneId.NO_SUMMON_FRIEND)` from the zones that always
    /// set it: a `NoSummonFriendZone` and a `ResidenceTeleportZone` (its
    /// "FIXME: Custom ?" flag). An active `SiegeZone` adds it too, which needs
    /// the siege state (`zones::in_no_summon_friend`).
    pub fn in_no_summon_friend_zone(&self, x: i32, y: i32, z: i32) -> bool {
        self.zones_at(x, y, z).any(|zn| {
            matches!(
                zn.kind,
                ZoneKind::NoSummonFriend | ZoneKind::ResidenceTeleport
            )
        })
    }

    /// Java `ZoneManager.getZone(creature, SayuneZone.class)` — the index
    /// (into [`Self::zones`]) of the first Sayune zone covering the point.
    pub fn sayune_zone_at(&self, x: i32, y: i32, z: i32) -> Option<usize> {
        self.zone_indices_at(x, y, z)
            .find(|&i| self.zones[i].kind == ZoneKind::Sayune)
    }

    /// Java `isInsideZone(ZoneId.LANDING)`.
    pub fn in_landing_zone(&self, x: i32, y: i32, z: i32) -> bool {
        self.zones_at(x, y, z)
            .any(|zn| zn.kind == ZoneKind::Landing)
    }

    /// Java `isInsideZone(ZoneId.HQ)` — any headquarters area covers this
    /// point (`BuildCampSkillCondition`'s last gate). Java never asks which
    /// residence the area belongs to.
    pub fn in_hq_zone(&self, x: i32, y: i32, z: i32) -> bool {
        self.zones_at(x, y, z).any(|zn| zn.kind == ZoneKind::Hq)
    }

    /// Java `isInsideZone(ZoneId.NO_BOOKMARK)` — a `ConditionZone` declaring
    /// `NoBookmark` covers this point, so My Teleports refuse it.
    pub fn no_bookmark_at(&self, x: i32, y: i32, z: i32) -> bool {
        self.zones_at(x, y, z)
            .any(|zn| zn.condition.is_some_and(|c| c.no_bookmark))
    }

    /// Java `isInsideZone(ZoneId.NO_ITEM_DROP)` — a `ConditionZone` declaring
    /// `NoItemDrop` covers this point, so `RequestDropItem` must refuse.
    pub fn no_item_drop_at(&self, x: i32, y: i32, z: i32) -> bool {
        self.zones_at(x, y, z)
            .any(|zn| zn.condition.is_some_and(|c| c.no_item_drop))
    }
}

/// Castles are residences 1 to 9, fortresses 101 to 121.
pub fn is_fort(residence_id: i32) -> bool {
    residence_id > 100
}

/// A `SiegeZone` of no castle or fortress: Gainak's, which only the
/// `GainakSiege` script switches on.
fn is_castleless_siege(zone: &Zone) -> bool {
    zone.kind == ZoneKind::Siege && zone.castle_id == 0
}

/// Map a `type="…"` attribute to a [`ZoneKind`]. `None` for kinds not ported
/// yet, so mixed files can be read without pulling in unported behaviour.
fn kind_from_type(ty: &str) -> Option<ZoneKind> {
    Some(match ty {
        "PeaceZone" => ZoneKind::Peace,
        "NoLandingZone" => ZoneKind::NoLanding,
        "WaterZone" => ZoneKind::Water,
        "FishingZone" => ZoneKind::Fishing,
        "NoRestartZone" => ZoneKind::NoRestart,
        "ArenaZone" => ZoneKind::Pvp,
        "SiegeZone" => ZoneKind::Siege,
        "EffectZone" => ZoneKind::Effect,
        "DamageZone" => ZoneKind::Damage,
        "SwampZone" => ZoneKind::Swamp,
        // `ScriptZone` carries no behaviour of its own — it exists to be looked
        // up **by id** from a script (`ZoneManager.getZoneById`). The grand-boss
        // scripts use it for `isInsideZone` and `movePlayersTo`; 133 ship here.
        "ScriptZone" => ZoneKind::Script,
        "ClanHallZone" => ZoneKind::ClanHall,
        "DerbyTrackZone" => ZoneKind::DerbyTrack,
        "JailZone" => ZoneKind::Jail,
        "ResidenceTeleportZone" => ZoneKind::ResidenceTeleport,
        "CastleZone" => ZoneKind::Castle,
        "FortZone" => ZoneKind::Fort,
        "TaxZone" => ZoneKind::Tax,
        "HqZone" => ZoneKind::Hq,
        "ConditionZone" => ZoneKind::Condition,
        "MotherTreeZone" => ZoneKind::MotherTree,
        "NoStoreZone" => ZoneKind::NoStore,
        "NoSummonFriendZone" => ZoneKind::NoSummonFriend,
        "LandingZone" => ZoneKind::Landing,
        "SayuneZone" => ZoneKind::Sayune,
        "TeleportZone" => ZoneKind::Teleport,
        "BalthusKnightZone" => ZoneKind::BalthusKnight,
        "NoPvPZone" => ZoneKind::NoPvp,
        _ => return None,
    })
}

/// Whether the kind's own `setParameter` takes the `<stat>` — one it does not
/// falls through to `ZoneType.setParameter`, which sets `_checkAffected`.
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

/// `skillIdLvl="4150-7;4148-1;"` → `[(4150, 7), (4148, 1)]`.
fn parse_skill_id_lvl(raw: &str) -> Vec<(i32, i32)> {
    raw.split(';')
        .filter_map(|pair| {
            let (id, lvl) = pair.trim().split_once('-')?;
            Some((id.trim().parse().ok()?, lvl.trim().parse().ok()?))
        })
        .collect()
}

/// One file of the load list, read as `kind`.
fn add_file(
    content: &str,
    kind: ZoneKind,
    zones: &mut Vec<Zone>,
    residence_teleport_spawns: &mut rustc_hash::FxHashMap<i32, Vec<(i32, i32, i32)>>,
) {
    let before = zones.len();
    parse_str(content, kind, zones, residence_teleport_spawns);
    // The two `ScriptZone` files are pulled in *only* for their script
    // zones, and for Gainak's `SiegeZone` (`custom_script.xml`, no
    // `castleId`), which the `GainakSiege` script switches on and off.
    // It claims no membership bit by geometry (see `mask_at`): the
    // script's war is what makes it a combat zone. Adding a file for
    // one kind must not change behaviour for another.
    if kind == ZoneKind::Script {
        let kept: Vec<Zone> = zones
            .split_off(before)
            .into_iter()
            .filter(|z| z.kind == ZoneKind::Script || is_castleless_siege(z))
            .collect();
        zones.extend(kept);
    }
}

/// `kind` is the filename-derived fallback for files that predate per-zone
/// `type=` parsing; a zone's own `type=` attribute always wins.
fn parse_str(
    content: &str,
    kind: ZoneKind,
    out: &mut Vec<Zone>,
    spawns_out: &mut rustc_hash::FxHashMap<i32, Vec<(i32, i32, i32)>>,
) {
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
                            // `ZoneNPoly` / `ZoneCuboid` store `Math.min/max`
                            // of the two bounds, so a file that swaps them
                            // (Belis' script zone has minZ -8000, maxZ -8700)
                            // still works; `ZoneCylinder` keeps them as given.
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
            // `ZoneManager.parseDocument`: a `<list enabled="false">` file
            // (`custom_no_store.xml`) is skipped whole.
            "list" if attr_str(&e, "enabled").as_deref() == Some("false") => return,
            "zone" => {
                let min_z = attr_i32(&e, "minZ").unwrap_or(i32::MIN);
                let max_z = attr_i32(&e, "maxZ").unwrap_or(i32::MAX);
                // A zone's own `type=` wins; the filename mapping is the
                // fallback for the single-type files.
                let kind = attr_str(&e, "type")
                    .as_deref()
                    .and_then(kind_from_type)
                    .unwrap_or(kind);
                // The defaults of Java's `DamageZone` and `EffectZone`.
                let (initial_delay, reuse) = match kind {
                    ZoneKind::Damage => (10, 5_000),
                    _ => (0, 30_000),
                };
                cur = Some(Pending {
                    id: attr_i32(&e, "id").unwrap_or(0),
                    name: attr_str(&e, "name").unwrap_or_default(),
                    shape: attr_str(&e, "shape").unwrap_or_else(|| "NPoly".to_string()),
                    // Some zones have the two the wrong way round; every
                    // Java zone form sorts them.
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
                // `EffectZone` and `DamageZone` call `setTargetType(Playable)`
                // in their constructors, which sets `_checkAffected`.
                if let Some(p) = cur.as_mut()
                    && matches!(p.kind, ZoneKind::Effect | ZoneKind::Damage)
                {
                    p.rules.check_affected = true;
                }
                // A zone whose `type=` names a kind we don't port yet is
                // skipped outright rather than mis-filed under the fallback.
                if let Some(ty) = attr_str(&e, "type")
                    && kind_from_type(&ty).is_none()
                {
                    cur = None;
                }
            }
            // `<spawn X Y Z/>` — a `ResidenceTeleportZone`'s oust destination
            // (Java `ZoneRespawn._spawnLocs`).
            "spawn" => {
                if let Some(p) = cur.as_mut() {
                    p.spawns.push((
                        attr_i32(&e, "X").or_else(|| attr_i32(&e, "x")).unwrap_or(0),
                        attr_i32(&e, "Y").or_else(|| attr_i32(&e, "y")).unwrap_or(0),
                        attr_i32(&e, "Z").or_else(|| attr_i32(&e, "z")).unwrap_or(0),
                    ));
                }
            }
            // Zone files capitalize the node attributes (`X`/`Y`), unlike
            // the spawn territories' lowercase — accept either.
            "node" => {
                if let Some(p) = cur.as_mut() {
                    p.xs.push(attr_i32(&e, "X").or_else(|| attr_i32(&e, "x")).unwrap_or(0));
                    p.ys.push(attr_i32(&e, "Y").or_else(|| attr_i32(&e, "y")).unwrap_or(0));
                }
            }
            // `SiegeZone`s carry `<stat name="castleId" val="N"/>`; other zone
            // stats are still skipped (see module docs).
            "stat" => {
                let (Some(p), Some(name)) = (cur.as_mut(), attr_str(&e, "name")) else {
                    continue;
                };
                let val = attr_str(&e, "val").unwrap_or_default();
                if !kind_handles_stat(p.kind, &name) {
                    // `ZoneType.setParameter`: `_checkAffected = true`, then
                    // the base parameters.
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
                    // `ResidenceTeleportZone` names its castle `residenceId`.
                    "residenceId" if p.kind == ZoneKind::ResidenceTeleport => {
                        p.castle_id = val.parse().unwrap_or(0);
                    }
                    // `TaxZone` names its castle `domainId` (Java
                    // `TaxZone.setParameter` → `CastleManager.getCastleById`).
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
                    // `Boolean.parseBoolean`: anything but "true" is false.
                    "showDangerIcon" => p.show_danger_icon = val.eq_ignore_ascii_case("true"),
                    // `DamageZone.setParameter` reads `dmgHPSec`/`dmgMPSec`.
                    "dmgHPSec" if p.kind == ZoneKind::Damage => {
                        p.dmg_hp = val.parse().unwrap_or(p.dmg_hp);
                    }
                    "dmgMPSec" if p.kind == ZoneKind::Damage => {
                        p.dmg_mp = val.parse().unwrap_or(p.dmg_mp);
                    }
                    // `NoRestartZone`: seconds in the file, ms in the zone.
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
                    // `ConditionZone.setParameter` compares case-insensitively.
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
    /// Java `ZoneManager.getZoneById` — a script addressing a named region.
    ///
    /// The grand-boss scripts all open with one of these (`getZoneById(12012)`
    /// is Queen Ant's lair), so it is the entry point the whole `ai/bosses`
    /// family needs. Linear over the zone list: there are ~3k zones and this
    /// runs at script init, not per tick.
    pub fn by_id(&self, id: i32) -> Option<&Zone> {
        self.zones.iter().find(|z| z.id == id)
    }
}

impl Zone {
    /// Java `ZoneType.isInsideZone(x, y, z)`.
    pub fn contains(&self, x: i32, y: i32, z: i32) -> bool {
        z >= self.territory.min_z && z <= self.territory.max_z && self.territory.contains_2d(x, y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spawn_data::ZoneForm;

    /// One file read as `load_from` does, with the kind of its name.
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

    /// A zone over x to x + 100, y 0 to 100, z -100 to 100, with these
    /// `<stat>`s.
    fn square(id: i32, ty: &str, x: i32, stats: &[(&str, &str)]) -> String {
        let stats: String = stats
            .iter()
            .map(|(name, val)| format!(r#"<stat name="{name}" val="{val}" />"#))
            .collect();
        format!(
            r#"<zone id="{id}" type="{ty}" shape="Cuboid" minZ="-100" maxZ="100">{stats}
                <node X="{x}" Y="0" /><node X="{}" Y="100" />
            </zone>"#,
            x + 100
        )
    }

    /// The one zone of this type and these `<stat>`s.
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
            rules: Default::default(),
            teleport: None,
        });
        assert_eq!(data.mask_at(500, 500, 0), ZoneKind::Peace.bit());
        assert_eq!(data.mask_at(1500, 500, 0), 0);
        assert_eq!(data.mask_at(500, 500, 200), 0);
    }

    /// The three shapes with their edges and z bands, whichever way round the
    /// file gives them, over a map of several grid cells.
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

    /// A zone's own `type=` wins over the file's kind, a type the port does not
    /// know is skipped, and `<list enabled="false">` loads nothing.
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
        assert!(kinds(ZoneKind::Water, &off).is_empty());
    }

    /// A script file gives its `ScriptZone`s and the siege zone of no castle
    /// (Gainak's), which is in no membership mask: its script switches it.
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
        assert!(p.skills.is_empty());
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

    /// Java's `DamageZone` constructor: `_startTask = 10`, `_reuseTask = 5000`;
    /// a file that asks for 30 s gets 30 s.
    #[test]
    fn a_damage_zone_keeps_its_own_timers() {
        let timers = |stats: &[(&str, &str)]| {
            let p = zone("DamageZone", stats).damage.expect("params");
            (p.initial_delay, p.reuse)
        };
        assert_eq!(timers(&[("reuse", "30000")]).1, 30_000);
        assert_eq!(timers(&[]), (10, 5000));
    }

    /// `ConditionZone`, `MotherTreeZone`, `TeleportZone`, `SayuneZone`: the
    /// params struct is there for its own kind only.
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

    /// `ZoneType.setParameter` sets `_checkAffected`; a stat the kind takes
    /// itself never gets there. Effect and damage zones have it from the start.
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

        // `instanceId` is `NoRestartZone`'s own, `ZoneType`'s elsewhere.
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

    /// Each kind names its residence with a stat of its own; the lookups tell
    /// castles (1-9) from fortresses (101-121).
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

    /// Inside a siege zone its own castle answers; outside, the one with the
    /// nearest corner, the lower id on a tie.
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

    /// `ResidenceTeleportZone`: its `<spawn>`s are kept under its castle.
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
        assert!(data.residence_teleport_spawns(4).is_empty());
        assert!(data.in_no_summon_friend_zone(50, 50, 0));
    }
}
