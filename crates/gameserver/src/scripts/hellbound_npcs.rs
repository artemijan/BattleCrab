//! `ai/areas/Hellbound`: the messenger to the Ivory Tower and the citadel
//! teleporters.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const MESSENGER: i32 = 34196;
const IVORY_TOWER: (i32, i32, i32) = (86722, 15389, -3515);
const MINIMUM_LEVEL: i32 = 85;

/// `HellboundMessenger/HellboundMessenger`: level 85 and up go to the Ivory
/// Tower.
pub struct HellboundMessenger;

impl QuestScript for HellboundMessenger {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "HellboundMessenger"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/Hellbound/HellboundMessenger"
    }
    fn start_npcs(&self) -> &[i32] {
        &[MESSENGER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[MESSENGER]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[MESSENGER]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("34196-01.htm".to_string())
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if ctx.npc_id != MESSENGER || event != "teleport" {
            return None;
        }
        if ctx.player_level() < MINIMUM_LEVEL {
            return Some("34196-02.htm".to_string());
        }
        let (x, y, z) = IVORY_TOWER;
        ctx.teleport_to(x, y, z);
        None
    }
}

const TELEPORT: i32 = 34244;
const CAPTURE_DEVICE: i32 = 34245;
const CITADEL_LOCATIONS: [(i32, i32, i32); 11] = [
    (-10717, 282642, -13824),
    (-12071, 272965, -9032),
    (-12454, 284135, -15872),
    (-12714, 272944, -12104),
    (-12828, 284197, -9728),
    (-14219, 282404, -11776),
    (-21343, 282630, -15872),
    (-21368, 282680, -9728),
    (-21376, 282658, -11776),
    (-21405, 282671, -13824),
    (16679, 244326, 10496),
];

/// `CitadelTeleport/CitadelTeleport`: a random citadel spot, for anyone.
pub struct CitadelTeleport;

impl QuestScript for CitadelTeleport {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "CitadelTeleport"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/Hellbound/CitadelTeleport"
    }
    fn start_npcs(&self) -> &[i32] {
        &[TELEPORT, CAPTURE_DEVICE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[TELEPORT, CAPTURE_DEVICE]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[TELEPORT, CAPTURE_DEVICE]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.htm", ctx.npc_id))
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "teleport" {
            return None;
        }
        let (x, y, z) = CITADEL_LOCATIONS[ctx.roll(CITADEL_LOCATIONS.len() as i32) as usize];
        ctx.teleport_to(x, y, z);
        None
    }
}
