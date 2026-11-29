//! Port of `instances/TimedHunting/TimedHunting.java` — the instanced timed
//! hunting zones the window's `ENTER` reaches: the solo ones by
//! `enterInstance`, and in the Transcendent Instance Zone (229) the random
//! manager, the transcendent skills, the waves, the keepers and their
//! rewards.
//!
//! Java's `ThreadPool` tasks are script timers here, keyed by the instance
//! and a per-`startEvent` sequence so that a re-entry's second set runs
//! beside the first, as Java's does. A spawn task outliving its instance
//! is cancelled instead of spinning on an empty world.
//!
//! Java quirks kept:
//! - Re-entering any instance but the Training Zone replaces the skills and
//!   runs `startEvent` again; the Ironheart Fortress (1032) has no duration,
//!   so its remaining time is 0 and the instance is finished at once.
//! - The leave hook is registered for 229 only, so Ironheart's skills stay
//!   transcendent after leaving.
//! - Leaving clears `TimedHuntingTaskFinished`, so a re-entry after the
//!   waves ended starts them again.
//! - A shared zone (Kelbim's Fortress, the Pagan Temple) takes the player
//!   straight to the zone's entrance in the template's world, with no
//!   instance conditions.

use crate::enums::Race;
use crate::game_loop::character::class_change::{ClassKind, class_kind};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::skills::{abnormal, replace};
use crate::model::components::player::LAST_HUNTING_ZONE_ID;

const KATE: i32 = 34120;
const DEBBIE: i32 = 34126;
/// Kate, Deekhin, Bunch, Ayan, Joon, Panji, Debbie.
const MANAGERS: &[i32] = &[34120, 34121, 34122, 34123, 34124, 34125, 34126];
const GUARDIANS: &[i32] = &[22292, 22331, 22332, 22333, 22334, 22335, 22424];

const BUFF: i32 = 45197;
const BUFF_FOR_KAMAEL: i32 = 45198;
const BUFF_FOR_WARG: i32 = 52050;
const WARG_ANCIENT_POWER: i32 = 88460;

const SPIRIT_ORE_ID: i32 = 3031;
const SOULSHOT_TICKET_ID: i32 = 90907;
const SAYHAS_COOKIE_ID: i32 = 93274;

const MANAGER_SPAWN_LOCATION: (i32, i32, i32, i32) = (-86105, -113905, -10614, 41760);
/// `ZONE_EFFECTS`: `TRANSCEDENT_GIRAN` to `TRANSCEDENT_SKY_TOWER`, the
/// `ExChangeClientEffectInfo(0, 0, value)` backdrops.
const ZONE_EFFECTS: std::ops::RangeInclusive<i32> = 2..=10;

const TRANSCENDENT_TEMPLATE: i32 = 229;
const TRAINING_ZONE_TEMPLATE: i32 = 228;
const TEMPLATES: &[i32] = &[TRANSCENDENT_TEMPLATE];

/// `NpcStringId.TIME_LEFT`.
const TIME_LEFT: i32 = 1811302;
/// `ExShowScreenMessage.TOP_CENTER`.
const TOP_CENTER: i32 = 2;

/// `KeeperType` in ordinal order: the title each keeper wears. The
/// instance's `KeeperType` parameter holds the ordinal plus one.
const KEEPER_TITLES: [i32; 4] = [
    1804387, // SPIRIT_ORE: Enhanced with Spirit Ore
    1804388, // SOULSHOT: Enhanced with Spirit
    1804389, // GRACE: Enhanced with Grace
    1804390, // SUPPLY: Enhanced with Supplies
];
const KEEPER_TYPE: &str = "KeeperType";
const TASK_FINISHED: &str = "TimedHuntingTaskFinished";
const PLAYER_ENTER: &str = "PlayerEnter";
const PLAYER_IS_OUT: &str = "PlayerIsOut";
/// Not a Java parameter: numbers each `startEvent`'s tasks.
const TASK_SEQ: &str = "TimedHuntingTaskSeq";

/// `SKILL_REPLACEMENTS`: normal skill → its transcendent version.
const SKILL_REPLACEMENTS: &[(i32, i32)] = &[
    (3, 45199),     // Power Strike
    (16, 45200),    // Mortal Blow
    (56, 45201),    // Power Shot
    (29, 45202),    // Iron Punch
    (261, 45204),   // Triple Slash
    (19, 45205),    // Double Shot
    (190, 45206),   // Fatal Strike
    (263, 45207),   // Deadly Blow
    (280, 45208),   // Burning Fist
    (284, 45209),   // Hurricane Assault
    (343, 45210),   // Lethal Shot
    (344, 45211),   // Lethal Blow
    (400, 45212),   // Aqua Strike
    (401, 45213),   // Abyss Strike
    (984, 45215),   // Shield Strike
    (1632, 45216),  // Deadly Strike
    (45187, 45217), // Guard Crush
    (1230, 45218),  // Prominence
    (1235, 45219),  // Hydro Blast
    (1239, 45220),  // Hurricane
    (1220, 45221),  // Blaze
    (1175, 45222),  // Aqua Swirl
    (1178, 45223),  // Twister
    (1028, 45224),  // Might of Heaven
    (1245, 45225),  // Steal Essence
    (45155, 45227), // Soul Impulse
    (45161, 45228), // Soul Piercing
    (45163, 45229), // Soul Spark
    (45168, 45230), // Twin Shot
    (1148, 45231),  // Death Spike
    (1031, 45261),  // Divine Strike
    (45241, 45262), // Divine Beam
    (1090, 45265),  // Life Drain
    (777, 45266),   // Demolition Impact
    (45249, 45267), // Earth Tremor
    (348, 45268),   // Spoil Crush
    (45303, 45360), // Wipeout
    (36, 45386),    // Vortex
    (45402, 45397), // Frantic Pace
    (47011, 47015), // Freezing Wound
    (47002, 47095), // Dual Blow
    (47005, 47095), // Triple Blow
    (47279, 47434), // Knight's Assault
    (45377, 47435), // Ethereal Strike
    (45378, 47436), // Flame Explosion
    (45379, 47437), // Water Explosion
    (45380, 47438), // Thunder Explosion
    (45381, 47439), // Void Explosion
    (45301, 47470), // Punishment
    (47801, 47891), // Piercing
    (47802, 47892), // Amazing Piercing
    (47805, 47893), // Wild Scratch
    (47806, 47893), // Shadow Scratch
    (921, 47998),   // Spike Thrust
    (87006, 87018), // Fatal Crush
    (87301, 87316), // Blow
    (87310, 87316), // Enhanced Blow
    (87801, 87831), // Sacral Strike
    (87701, 87776), // Fire Sphere
    (87702, 87777), // Ice Sphere
    (87705, 87778), // Bright Dance
    (87951, 87831), // Noblesse Sacral Strike
    (87954, 87834), // Noblesse Purify
];

/// `showSkillMessage`'s class → `NpcStringId` switch.
fn skill_message(class_id: i32) -> Option<i32> {
    Some(match class_id {
        2 => 1803808,   // GLADIATOR
        3 => 1803809,   // WARLORD
        5 => 1803810,   // PALADIN
        6 => 1803811,   // DARK_AVENGER
        8 => 1803812,   // TREASURE_HUNTER
        9 => 1803813,   // HAWKEYE
        12 => 1803814,  // SORCERER
        13 => 1803815,  // NECROMANCER
        14 => 1803816,  // WARLOCK
        16 => 1803817,  // BISHOP
        17 => 1803818,  // PROPHET
        20 => 1803819,  // TEMPLE_KNIGHT
        21 => 1803820,  // SWORDSINGER
        23 => 1803821,  // PLAINS_WALKER
        24 => 1803822,  // SILVER_RANGER
        27 => 1803823,  // SPELLSINGER
        28 => 1803824,  // ELEMENTAL_SUMMONER
        30 => 1803825,  // ELDER
        33 => 1803826,  // SHILLIEN_KNIGHT
        34 => 1803827,  // BLADEDANCER
        36 => 1803828,  // ABYSS_WALKER
        37 => 1803829,  // PHANTOM_RANGER
        40 => 1803830,  // SPELLHOWLER
        41 => 1803831,  // PHANTOM_SUMMONER
        43 => 1803832,  // SHILLIEN_ELDER
        46 => 1803833,  // DESTROYER
        48 => 1803834,  // TYRANT
        51 => 1803835,  // OVERLORD
        52 => 1803836,  // WARCRYER
        55 => 1803837,  // BOUNTY_HUNTER
        57 => 1803838,  // WARSMITH
        127 => 1803839, // BERSERKER
        130 => 1803840, // SOUL_RANGER
        194 => 1803841, // SOUL_BREAKER
        88 => 1803842,  // DUELIST
        89 => 1803843,  // DREADNOUGHT
        90 => 1803844,  // PHOENIX_KNIGHT
        91 => 1803845,  // HELL_KNIGHT
        93 => 1803846,  // ADVENTURER
        92 => 1803847,  // SAGITTARIUS
        94 => 1803848,  // ARCHMAGE
        95 => 1803849,  // SOULTAKER
        96 => 1803850,  // ARCANA_LORD
        97 => 1803851,  // CARDINAL
        98 => 1803852,  // HIEROPHANT
        99 => 1803853,  // EVA_TEMPLAR
        100 => 1803854, // SWORD_MUSE
        101 => 1803855, // WIND_RIDER
        102 => 1803856, // MOONLIGHT_SENTINEL
        103 => 1803857, // MYSTIC_MUSE
        104 => 1803858, // ELEMENTAL_MASTER
        105 => 1803859, // EVA_SAINT
        106 => 1803860, // SHILLIEN_TEMPLAR
        107 => 1803861, // SPECTRAL_DANCER
        108 => 1803862, // GHOST_HUNTER
        109 => 1803863, // GHOST_SENTINEL
        110 => 1803864, // STORM_SCREAMER
        111 => 1803865, // SPECTRAL_MASTER
        112 => 1803866, // SHILLIEN_SAINT
        113 => 1803867, // TITAN
        114 => 1803868, // GRAND_KHAVATARI
        115 => 1803869, // DOMINATOR
        116 => 1803870, // DOOMCRYER
        117 => 1803871, // FORTUNE_SEEKER
        118 => 1803872, // MAESTRO
        131 => 1803873, // DOOMBRINGER
        134 => 1803874, // TRICKSTER
        195 => 1803875, // SOUL_HOUND
        198 => 1804014, // DEATH_MESSENGER_HUMAN
        202 => 1804014, // DEATH_MESSENGER_ELF
        206 => 1804014, // DEATH_MESSENGER_DARK_ELF
        199 => 1804015, // DEATH_KIGHT_HUMAN
        203 => 1804015, // DEATH_KIGHT_ELF
        207 => 1804015, // DEATH_KIGHT_DARK_ELF
        210 => 1804147, // WIND_SNIPER
        211 => 1804148, // STORM_BLASTER
        219 => 1804507, // DRAGOON
        220 => 1804508, // VANGUARD_RIDER
        227 => 1805038, // ASSASSIN_FEMALE_2
        223 => 1805038, // ASSASSIN_MALE_2
        228 => 1805039, // ASSASSIN_FEMALE_3
        224 => 1805039, // ASSASSIN_MALE_3
        238 => 1805333, // ELEMENT_WEAVER_2
        239 => 1805334, // ELEMENT_WEAVER_3
        242 => 1805337, // DIVINE_TEMPLAR_2
        243 => 1805338, // DIVINE_TEMPLAR_3
        249 => 1805755, // WARG_2
        250 => 1805756, // WARG_3
        _ => return None,
    })
}

pub struct TimedHunting;

/// Java `Rnd.nextBoolean()`.
fn random_bool(ctx: &QuestCtx) -> bool {
    ctx.world.roll(2) == 0
}

/// `SKILL_REPLACEMENTS`'s pairs in the `HashMap`'s iteration order.
fn replacements() -> Vec<(i32, i32)> {
    crate::data::pet_data::java_hash_order(SKILL_REPLACEMENTS.iter().map(|&(n, _)| n).collect())
        .into_iter()
        .filter_map(|n| SKILL_REPLACEMENTS.iter().copied().find(|&(k, _)| k == n))
        .collect()
}

/// The instance id and sequence a task timer's event carries.
fn task_args(event: &str) -> Option<(i32, i64)> {
    let mut parts = event.split(' ').skip(1);
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

impl TimedHunting {
    /// `TimedHunting.onEnter(player, instance, firstEnter)`, past the
    /// teleport `enterInstance` already made.
    fn on_enter(&self, ctx: &mut QuestCtx, instance_id: i32, first_enter: bool) {
        ctx.set_instance_param(instance_id, PLAYER_IS_OUT, 0);
        let template = ctx.instance_template(instance_id);
        if !first_enter {
            if template != TRAINING_ZONE_TEMPLATE {
                replace_normal_skills(ctx, instance_id);
                start_event(ctx, instance_id);
            }
        } else if template == TRANSCENDENT_TEMPLATE {
            let npc_id = KATE + ctx.world.roll(DEBBIE - KATE + 1);
            ctx.spawn_in_instance(instance_id, npc_id, MANAGER_SPAWN_LOCATION);
        }
    }
}

/// `replaceNormalSkills`: each known normal skill gives way to its
/// transcendent version at the known level. `instance_id` is the player's
/// instance, which Java's teleport has already set.
fn replace_normal_skills(ctx: &mut QuestCtx, instance_id: i32) {
    if ctx.instance_template(instance_id) == TRAINING_ZONE_TEMPLATE {
        return;
    }
    let player = ctx.player;
    for (normal, transcendent) in replacements() {
        replace::replace_known(ctx.world, player, normal, transcendent);
    }
}

/// `getReplacedSkillNames`: the known transcendent skills, comma separated,
/// with a full stop after two or more.
fn replaced_skill_names(ctx: &QuestCtx) -> String {
    let names: Vec<String> = replacements()
        .into_iter()
        .filter_map(|(_, transcendent)| {
            let level = replace::known_level(ctx.world, ctx.player, transcendent)?;
            Some(
                ctx.world
                    .data
                    .skill_data
                    .get(transcendent, level)
                    .map(|s| s.name.clone())
                    .unwrap_or_default(),
            )
        })
        .collect();
    let mut out = names.join(", ");
    if names.len() > 1 {
        out.push('.');
    }
    out
}

/// `startEvent`: the timer, the class's skill banner, the waves from 10 s
/// every 5 s, their end 30 s before the instance's, and the finish, in the
/// player's instance `instance_id`.
fn start_event(ctx: &mut QuestCtx, instance_id: i32) {
    if ctx.instance_param(instance_id, TASK_FINISHED) != 0 {
        return;
    }
    let seq = ctx.instance_param(instance_id, TASK_SEQ) + 1;
    ctx.set_instance_param(instance_id, TASK_SEQ, seq);
    let remaining =
        crate::game_loop::space::instances::remaining_ms(ctx.world, instance_id).max(0) as u64;
    let player = ctx.player;
    if remaining > 0 {
        ctx.send_ui_event(
            false,
            false,
            (remaining / 1000).min(600) as i32,
            0,
            TIME_LEFT,
        );
        if let Some(npc_string) = skill_message(ctx.player_class_id()) {
            ctx.send_screen_message_npc_string(npc_string, TOP_CENTER, 5000);
        }
        ctx.add_timer(
            &format!("spawn_start {instance_id} {seq}"),
            10_000,
            0,
            player,
        );
        ctx.add_timer(
            &format!("task_end {instance_id} {seq}"),
            remaining.saturating_sub(30_000),
            0,
            player,
        );
    }
    ctx.add_timer(
        &format!("finish_instance {instance_id} {seq}"),
        remaining,
        0,
        0,
    );
}

/// One beat of the spawn task: a wave once only the manager is left.
fn spawn_tick(ctx: &mut QuestCtx, instance_id: i32) {
    if ctx.instance_param(instance_id, PLAYER_IS_OUT) != 0
        || ctx.instance_all_alive_npcs(instance_id).len() != 1
    {
        return;
    }
    if ctx.world.roll(5) == 0 {
        spawn_wave(ctx, "treasures");
    } else {
        if ctx.world.roll(3) == 0 {
            spawn_wave(ctx, "treasures");
        }
        if ctx.world.roll(7) == 0 {
            spawn_guardian(ctx);
        }
        spawn_wave(ctx, "monsters");
    }
}

/// The player's instance's `kind` group: by level band in 229, the plain
/// name elsewhere.
fn spawn_kind(ctx: &mut QuestCtx, kind: &str) -> Vec<i32> {
    let instance_id = ctx.player_instance();
    if instance_id == 0 {
        return Vec::new();
    }
    let group = if ctx.instance_template(instance_id) == TRANSCENDENT_TEMPLATE {
        let band = match ctx.player_level() {
            ..50 => "40_49",
            50..60 => "50_59",
            60..70 => "60_69",
            70..80 => "70_79",
            80..85 => "80_84",
            85..90 => "85_89",
            _ => "90_99",
        };
        format!("{kind}_{band}")
    } else {
        kind.to_string()
    };
    ctx.spawn_instance_group(instance_id, &group)
}

/// `setGlobalAggro(0)`, `addDamageHate(player, 0, 9999)` and the attack
/// intention.
fn attack_player(ctx: &mut QuestCtx, npc: i32) {
    if ctx.npc_is_attackable_class(npc) {
        let player = ctx.player;
        ctx.seed_npc_attack(npc, player);
    }
}

/// `spawnMonsters` / `spawnTreasures`.
fn spawn_wave(ctx: &mut QuestCtx, kind: &str) {
    for npc in spawn_kind(ctx, kind) {
        attack_player(ctx, npc);
    }
}

/// `spawnGuardian`: the group's first NPC becomes a keeper of a random
/// type and goes for the player.
fn spawn_guardian(ctx: &mut QuestCtx) {
    let npcs = spawn_kind(ctx, "guardian");
    let Some(&guardian) = npcs.first() else {
        return;
    };
    let ordinal = ctx.world.roll(KEEPER_TITLES.len() as i32);
    let instance_id = ctx.player_instance();
    ctx.set_instance_param(instance_id, KEEPER_TYPE, i64::from(ordinal) + 1);
    if let Some(n) = ctx
        .world
        .objects
        .get_component_mut::<crate::model::npc::Npc>(&guardian)
    {
        n.title_string = Some(KEEPER_TITLES[ordinal as usize]);
    }
    ctx.npc_broadcast_info(guardian);
    attack_player(ctx, guardian);
}

/// `giveGuardianReward`: each keeper type pays once per instance.
fn give_guardian_reward(ctx: &mut QuestCtx, ordinal: i64) {
    let instance_id = ctx.player_instance();
    if instance_id == 0 {
        return;
    }
    let key = format!("GuardianReward_{ordinal}");
    if ctx.instance_param(instance_id, &key) != 0 {
        return;
    }
    match ordinal {
        0 => {
            let count = if random_bool(ctx) {
                if random_bool(ctx) { 3000 } else { 2000 }
            } else {
                1500
            };
            ctx.give_items(SPIRIT_ORE_ID, count);
        }
        1 => {
            let count = if random_bool(ctx) {
                if random_bool(ctx) { 50 } else { 35 }
            } else {
                30
            };
            ctx.give_items(SOULSHOT_TICKET_ID, count);
        }
        2 => {
            let count = if random_bool(ctx) {
                if random_bool(ctx) { 300 } else { 230 }
            } else {
                180
            };
            ctx.give_items(SAYHAS_COOKIE_ID, count);
        }
        _ => {
            ctx.give_items(SPIRIT_ORE_ID, 650);
            ctx.give_items(SOULSHOT_TICKET_ID, 12);
            ctx.give_items(SAYHAS_COOKIE_ID, 75);
        }
    }
    ctx.set_instance_param(instance_id, &key, 1);
}

/// The manager's buff for the player's race or class, unless it is on.
fn cast_buff(ctx: &mut QuestCtx) {
    let (npc, player) = (ctx.npc, ctx.player);
    let affected = |ctx: &QuestCtx, id| abnormal::has_buff(ctx.world, player, id);
    let (skill, level) =
        if crate::game_loop::helpers::player_race(ctx.world, player) == Some(Race::Kamael) {
            (BUFF_FOR_KAMAEL, 1)
        } else if class_kind(ctx.world, player) == Some(ClassKind::Warg) {
            (
                BUFF_FOR_WARG,
                if affected(ctx, WARG_ANCIENT_POWER) {
                    2
                } else {
                    1
                },
            )
        } else {
            (BUFF, 1)
        };
    if !affected(ctx, skill) {
        ctx.npc_cast(npc, player, skill, level);
    }
}

impl QuestScript for TimedHunting {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "TimedHunting"
    }
    fn html_dir(&self) -> &'static str {
        "instances/TimedHunting"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        MANAGERS
    }
    fn kill_npcs(&self) -> &[i32] {
        GUARDIANS
    }
    fn instance_template_ids(&self) -> &[i32] {
        TEMPLATES
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event.starts_with("ENTER") {
            let zone_id: i32 = event.split(' ').nth(1)?.parse().ok()?;
            let zone = ctx.world.data.timed_hunting_zones.get(zone_id).cloned()?;
            if zone.solo_instance {
                let existing = ctx.world.instances.allowed_instance_of(ctx.player);
                if let Some(instance_id) = ctx.enter_instance(zone.instance_id) {
                    self.on_enter(ctx, instance_id, existing.is_none());
                }
            } else {
                // The shared zones: the first live world of the template (the
                // manager's permanent one), or a new one, at the zone's
                // entrance.
                let live = ctx
                    .world
                    .instances
                    .iter()
                    .filter(|(_, i)| i.template_id == zone.instance_id)
                    .map(|(id, _)| id)
                    .min();
                let player = ctx.player;
                let instance_id = match live {
                    Some(id) => Some(id),
                    None => crate::game_loop::space::instances::create_from_template(
                        ctx.world,
                        zone.instance_id,
                        player,
                    ),
                };
                if let Some(instance_id) = instance_id {
                    crate::game_loop::space::instances::enter_at(
                        ctx.world,
                        player,
                        instance_id,
                        Some(zone.enter_location),
                    );
                }
            }
        } else if event.starts_with("FINISH") {
            let instance_id = ctx.player_instance();
            if TEMPLATES.contains(&ctx.instance_template(instance_id)) {
                crate::game_loop::space::instances::set_reenter_time(ctx.world, instance_id);
                crate::game_loop::space::instances::destroy(ctx.world, instance_id);
            }
        }
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let Some((instance_id, seq)) = task_args(event) else {
            return;
        };
        let player = ctx.player;
        if event.starts_with("spawn_start") {
            spawn_tick(ctx, instance_id);
            ctx.add_repeating_timer(&format!("spawn_tick {instance_id} {seq}"), 5000, 0, player);
        } else if event.starts_with("spawn_tick") {
            if ctx.world.instances.get(instance_id).is_none() {
                ctx.cancel_timer(event, 0, player);
                return;
            }
            spawn_tick(ctx, instance_id);
        } else if event.starts_with("task_end") {
            let npcs = ctx
                .world
                .instances
                .get(instance_id)
                .map(|i| i.npcs.clone())
                .unwrap_or_default();
            for npc in npcs {
                if ctx.npc_is_attackable_class(npc) {
                    ctx.delete_npc_of(npc);
                }
            }
            ctx.set_instance_param(instance_id, TASK_FINISHED, 1);
            ctx.cancel_timer(&format!("spawn_start {instance_id} {seq}"), 0, player);
            ctx.cancel_timer(&format!("spawn_tick {instance_id} {seq}"), 0, player);
        } else if event.starts_with("finish_instance") {
            let delay = ctx.world.cfg.general.instance_finish_time_min;
            ctx.finish_instance(instance_id, delay);
        }
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        // Java's `world` is never null here: the managers live in 229 only.
        let instance_id = ctx.player_instance();
        if instance_id == 0 {
            return None;
        }
        if ctx.instance_param(instance_id, TASK_FINISHED) != 0 {
            return Some(format!("{}-finished.html", ctx.npc_id));
        }
        if ctx.instance_param(instance_id, PLAYER_ENTER) == 0 {
            ctx.set_instance_param(instance_id, PLAYER_ENTER, 1);
            crate::game_loop::space::instances::set_duration(ctx.world, instance_id, 10);
            let effect = *ZONE_EFFECTS.start() + ctx.world.roll(ZONE_EFFECTS.count() as i32);
            ctx.send_client_effect_info(0, 0, effect);
            replace_normal_skills(ctx, instance_id);
            start_event(ctx, instance_id);
        }
        cast_buff(ctx);
        let class_name = ctx
            .world
            .data
            .class_list
            .name(ctx.player_class_id())
            .unwrap_or_default()
            .to_string();
        let skills = replaced_skill_names(ctx);
        Some(
            ctx.get_htm(&format!("{}.html", ctx.npc_id))
                .replace("%playerClass%", &class_name)
                .replace("%replacedSkill%", &skills),
        )
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let instance_id = ctx.npc_instance();
        if instance_id == 0 {
            return;
        }
        let keeper = ctx.instance_param(instance_id, KEEPER_TYPE);
        if keeper == 0 {
            return;
        }
        give_guardian_reward(ctx, keeper - 1);
    }

    fn on_instance_leave(&self, ctx: &mut QuestCtx, instance_id: i32) {
        if ctx.instance_param(instance_id, TASK_FINISHED) != 0 {
            ctx.set_instance_param(instance_id, TASK_FINISHED, 0);
        }
        ctx.send_ui_event(true, false, 600, 0, TIME_LEFT);
        let player = ctx.player;
        let zone =
            crate::game_loop::helpers::player_var_int(ctx.world, player, LAST_HUNTING_ZONE_ID, 0);
        ctx.send_timed_hunting_zone_exit(zone);
        crate::game_loop::skills::effects::expire_buffs_where(ctx.world, player, |_, b| {
            [BUFF, BUFF_FOR_KAMAEL, BUFF_FOR_WARG].contains(&b.skill_id)
        });
        ctx.set_instance_param(instance_id, PLAYER_IS_OUT, 1);
        for (normal, transcendent) in replacements() {
            replace::restore_known(ctx.world, player, normal, transcendent);
        }
    }
}
