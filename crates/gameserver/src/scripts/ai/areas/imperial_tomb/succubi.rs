//! The succubi of the Imperial Tomb and the Shrine of Loyalty — port of
//! `ai/areas/ImperialTomb/BloodySuccubus.java`: what they say once struck,
//! every few seconds, and what they say at the end.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use commons::unsigned::ToUnsigned;

struct Succubus {
    npc: i32,
    fights: &'static [i32],
    falls: &'static [i32],
}

const SUCCUBI: [Succubus; 5] = [
    // The Bloody Succubus
    Succubus {
        npc: 23185,
        fights: &[1_802_521, 1_801_235, 1_801_237, 1_801_236, 1_801_239],
        falls: &[1_800_095, 1_801_242, 1_801_241, 1_801_243],
    },
    // of Death
    Succubus {
        npc: 23191,
        fights: &[1_801_245, 1_801_248, 1_801_246, 1_801_249, 1_801_247],
        falls: &[1_801_252, 1_801_250, 1_801_251],
    },
    // of Darkness
    Succubus {
        npc: 23192,
        fights: &[1_801_256, 1_801_253, 1_801_254, 1_801_257],
        falls: &[1_801_260, 1_801_259, 1_801_261, 1_801_258],
    },
    // of Lunacy
    Succubus {
        npc: 23197,
        fights: &[1_801_263, 1_801_266, 1_801_267, 1_801_264, 1_801_267],
        falls: &[1_801_270, 1_801_265, 1_801_269, 1_801_268],
    },
    // of Silence
    Succubus {
        npc: 23198,
        fights: &[
            1_801_273, 1_801_275, 1_801_271, 1_801_276, 1_801_274, 1_801_272,
        ],
        falls: &[1_801_277, 1_801_278, 1_801_279],
    },
];
const IDS: [i32; 5] = [23185, 23191, 23192, 23197, 23198];

fn say(ctx: &mut QuestCtx, which: fn(&Succubus) -> &'static [i32]) {
    let npc_id = ctx.npc_id;
    if let Some(lines) = SUCCUBI.iter().find(|s| s.npc == npc_id).map(which) {
        let line = *ctx.pick(lines);
        ctx.npc_say(line);
    }
}

pub struct BloodySuccubus;

impl QuestScript for BloodySuccubus {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "BloodySuccubus"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/ImperialTomb"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn attack_npcs(&self) -> &[i32] {
        &IDS
    }

    fn kill_npcs(&self) -> &[i32] {
        &IDS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        if !ctx.has_timer("say", ctx.npc, 0) {
            let period = (ctx.roll(5).to_u64() + 3) * 1000;
            ctx.add_repeating_timer("say", period, ctx.npc, 0);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        ctx.cancel_timer("say", ctx.npc, 0);
        say(ctx, |s| s.falls);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, _event: &str) {
        if ctx.npc_location(ctx.npc).is_none() || ctx.is_oid_dead(ctx.npc) {
            ctx.cancel_timer("say", ctx.npc, 0);
            return;
        }
        say(ctx, |s| s.fights);
    }
}
