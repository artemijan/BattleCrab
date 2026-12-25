//! To The Seed Of Annihilation (10282) — port of
//! `dist/game/data/scripts/quests/Q10282_ToTheSeedOfAnnihilation/`: Kbaldir's
//! orders for Klemis in the Seed of Annihilation, once, from 85. F176 on the
//! start button. Round 22: Klemis has his own word for who is done
//! (`32734-03.htm`); Java's `exitQuest(ONE_TIME)` plays no finish sound, the
//! port keeps it (J, fixed).

use crate::game_loop::quests::{QuestCtx, QuestScript};

const KBALDIR: i32 = 32733;
const KLEMIS: i32 = 32734;
const SOA_ORDERS: i32 = 15512;
const EAR: i32 = 17527;
const MIN_LV: i32 = 85;

pub struct Q10282ToTheSeedOfAnnihilation;

impl QuestScript for Q10282ToTheSeedOfAnnihilation {
    fn id(&self) -> i32 {
        10282
    }

    fn name(&self) -> &'static str {
        "Q10282_ToTheSeedOfAnnihilation"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10282_ToTheSeedOfAnnihilation"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KBALDIR]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KBALDIR, KLEMIS]
    }

    fn quest_items(&self) -> &[i32] {
        &[SOA_ORDERS]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LV).then(|| "32733-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32733-02.htm" | "32733-03.htm" | "32733-04.htm" | "32733-05.htm" | "32733-06.htm" => {}
            "32733-07.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.give_items(SOA_ORDERS, 1);
                }
            }
            "32734-02.htm" if ctx.is_cond(1) => {
                ctx.give_adena(212_182, true);
                ctx.give_items(EAR, 5);
                ctx.add_exp_and_sp(1_148_480, 275);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            let page = if ctx.npc_id == KBALDIR {
                "32733-09.htm"
            } else {
                "32734-03.htm"
            };
            return Some(page.to_string());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (KBALDIR, _) if ctx.is_created() => "32733-01.htm",
            (KBALDIR, 1) if ctx.is_started() => "32733-08.htm",
            (KLEMIS, 1) if ctx.is_started() => "32734-01.htm",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
