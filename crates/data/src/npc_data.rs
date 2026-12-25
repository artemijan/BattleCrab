//! Port of `data/xml/NpcData` scoped to G8's static-world slice: identity,
//! display fields, the base stats `NpcInfo`/targeting need, and the status/ai
//! flags that gate spawning and interaction. Skill lists, drop lists, elemental
//! attributes, mp rewards, and AI parameters wait for the combat/AI milestone
//! (G9) — same "parse what the milestone consumes" pattern as `ItemData` (G5).

use crate::xml;
use rustc_hash::FxHashMap;
use std::sync::OnceLock;

use quick_xml::events::Event;
use tracing::{info, warn};

pub const NPCS_DIR: &str = "data/stats/npcs";

/// One `<item id min max chance>` drop line (Java `DropHolder`), shared by the
/// death (`<drop>`, `<lucky>`) and spoil (`<spoil>`) lists.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct DropHolder {
    pub item_id: i32,
    pub min: i64,
    pub max: i64,
    /// Percent (0–100, fractional).
    pub chance: f64,
    /// `DropType.LUCKY`: a `<lucky>` line. It rides the death list, but rolls
    /// its own chance and then needs `Player.tryLuck`, with no rates.
    #[serde(default)]
    pub lucky: bool,
}

/// `<group chance>` around drop lines (Java `DropGroupHolder`).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DropGroup {
    pub chance: f64,
    pub items: Vec<DropHolder>,
}

/// Java models NPC behaviour as a class per `type` attribute
/// (`model/actor/instance/*`, instantiated by reflection in `Spawn`). The Rust
/// port keeps the type name and derives the two subtree memberships the G8
/// slice actually branches on.
/// Java `model/holders/MinionHolder` — one `<npc>` row of a `<minions>` block.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct MinionHolder {
    pub npc_id: i32,
    /// How many of this minion the leader keeps alive at once.
    pub count: i32,
    /// The `<minions name="…">` group this row belongs to. Almost every
    /// leader uses the default `"Privates"` (the group Java's generic
    /// `Monster.onSpawn` escort spawns); the named variants
    /// (`Privates1`/`2`/`3` — the Ragna Orc leaders) are script-chosen.
    pub group: String,
}

/// Java `enums/AIType` — the `<ai type="…">` attribute. This dist uses
/// `BALANCED` (3163), `MAGE` (402), `ARCHER` (220), `CORPSE` (43) and
/// `HEALER` (23); everything else omits the attribute and defaults to
/// `FIGHTER`. `AttackableAI` only branches on `MAGE` and `ARCHER`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum AiType {
    #[default]
    Fighter,
    Archer,
    Balanced,
    Mage,
    Healer,
    Corpse,
}

impl AiType {
    fn parse(s: &str) -> Self {
        match s {
            "ARCHER" => Self::Archer,
            "BALANCED" => Self::Balanced,
            "MAGE" => Self::Mage,
            "HEALER" => Self::Healer,
            "CORPSE" => Self::Corpse,
            _ => Self::Fighter,
        }
    }
}

/// A template's `<mpReward value type ticks affects/>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MpReward {
    pub value: i32,
    /// `type="PER"`: `value` is a percentage of the receiver's max MP.
    /// Otherwise (`DIFF`) it is a flat amount.
    pub percent: bool,
    pub ticks: i32,
    /// `affects="PARTY"`; otherwise `SOLO`.
    pub party: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct NpcTemplate {
    pub id: i32,
    /// `displayId` attribute, defaults to `id`; `NpcInfo` sends `+1000000`.
    pub display_id: i32,
    pub level: i32,
    /// The `type` attribute (Java instance-class name: `Folk`, `Monster`, …).
    pub type_name: String,
    pub name: String,
    pub title: String,
    pub server_side_name: bool,
    pub server_side_title: bool,
    /// `<race>` → Java `NpcTemplate.getRace()`, the full `Race` enum ordinal
    /// (playable races *and* the creature-category values — `UNDEAD`,
    /// `BEAST`, … — G19's `AttackTrait`/`*_WEAKNESS` reads those). `None` for
    /// the templates that declare no race — Java leaves the field null
    /// there, and a null never equals anything, playable or not.
    pub race: Option<i32>,
    /// `<sex>FEMALE</sex>` — Java `getSex() == Sex.FEMALE`, which picks a
    /// transform's female template for a transformed NPC
    /// (`Transform.getTemplate`); `MALE` and `ETC` take the male one.
    #[serde(default)]
    pub is_female: bool,

    // <stats str/int/dex/wit/con/men> — parsed for G9 formulas.
    pub base_str: i32,
    pub base_int: i32,
    pub base_dex: i32,
    pub base_wit: i32,
    pub base_con: i32,
    pub base_men: i32,

    // <vitals> / <attack> / <defence> / <speed> (CreatureTemplate defaults).
    pub base_hp_max: f64,
    pub base_mp_max: f64,
    pub base_hp_reg: f64,
    pub base_mp_reg: f64,
    pub base_p_atk: f64,
    pub base_m_atk: f64,
    pub base_p_def: f64,
    pub base_m_def: f64,
    /// `<defence shield shieldRate>` → Java `baseShldDef` / `baseShldRate`,
    /// the `SHIELD_DEFENCE` / `SHIELD_DEFENCE_RATE` bases. They block only
    /// while the template's left hand holds a shield (`calcShldUse`).
    pub base_shld_def: f64,
    pub base_shld_rate: f64,
    /// `<attack attackSpeed>` — a double in Java (`parseFloat`), and two
    /// templates on this dist carry a fraction (Jermann 3471/3472: 303.6,
    /// 364.32), which a whole-number field used to cut off.
    pub base_p_atk_spd: f64,
    pub base_m_atk_spd: i32,
    pub base_atk_range: i32,
    /// `<attack width>` — Java `NpcTemplate._baseAttackAngle` (default 120),
    /// the polearm-sweep angle `NpcStat.getPhysicalAttackAngle` returns.
    pub base_attack_angle: i32,
    pub base_walk_spd: f64,
    pub base_run_spd: f64,

    // <collision>
    pub collision_radius: f64,
    pub collision_height: f64,
    /// `<radius grown>` / `<height grown>` — the cylinder the `Grow` effect
    /// swells this NPC to (Java `getCollisionRadiusGrown`). 1891 templates on
    /// this dist declare them; 0.0 means "none declared", and `Grow` then
    /// leaves the normal cylinder alone rather than collapsing it.
    pub collision_radius_grown: f64,
    pub collision_height_grown: f64,

    /// `<attack type>` — Java `getBaseAttackType()`, what it fights with.
    pub base_attack_type: String,
    // <attack> extras consumed by G9 combat.
    /// `random` attribute → Java `baseRndDam` (`RANDOM_DAMAGE` stat base).
    pub base_rnd_dam: i32,
    /// `critical` attribute → Java `baseCritRate` (pre-DEX/×10 base).
    pub base_crit_rate: f64,

    // <acquire> (consumed in G9, trivially cheap to carry now).
    pub exp: f64,
    /// `<acquire raidPoints>` — raid points awarded on death. 374 NPCs on
    /// this dist carry a non-zero value; ordinary mobs leave it 0.
    pub raid_points: f64,
    pub sp: f64,

    /// `<corpseTime>` (seconds); `None` = `Config.DEFAULT_CORPSE_TIME`.
    pub corpse_time: Option<i32>,
    /// `<exCrtEffect>` — Java `NpcTemplate.canBeCrt()`, default true.
    pub ex_crt_effect: bool,

    /// `<dropLists><drop>` — ungrouped death drops (`_dropListDeath`).
    pub drop_list_death: Vec<DropHolder>,
    /// `<dropLists><group chance>` — grouped death drops (`_dropGroups`).
    pub drop_groups: Vec<DropGroup>,
    /// `<dropLists><spoil>` — the Sweeper loot list (`_dropListSpoil`). Rolled
    /// (`DropType.SPOIL`) into `Attackable._sweepItems` only when the mob dies
    /// spoiled; also previewed by the shift-click "Show Spoil" NPC view.
    pub drop_list_spoil: Vec<DropHolder>,

    // <equipment>
    pub rhand: i32,
    pub lhand: i32,
    /// `<equipment weaponEnchant>` — the *visual* enchant glow on the NPC's
    /// weapon. No npc in this dist sets it (it is 0 everywhere), but Java reads
    /// it and it is what shows when `EnableRandomEnchantEffect` is off.
    pub weapon_enchant: i32,

    // <status> flags (NpcTemplate.set defaults).
    pub attackable: bool,
    pub targetable: bool,
    pub talkable: bool,
    pub show_name: bool,
    pub can_move: bool,
    /// `<status canBeSown>` (Java `NpcTemplate.canBeSown`, default false) — the
    /// monster accepts manor seeds (the `Sow` effect's `canBeSown()` gate).
    pub can_be_sown: bool,
    /// `<status undying>` (Java `NpcTemplate.isUndying`). Absent, Java defaults
    /// it to `!type.equals("Monster") && !"RaidBoss" && !"GrandBoss"`, so a
    /// `Chest`, `EventMonster` or `FeedableBeast` that says nothing is undying.
    /// Read by the champion lottery and the random-spawn offset, which both
    /// skip an undying template.
    pub undying: bool,
    /// `<status flying>` (Java `NpcTemplate.isFlying`, default false; 55
    /// templates here). `Npc` copies it into `setFlying`: `NpcInfo` sends the
    /// swim-or-fly byte 2 and the FLYING block, its drops go straight to the
    /// killer (`Attackable.doItemDrop`'s `isFlying()` arm), and the random
    /// spawn offset leaves it alone.
    pub flying: bool,
    /// `<status isDeathPenalty>` (default false): a death to this NPC always
    /// brings Shilen's Breath, with no chance roll.
    pub death_penalty: bool,
    pub random_walk: bool,
    /// Java `isRandomAnimationEnabled` (`randomAnimation`, default true) — the
    /// NPC plays idle social animations while standing around.
    pub random_animation: bool,

    // <ai>
    /// Java `isAggressive` (default false). `aggroRange` alone is *not*
    /// aggression — most passive mobs (even Rabbit 20002) carry
    /// `aggroRange="450"`; it's only the scan radius when this flag is set.
    pub is_aggressive: bool,
    pub aggro_range: i32,
    pub clan_help_range: i32,
    /// `<ai type="…">` (Java `NpcTemplate._aiType`, default `FIGHTER`). Only
    /// `MAGE` changes behaviour in `AttackableAI`: a mage casts on every think
    /// without the `hasSkillChance()` roll and without having to stand still.
    /// `ARCHER` additionally keeps its distance (the kite move, not ported).
    pub ai_type: AiType,
    /// `minSkillChance`/`maxSkillChance` (Java defaults 7/15). `hasSkillChance()`
    /// is `Rnd.get(100) < Rnd.get(min, max)`, i.e. roughly a 1-in-9 chance per
    /// think for a non-mage. Set by `<ai><skill minChance maxChance/>`: six
    /// templates here (Antharas 29066–29068 at `maxChance="25"`, 32656 at 0).
    pub min_skill_chance: i32,
    pub max_skill_chance: i32,
    /// `<ai><clanList><clan>…` (Java `NpcTemplate._clans`) — the faction names
    /// this NPC belongs to. Two NPCs share a faction if their sets intersect,
    /// or if either side declares `ALL`. 4569 clan entries on this dist.
    pub clans: Vec<String>,
    /// `<parameters><minions><npc id count/>` (Java `NpcTemplate.getParameters()
    /// .getMinionList("Privates")`) — the escort this NPC spawns with. 467
    /// leaders on this dist declare 962 minion entries.
    pub minions: Vec<MinionHolder>,
    /// `<ai><clanList><ignoreNpcId>…` (Java `_ignoreClanNpcIds`) — faction-mates
    /// this NPC refuses to answer help calls from, even sharing a clan.
    pub ignore_clan_npc_ids: Vec<i32>,

    /// `<skillList><skill id level/>` — the template skills Java copies onto the
    /// creature in the `Creature` constructor (`for (Skill s : template.getSkills())
    /// addSkill(s)`). The *passive* ones (operateType `P`: 4408 HP Increase,
    /// 4410 P.Atk, 4412 P.Def, …) carry the `MaxHp`/`PAtk`/… stat effects that a
    /// retail mob's HP/atk/def are built from — without them an NPC shows only
    /// its raw `<vitals>`/`<attack>` base. NOT the `<parameters><skill name=..>`
    /// AI holders (those are parameters, not `getSkills()`). Stored as
    /// `(skillId, level)`; effects are resolved against `SkillData` at spawn.
    pub skill_list: Vec<(i32, i32)>,
    /// `<parameters><param name value/>` — Java `NpcTemplate.getParameters()`'s
    /// scalar rows (`despawn_time`, `skill_delay`, `cast_time`, …). Read via
    /// [`Self::ai_param_f64`].
    pub ai_params: FxHashMap<String, String>,
    /// `<parameters><skill name id level/>` — the parameter `SkillHolder`s
    /// (`union_skill` on the EffectPoint totems, boss AI skills, …). These are
    /// NOT template skills (`getSkills()`); see `skill_list`'s note.
    pub ai_skill_params: FxHashMap<String, (i32, i32)>,
    /// `<attribute><defence fire water wind earth holy dark/>` — the template
    /// base for the six `Stat.*_RES` values (`AttributeFinalizer`'s
    /// `getBaseValue`), indexed by [`Element::index`](crate::model::stats::Element::index).
    pub base_element_res: [i32; 6],
    /// `<attribute><attack type value/>` — the template's attack element
    /// (`Stat.*_POWER` base). `None` when the tag is absent or `NONE`.
    pub base_attack_element: Option<(crate::model::stats::Element, i32)>,
    /// `<mpReward>`: the MP its death pays the killer.
    pub mp_reward: Option<MpReward>,
    /// `<shots soul spirit shotChance spiritChance/>` (Java `getSoulShot()`,
    /// `getSpiritShot()`, `getSoulShotChance()`, `getSpiritShotChance()`, all
    /// 0 by default). For a monster the first two are how many shots it
    /// carries per spawn and the last two the percent roll of each charge
    /// (`Npc.rechargeShots`); for a servitor they are the per-hit cost.
    pub soul_shot: i32,
    pub spirit_shot: i32,
    pub soul_shot_chance: i32,
    pub spirit_shot_chance: i32,
    /// `NpcTemplate._fakePlayerInfo` (`isFakePlayer()` when present): the
    /// `<fakePlayer>` holder, kept only with `EnableFakePlayers` on.
    #[serde(default)]
    pub fake_player: Option<Box<crate::fake_player_data::FakePlayerInfo>>,
}

impl NpcTemplate {
    /// `Creature.getAttackType` for an NPC or a summon: the template's
    /// `<attack type>` (Java's `baseAtkType`, `FIST` when the row names
    /// none). The weapon it holds (`rhand`) is display only:
    /// `Npc.getActiveWeaponItem()` and `Summon.getActiveWeaponItem()` are
    /// always null, so `getAttackType` never reads a weapon for either.
    pub fn attack_type(&self) -> crate::item_data::kinds::WeaponType {
        use crate::item_data::kinds::WeaponType;
        match WeaponType::from_name(&self.base_attack_type) {
            WeaponType::None => WeaponType::Fist,
            base => base,
        }
    }

    /// A `<parameters><param>` scalar as f64 with a default — Java
    /// `template.getParameters().getFloat(name, default)`.
    pub fn ai_param_f64(&self, name: &str, default: f64) -> f64 {
        self.ai_params
            .get(name)
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    }

    /// A `<parameters><param>` scalar as i32 with a default — Java
    /// `template.getParameters().getInt(name, default)` (e.g. the manor
    /// manager's `manor_id`).
    pub fn ai_param_i32(&self, name: &str, default: i32) -> i32 {
        self.ai_params
            .get(name)
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    }

    /// Membership in Java's `Monster` subtree (`Npc.isMonster()` —
    /// `instanceof Monster`): the auto-attackable mob types.
    pub fn is_monster(&self) -> bool {
        matches!(
            self.type_name.as_str(),
            "Monster"
                | "Chest"
                | "EventMonster"
                | "FeedableBeast"
                | "TamedBeast"
                | "GrandBoss"
                | "RaidBoss"
                | "FestivalMonster"
        )
    }

    /// Java `me instanceof Guard` — the town guards that hunt PKs. 186 NPCs on
    /// this dist. Distinct from the siege `Defender` guards, which have their
    /// own aggro path.
    pub fn is_guard(&self) -> bool {
        self.type_name == "Guard"
    }

    /// Java `NpcTemplate.isClan(Set<Integer> clans)`, asked of `self` — do
    /// these two factions overlap? Only `self`'s `ALL` (the generic clan id)
    /// matches everything: an `ALL` caller pulls every faction-bearing
    /// neighbour into its fight, but an `ALL` neighbour answers only a caller
    /// that shares one of its clans (or is `ALL` itself). Either side with no
    /// clan at all never matches.
    pub fn shares_clan_with(&self, other: &NpcTemplate) -> bool {
        if self.clans.is_empty() || other.clans.is_empty() {
            return false;
        }
        if self.clans.iter().any(|c| c == "ALL") {
            return true;
        }
        self.clans.iter().any(|c| other.clans.contains(c))
    }

    /// Java `NpcTemplate.isClan(Set<Integer> clans)` read one way round: is
    /// this template in any of `clans`? Unlike [`Self::shares_clan_with`],
    /// only *this* side's `ALL` matches everything — Java tests the generic
    /// clan id against its own set, never against the argument.
    pub fn is_clan(&self, clans: &[String]) -> bool {
        if self.clans.is_empty() || clans.is_empty() {
            return false;
        }
        self.clans.iter().any(|c| c == "ALL") || clans.iter().any(|c| self.clans.contains(c))
    }

    /// The NPCs the port drives with the `AttackableAI` think: monsters, town
    /// guards, and the `FriendlyMob` quest pixies (an `Attackable` that never
    /// aggroes a player — `Player.isAutoAttackable` refuses it — but hits back
    /// when struck).
    pub fn runs_attackable_ai(&self) -> bool {
        self.is_monster() || self.is_guard() || self.type_name == "FriendlyMob"
    }

    /// Membership in Java's `Attackable` subtree (`Creature.isAttackable()`
    /// override) — what `NpcInfo`'s ATTACKABLE byte and the HP status-bar on
    /// target derive from.
    pub fn is_attackable_class(&self) -> bool {
        self.is_monster()
            || matches!(
                self.type_name.as_str(),
                "Guard"
                    | "Defender"
                    | "FortCommander"
                    | "Doppelganger"
                    | "Block"
                    | "FriendlyMob"
                    | "FriendlyNpc"
            )
    }

    /// Java's `Folk` subtree, whose `initCharStatus` installs `FolkStatus` —
    /// a `reduceHp` that does nothing, so a merchant or a gatekeeper someone
    /// forced an attack on never loses HP. `UCTower` is a `Folk` too but
    /// overrides `reduceCurrentHp` itself, so it is left out.
    pub fn has_folk_status(&self) -> bool {
        matches!(
            self.type_name.as_str(),
            "Folk"
                | "Doorman"
                | "FortDoorman"
                | "KrateisCubeManager"
                | "KrateisMatchManager"
                | "Merchant"
                | "Fisherman"
                | "FortLogistics"
                | "FortManager"
                | "PetManager"
                | "Teleporter"
                | "UCHelper"
                | "UCManager"
                | "VillageMaster"
                | "Warehouse"
        )
    }

    /// `isAutoAttackable(Player)` narrowed to the no-PvP-state world: only the
    /// `Monster` subtree attacks/is attacked without force-use (Guards only
    /// auto-attack karma players, which don't exist yet).
    pub fn is_auto_attackable(&self) -> bool {
        self.is_monster()
    }

    /// Java `NpcTemplate.isQuestMonster()`, which is computed in the ctor as
    /// `_title.contains("Quest")` — not an XML flag. Quest mobs are excluded
    /// from the champion lottery so a quest chain's kill count cannot be
    /// gated behind a 10×-HP version of the target.
    pub fn is_quest_monster(&self) -> bool {
        self.title.contains("Quest")
    }

    /// `Npc.isRaid()` — `instanceof RaidBoss` (which `GrandBoss` extends).
    /// Used by the `NpcViewMod` drop-list preview to pick the raid rate.
    pub fn is_raid(&self) -> bool {
        matches!(self.type_name.as_str(), "RaidBoss" | "GrandBoss")
    }
}

/// One flattened drop entry for the community-board drop search (Java
/// `DropSearchBoard.CBDropHolder`): a single item's appearance in one NPC's
/// drop or spoil list, with the group chance already folded in.
#[derive(Debug, Clone)]
pub struct CbDrop {
    pub item_id: i32,
    pub npc_id: i32,
    pub npc_level: i32,
    pub min: i64,
    pub max: i64,
    /// Percent (0–100), group chance already folded (Java `chance / 100`).
    pub chance: f64,
    pub is_spoil: bool,
    pub is_raid: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct NpcData {
    by_id: FxHashMap<i32, NpcTemplate>,
    /// Lazily-built inverted index `item_id → [CbDrop]` for the community-board
    /// drop search (Java builds it eagerly in `DropSearchBoard`'s constructor;
    /// this port defers the ~35k-template scan until the first search click).
    ///
    /// Skipped by the snapshot cache for the reason [`Clone`] starts it cold:
    /// it is derived from `by_id`, so a decoded copy must rebuild it rather
    /// than trust bytes that were written before an `insert_for_test`.
    #[serde(skip)]
    drop_index: OnceLock<FxHashMap<i32, Vec<CbDrop>>>,
    /// `FakePlayerData` (each kept `<fakePlayer>` template's name, id and
    /// talkable flag, as `FakePlayerHolder`'s constructor registers them) and
    /// `FakePlayerChatManager`'s messages. Empty unless `EnableFakePlayers`
    /// is on, as in Java, where the templates are never built with the system
    /// off.
    fake_players: crate::fake_player_data::FakePlayerData,
    /// The `EnableFakePlayers` this catalogue was parsed under, so `//reload
    /// npc` parses the same way.
    fake_players_enabled: bool,
}

/// Hand-written rather than derived: `drop_index` is a cache *derived from*
/// `by_id`, so a copy must start cold. Deriving would carry a filled index into
/// a clone that then diverges through [`NpcData::insert_for_test`], and the
/// drop search would answer from the original's templates.
impl Clone for NpcData {
    fn clone(&self) -> Self {
        Self {
            by_id: self.by_id.clone(),
            drop_index: OnceLock::new(),
            fake_players: self.fake_players.clone(),
            fake_players_enabled: self.fake_players_enabled,
        }
    }
}

impl NpcData {
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(file_path: &str) -> Self {
        Self::load_from_with(file_path, true)
    }

    /// `NpcData.load()`, with Java's `Config.CUSTOM_NPC_DATA` branch: after the
    /// main tree, parse `stats/npcs/custom/` as well.
    ///
    /// **The port never read that directory**, which left 14 templates
    /// unloaded — among them the TvT event manager (70010/70011), so
    /// `//event_start TvT` spawned nothing at all, and Kadmos (1003000), so
    /// `//spawn 1003000` failed. The TvT test injected the template by hand
    /// with a comment saying it was doing so "*so `event_start`'s spawn
    /// resolves*", which is the shape a fixture takes when it is papering over
    /// a loader gap rather than exercising one.
    ///
    /// Java parses the custom directory **second**, so a custom file redefining
    /// an id wins. `parse_file` inserts into the same map, which reproduces
    /// that.
    pub fn load_from_with(file_path: &str, custom: bool) -> Self {
        Self::load_checked(file_path, custom, None, false)
    }

    /// [`Self::load_from_with`] against the loaded skills, as Java's parse
    /// does: a `<skillList>` row whose skill SkillData lacks is skipped (with
    /// Java's log line), so a repeated id whose later level is missing keeps
    /// the earlier one.
    ///
    /// `fake_players` is `EnableFakePlayers`: with it off (this dist) the
    /// `<fakePlayer>` templates are dropped, as Java's `continue` drops them.
    pub fn load_with_skills(
        file_path: &str,
        custom: bool,
        skills: &crate::SkillData,
        fake_players: bool,
    ) -> Self {
        Self::load_checked(file_path, custom, Some(skills), fake_players)
    }

    fn load_checked(
        file_path: &str,
        custom: bool,
        skills: Option<&crate::SkillData>,
        fake_players: bool,
    ) -> Self {
        let mut by_id = FxHashMap::default();
        let mut fake_player_data = crate::fake_player_data::FakePlayerData::default();
        let dir = format!("{file_path}{NPCS_DIR}");
        {
            let mut parse = |path: &std::path::Path| {
                parse_file(
                    path,
                    &mut by_id,
                    skills,
                    fake_players.then_some(&mut fake_player_data),
                );
            };
            for path in xml::xml_files_in(&dir) {
                parse(&path);
            }
            if custom {
                for path in xml::xml_files_in(format!("{dir}/custom")) {
                    parse(&path);
                }
            }
        }
        info!("NpcData: Loaded {} NPCs.", by_id.len());
        if fake_players {
            // `FakePlayerChatManager.load()`: `FakePlayerData.report()`, then
            // the chat table.
            info!(
                "FakePlayerData: Loaded {} templates.",
                fake_player_data.len()
            );
            fake_player_data.load_chat(file_path);
        }
        Self {
            by_id,
            drop_index: OnceLock::new(),
            fake_players: fake_player_data,
            fake_players_enabled: fake_players,
        }
    }

    /// `FakePlayerData.getProperName(name)`: the fake player's name as
    /// written, for a case-insensitive match; `None` when no kept
    /// `<fakePlayer>` template carries it (always, with the system off).
    pub fn fake_player_proper_name(&self, name: &str) -> Option<&str> {
        self.fake_players.proper_name(name)
    }

    /// `FakePlayerData` and `FakePlayerChatManager`'s messages.
    pub fn fake_players(&self) -> &crate::fake_player_data::FakePlayerData {
        &self.fake_players
    }

    /// `//reload fakeplayerchat`: `FakePlayerChatManager.load()`, which
    /// re-reads the table only with the system on.
    pub fn reload_fake_player_chat(&mut self, root: &str) {
        if self.fake_players_enabled {
            self.fake_players.load_chat(root);
        }
    }

    /// The `EnableFakePlayers` this catalogue was parsed under.
    pub fn fake_players_enabled(&self) -> bool {
        self.fake_players_enabled
    }

    pub fn get(&self, npc_id: i32) -> Option<&NpcTemplate> {
        self.by_id.get(&npc_id)
    }

    /// Java `NpcData.getTemplateByName` — first template whose name matches
    /// `name` case-insensitively (linear scan, as in Java). Used by the admin
    /// spawn commands, whose "Id/Name" input accepts a name in place of an id.
    pub fn get_by_name(&self, name: &str) -> Option<&NpcTemplate> {
        self.by_id
            .values()
            .find(|t| t.name.eq_ignore_ascii_case(name))
    }

    /// Java `NpcData.getAllMonstersOfLevel(level)` — templates of exactly
    /// `level` whose type is `Monster` (Java `isType`, case-insensitive). Sorted
    /// by id so the admin spawn-by-level menu's `Next` pagination is stable
    /// across calls (Java relies on unspecified FxHashMap order).
    pub fn monsters_of_level(&self, level: i32) -> Vec<&NpcTemplate> {
        let mut v: Vec<&NpcTemplate> = self
            .by_id
            .values()
            .filter(|t| t.level == level && t.type_name.eq_ignore_ascii_case("Monster"))
            .collect();
        v.sort_by_key(|t| t.id);
        v
    }

    /// Java `NpcData.getAllOfLevel(level)`: every template of exactly
    /// `level`, sorted by id as [`Self::monsters_of_level`] is.
    pub fn all_of_level(&self, level: i32) -> Vec<&NpcTemplate> {
        let mut v: Vec<&NpcTemplate> = self.by_id.values().filter(|t| t.level == level).collect();
        v.sort_by_key(|t| t.id);
        v
    }

    /// Java `NpcData.getAllNpcStartingWith(text)` — `Folk`-type templates whose
    /// name has `text` as a (case-sensitive) prefix. Sorted by id for stable
    /// pagination, as with [`Self::monsters_of_level`].
    pub fn folk_starting_with(&self, text: &str) -> Vec<&NpcTemplate> {
        let mut v: Vec<&NpcTemplate> = self
            .by_id
            .values()
            .filter(|t| t.type_name.eq_ignore_ascii_case("Folk") && t.name.starts_with(text))
            .collect();
        v.sort_by_key(|t| t.id);
        v
    }

    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    #[doc(hidden)]
    pub fn empty() -> Self {
        Self {
            by_id: FxHashMap::default(),
            drop_index: OnceLock::new(),
            fake_players: Default::default(),
            fake_players_enabled: false,
        }
    }

    /// Synthetic catalog for unit tests (same hook as `ItemData::from_templates`).
    #[doc(hidden)]
    pub fn from_templates(templates: Vec<NpcTemplate>) -> Self {
        Self {
            by_id: templates.into_iter().map(|t| (t.id, t)).collect(),
            drop_index: OnceLock::new(),
            fake_players: Default::default(),
            fake_players_enabled: false,
        }
    }

    /// Every loaded template (Java `NpcData.getTemplates`), unordered.
    pub fn all(&self) -> impl Iterator<Item = &NpcTemplate> {
        self.by_id.values()
    }

    /// The community-board drop index (Java `DropSearchBoard.buildDropIndex`):
    /// `item_id → [CbDrop]`, built on first use and cached. Adena (item 57) is
    /// excluded (Java `BLOCK_ID`); each item's list is sorted by NPC level.
    pub fn drop_index(&self) -> &FxHashMap<i32, Vec<CbDrop>> {
        self.drop_index.get_or_init(|| {
            const ADENA_ID: i32 = crate::item_data::ADENA_ID;
            let mut index: FxHashMap<i32, Vec<CbDrop>> = FxHashMap::default();
            let add = |index: &mut FxHashMap<i32, Vec<CbDrop>>,
                       t: &NpcTemplate,
                       d: &DropHolder,
                       chance: f64,
                       is_spoil: bool| {
                if d.item_id == ADENA_ID {
                    return;
                }
                index.entry(d.item_id).or_default().push(CbDrop {
                    item_id: d.item_id,
                    npc_id: t.id,
                    npc_level: t.level,
                    min: d.min,
                    max: d.max,
                    chance,
                    is_spoil,
                    is_raid: t.is_raid(),
                });
            };
            // Same insertion order as Java: three passes over the templates —
            // every grouped death drop (group chance folded in), then every
            // ungrouped death drop, then every spoil — so equal-level rows
            // keep that order through the stable level sort. The templates go
            // by id (Java walks `NpcData`'s map; a `FxHashMap` here would make
            // the tie order change between boots).
            let mut templates: Vec<&NpcTemplate> = self.by_id.values().collect();
            templates.sort_by_key(|t| t.id);
            for t in &templates {
                for group in &t.drop_groups {
                    let group_chance = group.chance / 100.0;
                    for d in &group.items {
                        add(&mut index, t, d, d.chance * group_chance, false);
                    }
                }
            }
            for t in &templates {
                for d in &t.drop_list_death {
                    add(&mut index, t, d, d.chance, false);
                }
            }
            for t in &templates {
                for d in &t.drop_list_spoil {
                    add(&mut index, t, d, d.chance, true);
                }
            }
            for list in index.values_mut() {
                list.sort_by_key(|d| d.npc_level);
            }
            index
        })
    }

    /// Register one synthetic template (same hook as `SkillData::insert_for_test`).
    #[doc(hidden)]
    pub fn insert_for_test(&mut self, t: NpcTemplate) {
        self.by_id.insert(t.id, t);
    }

    /// Register a fake player's name as a kept `<fakePlayer>` template would
    /// (`FakePlayerHolder` → `FakePlayerData.addFakePlayerName`).
    #[doc(hidden)]
    pub fn insert_fake_player_name_for_test(&mut self, name: &str) {
        self.fake_players.register(name, 0, true);
    }

    /// The shipped `<fakePlayer>` template `npc_id` (`custom/fpc_*.xml`),
    /// parsed as `EnableFakePlayers` on would keep it.
    #[cfg(any(test, feature = "test-support"))]
    pub fn shipped_fake_template_for_test(npc_id: i32) -> NpcTemplate {
        let mut by_id = FxHashMap::default();
        let mut registry = crate::fake_player_data::FakePlayerData::default();
        for file in ["fpc_passive.xml", "fpc_combat.xml"] {
            let path =
                std::path::PathBuf::from(format!("{}{NPCS_DIR}/custom/{file}", crate::DIST_GAME));
            parse_file(&path, &mut by_id, None, Some(&mut registry));
        }
        by_id.remove(&npc_id).expect("a shipped fake player")
    }

    /// Insert a `<fakePlayer>` template and register it with `FakePlayerData`
    /// as a kept one would be (`EnableFakePlayers` on), its chat table read.
    #[cfg(any(test, feature = "test-support"))]
    pub fn insert_fake_player_for_test(&mut self, t: NpcTemplate) {
        let talkable = t.fake_player.as_ref().is_none_or(|f| f.talkable);
        self.fake_players.register(&t.name, t.id, talkable);
        if self.fake_players.chat().is_empty() {
            self.fake_players.load_chat(crate::DIST_GAME);
        }
        self.fake_players_enabled = true;
        self.by_id.insert(t.id, t);
    }
}

/// A blank template with Java's `CreatureTemplate`/`NpcTemplate` defaults,
/// filled in by the parser (and handy for tests).
pub fn default_template(id: i32) -> NpcTemplate {
    NpcTemplate {
        id,
        display_id: id,
        level: 85,
        type_name: "Folk".to_string(),
        name: String::new(),
        title: String::new(),
        server_side_name: false,
        server_side_title: false,
        race: None,
        is_female: false,
        base_str: 40,
        base_int: 21,
        base_dex: 30,
        base_wit: 20,
        base_con: 43,
        base_men: 25,
        base_hp_max: 0.0,
        base_mp_max: 0.0,
        base_hp_reg: 0.0,
        base_mp_reg: 0.0,
        base_p_atk: 0.0,
        base_m_atk: 0.0,
        base_p_def: 0.0,
        base_m_def: 0.0,
        base_shld_def: 0.0,
        base_shld_rate: 0.0,
        base_p_atk_spd: 300.0,
        base_m_atk_spd: 333,
        base_atk_range: 40,
        base_attack_angle: 120,
        base_walk_spd: 50.0,
        base_run_spd: 120.0,
        collision_radius: 0.0,
        collision_height: 0.0,
        collision_radius_grown: 0.0,
        collision_height_grown: 0.0,
        base_rnd_dam: 0,
        base_crit_rate: 4.0,
        exp: 0.0,
        raid_points: 0.0,
        sp: 0.0,
        corpse_time: None,
        ex_crt_effect: true,
        drop_list_death: Vec::new(),
        drop_groups: Vec::new(),
        drop_list_spoil: Vec::new(),
        rhand: 0,
        lhand: 0,
        weapon_enchant: 0,
        base_attack_type: String::new(),
        attackable: true,
        targetable: true,
        talkable: true,
        show_name: true,
        can_move: true,
        can_be_sown: false,
        undying: false,
        flying: false,
        death_penalty: false,
        random_walk: false,
        random_animation: true,
        is_aggressive: false,
        ai_type: AiType::Fighter,
        min_skill_chance: 7,
        max_skill_chance: 15,
        clans: Vec::new(),
        ignore_clan_npc_ids: Vec::new(),
        minions: Vec::new(),
        aggro_range: 0,
        clan_help_range: 0,
        skill_list: Vec::new(),
        ai_params: FxHashMap::default(),
        ai_skill_params: FxHashMap::default(),
        base_element_res: [0; 6],
        base_attack_element: None,
        mp_reward: None,
        soul_shot: 0,
        spirit_shot: 0,
        soul_shot_chance: 0,
        spirit_shot_chance: 0,
        fake_player: None,
    }
}

fn parse_file(
    path: &std::path::Path,
    out: &mut FxHashMap<i32, NpcTemplate>,
    skills: Option<&crate::SkillData>,
    mut fake_players: Option<&mut crate::fake_player_data::FakePlayerData>,
) {
    let Ok(content) = std::fs::read_to_string(path) else {
        return;
    };

    let mut cur: Option<NpcTemplate> = None;
    // `<attack>`/`<defence>` exist both under `<stats>` (what we want) and
    // under `<stats><attribute>` (elemental values, skipped) — track the
    // `<attribute>` scope to tell them apart.
    let mut in_attribute = false;
    let mut drop_scope = DropScope::None;
    let mut cur_group: Option<DropGroup> = None;
    // `<corpseTime>` carries its value as element text.
    let mut in_corpse_time = false;
    let mut in_ex_crt_effect = false;
    let mut in_clan = false;
    let mut in_ignore_npc_id = false;
    // `<parameters>` can nest `<minions><npc .../></minions>` (and skill/param
    // rows). Those inner `<npc>` tags are minion references, NOT new templates:
    // treating them as template starts overwrites the parent's `cur` and drops
    // its whole body (stats + dropLists come after `<parameters>`). Suppress
    // all `<npc>` start/end handling while inside this block.
    let mut in_parameters = false;
    // `<skillList>` scope: only the `<skill id level/>` rows here are template
    // skills (Java `NpcTemplate._skills`). `<parameters>` also carries `<skill
    // name=.. id level/>` AI holders, which are NOT `getSkills()` — this scope
    // flag keeps them out.
    let mut in_skill_list = false;
    // `<minions>` scope inside `<parameters>` — `<parameters>` also carries
    // unrelated `<npc>`-shaped rows, so the escort list needs its own flag.
    let mut in_minions = false;
    let mut minion_group = String::new();
    // `<race>` text scope (Java `NpcTemplate.setRace`).
    let mut in_race = false;
    let mut in_sex = false;
    // `<ai>` scope: its `<skill minChance maxChance/>` child carries the
    // skill-chance pair (Java `minSkillChance`/`maxSkillChance`).
    let mut in_ai = false;

    for event in xml::events(&content) {
        let (e, self_closing) = match event {
            Event::Start(e) => (e, false),
            Event::Empty(e) => (e, true),
            Event::Text(text) => {
                if in_ex_crt_effect {
                    if let Some(t) = cur.as_mut() {
                        t.ex_crt_effect = text.trim().eq_ignore_ascii_case("true");
                    }
                } else if in_corpse_time {
                    if let Some(t) = cur.as_mut()
                        && let Ok(v) = text.trim().parse()
                    {
                        t.corpse_time = Some(v);
                    }
                } else if in_clan {
                    if let Some(t) = cur.as_mut() {
                        let name = text.trim().to_string();
                        if !name.is_empty() {
                            t.clans.push(name);
                        }
                    }
                } else if in_ignore_npc_id {
                    if let Some(t) = cur.as_mut()
                        && let Ok(v) = text.trim().parse()
                    {
                        t.ignore_clan_npc_ids.push(v);
                    }
                } else if in_race && let Some(t) = cur.as_mut() {
                    t.race = parse_race(text.trim());
                } else if in_sex && let Some(t) = cur.as_mut() {
                    t.is_female = text.trim().eq_ignore_ascii_case("FEMALE");
                }
                continue;
            }
            Event::End(e) => {
                match e.name().as_ref().to_ascii_lowercase().as_str() {
                    "parameters" => in_parameters = false,
                    "minions" => in_minions = false,
                    "skilllist" => in_skill_list = false,
                    "ai" => in_ai = false,
                    // A minion's `</npc>` inside `<parameters>` must not flush
                    // the parent template.
                    "npc" if !in_parameters => {
                        if let Some(t) = cur.take() {
                            finish_template(t, out);
                        }
                    }
                    "attribute" => in_attribute = false,
                    "corpsetime" => in_corpse_time = false,
                    "excrteffect" => in_ex_crt_effect = false,
                    "race" => in_race = false,
                    "sex" => in_sex = false,
                    "clan" => in_clan = false,
                    "ignorenpcid" => in_ignore_npc_id = false,
                    "drop" | "lucky" | "spoil" => drop_scope = DropScope::None,
                    "group" => {
                        if let (Some(t), Some(g)) = (cur.as_mut(), cur_group.take()) {
                            t.drop_groups.push(g);
                        }
                    }
                    _ => {}
                }
                continue;
            }
            _ => continue,
        };
        let name = e.name().as_ref().to_ascii_lowercase();
        match name.as_str() {
            "parameters" => in_parameters = !self_closing,
            "skilllist" => in_skill_list = !self_closing,
            // `<skillList><skill id level/>` — a template skill. (The
            // `name`-tagged `<parameters><skill>` rows never reach here:
            // `in_skill_list` is false inside `<parameters>`.)
            // Java keys the list by skill id (`skills.put(skill.getId(),
            // skill)`), so a repeated id keeps only its last level: 41
            // templates here list one twice (18799–18803 carry 4410 at 10 and
            // at 8), and both copies used to apply their passive stats.
            "skill" if in_skill_list => {
                if let Some(t) = cur.as_mut() {
                    add_list_skill(t, &e, path, skills);
                }
            }
            // `<ai><skill minChance maxChance primaryId …/>`: only the two
            // chances reach `NpcTemplate` (the skill ids are never read).
            // Antharas 29066–29068 and Behemoth Dragon 29069 set
            // `maxChance="25"`.
            "skill" if in_ai => {
                if let Some(t) = cur.as_mut() {
                    set_i32(&e, "minChance", &mut t.min_skill_chance);
                    set_i32(&e, "maxChance", &mut t.max_skill_chance);
                }
            }
            // `<parameters><skill name id level/>` — a parameter
            // SkillHolder (`union_skill`, boss AI skills). Keyed by
            // its `name` attribute, never merged into `skill_list`.
            "skill" if in_parameters => {
                if let (Some(t), Some(pname), Some(id)) =
                    (cur.as_mut(), attr_str(&e, "name"), attr_i32(&e, "id"))
                {
                    let level = attr_i32(&e, "level").unwrap_or(1);
                    t.ai_skill_params.insert(pname, (id, level));
                }
            }
            // `<parameters><param name value/>` — a scalar AI
            // parameter (`despawn_time`, `skill_delay`, …).
            "param" if in_parameters => {
                if let (Some(t), Some(pname), Some(v)) =
                    (cur.as_mut(), attr_str(&e, "name"), attr_str(&e, "value"))
                {
                    t.ai_params.insert(pname, v);
                }
            }
            // Minion references inside `<parameters>` are not templates
            // — but they *are* this NPC's escort list, so record them
            // on the parent before skipping the template handling.
            "npc" if in_parameters => {
                if in_minions && let (Some(t), Some(id)) = (cur.as_mut(), attr_i32(&e, "id")) {
                    t.minions.push(MinionHolder {
                        npc_id: id,
                        count: attr_i32(&e, "count").unwrap_or(1),
                        group: minion_group.clone(),
                    });
                }
                continue;
            }
            "npc" => {
                let Some(t) = new_template(&e) else {
                    continue;
                };
                cur = Some(t);
            }
            "attribute" => in_attribute = true,
            // `CreatureTemplate.set`: an absent base stat is 0 (`getDouble(
            // "baseSTR", 0)`), not a player class's 40/21/30/20/43/25. The 15
            // custom templates with a bare `<stats>` (Elpy 900100, the event
            // managers) rely on it.
            "stats" => {
                if let Some(t) = cur.as_mut() {
                    read_base_stats(t, &e);
                }
            }
            "vitals" => {
                if let Some(t) = cur.as_mut() {
                    set_f64(&e, "hp", &mut t.base_hp_max);
                    set_f64(&e, "mp", &mut t.base_mp_max);
                    set_f64(&e, "hpRegen", &mut t.base_hp_reg);
                    set_f64(&e, "mpRegen", &mut t.base_mp_reg);
                }
            }
            // `<attribute><defence fire=… dark=…/>` — the six element
            // defence bases (PLAN_G19_ATTRIBUTES.md).
            "defence" if in_attribute => {
                if let Some(t) = cur.as_mut() {
                    read_element_defence(t, &e);
                }
            }
            // `<attribute><attack type value/>` — the attack element.
            // A handful of templates declare several rows; last wins,
            // matching a repeated `set` of the same base stat.
            "attack" if in_attribute => {
                if let (Some(t), Some(ty)) = (cur.as_mut(), attr_str(&e, "type"))
                    && let Some(el) = crate::model::stats::Element::from_xml(&ty)
                {
                    let v = attr_f64(&e, "value").unwrap_or(0.0) as i32;
                    t.base_attack_element = Some((el, v));
                }
            }
            "attack" if !in_attribute => {
                if let Some(t) = cur.as_mut() {
                    read_base_attack(t, &e);
                }
            }
            "defence" if !in_attribute => {
                if let Some(t) = cur.as_mut() {
                    set_f64(&e, "physical", &mut t.base_p_def);
                    set_f64(&e, "magical", &mut t.base_m_def);
                    set_f64(&e, "shield", &mut t.base_shld_def);
                    set_f64(&e, "shieldRate", &mut t.base_shld_rate);
                }
            }
            "walk" => {
                if let Some(t) = cur.as_mut()
                    && let Some(v) = attr_f64(&e, "ground")
                {
                    // NpcData: `groundWalk <= 0 → 0.1`.
                    t.base_walk_spd = if v <= 0.0 { 0.1 } else { v };
                }
            }
            "run" => {
                if let Some(t) = cur.as_mut()
                    && let Some(v) = attr_f64(&e, "ground")
                {
                    t.base_run_spd = if v <= 0.0 { 0.1 } else { v };
                }
            }
            "mpreward" => {
                if let Some(t) = cur.as_mut() {
                    read_mp_reward(t, &e);
                }
            }
            "acquire" => {
                if let Some(t) = cur.as_mut() {
                    set_f64(&e, "exp", &mut t.exp);
                    set_f64(&e, "sp", &mut t.sp);
                    set_f64(&e, "raidPoints", &mut t.raid_points);
                }
            }
            "equipment" => {
                if let Some(t) = cur.as_mut() {
                    set_i32(&e, "rhand", &mut t.rhand);
                    set_i32(&e, "lhand", &mut t.lhand);
                    set_i32(&e, "weaponEnchant", &mut t.weapon_enchant);
                }
            }
            "status" => {
                if let Some(t) = cur.as_mut() {
                    read_status(t, &e);
                }
            }
            "ai" => {
                in_ai = !self_closing;
                if let Some(t) = cur.as_mut() {
                    if let Some(v) = attr_bool(&e, "isAggressive") {
                        t.is_aggressive = v;
                    }
                    set_i32(&e, "aggroRange", &mut t.aggro_range);
                    set_i32(&e, "clanHelpRange", &mut t.clan_help_range);
                    if let Some(v) = attr_str(&e, "type") {
                        t.ai_type = AiType::parse(&v);
                    }
                }
            }
            // `if (!FAKE_PLAYERS_ENABLED && fakePlayer) continue;` — Java
            // never registers the template. `EnableFakePlayers = False` here,
            // so the template is dropped on the spot (its remaining children
            // then have nothing to fill). Without this, `Others/FakePlayers.xml`
            // stood "Evi" (80000) up in Giran as a plain Folk, and the nine
            // `fpc_combat` ones loaded as monsters.
            //
            // With the system on, Java keeps the template and its
            // `FakePlayerHolder` registers the name with `FakePlayerData`
            // (`addFakePlayerName(name.toLowerCase(), name)`), which
            // `CharacterCreate` and `RequestCharacterNameCreatable` refuse.
            // The template keeps the holder (`NpcTemplate._fakePlayerInfo`):
            // its look is `FakePlayerInfo`, and the name lookups read the
            // registration.
            "fakeplayer" => match fake_players.as_deref_mut() {
                Some(registry) => {
                    if let Some(t) = cur.as_mut() {
                        let info = crate::fake_player_data::FakePlayerInfo::parse(&e);
                        registry.register(&t.name, t.id, info.talkable);
                        t.fake_player = Some(Box::new(info));
                    }
                }
                None => cur = None,
            },
            // `NpcData`: `case "shots"` — `soul`, `spirit`, `shotChance`,
            // `spiritChance`.
            "shots" => {
                if let Some(t) = cur.as_mut() {
                    set_i32(&e, "soul", &mut t.soul_shot);
                    set_i32(&e, "spirit", &mut t.spirit_shot);
                    set_i32(&e, "shotChance", &mut t.soul_shot_chance);
                    set_i32(&e, "spiritChance", &mut t.spirit_shot_chance);
                }
            }
            "corpsetime" => in_corpse_time = !self_closing,
            "excrteffect" => in_ex_crt_effect = !self_closing,
            "race" => in_race = !self_closing,
            "sex" => in_sex = !self_closing,
            "minions" => {
                in_minions = !self_closing;
                if in_minions {
                    minion_group = attr_str(&e, "name").unwrap_or_else(|| "Privates".to_string());
                }
            }
            "clan" => in_clan = !self_closing,
            "ignorenpcid" => in_ignore_npc_id = !self_closing,
            "drop" => drop_scope = DropScope::Death,
            "spoil" => drop_scope = DropScope::Spoil,
            // `DropType.LUCKY`: "Lucky drops are added to normal drops and
            // calculated later."
            "lucky" => drop_scope = DropScope::Lucky,
            "group" => {
                cur_group = Some(DropGroup {
                    chance: attr_f64(&e, "chance").unwrap_or(0.0),
                    items: Vec::new(),
                });
            }
            "item" if drop_scope != DropScope::None || cur_group.is_some() => {
                add_drop_item(&e, &drop_scope, &mut cur_group, &mut cur);
            }
            "radius" => {
                if let Some(t) = cur.as_mut() {
                    set_f64(&e, "normal", &mut t.collision_radius);
                    set_f64(&e, "grown", &mut t.collision_radius_grown);
                }
            }
            "height" => {
                if let Some(t) = cur.as_mut() {
                    set_f64(&e, "normal", &mut t.collision_height);
                    set_f64(&e, "grown", &mut t.collision_height_grown);
                }
            }
            _ => {}
        }
        // Self-closing `<npc …/>` (no children) — no End event follows.
        if self_closing
            && name.as_str() == "npc"
            && let Some(t) = cur.take()
        {
            finish_template(t, out);
        }
    }
}

/// `<dropLists>` scope: which list `<item>` lines belong to.
#[derive(PartialEq)]
enum DropScope {
    None,
    Death,
    Lucky,
    Spoil,
}

/// `<skillList><skill id level/>` — a template skill; an id the skill data
/// does not know is warned about and skipped.
fn add_list_skill(
    t: &mut NpcTemplate,
    e: &quick_xml::events::BytesStart,
    path: &std::path::Path,
    skills: Option<&crate::SkillData>,
) {
    let Some(id) = attr_i32(e, "id") else {
        return;
    };
    let level = attr_i32(e, "level").unwrap_or(1);
    if skills.is_some_and(|sd| sd.get(id, level).is_none()) {
        warn!(
            "[{}] skill not found. NPC ID: {} Skill ID: {id} Skill Level: {level}",
            path.file_name().and_then(|n| n.to_str()).unwrap_or(""),
            t.id
        );
        return;
    }
    match t.skill_list.iter_mut().find(|(known, _)| *known == id) {
        Some(entry) => entry.1 = level,
        None => t.skill_list.push((id, level)),
    }
}

/// A template's `<npc>` start tag: the attributes over [`default_template`];
/// `None` when it has no `id`.
fn new_template(e: &quick_xml::events::BytesStart) -> Option<NpcTemplate> {
    let id = attr_i32(e, "id")?;
    let mut t = default_template(id);
    if let Some(v) = attr_i32(e, "displayId") {
        t.display_id = v;
    }
    if let Some(v) = attr_i32(e, "level") {
        t.level = v;
    }
    if let Some(v) = attr_str(e, "type") {
        t.type_name = v;
    }
    t.name = attr_str(e, "name").unwrap_or_default();
    t.title = attr_str(e, "title").unwrap_or_default();
    // NpcTemplate.set: randomWalk defaults to `!type.equals("Guard")`,
    // undying to "not a Monster, RaidBoss or GrandBoss".
    t.random_walk = t.type_name != "Guard";
    t.undying = !matches!(t.type_name.as_str(), "Monster" | "RaidBoss" | "GrandBoss");
    t.server_side_name = attr_bool(e, "usingServerSideName").unwrap_or(false);
    t.server_side_title = attr_bool(e, "usingServerSideTitle").unwrap_or(false);
    Some(t)
}

/// `<stats str int dex wit con men>`, each absent one 0.
fn read_base_stats(t: &mut NpcTemplate, e: &quick_xml::events::BytesStart) {
    t.base_str = attr_i32(e, "str").unwrap_or(0);
    t.base_int = attr_i32(e, "int").unwrap_or(0);
    t.base_dex = attr_i32(e, "dex").unwrap_or(0);
    t.base_wit = attr_i32(e, "wit").unwrap_or(0);
    t.base_con = attr_i32(e, "con").unwrap_or(0);
    t.base_men = attr_i32(e, "men").unwrap_or(0);
}

/// `<attribute><defence fire=… dark=…/>`: the six element defence bases.
fn read_element_defence(t: &mut NpcTemplate, e: &quick_xml::events::BytesStart) {
    for (i, key) in ["fire" as &str, "water", "wind", "earth", "holy", "dark"]
        .iter()
        .enumerate()
    {
        if let Some(v) = attr_f64(e, key) {
            t.base_element_res[i] = v as i32;
        }
    }
}

/// `<stats><attack …/>`: the physical attack bases.
fn read_base_attack(t: &mut NpcTemplate, e: &quick_xml::events::BytesStart) {
    set_f64(e, "physical", &mut t.base_p_atk);
    set_f64(e, "magical", &mut t.base_m_atk);
    set_f64(e, "attackSpeed", &mut t.base_p_atk_spd);
    if let Some(kind) = attr_str(e, "type") {
        t.base_attack_type = kind;
    }
    set_i32(e, "range", &mut t.base_atk_range);
    set_i32(e, "width", &mut t.base_attack_angle);
    set_i32(e, "random", &mut t.base_rnd_dam);
    set_f64(e, "critical", &mut t.base_crit_rate);
}

/// `<mpReward value type ticks affects/>`.
fn read_mp_reward(t: &mut NpcTemplate, e: &quick_xml::events::BytesStart) {
    t.mp_reward = Some(MpReward {
        value: attr_f64(e, "value").unwrap_or(0.0) as i32,
        percent: attr_str(e, "type").as_deref() == Some("PER"),
        ticks: attr_f64(e, "ticks").unwrap_or(0.0) as i32,
        party: attr_str(e, "affects").as_deref() == Some("PARTY"),
    });
}

/// `<status …/>`: the behaviour flags.
fn read_status(t: &mut NpcTemplate, e: &quick_xml::events::BytesStart) {
    t.attackable = attr_bool(e, "attackable").unwrap_or(true);
    t.targetable = attr_bool(e, "targetable").unwrap_or(true);
    t.talkable = attr_bool(e, "talkable").unwrap_or(true);
    t.show_name = attr_bool(e, "showName").unwrap_or(true);
    t.can_move = attr_bool(e, "canMove").unwrap_or(true);
    t.can_be_sown = attr_bool(e, "canBeSown").unwrap_or(false);
    if let Some(v) = attr_bool(e, "undying") {
        t.undying = v;
    }
    t.flying = attr_bool(e, "flying").unwrap_or(false);
    t.death_penalty = attr_bool(e, "isDeathPenalty").unwrap_or(false);
    if let Some(v) = attr_bool(e, "randomWalk") {
        t.random_walk = v;
    }
    if let Some(v) = attr_bool(e, "randomAnimation") {
        t.random_animation = v;
    }
}

/// A `<dropLists>` `<item>` line: into the open `<group>`, else the death or
/// spoil list the scope names.
fn add_drop_item(
    e: &quick_xml::events::BytesStart,
    drop_scope: &DropScope,
    cur_group: &mut Option<DropGroup>,
    cur: &mut Option<NpcTemplate>,
) {
    let holder = DropHolder {
        item_id: attr_i32(e, "id").unwrap_or(0),
        min: attr_i32(e, "min").unwrap_or(1) as i64,
        max: attr_i32(e, "max").unwrap_or(1) as i64,
        chance: attr_f64(e, "chance").unwrap_or(0.0),
        lucky: *drop_scope == DropScope::Lucky,
    };
    if let Some(g) = cur_group.as_mut() {
        g.items.push(holder);
    } else if matches!(drop_scope, DropScope::Death | DropScope::Lucky) {
        if let Some(t) = cur.as_mut() {
            t.drop_list_death.push(holder);
        }
    } else if *drop_scope == DropScope::Spoil
        && let Some(t) = cur.as_mut()
    {
        t.drop_list_spoil.push(holder);
    }
}

fn finish_template(mut t: NpcTemplate, out: &mut FxHashMap<i32, NpcTemplate>) {
    // `NpcData`: "Drops are sorted by chance (high to low)" — a stable sort,
    // so equal chances keep the file's order. The occurrence cap keeps the
    // first lines that drop, so the order decides what a kill can give.
    let by_chance = |a: &DropHolder, b: &DropHolder| b.chance.total_cmp(&a.chance);
    t.drop_list_death.sort_by(by_chance);
    t.drop_list_spoil.sort_by(by_chance);
    // `DropGroupHolder.sortByChance`: inside a group, low to high (stable).
    // The group roll accumulates the chances line by line, so the order
    // decides which line pays: Halisha 29047 lists 16.7 before 16.66 ×5 and
    // 9.1 before 9.09 ×10.
    for group in &mut t.drop_groups {
        group.items.sort_by(|a, b| a.chance.total_cmp(&b.chance));
    }
    // NpcTemplate.set: `_canMove = baseWalkSpd <= 0.1 || canMove` — the 0.1
    // walk-speed sentinel (see the `<walk>` branch) means "pinned in place",
    // but Java ORs it, so it *enables* movement. Kept faithfully.
    if t.base_walk_spd <= 0.1 {
        t.can_move = true;
    }
    out.insert(t.id, t);
}

/// `<race>` → `Race` ordinal — playable races *and* the creature-category
/// values (`UNDEAD`, `BEAST`, …), via the same shared enum
/// [`crate::enums::Race`] uses for `Player.race`/`respawn.xml`. A playable
/// race here still never equals a monster's, and vice versa — the ordinals
/// don't overlap — so extending past the original six playable-only values
/// doesn't change any existing `npc.race == player.race` comparison.
fn parse_race(text: &str) -> Option<i32> {
    let upper = text.to_ascii_uppercase();
    // "DARKELF" (no underscore) isn't a real `<race>` value on this dist, but
    // predates this function's move to `Race::from_name` — kept for safety.
    let normalized = if upper == "DARKELF" {
        "DARK_ELF"
    } else {
        upper.as_str()
    };
    crate::enums::Race::from_name(normalized).map(|r| r.ordinal())
}

/// An attribute's value with XML entities resolved.
///
/// The raw text is not the string: `&amp;` is five characters in the file and
/// one in the name a player reads. Two attributes on this dist carry one (npc
/// 1594, "Singer & Dancer Agathion"), and without the unescape they reach
/// `NpcInfo` — for a template flagged `usingServerSideName` — still spelled
/// `&amp;`.
fn attr_str(e: &quick_xml::events::BytesStart, key: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == key)
        .map(|a| {
            a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .map(std::borrow::Cow::into_owned)
                .unwrap_or_else(|_| a.value.into_owned())
        })
}

fn attr_i32(e: &quick_xml::events::BytesStart, key: &str) -> Option<i32> {
    attr_str(e, key).and_then(|v| v.parse().ok())
}

fn attr_f64(e: &quick_xml::events::BytesStart, key: &str) -> Option<f64> {
    attr_str(e, key).and_then(|v| v.parse().ok())
}

fn attr_bool(e: &quick_xml::events::BytesStart, key: &str) -> Option<bool> {
    attr_str(e, key).map(|v| v == "true")
}

fn set_i32(e: &quick_xml::events::BytesStart, key: &str, dst: &mut i32) {
    if let Some(v) = attr_i32(e, key) {
        *dst = v;
    }
}

fn set_f64(e: &quick_xml::events::BytesStart, key: &str, dst: &mut f64) {
    if let Some(v) = attr_f64(e, key) {
        *dst = v;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dist;

    /// The bug this guards: `quick-xml` hands back the attribute's raw text,
    /// so an entity survives into the string a player reads.
    #[test]
    fn xml_entities_in_an_attribute_are_resolved() {
        let e = quick_xml::events::BytesStart::from_content(r#"npc name="a &amp; ""#, 3);
        assert_eq!(attr_str(&e, "name").as_deref(), Some("a & "));
    }

    #[test]
    fn loads_real_dist_files() {
        let data = dist::npcs();
        // Java startup: "NpcData: Loaded ~13k NPCs" — pin a floor, not the
        // exact count, so datapack tweaks don't churn the test.
        assert!(
            data.len() > 10_000,
            "expected >10k NPC templates, got {}",
            data.len()
        );

        // Thomas D. Turkey (id 100) — the first template in 00100-00199.xml,
        // hand-checked against the XML.
        let t = data.get(100).expect("npc 100");
        assert_eq!(t.name, "Thomas D. Turkey");
        assert_eq!(t.level, 80);
        assert_eq!(t.type_name, "Folk");
        assert_eq!(t.base_hp_max, 3290.0);
        assert_eq!(t.base_p_atk_spd, 253.0);
        assert_eq!(t.base_run_spd, 160.0);
        assert_eq!(t.collision_radius, 25.0);
        assert_eq!(t.collision_height, 35.0);
        assert_eq!(t.aggro_range, 300);
        assert!(!t.is_monster());

        // Elemental <attribute><defence fire=…/> must not clobber base_p_def.
        assert_eq!(t.base_p_def, 341.375);
        assert_eq!(t.base_m_def, 249.80341);

        // Npc 1594 carried this dist's only escaped attributes on Interlude
        // (`Singer &amp; Dancer`); Salvation spells the name out, so no npc
        // attribute here needs unescaping any more.
        let agathion = data.get(1594).expect("npc 1594");
        assert_eq!(agathion.name, "Singer and Dancer Agathion");

        // A real monster: npc 20001 (unnamed on Salvation).
        let g = data.get(20001).expect("npc 20001");
        assert!(g.is_monster());
        assert!(g.is_attackable_class());
        // <attack random="30" critical="4"> feed the G9 combat formulas.
        assert_eq!(g.base_rnd_dam, 30);
        assert_eq!(g.base_crit_rate, 4.0);

        // Starting-village Gremlin (18342): has aggroRange 450 but no
        // isAggressive flag — must stay passive (the aggroRange-implies-
        // aggressive bug made newbie mobs hostile).
        let sg = data.get(18342).expect("npc 18342");
        assert_eq!(sg.aggro_range, 450);
        assert!(!sg.is_aggressive);
        // Gora Werewolf (20012) is the first mob with isAggressive="true".
        assert!(data.get(20012).expect("npc 20012").is_aggressive);

        // Goblin (20003): drop list + aggro range, hand-checked from the XML.
        let goblin = data.get(20003).expect("npc 20003");
        assert_eq!(goblin.aggro_range, 450);
        assert!(!goblin.is_aggressive);
        assert_eq!(goblin.drop_list_death.len(), 11);
        let adena = goblin
            .drop_list_death
            .iter()
            .find(|d| d.item_id == 57)
            .expect("adena line");
        assert_eq!((adena.min, adena.max), (1, 1));
        assert_eq!(adena.chance, 70.0);
        assert!(goblin.drop_groups.is_empty());
        // <spoil> lines land in `drop_list_spoil` (Goblin 20003: Magic Ring
        // 11.41%, Recipe: Broadsword 0.3%) — a separate list from the 11
        // `<drop>` lines.
        assert_eq!(goblin.drop_list_spoil.len(), 2);
        let magic_ring = goblin
            .drop_list_spoil
            .iter()
            .find(|d| d.item_id == 116)
            .expect("spoil Magic Ring");
        assert_eq!(magic_ring.chance, 11.41);

        // <corpseTime> element text (npc 103, Holiday Santa); absent = None.
        assert_eq!(data.get(103).unwrap().corpse_time, Some(3));
        assert_eq!(g.corpse_time, None);

        // getTemplateByName (admin spawn "Id/Name" input): case-insensitive
        // exact-name match. "Gremlin" is a real name; several ids share it, so
        // (like Java) which one is returned is unspecified — assert on the name.
        assert_eq!(
            data.get_by_name("Gremlin").map(|t| t.name.as_str()),
            Some("Gremlin")
        );
        assert_eq!(
            data.get_by_name("gremlin").map(|t| t.name.as_str()),
            Some("Gremlin")
        );
        assert!(data.get_by_name("NoSuchNpcName").is_none());

        // getAllMonstersOfLevel (spawn-by-level "List" buttons): exact level +
        // Monster type, id-sorted. Gremlin (20001) is level 1, type Monster.
        let lvl1 = data.monsters_of_level(1);
        assert!(
            lvl1.iter().any(|t| t.id == 20001),
            "Gremlin should be a level-1 Monster"
        );
        assert!(
            lvl1.iter()
                .all(|t| t.level == 1 && t.type_name.eq_ignore_ascii_case("Monster"))
        );
        assert!(
            lvl1.windows(2).all(|w| w[0].id <= w[1].id),
            "monsters_of_level sorted by id"
        );
        // Folk 100 (Thomas D. Turkey) is not a monster of any level.
        assert!(!data.monsters_of_level(80).iter().any(|t| t.id == 100));

        // getAllNpcStartingWith (A–Z letter buttons): Folk type + name prefix.
        let t_folk = data.folk_starting_with("T");
        assert!(
            t_folk.iter().any(|t| t.id == 100),
            "Thomas D. Turkey should list under 'T'"
        );
        assert!(
            t_folk
                .iter()
                .all(|t| t.type_name.eq_ignore_ascii_case("Folk") && t.name.starts_with('T'))
        );
    }

    /// The one dist file with `<group chance>` drops (29000-29099.xml).
    /// Scarlet van Halisha (29047) is its first grouped npc: 19 groups, the
    /// first `<group chance="30">` holding one item.
    #[test]
    fn grouped_drops_parse() {
        let data = dist::npcs();
        let t = data.get(29047).expect("npc 29047");
        assert_eq!(t.drop_groups.len(), 19);
        let group = &t.drop_groups[0];
        assert_eq!(group.chance, 30.0);
        assert_eq!(group.items.len(), 1);
    }

    #[test]
    fn drop_index_inverts_drops_and_excludes_adena() {
        let data = dist::npcs();
        let index = data.drop_index();
        // Adena (57) is on the block list — never indexed.
        assert!(
            !index.contains_key(&57),
            "adena excluded from the drop index"
        );
        // Goblin (20003) spoils Magic Ring (116) — a spoil entry maps back to it.
        let ring = index.get(&116).expect("Magic Ring indexed");
        let goblin_spoil = ring
            .iter()
            .find(|d| d.npc_id == 20003 && d.is_spoil)
            .expect("goblin spoils Magic Ring");
        assert_eq!(goblin_spoil.npc_level, data.get(20003).unwrap().level);
        // Each item's list is sorted by NPC level (ascending).
        assert!(
            ring.windows(2).all(|w| w[0].npc_level <= w[1].npc_level),
            "sorted by level"
        );
        // Cached: a second call returns the same populated map.
        assert!(
            std::ptr::eq(index, data.drop_index()),
            "drop index is built once and cached"
        );
    }

    /// Round 8: `NpcData` + `NpcTemplate.set` defaults, against the real
    /// datapack, each value worked out from Java's rules by hand.
    #[test]
    fn template_defaults_follow_java_rules() {
        let data = dist::npcs();

        // `attackSpeed` is a double: Jermann 3472 keeps its fraction.
        assert_eq!(data.get(3472).expect("npc 3472").base_p_atk_spd, 364.32);

        // `skills.put(id, skill)`: 18799 lists 4410 at 10, then at 8.
        let t = data.get(18799).expect("npc 18799");
        let p_atk: Vec<_> = t.skill_list.iter().filter(|(id, _)| *id == 4410).collect();
        assert_eq!(p_atk, [&(4410, 8)]);

        // `<ai><skill maxChance>`; `minChance` absent keeps Java's 7.
        let antharas = data.get(29066).expect("npc 29066");
        assert_eq!(
            (antharas.min_skill_chance, antharas.max_skill_chance),
            (7, 25)
        );
        assert_eq!(data.get(32656).expect("npc 32656").max_skill_chance, 0);
        assert_eq!(data.get(20001).expect("npc 20001").max_skill_chance, 15);

        // A bare `<stats>` leaves every base stat at CreatureTemplate's 0;
        // and an `EventMonster` without `undying` is undying.
        let elpy = data.get(900_100).expect("npc 900100");
        assert_eq!(
            [
                elpy.base_str,
                elpy.base_int,
                elpy.base_dex,
                elpy.base_wit,
                elpy.base_con,
                elpy.base_men
            ],
            [0; 6]
        );
        assert!(elpy.is_monster() && elpy.undying);
        // A Monster that says nothing stays mortal; a Folk that says nothing
        // (Thomas D. Turkey 100) is undying; `undying="false"` wins (18799).
        assert!(!data.get(20001).unwrap().undying);
        assert!(data.get(100).unwrap().undying);
        assert!(!t.undying);

        // `<status flying="true">` (Holiday Sled 105); absent is false.
        assert!(data.get(105).expect("npc 105").flying);
        assert!(!data.get(100).unwrap().flying);

        // `EnableFakePlayers = False`: the `<fakePlayer>` templates are
        // never registered, so FakePlayers.xml's Evi has nothing to spawn.
        assert!(data.get(80_000).is_none(), "fpc_passive Evi");
        assert!(data.get(81_001).is_none(), "fpc_combat Siegfield");

        // `DropGroupHolder.sortByChance`: low to high inside each group, so
        // Halisha's 16.7 line moves behind its five 16.66 ones.
        let halisha = data.get(29047).expect("npc 29047");
        for group in &halisha.drop_groups {
            assert!(group.items.windows(2).all(|w| w[0].chance <= w[1].chance));
        }
        assert!(halisha.drop_groups.iter().any(|g| {
            g.items.len() == 6 && g.items[0].chance == 16.66 && g.items[5].chance == 16.7
        }));
    }

    #[test]
    fn status_flags_parse() {
        let data = dist::npcs();
        // Npc 101: <status attackable="false" canMove="false"/>.
        let t = data.get(101).expect("npc 101");
        assert!(!t.attackable);
        assert!(!t.can_move);
        assert!(!t.flying);
        // Mutant Bird: <status undying="false" flying="true" canBeSown="true"/>.
        assert!(data.get(22602).expect("npc 22602").flying);
    }

    /// An NPC whose `<parameters>` nests `<minions><npc .../></minions>` must
    /// still parse fully: the minion references are not templates, so they must
    /// not overwrite the parent's `cur` (which used to swallow the parent's
    /// whole body — stats *and* the `<dropLists>` that follow `<parameters>`).
    /// Raid boss 3404 (Tracker Captain Sharuk) declares minions 3405/3406 then
    /// a 24-line `<drop>` list and a `<lucky>` one.
    #[test]
    fn npc_with_nested_minions_keeps_its_body_and_drops() {
        let data = dist::npcs();

        let boss = data
            .get(3404)
            .expect("npc 3404 must load despite nested minions");
        assert_eq!(boss.type_name, "RaidBoss");
        assert_eq!(boss.level, 23);
        // The 24 `<drop>` lines and the `<lucky>` one Java adds to them.
        assert_eq!(boss.drop_list_death.len(), 25, "all 25 death drops parsed");
        assert_eq!(boss.drop_list_death.iter().filter(|d| d.lucky).count(), 1);
        assert!(
            boss.drop_list_death
                .windows(2)
                .all(|w| w[0].chance >= w[1].chance),
            "sorted by chance, high to low"
        );
        assert!(
            boss.drop_list_death.iter().any(|d| d.item_id == 955),
            "D-grade enchant scroll drop"
        );

        // The minion ref must not have created/corrupted 3405: its own later
        // `<npc>` block is the real definition (a level-22 Monster).
        let minion = data.get(3405).expect("npc 3405 real block");
        assert_eq!(minion.type_name, "Monster");
        assert_eq!(minion.level, 22);
    }
}

#[cfg(test)]
mod clan_tests {
    use crate::dist;

    /// The `<minions>` parse, against the real datapack.
    #[test]
    fn parses_minions_from_dist() {
        let data = dist::npcs();
        let leaders = data.all().filter(|t| !t.minions.is_empty()).count();
        let entries: usize = data.all().map(|t| t.minions.len()).sum();
        println!("MINION LEADERS={leaders} ENTRIES={entries}");
        // 527 NPCs carry `<parameters><minions>` blocks, some declaring
        // several groups each. The entry count is the check that matters:
        // every one of the 1142 `<npc>` rows is captured.
        assert_eq!(leaders, 527, "expected the dist's 527 minion-leading NPCs");
        assert_eq!(entries, 1142, "expected the dist's 1142 minion entries");

        // Tracker Captain Sharuk 3404 declares 3402 x3 and 3403 x1.
        let boss = data.get(3404).expect("3404 loads");
        assert!(!boss.minions.is_empty(), "3404 must carry its escort");
    }

    /// The `<clanList>` parse, against the real datapack — a fixture would
    /// agree with whatever the parser does.
    #[test]
    fn parses_clans_and_guards_from_dist() {
        let data = dist::npcs();
        let with_clans = data.all().filter(|t| !t.clans.is_empty()).count();
        let guards = data.all().filter(|t| t.is_guard()).count();
        let ignores = data
            .all()
            .filter(|t| !t.ignore_clan_npc_ids.is_empty())
            .count();
        println!("CLANS={with_clans} GUARDS={guards} IGNORES={ignores}");
        assert!(
            with_clans > 2000,
            "expected thousands of faction NPCs, got {with_clans}"
        );
        assert!(guards > 100, "expected ~186 Guard templates, got {guards}");
        assert!(
            ignores > 0,
            "expected some ignoreNpcId lists, got {ignores}"
        );

        // Cave Servant 20236 sits in a clanList that also carries ignoreNpcIds.
        if let Some(t) = data.get(20236) {
            assert!(!t.clans.is_empty(), "20236 should carry a clan");
        }
    }
}

#[cfg(test)]
mod race_tests {
    use crate::dist;

    /// `<race>` parses to the `Race` ordinal for both the five playable races
    /// (the Newbie Guides' own-race gate reads this field) and the
    /// creature-category values (G19's `AttackTrait`/`*_WEAKNESS` reads
    /// those) — the ordinals never collide, so a monster's race still never
    /// equals a player's.
    #[test]
    fn parses_playable_races_from_dist() {
        let data = dist::npcs();
        // One Newbie Guide per starter village. Id order is *not* race
        // order: 30601 is the Dwarven village (DWARF=4), 30602 the Orc one
        // (ORC=3).
        for (npc_id, race) in [(30598, 0), (30599, 1), (30600, 2), (30601, 4), (30602, 3)] {
            let t = data.get(npc_id).unwrap_or_else(|| panic!("{npc_id} loads"));
            assert_eq!(t.race, Some(race), "npc {npc_id} race");
        }
        // A monster's `<race>UNDEAD</race>` (Festering Zombie 2530) parses
        // too (24), and it's still never equal to any playable race's
        // ordinal (0-6).
        assert_eq!(
            data.get(2530).and_then(|t| t.race),
            Some(crate::enums::Race::Undead.ordinal()),
            "undead parses to its own Race ordinal"
        );
    }
}

#[cfg(test)]
mod fake_player_tests {
    use super::*;

    /// `EnableFakePlayers` on: `fpc_passive.xml`'s Evi (80000) is kept and
    /// `FakePlayerData` learns her name, matched case-insensitively and
    /// answered as written. Off, the template and the name are both gone.
    #[test]
    fn fake_player_names_follow_enable_fake_players() {
        let path = std::path::PathBuf::from(format!(
            "{}{NPCS_DIR}/custom/fpc_passive.xml",
            crate::DIST_GAME
        ));
        let mut by_id = FxHashMap::default();
        let mut registry = crate::fake_player_data::FakePlayerData::default();
        parse_file(&path, &mut by_id, None, Some(&mut registry));
        assert!(by_id.contains_key(&80_000), "kept with the system on");
        let evi = by_id[&80_000].fake_player.clone().expect("the holder");
        assert_eq!(evi.class_id, 188);
        assert_eq!((evi.hair, evi.hair_color, evi.face), (1, 1, 0));
        assert_eq!(evi.equip_rhand, 17294);
        assert_eq!(evi.equip_cloak, 40200);
        assert_eq!(evi.name_color, 0xFFFFFF);
        assert_eq!(evi.title_color, 0xECF9A2);
        assert!(evi.talkable);
        let data = NpcData {
            by_id,
            drop_index: OnceLock::new(),
            fake_players: registry,
            fake_players_enabled: true,
        };
        assert_eq!(data.fake_player_proper_name("eVI"), Some("Evi"));
        assert_eq!(data.fake_player_proper_name("Evil"), None);
        assert_eq!(data.fake_players().npc_id_by_name("Evi"), Some(80_000));
        assert!(data.fake_players().is_talkable("evi"));

        let mut by_id = FxHashMap::default();
        parse_file(&path, &mut by_id, None, None);
        assert!(!by_id.contains_key(&80_000), "dropped with the system off");
    }
}
