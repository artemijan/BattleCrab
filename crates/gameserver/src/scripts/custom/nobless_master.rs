use crate::game_loop::quests::{QuestCtx, QuestScript};

pub struct NoblessMaster;

const NOBLESS_TIARA: i32 = 7694;
/// The NPC id is fixed here: changing `NpcId` in the config does not move the
/// script.
const NOBLESS_MASTER: i32 = 1_003_000;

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
        if !ctx.world.cfg.nobless_master.enabled {
            return None;
        }
        if event != "noblesse" {
            return None;
        }
        let (is_noble, level) = ctx
            .world
            .objects
            .get_component::<data::model::Player>(&ctx.player)
            .map_or((false, 0), |p| (p.is_noble, p.level));
        if is_noble {
            return Some("1003000-3.htm".to_string());
        }
        if level < ctx.world.cfg.nobless_master.level {
            return Some("1003000-2.htm".to_string());
        }
        let (item_id, item_count) = (
            ctx.world.cfg.nobless_master.item_id,
            ctx.world.cfg.nobless_master.item_count,
        );
        if item_count > 0 {
            if ctx.quest_items_count(item_id) < item_count {
                use network::server_packets::{SmParam, sm_ids, system_message_with};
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
        if ctx.world.cfg.nobless_master.tiara {
            ctx.give_items(NOBLESS_TIARA, 1);
        }
        // Level 1 is noble with its skills, 2 and above adds Exalted on top, 0
        // grants nothing.
        match ctx.world.cfg.nobless_master.level_rewarded {
            i32::MIN..=0 => crate::game_loop::admin::hero::set_noble(ctx.world, ctx.player, false),
            1 => crate::game_loop::admin::hero::set_noble(ctx.world, ctx.player, true),
            _ => ctx.set_exalted(),
        }
        ctx.play_sound("ItemSound.quest_finish");
        Some("1003000-1.htm".to_string())
    }
}
