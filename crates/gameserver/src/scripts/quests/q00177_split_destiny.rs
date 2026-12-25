//! Split Destiny (177) — port of
//! `dist/game/data/scripts/quests/Q00177_SplitDestiny/`: A subclass made the
//! dual class for Hadel: pieces of petrified giants, made whole by Ishuma,
//! once, from 80 on the subclass that wants it. F176 on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const HADEL: i32 = 33344;
const ISHUMA: i32 = 32615;
const VAMPIRICE_BERISE: i32 = 27530;
const PETRIFIED_GIANTS_HAND: (i32, i64) = (17718, 2);
const PETRIFIED_GIANTS_FOOT: (i32, i64) = (17719, 2);
const PETRIFIED_GIANTS_HAND_PIECE: i32 = 17720;
const PETRIFIED_GIANTS_FOOT_PIECE: i32 = 17721;
const RECIPE_TWILIGHT_NECKLACE: (i32, i64) = (36791, 1);
const CRYSTAL_R: (i32, i64) = (17371, 5);
const VAR_SUB_INDEX: &str = "SPLIT_DESTINY_SUB_ID";

/// The category of an awakened base class, that of the subclasses that are too like it, and the page that says so.
const ALIKE: [(&str, &str, &str); 8] = [
    ("SIXTH_SIGEL_GROUP", "TANKER_CATEGORY", "33344-sigel.htm"),
    ("SIXTH_TIR_GROUP", "WARRIOR_CATEGORY", "33344-tyrr.htm"),
    ("SIXTH_OTHEL_GROUP", "ROGUE_CATEGORY", "33344-othell.htm"),
    ("SIXTH_YR_GROUP", "ARCHER_CATEGORY", "33344-yul.htm"),
    ("SIXTH_FEOH_GROUP", "WIZARD_CATEGORY", "33344-feoh.htm"),
    ("SIXTH_IS_GROUP", "ENCHANTER_CATEGORY", "33344-iss.htm"),
    ("SIXTH_WYNN_GROUP", "SUMMONER_CATEGORY", "33344-wynn.htm"),
    ("SIXTH_EOLH_GROUP", "HEALER_CATEGORY", "33344-aeore.htm"),
];
/// The active class' slot, the base class' id, and whether there is a dual class already.
fn classes(ctx: &QuestCtx) -> (i32, i32, bool) {
    ctx.world
        .objects
        .get_component::<data::model::Player>(&ctx.player)
        .map_or((0, 0, false), |p| {
            (
                p.class_index,
                p.base_class_id,
                p.subclasses.iter().any(|s| s.dual),
            )
        })
}
/// Whether the class that started the quest is the active one.
fn same_class(ctx: &QuestCtx) -> bool {
    classes(ctx).0 == ctx.get_int(VAR_SUB_INDEX)
}
pub struct Q00177SplitDestiny;

impl QuestScript for Q00177SplitDestiny {
    fn id(&self) -> i32 {
        177
    }

    fn name(&self) -> &'static str {
        "Q00177_SplitDestiny"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00177_SplitDestiny"
    }

    fn start_npcs(&self) -> &[i32] {
        &[HADEL]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[HADEL, ISHUMA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[VAMPIRICE_BERISE, 22257, 22258, 22259, 22260]
    }

    fn quest_items(&self) -> &[i32] {
        &[
            PETRIFIED_GIANTS_HAND.0,
            PETRIFIED_GIANTS_FOOT.0,
            PETRIFIED_GIANTS_HAND_PIECE,
            PETRIFIED_GIANTS_FOOT_PIECE,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let (_, base, has_dual) = classes(ctx);
        let base_is =
            |ctx: &QuestCtx, category: &str| ctx.world.data.categories.contains(category, base);
        let page = if !ctx.is_subclass_active()
            || !ctx.is_in_category("FOURTH_CLASS_GROUP")
            || ctx.player_level() < 80
        {
            "33344-02.htm"
        } else if !base_is(ctx, "SIXTH_CLASS_GROUP") {
            "33344-03.htm"
        } else if let Some((_, _, page)) = ALIKE
            .iter()
            .find(|(base, sub, _)| base_is(ctx, base) && ctx.is_in_category(sub))
        {
            page
        } else if has_dual {
            "33344-12.htm"
        } else {
            return None;
        };
        Some(page.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33344-13.htm" | "33344-18.htm" | "32615-02.htm" | "33344-26.htm" => {}
            "33344-14.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    let index = classes(ctx).0;
                    ctx.set_var(VAR_SUB_INDEX, index.to_string());
                }
            }
            "33344-19.htm" if ctx.is_cond(3) => {
                ctx.set_cond(4, true);
            }
            "33344-22.htm" if ctx.is_cond(6) => {
                ctx.set_cond(7, true);
            }
            "32615-03.htm"
                if ctx.is_cond(7)
                    && ctx.quest_items_count(PETRIFIED_GIANTS_HAND_PIECE) >= 10
                    && ctx.quest_items_count(PETRIFIED_GIANTS_FOOT_PIECE) >= 10 =>
            {
                ctx.take_items(PETRIFIED_GIANTS_HAND_PIECE, -1);
                ctx.take_items(PETRIFIED_GIANTS_FOOT_PIECE, -1);
                ctx.set_cond(8, true);
            }
            "33344-25.htm" if ctx.is_cond(9) => {
                if ctx.memo_state() == 0 {
                    if ctx.quest_items_count(PETRIFIED_GIANTS_HAND.0) < PETRIFIED_GIANTS_HAND.1
                        || ctx.quest_items_count(PETRIFIED_GIANTS_FOOT.0) < PETRIFIED_GIANTS_FOOT.1
                    {
                        return None;
                    }
                    ctx.take_items(PETRIFIED_GIANTS_HAND.0, PETRIFIED_GIANTS_HAND.1);
                    ctx.take_items(PETRIFIED_GIANTS_FOOT.0, PETRIFIED_GIANTS_FOOT.1);
                    ctx.set_memo_state(1);
                }
            }
            "33344-27.htm" if ctx.is_cond(9) && ctx.memo_state() == 1 => {
                if !same_class(ctx) {
                    return Some("33344-16.htm".to_string());
                }
                crate::scripts::ai::areas::talking_island::raina::upgrade_to_dual(ctx);
                ctx.give_items(RECIPE_TWILIGHT_NECKLACE.0, RECIPE_TWILIGHT_NECKLACE.1);
                ctx.give_items(CRYSTAL_R.0, CRYSTAL_R.1);
                ctx.add_exp_and_sp(175_739_575, 42_177);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() && ctx.npc_id == HADEL {
            return Some("33344-12.htm".to_string());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (HADEL, _) if ctx.is_created() => "33344-01.htm",
            (HADEL, _) if ctx.is_started() && !same_class(ctx) => "33344-16.htm",
            (HADEL, 1) if ctx.is_started() => "33344-15.htm",
            (HADEL, 2) if ctx.is_started() => "33344-15.htm",
            (HADEL, 3) if ctx.is_started() => "33344-17.htm",
            (HADEL, 4) if ctx.is_started() => "33344-20.htm",
            (HADEL, 5) if ctx.is_started() => "33344-20.htm",
            (HADEL, 6) if ctx.is_started() => "33344-21.htm",
            (HADEL, 7) if ctx.is_started() => "33344-23.htm",
            (HADEL, 8) if ctx.is_started() => "33344-23.htm",
            (HADEL, 9) if ctx.is_started() => "33344-24.htm",
            (ISHUMA, 7) if ctx.is_started() => "32615-01.htm",
            (ISHUMA, 8) if ctx.is_started() => {
                ctx.set_cond(9, true);
                ctx.give_items(PETRIFIED_GIANTS_HAND.0, PETRIFIED_GIANTS_HAND.1);
                ctx.give_items(PETRIFIED_GIANTS_FOOT.0, PETRIFIED_GIANTS_FOOT.1);
                "32615-04.htm"
            }
            (ISHUMA, _) if ctx.is_started() => "32615-05.htm",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if !same_class(ctx) {
            return;
        }
        let of_hand = ctx.npc_id == VAMPIRICE_BERISE;
        match ctx.cond() {
            1 if of_hand => {
                ctx.give_items(PETRIFIED_GIANTS_HAND_PIECE, 1);
                ctx.set_cond(2, true);
            }
            2 if of_hand => {
                if ctx.give_item_randomly(PETRIFIED_GIANTS_HAND_PIECE, 1, 10, 1.0, true) {
                    ctx.set_cond(3, true);
                }
            }
            4 if !of_hand => {
                ctx.give_items(PETRIFIED_GIANTS_FOOT_PIECE, 1);
                ctx.set_cond(5, true);
            }
            5 if !of_hand
                && ctx.give_item_randomly(PETRIFIED_GIANTS_FOOT_PIECE, 1, 10, 1.0, true) =>
            {
                ctx.set_cond(6, true)
            }
            _ => {}
        }
    }
}
