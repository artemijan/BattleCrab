//! The Mystic Tavern's story of Tauti (instance template 261) — port of
//! `dist/game/data/scripts/instances/MysticTavern/StoryOfTauti/`: the
//! archaeologist Deton leads the party past the Stakatos, the scorpions and a
//! golem or the scarabs to the tablet that seals Tauti, and there turns out to
//! be using them.
//!
//! F252: the players' doubles were counted against a number nobody set, so two
//! came whatever the party, and each took all the players in turn; here one for
//! each player, up to the seven places. The end hung on a Deton who had just
//! been sent away. The angel of the first fight, cut down quickly, could play
//! the second one's part. A scorpion or scarab that saw nobody never looked
//! again.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::instances::mystic_tavern::INSTANCE_TAUTI;
use data::model::components::skills::Buffs;
use data::model::components::stats::Vitals;

const DETON: i32 = 34170;
const FLAME_FLOWER: i32 = 19606;
const SEAL_TOMBSTONE: i32 = 19607;
const SEAL_DEVICE: i32 = 19608;
const FLAME_STAKATO: i32 = 23681;
const FLAME_SCORPION: i32 = 23682;
const SEAL_ARCHANGEL: i32 = 23683;
const SEALED_ANGEL: i32 = 23685;

const FLAME_FLOWER_BUD: i32 = 46554;
const FLAME_FLOWER_ZONE: i32 = 80027;
const START_ZONE: i32 = 80028;
const SCORPION_ZONE: i32 = 80029;
const GOLEM_ZONE: i32 = 80030;
const TOMBSTONE_ZONE: i32 = 80031;
const ANGEL_ZONE: i32 = 80032;
const SCARAB_ZONE: i32 = 80033;

const DECREASE_PDEF: i32 = 18515;
const SUMMON_FLAME_FLOWER: i32 = 18513;
const SEAL_ARCHANGEL_WRATH: i32 = 16572;

const DETON_AT_THE_FLOWERS: (i32, i32, i32) = (143_641, -149_193, -8072);
const DETON_AT_THE_TABLET: (i32, i32, i32) = (151_084, -152_315, -9072);
const DETON_AT_THE_SEAL: (i32, i32, i32) = (151_618, -152_823, -9064);
const DETON_AT_TAUTI: (i32, i32, i32) = (153_296, -145_602, -11384);
const ANGEL_TELEPORT: (i32, i32, i32) = (153_267, -148_441, -11560);
const DOOR: i32 = 24_130_002;
const ZONE_LIGHT: i32 = 24_137_770;
const SKILL_LIGHT: i32 = 24_138_880;
const EPIC_TAUTI_SCENE: i32 = 117;
/// `AbnormalVisualEffect.STUN`.
const STUN_VISUAL: i16 = 7;
/// The places `clone_1` to `clone_7`.
const DOUBLES: usize = 7;

const TOP_CENTER: i32 = 2;
const BOTTOM_RIGHT: i32 = 8;
const ELAPSED_TIME: i32 = 1_911_119;
/// `NpcStringId`s of the story count from here.
const TEXT: i32 = 1_803_000;
const WELCOME: i32 = TEXT + 86;
const STAKATOS_GONE: i32 = TEXT + 107;
const EERIE_FEELING: i32 = TEXT + 109;
const SAVE_THIS_DWARF: i32 = TEXT + 116;
const SCARABS_SAVE_ME: i32 = TEXT + 133;
const FEELS_SAFER: i32 = TEXT + 135;
const WHAT_ARE_THESE: i32 = TEXT + 136;
const LOOKS_BETTER: i32 = TEXT + 138;
const LEAVE_THEM_TO_YOU: i32 = TEXT + 140;
const SHOW_YOUR_STRENGTH: i32 = TEXT + 143;
const PLANT_THE_FLOWERS: i32 = TEXT + 149;
const SEAL_IS_BREAKING: i32 = TEXT + 154;
const FIGHTING_FOR_ME: i32 = TEXT + 164;
const DO_NOT_LUST: i32 = TEXT + 176;
const HOW_STUPID: i32 = TEXT + 178;
const MUST_REMAIN_SEALED: i32 = TEXT + 186;
const IFRIT: i32 = TEXT + 210;
const ARIMANES: i32 = TEXT + 211;
const LEFT_OR_RIGHT: i32 = TEXT + 214;
const TERRIFYING_GOLEM: i32 = TEXT + 215;
const DOWN_THIS_WAY: i32 = TEXT + 218;
const AGAINST_THEMSELVES: i32 = TEXT + 219;
const ITS_A_FLAME_FLOWER: i32 = TEXT + 239;
const A_CROSSROADS: i32 = TEXT + 240;
const TERRIFYING_SCARAB: i32 = TEXT + 244;
const A_SEALED_TABLET: i32 = TEXT + 246;
const LOOK_INSIDE_YOUR_BAG: i32 = TEXT + 264;

/// Deton's lines that only follow one another: the timer, the line, and the
/// next with its delay.
const TALK: [(&str, i32, &str, u64); 13] = [
    ("msg_1", TEXT + 87, "msg_2", 10_000),
    ("msg_2", TEXT + 88, "msg_3", 10_000),
    ("msg_3", TEXT + 89, "", 0),
    ("msg_4", TEXT + 104, "msg_5", 7000),
    ("msg_5", TEXT + 105, "msg_6", 10_000),
    ("msg_6", TEXT + 106, "", 0),
    ("msg_7", TEXT + 114, "", 0),
    ("msg_8", TEXT + 120, "msg_9", 8000),
    ("msg_9", TEXT + 121, "msg_10", 10_000),
    ("msg_10", TEXT + 122, "", 0),
    ("msg_11", TEXT + 147, "", 0),
    ("msg_12", TEXT + 165, "msg_13", 9000),
    ("msg_13", TEXT + 166, "", 0),
];

const Q833: &str = "Q00833_DevilsTreasureTauti";
/// On the archangel of the last fight, above what the first one counts.
const LAST: i32 = 2;

const ENTER_ZONE_IDS: &[i32] = &[
    FLAME_FLOWER_ZONE,
    START_ZONE,
    SCORPION_ZONE,
    GOLEM_ZONE,
    TOMBSTONE_ZONE,
    ANGEL_ZONE,
    SCARAB_ZONE,
];

pub struct StoryOfTauti;

/// A timer of the instance.
fn arm(ctx: &mut QuestCtx, timer: &str, ms: u64, world: i32) {
    ctx.add_timer(&format!("{timer} {world}"), ms, 0, 0);
}

fn deton_says(ctx: &mut QuestCtx, world: i32, line: i32) {
    if let Some(deton) = ctx.instance_npc(world, DETON) {
        ctx.npc_say_of(deton, line);
    }
}

/// Deton breaks into a run and does `act`.
fn deton_runs(ctx: &mut QuestCtx, world: i32, act: impl FnOnce(&mut QuestCtx, i32)) {
    if let Some(deton) = ctx.instance_npc(world, DETON) {
        ctx.npc_set_running(deton);
        act(ctx, deton);
    }
}

fn deton_goes(ctx: &mut QuestCtx, world: i32, to: (i32, i32, i32)) {
    deton_runs(ctx, world, |ctx, deton| {
        ctx.npc_stop_follow(deton);
        ctx.npc_move_to(deton, to);
    });
}

fn deton_follows(ctx: &mut QuestCtx, world: i32, player: i32) {
    deton_runs(ctx, world, |ctx, deton| {
        ctx.npc_follow_intention(deton, player);
    });
}

/// Deton goes after a party leader, or a game master, within 1000 of
/// `around` (`forEachVisibleObjectInRange`); with several, the last he is
/// sent after is the one he follows, as in Java.
fn deton_finds_the_leader(ctx: &mut QuestCtx, world: i32, around: i32) {
    let asked = ctx.player;
    for player in ctx.visible_players(around, 1000) {
        ctx.retarget(player);
        if leads(ctx) {
            deton_follows(ctx, world, player);
        }
    }
    ctx.retarget(asked);
}

fn leads(ctx: &QuestCtx) -> bool {
    ctx.leads_party() || crate::game_loop::helpers::is_gm(ctx.world, ctx.player)
}

fn banner(ctx: &mut QuestCtx, world: i32, line: i32) {
    ctx.instance_screen_message_npc_string(world, line, BOTTOM_RIGHT, 10_000, false, &[]);
}

fn ui_event(ctx: &mut QuestCtx, world: i32, hide: bool, seconds: i32) {
    for player in ctx.instance_players(world) {
        ctx.retarget(player);
        ctx.send_ui_event(hide, hide, seconds, 0, ELAPSED_TIME);
    }
}

/// Quest 833 from one step to another, for everyone around.
fn advance(ctx: &mut QuestCtx, world: i32, from: i32, to: i32) {
    for player in ctx.instance_players(world) {
        ctx.with_player_quest(player, Q833, |q| {
            if q.is_cond(from) {
                q.set_cond(to, true);
            }
        });
    }
}

/// The scorpions and the scarabs look for their prey.
fn hunters_come(ctx: &mut QuestCtx, world: i32, group: &str) {
    for hunter in ctx.spawn_instance_group(world, group) {
        ctx.add_timer("attack_player", 2000, hunter, 0);
    }
}

fn stakatos_come(ctx: &mut QuestCtx, world: i32) {
    for stakato in ctx.spawn_instance_group(world, "flame_stacato") {
        ctx.add_timer("check_flower", 3000, stakato, 0);
    }
}

/// A Stakato goes for the nearest flower that is not being eaten.
fn check_flower(ctx: &mut QuestCtx, world: i32) {
    let stakato = ctx.npc;
    if ctx.npc_script_value() != 0 {
        return;
    }
    let dist = |ctx: &QuestCtx, f: i32| {
        crate::game_loop::space::distance::distance_3d(ctx.world, stakato, f).unwrap_or(f64::MAX)
    };
    let mut flowers = ctx.instance_alive_npcs(world, FLAME_FLOWER);
    flowers.retain(|&f| ctx.npc_script_value_of(f) == 0 && dist(ctx, f) <= 1000.0);
    flowers.sort_by(|&a, &b| dist(ctx, a).total_cmp(&dist(ctx, b)));
    if let Some(&flower) = flowers.first() {
        if dist(ctx, flower) < 100.0 {
            ctx.set_npc_script_value_of(flower, 1);
            ctx.set_npc_script_value(1);
            ctx.add_timer("reset_flower", 8000, flower, 0);
            let left = |ctx: &QuestCtx| {
                let v = ctx.world.objects.get_component::<Vitals>(&flower);
                v.map_or(0.0, |v| v.cur_hp)
            };
            if left(ctx) - 10_000.0 < 1.0 {
                ctx.npc_do_die(flower, stakato);
            } else if let Some(v) = ctx.world.objects.get_component_mut::<Vitals>(&flower) {
                v.cur_hp -= 10_000.0;
            }
            let fed = 15_000.0 / ctx.npc_max_hp(stakato).max(1.0);
            ctx.restore_hp_fraction(stakato, fed);
            return;
        }
        if let Some((x, y, z, _)) = ctx.npc_location(flower) {
            ctx.npc_set_running(stakato);
            ctx.npc_move_to(stakato, (x, y, z));
        }
    }
    ctx.add_timer("check_flower", 3000, stakato, 0);
}

/// `attack_player`: at everyone within 1500. For each living one Deton is
/// set running and the hunter moves to a spot within 40 of him, then wants
/// him; for each one, living or not, the hunter re-arms its own timer per
/// player (`startQuestTimer(…, npc, pl)`, one per name/NPC/player) while it
/// lives and is out of combat.
fn hunt(ctx: &mut QuestCtx, world: i32) {
    let hunter = ctx.npc;
    for player in ctx.instance_players(world) {
        if !ctx.in_range_of_npc(player, 1500, true) {
            continue;
        }
        if !crate::game_loop::helpers::is_dead(ctx.world, player) {
            if let Some(deton) = ctx.instance_npc(world, DETON) {
                ctx.npc_set_running(deton);
            }
            if let Some((x, y, z, _)) = ctx.npc_location(player) {
                let (dx, dy) = (ctx.roll(81) - 40, ctx.roll(81) - 40);
                ctx.npc_move_to(hunter, (x + dx, y + dy, z));
            }
            ctx.npc_attack_player_desire(hunter, player);
        }
        if !ctx.is_oid_dead(hunter)
            && !crate::game_loop::combat::has_attack_stance(ctx.world, hunter)
            && !ctx.has_timer("attack_player", hunter, player)
        {
            ctx.add_timer("attack_player", 5000, hunter, player);
        }
    }
}

/// `clone_N`: the Nth player's double, and half a second on the player is in
/// its place.
fn bring_double(ctx: &mut QuestCtx, world: i32, n: usize) {
    let players = ctx.instance_players(world);
    let Some(&player) = players.get(n - 1).filter(|_| n <= DOUBLES) else {
        return;
    };
    for double in ctx.spawn_instance_group(world, &format!("clone_{n}")) {
        ctx.add_timer("clone_player", 500, double, player);
    }
    arm(ctx, &format!("clone_{}", n + 1), 500, world);
}

/// One step a blow, as Java's `break` after each: a first blow under 60 %
/// only has Deton speak.
fn strike_the_tombstone(ctx: &mut QuestCtx, world: i32) {
    let hp = ctx.npc_hp_ratio();
    match ctx.npc_script_value() {
        0 => {
            deton_says(ctx, world, PLANT_THE_FLOWERS);
            ctx.set_npc_script_value(1);
        }
        1 if hp < 0.6 => {
            if let Some(device) = ctx.instance_npc(world, SEAL_DEVICE) {
                ctx.npc_set_display_effect(device, 1);
            }
            deton_says(ctx, world, SEAL_IS_BREAKING);
            ctx.set_npc_script_value(2);
        }
        2 if hp < 0.4 => {
            if ctx.roll(10) < 5 {
                ctx.spawn_instance_group(world, "arimanes");
                ctx.instance_screen_message_npc_string(
                    world,
                    ARIMANES,
                    TOP_CENTER,
                    10_000,
                    true,
                    &[],
                );
            }
            ctx.set_npc_script_value(3);
        }
        3 if hp < 0.2 => {
            if let Some(device) = ctx.instance_npc(world, SEAL_DEVICE) {
                ctx.npc_set_display_effect(device, 2);
            }
            ctx.set_npc_script_value(4);
        }
        _ => {}
    }
}

fn strike_the_archangel(ctx: &mut QuestCtx, world: i32) {
    let (angel, hp) = (ctx.npc, ctx.npc_hp_ratio());
    let last = ctx.npc_script_value() == LAST;
    match ctx.instance_status(world) {
        9 => {
            // The first blow only speaks (Java's `break`).
            if ctx.npc_script_value() == 0 {
                ctx.npc_say(DO_NOT_LUST);
                ctx.add_timer("angel_msg", 6000, angel, 0);
                arm(ctx, "switch_quest", 1000, world);
                ctx.set_npc_script_value(1);
            } else if hp < 0.5 {
                ctx.npc_say(MUST_REMAIN_SEALED);
                ctx.add_timer("angel_teleport", 3000, angel, 0);
                ctx.set_instance_status(world, 10);
                ctx.apply_skill_effects(SEAL_ARCHANGEL_WRATH, 1, angel, ctx.player);
            }
        }
        10 if last && hp < 0.3 => {
            ctx.spawn_instance_group(world, "last_deton");
            deton_goes(ctx, world, DETON_AT_TAUTI);
            deton_says(ctx, world, FIGHTING_FOR_ME);
            arm(ctx, "msg_12", 6000, world);
            ctx.set_instance_status(world, 11);
        }
        11 if last && hp < 0.05 => {
            ctx.npc_set_invul(angel, true);
            ctx.apply_skill_effects(SEAL_ARCHANGEL_WRATH, 1, angel, ctx.player);
            ctx.set_instance_status(world, 12);
            advance(ctx, world, 7, 8);
            arm(ctx, "end_instance", 52_000, world);
            ctx.despawn_instance_group(world, "last_deton");
            ctx.despawn_instance_group(world, "last_archagel");
            for player in ctx.instance_players(world) {
                ctx.play_movie(player, EPIC_TAUTI_SCENE);
            }
        }
        _ => {}
    }
}

/// The timers of the instance, named by it.
fn on_story_timer(ctx: &mut QuestCtx, world: i32, timer: &str) {
    if let Some(&(_, line, next, ms)) = TALK.iter().find(|t| t.0 == timer) {
        deton_says(ctx, world, line);
        if timer == "msg_4" {
            deton_goes(ctx, world, DETON_AT_THE_FLOWERS);
        }
        if ms != 0 {
            arm(ctx, next, ms, world);
        }
        return;
    }
    match timer {
        "check_status" => {
            deton_says(ctx, world, WELCOME);
            if let Some(deton) = ctx.instance_npc(world, DETON) {
                deton_finds_the_leader(ctx, world, deton);
            }
            arm(ctx, "msg_1", 7000, world);
        }
        "spawn_stacato" => {
            stakatos_come(ctx, world);
            arm(ctx, "spawn_stacato_1", 50_000, world);
        }
        "spawn_stacato_1" => {
            stakatos_come(ctx, world);
            arm(ctx, "spawn_stacato_2", 50_000, world);
        }
        "spawn_stacato_2" => {
            stakatos_come(ctx, world);
            ctx.set_instance_status(world, 3);
        }
        "spawn_scorpion" => {
            hunters_come(ctx, world, "flame_scorpion");
            deton_says(ctx, world, SAVE_THIS_DWARF);
            if ctx.roll(10) < 5 {
                ctx.spawn_instance_group(world, "ifrit");
                ctx.instance_screen_message_npc_string(world, IFRIT, TOP_CENTER, 10_000, true, &[]);
            }
        }
        "spawn_golem" => {
            ctx.spawn_instance_group(world, "golem");
            advance(ctx, world, 2, 3);
            deton_says(ctx, world, WHAT_ARE_THESE);
            banner(ctx, world, TERRIFYING_GOLEM);
            arm(ctx, "run_away", 10_000, world);
        }
        "spawn_scarab" => {
            hunters_come(ctx, world, "flame_scarab");
            advance(ctx, world, 2, 4);
            deton_says(ctx, world, SCARABS_SAVE_ME);
            banner(ctx, world, TERRIFYING_SCARAB);
            arm(ctx, "run_away_1", 8000, world);
        }
        "run_away" | "run_away_1" => {
            let (line, ms) = if timer == "run_away" {
                (LEAVE_THEM_TO_YOU, 3500)
            } else {
                (SHOW_YOUR_STRENGTH, 5000)
            };
            deton_says(ctx, world, line);
            deton_goes(ctx, world, DETON_AT_THE_TABLET);
            arm(ctx, "delete_daton", ms, world);
        }
        "delete_daton" => {
            ctx.despawn_instance_group(world, "general");
            ctx.spawn_instance_group(world, "seal_tmbstone");
        }
        "switch_quest" => {
            advance(ctx, world, 6, 7);
            ctx.instance_event_trigger(world, ZONE_LIGHT, true);
        }
        "angel_triger" => {
            ctx.instance_event_trigger(world, ZONE_LIGHT, false);
            ctx.spawn_instance_group(world, "singl_angel");
            arm(ctx, "triger", 3000, world);
        }
        "triger" => {
            ctx.instance_event_trigger(world, SKILL_LIGHT, true);
            arm(ctx, "end_triger", 12_000, world);
            arm(ctx, "clone_1", 1000, world);
            ctx.despawn_instance_group(world, "seal_arngels");
        }
        "end_triger" => ctx.instance_event_trigger(world, SKILL_LIGHT, false),
        "end_instance" => {
            ctx.remove_instance_npcs(world);
            ctx.finish_instance(world, 0);
        }
        _ => {
            if let Some(n) = timer.strip_prefix("clone_").and_then(|n| n.parse().ok()) {
                bring_double(ctx, world, n);
            }
        }
    }
}

impl QuestScript for StoryOfTauti {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "StoryOfTauti"
    }
    fn html_dir(&self) -> &'static str {
        "instances/MysticTavern/StoryOfTauti"
    }
    fn instance_templates(&self) -> &[i32] {
        &[INSTANCE_TAUTI]
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[DETON]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[DETON]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[SEAL_TOMBSTONE, SEAL_ARCHANGEL]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[FLAME_STAKATO, FLAME_SCORPION, SEAL_TOMBSTONE, SEALED_ANGEL]
    }
    fn skill_see_npcs(&self) -> &[i32] {
        &[FLAME_FLOWER, SEAL_TOMBSTONE]
    }
    fn enter_zone_ids(&self) -> &[i32] {
        ENTER_ZONE_IDS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("34170.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let world = ctx.npc_instance();
        if event != "give_map" || ctx.instance_template(world) != INSTANCE_TAUTI || !leads(ctx) {
            return None;
        }
        if !matches!(ctx.instance_status(world), 1 | 4) {
            return Some("34170-01.html".to_string());
        }
        deton_follows(ctx, world, ctx.player);
        None
    }

    /// The flowers the story starts with are withered.
    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32, first_enter: bool) {
        if first_enter && ctx.instance_players(instance_id).len() == 1 {
            for flower in ctx.instance_alive_npcs(instance_id, FLAME_FLOWER) {
                ctx.npc_set_hp_share(flower, 0.2);
            }
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if ctx.npc == 0 {
            let Some((timer, world)) = event.split_once(' ') else {
                return;
            };
            let world: i32 = world.parse().unwrap_or(0);
            if ctx.instance_template(world) == INSTANCE_TAUTI {
                on_story_timer(ctx, world, timer);
            }
            return;
        }
        let (npc, world) = (ctx.npc, ctx.npc_instance());
        if ctx.instance_template(world) != INSTANCE_TAUTI {
            return;
        }
        match event {
            "check_flower" => check_flower(ctx, world),
            "reset_flower" => ctx.set_npc_script_value(0),
            "attack_player" => hunt(ctx, world),
            "angel_msg" => {
                ctx.npc_say(HOW_STUPID);
                ctx.despawn_instance_group(world, "seal_tmbstone");
            }
            "angel_teleport" => {
                ctx.npc_teleport(npc, ANGEL_TELEPORT);
                arm(ctx, "angel_triger", 2000, world);
            }
            "clone_player" => {
                let player = ctx.player;
                if ctx.player_instance() != world {
                    return;
                }
                let crest = ctx
                    .world
                    .objects
                    .get_component::<data::model::Player>(&player)
                    .filter(|p| p.clan_id != 0)
                    .and_then(|p| ctx.world.clans.get(&p.clan_id))
                    .filter(|c| c.crest_id != 0)
                    .map_or(0, |c| c.id);
                if let Some(double) = ctx
                    .world
                    .objects
                    .get_component_mut::<data::model::npc::Npc>(&npc)
                {
                    double.clone_object_id = player;
                    double.crest_clan_id = crest;
                }
                crate::game_loop::npc::introduce_npc(ctx.world, npc);
                if let Some((x, y, z, _)) = ctx.npc_location(npc) {
                    ctx.teleport_to(x, y, z);
                }
                ctx.npc_set_abnormal_visual(player, STUN_VISUAL, true);
                ctx.add_timer("clear_player", 12_000, npc, player);
            }
            "clear_player" => ctx.npc_set_abnormal_visual(ctx.player, STUN_VISUAL, false),
            _ => {}
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != INSTANCE_TAUTI {
            return;
        }
        if ctx.npc_id == SEAL_TOMBSTONE {
            strike_the_tombstone(ctx, world);
        } else {
            strike_the_archangel(ctx, world);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != INSTANCE_TAUTI {
            return;
        }
        let status = ctx.instance_status(world);
        let monsters = ctx.instance_alive_monsters(world).len();
        match ctx.npc_id {
            FLAME_STAKATO if status == 3 && monsters == 0 => {
                ctx.cancel_timer(&format!("end_instance {world}"), 0, 0);
                ui_event(ctx, world, true, 0);
                ctx.set_instance_status(world, 4);
                deton_finds_the_leader(ctx, world, ctx.npc);
                deton_says(ctx, world, STAKATOS_GONE);
                arm(ctx, "msg_7", 7000, world);
            }
            FLAME_SCORPION if status == 5 && monsters < 2 => {
                banner(ctx, world, LEFT_OR_RIGHT);
                arm(ctx, "msg_8", 3000, world);
                ctx.set_instance_status(world, 6);
            }
            SEAL_TOMBSTONE => {
                if let Some(device) = ctx.instance_npc(world, SEAL_DEVICE) {
                    ctx.npc_set_display_effect(device, 3);
                    ctx.npc_do_die(device, ctx.npc);
                }
                banner(ctx, world, DOWN_THIS_WAY);
                deton_goes(ctx, world, DETON_AT_THE_SEAL);
                arm(ctx, "msg_11", 3000, world);
            }
            SEALED_ANGEL => {
                for npc in ctx.spawn_instance_group(world, "last_archagel") {
                    if crate::game_loop::npc::npc_id_of(ctx.world, npc) == Some(SEAL_ARCHANGEL) {
                        ctx.set_npc_script_value_of(npc, LAST);
                        ctx.npc_set_hp_share(npc, 0.5);
                    }
                }
                ctx.open_close_instance_door(world, DOOR, true);
            }
            _ => {}
        }
    }

    fn on_enter_zone(&self, ctx: &mut QuestCtx, creature: i32, zone_id: i32) {
        let world = crate::game_loop::helpers::instance_of(ctx.world, creature);
        if ctx.instance_template(world) != INSTANCE_TAUTI || ctx.player == 0 {
            return;
        }
        let next = match (zone_id, ctx.instance_status(world)) {
            (START_ZONE, 0) => {
                arm(ctx, "check_status", 21_000, world);
                1
            }
            (FLAME_FLOWER_ZONE, 1) if leads(ctx) => {
                if let Some(deton) = ctx.instance_npc(world, DETON) {
                    ctx.npc_stop_follow(deton);
                }
                arm(ctx, "msg_4", 7000, world);
                banner(ctx, world, ITS_A_FLAME_FLOWER);
                ui_event(ctx, world, false, 180);
                arm(ctx, "end_instance", 190_000, world);
                arm(ctx, "spawn_stacato", 5000, world);
                2
            }
            (SCORPION_ZONE, 4) => {
                banner(ctx, world, A_CROSSROADS);
                deton_says(ctx, world, EERIE_FEELING);
                arm(ctx, "spawn_scorpion", 5000, world);
                5
            }
            (GOLEM_ZONE, 6) => {
                deton_says(ctx, world, LOOKS_BETTER);
                arm(ctx, "spawn_golem", 7000, world);
                7
            }
            (SCARAB_ZONE, 6) => {
                deton_says(ctx, world, FEELS_SAFER);
                arm(ctx, "spawn_scarab", 7000, world);
                7
            }
            (TOMBSTONE_ZONE, 7) => {
                banner(ctx, world, A_SEALED_TABLET);
                8
            }
            (ANGEL_ZONE, 8) => {
                banner(ctx, world, AGAINST_THEMSELVES);
                ctx.spawn_instance_group(world, "seal_arngels");
                9
            }
            _ => return,
        };
        ctx.set_instance_status(world, next);
    }

    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, _skill_level: i32, _targets: &[i32]) {
        let (npc, world) = (ctx.npc, ctx.npc_instance());
        if ctx.instance_template(world) != INSTANCE_TAUTI {
            return;
        }
        if ctx.npc_id == FLAME_FLOWER {
            // Healed to the full, it is picked.
            if ctx.instance_status(world) < 5 && ctx.npc_hp_ratio() >= 1.0 {
                let picker = ctx.player_name();
                ctx.instance_screen_message_npc_string(
                    world,
                    LOOK_INSIDE_YOUR_BAG,
                    BOTTOM_RIGHT,
                    10_000,
                    false,
                    &[&picker],
                );
                ctx.give_items(FLAME_FLOWER_BUD, 1);
                ctx.delete_npc_of(npc);
            }
            return;
        }
        if skill_id != SUMMON_FLAME_FLOWER {
            return;
        }
        let Some(at) = ctx.npc_location(ctx.player) else {
            return;
        };
        let Some(flower) = ctx.add_spawn(FLAME_FLOWER, at, false, 60_000, world) else {
            return;
        };
        ctx.npc_set_hp_share(flower, 0.2);
        if crate::game_loop::space::distance::within_3d(ctx.world, flower, npc, 500.0) {
            // `tryToEffect`: a level more than it bears.
            let borne = ctx
                .world
                .objects
                .get_component::<Buffs>(&npc)
                .and_then(|b| b.0.iter().find(|b| b.skill_id == DECREASE_PDEF))
                .map_or(0, |b| b.skill_level);
            ctx.npc_do_cast(flower, npc, (DECREASE_PDEF, (borne + 1).min(3)));
        }
    }
}
