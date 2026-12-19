//! Queen Ramona in the controller room of the Superion — port of
//! `dist/game/data/scripts/ai/bosses/Ramona/`. Whoever has a key card opens the
//! room; once enough are in it, the MP Controller can be broken, the door shuts
//! and the Queen comes. She changes her form at 75% and at 50% of her health,
//! with her escort beside her, while the four generators give way one after
//! another.
//!
//! F241. She changed only between two marks: a raid that brought her down
//! faster killed the first form, and nothing followed. One blow of each form
//! came by itself and no more; the rest were chosen for every form from the
//! last one's, among them Napalm Death, which is no skill of hers, in place of
//! Hyper Mega Telekinesis, which is. Every creature in the room counted as one
//! of the raid, the Controller too, and one that came into its sight after it
//! could be broken made it unbreakable again. The zones through which the
//! generators strengthen her lie outside the room, and knew only players. A
//! form that was not beaten within twenty minutes left, and the raid waited a
//! quarter of an hour more before the empty room. Her escort had nobody to go
//! for.

use crate::game_loop::helpers::{instance_of, is_dead};
use crate::game_loop::npc::bosses::boss_threat;
use crate::game_loop::npc::doors::set_door_by_id;
use crate::game_loop::quests::{QuestCtx, QuestScript, timers};
use crate::game_loop::space::position::pos_of;
use crate::game_loop::space::zones::{broadcast_to_zone, players_in_zone};
use crate::game_loop::upkeep::global_vars;
use crate::model::components::combat::Casting;
use crate::model::components::player::AdminFlags;
use crate::model::components::stats::Vitals;
use crate::network::enter_world;
use crate::world::World;

const CONTROLLER: i32 = 19642;
/// What is seen of her while nobody fights her.
const IMAGE: i32 = 19648;
/// The last of her forms, the one whose death counts.
pub const RAMONA: i32 = 26143;
const FIRST_FORM: i32 = 26141;
const SECOND_FORM: i32 = 26142;
/// Dancers, commanders, shooters and wizards of the Queen.
const ESCORT: [i32; 4] = [26144, 26145, 26146, 26147];
const ESCORT_SIZE: usize = 7;
/// Everything the fight brings: what its end takes away.
const COURT: [i32; 8] = [
    CONTROLLER,
    FIRST_FORM,
    SECOND_FORM,
    RAMONA,
    26144,
    26145,
    26146,
    26147,
];

/// Her forms, each with the share of her health it begins at.
const FORMS: [(i32, f64); 3] = [(FIRST_FORM, 1.0), (SECOND_FORM, 0.75), (RAMONA, 0.5)];
const PLASMA_SHOT: i32 = 16641;
const PLASMA_BURST: i32 = 16642;
const RIDE_THE_LIGHTNING: i32 = 16644;
const LIGHTNING_MEGA_BURST: i32 = 16645;
const HYPER_MEGA_TELEKINESIS: i32 = 16646;
const ULTRA_MEGA_TELEKINESIS: i32 = 16647;
/// Each form has one or two more of these.
const BLOWS: [i32; 6] = [
    PLASMA_BURST,
    PLASMA_SHOT,
    RIDE_THE_LIGHTNING,
    LIGHTNING_MEGA_BURST,
    HYPER_MEGA_TELEKINESIS,
    ULTRA_MEGA_TELEKINESIS,
];
const BLOWS_OF_FORM: [usize; 3] = [3, 4, 6];

/// `Ramona_Room`.
pub const ROOM: i32 = 210_108;
const DOOR: i32 = 22_230_711;
const PLACE: (i32, i32, i32, i32) = (86_432, 171_983, -10_592, 16_383);
const IMAGE_PLACE: (i32, i32, i32, i32) = (86_338, 172_099, -10_602, 16_383);

/// `OnEventTrigger`: the four generators are every second one of these.
const LIGHTS: std::ops::RangeInclusive<i32> = 22_230_702..=22_230_708;
/// From when to when each of them gives way, in milliseconds.
const GENERATORS: [(&str, i32, i32); 4] = [
    ("GENERATOR_1", 300_000, 600_000),
    ("GENERATOR_2", 900_000, 1_200_000),
    ("GENERATOR_3", 1_500_000, 1_800_000),
    ("GENERATOR_4", 2_100_000, 2_400_000),
];
/// Leaking Magic: attack, defence and healing for the Queen and her escort.
/// The fourth generator's, Eradication, is unfinished in the datapack.
const LEAKS: [i32; 3] = [16731, 16732, 16733];

/// `Movie.SC_RAMONA_TRANS_A` and `_B`.
const TRANSFORMATIONS: [i32; 2] = [119, 120];
const YOU_NEED_MORE_ENERGY: i32 = 3_000_097;

const RESPAWN_VAR: &str = "RamonaRespawn";
const HOUR_MS: i64 = 3_600_000;
const FORM_MS: u64 = 1_200_000;
const ESCORT_MS: u64 = 600_000;
/// How long she may go without a blow.
const IDLE_SECONDS: u64 = 900;
const WATCH_SECONDS: u64 = 10;

const UNLOCK: &str = "RAMONA_UNLOCK";
const GATHER: &str = "SPAWN_MS";
const WATCH: &str = "CHECK_ACTIVITY_TASK";
const NEXT_FORM: &str = "NEXT_FORM";
const ESCORT_COMES: &str = "SPAWN_RAMONA_MINIONS";
const LEAK: &str = "LEAK";
const END: &str = "END_RAMONA";
/// What the fight has going on, besides [`GENERATORS`].
const TASKS: [&str; 6] = [GATHER, WATCH, NEXT_FORM, ESCORT_COMES, LEAK, END];
/// On one NPC: what is left of a form goes; her next blow.
const VANISH: &str = "VANISH";
const MANAGE_SKILLS: &str = "MANAGE_SKILLS";

const SCRIPT: &str = "Ramona";

/// The fight in the controller room, from when the Controller can be broken.
#[derive(Debug, Clone, Default)]
pub struct Fight {
    /// Which of [`FORMS`] she has, or is about to take.
    form: usize,
    /// The Queen herself, 0 before and between her forms.
    queen: i32,
    /// How many generators have given way.
    generators: usize,
    /// How long nobody has struck her.
    idle: u64,
}

fn raid(world: &World) -> Vec<i32> {
    let mut players = players_in_zone(world, ROOM);
    players.retain(|&p| instance_of(world, p) == 0);
    players
}

fn living(world: &World, npc_id: i32) -> Vec<i32> {
    let mut all = world.npcs_with_id(npc_id).to_vec();
    all.retain(|&oid| instance_of(world, oid) == 0 && !is_dead(world, oid));
    all
}

fn light(world: &World, emitter: i32, on: bool) {
    broadcast_to_zone(world, ROOM, &enter_world::event_trigger(emitter, on));
}

/// At boot, once the server's variables are known: she waits for a raid, or
/// for the day of her return.
pub(crate) fn start(world: &mut World) {
    let left = global_vars::get_i64(world, RESPAWN_VAR, 0) - commons::util::now_millis();
    if left > 0 {
        timers::add(world, SCRIPT, UNLOCK, left as u64, 0, 0, false);
    } else {
        place_controller(world);
    }
}

fn place_controller(world: &mut World) {
    if !living(world, CONTROLLER).is_empty() {
        return;
    }
    if let Some(controller) = place(world, CONTROLLER, PLACE) {
        let unbreakable = AdminFlags {
            invul: true,
            ..Default::default()
        };
        world.objects.add_components(&controller, unbreakable);
    }
}

fn place(world: &mut World, npc_id: i32, at: (i32, i32, i32, i32)) -> Option<i32> {
    let (x, y, z, heading) = at;
    let npc = crate::game_loop::npc::spawn_npc_at(world, npc_id, x, y, z, heading)?;
    crate::game_loop::npc::introduce_npc(world, npc);
    Some(npc)
}

/// The fight is over, won or not: out with everyone, and it is as before.
fn end(world: &mut World) {
    world.ramona = None;
    for task in TASKS {
        world.script_timers.cancel(SCRIPT, task);
    }
    for (task, ..) in GENERATORS {
        world.script_timers.cancel(SCRIPT, task);
    }
    for emitter in LIGHTS {
        light(world, emitter, false);
    }
    for npc_id in COURT {
        for oid in world.npcs_with_id(npc_id).to_vec() {
            if instance_of(world, oid) == 0 {
                crate::game_loop::npc::on_decay(world, oid);
            }
        }
    }
    for player in raid(world) {
        let pick = world.roll(i32::MAX) as usize;
        crate::game_loop::combat::death::teleport_to_town(world, player, pick);
    }
    let (x, y, z, _) = IMAGE_PLACE;
    let shown = living(world, IMAGE)
        .into_iter()
        .any(|image| pos_of(world, image) == Some((x, y, z)));
    if !shown {
        place(world, IMAGE, IMAGE_PLACE);
    }
    if global_vars::get_i64(world, RESPAWN_VAR, 0) <= commons::util::now_millis() {
        place_controller(world);
    }
}

/// Are there enough of them yet?
fn gather(ctx: &mut QuestCtx) {
    let players = raid(ctx.world).len() as i32;
    let controllers = living(ctx.world, CONTROLLER);
    if players == 0 || controllers.is_empty() {
        ctx.cancel_timer(GATHER, 0, 0);
        return;
    }
    if players < ctx.world.cfg.grand_boss.ramona_min_players {
        return;
    }
    ctx.cancel_timer(GATHER, 0, 0);
    for controller in controllers {
        ctx.npc_set_invul(controller, false);
    }
    ctx.world.ramona = Some(Fight::default());
    ctx.add_repeating_timer(WATCH, WATCH_SECONDS * 1000, 0, 0);
}

/// The Queen is there, in the form whose turn it is.
fn appear(ctx: &mut QuestCtx) {
    let Some(form) = ctx.world.ramona.as_ref().map(|f| f.form) else {
        return;
    };
    if form == 0 {
        for image in living(ctx.world, IMAGE) {
            let (x, y, z, _) = PLACE;
            if crate::geo::distance::within_3d_xyz(ctx.world, image, x, y, z, 3000.0) {
                ctx.delete_npc_of(image);
            }
        }
        for (generator, from, to) in GENERATORS {
            let ms = from + ctx.roll(to - from + 1);
            ctx.add_timer(generator, ms as u64, 0, 0);
        }
    } else {
        for player in raid(ctx.world) {
            ctx.play_movie(player, TRANSFORMATIONS[form - 1]);
        }
        ctx.add_timer(ESCORT_COMES, 5000, 0, 0);
    }
    let (npc_id, share) = FORMS[form];
    let Some(queen) = ctx.add_spawn(npc_id, PLACE, false, FORM_MS, 0) else {
        return;
    };
    if let Some(v) = ctx.world.objects.get_component_mut::<Vitals>(&queen) {
        v.cur_hp = f64::from(v.max_hp) * share;
    }
    crate::game_loop::skills::instant::broadcast_hp_bar(ctx.world, queen);
    if let Some(fight) = &mut ctx.world.ramona {
        fight.queen = queen;
        fight.idle = 0;
    }
}

/// Beaten below the next mark, or dead before it: the next form comes.
fn change_form(ctx: &mut QuestCtx) {
    let queen = ctx.npc;
    if let Some(fight) = &mut ctx.world.ramona {
        fight.queen = 0;
        fight.form += 1;
        fight.idle = 0;
    }
    ctx.add_timer(NEXT_FORM, 1000, 0, 0);
    if ctx.is_oid_dead(queen) {
        ctx.add_timer(VANISH, 100, queen, 0);
    } else {
        ctx.delete_npc_of(queen);
    }
}

fn bring_escort(ctx: &mut QuestCtx) {
    let queen = ctx.world.ramona.as_ref().map_or(0, |f| f.queen);
    let Some((x, y, z, heading)) = ctx.npc_location(queen) else {
        return;
    };
    let mut players = raid(ctx.world);
    players.retain(|&p| !is_dead(ctx.world, p));
    for _ in 0..ESCORT_SIZE {
        let npc_id = ESCORT[ctx.roll(ESCORT.len() as i32) as usize];
        let at = (x + ctx.roll(401) - 200, y + ctx.roll(401) - 200, z, heading);
        let Some(guard) = ctx.add_spawn(npc_id, at, false, ESCORT_MS, 0) else {
            continue;
        };
        ctx.npc_set_running(guard);
        ctx.npc_set_raid_minion(guard);
        if !players.is_empty() {
            let pick = ctx.roll(players.len() as i32) as usize;
            ctx.npc_attack_player_desire(guard, players[pick]);
        }
    }
}

/// What has leaked from the generators so far goes to the Queen and her escort.
fn leak(ctx: &mut QuestCtx) {
    let Some(fight) = &ctx.world.ramona else {
        return;
    };
    let running = fight.generators.min(LEAKS.len());
    for npc_id in COURT {
        if npc_id == CONTROLLER {
            continue;
        }
        for npc in living(ctx.world, npc_id) {
            for skill in &LEAKS[..running] {
                ctx.apply_skill_effects(*skill, 1, npc, npc);
            }
        }
    }
    ctx.add_timer(LEAK, 30_000, 0, 0);
}

/// `manageSkills`: her next blow, at whoever threatens her most.
fn manage_skills(ctx: &mut QuestCtx) {
    let queen = ctx.npc;
    let Some(form) = FORMS.iter().position(|&(id, _)| id == ctx.npc_id) else {
        return;
    };
    if ctx.is_oid_dead(queen)
        || ctx.world.objects.has_component::<Casting>(&queen)
        || ctx.npc_core_ai_disabled(queen)
    {
        return;
    }
    if let Some(target) = boss_threat::take_top_threat(ctx.world, queen) {
        let skill = BLOWS[ctx.roll(BLOWS_OF_FORM[form] as i32) as usize];
        ctx.npc_do_cast(queen, target, (skill, 1));
    }
}

/// Is she still there, and still fought?
fn watch(ctx: &mut QuestCtx) {
    let Some(fight) = &mut ctx.world.ramona else {
        return;
    };
    fight.idle += WATCH_SECONDS;
    let (idle, queen) = (fight.idle, fight.queen);
    if idle >= IDLE_SECONDS || (queen != 0 && ctx.npc_location(queen).is_none()) {
        end(ctx.world);
    }
}

pub struct Ramona;

impl QuestScript for Ramona {
    fn id(&self) -> i32 {
        // A raid, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        SCRIPT
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Ramona"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[CONTROLLER, FIRST_FORM, SECOND_FORM, RAMONA]
    }
    fn damage_received_npcs(&self) -> &[i32] {
        &[FIRST_FORM, SECOND_FORM, RAMONA]
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &[FIRST_FORM, SECOND_FORM, RAMONA]
    }
    fn creature_death_npcs(&self) -> &[i32] {
        &[CONTROLLER, FIRST_FORM, SECOND_FORM, RAMONA]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[CONTROLLER]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, creature: i32) {
        if ctx.world.ramona.is_none()
            && crate::game_loop::helpers::client_for_player(ctx.world, creature).is_some()
            && !ctx.has_timer(GATHER, 0, 0)
        {
            ctx.add_repeating_timer(GATHER, 10_000, 0, 0);
        }
    }

    /// `refreshAiParams`.
    fn on_damage_received(
        &self,
        ctx: &mut QuestCtx,
        _attacker: i32,
        damage: f64,
        skill: bool,
    ) -> Option<f64> {
        let (queen, player) = (ctx.npc, ctx.player);
        if player != 0 {
            // A thousandfold of it still has to fit.
            let damage = damage.min(1_000_000.0) as i32;
            boss_threat::on_boss_damage(ctx.world, queen, player, damage, !skill);
        }
        None
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if ctx.npc_id == CONTROLLER {
            if ctx.world.ramona.is_none() {
                ctx.npc_say(YOU_NEED_MORE_ENERGY);
            }
            return;
        }
        let health = ctx.npc_hp_ratio();
        if let Some(fight) = &mut ctx.world.ramona
            && fight.queen == npc
        {
            fight.idle = 0;
            let next = FORMS.get(fight.form + 1);
            if next.is_some_and(|&(_, share)| health <= share) && !ctx.is_oid_dead(npc) {
                change_form(ctx);
                return;
            }
        }
        manage_skills(ctx);
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, _skill_id: i32) {
        let queen = ctx.npc;
        ctx.add_timer(MANAGE_SKILLS, 1000, queen, 0);
    }

    fn on_creature_death(&self, ctx: &mut QuestCtx, _killer: i32) {
        let npc = ctx.npc;
        let Some(fight) = &mut ctx.world.ramona else {
            return;
        };
        if ctx.npc_id == CONTROLLER {
            fight.idle = 0;
            set_door_by_id(ctx.world, DOOR, false);
            ctx.add_timer(NEXT_FORM, 6000, 0, 0);
            return;
        }
        if fight.queen != npc {
            return;
        }
        if ctx.npc_id != RAMONA {
            change_form(ctx);
            return;
        }
        let window = ctx.world.cfg.grand_boss.ramona;
        let spread = ctx.roll(window.random_hours * 2 + 1) - window.random_hours;
        let wait = i64::from((window.interval_hours + spread).max(1)) * HOUR_MS;
        global_vars::set(ctx.world, RESPAWN_VAR, commons::util::now_millis() + wait);
        ctx.add_timer(UNLOCK, wait as u64, 0, 0);
        ctx.cancel_timer(WATCH, 0, 0);
        ctx.add_timer(END, 90_000, 0, 0);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        match event {
            UNLOCK => place_controller(ctx.world),
            GATHER => gather(ctx),
            WATCH => watch(ctx),
            NEXT_FORM => appear(ctx),
            ESCORT_COMES => bring_escort(ctx),
            LEAK => leak(ctx),
            END => end(ctx.world),
            MANAGE_SKILLS => manage_skills(ctx),
            VANISH => {
                let queen = ctx.npc;
                ctx.delete_npc_of(queen);
            }
            _ => {
                let Some(index) = GENERATORS.iter().position(|&(g, ..)| g == event) else {
                    return;
                };
                light(ctx.world, LIGHTS.start() + 2 * index as i32, true);
                if let Some(fight) = &mut ctx.world.ramona {
                    fight.generators = index + 1;
                    leak(ctx);
                }
            }
        }
    }
}
