//! How Lavasauruses Are Made (901) — port of
//! `dist/game/data/scripts/quests/Q00901_HowLavasaurusesAreMade/`: Rooney's
//! daily from 76, ten fragments from each age of lavasaurus for a totem of
//! the player's choice. F176: the start button checks nothing; the port
//! checks the level. F201: the four totem buttons paid from any state, and
//! again on every press after the day's run; the port pays once, at the
//! end. After the daily reset an under-level player got `32049-02.html`,
//! not in the folder; the port shows `32049-02.htm`. Round 7b: Java
//! closed the count only on the kill after the last fragment; the port
//! closes it with the last fragment.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00901_HowLavasaurusesAreMade";

const ROONEY: i32 = 32049;
/// Each lavasaurus and the fragment it gives.
const FRAGMENTS: [(i32, i32); 4] = [
    (18799, 21909), // Newborn: stone
    (18800, 21910), // Fledgling: head
    (18801, 21911), // Adult: body
    (18802, 21912), // Elderly: horn
];
const MONSTERS: [i32; 4] = [18799, 18800, 18801, 18802];
const QUEST_ITEMS: [i32; 4] = [21909, 21910, 21911, 21912];
/// The totem each reward page gives.
const TOTEMS: [(&str, i32); 4] = [
    ("32049-12.html", 21899), // Body
    ("32049-13.html", 21900), // Spirit
    ("32049-14.html", 21902), // Fortitude
    ("32049-15.html", 21901), // Courage
];
const MIN_LEVEL: i32 = 76;
const NEEDED: i64 = 10;

fn got_all(ctx: &QuestCtx) -> bool {
    QUEST_ITEMS
        .iter()
        .all(|&item| ctx.quest_items_count(item) >= NEEDED)
}

fn first_page(ctx: &QuestCtx) -> String {
    if ctx.player_level() >= MIN_LEVEL {
        "32049-01.htm"
    } else {
        "32049-02.htm"
    }
    .to_string()
}

pub struct Q00901HowLavasaurusesAreMade;

impl QuestScript for Q00901HowLavasaurusesAreMade {
    fn id(&self) -> i32 {
        901
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00901_HowLavasaurusesAreMade"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ROONEY]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ROONEY]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &QUEST_ITEMS
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        match event {
            "32049-03.htm" | "32049-08.html" | "32049-09.html" | "32049-10.html"
            | "32049-11.html" => {}
            "32049-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if ctx.player_level() < MIN_LEVEL {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            _ => {
                let &(_, totem) = TOTEMS.iter().find(|(page, _)| *page == event)?;
                if !ctx.is_started() || !ctx.is_cond(2) {
                    return None;
                }
                ctx.give_items(totem, 1);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some("32049-16.html".to_string());
            }
            ctx.set_state(state::CREATED);
            return Some(first_page(ctx));
        }
        if ctx.is_created() {
            return Some(first_page(ctx));
        }
        let page = match ctx.cond() {
            1 => "32049-05.html",
            2 if got_all(ctx) => {
                for item in QUEST_ITEMS {
                    ctx.take_items(item, -1);
                }
                "32049-06.html"
            }
            2 => "32049-07.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return;
        }
        let npc_id = ctx.npc_id;
        let Some(&(_, item)) = FRAGMENTS.iter().find(|(id, _)| *id == npc_id) else {
            return;
        };
        if ctx.quest_items_count(item) < NEEDED {
            ctx.give_items(item, 1);
            ctx.play_sound(quest_sounds::ITEMGET);
        }
        // Java checks for all forty only on a kill that gives nothing, so
        // the step waited for one kill more after the last fragment; the
        // port moves on with the last one, as Java means.
        if got_all(ctx) {
            ctx.set_cond(2, true);
        }
    }
}
