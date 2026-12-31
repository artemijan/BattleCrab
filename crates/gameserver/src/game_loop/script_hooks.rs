//! The engine's direct calls into individual scripts, for what the quest
//! registry cannot express. `scripts::install` fills the table, so `game_loop`
//! never names `crate::scripts`.

use crate::game_loop::world::World;

pub(crate) type PlayerCreateListener = fn(race: i32) -> Vec<(String, String)>;

pub(crate) struct ScriptHooks {
    pub on_global_vars_loaded: &'static [fn(&mut World)],
    pub spawn_at_boot: &'static [fn(&mut World)],

    pub sin_eater_talk_beat: fn(&mut World, i32),
    pub sprigant_trap: fn(&mut World, i32),
    pub trex_attack: fn(&mut World, i32, i32),
    pub four_sepulchers_victim_flee: fn(&mut World, i32),
    pub four_sepulchers_remove_petrify: fn(&mut World, i32),
    pub baby_pet_heal_tick: fn(&mut World, i32),

    /// Runs before the quest registry's `notify_summon_spawn`.
    pub on_pet_summoned: fn(&mut World, i32),
    pub is_sin_eater: fn(&World, i32) -> bool,
    pub on_pet_death: fn(&mut World, i32),
    pub on_summon_talk: fn(&mut World, i32),
    pub on_npc_attacked: fn(&mut World, i32),

    /// (`killer`, `victim`)
    pub on_player_killed: fn(&mut World, i32, i32),
    pub apply_war: fn(&World, (i32, i32, i32), u8) -> u8,
    pub on_battlefield_at_war: fn(&World, i32) -> bool,

    /// Ms until a weekly boss may be challenged again (`boss`, `now`); `None`
    /// for any other boss.
    pub weekly_boss_returns_in: fn(i32, i64) -> Option<i64>,
    pub weekly_boss_reset: fn(&mut World, i32),
    pub helios_reset: fn(&mut World),
    /// Kelbim's castle reopens; `true` when by his timer (the earth quakes).
    pub kelbim_reset: fn(&mut World, bool),
    pub beleth_reset: fn(&mut World),
    pub trasken_admin_respawn: fn(&mut World) -> &'static str,
    pub trasken_admin_abort: fn(&mut World) -> &'static str,

    pub on_siege_start: fn(&mut World, i32),
    pub on_siege_finish: fn(&mut World, i32),
    pub zone_energy: fn(&World, i32) -> Option<(i32, i32)>,
    pub sod_state: fn(&World) -> i32,
    pub admin_gracia_seeds: fn(&mut World, u32, &str, &[&str]),
    pub who_spawns: fn(&World, Option<&str>, i32) -> i32,
    pub may_stand: fn(&World, Option<&str>) -> bool,
    pub player_create_listeners: &'static [PlayerCreateListener],
    pub long_time_event_started: fn(&mut World, &str),
    /// (`recruit_id`, `recruit_oid`, `attacker_oid`); `true` when the script
    /// answered the call in full.
    pub on_faction_call: fn(&mut World, i32, i32, i32) -> bool,
}

impl ScriptHooks {
    pub(crate) const NONE: Self = Self {
        on_global_vars_loaded: &[],
        spawn_at_boot: &[],
        sin_eater_talk_beat: |_, _| {},
        sprigant_trap: |_, _| {},
        trex_attack: |_, _, _| {},
        four_sepulchers_victim_flee: |_, _| {},
        four_sepulchers_remove_petrify: |_, _| {},
        baby_pet_heal_tick: |_, _| {},
        on_pet_summoned: |_, _| {},
        is_sin_eater: |_, _| false,
        on_pet_death: |_, _| {},
        on_summon_talk: |_, _| {},
        on_npc_attacked: |_, _| {},
        on_player_killed: |_, _, _| {},
        apply_war: |_, _, mask| mask,
        on_battlefield_at_war: |_, _| false,
        weekly_boss_returns_in: |_, _| None,
        weekly_boss_reset: |_, _| {},
        helios_reset: |_| {},
        kelbim_reset: |_, _| {},
        beleth_reset: |_| {},
        trasken_admin_respawn: |_| "",
        trasken_admin_abort: |_| "",
        on_siege_start: |_, _| {},
        on_siege_finish: |_, _| {},
        zone_energy: |_, _| None,
        sod_state: |_| 0,
        admin_gracia_seeds: |_, _, _, _| {},
        who_spawns: |_, _, npc_id| npc_id,
        may_stand: |_, _| true,
        player_create_listeners: &[],
        long_time_event_started: |_, _| {},
        on_faction_call: |_, _, _, _| false,
    };
}
