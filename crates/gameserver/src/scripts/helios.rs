//! Emperor Helios on his throne above the Superion Fortress, and Kekropus who
//! opens the way — port of `dist/game/data/scripts/ai/bosses/Helios/` and
//! `ai/areas/Giran/Kekropus/`, a grand boss of the open world. He is fought in
//! three forms: with his escort; with the two lightning spears, their watchmen
//! and the siege cannon Leopold; and with the Kamael Origins and, from half his
//! health, the Pranarach shield, which only the Particle Dissolver takes away.
//!
//! F240. What a fight had behind it was never forgotten, so the next one had no
//! announcement, no rage, no spears, no cannon, no Origins and no shield until
//! the server was started anew. The five hours a raid has hung on his first
//! form and ended with it: a raid beaten by the second or third kept the throne
//! shut for good. Leopold fired twice as often at the third form as at the
//! second, the first of the two fires never to end, and also after it was
//! destroyed. A spear was still announced once its watchman had fallen. The
//! spears and the cannon chose the dead too, and wandered off, silent while they
//! did. A form that did not die by a
//! player's hand was followed by nothing.

use crate::game_loop::grand_boss;
use crate::game_loop::helpers::{instance_of, is_dead};
use crate::game_loop::npc::bosses::boss_threat;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::zones::{broadcast_to_zone, players_in_zone};
use crate::model::components::combat::Casting;
use crate::network::server_packets as sp;
use crate::world::World;

/// The last of his forms, the one whose death counts.
pub const HELIOS: i32 = 29305;
const FIRST_FORM: i32 = 29303;
const SECOND_FORM: i32 = 29304;
const LEOPOLD: i32 = 29306;
const RED_LIGHTNING: i32 = 29307;
const BLUE_LIGHTNING: i32 = 29308;
const LEOPOLD_ORIGIN: i32 = 29309;
const ENUMA_ELISH_ORIGIN: i32 = 29310;
const TEMPLAR_COLONEL: i32 = 29311;
const SHARPSHOOTER: i32 = 29312;
const ARCHMAGE: i32 = 29313;
const GATEKEEPER: i32 = 29314;
const MIMILLION: i32 = 29315;
const MIMILLUS: i32 = 29316;
const KEKROPUS: i32 = 34222;

const FORMS: [i32; 3] = [FIRST_FORM, SECOND_FORM, HELIOS];
/// Five of each come with the first form, and again with the second.
const ESCORT: [i32; 4] = [TEMPLAR_COLONEL, SHARPSHOOTER, ARCHMAGE, GATEKEEPER];
const ESCORT_OF_EACH: usize = 5;
/// Everything the fight brings: what its end takes away.
const COURT: [i32; 14] = [
    FIRST_FORM,
    SECOND_FORM,
    HELIOS,
    LEOPOLD,
    RED_LIGHTNING,
    BLUE_LIGHTNING,
    LEOPOLD_ORIGIN,
    ENUMA_ELISH_ORIGIN,
    TEMPLAR_COLONEL,
    SHARPSHOOTER,
    ARCHMAGE,
    GATEKEEPER,
    MIMILLION,
    MIMILLUS,
];

/// `Helios_Zone`.
pub const THRONE: i32 = 210_109;
const HELIOS_PLACE: (i32, i32, i32, i32) = (92_771, 161_909, 3494, 38_329);
const BLUE_LIGHTNING_PLACE: (i32, i32, i32, i32) = (93_208, 161_269, 3489, 0);
const RED_LIGHTNING_PLACE: (i32, i32, i32, i32) = (92_348, 162_558, 3489, 0);
const MIMILLION_PLACE: (i32, i32, i32, i32) = (92_465, 162_465, 3487, 0);
const MIMILLUS_PLACE: (i32, i32, i32, i32) = (93_174, 161_394, 3487, 0);
const LEOPOLD_PLACE: (i32, i32, i32, i32) = (93_531, 162_415, 3487, 0);
const LEOPOLD_ORIGIN_PLACE: (i32, i32, i32, i32) = (92_601, 162_196, 3464, 0);
const ENUMA_ELISH_ORIGIN_PLACE: (i32, i32, i32, i32) = (92_957, 161_640, 3485, 0);
/// Both on the Superion; from there one flies on to the throne.
const SUPERION: (i32, i32, i32) = (79_827, 152_588, 2304);
const RAID_ENTRANCE: (i32, i32, i32) = (79_313, 153_617, 2307);

const AUDIENCE: (i32, i32) = (16613, 1);
const RED_SPEAR: (i32, i32) = (16617, 1);
const BLUE_SPEAR: (i32, i32) = (16618, 1);
const PRANARACH: (i32, i32) = (16624, 1);
const RAGE: i32 = 16625;

/// Blows, each with the chance that it is this one if none before it was.
type Blows = &'static [(i32, i32)];
const FIRST_FORM_BLOWS: Blows = &[
    (16610, 30),  // Grand Plasma
    (16611, 50),  // Throne of Agony
    (16609, 100), // Plasma
];
const SECOND_FORM_BLOWS: Blows = &[
    (16612, 30),  // Emperor Helios' Authority
    (16614, 50),  // Plasma Pressure
    (16615, 100), // Plasma Wall
];
const LAST_FORM_BLOWS: Blows = &[
    (16623, 10),  // Lightning of Anger
    (16616, 30),  // Overawing Gaze
    (16622, 50),  // Bionic Bomb
    (16621, 100), // Holy Spike
];
const ARCHMAGE_BLOWS: Blows = &[
    (16686, 50),  // Ultra Plasma Wave
    (16685, 100), // Ultra Plasma Ball
];
/// Leopold's, each with the roll it is below.
const CANNON_FIRE: [(i32, i32); 6] = [
    (16629, 16),  // Bomb
    (16630, 32),  // Plasma Bomb
    (16631, 48),  // Energy Bomb
    (16632, 64),  // Mini Gun
    (16633, 80),  // Spray Shot
    (16634, 100), // Harpoon
];

/// `Movie.SC_HELIOS_TRANS_A` and `_B`.
const TRANSFORMATIONS: [i32; 2] = [121, 122];

/// 2222001 to 2222014: the announcements.
const THE_BATTLE_BEGINS: i32 = 2_222_001;
const HE_GROWS_STRONGER: i32 = 2_222_003;
const LEOPOLD_PREPARES_TO_FIRE: i32 = 2_222_004;
const THE_SPEAR_IS_PREPARED: i32 = 2_222_005;
const THE_ORIGINS_BEGIN_TO_SOAR: i32 = 2_222_006;
const HELIOS_USES_THE_SHIELD: i32 = 2_222_007;
const HELIOS_TAKES_FLIGHT: i32 = 2_222_008;
const THE_RED_SPEAR_VANISHES: i32 = 2_222_009;
const THE_BLUE_SPEAR_VANISHES: i32 = 2_222_010;
const THE_HEROES_ARE_BANISHED: i32 = 2_222_011;
const HELIOS_PICKS_UP_THE_RED_SPEAR: i32 = 2_222_012;
const HELIOS_PICKS_UP_THE_BLUE_SPEAR: i32 = 2_222_013;
const MIMILLION_AND_MIMILLUS_APPEAR: i32 = 2_222_014;

/// `grandboss_data`'s statuses: the raid is on its way, and at it.
const WAITING: i32 = 1;
const FIGHTING: i32 = 2;

const BEGINNING: &str = "beginning";
const TIME_OUT: &str = "resetRaid";
const NEXT_FORM: &str = "NEXT_FORM";
const SPEARS_APPEAR: &str = "spheresSpawn";
const WATCHMEN_APPEAR: &str = "protectorsSpawn";
const LEOPOLD_APPEARS: &str = "leopoldSpawn";
const HOLD_AUDIENCE: &str = "AUDIENCE";
const THROW_BLUE: &str = "BLUE_SPEAR";
const THROW_RED: &str = "RED_SPEAR";
const FIRE: &str = "LEOPOLD";
/// What the fight has going on.
const TASKS: [&str; 10] = [
    BEGINNING,
    TIME_OUT,
    NEXT_FORM,
    SPEARS_APPEAR,
    WATCHMEN_APPEAR,
    LEOPOLD_APPEARS,
    HOLD_AUDIENCE,
    THROW_BLUE,
    THROW_RED,
    FIRE,
];
/// On one NPC: what is left of a form goes; the next blow of him or an
/// archmage.
const VANISH: &str = "VANISH";
const MANAGE_SKILLS: &str = "MANAGE_SKILLS";

const RAID_MS: u64 = 5 * 60 * 60 * 1000;

const SCRIPT: &str = "Helios";

/// The fight at the throne.
#[derive(Debug, Clone, Default)]
pub struct Fight {
    /// Which of [`FORMS`] he has, or is about to take.
    form: usize,
    /// Helios himself, 0 between two forms.
    boss: i32,
    /// What this form has behind it.
    struck: bool,
    origins: bool,
    half: bool,
}

/// Everybody at the throne.
fn raid(world: &World) -> Vec<i32> {
    let mut players = players_in_zone(world, THRONE);
    players.retain(|&p| instance_of(world, p) == 0);
    players
}

fn message(id: i32) -> Vec<u8> {
    sp::ex_show_screen_message_npc_string_effect(id, 2, 10_000, true, &[])
}

fn announce(ctx: &QuestCtx, id: i32) {
    broadcast_to_zone(ctx.world, THRONE, &message(id));
}

/// The raid is on the Superion: he shows himself in a while.
fn begin(ctx: &mut QuestCtx) {
    ctx.world.helios = Some(Fight::default());
    grand_boss::set_status(ctx.world, HELIOS, WAITING);
    let minutes = ctx.world.cfg.grand_boss.helios_wait_minutes.max(0) as u64;
    crate::game_loop::quests::timers::add(
        ctx.world,
        SCRIPT,
        BEGINNING,
        minutes * 60_000,
        0,
        0,
        false,
    );
}

/// What the fight brought goes, and what it had begun ends.
fn clean(world: &mut World, but: i32) {
    for task in TASKS {
        world.script_timers.cancel(SCRIPT, task);
    }
    for npc_id in COURT {
        for oid in world.npcs_with_id(npc_id).to_vec() {
            if oid != but && instance_of(world, oid) == 0 {
                crate::game_loop::npc::delete_me(world, oid);
            }
        }
    }
}

/// No fight, whatever there was of one.
pub fn reset(world: &mut World) {
    clean(world, 0);
    world.helios = None;
}

/// The five hours are over: out with everyone, and he may be challenged again.
fn time_out(world: &mut World) {
    reset(world);
    for player in raid(world) {
        let pick = world.roll(i32::MAX) as usize;
        crate::game_loop::combat::death::teleport_to_town(world, player, pick);
    }
    world.broadcast_to_all_online(&message(THE_HEROES_ARE_BANISHED));
    grand_boss::set_status(world, HELIOS, grand_boss::ALIVE);
}

/// He is on his throne, in the form whose turn it is.
fn appear(ctx: &mut QuestCtx, form: usize) {
    let boss = ctx
        .add_spawn(FORMS[form], HELIOS_PLACE, false, 0, 0)
        .unwrap_or(0);
    ctx.world.helios = Some(Fight {
        form,
        boss,
        ..Default::default()
    });
    if form > 0 {
        announce(ctx, HE_GROWS_STRONGER);
    }
    if form < 2 {
        for npc_id in ESCORT {
            for _ in 0..ESCORT_OF_EACH {
                ctx.add_spawn(npc_id, HELIOS_PLACE, false, 0, 0);
            }
        }
    }
    match form {
        0 => ctx.add_timer(TIME_OUT, RAID_MS, 0, 0),
        1 => ctx.add_timer(SPEARS_APPEAR, 10_000, 0, 0),
        _ => ctx.add_timer(LEOPOLD_APPEARS, 10_000, 0, 0),
    }
}

/// A spear or the cannon: it stays where it is put, as what moves cannot fire.
fn emplace(ctx: &mut QuestCtx, npc_id: i32, place: (i32, i32, i32, i32)) -> Option<i32> {
    let npc = ctx.add_spawn(npc_id, place, false, 0, 0)?;
    ctx.npc_stay_put(npc);
    ctx.npc_set_immobilized(npc, true);
    Some(npc)
}

/// `HELIOS_RAGE*.getSkill().applyEffects(boss, boss)`.
fn rage(ctx: &mut QuestCtx, level: i32) {
    let boss = ctx.npc;
    ctx.apply_skill_effects(RAGE, level, boss, boss);
}

/// What the first blow at a form brings, and what his wounds do.
fn advance(ctx: &mut QuestCtx) {
    let (boss, health) = (ctx.npc, ctx.npc_hp_ratio());
    let Some(fight) = &mut ctx.world.helios else {
        return;
    };
    if fight.boss != boss {
        return;
    }
    let form = fight.form;
    let first = !std::mem::replace(&mut fight.struck, true);
    let origins = form == 2 && health <= 0.8 && !fight.origins;
    fight.origins |= origins;
    // The Origins and the shield never come at one blow.
    let half = health <= 0.5 && !fight.half && !origins;
    fight.half |= half;

    if first {
        match form {
            0 => {
                ctx.add_timer(HOLD_AUDIENCE, 5000, 0, 0);
                ctx.world
                    .broadcast_to_all_online(&message(THE_BATTLE_BEGINS));
            }
            1 => {
                rage(ctx, 1);
                ctx.add_timer(THROW_BLUE, 10_000, 0, 0);
                ctx.add_timer(THROW_RED, 30_000, 0, 0);
                ctx.add_timer(FIRE, 5000, 0, 0);
            }
            _ => {
                rage(ctx, 3);
                ctx.add_timer(FIRE, 5000, 0, 0);
            }
        }
    }
    if origins {
        ctx.add_spawn(LEOPOLD_ORIGIN, LEOPOLD_ORIGIN_PLACE, false, 0, 0);
        ctx.add_spawn(ENUMA_ELISH_ORIGIN, ENUMA_ELISH_ORIGIN_PLACE, false, 0, 0);
        announce(ctx, THE_ORIGINS_BEGIN_TO_SOAR);
    }
    if half {
        match form {
            0 => rage(ctx, 1),
            1 => rage(ctx, 2),
            _ => {
                rage(ctx, 4);
                announce(ctx, HELIOS_USES_THE_SHIELD);
                ctx.npc_abort_cast(boss);
                ctx.npc_do_cast(boss, boss, PRANARACH);
            }
        }
    }
}

/// `manageSkills`: the next blow, at whoever threatens him most. Not while he
/// is out of the fight (`!npc.isInCombat()`): the timer a last spell left must
/// not start a cast at nobody's provocation.
fn manage_skills(ctx: &mut QuestCtx) {
    let npc = ctx.npc;
    if ctx.is_oid_dead(npc)
        || ctx.world.objects.has_component::<Casting>(&npc)
        || ctx.npc_core_ai_disabled(npc)
        || !crate::game_loop::npc::bosses::common::in_combat(ctx.world, npc)
    {
        return;
    }
    let blows = match ctx.npc_id {
        FIRST_FORM => FIRST_FORM_BLOWS,
        SECOND_FORM => SECOND_FORM_BLOWS,
        HELIOS => LAST_FORM_BLOWS,
        _ => ARCHMAGE_BLOWS,
    };
    let Some(target) = boss_threat::take_top_threat(ctx.world, npc) else {
        return;
    };
    for &(skill, chance) in blows {
        if ctx.roll(100) < chance {
            ctx.npc_do_cast(npc, target, (skill, 1));
            return;
        }
    }
}

/// Somebody living at the throne.
fn anyone(ctx: &mut QuestCtx) -> Option<i32> {
    let mut players = raid(ctx.world);
    players.retain(|&p| !is_dead(ctx.world, p));
    if players.is_empty() {
        return None;
    }
    let pick = ctx.roll(players.len() as i32) as usize;
    Some(players[pick])
}

/// He throws one of the spears, for as long as it is there.
fn throw(ctx: &mut QuestCtx, lightning: i32, spear: (i32, i32), line: i32) {
    let Some(lightning) = crate::game_loop::npc::bosses::common::living_npc(ctx.world, lightning)
    else {
        return;
    };
    if let Some(target) = anyone(ctx) {
        ctx.npc_do_cast(lightning, target, spear);
    }
    announce(ctx, line);
}

fn fire(ctx: &mut QuestCtx) {
    let Some(cannon) = crate::game_loop::npc::bosses::common::living_npc(ctx.world, LEOPOLD) else {
        return;
    };
    let Some(target) = anyone(ctx) else {
        return;
    };
    let roll = ctx.roll(100);
    if let Some(&(skill, _)) = CANNON_FIRE.iter().find(|(_, below)| roll < *below) {
        ctx.npc_do_cast(cannon, target, (skill, 1));
    }
}

/// A watchman is dead: his spear is gone.
fn vanish(ctx: &mut QuestCtx, lightning: i32, line: i32) {
    if let Some(lightning) = crate::game_loop::npc::bosses::common::living_npc(ctx.world, lightning)
    {
        ctx.delete_npc_of(lightning);
        announce(ctx, line);
    }
}

pub struct Helios;

impl QuestScript for Helios {
    fn id(&self) -> i32 {
        // A raid, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        SCRIPT
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Helios"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[FIRST_FORM, SECOND_FORM, HELIOS, ARCHMAGE]
    }
    fn damage_received_npcs(&self) -> &[i32] {
        &[FIRST_FORM, SECOND_FORM, HELIOS, ARCHMAGE]
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &[FIRST_FORM, SECOND_FORM, HELIOS, ARCHMAGE]
    }
    fn creature_death_npcs(&self) -> &[i32] {
        &[FIRST_FORM, SECOND_FORM, HELIOS, MIMILLION, MIMILLUS]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    /// `refreshAiParams`.
    fn on_damage_received(
        &self,
        ctx: &mut QuestCtx,
        _attacker: i32,
        damage: f64,
        skill: bool,
    ) -> Option<crate::game_loop::quests::DamageReturn> {
        let (npc, player) = (ctx.npc, ctx.player);
        if player != 0 {
            // A thousandfold of it still has to fit.
            let damage = damage.min(1_000_000.0) as i32;
            boss_threat::on_boss_damage(ctx.world, npc, player, damage, !skill);
        }
        None
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        if ctx.npc_id != ARCHMAGE && !ctx.is_oid_dead(ctx.npc) {
            advance(ctx);
        }
        manage_skills(ctx);
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, _skill_id: i32) {
        let npc = ctx.npc;
        ctx.add_timer(MANAGE_SKILLS, 1000, npc, 0);
    }

    fn on_creature_death(&self, ctx: &mut QuestCtx, _killer: i32) {
        let npc = ctx.npc;
        match ctx.npc_id {
            MIMILLION => return vanish(ctx, RED_LIGHTNING, THE_RED_SPEAR_VANISHES),
            MIMILLUS => return vanish(ctx, BLUE_LIGHTNING, THE_BLUE_SPEAR_VANISHES),
            _ => {}
        }
        let Some(fight) = &mut ctx.world.helios else {
            return;
        };
        if fight.boss != npc {
            return;
        }
        let form = fight.form;
        if form == 2 {
            ctx.world.helios = None;
            clean(ctx.world, npc);
            announce(ctx, HELIOS_TAKES_FLIGHT);
            return;
        }
        fight.boss = 0;
        fight.form += 1;
        ctx.add_timer(VANISH, 100, npc, 0);
        if form == 1 {
            ctx.cancel_timer(FIRE, 0, 0);
            if let Some(cannon) =
                crate::game_loop::npc::bosses::common::living_npc(ctx.world, LEOPOLD)
            {
                ctx.delete_npc_of(cannon);
            }
        }
        for player in raid(ctx.world) {
            ctx.play_movie(player, TRANSFORMATIONS[form]);
        }
        ctx.add_timer(NEXT_FORM, 15_000, 0, 0);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        match event {
            MANAGE_SKILLS => return manage_skills(ctx),
            VANISH => {
                let npc = ctx.npc;
                return ctx.delete_npc_of(npc);
            }
            _ => {}
        }
        let Some(form) = ctx.world.helios.as_ref().map(|f| f.form) else {
            return;
        };
        match event {
            BEGINNING => {
                grand_boss::set_status(ctx.world, HELIOS, FIGHTING);
                appear(ctx, 0);
            }
            NEXT_FORM => appear(ctx, form),
            TIME_OUT => time_out(ctx.world),
            HOLD_AUDIENCE => {
                for player in raid(ctx.world) {
                    if !is_dead(ctx.world, player) {
                        ctx.apply_skill_effects(AUDIENCE.0, AUDIENCE.1, player, player);
                    }
                }
                ctx.add_timer(HOLD_AUDIENCE, 20_000, 0, 0);
            }
            SPEARS_APPEAR => {
                for (npc_id, place) in [
                    (BLUE_LIGHTNING, BLUE_LIGHTNING_PLACE),
                    (RED_LIGHTNING, RED_LIGHTNING_PLACE),
                ] {
                    if let Some(lightning) = emplace(ctx, npc_id, place) {
                        ctx.npc_set_invul(lightning, true);
                    }
                }
                announce(ctx, THE_SPEAR_IS_PREPARED);
                ctx.add_timer(WATCHMEN_APPEAR, 10_000, 0, 0);
            }
            WATCHMEN_APPEAR => {
                announce(ctx, MIMILLION_AND_MIMILLUS_APPEAR);
                ctx.add_spawn(MIMILLION, MIMILLION_PLACE, false, 0, 0);
                ctx.add_spawn(MIMILLUS, MIMILLUS_PLACE, false, 0, 0);
                ctx.add_timer(LEOPOLD_APPEARS, 10_000, 0, 0);
            }
            LEOPOLD_APPEARS
                if crate::game_loop::npc::bosses::common::living_npc(ctx.world, LEOPOLD)
                    .is_none() =>
            {
                emplace(ctx, LEOPOLD, LEOPOLD_PLACE);
                announce(ctx, LEOPOLD_PREPARES_TO_FIRE);
            }
            THROW_BLUE => {
                throw(
                    ctx,
                    BLUE_LIGHTNING,
                    BLUE_SPEAR,
                    HELIOS_PICKS_UP_THE_BLUE_SPEAR,
                );
                ctx.add_timer(THROW_BLUE, 120_000, 0, 0);
            }
            THROW_RED => {
                throw(ctx, RED_LIGHTNING, RED_SPEAR, HELIOS_PICKS_UP_THE_RED_SPEAR);
                ctx.add_timer(THROW_RED, 120_000, 0, 0);
            }
            FIRE => {
                fire(ctx);
                ctx.add_timer(FIRE, 10_000, 0, 0);
            }
            _ => {}
        }
    }
}

pub struct Kekropus;

impl QuestScript for Kekropus {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Kekropus"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/Giran/Kekropus"
    }
    fn start_npcs(&self) -> &[i32] {
        &[KEKROPUS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[KEKROPUS]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[KEKROPUS]
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.play_voice(match ctx.roll(13) {
            1..=3 => "Npcdialog1.kekrops_greeting_8",
            4..=6 => "Npcdialog1.kekrops_greeting_7",
            7..=9 => "Npcdialog1.kekrops_greeting_6",
            _ => "Npcdialog1.kekrops_greeting_5",
        });
        Some("34222.html".to_string())
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if ctx.npc_id != KEKROPUS {
            return None;
        }
        match event {
            "teleport" => {
                let (x, y, z) = SUPERION;
                ctx.teleport_to(x, y, z);
                return None;
            }
            "helios" => {}
            _ => return None,
        }
        let (x, y, z) = RAID_ENTRANCE;
        let status = grand_boss::status(ctx.world, HELIOS)?;
        if crate::game_loop::helpers::is_gm(ctx.world, ctx.player) {
            ctx.teleport_scattered(x, y, z);
            if status == grand_boss::ALIVE {
                begin(ctx);
            }
            return None;
        }
        if status == grand_boss::dead_status(HELIOS) {
            return Some("34222-04.html".to_string());
        }
        if status != grand_boss::ALIVE {
            return Some("34222-03.html".to_string());
        }
        let cfg = &ctx.world.cfg.grand_boss;
        let (min, min_level) = (cfg.helios_min_players, cfg.helios_min_level);
        let refusal = |ctx: &QuestCtx| {
            Some(
                ctx.get_htm("34222-01.html")
                    .replace("%min%", &min.to_string())
                    .replace("%minLevel%", &min_level.to_string()),
            )
        };
        if ctx.group_leader().is_none() {
            return refusal(ctx);
        }
        if !ctx.leads_group() {
            return Some("34222-02.html".to_string());
        }
        let members = ctx.players_for_each(true, true);
        let leader = ctx.player;
        let mut fit = members.len() as i32 >= min;
        for &member in &members {
            ctx.retarget(member);
            fit &= ctx.player_level() >= min_level;
        }
        ctx.retarget(leader);
        if !fit {
            return refusal(ctx);
        }
        for member in members {
            if ctx.in_range_of_npc(member, 1000, false) {
                ctx.retarget(member);
                ctx.teleport_scattered(x, y, z);
            }
        }
        begin(ctx);
        None
    }
}
