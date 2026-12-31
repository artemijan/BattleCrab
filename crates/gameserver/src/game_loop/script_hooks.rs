//! The engine's calls into individual scripts, as a table of plain `fn`
//! pointers.
//!
//! Most script work reaches a script through the [`QuestScript`] registry
//! (talk, kill, spawn, timer and zone events, keyed by NPC id). What is left
//! are the places where Java's core calls one named script directly, or where
//! a script's `ON_*` listener has to run at one exact point of an engine
//! routine (a pet's summon, a hit on an NPC, a zone mask): those go through
//! this table. `scripts::hooks::HOOKS` fills it, and `scripts::install` hands
//! it to the world (which starts with [`ScriptHooks::NONE`]), so `game_loop`
//! never names `crate::scripts` and the scripts can later become their own
//! crate.
//!
//! A field is called as `(world.script_hooks.field)(world, ..)`: one indirect
//! call, no allocation, no boxing.
//!
//! [`QuestScript`]: crate::game_loop::quests::QuestScript

use crate::game_loop::world::World;

/// One script's `ON_PLAYER_CREATE` listener: the character variables it seeds
/// for a new character of this race ordinal.
pub(crate) type PlayerCreateListener = fn(race: i32) -> Vec<(String, String)>;

pub(crate) struct ScriptHooks {
    // --- Boot ---
    /// The scripts whose boot reads `global_variables`, once that table has
    /// loaded (`DbEvent::GlobalVariablesLoaded`).
    pub on_global_vars_loaded: &'static [fn(&mut World)],
    /// The area scripts' boot spawns (`npc::area::spawn_at_boot`).
    pub spawn_at_boot: &'static [fn(&mut World)],

    // --- Scheduled tasks ---
    /// `ScheduledTask::SinEaterTalk`.
    pub sin_eater_talk_beat: fn(&mut World, i32),
    /// `ScheduledTask::SprigantTrap`.
    pub sprigant_trap: fn(&mut World, i32),
    /// `ScheduledTask::TrexAttack { trex_oid, player_oid }`.
    pub trex_attack: fn(&mut World, i32, i32),
    /// `ScheduledTask::FsVictimFlee`.
    pub four_sepulchers_victim_flee: fn(&mut World, i32),
    /// `ScheduledTask::FsRemovePetrify`.
    pub four_sepulchers_remove_petrify: fn(&mut World, i32),
    /// `ScheduledTask::BabyPetHealTick`.
    pub baby_pet_heal_tick: fn(&mut World, i32),

    // --- Servitors ---
    /// A pet was summoned (`ON_SUMMON_SPAWN` of the Sin Eater and the baby
    /// pets), before the quest registry's `notify_summon_spawn`.
    pub on_pet_summoned: fn(&mut World, i32),
    /// Whether this pet is the Sin Eater (`SinEaterXpRate`).
    pub is_sin_eater: fn(&World, i32) -> bool,
    /// A pet died (`SinEater`'s `ON_CREATURE_DEATH` bark).
    pub on_pet_death: fn(&mut World, i32),
    /// The owner clicked his own summon (`SinEater.onSummonTalk`).
    pub on_summon_talk: fn(&mut World, i32),
    /// An NPC was hit (`SinEater`'s `ON_CREATURE_ATTACKED` bark).
    pub on_npc_attacked: fn(&mut World, i32),

    // --- Gainak's siege ---
    /// A player killed a player (`killer`, `victim`).
    pub on_player_killed: fn(&mut World, i32, i32),
    /// The zone mask at a position, as Gainak's war changes it.
    pub apply_war: fn(&World, (i32, i32, i32), u8) -> u8,
    /// Whether the object stands on Gainak's battlefield while at war.
    pub on_battlefield_at_war: fn(&World, i32) -> bool,

    // --- Grand bosses ---
    /// Until a weekly boss may be challenged again, in ms (`boss`, `now`);
    /// `None` for any other boss.
    pub weekly_boss_returns_in: fn(i32, i64) -> Option<i64>,
    /// A weekly boss's lair reopens.
    pub weekly_boss_reset: fn(&mut World, i32),
    pub helios_reset: fn(&mut World),
    /// Kelbim's castle reopens; `true` when by his timer (the earth quakes).
    pub kelbim_reset: fn(&mut World, bool),
    pub beleth_reset: fn(&mut World),
    /// `//grandboss_respawn 29197`: the GM's answer.
    pub trasken_admin_respawn: fn(&mut World) -> &'static str,
    /// `//grandboss_abort 29197`: the GM's answer.
    pub trasken_admin_abort: fn(&mut World) -> &'static str,

    // --- Everything else ---
    /// `ON_CASTLE_SIEGE_START` (`castle_id`).
    pub on_siege_start: fn(&mut World, i32),
    /// `ON_CASTLE_SIEGE_FINISH` (`castle_id`).
    pub on_siege_finish: fn(&mut World, i32),
    /// The Seed of Annihilation's energy cast by an effect zone with no skills
    /// of its own (`zone_id`).
    pub zone_energy: fn(&World, i32) -> Option<(i32, i32)>,
    /// The Seed of Destruction's state (`RequestSeedPhase`).
    pub sod_state: fn(&World) -> i32,
    /// `//gracia_seeds`, `//kill_tiat` and `//set_sodstate`.
    pub admin_gracia_seeds: fn(&mut World, u32, &str, &[&str]),
    /// Which NPC a spawn group places (`group` name, template `npc_id`).
    pub who_spawns: fn(&World, Option<&str>, i32) -> i32,
    /// Whether a non-day/night spawn template (by name) may respawn now.
    pub may_stand: fn(&World, Option<&str>) -> bool,
    /// The scripts' `ON_PLAYER_CREATE` listeners, in order.
    pub player_create_listeners: &'static [PlayerCreateListener],
    /// A long-time event's script started (by its script name).
    pub long_time_event_started: fn(&mut World, &str),
    /// The scripted half of a faction call (`recruit_id`, `recruit_oid`,
    /// `attacker_oid`); `true` when it answered the call in full.
    pub on_faction_call: fn(&mut World, i32, i32, i32) -> bool,
}

impl ScriptHooks {
    /// The table of a world without scripts ([`World::new`], until
    /// `scripts::install` replaces it): every hook does nothing, and the
    /// questions get the answer the engine would give with no script there
    /// (the spawn's own NPC, the zone's own mask, no weekly boss, …).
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
