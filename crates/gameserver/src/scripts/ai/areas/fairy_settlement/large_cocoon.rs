//! The cocoons of the Fairy Settlement — port of
//! `dist/game/data/scripts/ai/areas/FairySettlement/LargeCocoon/`. Each is
//! spawned with its violent guards around it, and breaking it lets out a
//! Contaminated Cocoon or three more, the enraged kind after a powerful
//! attack. Quest 10305 counts the cocoons broken.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10305_unstoppable_futile_efforts as q10305;

const COCOON: i32 = 32919;
const LARGE_COCOON: i32 = 32920;
const LARGE_CONTAMINATED_COCOON: i32 = 19394;
const COCOON_DESTROYER: i32 = 19294;
const WARRIOR: i32 = 22867;
const ROGUE: i32 = 22875;
const KNIGHT: i32 = 22883;
const WIZARD: i32 = 22891;
const SUMMONER: i32 = 22899;
const WITCH: i32 = 22907;
/// From a Violent fairy's id to the Slightly Enraged one's.
const TO_ENRAGED: i32 = 3;

/// What stands 270 and 230 off the cocoon: east, and west or north.
const EAST: [[i32; 2]; 6] = [
    [WARRIOR, ROGUE],
    [KNIGHT, ROGUE],
    [WARRIOR, KNIGHT],
    [SUMMONER, WARRIOR],
    [WITCH, SUMMONER],
    [SUMMONER, WITCH],
];
const WEST_AND_NORTH: [[i32; 2]; 6] = [
    [ROGUE, WARRIOR],
    [KNIGHT, ROGUE],
    [WARRIOR, KNIGHT],
    [SUMMONER, WIZARD],
    [WITCH, SUMMONER],
    [WIZARD, WITCH],
];
/// What a broken cocoon lets out.
const INSIDE: [[i32; 3]; 6] = [
    [WARRIOR, ROGUE, WIZARD],
    [KNIGHT, WITCH, SUMMONER],
    [WARRIOR, WIZARD, WITCH],
    [ROGUE, WARRIOR, ROGUE],
    [WIZARD, SUMMONER, WITCH],
    [KNIGHT, KNIGHT, WITCH],
];

pub struct LargeCocoon;

/// Breaks the cocoon; what was inside goes for `attacker`.
fn break_open(ctx: &mut QuestCtx, attacker: i32, powerful: bool) {
    let cocoon = ctx.npc;
    let Some(place) = ctx.npc_location(cocoon) else {
        return;
    };
    ctx.with_player_quest(attacker, q10305::QUEST_NAME, q10305::cocoon_broken);
    if ctx.roll(3) < 1 {
        ctx.add_spawn(LARGE_CONTAMINATED_COCOON, place, false, 30_000, 0);
    } else {
        for fairy in INSIDE[ctx.roll(6) as usize] {
            let fairy = fairy + if powerful { TO_ENRAGED } else { 0 };
            if let Some(npc) = ctx.add_spawn(fairy, place, false, 90_000, 0) {
                ctx.npc_attack_player_desire(npc, attacker);
            }
        }
    }
    ctx.delete_npc();
}

impl QuestScript for LargeCocoon {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "LargeCocoon"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/FairySettlement/LargeCocoon"
    }
    fn start_npcs(&self) -> &[i32] {
        &[COCOON, LARGE_COCOON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[COCOON, LARGE_COCOON]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[COCOON, LARGE_COCOON]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[COCOON, LARGE_COCOON]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[LARGE_COCOON]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if let "attack" | "attackPowerful" = event {
            break_open(ctx, ctx.player, event == "attackPowerful");
        }
        None
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        break_open(ctx, ctx.killing_playable(), false);
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let Some((x, y, z, heading)) = ctx.npc_location(ctx.npc) else {
            return;
        };
        if ctx.roll(3) < 1 {
            ctx.add_spawn(COCOON_DESTROYER, (x + 120, y, z, heading), false, 0, 0);
        }
        for (pairs, dx, dy) in [
            (&EAST, 1, 0),
            (&WEST_AND_NORTH, -1, 0),
            (&WEST_AND_NORTH, 0, 1),
        ] {
            let pair = pairs[ctx.roll(6) as usize];
            for (fairy, off) in pair.into_iter().zip([270, 230]) {
                let place = (x + dx * off, y + dy * off, z, heading);
                ctx.add_spawn(fairy, place, false, 0, 0);
            }
        }
    }
}
