//! Port of `data/xml/NpcData` scoped to G8's static-world slice: identity,
//! display fields, the base stats `NpcInfo`/targeting need, and the status/ai
//! flags that gate spawning and interaction. Skill lists, drop lists, elemental
//! attributes, mp rewards, and AI parameters wait for the combat/AI milestone
//! (G9) — same "parse what the milestone consumes" pattern as `ItemData` (G5).

use crate::data::xml;
use std::collections::HashMap;
use std::sync::OnceLock;

use quick_xml::events::Event;
use tracing::info;

pub const NPCS_DIR: &str = "data/stats/npcs";

/// One `<item id min max chance>` drop line (Java `DropHolder`), shared by the
/// death (`<drop>`) and spoil (`<spoil>`) lists.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct DropHolder {
    pub item_id: i32,
    pub min: i64,
    pub max: i64,
    /// Percent (0–100, fractional).
    pub chance: f64,
}

/// `<group chance>` around drop lines (Java `DropGroupHolder`).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DropGroup {
    pub chance: f64,
    pub items: Vec<DropHolder>,
}

/// `NpcData.parseDocument`: "Drops are sorted by chance (high to low)". One
/// stable sort over the template's death, spoil and fortune lines together,
/// then split by type, which is the same as sorting each list. The order is
/// what `calculateUngroupedDrops`' occurrence cap walks. Each group's own
/// items go the other way, low to high (`DropGroupHolder.sortByChance`),
/// which is the order a group's roll walks them in.
fn sort_drops(t: &mut NpcTemplate) {
    for list in [
        &mut t.drop_list_death,
        &mut t.drop_list_spoil,
        &mut t.drop_list_fortune,
    ] {
        list.sort_by(|a, b| b.chance.total_cmp(&a.chance));
    }
    for g in &mut t.drop_groups {
        g.items.sort_by(|a, b| a.chance.total_cmp(&b.chance));
    }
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
    pub base_p_atk_spd: i32,
    pub base_m_atk_spd: i32,
    pub base_atk_range: i32,
    /// `<attack type=...>`, Java's `baseAtkType` (`FIST` when absent).
    pub base_attack_type: String,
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
    /// `<acquire attributeExp>`: the spirit exp a kill shares out.
    pub attribute_exp: i64,
    /// `<npc element>`: the `ElementalSpiritType` id; absent is `NONE` (0),
    /// as `StatSet.set` drops the null and `getEnum` falls back to it.
    pub element: i32,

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
    /// `<dropLists><fortune>` — `_dropListFortune` (`DropType.FORTUNE`): what
    /// the mob may drop while it carries `CommonSkill.FORTUNE_SEAKER_MARK`
    /// (`Attackable.doItemDrop`). Not rolled yet; the mark's skill comes first.
    pub drop_list_fortune: Vec<DropHolder>,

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
    /// `<status undying>` (Java `NpcTemplate.isUndying`, default false) — the
    /// NPC cannot be killed. 681 NPCs carry it on this dist. Read by the
    /// champion-monster lottery, which must never pick one.
    pub undying: bool,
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
    /// think for a non-mage. Neither attribute appears anywhere in this dist, so
    /// every NPC uses the defaults — parsed anyway to stay data-driven.
    pub min_skill_chance: i32,
    pub max_skill_chance: i32,
    /// `<shots soul spirit shotChance spiritChance>` (Java `soulShot`,
    /// `spiritShot`, `soulShotChance`, `spiritShotChance`, all default 0).
    /// The counts are how many shots a spawn carries (`Npc.onSpawn`), and a
    /// summon's per-hit cost when it is not a pet; the chances gate each
    /// monster charge (`Npc.rechargeShots`).
    pub soul_shot: i32,
    pub spirit_shot: i32,
    pub soul_shot_chance: i32,
    pub spirit_shot_chance: i32,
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
    pub ai_params: HashMap<String, String>,
    /// `<parameters><skill name id level/>` — the parameter `SkillHolder`s
    /// (`union_skill` on the EffectPoint totems, boss AI skills, …). These are
    /// NOT template skills (`getSkills()`); see `skill_list`'s note.
    pub ai_skill_params: HashMap<String, (i32, i32)>,
    /// `<attribute><defence fire water wind earth holy dark/>` — the template
    /// base for the six `Stat.*_RES` values (`AttributeFinalizer`'s
    /// `getBaseValue`), indexed by [`Element::index`](crate::model::stats::Element::index).
    pub base_element_res: [i32; 6],
    /// `<attribute><attack type value/>` — the template's attack element
    /// (`Stat.*_POWER` base). `None` when the tag is absent or `NONE`.
    pub base_attack_element: Option<(crate::model::stats::Element, i32)>,
    /// `<sex>` — Java `NpcTemplate.getSex()` is `FEMALE` (`FakePlayerInfo`'s
    /// sex byte).
    pub is_female: bool,
    /// `<fakePlayer …/>` — Java `isFakePlayer()` / `getFakePlayerInfo()`. With
    /// `EnableFakePlayers` off such a template never loads at all.
    pub fake_player: Option<Box<crate::data::fake_player_data::FakePlayerHolder>>,
}

impl NpcTemplate {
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

    /// Java `NpcTemplate.isClan(Set<Integer> clans)` — do these two factions
    /// overlap? `ALL` on *either* side matches everything, which is how the
    /// 238 `ALL` NPCs pull their whole neighbourhood into a fight.
    pub fn shares_clan_with(&self, other: &NpcTemplate) -> bool {
        if self.clans.is_empty() || other.clans.is_empty() {
            return false;
        }
        if self.clans.iter().any(|c| c == "ALL") || other.clans.iter().any(|c| c == "ALL") {
            return true;
        }
        self.clans.iter().any(|c| other.clans.contains(c))
    }

    /// Java `NpcTemplate.isClan(String clanName)` — is the NPC of this clan?
    /// `ALL` matches any name.
    pub fn is_clan(&self, name: &str) -> bool {
        self.clans.iter().any(|c| c == "ALL" || c == name)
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
                    | "FriendlyMob"
                    | "FriendlyNpc"
                    | "Guardian"
                    | "Shadow"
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
    by_id: HashMap<i32, NpcTemplate>,
    /// Lazily-built inverted index `item_id → [CbDrop]` for the community-board
    /// drop search (Java builds it eagerly in `DropSearchBoard`'s constructor;
    /// this port defers the ~35k-template scan until the first search click).
    ///
    /// Skipped by the snapshot cache for the reason [`Clone`] starts it cold:
    /// it is derived from `by_id`, so a decoded copy must rebuild it rather
    /// than trust bytes that were written before an `insert_for_test`.
    #[serde(skip)]
    drop_index: OnceLock<HashMap<i32, Vec<CbDrop>>>,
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
        }
    }
}

impl NpcData {
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(file_path: &str) -> Self {
        Self::load_from_with(file_path, true, true)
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
    ///
    /// `fake_players` is `EnableFakePlayers`: off, a template carrying
    /// `<fakePlayer>` is skipped (`NpcData.parseDocument`'s `continue`).
    /// `Custom/NpcStatMultipliers.ini` as `NpcTemplate`'s constructor reads
    /// it: a Monster, RaidBoss/GrandBoss, Guard or Defender template's base
    /// HP, MP, attacks and defences scaled, and its aggro and clan help
    /// ranges scaled and cut back to an int (`int *= double`).
    pub fn apply_stat_multipliers(&mut self, cfg: &crate::config::NpcStatMultipliersConfig) {
        if !cfg.enabled {
            return;
        }
        for t in self.by_id.values_mut() {
            let Some(m) = cfg.for_type(&t.type_name) else {
                continue;
            };
            t.base_hp_max *= m.hp;
            t.base_mp_max *= m.mp;
            t.base_p_atk *= m.p_atk;
            t.base_m_atk *= m.m_atk;
            t.base_p_def *= m.p_def;
            t.base_m_def *= m.m_def;
            t.aggro_range = (f64::from(t.aggro_range) * m.aggro_range) as i32;
            t.clan_help_range = (f64::from(t.clan_help_range) * m.clan_help_range) as i32;
        }
    }

    /// `Rates.ini`'s injected drops, as `NpcData.parseDocument` adds them to
    /// each template's drop list before sorting it:
    /// - `BossDropEnable`: the `BossDropList` lines on every `RaidBoss` type
    ///   whose level lies in `[BossDropMinLevel, BossDropMaxLevel]`;
    /// - `LCoinDropEnable`: one LCoin line (`LCoinMinDropQuantity`–
    ///   `LCoinMaxDropQuantity` at `LCoinDropChance`) on every type that
    ///   contains `Monster` and not `boss`, at `LCoinMinimumMonsterLevel` or
    ///   above.
    ///
    /// Kept from Java: the type tests are `String.contains`, case-sensitive,
    /// so `RaidBoss`/`GrandBoss` never count as `boss`.
    pub fn apply_config_drops(&mut self, cfg: &crate::config::RatesConfig) {
        for t in self.by_id.values_mut() {
            let mut added = false;
            if cfg.boss_drop_enable
                && t.type_name.contains("RaidBoss")
                && t.level >= cfg.boss_drop_min_level
                && t.level <= cfg.boss_drop_max_level
            {
                for &(item_id, min, max, chance) in &cfg.boss_drop_list {
                    t.drop_list_death.push(DropHolder {
                        item_id,
                        min,
                        max,
                        chance,
                    });
                }
                added = true;
            }
            if cfg.lcoin_drop_enable
                && t.type_name.contains("Monster")
                && !t.type_name.contains("boss")
                && t.level >= cfg.lcoin_min_mob_level
            {
                t.drop_list_death.push(DropHolder {
                    item_id: crate::data::item_data::LCOIN_ID,
                    min: i64::from(cfg.lcoin_min_quantity),
                    max: i64::from(cfg.lcoin_max_quantity),
                    chance: cfg.lcoin_drop_chance,
                });
                added = true;
            }
            if added {
                sort_drops(t);
            }
        }
    }

    pub fn load_from_with(file_path: &str, custom: bool, fake_players: bool) -> Self {
        let mut by_id = HashMap::new();
        let dir = format!("{file_path}{NPCS_DIR}");
        {
            for path in xml::xml_files_in(&dir) {
                parse_file(&path, &mut by_id, fake_players);
            }
            if custom {
                for path in xml::xml_files_in(format!("{dir}/custom")) {
                    parse_file(&path, &mut by_id, fake_players);
                }
            }
        }
        for t in by_id.values_mut() {
            sort_drops(t);
        }
        info!("NpcData: Loaded {} NPCs.", by_id.len());
        Self {
            by_id,
            drop_index: OnceLock::new(),
        }
    }

    pub fn get(&self, npc_id: i32) -> Option<&NpcTemplate> {
        self.by_id.get(&npc_id)
    }

    /// Java `FakePlayerData.getProperName`: the fake player template whose
    /// name matches `name` case-insensitively. Java keys a map by the lower
    /// case name, so of two such templates the one parsed last wins; here the
    /// lowest id does — the dist has one fake player.
    pub fn fake_player_by_name(&self, name: &str) -> Option<&NpcTemplate> {
        let lower = name.to_lowercase();
        self.by_id
            .values()
            .filter(|t| t.fake_player.is_some() && t.name.to_lowercase() == lower)
            .min_by_key(|t| t.id)
    }

    /// `FakePlayerData.getProperName`.
    pub fn fake_player_proper_name(&self, name: &str) -> Option<&str> {
        self.fake_player_by_name(name).map(|t| t.name.as_str())
    }

    /// `FakePlayerData.isTalkable`.
    pub fn is_talkable_fake_player(&self, name: &str) -> bool {
        self.fake_player_by_name(name)
            .and_then(|t| t.fake_player.as_ref())
            .is_some_and(|f| f.talkable)
    }

    /// `DropRandomCraftMaterials` off: Java's parse skips the random craft
    /// materials (92908–92919) in every drop list and group, an emptied
    /// group kept.
    pub fn remove_random_craft_materials(&mut self) {
        let keep = |d: &DropHolder| !(92908..=92919).contains(&d.item_id);
        for t in self.by_id.values_mut() {
            t.drop_list_death.retain(keep);
            t.drop_list_spoil.retain(keep);
            t.drop_list_fortune.retain(keep);
            for group in &mut t.drop_groups {
                group.items.retain(keep);
            }
        }
    }

    /// Java `NpcData.getTemplateByName` — first template whose name matches
    /// `name` case-insensitively (linear scan, as in Java). Used by the admin
    /// spawn commands, whose "Id/Name" input accepts a name in place of an id.
    pub fn get_by_name(&self, name: &str) -> Option<&NpcTemplate> {
        self.by_id
            .values()
            .find(|t| t.name.eq_ignore_ascii_case(name))
    }

    /// Java `NpcData.getAllOfLevel(level)` — every template of exactly
    /// `level`, in the `ConcurrentHashMap<Integer, NpcTemplate>` walk order
    /// (by bucket over the whole table, ascending id standing in for file
    /// order within one).
    pub fn all_of_level(&self, level: i32) -> Vec<&NpcTemplate> {
        let ids = crate::data::pet_data::java_hash_order(self.by_id.keys().copied().collect());
        ids.into_iter()
            .filter_map(|id| self.by_id.get(&id))
            .filter(|t| t.level == level)
            .collect()
    }

    /// Java `NpcData.getAllMonstersOfLevel(level)` — templates of exactly
    /// `level` whose type is `Monster` (Java `isType`, case-insensitive). Sorted
    /// by id so the admin spawn-by-level menu's `Next` pagination is stable
    /// across calls (Java relies on unspecified HashMap order).
    pub fn monsters_of_level(&self, level: i32) -> Vec<&NpcTemplate> {
        let mut v: Vec<&NpcTemplate> = self
            .by_id
            .values()
            .filter(|t| t.level == level && t.type_name.eq_ignore_ascii_case("Monster"))
            .collect();
        v.sort_by_key(|t| t.id);
        v
    }

    /// Java `NpcData.getAllNpcStartingWith(text)` — `Folk`-type templates whose
    /// name has `text` as a (case-sensitive) prefix. Sorted by id for stable
    /// pagination, as with [`monsters_of_level`].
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
            by_id: HashMap::new(),
            drop_index: OnceLock::new(),
        }
    }

    /// Synthetic catalog for unit tests (same hook as `ItemData::from_templates`).
    #[doc(hidden)]
    pub fn from_templates(templates: Vec<NpcTemplate>) -> Self {
        Self {
            by_id: templates.into_iter().map(|t| (t.id, t)).collect(),
            drop_index: OnceLock::new(),
        }
    }

    /// Every loaded template (Java `NpcData.getTemplates`), unordered.
    pub fn all(&self) -> impl Iterator<Item = &NpcTemplate> {
        self.by_id.values()
    }

    /// The community-board drop index (Java `DropSearchBoard.buildDropIndex`):
    /// `item_id → [CbDrop]`, built on first use and cached. Adena (item 57) is
    /// excluded (Java `BLOCK_ID`); each item's list is sorted by NPC level.
    pub fn drop_index(&self) -> &HashMap<i32, Vec<CbDrop>> {
        self.drop_index.get_or_init(|| {
            const ADENA_ID: i32 = crate::data::item_data::ADENA_ID;
            let mut index: HashMap<i32, Vec<CbDrop>> = HashMap::new();
            let add = |index: &mut HashMap<i32, Vec<CbDrop>>,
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
            // Same insertion order as Java: grouped death drops (group chance
            // folded in), then ungrouped death drops, then spoil.
            for t in self.by_id.values() {
                for group in &t.drop_groups {
                    let group_chance = group.chance / 100.0;
                    for d in &group.items {
                        add(&mut index, t, d, d.chance * group_chance, false);
                    }
                }
                for d in &t.drop_list_death {
                    add(&mut index, t, d, d.chance, false);
                }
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
        base_p_atk_spd: 300,
        base_m_atk_spd: 333,
        base_atk_range: 40,
        base_attack_type: "FIST".to_string(),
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
        attribute_exp: 0,
        element: 0,
        corpse_time: None,
        ex_crt_effect: true,
        drop_list_death: Vec::new(),
        drop_groups: Vec::new(),
        drop_list_spoil: Vec::new(),
        drop_list_fortune: Vec::new(),
        rhand: 0,
        lhand: 0,
        weapon_enchant: 0,
        attackable: true,
        targetable: true,
        talkable: true,
        show_name: true,
        can_move: true,
        can_be_sown: false,
        undying: false,
        random_walk: false,
        random_animation: true,
        is_aggressive: false,
        ai_type: AiType::Fighter,
        min_skill_chance: 7,
        soul_shot: 0,
        spirit_shot: 0,
        soul_shot_chance: 0,
        spirit_shot_chance: 0,
        max_skill_chance: 15,
        clans: Vec::new(),
        ignore_clan_npc_ids: Vec::new(),
        minions: Vec::new(),
        aggro_range: 0,
        clan_help_range: 0,
        skill_list: Vec::new(),
        ai_params: HashMap::new(),
        ai_skill_params: HashMap::new(),
        base_element_res: [0; 6],
        base_attack_element: None,
        is_female: false,
        fake_player: None,
    }
}

fn parse_file(path: &std::path::Path, out: &mut HashMap<i32, NpcTemplate>, fake_players: bool) {
    let Ok(content) = std::fs::read_to_string(path) else {
        return;
    };

    let mut cur: Option<NpcTemplate> = None;
    // `<attack>`/`<defence>` exist both under `<stats>` (what we want) and
    // under `<stats><attribute>` (elemental values, skipped) — track the
    // `<attribute>` scope to tell them apart.
    let mut in_attribute = false;
    // `<dropLists>` scope: which list `<item>` lines belong to.
    #[derive(PartialEq)]
    enum DropScope {
        None,
        Death,
        Spoil,
        Fortune,
    }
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
                    t.is_female = text.trim() == "FEMALE";
                }
                continue;
            }
            Event::End(e) => {
                match e.name().as_ref().to_ascii_lowercase().as_str() {
                    "parameters" => in_parameters = false,
                    "minions" => in_minions = false,
                    "skilllist" => in_skill_list = false,
                    // A minion's `</npc>` inside `<parameters>` must not flush
                    // the parent template.
                    "npc" if !in_parameters => {
                        if let Some(t) = cur.take() {
                            finish_template(t, out, fake_players);
                        }
                    }
                    "attribute" => in_attribute = false,
                    "corpsetime" => in_corpse_time = false,
                    "excrteffect" => in_ex_crt_effect = false,
                    "race" => in_race = false,
                    "sex" => in_sex = false,
                    "clan" => in_clan = false,
                    "ignorenpcid" => in_ignore_npc_id = false,
                    "drop" | "spoil" | "fortune" => drop_scope = DropScope::None,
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
            "skill" if in_skill_list => {
                if let (Some(t), Some(id)) = (cur.as_mut(), attr_i32(&e, "id")) {
                    let level = attr_i32(&e, "level").unwrap_or(1);
                    t.skill_list.push((id, level));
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
                let Some(id) = attr_i32(&e, "id") else {
                    continue;
                };
                let mut t = default_template(id);
                if let Some(v) = attr_i32(&e, "displayId") {
                    t.display_id = v;
                }
                if let Some(v) = attr_i32(&e, "level") {
                    t.level = v;
                }
                if let Some(v) = attr_str(&e, "type") {
                    t.type_name = v;
                }
                t.name = attr_str(&e, "name").unwrap_or_default();
                t.title = attr_str(&e, "title").unwrap_or_default();
                // NpcTemplate.set: randomWalk defaults to `!type.equals("Guard")`.
                t.random_walk = t.type_name != "Guard";
                t.server_side_name = attr_bool(&e, "usingServerSideName").unwrap_or(false);
                t.server_side_title = attr_bool(&e, "usingServerSideTitle").unwrap_or(false);
                t.element = attr_str(&e, "element")
                    .and_then(|v| crate::data::elemental_spirit_data::element_from_xml(&v))
                    .unwrap_or(0);
                cur = Some(t);
            }
            "attribute" => in_attribute = true,
            "stats" => {
                if let Some(t) = cur.as_mut() {
                    set_i32(&e, "str", &mut t.base_str);
                    set_i32(&e, "int", &mut t.base_int);
                    set_i32(&e, "dex", &mut t.base_dex);
                    set_i32(&e, "wit", &mut t.base_wit);
                    set_i32(&e, "con", &mut t.base_con);
                    set_i32(&e, "men", &mut t.base_men);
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
                    for (i, key) in ["fire" as &str, "water", "wind", "earth", "holy", "dark"]
                        .iter()
                        .enumerate()
                    {
                        if let Some(v) = attr_f64(&e, key) {
                            t.base_element_res[i] = v as i32;
                        }
                    }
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
                    set_f64(&e, "physical", &mut t.base_p_atk);
                    set_f64(&e, "magical", &mut t.base_m_atk);
                    if let Some(v) = attr_f64(&e, "attackSpeed") {
                        t.base_p_atk_spd = v as i32;
                    }
                    set_i32(&e, "range", &mut t.base_atk_range);
                    if let Some(v) = attr_str(&e, "type") {
                        t.base_attack_type = v.to_string();
                    }
                    set_i32(&e, "random", &mut t.base_rnd_dam);
                    set_f64(&e, "critical", &mut t.base_crit_rate);
                }
            }
            "defence" if !in_attribute => {
                if let Some(t) = cur.as_mut() {
                    set_f64(&e, "physical", &mut t.base_p_def);
                    set_f64(&e, "magical", &mut t.base_m_def);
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
            "acquire" => {
                if let Some(t) = cur.as_mut() {
                    set_f64(&e, "exp", &mut t.exp);
                    set_f64(&e, "sp", &mut t.sp);
                    set_f64(&e, "raidPoints", &mut t.raid_points);
                    if let Some(v) = crate::data::xml::attr_i64(&e, "attributeExp") {
                        t.attribute_exp = v;
                    }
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
                    t.attackable = attr_bool(&e, "attackable").unwrap_or(true);
                    t.targetable = attr_bool(&e, "targetable").unwrap_or(true);
                    t.show_name = attr_bool(&e, "showName").unwrap_or(true);
                    // `Shadow` overrides `isTargetable()`/`isShowName()` to
                    // false.
                    if t.type_name == "Shadow" {
                        t.targetable = false;
                        t.show_name = false;
                    }
                    t.talkable = attr_bool(&e, "talkable").unwrap_or(true);
                    t.can_move = attr_bool(&e, "canMove").unwrap_or(true);
                    t.can_be_sown = attr_bool(&e, "canBeSown").unwrap_or(false);
                    t.undying = attr_bool(&e, "undying").unwrap_or(false);
                    if let Some(v) = attr_bool(&e, "randomWalk") {
                        t.random_walk = v;
                    }
                    if let Some(v) = attr_bool(&e, "randomAnimation") {
                        t.random_animation = v;
                    }
                }
            }
            "ai" => {
                if let Some(t) = cur.as_mut() {
                    if let Some(v) = attr_bool(&e, "isAggressive") {
                        t.is_aggressive = v;
                    }
                    set_i32(&e, "aggroRange", &mut t.aggro_range);
                    set_i32(&e, "clanHelpRange", &mut t.clan_help_range);
                    if let Some(v) = attr_str(&e, "type") {
                        t.ai_type = AiType::parse(&v);
                    }
                    set_i32(&e, "minSkillChance", &mut t.min_skill_chance);
                    set_i32(&e, "maxSkillChance", &mut t.max_skill_chance);
                }
            }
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
            "fakeplayer" => {
                if let Some(t) = cur.as_mut() {
                    t.fake_player = Some(Box::new(
                        crate::data::fake_player_data::FakePlayerHolder::parse(&e),
                    ));
                }
            }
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
            "fortune" => drop_scope = DropScope::Fortune,
            "group" => {
                cur_group = Some(DropGroup {
                    chance: attr_f64(&e, "chance").unwrap_or(0.0),
                    items: Vec::new(),
                });
            }
            "item" if drop_scope != DropScope::None || cur_group.is_some() => {
                let holder = DropHolder {
                    item_id: attr_i32(&e, "id").unwrap_or(0),
                    min: attr_i32(&e, "min").unwrap_or(1) as i64,
                    max: attr_i32(&e, "max").unwrap_or(1) as i64,
                    chance: attr_f64(&e, "chance").unwrap_or(0.0),
                };
                if let Some(g) = cur_group.as_mut() {
                    g.items.push(holder);
                } else if drop_scope == DropScope::Death {
                    if let Some(t) = cur.as_mut() {
                        t.drop_list_death.push(holder);
                    }
                } else if let Some(t) = cur.as_mut() {
                    match drop_scope {
                        DropScope::Spoil => t.drop_list_spoil.push(holder),
                        DropScope::Fortune => t.drop_list_fortune.push(holder),
                        DropScope::None | DropScope::Death => {}
                    }
                }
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
            finish_template(t, out, fake_players);
        }
    }
}

fn finish_template(mut t: NpcTemplate, out: &mut HashMap<i32, NpcTemplate>, fake_players: bool) {
    if !fake_players && t.fake_player.is_some() {
        return;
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
/// 1594, "Singer & Dancer Agathion"), and without the unescape they reach both
/// `NpcInfo` — for a template flagged `usingServerSideName` — and
/// `l2r-tools sync-npc` still spelled `&amp;`.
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
    use crate::data::dist;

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
        // 9861 retail templates plus the 25 in `stats/npcs/custom`
        // (`CustomNpcData = True`), counted from the Essence XML.
        assert_eq!(data.len(), 9886);

        // Agathion Uthanka (1533), the lowest id in the Essence datapack,
        // hand-checked against 01500-01599.xml.
        let t = data.get(1533).expect("npc 1533");
        assert_eq!(t.name, "Agathion Uthanka");
        assert_eq!(t.level, 55);
        assert_eq!(t.type_name, "Folk");
        assert_eq!(t.base_hp_max, 1673.0);
        assert_eq!(t.base_p_atk_spd, 253);
        assert_eq!(t.base_run_spd, 180.0);
        assert_eq!(t.collision_radius, 5.0);
        assert_eq!(t.collision_height, 3.75);
        assert_eq!(t.aggro_range, 0);
        assert!(!t.is_monster());

        // Elemental <attribute><defence fire=…/> must not clobber base_p_def.
        assert_eq!(t.base_p_def, 223.6362);
        assert_eq!(t.base_m_def, 163.64727);

        // Npc 1594 carried this dist's only escaped attributes on Interlude
        // (`Singer &amp; Dancer`); Essence spells the name out.
        let agathion = data.get(1594).expect("npc 1594");
        assert_eq!(agathion.name, "Agathion Singer and Dancer");

        // A real monster: Gremlin (20001).
        let g = data.get(20001).expect("npc 20001");
        assert!(g.is_monster());
        assert!(g.is_attackable_class());
        // <attack random="10" critical="4"> feed the G9 combat formulas.
        assert_eq!(g.base_rnd_dam, 10);
        assert_eq!(g.base_crit_rate, 4.0);

        // Starting-village Gremlin (18342): has aggroRange 450 but no
        // isAggressive flag — must stay passive (the aggroRange-implies-
        // aggressive bug made newbie mobs hostile).
        let sg = data.get(18342).expect("npc 18342");
        assert_eq!(sg.aggro_range, 450);
        assert!(!sg.is_aggressive);
        // White Werewolf (20012) carries isAggressive="true".
        assert!(data.get(20012).expect("npc 20012").is_aggressive);

        // Goblin (20003): aggro range and grouped drops, hand-checked from the
        // XML — a 70% group holding adena, then a 0.0464% group of 12 items.
        // Essence has no ungrouped death lines and no spoil list here.
        let goblin = data.get(20003).expect("npc 20003");
        assert_eq!(goblin.aggro_range, 450);
        assert!(!goblin.is_aggressive);
        assert!(goblin.drop_list_death.is_empty());
        assert!(goblin.drop_list_spoil.is_empty());
        let groups: Vec<(f64, usize)> = goblin
            .drop_groups
            .iter()
            .map(|g| (g.chance, g.items.len()))
            .collect();
        assert_eq!(groups, vec![(70.0, 1), (0.0464, 12)]);
        let adena = goblin.drop_groups[0].items[0];
        assert_eq!(adena.item_id, 57);
        assert_eq!((adena.min, adena.max), (1, 1));
        assert_eq!(adena.chance, 100.0);

        // <spoil> lines land in `drop_list_spoil`: Mastie (34192) is one of
        // the two Essence templates with one, three items.
        let mastie = data.get(34192).expect("npc 34192");
        assert_eq!(mastie.drop_list_spoil.len(), 3);
        let resources = mastie
            .drop_list_spoil
            .iter()
            .find(|d| d.item_id == 92999)
            .expect("spoil Old High-grade Resources");
        assert_eq!(resources.chance, 84.57082);

        // <corpseTime> element text (18016 Treasure Chest); absent = None.
        assert_eq!(data.get(18016).unwrap().corpse_time, Some(3));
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
        // Folk 1533 (Agathion Uthanka) is not a monster of any level.
        assert!(!data.monsters_of_level(55).iter().any(|t| t.id == 1533));

        // getAllNpcStartingWith (A–Z letter buttons): Folk type + name prefix.
        let a_folk = data.folk_starting_with("A");
        assert!(
            a_folk.iter().any(|t| t.id == 1533),
            "Agathion Uthanka should list under 'A'"
        );
        assert!(
            a_folk
                .iter()
                .all(|t| t.type_name.eq_ignore_ascii_case("Folk") && t.name.starts_with('A'))
        );
    }

    /// Essence puts every death drop in a `<group chance>`. Kernon (25054)
    /// has nine groups, the first `<group chance="15">` holding 15 items.
    #[test]
    fn grouped_drops_parse() {
        let data = dist::npcs();
        let t = data.get(25054).expect("npc 25054");
        let groups: Vec<(f64, usize)> = t
            .drop_groups
            .iter()
            .map(|g| (g.chance, g.items.len()))
            .collect();
        assert_eq!(
            groups,
            vec![
                (15.0, 15),
                (100.0, 13),
                (2.0, 1),
                (0.5, 1),
                (0.25, 1),
                (0.125, 1),
                (1.25, 6),
                (100.0, 4),
                (8.0, 3)
            ]
        );
        assert_eq!(t.drop_list_fortune.len(), 3);
    }

    /// `<fortune>` items land in their own list, not in the death drops.
    #[test]
    fn fortune_drops_are_their_own_list() {
        let data = dist::npcs();
        let t = data.get(22800).expect("npc 22800");
        assert_eq!(t.drop_list_fortune.len(), 3);
        assert!(t.drop_list_fortune.iter().all(|d| d.item_id == 101963));
        assert!(!t.drop_list_death.iter().any(|d| d.item_id == 101963));
    }

    /// `<npc element>` and `<acquire attributeExp>`: 22600 is a wind npc
    /// with 1330 spirit exp; an npc without the attribute has no element.
    #[test]
    fn spirit_element_and_exp_parse() {
        let data = dist::npcs();
        let t = data.get(22600).expect("npc 22600");
        assert_eq!((t.element, t.attribute_exp), (3, 1330));
        assert_eq!(data.get(20003).map(|t| t.element), Some(0));
    }

    /// Loaded drop lists run high to low; each group's items low to high.
    #[test]
    fn drops_are_sorted_by_chance() {
        let data = dist::npcs();
        for t in data.all() {
            for list in [&t.drop_list_death, &t.drop_list_spoil, &t.drop_list_fortune] {
                assert!(
                    list.windows(2).all(|w| w[0].chance >= w[1].chance),
                    "npc {}",
                    t.id
                );
            }
            for g in &t.drop_groups {
                assert!(
                    g.items.windows(2).all(|w| w[0].chance <= w[1].chance),
                    "npc {}",
                    t.id
                );
            }
        }
    }

    /// `BossDropEnable` feeds raid bosses in the band; `LCoinDropEnable` feeds
    /// `Monster` types from its level up, never a `boss`. Both off by default.
    #[test]
    fn config_drops_join_the_lists_and_resort() {
        let template = |id: i32, type_name: &str, level: i32| {
            let mut t = dist::npcs().get(20003).unwrap().clone();
            t.id = id;
            t.type_name = type_name.into();
            t.level = level;
            t.drop_list_death = vec![DropHolder {
                item_id: 57,
                min: 1,
                max: 1,
                chance: 50.0,
            }];
            t
        };
        let fresh = || {
            NpcData::from_templates(vec![
                template(1, "Monster", 40),
                template(2, "Monster", 39),
                template(3, "RaidBoss", 50),
                template(4, "RaidBoss", 30),
                template(5, "Monsterboss", 60),
            ])
        };
        let lines = |d: &NpcData, id: i32| -> Vec<(i32, f64)> {
            d.get(id)
                .unwrap()
                .drop_list_death
                .iter()
                .map(|h| (h.item_id, h.chance))
                .collect()
        };
        let mut cfg = crate::config::RatesConfig::default();
        let mut data = fresh();
        data.apply_config_drops(&cfg);
        assert_eq!(lines(&data, 1), vec![(57, 50.0)]);
        assert_eq!(lines(&data, 3), vec![(57, 50.0)]);

        cfg.lcoin_drop_enable = true;
        cfg.boss_drop_enable = true;
        let mut data = fresh();
        data.apply_config_drops(&cfg);
        let lcoin = crate::data::item_data::LCOIN_ID;
        assert_eq!(lines(&data, 1), vec![(57, 50.0), (lcoin, 15.0)]);
        assert_eq!(lines(&data, 2), vec![(57, 50.0)]);
        assert_eq!(lines(&data, 5), vec![(57, 50.0)]);
        // The 100% boss line sorts ahead of the 50% adena.
        assert_eq!(lines(&data, 3), vec![(71856, 100.0), (57, 50.0)]);
        assert_eq!(lines(&data, 4), vec![(57, 50.0)]);
        let h = data.get(1).unwrap().drop_list_death[1];
        assert_eq!((h.min, h.max), (1, 5));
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
        // Goblin (20003) drops Short Bow (13) at 43.258% inside its 0.0464%
        // group: the index folds the group chance in.
        let bow = index.get(&13).expect("Short Bow indexed");
        let goblin = bow
            .iter()
            .find(|d| d.npc_id == 20003 && !d.is_spoil)
            .expect("goblin drops Short Bow");
        assert_eq!(goblin.chance, 43.258 * (0.0464 / 100.0));
        assert_eq!(goblin.npc_level, 5);
        // Mastie (34192) spoils Old High-grade Resources (92999).
        assert!(
            index
                .get(&92999)
                .expect("resources indexed")
                .iter()
                .any(|d| d.npc_id == 34192 && d.is_spoil && d.chance == 84.57082)
        );
        // Each item's list is sorted by NPC level (ascending).
        assert!(
            bow.windows(2).all(|w| w[0].npc_level <= w[1].npc_level),
            "sorted by level"
        );
        // Cached: a second call returns the same populated map.
        assert!(
            std::ptr::eq(index, data.drop_index()),
            "drop index is built once and cached"
        );
    }

    #[test]
    fn status_flags_parse() {
        let data = dist::npcs();
        // Npc 17006: <status attackable="false" canMove="false"/>.
        let t = data.get(17006).expect("npc 17006");
        assert!(!t.attackable);
        assert!(!t.can_move);
        assert!(data.get(1533).unwrap().can_move);
    }

    /// An NPC whose `<parameters>` nests `<minions><npc .../></minions>` must
    /// still parse fully: the minion references are not templates, so they must
    /// not overwrite the parent's `cur` (which used to swallow the parent's
    /// whole body — stats *and* the `<dropLists>` that follow `<parameters>`).
    /// Raid boss Kernon (25054) declares minions 25055/25056 then nine drop
    /// groups.
    #[test]
    fn npc_with_nested_minions_keeps_its_body_and_drops() {
        let data = dist::npcs();

        let boss = data
            .get(25054)
            .expect("npc 25054 must load despite nested minions");
        assert_eq!(boss.type_name, "RaidBoss");
        assert_eq!(boss.level, 90);
        assert_eq!(boss.drop_groups.len(), 9, "all nine drop groups parsed");

        // The minion ref must not have created/corrupted 25055: its own later
        // `<npc>` block is the real definition (a level-90 Monster).
        let minion = data.get(25055).expect("npc 25055 real block");
        assert_eq!(minion.type_name, "Monster");
        assert_eq!(minion.level, 90);
    }
}

#[cfg(test)]
mod clan_tests {
    use crate::data::dist;

    /// The `<minions>` parse, against the real datapack.
    #[test]
    fn parses_minions_from_dist() {
        let data = dist::npcs();
        let leaders = data.all().filter(|t| !t.minions.is_empty()).count();
        let entries: usize = data.all().map(|t| t.minions.len()).sum();
        println!("MINION LEADERS={leaders} ENTRIES={entries}");
        // 218 NPCs carry `<parameters><minions>` blocks, some declaring
        // several groups each. The entry count is the check that matters:
        // every one of the 410 `<npc>` rows is captured.
        assert_eq!(leaders, 218, "expected the dist's 218 minion-leading NPCs");
        assert_eq!(entries, 410, "expected the dist's 410 minion entries");

        // Kernon 25054 declares 25055 x1 and 25056 x4.
        let boss = data.get(25054).expect("25054 loads");
        assert_eq!(boss.minions.len(), 2, "25054 must carry its escort");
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
            with_clans > 1500,
            "expected ~1650 faction NPCs, got {with_clans}"
        );
        assert!(guards > 100, "expected ~150 Guard templates, got {guards}");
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
    use crate::data::dist;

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
        // A monster's `<race>UNDEAD</race>` (Evil Undead Praetorian 22825)
        // parses too (24), and it's still never equal to any playable race's
        // ordinal (0-5, 30, 31).
        assert_eq!(
            data.get(22825).and_then(|t| t.race),
            Some(crate::enums::Race::Undead.ordinal()),
            "undead parses to its own Race ordinal"
        );
    }
}
