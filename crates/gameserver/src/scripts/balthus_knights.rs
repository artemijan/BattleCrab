//! The Balthus Knights who send a command channel to a grand boss:
//! `ai/areas/DragonValley/Fellow/Fellow` (Antharas' heart) and
//! `ai/areas/TowerOfInsolence/Ateld/Ateld` (Baium's floor). One Java shape:
//! a channel of 27 to 300, asked by its leader, is sent, members above
//! level 70 only; the knight calls for mercenaries every 30 seconds.
//! Neither has a spawn on this dist.

use crate::game_loop::quests::{QuestCtx, QuestScript};

/// `LET_S_JOIN_OUR_FORCES_AND_FACE_THIS_TOGETHER`,
/// `BALTHUS_KNIGHTS_ARE_LOOKING_FOR_MERCENARIES`.
const TEXT: [i32; 2] = [1_803_685, 1_803_684];
const CHAT_TIMER: &str = "CHAT_TIMER";

/// `onSpawn`: the first call after 5 seconds.
fn start_chat(ctx: &mut QuestCtx) {
    let npc = ctx.npc;
    ctx.add_timer(CHAT_TIMER, 5000, npc, 0);
}

/// `CHAT_TIMER`: a random call, then again in 30 seconds.
fn chat(ctx: &mut QuestCtx, event: &str) {
    if event == CHAT_TIMER {
        let text = TEXT[ctx.roll(TEXT.len() as i32) as usize];
        ctx.npc_say(text);
        let npc = ctx.npc;
        ctx.add_timer(CHAT_TIMER, 30_000, npc, 0);
    }
}

/// The channel teleport, `refusal` for anyone but the leader of a channel of
/// 27 to 300.
fn send_channel(ctx: &mut QuestCtx, refusal: &str, (x, y, z): (i32, i32, i32)) -> Option<String> {
    let Some((leader, members)) = ctx.command_channel() else {
        return Some(refusal.to_string());
    };
    if leader != ctx.player || members.len() < 27 || members.len() > 300 {
        return Some(refusal.to_string());
    }
    for member in members {
        let level = ctx
            .world
            .objects
            .get_component::<crate::model::Player>(&member)
            .map_or(0, |p| p.level);
        if level > 70 {
            crate::game_loop::combat::death::teleport_player(ctx.world, member, x, y, z);
        }
    }
    None
}

const FELLOW: i32 = 31713;

pub struct Fellow;

impl QuestScript for Fellow {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Fellow"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/DragonValley/Fellow"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[FELLOW]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[FELLOW]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[FELLOW]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("31713.html".to_string())
    }
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        start_chat(ctx);
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        chat(ctx, event);
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "teleToAntharas" {
            return None;
        }
        send_channel(ctx, "31713-01.html", (154376, 121290, -3807))
    }
}

const ATELD: i32 = 31714;

pub struct Ateld;

impl QuestScript for Ateld {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Ateld"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/TowerOfInsolence/Ateld"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ATELD]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[ATELD]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[ATELD]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("31714.html".to_string())
    }
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        start_chat(ctx);
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        chat(ctx, event);
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "teleToBaium" {
            return None;
        }
        send_channel(ctx, "31714-01.html", (115322, 16756, 9012))
    }
}
