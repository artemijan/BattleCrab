//! Befitting Of The Status (10814) — port of
//! `dist/game/data/scripts/quests/Q10814_BefittingOfTheStatus/`: five hair
//! accessories for Galladucci's tiara and certificate, once, from 99 while
//! Lionel's first test is on. F176 on the start button. F237: the same
//! accessory could be handed in twice by its link.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const GALLADUCCI: i32 = 30097;
const REPLICA_TIARA: i32 = 37804;
const GALLADUCI_RODEMAI_CERTIFICATE: i32 = 45625;
const HATS: [i32; 16] = [
    6844, 8184, 7696, 8185, 6846, 7681, 7695, 7682, 8916, 8188, 8186, 5808, 8189, 21892, 6845,
    13490,
];
const MIN_LEVEL: i32 = 99;

const MAIN: &str = "Q10811_ExaltedOneWhoFacesTheLimit";
/// The accessories handed in so far.
fn handed_in(ctx: &QuestCtx) -> Vec<i32> {
    (1..=5)
        .map(|slot| ctx.get_int(&format!("slot{slot}")))
        .filter(|&item| item != 0)
        .collect()
}
/// Galladucci's page: what was brought, and a button for each accessory that was not.
fn item_list(ctx: &QuestCtx) -> String {
    let given = handed_in(ctx);
    let mut page = ctx.get_htm(&format!("list-0{}.html", given.len() + 1));
    for (slot, &item) in given.iter().enumerate() {
        page = page.replace(&format!("%slot{}%", slot + 1), &ctx.item_name(item));
    }
    let buttons: String = HATS.iter().filter(|hat| !given.contains(hat)).map(|&hat| format!("<Button ALIGN=LEFT ICON=\"NORMAL\" action=\"bypass -h Script Q10814_BefittingOfTheStatus insertItem_{hat}\">{}</Button>", ctx.item_name(hat))).collect();
    page.replace("%itemList%", &buttons)
}
pub struct Q10814BefittingOfTheStatus;

impl QuestScript for Q10814BefittingOfTheStatus {
    fn id(&self) -> i32 {
        10814
    }

    fn name(&self) -> &'static str {
        "Q10814_BefittingOfTheStatus"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10814_BefittingOfTheStatus"
    }

    fn start_npcs(&self) -> &[i32] {
        &[GALLADUCCI]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[GALLADUCCI]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("30097-09.htm".to_string())
        } else if ctx.other_quest_cond(MAIN) == 0 {
            Some("30097-05.htm".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30097-02.htm" | "30097-03.htm" | "30097-06.html" => {}
            "30097-04.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "30097-08.html" if ctx.is_cond(6) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.give_items(REPLICA_TIARA, 1);
                ctx.give_items(GALLADUCI_RODEMAI_CERTIFICATE, 1);
                ctx.exit_quest(false, true);
                ctx.forward_script_event(MAIN, "SUBQUEST_FINISHED_NOTIFY");
            }
            "showItemList" if (1..=5).contains(&ctx.cond()) => {
                return Some(item_list(ctx));
            }
            other if (1..=5).contains(&ctx.cond()) => {
                let item: i32 = other.strip_prefix("insertItem_")?.parse().ok()?;
                let given = handed_in(ctx);
                if !HATS.contains(&item) || given.contains(&item) {
                    return None;
                }
                if !(ctx.quest_items_count(item) > 0) {
                    return Some("no-item.html".to_string());
                }
                ctx.take_items(item, 1);
                let brought = given.len() as i32 + 1;
                ctx.set_var(&format!("slot{brought}"), item.to_string());
                // Java's `setCond(cond + 1)`: no step sound.
                ctx.set_cond(brought + 1, false);
                return Some(if brought == 5 {
                    "30097-07.html".to_string()
                } else {
                    format!("next-item-0{brought}.html")
                });
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "30097-01.htm",
            (_, 6) if ctx.is_started() => "30097-07.html",
            (_, _) if ctx.is_started() => {
                return Some(item_list(ctx));
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
