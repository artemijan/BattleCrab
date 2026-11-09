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
//! (few) zones. Same structure here as a HashMap keyed by cell coordinate.
//!
//! `NoRestartZone`'s `restartTime`/`restartAllowedTime` `<stat>`s are not
//! stored: their only Java consumer is `onPlayerLoginInside`'s
//! "teleport home if you were away too long" — deferred with the flag's
//! other consumers (nothing in this Mobius version reads `ZoneId.NO_RESTART`
//! after it's set), so the zone only tracks membership for now.

use quick_xml::events::Event;
use tracing::info;

use super::spawn_data::Territory;
use crate::data::xml;
use crate::data::xml::{attr_i32, attr_str};

/// Java `ZoneManager.SHIFT_BY` (15) — zone-grid cells are one map tile, not
/// the 2048-unit visibility cells (`World::REGION_SHIFT` = 11).
const ZONE_SHIFT: i32 = 15;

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
    /// Java `PrisonZone` → `ZoneId.PRISON` (`prison.xml`): the Underground
    /// Labyrinth, which also sets `NO_BOOKMARK` and `NO_SUMMON_FRIEND`.
    /// Queried by geometry (`in_prison_zone`), so it claims no bit.
    Prison,
    /// Java `SiegeZone` with a `fortId` (`fortress_siege.xml`): a fortress's
    /// battlefield, a combat zone only while its siege runs. Queried by
    /// geometry (`in_fort_siege_zone`), so it claims no bit.
    FortSiege,
    /// Java `HqZone` → `ZoneId.HQ` (`castle_hq.xml`, `fortress_hq.xml`,
    /// `territory_war_hq.xml`): the marked-out patches of a battlefield where
    /// an attacking clan may plant its headquarters. `BuildCampSkillCondition`
    /// refuses the cast anywhere else. Java's `HqZone` drops the residence id
    /// it is given, so any patch serves any siege; queried by geometry
    /// (`in_hq_zone`), so it claims no membership bit.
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
    /// Java `ConditionZone` (`no_drop_item.xml`, `no_bookmark.xml`): a zone
    /// whose whole behaviour is a pair of boolean `<stat>`s it latches onto the
    /// players inside — `NoItemDrop` (`ZoneId.NO_ITEM_DROP`, read by
    /// `RequestDropItem`) and `NoBookmark` (`ZoneId.NO_BOOKMARK`, read by the
    /// revenge teleports). The flags live in [`Zone::condition`]; queried by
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
    /// Java `TimedHuntingZone` → `ZoneId.TIMED_HUNTING` (`timed_hunting.xml`):
    /// the area of an Essence time-limited hunting zone. Entering without
    /// time on the clock sends the player to town.
    TimedHunting,
    /// Java `TeleportZone` (`teleportzones.xml`): a player who becomes a member
    /// is teleported to the zone's oust point ([`Zone::teleport`]). The
    /// Ivory Tower Hellbound gates and the Garden of Authority exits.
    Teleport,
    /// Java `NoPvPZone` → `ZoneId.NO_PVP` (`no_pvp.xml`): no hostile action
    /// between playables (`isInsidePeaceZone`), no duel, and the no-PvP
    /// compass code. Membership edges set `ZoneFlags::no_pvp`, so it claims
    /// no bit.
    NoPvp,
    /// Java `OlympiadStadiumZone` (`olympiad_stadium.xml`): one of the four
    /// arenas. Each is gated by its `instanceId` to its stadiums' instances;
    /// its fighter and spectator spawns are kept in
    /// [`ZoneData::olympiad_stadiums`]. Claims no bit.
    OlympiadStadium,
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
            ZoneKind::Fishing => 0,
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
            // Queried by geometry (`in_prison_zone`), no membership bit.
            ZoneKind::Prison => 0,
            ZoneKind::FortSiege => 0,
            // Queried by geometry (`residence_teleport_zone`), no bit (mask full).
            ZoneKind::ResidenceTeleport => 0,
            // Queried by geometry (`hq_castle_at`), no membership bit (mask full).
            ZoneKind::Hq => 0,
            // Queried by geometry (`tax_castle_at`), no bit (mask full).
            ZoneKind::Tax => 0,
            // Queried by geometry (`in_castle_zone`), no bit (mask full).
            ZoneKind::Castle => 0,
            // Queried by geometry (`no_item_drop_at`), no bit (mask full).
            ZoneKind::Condition => 0,
            // `ZoneId.SAYUNE` is set only for a player who qualified on entry,
            // so it lives on `ZoneFlags::sayune`, not in the geometry mask.
            ZoneKind::Sayune => 0,
            // Queried by geometry (`in_timed_hunting_zone`); the player's
            // `ZoneId.TIMED_HUNTING` flag lives in `ZoneFlags::timed_hunting`.
            ZoneKind::TimedHunting => 0,
            // Acted on at membership time in `revalidate_zone`; no bit.
            ZoneKind::Teleport => 0,
            // `ZoneId.NO_PVP` is set by `onEnter` under `PeaceZoneMode`, so it
            // lives on `ZoneFlags::no_pvp`, not in the geometry mask.
            ZoneKind::NoPvp => 0,
            // Queried by geometry; no bit.
            ZoneKind::OlympiadStadium => 0,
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
    /// `<stat name="fortId">` for a fortress's `SiegeZone`; 0 otherwise.
    pub fort_id: i32,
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
    /// The base `ZoneType` membership gate. See [`ZoneGate`].
    pub gate: ZoneGate,
    /// `TeleportZone`'s `oustX/Y/Z`; `None` for every other kind.
    pub teleport: Option<(i32, i32, i32)>,
}

/// The parts of Java's `ZoneType.isAffected` that apply to a zone of any
/// kind: the enabled switch and the level bounds.
///
/// `check_affected` is Java's `_checkAffected`, set by **any** `<stat>` the
/// zone carries. A zone without stats skips `isAffected` entirely, so
/// switching it off at runtime does nothing. That is kept (Java quirk).
///
/// `default_enabled` is the load-time value. Scripts flip a zone at runtime
/// through `World::zone_enabled`, which is checked before this.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct ZoneGate {
    pub check_affected: bool,
    pub default_enabled: bool,
    /// `affectedLvlMin` (0 unset).
    pub min_level: i32,
    /// `affectedLvlMax` (`0xFF` unset).
    pub max_level: i32,
    /// `instanceId`: the instance template whose worlds the zone affects
    /// (0 for the overworld only).
    pub instance_template_id: i32,
}

impl Default for ZoneGate {
    fn default() -> Self {
        Self {
            check_affected: false,
            default_enabled: true,
            min_level: 0,
            max_level: 0xFF,
            instance_template_id: 0,
        }
    }
}

/// Java `MotherTreeZone`'s four `<stat>`s. The regen pair is what the HP/MP
/// finalizers add; the message pair fires on the zone boundary.
///
/// `affectedRace` also appears on the Elven Village zones and is **not** parsed
/// here — Java's `MotherTreeZone.setParameter` does not handle it either, so it
/// falls through to the base `ZoneType` bag that no consumer reads. An elf and
/// a dwarf standing in the nursery get the same bonus in Java, and do here.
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
    /// `NoBookmark` → `ZoneId.NO_BOOKMARK`: the revenge teleports refuse a
    /// killer standing here (`no_bookmark_at`).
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
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct ZoneData {
    pub zones: Vec<Zone>,
    /// Zone-grid cell → indexes into `zones` whose bounds overlap the cell.
    grid: std::collections::HashMap<(i32, i32), Vec<u32>>,
    /// castle id → its `ResidenceTeleportZone`'s `<spawn>` points (Java
    /// `ZoneRespawn._spawnLocs`), kept beside the zones because only this one
    /// kind carries them.
    residence_teleport_spawns: std::collections::HashMap<i32, Vec<(i32, i32, i32)>>,
    /// Every `OlympiadStadiumZone`, by ascending zone id.
    olympiad_stadiums: Vec<OlympiadStadiumZone>,
}

/// Java `OlympiadStadiumZone`'s locations: `parseLoc` files a
/// `type="spectatorSpawn"` point apart from the ordinary spawns.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct OlympiadStadiumZone {
    pub zone_id: i32,
    /// `<stat name="instanceId">`: the template each stadium instantiates.
    pub instance_template_id: i32,
    pub spawns: Vec<(i32, i32, i32)>,
    pub spectator_spawns: Vec<(i32, i32, i32)>,
}

impl ZoneData {
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(file_path: &str) -> Self {
        let mut zones = Vec::new();
        let mut residence_teleport_spawns = std::collections::HashMap::new();
        let mut olympiad_stadiums = Vec::new();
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
            // battlefield where an attacker may plant its headquarters — and
            // so are its fort-siege and territory-war siblings. Java loads all
            // three and `HqZone` ignores the residence they name, so any patch
            // is `ZoneId.HQ` (the Orc Fortress's battlefield lies in fort
            // 117's).
            ("castle_hq.xml", ZoneKind::Hq),
            ("fortress_hq.xml", ZoneKind::Hq),
            ("territory_war_hq.xml", ZoneKind::Hq),
            // `castle_hall.xml` is uniformly `CastleZone` (9 of them, one per
            // castle) — `ZoneId.CASTLE`, which `Creature.moveToLocation` reads
            // as the exception to its water branch. Its `<spawn>` list is the
            // owner/other restart points, which nothing consumes yet.
            ("castle_hall.xml", ZoneKind::Castle),
            // `no_drop_item.xml` is uniformly `ConditionZone` carrying
            // `NoItemDrop` — the areas (bascule bridge, Underground Coliseum,
            // …) where `RequestDropItem` must refuse. `no_bookmark.xml` is the
            // sibling file (1090 zones carrying `NoBookmark`, read by the
            // revenge teleports); `FrostLordCastleZone` also broadcasts to
            // one of them by name.
            ("no_drop_item.xml", ZoneKind::Condition),
            ("no_bookmark.xml", ZoneKind::Condition),
            // Row 10's four kinds, each in a file of its own bar the mother
            // trees. `ssq.xml`'s ten `MotherTreeZone`s are deliberately left
            // out with the rest of that file: they are the Seven Signs main
            // event's (`ssq_main_event_*`), and this dist has no Seven Signs.
            ("elven_mother_tree.xml", ZoneKind::MotherTree),
            ("custom_no_store.xml", ZoneKind::NoStore),
            ("no_summon_friend.xml", ZoneKind::NoSummonFriend),
            ("landing.xml", ZoneKind::Landing),
            ("sayune_zones.xml", ZoneKind::Sayune),
            ("timed_hunting.xml", ZoneKind::TimedHunting),
            // The Underground Labyrinth: its prison, arena and peace zones.
            ("prison.xml", ZoneKind::Prison),
            // The fortresses' battlefields; a `fortId` makes each a
            // `FortSiege`.
            ("fortress_siege.xml", ZoneKind::Siege),
            // The seven `TeleportZone`s.
            ("teleportzones.xml", ZoneKind::Teleport),
            // The 18 `NoPvPZone`s.
            ("no_pvp.xml", ZoneKind::NoPvp),
            // The four Olympiad arenas.
            ("olympiad_stadium.xml", ZoneKind::OlympiadStadium),
            // Hellbound: the island's script zone (`hellboud_island1`), the
            // Ivory Tower portal no-landing zones and the camp no-restart
            // zones. Every zone names its own type.
            ("hellbound.xml", ZoneKind::NoRestart),
        ] {
            let before = zones.len();
            parse_file(
                &format!("{file_path}data/zones/{file}"),
                kind,
                &mut zones,
                &mut residence_teleport_spawns,
                &mut olympiad_stadiums,
            );
            // The two `ScriptZone` files are pulled in *only* for their script
            // zones. They also contain unrelated kinds — `custom_script.xml`
            // ships a stray `SiegeZone` ("GainakSiege", a later-chronicle area
            // with no `castleId`) — and letting those through would set the
            // Siege membership bit on players standing there, which
            // `death.rs`'s free-death-zone check reads: dying in Gainak would
            // silently skip the exp penalty. Adding a file for one kind must
            // not change behaviour for another.
            if kind == ZoneKind::Script {
                let kept: Vec<Zone> = zones
                    .split_off(before)
                    .into_iter()
                    .filter(|z| z.kind == ZoneKind::Script)
                    .collect();
                zones.extend(kept);
            }
        }
        // `ZoneManager`: a zone the XML gives no id gets the next of
        // `_lastDynamicId` (from 300000), so every zone is addressable by id.
        // The order is this loader's, not Java's, so the numbers differ from
        // Java's; nothing outside the server names them.
        let mut next_dynamic_id = 300_000;
        for zone in zones.iter_mut().filter(|z| z.id == 0) {
            next_dynamic_id += 1;
            zone.id = next_dynamic_id;
        }
        // `ZoneManager.getAllZones(OlympiadStadiumZone.class)` walks a map
        // keyed by zone id, which comes out in ascending order.
        olympiad_stadiums.sort_by_key(|z: &OlympiadStadiumZone| z.zone_id);
        let mut data = Self {
            zones,
            grid: Default::default(),
            residence_teleport_spawns,
            olympiad_stadiums,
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

    /// The Olympiad stadium zones, by ascending id.
    pub fn olympiad_stadiums(&self) -> &[OlympiadStadiumZone] {
        &self.olympiad_stadiums
    }

    /// Test/synthetic hook: register a stadium zone's locations.
    pub fn insert_olympiad_stadium(&mut self, zone: OlympiadStadiumZone) {
        self.olympiad_stadiums.push(zone);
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

    /// Every loaded zone whose shape contains `(x, y)` — Java
    /// `ZoneManager.getZones(x, y)`, whose `isInsideZone(x, y)` tests at the
    /// zone's own high Z, so the z band never excludes.
    pub fn zones_at_xy(&self, x: i32, y: i32) -> impl Iterator<Item = &Zone> {
        self.grid
            .get(&(x >> ZONE_SHIFT, y >> ZONE_SHIFT))
            .into_iter()
            .flatten()
            .map(|&i| &self.zones[i as usize])
            .filter(move |zn| zn.territory.contains_2d(x, y))
    }

    /// Every loaded zone containing the point (`ZoneRegion.getZones` +
    /// `ZoneType.isInsideZone(x, y, z)` — 2D shape + the z band).
    pub fn zones_at(&self, x: i32, y: i32, z: i32) -> impl Iterator<Item = &Zone> {
        self.grid
            .get(&(x >> ZONE_SHIFT, y >> ZONE_SHIFT))
            .into_iter()
            .flatten()
            .map(|&i| &self.zones[i as usize])
            .filter(move |zn| {
                z >= zn.territory.min_z && z <= zn.territory.max_z && zn.territory.contains_2d(x, y)
            })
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
    pub fn mask_at(&self, x: i32, y: i32, z: i32) -> u8 {
        self.zones_at(x, y, z).fold(0, |m, zn| m | zn.kind.bit())
    }

    /// The castle id of the `SiegeZone` covering the point, if any (Java
    /// `getZone(x, y, z, SiegeZone.class).getSiege().getCastle()`).
    pub fn siege_castle_at(&self, x: i32, y: i32, z: i32) -> Option<i32> {
        self.zones_at(x, y, z)
            .find(|zn| zn.kind == ZoneKind::Siege)
            .map(|zn| zn.castle_id)
    }

    /// Java `CastleManager.findNearestCastle(obj)` — the castle whose
    /// `SiegeZone` covers the point, else the castle whose zone is closest by
    /// `Castle.getDistance` (`ZoneForm.getDistanceToZone`: 2D, corner-distance).
    /// `Npc.getCastle()` resolves through here, so this is what names the
    /// castle in the Mammon spawn announce and gates the castle-service NPCs.
    ///
    /// Zones carrying no `castleId` (the stray later-chronicle `GainakSiege`)
    /// belong to no castle and are skipped — Java iterates castles, not zones.
    pub fn nearest_castle_at(&self, x: i32, y: i32, z: i32) -> Option<i32> {
        if let Some(id) = self.siege_castle_at(x, y, z) {
            return Some(id);
        }
        self.zones
            .iter()
            .filter(|zn| zn.kind == ZoneKind::Siege && zn.castle_id > 0)
            .min_by(|a, b| {
                a.territory
                    .distance_to_zone_2d(x, y)
                    .total_cmp(&b.territory.distance_to_zone_2d(x, y))
            })
            .map(|zn| zn.castle_id)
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

    /// Java `ZoneManager.getZone(player, MotherTreeZone.class)` — the mother
    /// tree covering this point, with its regen bonuses.
    pub fn mother_tree_at(&self, x: i32, y: i32, z: i32) -> Option<&MotherTreeParams> {
        self.zones_at(x, y, z)
            .find(|zn| zn.kind == ZoneKind::MotherTree)
            .and_then(|zn| zn.mother_tree.as_ref())
    }

    /// Java `isInsideZone(ZoneId.NO_STORE)`.
    pub fn in_no_store_zone(&self, x: i32, y: i32, z: i32) -> bool {
        self.zones_at(x, y, z)
            .any(|zn| zn.kind == ZoneKind::NoStore)
    }

    /// Java `isInsideZone(ZoneId.NO_SUMMON_FRIEND)`: a `NoSummonFriendZone`,
    /// or the prison, which sets the flag too.
    pub fn in_no_summon_friend_zone(&self, x: i32, y: i32, z: i32) -> bool {
        self.zones_at(x, y, z)
            .any(|zn| matches!(zn.kind, ZoneKind::NoSummonFriend | ZoneKind::Prison))
    }

    /// Java `isInsideZone(ZoneId.PRISON)`.
    pub fn in_prison_zone(&self, x: i32, y: i32, z: i32) -> bool {
        self.zones_at(x, y, z).any(|zn| zn.kind == ZoneKind::Prison)
    }

    /// Inside fortress `fort_id`'s `SiegeZone` (Java `Fort.checkIfInZone`,
    /// which finds the zone by its id: the old fortresses' zones overlap).
    pub fn in_fort_siege_zone(&self, fort_id: i32, x: i32, y: i32, z: i32) -> bool {
        self.zones_at(x, y, z)
            .any(|zn| zn.kind == ZoneKind::FortSiege && zn.fort_id == fort_id)
    }

    /// Java `ZoneManager.getZone(creature, SayuneZone.class)` — the index
    /// (into [`Self::zones`]) of the first Sayune zone covering the point.
    pub fn sayune_zone_at(&self, x: i32, y: i32, z: i32) -> Option<usize> {
        self.zone_indices_at(x, y, z)
            .find(|&i| self.zones[i].kind == ZoneKind::Sayune)
    }

    /// Whether a `TimedHuntingZone` covers the point.
    pub fn in_timed_hunting_zone(&self, x: i32, y: i32, z: i32) -> bool {
        self.zones_at(x, y, z)
            .any(|zn| zn.kind == ZoneKind::TimedHunting)
    }

    /// Java `isInsideZone(ZoneId.LANDING)`.
    pub fn in_landing_zone(&self, x: i32, y: i32, z: i32) -> bool {
        self.zones_at(x, y, z)
            .any(|zn| zn.kind == ZoneKind::Landing)
    }

    /// Java `isInsideZone(ZoneId.HQ)` — the castle whose headquarters area
    /// covers this point, if any (`BuildCampSkillCondition`'s last gate).
    pub fn in_hq_zone(&self, x: i32, y: i32, z: i32) -> bool {
        self.zones_at(x, y, z).any(|zn| zn.kind == ZoneKind::Hq)
    }

    /// Java `isInsideZone(ZoneId.NO_ITEM_DROP)` — a `ConditionZone` declaring
    /// `NoItemDrop` covers this point, so `RequestDropItem` must refuse.
    pub fn no_item_drop_at(&self, x: i32, y: i32, z: i32) -> bool {
        self.zones_at(x, y, z)
            .any(|zn| zn.condition.is_some_and(|c| c.no_item_drop))
    }

    /// `isInsideZone(ZoneId.NO_BOOKMARK)` at a point.
    pub fn no_bookmark_at(&self, x: i32, y: i32, z: i32) -> bool {
        self.zones_at(x, y, z)
            .any(|zn| zn.condition.is_some_and(|c| c.no_bookmark))
    }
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
        "PrisonZone" => ZoneKind::Prison,
        "ResidenceTeleportZone" => ZoneKind::ResidenceTeleport,
        "CastleZone" => ZoneKind::Castle,
        "TaxZone" => ZoneKind::Tax,
        "HqZone" => ZoneKind::Hq,
        "ConditionZone" => ZoneKind::Condition,
        "MotherTreeZone" => ZoneKind::MotherTree,
        "NoStoreZone" => ZoneKind::NoStore,
        "NoSummonFriendZone" => ZoneKind::NoSummonFriend,
        "LandingZone" => ZoneKind::Landing,
        "SayuneZone" => ZoneKind::Sayune,
        "TimedHuntingZone" => ZoneKind::TimedHunting,
        "TeleportZone" => ZoneKind::Teleport,
        "NoPvPZone" => ZoneKind::NoPvp,
        "OlympiadStadiumZone" => ZoneKind::OlympiadStadium,
        _ => return None,
    })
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

/// `default_kind` is the filename-derived fallback for files that predate
/// per-zone `type=` parsing; a zone's own `type=` attribute always wins.
fn parse_file(
    path: &str,
    kind: ZoneKind,
    out: &mut Vec<Zone>,
    spawns_out: &mut std::collections::HashMap<i32, Vec<(i32, i32, i32)>>,
    stadiums_out: &mut Vec<OlympiadStadiumZone>,
) {
    let Ok(content) = std::fs::read_to_string(path) else {
        return;
    };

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
        fort_id: i32,
        clan_hall_id: i32,
        kind: ZoneKind,
        skills: Vec<(i32, i32)>,
        chance: i32,
        initial_delay: i32,
        reuse: i32,
        enabled: bool,
        casts_on_players: bool,
        remove_effects_on_exit: bool,
        dmg_hp: i32,
        dmg_mp: i32,
        move_bonus: f64,
        spawns: Vec<(i32, i32, i32)>,
        spectator_spawns: Vec<(i32, i32, i32)>,
        no_item_drop: bool,
        no_bookmark: bool,
        hp_regen_bonus: i32,
        mp_regen_bonus: i32,
        enter_msg_id: i32,
        leave_msg_id: i32,
        sayune_map_id: i32,
        gate: ZoneGate,
        oust: (i32, i32, i32),
    }
    let mut cur: Option<Pending> = None;

    for event in xml::events(&content) {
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
                    });
                    let damage = (p.kind == ZoneKind::Damage).then_some(DamageZoneParams {
                        hp_per_tick: p.dmg_hp,
                        mp_per_tick: p.dmg_mp,
                        initial_delay: p.initial_delay,
                        // Java's DamageZone default reuse is 5000, not
                        // the EffectZone's 30000.
                        reuse: if p.reuse == 30_000 { 5_000 } else { p.reuse },
                        enabled: p.enabled,
                        castle_id: p.castle_id,
                    });
                    let swamp = (p.kind == ZoneKind::Swamp).then_some(SwampZoneParams {
                        move_bonus: p.move_bonus,
                        enabled: p.enabled,
                        castle_id: p.castle_id,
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
                    if p.kind == ZoneKind::OlympiadStadium {
                        stadiums_out.push(OlympiadStadiumZone {
                            zone_id: p.id,
                            instance_template_id: p.gate.instance_template_id,
                            spawns: p.spawns.clone(),
                            spectator_spawns: p.spectator_spawns.clone(),
                        });
                    }
                    out.push(Zone {
                        id: p.id,
                        name: p.name,
                        kind: if p.kind == ZoneKind::Siege && p.fort_id > 0 {
                            ZoneKind::FortSiege
                        } else {
                            p.kind
                        },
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
                            Territory {
                                name: None,
                                form,
                                min_z,
                                max_z,
                            }
                        },
                        castle_id: p.castle_id,
                        fort_id: p.fort_id,
                        clan_hall_id: p.clan_hall_id,
                        effect,
                        damage,
                        swamp,
                        condition,
                        mother_tree,
                        sayune_map_id: p.sayune_map_id,
                        gate: ZoneGate {
                            default_enabled: p.enabled,
                            ..p.gate
                        },
                        teleport: (p.kind == ZoneKind::Teleport).then_some(p.oust),
                    });
                }
                continue;
            }
            _ => continue,
        };
        match e.name().as_ref() {
            "zone" => {
                cur = Some(Pending {
                    id: attr_i32(&e, "id").unwrap_or(0),
                    name: attr_str(&e, "name").unwrap_or_default(),
                    shape: attr_str(&e, "shape").unwrap_or_else(|| "NPoly".to_string()),
                    min_z: attr_i32(&e, "minZ").unwrap_or(i32::MIN),
                    max_z: attr_i32(&e, "maxZ").unwrap_or(i32::MAX),
                    rad: attr_i32(&e, "rad"),
                    xs: Vec::new(),
                    ys: Vec::new(),
                    castle_id: 0,
                    fort_id: 0,
                    clan_hall_id: 0,
                    // A zone's own `type=` wins; the filename mapping is the
                    // fallback for the single-type files.
                    kind: attr_str(&e, "type")
                        .as_deref()
                        .and_then(kind_from_type)
                        .unwrap_or(kind),
                    skills: Vec::new(),
                    chance: 100,
                    initial_delay: 0,
                    reuse: 30_000,
                    enabled: true,
                    casts_on_players: true,
                    remove_effects_on_exit: false,
                    dmg_hp: 200,
                    dmg_mp: 0,
                    move_bonus: 0.5,
                    spawns: Vec::new(),
                    spectator_spawns: Vec::new(),
                    no_item_drop: false,
                    no_bookmark: false,
                    hp_regen_bonus: 0,
                    mp_regen_bonus: 0,
                    enter_msg_id: 0,
                    leave_msg_id: 0,
                    sayune_map_id: -1,
                    gate: ZoneGate::default(),
                    // `TeleportZone`'s fields start at -1.
                    oust: (-1, -1, -1),
                });
                // A zone whose `type=` names a kind we don't port yet is
                // skipped outright rather than mis-filed under the fallback.
                if let Some(ty) = attr_str(&e, "type")
                    && kind_from_type(&ty).is_none()
                {
                    cur = None;
                }
            }
            // `<spawn X Y Z/>` — a `ResidenceTeleportZone`'s oust destination
            // (Java `ZoneRespawn._spawnLocs`), or an Olympiad stadium's
            // fighter spawn. `OlympiadStadiumZone.parseLoc` files a
            // `type="spectatorSpawn"` apart.
            "spawn" => {
                if let Some(p) = cur.as_mut() {
                    let loc = (
                        attr_i32(&e, "X").or_else(|| attr_i32(&e, "x")).unwrap_or(0),
                        attr_i32(&e, "Y").or_else(|| attr_i32(&e, "y")).unwrap_or(0),
                        attr_i32(&e, "Z").or_else(|| attr_i32(&e, "z")).unwrap_or(0),
                    );
                    if p.kind == ZoneKind::OlympiadStadium
                        && attr_str(&e, "type").as_deref() == Some("spectatorSpawn")
                    {
                        p.spectator_spawns.push(loc);
                    } else {
                        p.spawns.push(loc);
                    }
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
                // `ZoneType.setParameter`: any stat turns the gate on.
                p.gate.check_affected = true;
                match name.as_str() {
                    "castleId" => p.castle_id = val.parse().unwrap_or(0),
                    "fortId" => p.fort_id = val.parse().unwrap_or(0),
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
                    "damageHPPerSec" => p.dmg_hp = val.parse().unwrap_or(p.dmg_hp),
                    "damageMPPerSec" => p.dmg_mp = val.parse().unwrap_or(p.dmg_mp),
                    "HpRegenBonus" => p.hp_regen_bonus = val.parse().unwrap_or(0),
                    "MpRegenBonus" => p.mp_regen_bonus = val.parse().unwrap_or(0),
                    "enterMsgId" => p.enter_msg_id = val.parse().unwrap_or(0),
                    "leaveMsgId" => p.leave_msg_id = val.parse().unwrap_or(0),
                    "move_bonus" => p.move_bonus = val.parse().unwrap_or(p.move_bonus),
                    // `ConditionZone.setParameter` compares case-insensitively.
                    "NoItemDrop" => p.no_item_drop = val.eq_ignore_ascii_case("true"),
                    "NoBookmark" => p.no_bookmark = val.eq_ignore_ascii_case("true"),
                    "affectedLvlMin" => p.gate.min_level = val.parse().unwrap_or(0),
                    "affectedLvlMax" => p.gate.max_level = val.parse().unwrap_or(0xFF),
                    "instanceId" => p.gate.instance_template_id = val.parse().unwrap_or(0),
                    "oustX" if p.kind == ZoneKind::Teleport => {
                        p.oust.0 = val.parse().unwrap_or(-1);
                    }
                    "oustY" if p.kind == ZoneKind::Teleport => {
                        p.oust.1 = val.parse().unwrap_or(-1);
                    }
                    "oustZ" if p.kind == ZoneKind::Teleport => {
                        p.oust.2 = val.parse().unwrap_or(-1);
                    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::spawn_data::ZoneForm;

    #[test]
    fn loads_real_dist_files() {
        let data = ZoneData::load_from(crate::data::DIST_GAME);
        // 134 peace + 423 water + 47 no_restart + 12 pvp + 9 siege + 218 effect
        // + 35 damage + 20 swamp.
        //
        // Was 605 before per-zone `type=` parsing landed. Effect zones account
        // for 218 of the increase; the other 20 are Peace/NoRestart/Pvp zones
        // that live in the *mixed* files (devil_isle, zone, underground_
        // coliseum) which the filename→kind loader couldn't read at all — so
        // they were silently missing from the world.
        // 898 → 1030: the two `ScriptZone` files (custom_script 109, dummy 24)
        // now load. They carry no behaviour — a script addresses them by id —
        // but they must be present for `by_id` to find anything. The count is
        // 1031 rather than 1032 because those files are filtered to script
        // zones: `custom_script.xml`'s stray `SiegeZone` (GainakSiege) is
        // deliberately left out (see the loader).
        // 1031 → 1044: `fishing.xml`'s 13 `FishingZone`s (G32).
        // 1044 → 1092: `clan_hall.xml`'s 48 `ClanHallZone`s (G24).
        // 1092 → 1100: `zone.xml`'s 8 `DerbyTrackZone`s (G26.5).
        // 1100 → 1103: `gm_room.xml`'s 3 `JailZone`s (G31).
        // 1103 → 1112: `castle_teleport.xml`'s 9 `ResidenceTeleportZone`s —
        // one owner-restart territory per castle, where the mass gatekeeper's
        // `MASS_TELEPORT` ousts from (G22 `ai/others`).
        // 1112 → 1234: `tax.xml`'s 122 `TaxZone`s — the trade territories whose
        // purchases pay into `domainId`'s castle treasury.
        // 1234 → 1253: `castle_hq.xml`'s 19 `HqZone`s — the patches of each
        // battlefield where an attacker may plant its headquarters.
        // 1253 → 1262: `castle_hall.xml`'s 9 `CastleZone`s — `ZoneId.CASTLE`,
        // the exception to `moveToLocation`'s water branch.
        // 1262 → 1269: `no_drop_item.xml`'s 7 `ConditionZone`s — where
        // `RequestDropItem` refuses (`ZoneId.NO_ITEM_DROP`).
        // 1269 → 1278: `no_landing.xml`'s 9 `NoLandingZone`s — the airspace a
        // wyvern rider may not dismount over (G33).
        // 1278 → 1398 with row 10's four kinds: `devil_isle.xml`'s healing pool
        // (+1, the file was already loaded for its `EffectZone`s) and
        // `elven_mother_tree.xml`'s 5 mother trees, `custom_no_store.xml`'s 18,
        // `no_summon_friend.xml`'s 27 and `landing.xml`'s 69.
        // 1398 → 1460: the Salvation datapack, same file list. Script 133 →
        // 190, Effect 218 → 225, ClanHall 48 → 57, Peace 134 → 108, Fishing
        // 13 → 21, NoSummonFriend 27 → 32, NoRestart 47 → 48, Damage 35 → 36.
        // 1460 → 1544: `sayune_zones.xml`'s 84 `SayuneZone`s.
        // 1544 → 1584: `fortress_hq.xml`'s 21 and `territory_war_hq.xml`'s
        // 19 `HqZone`s.
        assert_eq!(data.zones.len(), 1584);
        let count = |k: ZoneKind| data.zones.iter().filter(|z| z.kind == k).count();
        assert_eq!(count(ZoneKind::MotherTree), 6);
        assert_eq!(count(ZoneKind::NoStore), 18);
        assert_eq!(count(ZoneKind::NoSummonFriend), 32);
        assert_eq!(count(ZoneKind::Landing), 69);
        assert_eq!(count(ZoneKind::Condition), 7, "no_drop_item.xml");
        // Every zone in that file declares the flag, and nothing else does.
        assert!(
            data.zones
                .iter()
                .filter(|z| z.kind == ZoneKind::Condition)
                .all(|z| z.condition.is_some_and(|c| c.no_item_drop)),
            "every ConditionZone loaded carries NoItemDrop"
        );
        // Steel Citadel's bascule bridge (the first zone in the file) refuses
        // drops; the sea outside it does not.
        assert!(data.no_item_drop_at(19000, 244100, 11400));
        assert!(!data.no_item_drop_at(-280000, 180000, -4000));
        assert_eq!(
            count(ZoneKind::Castle),
            9,
            "castle_hall.xml — one per castle"
        );
        // Gludio's courtyard is inside its `CastleZone`; open sea is not.
        assert!(data.in_castle_zone(-18000, 110000, -1800));
        assert!(!data.in_castle_zone(-280000, 180000, -4000));
        assert_eq!(count(ZoneKind::Tax), 122, "tax.xml");
        // Every tax zone names a castle (1..=9) through `domainId`.
        assert!(
            data.zones
                .iter()
                .filter(|z| z.kind == ZoneKind::Tax)
                .all(|z| (1..=9).contains(&z.castle_id)),
            "every TaxZone carries a castle id"
        );
        // Gludio's town center is inside gludio's tax territory (domainId 1).
        assert_eq!(data.tax_castle_at(-14000, 123000, -3100), Some(1));
        // The middle of the ocean is in none.
        assert_eq!(data.tax_castle_at(-280000, 180000, -4000), None);
        assert_eq!(count(ZoneKind::DerbyTrack), 8, "zone.xml derby track");
        assert_eq!(count(ZoneKind::Jail), 3, "gm_room.xml jail zones");
        assert_eq!(
            count(ZoneKind::ResidenceTeleport),
            9,
            "castle_teleport.xml — one per castle"
        );
        // The jail-in location (Java `JailZone.JAIL_IN_LOC`) is inside a jail
        // zone; the jail-out location is not.
        assert!(data.in_jail_zone(-114356, -249645, -2984));
        assert!(!data.in_jail_zone(17836, 170178, -3507));
        assert_eq!(count(ZoneKind::NoLanding), 9, "no_landing.xml");
        // Inside the Valakas lair's no-landing airspace (its quad spans
        // x 196478..229126, y -130845..-96162, z >= -3753), and outside it.
        // A wyvern rider is refused a dismount at the first, allowed at the
        // second (`servitor`'s Ride action).
        assert!(data.in_no_landing_zone(210000, -115000, 0));
        assert!(!data.in_no_landing_zone(-14000, 123000, -3100));
        assert_eq!(count(ZoneKind::ClanHall), 57, "clan_hall.xml");
        assert_eq!(count(ZoneKind::TimedHunting), 21, "timed_hunting.xml");
        assert!(data.in_timed_hunting_zone(6025, -2274, -2990));
        assert!(!data.in_timed_hunting_zone(83400, 147900, -3400));
        assert_eq!(count(ZoneKind::Script), 190, "the two ScriptZone files");
        assert_eq!(count(ZoneKind::Peace), 108);
        assert_eq!(count(ZoneKind::Water), 423);
        assert_eq!(count(ZoneKind::Fishing), 21, "fishing.xml");
        assert_eq!(count(ZoneKind::NoRestart), 48);
        assert_eq!(count(ZoneKind::Pvp), 12);
        assert_eq!(count(ZoneKind::Siege), 9);
        assert_eq!(count(ZoneKind::Effect), 225);
        assert_eq!(count(ZoneKind::Damage), 36);
        assert_eq!(count(ZoneKind::Swamp), 20);

        // Salvation's Talking Island village (Milia's spawn point) sits in
        // talking_island_new_peace_zone1 (NPoly, z band [-2498, -598]).
        let mask = data.mask_at(-113504, 256653, -1504);
        assert_eq!(mask & ZoneKind::Peace.bit(), ZoneKind::Peace.bit());
        // Same x/y far outside the z band: not in the zone.
        assert_eq!(data.mask_at(-113504, 256653, 2000), 0);

        // A point inside water cuboid 11_23_water1 ([-294912..-262144] ×
        // [163839..196607], z [-4779, -3779]).
        let mask = data.mask_at(-280000, 180000, -4000);
        assert_eq!(mask & ZoneKind::Water.bit(), ZoneKind::Water.bit());

        // Zaken's deck is a no-restart NPoly.
        let mask = data.mask_at(54000, 217000, -3000);
        assert_eq!(mask & ZoneKind::NoRestart.bit(), ZoneKind::NoRestart.bit());

        // gludin_pvp ArenaZone (NPoly, z band [-3752, -352]).
        let mask = data.mask_at(-88000, 142000, -1000);
        assert_eq!(mask & ZoneKind::Pvp.bit(), ZoneKind::Pvp.bit());
    }

    #[test]
    fn grid_and_mask_on_synthetic_zone() {
        let mut data = ZoneData::empty();
        data.insert(Zone {
            id: 0,
            name: "test_peace".into(),
            kind: ZoneKind::Peace,
            territory: Territory {
                name: None,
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
            fort_id: 0,
            clan_hall_id: 0,
            effect: None,
            damage: None,
            swamp: None,
            condition: None,
            mother_tree: None,
            sayune_map_id: -1,
            gate: ZoneGate::default(),
            teleport: None,
        });
        assert_eq!(data.mask_at(500, 500, 0), ZoneKind::Peace.bit());
        assert_eq!(data.mask_at(1500, 500, 0), 0);
        assert_eq!(data.mask_at(500, 500, 200), 0);
    }
}

#[cfg(test)]
mod effect_zone_tests {
    use super::*;

    const DIST: &str = crate::data::DIST_GAME;

    #[test]
    fn parses_effect_zones_from_dist() {
        let data = ZoneData::load_from(DIST);
        let effects: Vec<&Zone> = data
            .zones
            .iter()
            .filter(|z| z.kind == ZoneKind::Effect)
            .collect();
        let with_skills = effects
            .iter()
            .filter(|z| !z.effect.as_ref().unwrap().skills.is_empty())
            .count();
        let npc_only = effects
            .iter()
            .filter(|z| !z.effect.as_ref().unwrap().casts_on_players)
            .count();
        println!(
            "EFFECT ZONES={} with_skills={with_skills} npc_targeted={npc_only}",
            effects.len()
        );
        assert_eq!(effects.len(), 225, "expected the dist's 225 EffectZones");
        assert_eq!(
            npc_only, 30,
            "expected 30 targetClass=Npc zones (which cast on nobody)"
        );

        // Blazing Swamp: fire damage-over-time, 50% chance.
        let fire = effects
            .iter()
            .find(|z| z.name == "fireswamp_1")
            .expect("fireswamp_1 must load");
        let p = fire.effect.as_ref().unwrap();
        assert_eq!(p.skills, vec![(4150, 1)], "s_area_fire1");
        assert_eq!(p.chance, 50);
    }

    /// The mixed-type files must not smuggle unported kinds in under the
    /// filename fallback.
    #[test]
    fn mixed_files_only_yield_ported_kinds() {
        let data = ZoneData::load_from(DIST);
        for z in &data.zones {
            assert!(
                matches!(
                    z.kind,
                    ZoneKind::Script
                        | ZoneKind::Peace
                        | ZoneKind::Water
                        | ZoneKind::NoRestart
                        | ZoneKind::NoLanding
                        | ZoneKind::MotherTree
                        | ZoneKind::NoStore
                        | ZoneKind::NoSummonFriend
                        | ZoneKind::Landing
                        | ZoneKind::Sayune
                        | ZoneKind::TimedHunting
                        | ZoneKind::Prison
                        | ZoneKind::FortSiege
                        | ZoneKind::Hq
                        | ZoneKind::Pvp
                        | ZoneKind::Siege
                        | ZoneKind::Effect
                        | ZoneKind::Damage
                        | ZoneKind::Swamp
                        | ZoneKind::Fishing
                        | ZoneKind::ClanHall
                        | ZoneKind::DerbyTrack
                        | ZoneKind::Jail
                        | ZoneKind::ResidenceTeleport
                        | ZoneKind::Tax
                        | ZoneKind::Castle
                        | ZoneKind::Condition
                        | ZoneKind::Teleport
                        | ZoneKind::NoPvp
                        | ZoneKind::OlympiadStadium
                ),
                "zone {} has an unported kind",
                z.name
            );
            if z.kind == ZoneKind::Effect {
                assert!(
                    z.effect.is_some(),
                    "effect zone {} must carry params",
                    z.name
                );
            }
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
mod hq_zone_tests {
    use super::*;

    /// The three HQ files load: the marked headquarters patches an attacker
    /// must stand in to plant a base camp, whichever residence they name.
    #[test]
    fn dist_hq_zones_load() {
        const DIST: &str = crate::data::DIST_GAME;
        let data = ZoneData::load_from(DIST);
        let hq: Vec<&Zone> = data
            .zones
            .iter()
            .filter(|z| z.kind == ZoneKind::Hq)
            .collect();
        assert_eq!(hq.len(), 59, "every HQ patch of the three files");
        // A Gludio castle patch, and the Orc Fortress's battlefield.
        assert!(data.in_hq_zone(-18000, 115000, 0));
        assert!(data.in_hq_zone(111000, -15500, -1000));
        // A point far outside every patch is in none.
        assert!(!data.in_hq_zone(0, 0, 0));
    }
}
