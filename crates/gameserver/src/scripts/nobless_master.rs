//! Noblesse Master (`custom/NoblessMaster/NoblessMaster.java`) — a custom NPC
//! that grants nobless outright to any character at the configured level,
//! for the configured item price (`ItemId` / `ItemCount`, none on this dist),
//! optionally handing over the Noblesse Tiara with it. `LevelRewarded` picks
//! the noble level: 1 noble, 2 exalted.
//!
//! Gated on `Custom/NoblessMaster.ini`'s `Enabled` (**False** on this dist), and
//! **reachable only if spawned**: the npc template (1003000 "Kadmos") ships in
//! `stats/npcs/custom/`, but no spawn file places it, so an untouched dist can
//! only meet him through `//spawn 1003000`. Java is in exactly the same
//! position — the script registers against an id nothing spawns.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub struct NoblessMaster;

/// Java `NoblessMaster.NOBLESS_TIARA`.
const NOBLESS_TIARA: i32 = 7694;
/// `Config.NOBLESS_MASTER_NPCID`'s dist value. The script's registration list
/// has to be a compile-time slice, so the id is fixed here rather than read
/// from the config; the *behaviour* still honours every other key, and an
/// operator who repoints `NpcId` gets a documented no-op instead of a crash.
const NOBLESS_MASTER: i32 = 1003000;

impl QuestScript for NoblessMaster {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "NoblessMaster"
    }
    fn html_dir(&self) -> &'static str {
        "custom/NoblessMaster"
    }
    fn start_npcs(&self) -> &[i32] {
        &[NOBLESS_MASTER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[NOBLESS_MASTER]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[NOBLESS_MASTER]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("1003000.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        // Java's `onEvent` opens with the master gate, so a disabled master
        // answers nothing at all rather than falling through to a page.
        if !ctx.world.cfg.custom_npc.nobless_master_enabled {
            return None;
        }
        if event != "noblesse" {
            return None;
        }
        let (is_noble, level) = ctx
            .world
            .objects
            .get_component::<crate::model::Player>(&ctx.player)
            .map(|p| (p.is_noble, p.level))
            .unwrap_or((false, 0));
        if is_noble {
            return Some("1003000-3.htm".to_string());
        }
        if level < ctx.world.cfg.custom_npc.nobless_master_level {
            return Some("1003000-2.htm".to_string());
        }
        let (item_id, item_count) = (
            ctx.world.cfg.custom_npc.nobless_master_item_id,
            ctx.world.cfg.custom_npc.nobless_master_item_count,
        );
        if item_count > 0 {
            if ctx.quest_items_count(item_id) < item_count {
                use crate::network::server_packets::{SmParam, sm_ids, system_message_with};
                crate::game_loop::helpers::send_to_player(
                    ctx.world,
                    ctx.player,
                    system_message_with(
                        sm_ids::YOU_NEED_S2_S1_S,
                        &[SmParam::ItemName(item_id), SmParam::Long(item_count)],
                    ),
                );
                return Some("1003000-4.htm".to_string());
            }
            ctx.take_items(item_id, item_count);
        }
        if ctx.world.cfg.custom_npc.nobless_master_tiara {
            ctx.give_items(NOBLESS_TIARA, 1);
        }
        // `setNobleLevel(LevelRewarded)`. The port keeps the level as two
        // flags: 1 is the shared noble setter, which also grants the noble
        // skill tree and refreshes the client (`//setnoble` uses it too); 2
        // and above is the Exalted setter on top of it; 0 grants nothing, as
        // Java's `setNobleLevel(0)` does.
        match ctx.world.cfg.custom_npc.nobless_master_level_rewarded {
            i32::MIN..=0 => crate::game_loop::admin::hero::set_noble(ctx.world, ctx.player, false),
            1 => crate::game_loop::admin::hero::set_noble(ctx.world, ctx.player, true),
            _ => ctx.set_exalted(),
        }
        ctx.play_sound("ItemSound.quest_finish");
        Some("1003000-1.htm".to_string())
    }
}
