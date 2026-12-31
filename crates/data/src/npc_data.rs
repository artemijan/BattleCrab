use crate::fake_player_data::FakePlayerData;
use crate::xml;
use commons::number::ToNumber;
use commons::util::parsed_or;
use rustc_hash::FxHashMap;
use std::str::FromStr;
use std::sync::OnceLock;

use quick_xml::events::Event;
use tracing::{info, warn};

pub const NPCS_DIR: &str = "data/stats/npcs";

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct DropHolder {
    pub item_id: i32,
    pub min: i64,
    pub max: i64,
    pub chance: f64,
    /// A `<lucky>` line: rides the death list but rolls its own chance, then
    /// needs a luck roll, with no rates.
    #[serde(default)]
    pub lucky: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DropGroup {
    pub chance: f64,
    pub items: Vec<DropHolder>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct MinionHolder {
    pub npc_id: i32,
    pub count: i32,
    pub group: String,
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    serde::Serialize,
    serde::Deserialize,
    strum::EnumString,
    strum::IntoStaticStr,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE", const_into_str)]
pub enum AiType {
    #[default]
    Fighter,
    Archer,
    Balanced,
    Mage,
    Healer,
    Corpse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MpReward {
    pub value: i32,
    /// True: `value` is a percent of the receiver's max MP; false: a flat
    /// amount.
    pub percent: bool,
    pub ticks: i32,
    pub party: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one field per boolean of the NPC XML"
)]
pub struct NpcTemplate {
    pub id: i32,
    /// `NpcInfo` sends it plus 1000000.
    pub display_id: i32,
    pub level: i32,
    pub type_name: String,
    pub name: String,
    pub title: String,
    pub server_side_name: bool,
    pub server_side_title: bool,
    /// `None` never matches any race.
    pub race: Option<i32>,
    #[serde(default)]
    pub is_female: bool,

    pub base_str: i32,
    pub base_int: i32,
    pub base_dex: i32,
    pub base_wit: i32,
    pub base_con: i32,
    pub base_men: i32,

    pub base_hp_max: f64,
    pub base_mp_max: f64,
    pub base_hp_reg: f64,
    pub base_mp_reg: f64,
    pub base_p_atk: f64,
    pub base_m_atk: f64,
    pub base_p_def: f64,
    pub base_m_def: f64,
    /// Block only while the template's left hand holds a shield.
    pub base_shld_def: f64,
    pub base_shld_rate: f64,
    pub base_p_atk_spd: f64,
    pub base_m_atk_spd: i32,
    pub base_atk_range: i32,
    pub base_attack_angle: i32,
    pub base_walk_spd: f64,
    pub base_run_spd: f64,

    pub collision_radius: f64,
    pub collision_height: f64,
    /// 0.0 = none declared: `Grow` then leaves the normal cylinder.
    pub collision_radius_grown: f64,
    pub collision_height_grown: f64,

    pub base_attack_type: String,
    pub base_rnd_dam: i32,
    /// Before the DEX bonus and the x10.
    pub base_crit_rate: f64,

    pub exp: f64,
    pub raid_points: f64,
    pub sp: f64,

    pub corpse_time: Option<i32>,
    pub ex_crt_effect: bool,

    pub drop_list_death: Vec<DropHolder>,
    pub drop_groups: Vec<DropGroup>,
    pub drop_list_spoil: Vec<DropHolder>,

    pub rhand: i32,
    pub lhand: i32,
    pub weapon_enchant: i32,

    pub attackable: bool,
    pub targetable: bool,
    pub talkable: bool,
    pub show_name: bool,
    pub can_move: bool,
    pub can_be_sown: bool,
    pub undying: bool,
    pub flying: bool,
    /// A death to this NPC always brings Shilen's Breath, with no chance roll.
    pub death_penalty: bool,
    pub random_walk: bool,
    pub random_animation: bool,

    /// `aggroRange` alone is not aggression: most passive mobs have one.
    pub is_aggressive: bool,
    pub aggro_range: i32,
    pub clan_help_range: i32,
    pub ai_type: AiType,
    /// A non-mage casts on a think when `rand(100) < rand(min, max)`.
    pub min_skill_chance: i32,
    pub max_skill_chance: i32,
    pub clans: Vec<String>,
    pub minions: Vec<MinionHolder>,
    pub ignore_clan_npc_ids: Vec<i32>,

    /// The passive ones carry the stat effects a mob's HP, attack and defense
    /// are built from. `<parameters><skill>` rows are not part of this list.
    pub skill_list: Vec<(i32, i32)>,
    pub ai_params: FxHashMap<String, String>,
    pub ai_skill_params: FxHashMap<String, (i32, i32)>,
    pub base_element_res: [i32; 6],
    pub base_attack_element: Option<(crate::model::stats::Element, i32)>,
    pub mp_reward: Option<MpReward>,
    /// For a monster: shots carried per spawn and percent chance per charge;
    /// for a servitor the first two are the per-hit cost.
    pub soul_shot: i32,
    pub spirit_shot: i32,
    pub soul_shot_chance: i32,
    pub spirit_shot_chance: i32,
    #[serde(default)]
    pub fake_player: Option<Box<crate::fake_player_data::FakePlayerInfo>>,
}

impl NpcTemplate {
    /// From `<attack type>` only (`FIST` if unnamed): an NPC's or summon's held
    /// weapon is display only.
    #[must_use]
    pub fn attack_type(&self) -> crate::item_data::kinds::WeaponType {
        use crate::item_data::kinds::WeaponType;
        match self.base_attack_type.parse().unwrap_or_default() {
            WeaponType::None => WeaponType::Fist,
            base => base,
        }
    }

    #[must_use]
    pub fn ai_param_f64(&self, name: &str, default: f64) -> f64 {
        parsed_or(&self.ai_params, name, default)
    }

    #[must_use]
    pub fn ai_param_i32(&self, name: &str, default: i32) -> i32 {
        parsed_or(&self.ai_params, name, default)
    }

    #[must_use]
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

    #[must_use]
    pub fn is_guard(&self) -> bool {
        self.type_name == "Guard"
    }

    /// Only `self`'s `ALL` matches everything; an `ALL` neighbour answers only
    /// a caller sharing a clan. No clan never matches.
    #[must_use]
    pub fn shares_clan_with(&self, other: &NpcTemplate) -> bool {
        if self.clans.is_empty() || other.clans.is_empty() {
            return false;
        }
        if self.clans.iter().any(|c| c == "ALL") {
            return true;
        }
        self.clans.iter().any(|c| other.clans.contains(c))
    }

    /// Only this template's `ALL` matches everything, never one in `clans`.
    #[must_use]
    pub fn is_clan(&self, clans: &[String]) -> bool {
        if self.clans.is_empty() || clans.is_empty() {
            return false;
        }
        self.clans.iter().any(|c| c == "ALL") || clans.iter().any(|c| self.clans.contains(c))
    }

    /// Includes `FriendlyMob`, which never attacks a player first but hits
    /// back.
    #[must_use]
    pub fn runs_attackable_ai(&self) -> bool {
        self.is_monster() || self.is_guard() || self.type_name == "FriendlyMob"
    }

    #[must_use]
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

    /// `Folk` NPCs never lose HP when attacked; `UCTower` handles damage
    /// itself, so it is left out.
    #[must_use]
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

    #[must_use]
    pub fn is_auto_attackable(&self) -> bool {
        self.is_monster()
    }

    /// Decided by "Quest" in the title, not by an XML flag.
    #[must_use]
    pub fn is_quest_monster(&self) -> bool {
        self.title.contains("Quest")
    }

    #[must_use]
    pub fn is_raid(&self) -> bool {
        matches!(self.type_name.as_str(), "RaidBoss" | "GrandBoss")
    }
}

#[derive(Debug, Clone)]
pub struct CbDrop {
    pub item_id: i32,
    pub npc_id: i32,
    pub npc_level: i32,
    pub min: i64,
    pub max: i64,
    /// Percent, with the group chance already folded in.
    pub chance: f64,
    pub is_spoil: bool,
    pub is_raid: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct NpcData {
    by_id: FxHashMap<i32, NpcTemplate>,
    #[serde(skip)]
    drop_index: OnceLock<FxHashMap<i32, Vec<CbDrop>>>,
    fake_players: crate::fake_player_data::FakePlayerData,
    fake_players_enabled: bool,
}

/// A clone starts `drop_index` cold, or an edited copy would answer from the
/// original's templates.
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
    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }

    #[must_use]
    pub fn load_from(file_path: &str) -> Self {
        Self::load_from_with(file_path, true)
    }

    /// The custom directory is parsed second, so its files win on a repeated
    /// id.
    #[must_use]
    pub fn load_from_with(file_path: &str, custom: bool) -> Self {
        Self::load_checked(file_path, custom, None, false)
    }

    /// A `<skillList>` row whose skill is not in `SkillData` is skipped, so a
    /// repeated id keeps the earlier level.
    #[must_use]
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

    pub fn fake_player_proper_name(&self, name: &str) -> Option<&str> {
        self.fake_players.proper_name(name)
    }

    pub fn fake_players(&self) -> &crate::fake_player_data::FakePlayerData {
        &self.fake_players
    }

    pub fn reload_fake_player_chat(&mut self, root: &str) {
        if self.fake_players_enabled {
            self.fake_players.load_chat(root);
        }
    }

    pub fn fake_players_enabled(&self) -> bool {
        self.fake_players_enabled
    }

    pub fn get(&self, npc_id: i32) -> Option<&NpcTemplate> {
        self.by_id.get(&npc_id)
    }

    pub fn get_by_name(&self, name: &str) -> Option<&NpcTemplate> {
        crate::model::named::find_named(self.by_id.values(), name)
    }

    pub fn monsters_of_level(&self, level: i32) -> Vec<&NpcTemplate> {
        let mut v: Vec<&NpcTemplate> = self
            .by_id
            .values()
            .filter(|t| t.level == level && t.type_name.eq_ignore_ascii_case("Monster"))
            .collect();
        v.sort_by_key(|t| t.id);
        v
    }

    pub fn all_of_level(&self, level: i32) -> Vec<&NpcTemplate> {
        let mut v: Vec<&NpcTemplate> = self.by_id.values().filter(|t| t.level == level).collect();
        v.sort_by_key(|t| t.id);
        v
    }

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
    #[must_use]
    pub fn empty() -> Self {
        Self {
            by_id: FxHashMap::default(),
            drop_index: OnceLock::new(),
            fake_players: FakePlayerData::default(),
            fake_players_enabled: false,
        }
    }

    #[doc(hidden)]
    #[must_use]
    pub fn from_templates(templates: Vec<NpcTemplate>) -> Self {
        Self {
            by_id: templates.into_iter().map(|t| (t.id, t)).collect(),
            drop_index: OnceLock::new(),
            fake_players: FakePlayerData::default(),
            fake_players_enabled: false,
        }
    }

    pub fn all(&self) -> impl Iterator<Item = &NpcTemplate> {
        self.by_id.values()
    }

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
            // Fixed order (grouped drops, ungrouped, spoil; templates by id) so
            // ties under the level sort do not change between boots.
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

    #[doc(hidden)]
    pub fn insert_for_test(&mut self, t: NpcTemplate) {
        self.by_id.insert(t.id, t);
    }

    #[doc(hidden)]
    pub fn insert_fake_player_name_for_test(&mut self, name: &str) {
        self.fake_players.register(name, 0, true);
    }

    /// # Panics
    ///
    /// When no shipped fake player has `npc_id`.
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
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

#[must_use]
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
    fake_players: Option<&mut crate::fake_player_data::FakePlayerData>,
) {
    let Ok(content) = std::fs::read_to_string(path) else {
        return;
    };
    parse_str(&content, path, out, skills, fake_players);
}

fn parse_str(
    content: &str,
    path: &std::path::Path,
    out: &mut FxHashMap<i32, NpcTemplate>,
    skills: Option<&crate::SkillData>,
    mut fake_players: Option<&mut crate::fake_player_data::FakePlayerData>,
) {
    let mut cur: Option<NpcTemplate> = None;
    let mut in_attribute = false;
    let mut drop_scope = DropScope::None;
    let mut cur_group: Option<DropGroup> = None;
    let mut in_corpse_time = false;
    let mut in_ex_crt_effect = false;
    let mut in_clan = false;
    let mut in_ignore_npc_id = false;
    // `<parameters>` can hold `<npc>` minion references: treating one as a
    // template start would overwrite the parent.
    let mut in_parameters = false;
    let mut in_skill_list = false;
    let mut in_minions = false;
    let mut minion_group = String::new();
    let mut in_race = false;
    let mut in_sex = false;
    let mut in_ai = false;

    for event in xml::events(content) {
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
            // A repeated skill id keeps only its last level.
            "skill" if in_skill_list => {
                if let Some(t) = cur.as_mut() {
                    add_list_skill(t, &e, path, skills);
                }
            }
            "skill" if in_ai => {
                if let Some(t) = cur.as_mut() {
                    set_attr(&e, "minChance", &mut t.min_skill_chance);
                    set_attr(&e, "maxChance", &mut t.max_skill_chance);
                }
            }
            "skill" if in_parameters => {
                if let (Some(t), Some(pname), Some(id)) = (
                    cur.as_mut(),
                    attr_str(&e, "name"),
                    attr_parse::<i32>(&e, "id"),
                ) {
                    let level = attr_parse::<i32>(&e, "level").unwrap_or(1);
                    t.ai_skill_params.insert(pname, (id, level));
                }
            }
            "param" if in_parameters => {
                if let (Some(t), Some(pname), Some(v)) =
                    (cur.as_mut(), attr_str(&e, "name"), attr_str(&e, "value"))
                {
                    t.ai_params.insert(pname, v);
                }
            }
            "npc" if in_parameters => {
                if in_minions
                    && let (Some(t), Some(id)) = (cur.as_mut(), attr_parse::<i32>(&e, "id"))
                {
                    t.minions.push(MinionHolder {
                        npc_id: id,
                        count: attr_parse::<i32>(&e, "count").unwrap_or(1),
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
            // An absent base stat is 0, not a player class's default.
            "stats" => {
                if let Some(t) = cur.as_mut() {
                    read_base_stats(t, &e);
                }
            }
            "vitals" => {
                if let Some(t) = cur.as_mut() {
                    set_attr(&e, "hp", &mut t.base_hp_max);
                    set_attr(&e, "mp", &mut t.base_mp_max);
                    set_attr(&e, "hpRegen", &mut t.base_hp_reg);
                    set_attr(&e, "mpRegen", &mut t.base_mp_reg);
                }
            }
            "defence" if in_attribute => {
                if let Some(t) = cur.as_mut() {
                    read_element_defence(t, &e);
                }
            }
            "attack" if in_attribute => {
                if let (Some(t), Some(ty)) = (cur.as_mut(), attr_str(&e, "type"))
                    && let Ok(el) = ty.parse::<crate::model::stats::Element>()
                {
                    let v = (attr_parse::<f64>(&e, "value").unwrap_or(0.0)).to_i32();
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
                    set_attr(&e, "physical", &mut t.base_p_def);
                    set_attr(&e, "magical", &mut t.base_m_def);
                    set_attr(&e, "shield", &mut t.base_shld_def);
                    set_attr(&e, "shieldRate", &mut t.base_shld_rate);
                }
            }
            "walk" => {
                if let Some(t) = cur.as_mut()
                    && let Some(v) = attr_parse::<f64>(&e, "ground")
                {
                    t.base_walk_spd = if v <= 0.0 { 0.1 } else { v };
                }
            }
            "run" => {
                if let Some(t) = cur.as_mut()
                    && let Some(v) = attr_parse::<f64>(&e, "ground")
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
                    set_attr(&e, "exp", &mut t.exp);
                    set_attr(&e, "sp", &mut t.sp);
                    set_attr(&e, "raidPoints", &mut t.raid_points);
                }
            }
            "equipment" => {
                if let Some(t) = cur.as_mut() {
                    set_attr(&e, "rhand", &mut t.rhand);
                    set_attr(&e, "lhand", &mut t.lhand);
                    set_attr(&e, "weaponEnchant", &mut t.weapon_enchant);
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
                    set_attr(&e, "aggroRange", &mut t.aggro_range);
                    set_attr(&e, "clanHelpRange", &mut t.clan_help_range);
                    if let Some(v) = attr_str(&e, "type") {
                        t.ai_type = v.parse().unwrap_or_default();
                    }
                }
            }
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
            "shots" => {
                if let Some(t) = cur.as_mut() {
                    set_attr(&e, "soul", &mut t.soul_shot);
                    set_attr(&e, "spirit", &mut t.spirit_shot);
                    set_attr(&e, "shotChance", &mut t.soul_shot_chance);
                    set_attr(&e, "spiritChance", &mut t.spirit_shot_chance);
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
            "lucky" => drop_scope = DropScope::Lucky,
            "group" => {
                cur_group = Some(DropGroup {
                    chance: attr_parse::<f64>(&e, "chance").unwrap_or(0.0),
                    items: Vec::new(),
                });
            }
            "item" if drop_scope != DropScope::None || cur_group.is_some() => {
                add_drop_item(&e, &drop_scope, &mut cur_group, &mut cur);
            }
            "radius" => {
                if let Some(t) = cur.as_mut() {
                    set_attr(&e, "normal", &mut t.collision_radius);
                    set_attr(&e, "grown", &mut t.collision_radius_grown);
                }
            }
            "height" => {
                if let Some(t) = cur.as_mut() {
                    set_attr(&e, "normal", &mut t.collision_height);
                    set_attr(&e, "grown", &mut t.collision_height_grown);
                }
            }
            _ => {}
        }
        // A self-closing element has no End event.
        if self_closing
            && name.as_str() == "npc"
            && let Some(t) = cur.take()
        {
            finish_template(t, out);
        }
    }
}

#[derive(PartialEq)]
enum DropScope {
    None,
    Death,
    Lucky,
    Spoil,
}

fn add_list_skill(
    t: &mut NpcTemplate,
    e: &quick_xml::events::BytesStart,
    path: &std::path::Path,
    skills: Option<&crate::SkillData>,
) {
    let Some(id) = attr_parse::<i32>(e, "id") else {
        return;
    };
    let level = attr_parse::<i32>(e, "level").unwrap_or(1);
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

fn new_template(e: &quick_xml::events::BytesStart) -> Option<NpcTemplate> {
    let id = attr_parse::<i32>(e, "id")?;
    let mut t = default_template(id);
    if let Some(v) = attr_parse::<i32>(e, "displayId") {
        t.display_id = v;
    }
    if let Some(v) = attr_parse::<i32>(e, "level") {
        t.level = v;
    }
    if let Some(v) = attr_str(e, "type") {
        t.type_name = v;
    }
    t.name = attr_str(e, "name").unwrap_or_default();
    t.title = attr_str(e, "title").unwrap_or_default();
    // `random_walk` is off only for guards; `undying` defaults to true for
    // anything but Monster, RaidBoss and GrandBoss.
    t.random_walk = t.type_name != "Guard";
    t.undying = !matches!(t.type_name.as_str(), "Monster" | "RaidBoss" | "GrandBoss");
    t.server_side_name = attr_bool(e, "usingServerSideName").unwrap_or(false);
    t.server_side_title = attr_bool(e, "usingServerSideTitle").unwrap_or(false);
    Some(t)
}

fn read_base_stats(t: &mut NpcTemplate, e: &quick_xml::events::BytesStart) {
    t.base_str = attr_parse::<i32>(e, "str").unwrap_or(0);
    t.base_int = attr_parse::<i32>(e, "int").unwrap_or(0);
    t.base_dex = attr_parse::<i32>(e, "dex").unwrap_or(0);
    t.base_wit = attr_parse::<i32>(e, "wit").unwrap_or(0);
    t.base_con = attr_parse::<i32>(e, "con").unwrap_or(0);
    t.base_men = attr_parse::<i32>(e, "men").unwrap_or(0);
}

fn read_element_defence(t: &mut NpcTemplate, e: &quick_xml::events::BytesStart) {
    for (i, key) in ["fire" as &str, "water", "wind", "earth", "holy", "dark"]
        .iter()
        .enumerate()
    {
        if let Some(v) = attr_parse::<f64>(e, key) {
            t.base_element_res[i] = v.to_i32();
        }
    }
}

fn read_base_attack(t: &mut NpcTemplate, e: &quick_xml::events::BytesStart) {
    set_attr(e, "physical", &mut t.base_p_atk);
    set_attr(e, "magical", &mut t.base_m_atk);
    set_attr(e, "attackSpeed", &mut t.base_p_atk_spd);
    if let Some(kind) = attr_str(e, "type") {
        t.base_attack_type = kind;
    }
    set_attr(e, "range", &mut t.base_atk_range);
    set_attr(e, "width", &mut t.base_attack_angle);
    set_attr(e, "random", &mut t.base_rnd_dam);
    set_attr(e, "critical", &mut t.base_crit_rate);
}

fn read_mp_reward(t: &mut NpcTemplate, e: &quick_xml::events::BytesStart) {
    t.mp_reward = Some(MpReward {
        value: (attr_parse::<f64>(e, "value").unwrap_or(0.0)).to_i32(),
        percent: attr_str(e, "type").as_deref() == Some("PER"),
        ticks: (attr_parse::<f64>(e, "ticks").unwrap_or(0.0)).to_i32(),
        party: attr_str(e, "affects").as_deref() == Some("PARTY"),
    });
}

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

fn add_drop_item(
    e: &quick_xml::events::BytesStart,
    drop_scope: &DropScope,
    cur_group: &mut Option<DropGroup>,
    cur: &mut Option<NpcTemplate>,
) {
    let holder = DropHolder {
        item_id: attr_parse::<i32>(e, "id").unwrap_or(0),
        min: i64::from(attr_parse::<i32>(e, "min").unwrap_or(1)),
        max: i64::from(attr_parse::<i32>(e, "max").unwrap_or(1)),
        chance: attr_parse::<f64>(e, "chance").unwrap_or(0.0),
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
    // High to low, stable: the drop occurrence cap keeps the first lines that
    // drop.
    let by_chance = |a: &DropHolder, b: &DropHolder| b.chance.total_cmp(&a.chance);
    t.drop_list_death.sort_by(by_chance);
    t.drop_list_spoil.sort_by(by_chance);
    // Low to high inside a group, stable: the group roll accumulates line by
    // line, so order decides which line pays.
    for group in &mut t.drop_groups {
        group.items.sort_by(|a, b| a.chance.total_cmp(&b.chance));
    }
    // A walk speed of 0.1 or less forces `can_move` on, although it looks like
    // "pinned in place".
    if t.base_walk_spd <= 0.1 {
        t.can_move = true;
    }
    out.insert(t.id, t);
}

fn parse_race(text: &str) -> Option<i32> {
    let upper = text.to_ascii_uppercase();
    let normalized = if upper == "DARKELF" {
        "DARK_ELF"
    } else {
        upper.as_str()
    };
    let race: crate::enums::Race = normalized.parse().ok()?;
    Some(race.ordinal())
}

fn attr_str(e: &quick_xml::events::BytesStart, key: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == key)
        .map(|a| {
            a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .map_or_else(|_| a.value.into_owned(), std::borrow::Cow::into_owned)
        })
}

fn attr_parse<T: FromStr>(e: &quick_xml::events::BytesStart, key: &str) -> Option<T> {
    attr_str(e, key)?.parse().ok()
}

fn attr_bool(e: &quick_xml::events::BytesStart, key: &str) -> Option<bool> {
    attr_str(e, key).map(|v| v == "true")
}

fn set_attr<T: FromStr>(e: &quick_xml::events::BytesStart, key: &str, dst: &mut T) {
    if let Some(v) = attr_parse(e, key) {
        *dst = v;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::Race;
    use crate::model::skill::Skill;

    fn npcs(xml: &str) -> NpcData {
        let mut by_id = FxHashMap::default();
        parse_str(
            xml,
            std::path::Path::new("made_up.xml"),
            &mut by_id,
            None,
            None,
        );
        NpcData::from_templates(by_id.into_values().collect())
    }

    fn npc(ty: &str, body: &str) -> NpcTemplate {
        npcs(&format!(r#"<npc id="1" type="{ty}">{body}</npc>"#))
            .get(1)
            .expect("npc 1")
            .clone()
    }

    fn ids(templates: &[&NpcTemplate]) -> Vec<i32> {
        templates.iter().map(|t| t.id).collect()
    }

    #[test]
    fn xml_entities_in_an_attribute_are_resolved() {
        let e = quick_xml::events::BytesStart::from_content(r#"npc name="a &amp; ""#, 3);
        assert_eq!(attr_str(&e, "name").as_deref(), Some("a & "));
    }

    #[test]
    fn template_defaults_follow_java_rules() {
        let monster = npc("Monster", r#"<stats /><ai aggroRange="450" />"#);
        assert_eq!((monster.display_id, monster.level), (1, 85));
        assert_eq!(
            [
                monster.base_str,
                monster.base_int,
                monster.base_dex,
                monster.base_wit,
                monster.base_con,
                monster.base_men
            ],
            [0; 6]
        );
        assert_eq!(monster.aggro_range, 450);
        assert!(!monster.is_aggressive, "aggroRange alone is only a radius");
        assert_eq!(
            (monster.min_skill_chance, monster.max_skill_chance),
            (7, 15)
        );
        assert_eq!(monster.corpse_time, None);
        assert!(monster.ex_crt_effect);
        assert_eq!(monster.ai_type, AiType::Fighter);

        assert!(!monster.undying);
        assert!(!npc("RaidBoss", "").undying);
        let event = npc("EventMonster", "");
        assert!(event.is_monster() && event.undying);
        assert!(npc("Folk", "").undying);
        assert!(!npc("Folk", r#"<status undying="false" />"#).undying);
        assert!(monster.random_walk && !npc("Guard", "").random_walk);

        assert!(npcs(r#"<npc name="No id"><ai isAggressive="true" /></npc>"#).is_empty());
        assert_eq!(
            npcs(r#"<npc id="4" displayId="9" /><npc id="5" />"#).len(),
            2
        );
    }

    #[test]
    fn attribute_values_stay_apart_from_the_base_stats() {
        let t = npc(
            "Monster",
            r#"<stats str="40" men="25">
                <vitals hp="3290.5" hpRegen="8.5" mp="1200" mpRegen="3" />
                <attribute>
                    <defence fire="7" dark="9" />
                    <attack type="HOLY" value="12" />
                </attribute>
                <attack physical="100.5" magical="50" random="30" critical="6" accuracy="4"
                        attackSpeed="364.32" type="SWORD" range="60" width="90" />
                <defence physical="341.375" magical="249.5" shield="20" shieldRate="15" />
            </stats>
            <collision><radius normal="25" grown="30" /><height normal="35" /></collision>
            <corpseTime>3</corpseTime>
            <exCrtEffect>false</exCrtEffect>"#,
        );
        assert_eq!((t.base_str, t.base_men, t.base_int), (40, 25, 0));
        assert_eq!((t.base_hp_max, t.base_hp_reg), (3290.5, 8.5));
        assert_eq!((t.base_p_atk, t.base_m_atk), (100.5, 50.0));
        assert_eq!((t.base_p_def, t.base_m_def), (341.375, 249.5));
        assert_eq!((t.base_shld_def, t.base_shld_rate), (20.0, 15.0));
        assert_eq!(t.base_p_atk_spd, 364.32, "a double, not cut to 364");
        assert_eq!((t.base_atk_range, t.base_attack_angle), (60, 90));
        assert_eq!((t.base_rnd_dam, t.base_crit_rate), (30, 6.0));
        assert_eq!(t.base_attack_type, "SWORD");

        assert_eq!(t.base_element_res, [7, 0, 0, 0, 0, 9]);
        let holy = crate::model::stats::Element::Holy;
        assert_eq!(t.base_attack_element, Some((holy, 12)));

        assert_eq!((t.collision_radius, t.collision_radius_grown), (25.0, 30.0));
        assert_eq!((t.collision_height, t.collision_height_grown), (35.0, 0.0));
        assert_eq!(t.corpse_time, Some(3));
        assert!(!t.ex_crt_effect);
    }

    #[test]
    fn status_flags_parse() {
        let t = npc(
            "Monster",
            r#"<speed><walk ground="50" /><run ground="0" /></speed>
            <status attackable="false" canMove="false" flying="true" canBeSown="true"
                    randomWalk="false" />"#,
        );
        assert!(!t.attackable && !t.can_move && !t.random_walk);
        assert!(t.flying && t.can_be_sown);
        assert!(t.targetable && t.talkable && t.show_name && t.random_animation);
        assert_eq!(
            (t.base_walk_spd, t.base_run_spd),
            (50.0, 0.1),
            "0 becomes 0.1"
        );

        let rooted = npc(
            "Monster",
            r#"<speed><walk ground="0" /></speed><status canMove="false" />"#,
        );
        assert_eq!(rooted.base_walk_spd, 0.1);
        assert!(rooted.can_move);
    }

    #[test]
    fn each_skill_tag_goes_to_its_own_list() {
        let body = r#"
            <parameters>
                <param name="despawn_time" value="30" />
                <skill name="union_skill" id="500" level="2" />
            </parameters>
            <skillList>
                <skill id="4410" level="10" />
                <skill id="4411" level="1" />
                <skill id="4410" level="8" />
            </skillList>
            <ai type="MAGE" isAggressive="true"><skill maxChance="25" /></ai>"#;
        let t = npc("Monster", body);
        assert_eq!(t.skill_list, [(4410, 8), (4411, 1)]);
        assert_eq!(t.ai_skill_params.len(), 1);
        assert_eq!(t.ai_skill_params["union_skill"], (500, 2));
        assert_eq!(t.ai_param_i32("despawn_time", 5), 30);
        assert_eq!(t.ai_param_i32("cast_time", 5), 5);
        assert_eq!((t.min_skill_chance, t.max_skill_chance), (7, 25));
        assert!(t.is_aggressive);
        assert_eq!(t.ai_type, AiType::Mage);

        let mut skills = crate::SkillData::empty();
        for (id, level) in [(4410, 10), (4411, 1)] {
            skills.insert_for_test(Skill {
                id,
                level,
                ..Default::default()
            });
        }
        let mut by_id = FxHashMap::default();
        parse_str(
            &format!(r#"<npc id="1">{body}</npc>"#),
            std::path::Path::new("made_up.xml"),
            &mut by_id,
            Some(&skills),
            None,
        );
        assert_eq!(by_id[&1].skill_list, [(4410, 10), (4411, 1)]);
    }

    #[test]
    fn npc_with_nested_minions_keeps_its_body_and_drops() {
        let data = npcs(
            r#"<list>
                <npc id="1" level="23" type="RaidBoss">
                    <parameters>
                        <minions name="Privates1"><npc id="2" count="3" /></minions>
                        <minions><npc id="3" /></minions>
                    </parameters>
                    <stats str="40"><vitals hp="500" /></stats>
                    <dropLists><drop><item id="10" min="1" max="1" chance="5" /></drop></dropLists>
                </npc>
                <npc id="2" level="22" type="Monster" />
            </list>"#,
        );
        assert_eq!(data.len(), 2, "minion 3 is a reference, not a template");
        let boss = data.get(1).expect("the leader");
        assert_eq!((boss.level, boss.type_name.as_str()), (23, "RaidBoss"));
        assert_eq!((boss.base_str, boss.base_hp_max), (40, 500.0));
        assert_eq!(boss.drop_list_death.len(), 1);
        let minions: Vec<_> = boss
            .minions
            .iter()
            .map(|m| (m.npc_id, m.count, m.group.as_str()))
            .collect();
        assert_eq!(minions, [(2, 3, "Privates1"), (3, 1, "Privates")]);
        assert_eq!(data.get(2).expect("its own block").level, 22);
    }

    #[test]
    fn drops_are_sorted_into_their_lists() {
        let t = npc(
            "Monster",
            r#"<dropLists>
                <drop>
                    <item id="10" min="2" max="4" chance="5" />
                    <item id="11" chance="70.5" />
                    <item id="12" chance="5" />
                </drop>
                <lucky><item id="13" chance="20" /></lucky>
                <spoil><item id="14" chance="0.3" /><item id="15" chance="11.41" /></spoil>
                <group chance="30">
                    <item id="16" chance="16.7" />
                    <item id="17" chance="16.66" />
                </group>
                <group chance="40"><item id="18" chance="100" /></group>
            </dropLists>"#,
        );
        let death: Vec<_> = t
            .drop_list_death
            .iter()
            .map(|d| (d.item_id, d.lucky))
            .collect();
        assert_eq!(death, [(11, false), (13, true), (10, false), (12, false)]);
        let ten = &t.drop_list_death[2];
        assert_eq!((ten.min, ten.max, ten.chance), (2, 4, 5.0));

        let items = |drops: &[DropHolder]| drops.iter().map(|d| d.item_id).collect::<Vec<_>>();
        assert_eq!(items(&t.drop_list_spoil), [15, 14]);
        let [first, second] = t.drop_groups.as_slice() else {
            panic!("two groups, got {}", t.drop_groups.len());
        };
        assert_eq!((first.chance, items(&first.items)), (30.0, vec![17, 16]));
        assert_eq!((second.chance, items(&second.items)), (40.0, vec![18]));
    }

    #[test]
    fn drop_index_inverts_drops_and_excludes_adena() {
        let data = npcs(
            r#"<list>
                <npc id="1" level="20" type="Monster"><dropLists>
                    <drop><item id="57" chance="70" /><item id="100" chance="10" /></drop>
                    <spoil><item id="100" chance="5" /></spoil>
                </dropLists></npc>
                <npc id="2" level="10" type="RaidBoss"><dropLists>
                    <group chance="50"><item id="100" min="2" max="3" chance="40" /></group>
                </dropLists></npc>
            </list>"#,
        );
        let index = data.drop_index();
        assert_eq!(index.len(), 1, "adena is not indexed");
        let rows: Vec<_> = index[&100]
            .iter()
            .map(|d| (d.npc_id, d.npc_level, d.chance, d.is_spoil, d.is_raid))
            .collect();
        assert_eq!(
            rows,
            [
                (2, 10, 20.0, false, true),
                (1, 20, 10.0, false, false),
                (1, 20, 5.0, true, false),
            ]
        );
        assert_eq!((index[&100][0].min, index[&100][0].max), (2, 3));
        assert!(
            std::ptr::eq(index, data.drop_index()),
            "drop index is built once and cached"
        );
    }

    #[test]
    fn factions_overlap_by_name_or_the_callers_all() {
        let clans = |names: &[&str]| {
            let names: String = names
                .iter()
                .flat_map(|name| ["<clan>", *name, "</clan>"])
                .collect();
            npc(
                "Monster",
                &format!(
                    "<ai clanHelpRange=\"300\"><clanList>{names}\
                     <ignoreNpcId>20</ignoreNpcId><ignoreNpcId>21</ignoreNpcId></clanList></ai>"
                ),
            )
        };
        let orc = clans(&["ORC"]);
        assert_eq!(orc.clans, ["ORC"]);
        assert_eq!(orc.ignore_clan_npc_ids, [20, 21]);
        assert_eq!(orc.clan_help_range, 300);

        let both = clans(&["ELF", "ORC"]);
        let elf = clans(&["ELF"]);
        let all = clans(&["ALL"]);
        let none = clans(&[]);
        assert!(orc.shares_clan_with(&both) && both.shares_clan_with(&orc));
        assert!(!orc.shares_clan_with(&elf));
        assert!(all.shares_clan_with(&orc));
        assert!(!orc.shares_clan_with(&all), "only the caller's ALL counts");
        assert!(!all.shares_clan_with(&none) && !none.shares_clan_with(&all));

        assert!(orc.is_clan(&both.clans) && all.is_clan(&elf.clans));
        assert!(!orc.is_clan(&all.clans) && !elf.is_clan(&orc.clans));
    }

    #[test]
    fn a_race_is_its_ordinal() {
        for (body, race) in [
            ("<race>DARK_ELF</race>", Some(Race::DarkElf.ordinal())),
            ("<race> undead </race>", Some(Race::Undead.ordinal())),
            ("<race>MARTIAN</race>", None),
            ("", None),
        ] {
            assert_eq!(npc("Folk", body).race, race, "{body}");
        }
        assert!(npc("Folk", "<sex>FEMALE</sex>").is_female);
        assert!(!npc("Folk", "<sex>MALE</sex>").is_female);
    }

    #[test]
    fn templates_are_found_by_name_level_and_letter() {
        let data = npcs(
            r#"<list>
                <npc id="4" level="5" type="Monster" name="Gremlin" />
                <npc id="3" level="5" type="Monster" name="Turtle" />
                <npc id="5" level="6" type="Monster" name="Wolf" />
                <npc id="2" level="5" type="Folk" name="Tom" />
                <npc id="1" level="5" type="Folk" name="Tim" />
                <npc id="6" level="5" type="Folk" name="tara" />
            </list>"#,
        );
        assert_eq!(data.get_by_name("gREMLIN").map(|t| t.id), Some(4));
        assert!(data.get_by_name("Grem").is_none(), "the whole name");
        assert_eq!(ids(&data.monsters_of_level(5)), [3, 4]);
        assert_eq!(ids(&data.all_of_level(5)), [1, 2, 3, 4, 6]);
        assert_eq!(ids(&data.folk_starting_with("T")), [1, 2]);
    }

    #[test]
    fn fake_player_names_follow_enable_fake_players() {
        let xml = r#"<list>
            <npc id="1" name="Evi" type="Folk">
                <fakePlayer classId="188" equipRHand="17294" fakePlayerTalkable="true" />
                <stats str="40" />
            </npc>
            <npc id="2" name="Bob" type="Folk" />
        </list>"#;
        let path = std::path::Path::new("made_up.xml");
        let mut by_id = FxHashMap::default();
        let mut registry = crate::fake_player_data::FakePlayerData::default();
        parse_str(xml, path, &mut by_id, None, Some(&mut registry));
        let evi = by_id[&1].fake_player.as_ref().expect("the holder");
        assert_eq!((evi.class_id, evi.equip_rhand), (188, 17294));
        assert!(by_id[&2].fake_player.is_none());
        let data = NpcData {
            by_id,
            drop_index: OnceLock::new(),
            fake_players: registry,
            fake_players_enabled: true,
        };
        assert_eq!(data.fake_player_proper_name("eVI"), Some("Evi"));
        assert_eq!(data.fake_player_proper_name("Bob"), None);
        assert_eq!(data.fake_players().npc_id_by_name("Evi"), Some(1));

        let off = npcs(xml);
        assert!(off.get(1).is_none(), "dropped with the system off");
        assert!(off.get(2).is_some());
    }
}
