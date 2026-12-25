//! The Mystic Tavern's story of Freya (instance template 263) — port of
//! `dist/game/data/scripts/instances/MysticTavern/StoryOfFreya/`: the sage
//! Sayan sends the party for ten crystal shards into the Summer Labyrinth, to
//! thaw Princess Melissa, and Freya is what comes of it.
//!
//! F252: every press on Sayan's last page moved quest 835 on, so a party could
//! do without the labyrinth, or pass the end and never finish; here each step
//! moves it once, and Sayan waits for the shards of all, as the page says. The
//! way back from Sirra took the leader alone. Captain Kanna opened the door
//! while somebody was missing. The labyrinth's arrival was off by the number of
//! the instance. The knights were looked for among another kind of NPC, so the
//! Ice Knight had nobody to fight.

use crate::game_loop::npc::npc_id_of;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::instances::mystic_tavern::INSTANCE_FREYA;

const SAYAN: i32 = 34172;
const KANNA: i32 = 34173;
const SIRRA: i32 = 34174;
const KNIGHT: i32 = 34175;
const FROST_GOLEM: i32 = 23686;
const GLACIER_FROSTBRINGER: i32 = 23687;
const FROST_KNIGHT: i32 = 23688;
const FREYA: i32 = 23689;
const ICE_KNIGHT: i32 = 23703;
const GLACIER_GOLEM: i32 = 23718;

const ICE_CRYSTAL_SHARD: i32 = 46594;
const CASTLE: (i32, i32, i32) = (212_410, -46728, -11225);
const LABYRINTH: (i32, i32, i32) = (213_145, -43145, -872);
const CASTLE_DOOR: i32 = 26_160_602;
const FREYA_SNOW: i32 = 26_160_228;
const EPIC_FREYA_SCENE: i32 = 115;
/// "Ice Knights got in. Defeat the Ice Knights."
const ICE_KNIGHTS_GOT_IN: i32 = 1_803_208;
/// "An intense cold is coming. Look around."
const INTENSE_COLD: i32 = 1_803_260;
const TOP_CENTER: i32 = 2;

const Q835: &str = "Q00835_PitiableMelisa";
/// Set once the thaw has begun.
const THAW: &str = "thaw";

pub struct StoryOfFreya;

fn party_near(ctx: &QuestCtx) -> Vec<i32> {
    let range = ctx.world.cfg.character.alt_party_range;
    let mut members = ctx.party_members();
    members.retain(|&m| ctx.in_range_of_npc(m, range, true));
    members
}

/// `QuestProgress`: quest 835 on from `cond`.
fn advance(ctx: &mut QuestCtx, members: &[i32], cond: i32) {
    for &member in members {
        ctx.with_player_quest(member, Q835, |q| {
            if q.is_cond(cond) {
                q.set_cond(cond + 1, true);
            }
        });
    }
}

fn take_to(ctx: &mut QuestCtx, members: &[i32], (x, y, z): (i32, i32, i32)) {
    let asker = ctx.player;
    for &member in members {
        ctx.retarget(member);
        ctx.teleport_to(x, y, z);
    }
    ctx.retarget(asker);
}

fn arm(ctx: &mut QuestCtx, timer: &str, ms: u64, world: i32) {
    ctx.add_timer(&format!("{timer} {world}"), ms, 0, 0);
}

/// Helpers around the struck NPC, for five minutes.
fn call(ctx: &mut QuestCtx, world: i32, helper: i32, many: i32) {
    if ctx.npc_script_value() != 0 {
        return;
    }
    ctx.set_npc_script_value(1);
    let Some((x, y, z, _)) = ctx.npc_location(ctx.npc) else {
        return;
    };
    for _ in 0..many {
        let at = (
            x + ctx.roll(201) - 100,
            y + ctx.roll(201) - 100,
            z,
            ctx.roll(64000),
        );
        if let Some(helper) = ctx.add_spawn(helper, at, false, 300_000, world) {
            ctx.npc_attack_player_desire(helper, ctx.player);
        }
    }
}

fn stands_in(ctx: &QuestCtx, zone: i32) -> bool {
    crate::game_loop::npc::bosses::common::in_boss_zone_strict(ctx.world, zone, ctx.npc)
}

impl QuestScript for StoryOfFreya {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "StoryOfFreya"
    }
    fn html_dir(&self) -> &'static str {
        "instances/MysticTavern/StoryOfFreya"
    }
    fn instance_templates(&self) -> &[i32] {
        &[INSTANCE_FREYA]
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SAYAN, KANNA, SIRRA]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[SAYAN, KANNA, SIRRA]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[FROST_GOLEM, GLACIER_FROSTBRINGER, FREYA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[FROST_GOLEM, GLACIER_FROSTBRINGER, FREYA]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != INSTANCE_FREYA {
            return None;
        }
        let page = match (ctx.npc_id, ctx.instance_status(world)) {
            (SAYAN, 0) => "34172.html",
            (SAYAN, _) => "34172-05.html",
            (KANNA, 0) => "34173.html",
            (KANNA, _) => "34173-01.html",
            _ => "34174.html",
        };
        Some(page.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != INSTANCE_FREYA {
            return None;
        }
        let status = ctx.instance_status(world);
        let leads = ctx.leads_party();
        let page = match (ctx.npc_id, event) {
            (SAYAN, "34172-02.html" | "34172-03.html") => event,
            (SAYAN, "34172-01.html") if leads => event,
            (SAYAN, "34172-01.html") => "34172-04.html",
            (SAYAN, "34172-06.html") => {
                let everyone = ctx.instance_players(world);
                let missing =
                    |ctx: &mut QuestCtx, m| ctx.with_player_quest(m, Q835, |q| q.is_cond(2));
                if !leads
                    || status == 0
                    || everyone.into_iter().any(|m| missing(ctx, m) == Some(true))
                {
                    "34172-04.html"
                } else {
                    let members = party_near(ctx);
                    advance(ctx, &members, 3);
                    event
                }
            }
            (SAYAN, "startInstance") => {
                if leads && status == 0 {
                    ctx.set_instance_status(world, 1);
                    let members = party_near(ctx);
                    advance(ctx, &members, 1);
                    take_to(ctx, &members, LABYRINTH);
                    if ctx.roll(10) < 5 {
                        ctx.spawn_instance_group(world, "knight");
                        ctx.instance_screen_message_npc_string(
                            world,
                            ICE_KNIGHTS_GOT_IN,
                            TOP_CENTER,
                            20_000,
                            true,
                            &[],
                        );
                        arm(ctx, "startAttack", 2000, world);
                    } else {
                        ctx.spawn_instance_group(world, "knightSolo");
                    }
                }
                return None;
            }
            (SAYAN, "startFreya") => {
                if leads && status != 0 && ctx.instance_param(world, THAW) == 0 {
                    ctx.set_instance_param(world, THAW, 1);
                    ctx.despawn_instance_group(world, "general");
                    for player in ctx.instance_players(world) {
                        ctx.play_movie(player, EPIC_FREYA_SCENE);
                    }
                    arm(ctx, "freyaSpawn", 20_000, world);
                }
                return None;
            }
            (KANNA, "openDoor") if status == 0 => {
                if !leads {
                    "34173-03.html"
                } else if ctx
                    .party_members()
                    .into_iter()
                    .any(|m| !ctx.in_range_of_npc(m, 300, true))
                {
                    "34173-02.html"
                } else {
                    ctx.open_close_instance_door(world, CASTLE_DOOR, true);
                    arm(ctx, "closeDoor", 60_000, world);
                    return None;
                }
            }
            (KANNA, "openDoor") => {
                if ctx.quest_items_count(ICE_CRYSTAL_SHARD) < 10 {
                    "34173-03.html"
                } else {
                    ctx.open_close_instance_door(world, CASTLE_DOOR, true);
                    arm(ctx, "closeDoor", 30_000, world);
                    return None;
                }
            }
            (KANNA, "summerLabirynth") => {
                if status != 0 {
                    take_to(ctx, &[ctx.player], LABYRINTH);
                }
                return None;
            }
            (SIRRA, "backCastle") if leads => {
                let members = party_near(ctx);
                take_to(ctx, &members, CASTLE);
                return None;
            }
            (SIRRA, "backCastle") => "34174-01.html",
            _ => return None,
        };
        Some(page.to_string())
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let Some((timer, world)) = event.split_once(' ') else {
            return;
        };
        let world: i32 = world.parse().unwrap_or(0);
        if ctx.instance_template(world) != INSTANCE_FREYA {
            return;
        }
        match timer {
            "closeDoor" => ctx.open_close_instance_door(world, CASTLE_DOOR, false),
            "startAttack" => {
                let Some(ice_knight) = ctx.instance_npc(world, ICE_KNIGHT) else {
                    return;
                };
                // The Knights within 300 of him; a 1-point blow each way so
                // each hates the other, then the Knight's attack order.
                let knights: Vec<i32> = ctx
                    .visible_npcs(ice_knight, Some(300))
                    .into_iter()
                    .filter(|&n| npc_id_of(ctx.world, n) == Some(KNIGHT))
                    .collect();
                for knight in knights {
                    ctx.npc_set_invul(knight, true);
                    ctx.npc_reduce_current_hp(ice_knight, 1.0, knight);
                    ctx.npc_reduce_current_hp(knight, 1.0, ice_knight);
                    ctx.npc_attack_desire(knight, ice_knight);
                }
            }
            "freyaSpawn" => {
                for npc in ctx.spawn_instance_group(world, "freya") {
                    if npc_id_of(ctx.world, npc) == Some(FREYA) {
                        ctx.npc_set_hp_share(npc, 0.5);
                    }
                }
                ctx.instance_event_trigger(world, FREYA_SNOW, true);
            }
            "finishInstance" => ctx.finish_instance(world, 0),
            _ => {}
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != INSTANCE_FREYA {
            return;
        }
        match ctx.npc_id {
            FROST_GOLEM if stands_in(ctx, 80013) || stands_in(ctx, 80018) => {
                call(ctx, world, FROST_KNIGHT, 6);
            }
            FROST_GOLEM if stands_in(ctx, 80015) => call(ctx, world, GLACIER_GOLEM, 8),
            GLACIER_FROSTBRINGER => call(ctx, world, FROST_KNIGHT, 4),
            FREYA => call(ctx, world, FROST_KNIGHT, 6),
            _ => {}
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != INSTANCE_FREYA {
            return;
        }
        match ctx.npc_id {
            FROST_GOLEM => {
                if stands_in(ctx, 80014) {
                    ctx.spawn_instance_group(world, "buffalo");
                }
                if stands_in(ctx, 80016) && ctx.instance_status(world) == 1 {
                    ctx.set_instance_status(world, 2);
                    ctx.instance_screen_message_npc_string(
                        world,
                        INTENSE_COLD,
                        TOP_CENTER,
                        7000,
                        true,
                        &[],
                    );
                    ctx.spawn_instance_group(world, "panthera");
                }
                if stands_in(ctx, 80017) {
                    ctx.spawn_instance_group(world, "ursus");
                }
            }
            GLACIER_FROSTBRINGER => {
                if let Some(at) = ctx.npc_location(ctx.npc) {
                    ctx.add_spawn(SIRRA, at, false, 120_000, world);
                }
            }
            _ => {
                arm(ctx, "finishInstance", 5000, world);
                let members = party_near(ctx);
                advance(ctx, &members, 4);
            }
        }
    }
}
