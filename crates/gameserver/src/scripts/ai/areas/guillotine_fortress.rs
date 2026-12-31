//! The Guillotine Fortress — port of `GuillotineFortress.java` and
//! `Spirit.java` in `dist/game/data/scripts/ai/areas/GuillotineFortress/`:
//! the executed shield themselves, leave the Proof of Survival that calls
//! Scaldisect the Furious, and three spirits lament.
//!
//! F222: a broken Chaos Shield was announced again at every blow after, to
//! everyone around each member of the party.

use crate::game_loop::helpers::send_to_player;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::ex_show_screen_message_npc_string;

/// Those who were executed here; 23242–23245 are the fortress' guests.
pub const EXECUTED: [i32; 11] = [
    23199, 23200, 23201, 23202, 23203, 23204, 23205, 23206, 23207, 23208, 23209,
];
pub const SCALDISECT: i32 = 23212;
const MONSTERS: [i32; 16] = [
    23199, 23200, 23201, 23202, 23203, 23204, 23205, 23206, 23207, 23208, 23209, SCALDISECT, 23242,
    23243, 23244, 23245,
];
const CHAOS_SHIELD: (i32, i32) = (15208, 9);
const PROOF_OF_SURVIVAL: i32 = 34898;
const CHAOS_SHIELD_BREAKTHROUGH: i32 = 1_801_773;
const BOTTOM_CENTER: i32 = 7;

/// The script value of a monster whose shield is up, and broken.
const SHIELDED: i32 = 1;
const BROKEN: i32 = 2;

pub struct GuillotineFortress;

impl QuestScript for GuillotineFortress {
    fn id(&self) -> i32 {
        // An AI, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "GuillotineFortress"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/GuillotineFortress"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn attack_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let (npc, player) = (ctx.npc, ctx.player);
        if player == 0 {
            return;
        }
        let healthy = ctx.hp_fraction_of(npc) > 0.85;
        match ctx.npc_script_value() {
            SHIELDED if !healthy => {
                ctx.set_npc_script_value(BROKEN);
                ctx.stop_skill_effects(npc, CHAOS_SHIELD.0);
                for member in ctx.players_for_each(true, false) {
                    let line = ex_show_screen_message_npc_string(
                        CHAOS_SHIELD_BREAKTHROUGH,
                        BOTTOM_CENTER,
                        10_000,
                        &[],
                    );
                    send_to_player(ctx.world, member, line);
                }
            }
            0 if healthy => {
                ctx.npc_do_cast(npc, npc, CHAOS_SHIELD);
                ctx.set_npc_script_value(SHIELDED);
            }
            _ => {}
        }
        if ctx.quest_items_count(PROOF_OF_SURVIVAL) > 0
            && ctx.roll(100) < 1
            && let Some((x, y, z)) = crate::game_loop::space::position::pos_of(ctx.world, player)
        {
            ctx.add_spawn(SCALDISECT, (x, y, z, 0), true, 120_000, 0);
            ctx.take_items(PROOF_OF_SURVIVAL, 1);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.roll(100) < 5 {
            ctx.give_items(PROOF_OF_SURVIVAL, 1);
        }
    }
}

const LAMENT: &str = "SPAM_TEXT";
/// How far a lament carries.
const LAMENT_RADIUS: f64 = 1000.0;

/// The executed maiden, the tortured dwarf and the one burned alive.
pub struct Spirit;

impl QuestScript for Spirit {
    fn id(&self) -> i32 {
        // An AI, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "Spirit"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/GuillotineFortress"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[33682, 33683, 33684]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.add_repeating_timer(LAMENT, 50_000, ctx.npc, 0);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, _event: &str) {
        // Their lines follow each other in the client's table.
        let (first, count) = match ctx.npc_id {
            33682 => (1_801_495, 12),
            33683 => (1_801_507, 9),
            _ => (1_801_516, 11),
        };
        let line = first + ctx.roll(count);
        // `broadcastSay(NPC_GENERAL, line, 1000)`: heard within 1000, not
        // the usual 1250.
        crate::game_loop::npc::say::npc_say_within(ctx.world, ctx.npc, line, LAMENT_RADIUS);
    }
}
