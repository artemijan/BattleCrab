use super::character::CHARACTER_CONFIG_FILE;
use super::general::general_ini;
use commons::config::PropertiesParser;
use commons::number::ToNumber;

pub const NPC_CONFIG_FILE: &str = "config/NPC.ini";

#[derive(Debug, Clone)]
#[expect(clippy::struct_excessive_bools, reason = "the on/off keys of NPC.ini")]
pub struct NpcConfig {
    pub default_corpse_time: i32,
    pub max_drift_range: i32,
    pub min_npc_animation: i32,
    pub max_npc_animation: i32,
    pub min_monster_animation: i32,
    pub max_monster_animation: i32,
    /// Applies to non-GM players only.
    pub alt_game_view_npc: bool,
    pub show_crest_without_quest: bool,
    pub show_npc_level: bool,
    pub show_npc_aggression: bool,
    pub enable_random_enchant_effect: bool,
    pub aggro_distance_check_enabled: bool,
    pub aggro_distance_check_range: i32,
    pub aggro_distance_check_raids: bool,
    pub aggro_distance_check_raid_range: i32,
    pub aggro_distance_check_instances: bool,
    pub aggro_distance_check_restore_life: bool,
    pub raid_chaos_time: i32,
    pub grand_chaos_time: i32,
    pub minion_chaos_time: i32,
    pub vitality_consume_by_mob: i32,
    pub vitality_consume_by_boss: i32,
    /// Milliseconds. Minions of a non-raid leader don't respawn unless listed
    /// in the custom times.
    pub raid_minion_respawn_time: i32,
    /// Per-npc-id overrides in seconds; listed ids bypass the raid-only rule,
    /// so 0 means never respawn even for a raid minion.
    pub custom_minions_respawn_time: rustc_hash::FxHashMap<i32, i32>,
    pub force_delete_minions: bool,
    pub raid_hp_regen_multiplier: f64,
    pub raid_mp_regen_multiplier: f64,
    pub hp_regen_multiplier: f64,
    /// Pets use their own multipliers on per-level regen, not the NPC ones.
    pub disable_raid_curse: bool,
    pub pet_hp_regen_multiplier: f64,
    pub pet_mp_regen_multiplier: f64,
    pub mp_regen_multiplier: f64,
    pub cp_regen_multiplier: f64,
    pub min_npc_level_for_magic_penalty: i32,
    /// Indexed by `targetLevel - casterLevel - 2`, clamped to the last entry.
    pub skill_chance_penalty_for_lvl_differences: Vec<f64>,
    /// The table entry is picked at `levelDiff - 1`, clamped to the last.
    pub min_npc_level_for_dmg_penalty: i32,
    pub skill_dmg_penalty_for_lvl_differences: Vec<f64>,
    pub announce_mammon_spawn: bool,

    pub inventory_maximum_pet: usize,
    /// Already divided by 100: an ini value of 100 is x1.0.
    pub raid_p_atk_multiplier: f64,
    pub raid_m_atk_multiplier: f64,
    pub raid_p_def_multiplier: f64,
    pub raid_m_def_multiplier: f64,
    pub raid_min_respawn_multiplier: f64,
    pub raid_max_respawn_multiplier: f64,
    pub spoiled_corpse_extend_time: i32,
    pub corpse_consume_skill_allowed_time_before_decay: i32,
    pub alt_mob_agro_in_peace_zone: bool,
    pub alt_attackable_npcs: bool,
    pub attackables_camp_player_corpses: bool,
    pub guard_attack_aggro_mob: bool,
}

impl Default for NpcConfig {
    fn default() -> Self {
        Self {
            default_corpse_time: 7,
            max_drift_range: 300,
            min_npc_animation: 5,
            max_npc_animation: 60,
            min_monster_animation: 5,
            max_monster_animation: 60,
            alt_game_view_npc: false,
            show_crest_without_quest: false,
            show_npc_level: false,
            show_npc_aggression: false,
            enable_random_enchant_effect: false,
            aggro_distance_check_enabled: true,
            aggro_distance_check_range: 1500,
            aggro_distance_check_raids: false,
            aggro_distance_check_raid_range: 3000,
            aggro_distance_check_instances: false,
            aggro_distance_check_restore_life: true,
            raid_chaos_time: 10,
            grand_chaos_time: 10,
            minion_chaos_time: 10,
            vitality_consume_by_mob: 2250,
            raid_minion_respawn_time: 300_000,
            custom_minions_respawn_time: rustc_hash::FxHashMap::default(),
            force_delete_minions: false,
            disable_raid_curse: false,
            pet_hp_regen_multiplier: 1.0,
            pet_mp_regen_multiplier: 1.0,
            raid_hp_regen_multiplier: 1.0,
            raid_mp_regen_multiplier: 1.0,
            cp_regen_multiplier: 1.0,
            hp_regen_multiplier: 1.0,
            mp_regen_multiplier: 1.0,
            vitality_consume_by_boss: 1125,
            min_npc_level_for_magic_penalty: 78,
            skill_chance_penalty_for_lvl_differences: vec![2.5, 3.0, 3.25, 3.5],
            min_npc_level_for_dmg_penalty: 78,
            skill_dmg_penalty_for_lvl_differences: vec![0.8, 0.7, 0.65, 0.62],
            announce_mammon_spawn: false,
            inventory_maximum_pet: 12,
            raid_p_atk_multiplier: 1.0,
            raid_m_atk_multiplier: 1.0,
            raid_p_def_multiplier: 1.0,
            raid_m_def_multiplier: 1.0,
            raid_min_respawn_multiplier: 1.0,
            raid_max_respawn_multiplier: 1.0,
            spoiled_corpse_extend_time: 10,
            corpse_consume_skill_allowed_time_before_decay: 2000,
            alt_mob_agro_in_peace_zone: true,
            alt_attackable_npcs: true,
            attackables_camp_player_corpses: false,
            guard_attack_aggro_mob: false,
        }
    }
}

impl NpcConfig {
    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }

    #[must_use]
    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load_rel(root, NPC_CONFIG_FILE);
        let g = general_ini(root);
        let c = PropertiesParser::load_rel(root, CHARACTER_CONFIG_FILE);
        Self::from_parsers(&p, &g, &c)
    }

    #[must_use]
    pub fn from_parsers(p: &PropertiesParser, g: &PropertiesParser, c: &PropertiesParser) -> Self {
        let d = Self::default();
        Self {
            default_corpse_time: p.get_int("DefaultCorpseTime", d.default_corpse_time),
            max_drift_range: p.get_int("MaxDriftRange", d.max_drift_range),
            min_npc_animation: g.get_int("MinNpcAnimation", d.min_npc_animation),
            max_npc_animation: g.get_int("MaxNpcAnimation", d.max_npc_animation),
            min_monster_animation: g.get_int("MinMonsterAnimation", d.min_monster_animation),
            max_monster_animation: g.get_int("MaxMonsterAnimation", d.max_monster_animation),
            alt_game_view_npc: p.get_bool("AltGameViewNpc", d.alt_game_view_npc),
            show_crest_without_quest: p
                .get_bool("ShowCrestWithoutQuest", d.show_crest_without_quest),
            show_npc_level: p.get_bool("ShowNpcLevel", d.show_npc_level),
            show_npc_aggression: p.get_bool("ShowNpcAggression", d.show_npc_aggression),
            enable_random_enchant_effect: p
                .get_bool("EnableRandomEnchantEffect", d.enable_random_enchant_effect),
            aggro_distance_check_enabled: p
                .get_bool("AggroDistanceCheckEnabled", d.aggro_distance_check_enabled),
            aggro_distance_check_range: p
                .get_int("AggroDistanceCheckRange", d.aggro_distance_check_range),
            aggro_distance_check_raids: p
                .get_bool("AggroDistanceCheckRaids", d.aggro_distance_check_raids),
            aggro_distance_check_raid_range: p.get_int(
                "AggroDistanceCheckRaidRange",
                d.aggro_distance_check_raid_range,
            ),
            aggro_distance_check_instances: p.get_bool(
                "AggroDistanceCheckInstances",
                d.aggro_distance_check_instances,
            ),
            aggro_distance_check_restore_life: p.get_bool(
                "AggroDistanceCheckRestoreLife",
                d.aggro_distance_check_restore_life,
            ),
            raid_chaos_time: p.get_int("RaidChaosTime", d.raid_chaos_time),
            grand_chaos_time: p.get_int("GrandChaosTime", d.grand_chaos_time),
            minion_chaos_time: p.get_int("MinionChaosTime", d.minion_chaos_time),
            vitality_consume_by_mob: p.get_int("VitalityConsumeByMob", d.vitality_consume_by_mob),
            vitality_consume_by_boss: p
                .get_int("VitalityConsumeByBoss", d.vitality_consume_by_boss),
            raid_minion_respawn_time: p
                .get_int("RaidMinionRespawnTime", d.raid_minion_respawn_time),
            custom_minions_respawn_time: p.get_pairs("CustomMinionsRespawnTime", ""),
            force_delete_minions: p.get_bool("ForceDeleteMinions", d.force_delete_minions),
            disable_raid_curse: p.get_bool("DisableRaidCurse", false),
            pet_hp_regen_multiplier: f64::from(p.get_int("PetHpRegenMultiplier", 100)) / 100.0,
            pet_mp_regen_multiplier: f64::from(p.get_int("PetMpRegenMultiplier", 100)) / 100.0,
            raid_hp_regen_multiplier: f64::from(p.get_int("RaidHpRegenMultiplier", 100)) / 100.0,
            raid_mp_regen_multiplier: f64::from(p.get_int("RaidMpRegenMultiplier", 100)) / 100.0,
            hp_regen_multiplier: f64::from(c.get_int("HpRegenMultiplier", 100)) / 100.0,
            mp_regen_multiplier: f64::from(c.get_int("MpRegenMultiplier", 100)) / 100.0,
            cp_regen_multiplier: f64::from(c.get_int("CpRegenMultiplier", 100)) / 100.0,
            min_npc_level_for_magic_penalty: p.get_int(
                "MinNPCLevelForMagicPenalty",
                d.min_npc_level_for_magic_penalty,
            ),
            skill_chance_penalty_for_lvl_differences: parse_config_line(
                &p.get_string("SkillChancePenaltyForLvLDifferences", ""),
                d.skill_chance_penalty_for_lvl_differences,
            ),
            min_npc_level_for_dmg_penalty: p
                .get_int("MinNPCLevelForDmgPenalty", d.min_npc_level_for_dmg_penalty),
            skill_dmg_penalty_for_lvl_differences: parse_config_line(
                &p.get_string("SkillDmgPenaltyForLvLDifferences", ""),
                d.skill_dmg_penalty_for_lvl_differences,
            ),
            announce_mammon_spawn: p.get_bool("AnnounceMammonSpawn", d.announce_mammon_spawn),
            inventory_maximum_pet: p
                .get_int("MaximumSlotsForPet", d.inventory_maximum_pet.to_i32())
                .to_usize(),
            raid_p_atk_multiplier: f64::from(p.get_float("RaidPAttackMultiplier", 100.0)) / 100.0,
            raid_m_atk_multiplier: f64::from(p.get_float("RaidMAttackMultiplier", 100.0)) / 100.0,
            raid_p_def_multiplier: f64::from(p.get_float("RaidPDefenceMultiplier", 100.0)) / 100.0,
            raid_m_def_multiplier: f64::from(p.get_float("RaidMDefenceMultiplier", 100.0)) / 100.0,
            raid_min_respawn_multiplier: f64::from(p.get_float(
                "RaidMinRespawnMultiplier",
                d.raid_min_respawn_multiplier.to_f32(),
            )),
            raid_max_respawn_multiplier: f64::from(p.get_float(
                "RaidMaxRespawnMultiplier",
                d.raid_max_respawn_multiplier.to_f32(),
            )),
            spoiled_corpse_extend_time: p
                .get_int("SpoiledCorpseExtendTime", d.spoiled_corpse_extend_time),
            corpse_consume_skill_allowed_time_before_decay: p.get_int(
                "CorpseConsumeSkillAllowedTimeBeforeDecay",
                d.corpse_consume_skill_allowed_time_before_decay,
            ),
            alt_mob_agro_in_peace_zone: p
                .get_bool("AltMobAgroInPeaceZone", d.alt_mob_agro_in_peace_zone),
            alt_attackable_npcs: p.get_bool("AltAttackableNpcs", d.alt_attackable_npcs),
            attackables_camp_player_corpses: p.get_bool(
                "AttackablesCampPlayerCorpses",
                d.attackables_camp_player_corpses,
            ),
            guard_attack_aggro_mob: p.get_bool("GuardAttackAggroMob", d.guard_attack_aggro_mob),
        }
    }
}

fn parse_config_line(raw: &str, fallback: Vec<f64>) -> Vec<f64> {
    let parsed: Vec<f64> = raw
        .split(',')
        .filter_map(|value| value.trim().parse().ok())
        .collect();
    if parsed.is_empty() { fallback } else { parsed }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percents_become_factors_and_penalty_lists_fall_back() {
        let npc = PropertiesParser::from_content(
            "NPC.ini",
            "RaidPAttackMultiplier = 250\n\
             PetHpRegenMultiplier = 50\n\
             HpRegenMultiplier = 900\n\
             MaximumSlotsForPet = -1\n\
             SkillDmgPenaltyForLvLDifferences = 0.5, 0.25\n\
             SkillChancePenaltyForLvLDifferences = unknown\n",
        );
        let general = PropertiesParser::from_content("General.ini", "MinNpcAnimation = 3\n");
        let character = PropertiesParser::from_content("Player.ini", "HpRegenMultiplier = 300\n");
        let cfg = NpcConfig::from_parsers(&npc, &general, &character);
        assert_eq!(cfg.raid_p_atk_multiplier, 2.5, "250 percent");
        assert_eq!(cfg.pet_hp_regen_multiplier, 0.5, "50 percent");
        assert_eq!(cfg.hp_regen_multiplier, 3.0, "from the character file");
        assert_eq!(cfg.min_npc_animation, 3, "from General.ini");
        assert_eq!(cfg.inventory_maximum_pet, 0, "never negative");
        assert_eq!(cfg.skill_dmg_penalty_for_lvl_differences, vec![0.5, 0.25]);
        assert_eq!(
            cfg.skill_chance_penalty_for_lvl_differences,
            NpcConfig::default().skill_chance_penalty_for_lvl_differences,
            "a list with no number in it"
        );
    }
}
