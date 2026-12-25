//! Crossroads between Light and Darkness (10303) — port of
//! `dist/game/data/scripts/quests/Q10303_CrossroadsBetweenLightAndDarkness/`:
//! the lesser fairies of the settlement rarely drop a Trace of Decaying
//! Darkness, which starts it from 90. Jonah and the Mysterious Priest both
//! want it, and each pays with a hat; one who is refused will not speak to
//! anyone for a minute. F216.

use crate::game_loop::helpers::send_to_client;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10751_winds_of_fate_encounters::TOP_CENTER;
use network::server_packets;

pub const QUEST_NAME: &str = "Q10303_CrossroadsBetweenLightAndDarkness";

const JONAH: i32 = 32909;
const MYSTERIOUS_PRIEST: i32 = 33361;
/// Fairy Warrior, Rogue and Knight, Satyr Wizard and Summoner.
const MONSTERS: [i32; 5] = [22863, 22871, 22879, 22887, 22895];
const TRACE: i32 = 17747;
/// The same stone, as the quest's own item.
const QUEST_TRACE: i32 = 17820;
const MIN_LEVEL: i32 = 90;
/// Clownfish, turtle, shark and penguin hats.
const JONAHS_HATS: [i32; 4] = [13505, 16108, 16102, 16105];
/// Brown, green, orange and black skeleton circlets.
const PRIESTS_CIRCLETS: [i32; 4] = [16101, 16100, 16099, 16098];
const BOTTOM_RIGHT: i32 = 8;
const YOU_WILL_REGRET: i32 = 10303002;
const YOU_FOOL_YOU_WILL_REGRET: i32 = 10303004;
const CANNOT_GIVE_THEM_DECAYING_DARKNESS: i32 = 8888121;
const FORGIVE: &str = "FORGIVE";

pub struct Q10303CrossroadsBetweenLightAndDarkness;

fn message(ctx: &QuestCtx, npc_string: i32, position: i32) {
    let name = ctx.player_name();
    let packet =
        server_packets::ex_show_screen_message_npc_string(npc_string, position, 6000, &[&name]);
    send_to_client(ctx.world, ctx.client_id, packet);
}

impl QuestScript for Q10303CrossroadsBetweenLightAndDarkness {
    fn id(&self) -> i32 {
        10303
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10303_CrossroadsBetweenLightAndDarkness"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[JONAH, MYSTERIOUS_PRIEST]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn item_talk_items(&self) -> &[i32] {
        &[TRACE]
    }
    fn quest_items(&self) -> &[i32] {
        &[QUEST_TRACE]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32909-02.htm" | "33361-02.htm" => {}
            "32909-03.html" | "33361-03.html" if ctx.is_cond(1) => {
                let hats = if event.starts_with("32909") {
                    JONAHS_HATS
                } else {
                    PRIESTS_CIRCLETS
                };
                ctx.give_adena(465_855, true);
                ctx.give_items(hats[ctx.roll(4) as usize], 1);
                ctx.add_exp_and_sp(6_730_155, 2_847_330);
                ctx.exit_quest(false, true);
            }
            "32909-04.html" | "33361-04.html" if ctx.is_cond(1) => {
                let text = if event.starts_with("32909") {
                    YOU_WILL_REGRET
                } else {
                    YOU_FOOL_YOU_WILL_REGRET
                };
                message(ctx, text, TOP_CENTER);
                ctx.set_npc_script_value(1);
                ctx.add_timer(FORGIVE, 60_000, ctx.npc, 0);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event == FORGIVE {
            ctx.set_npc_script_value(0);
        }
    }

    fn on_item_talk(&self, ctx: &mut QuestCtx, _item_id: i32) -> Option<String> {
        ctx.ensure_qs();
        if !ctx.is_created() {
            return Some(ctx.no_quest_html());
        }
        if ctx.player_level() < MIN_LEVEL {
            return Some("noLevel.htm".to_string());
        }
        ctx.start_quest();
        ctx.take_items(TRACE, 1);
        ctx.give_items(QUEST_TRACE, 1);
        Some("start.html".to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_completed() {
            "00.html"
        } else if !ctx.is_started()
            || ctx.player_level() < MIN_LEVEL
            || ctx.quest_items_count(QUEST_TRACE) < 1
        {
            "00a.htm"
        } else if ctx.npc_script_value() == 0 {
            "01.htm"
        } else {
            return Some(ctx.no_quest_html());
        };
        Some(format!("{}-{page}", ctx.npc_id))
    }

    /// With or without the quest.
    fn on_kill(&self, ctx: &mut QuestCtx) {
        // `getRandom(100) < 0.03`, on a whole number: one in a hundred.
        if ctx.roll(100) < 1 {
            ctx.give_items(TRACE, 1);
            message(ctx, CANNOT_GIVE_THEM_DECAYING_DARKNESS, BOTTOM_RIGHT);
        }
    }
}
