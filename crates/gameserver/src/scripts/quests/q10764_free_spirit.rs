//! Free Spirit (10764) — port of
//! `dist/game/data/scripts/quests/Q10764_FreeSpirit/`: Vorbos hands over ten
//! Magic Chain Keys. Each chained Tree or Wind Spirit the player talks to
//! gives a Loosened Chain: the freed spirit appears for 2.5 s, and the
//! chained one leaves, to come back after its spawn line's respawn time. Ten
//! chains finish the hunt, and Vorbos's reward brings out a Sylph for 4 s.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10751_winds_of_fate_encounters::ERTHEIA;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10764_FreeSpirit";

// NPCs
const VORBOS: i32 = 33966;
const TREE_SPIRIT: i32 = 33964;
const WIND_SPIRIT: i32 = 33965;
const SYLPH: i32 = 33967;
const LIBERATED_WIND_SPIRIT: i32 = 33968;
const LIBERATED_TREE_SPIRIT: i32 = 33969;
// Items
const MAGIC_CHAIN_KEY_BUNDLE: i32 = 39490;
const LOOSENED_CHAIN: i32 = 39518;

const SYLPH_LOCATION: (i32, i32, i32, i32) = (-85001, 106057, -3592, 0);
const MIN_LEVEL: i32 = 38;
const THANK_YOU_YOU_ARE_KIND: i32 = 1802502;
const THANK_YOU_THANK_YOU_FOR_HELPING: i32 = 1802501;

pub struct Q10764FreeSpirit;

impl QuestScript for Q10764FreeSpirit {
    fn id(&self) -> i32 {
        10764
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10764_FreeSpirit"
    }
    fn start_npcs(&self) -> &[i32] {
        &[VORBOS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[VORBOS, TREE_SPIRIT, WIND_SPIRIT]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[LIBERATED_TREE_SPIRIT, LIBERATED_WIND_SPIRIT, SYLPH]
    }
    fn quest_items(&self) -> &[i32] {
        &[MAGIC_CHAIN_KEY_BUNDLE, LOOSENED_CHAIN]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() != ERTHEIA
            || ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed(
                crate::scripts::quests::q10763_terrifying_chertuba::QUEST_NAME,
            )
        {
            return Some("33966-00.htm".to_string());
        }
        None
    }

    /// As in Java, the reward page shows even when its cond is not met.
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33966-02.htm" => {}
            "33966-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.give_items(MAGIC_CHAIN_KEY_BUNDLE, 10);
                }
            }
            "33966-06.html" => {
                if ctx.is_cond(2) {
                    let instance = ctx.player_instance();
                    ctx.add_spawn(SYLPH, SYLPH_LOCATION, false, 4000, instance);
                    ctx.give_story_quest_reward();
                    ctx.add_exp_and_sp(1312934, 315);
                    ctx.exit_quest(false, true);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        if ctx.npc_id == SYLPH {
            ctx.npc_say(THANK_YOU_YOU_ARE_KIND);
        } else {
            ctx.npc_say(THANK_YOU_THANK_YOU_FOR_HELPING);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.npc_id == VORBOS {
            let html = if ctx.is_created() {
                "33966-01.htm".to_string()
            } else if ctx.is_started() {
                if ctx.is_cond(1) {
                    "33966-04.html"
                } else {
                    "33966-05.html"
                }
                .to_string()
            } else {
                ctx.already_completed_html()
            };
            return Some(html);
        }
        if ctx.is_started() && ctx.is_cond(1) {
            let freed = if ctx.npc_id == WIND_SPIRIT {
                LIBERATED_WIND_SPIRIT
            } else {
                LIBERATED_TREE_SPIRIT
            };
            ctx.give_items(LOOSENED_CHAIN, 1);
            ctx.play_sound(quest_sounds::ITEMGET);
            let npc = ctx.npc;
            if let Some(at) = ctx.npc_location(npc) {
                let instance = ctx.player_instance();
                ctx.add_spawn(freed, at, false, 2500, instance);
            }
            ctx.delete_npc();
            if ctx.quest_items_count(LOOSENED_CHAIN) >= 10 {
                ctx.set_cond(2, true);
            }
            return None;
        }
        Some(format!("{}-01.html", ctx.npc_id))
    }
}
