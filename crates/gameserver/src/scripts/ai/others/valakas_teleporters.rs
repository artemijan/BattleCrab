use crate::game_loop::npc::bosses::valakas;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const KLEIN: i32 = 31540;
const HEART: i32 = 31385;
const CUBE: i32 = 31759;
const GATE_A: i32 = 31384;
const GATE_B: i32 = 31686;
const GATE_C: i32 = 31687;

const TALK_NPCS: &[i32] = &[KLEIN, HEART, CUBE, GATE_A, GATE_B, GATE_C];

pub struct ValakasTeleporters;

impl QuestScript for ValakasTeleporters {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ValakasTeleporters"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/ValakasTeleporters"
    }
    fn start_npcs(&self) -> &[i32] {
        TALK_NPCS
    }
    fn talk_npcs(&self) -> &[i32] {
        TALK_NPCS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        match ctx.npc_id {
            HEART => valakas::heart_enter(ctx.world, ctx.player).map(str::to_string),
            KLEIN => Some(valakas::klein_status_html(ctx.world).to_string()),
            CUBE => {
                valakas::teleport_out(ctx.world, ctx.player);
                None
            }
            GATE_A => {
                crate::game_loop::npc::doors::set_door_by_id(ctx.world, 25_140_004, true);
                None
            }
            GATE_B => {
                crate::game_loop::npc::doors::set_door_by_id(ctx.world, 25_140_005, true);
                None
            }
            GATE_C => {
                crate::game_loop::npc::doors::set_door_by_id(ctx.world, 25_140_006, true);
                None
            }
            _ => None,
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "31540" {
            return valakas::enter_hall_of_flames(ctx.world, ctx.player).map(str::to_string);
        }
        None
    }
}
