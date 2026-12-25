//! Seven Signs, Secret Ritual of the Priests (195) — port of
//! `dist/game/data/scripts/quests/Q00195_SevenSignsSecretRitualOfThePriests/`:
//! after 194, Claudia sends the player to John for an identity card and to
//! Raymond, whose disguise gets them past the Dawn's devices to Shunaiman's
//! contract on the shelf; Iason Heine pays. F176: the start button checks
//! nothing; the port checks level, 194 and state.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q00195_SevenSignsSecretRitualOfThePriests";

const RAYMOND: i32 = 30289;
const IASON_HEINE: i32 = 30969;
const CLAUDIA_ATHEBALDT: i32 = 31001;
const LIGHT_OF_DAWN: i32 = 32575;
const JOHN: i32 = 32576;
const PASSWORD_ENTRY_DEVICE: i32 = 32577;
const IDENTITY_CONFIRM_DEVICE: i32 = 32578;
const DARKNESS_OF_DAWN: i32 = 32579;
const SHELF: i32 = 32580;
const IDENTITY_CARD: i32 = 13822;
const SHUNAIMANS_CONTRACT: i32 = 13823;
const MIN_LEVEL: i32 = 79;
const TRANSFORMATION: (i32, i32) = (6204, 1);
const DISGUISED: i32 = 113;
const RITUAL: (i32, i32, i32) = (-78240, 205858, -7856);

pub struct Q00195SevenSignsSecretRitualOfThePriests;

impl QuestScript for Q00195SevenSignsSecretRitualOfThePriests {
    fn id(&self) -> i32 {
        195
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00195_SevenSignsSecretRitualOfThePriests"
    }
    fn start_npcs(&self) -> &[i32] {
        &[CLAUDIA_ATHEBALDT]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[
            CLAUDIA_ATHEBALDT,
            JOHN,
            RAYMOND,
            IASON_HEINE,
            LIGHT_OF_DAWN,
            DARKNESS_OF_DAWN,
            IDENTITY_CONFIRM_DEVICE,
            PASSWORD_ENTRY_DEVICE,
            SHELF,
        ]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[
            IDENTITY_CONFIRM_DEVICE,
            PASSWORD_ENTRY_DEVICE,
            DARKNESS_OF_DAWN,
            SHELF,
        ]
    }
    fn quest_items(&self) -> &[i32] {
        &[IDENTITY_CARD, SHUNAIMANS_CONTRACT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let refused = ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed(
                crate::scripts::quests::q00194_seven_signs_mammons_contract::QUEST_NAME,
            );
        refused.then(|| "31001-02.html".to_string())
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let page = match ctx.npc_id {
            IDENTITY_CONFIRM_DEVICE => "32578-01.html",
            PASSWORD_ENTRY_DEVICE => "32577-01.html",
            DARKNESS_OF_DAWN => "32579-01.html",
            SHELF => "32580-01.html",
            _ => return None,
        };
        Some(page.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let cond = ctx.cond();
        let has = |ctx: &QuestCtx, item| ctx.quest_items_count(item) > 0;
        let (npc, player) = (ctx.npc, ctx.player);
        let shown = match event {
            "31001-03.html" | "31001-04.html" | "31001-05.html" | "32580-03.html" => true,
            "31001-06.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                true
            }
            "32576-02.html" if cond == 1 => {
                ctx.give_items(IDENTITY_CARD, 1);
                ctx.set_cond(2, true);
                true
            }
            "30289-02.html" | "30289-03.html" | "30289-05.html" => cond == 2,
            "30289-04.html" if cond == 2 => {
                ctx.npc_cast(npc, player, TRANSFORMATION.0, TRANSFORMATION.1);
                ctx.set_cond(3, true);
                true
            }
            "30289-07.html" => cond == 3,
            "30289-08.html"
                if cond == 3 && has(ctx, IDENTITY_CARD) && has(ctx, SHUNAIMANS_CONTRACT) =>
            {
                ctx.take_items(IDENTITY_CARD, -1);
                ctx.set_cond(4, true);
                if ctx.transform_id() == DISGUISED {
                    ctx.stop_all_effects();
                }
                true
            }
            "30289-10.html" if cond == 3 => {
                ctx.npc_cast(npc, player, TRANSFORMATION.0, TRANSFORMATION.1);
                true
            }
            "30289-11.html" if cond == 3 => {
                ctx.stop_all_effects();
                true
            }
            "30969-02.html" => cond == 4 && has(ctx, SHUNAIMANS_CONTRACT),
            "reward" if cond == 4 && has(ctx, SHUNAIMANS_CONTRACT) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some("level_check.html".to_string());
                }
                ctx.add_exp_and_sp(52518015, 5817677);
                ctx.exit_quest(false, true);
                return Some("30969-03.html".to_string());
            }
            _ => false,
        };
        shown.then(|| event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let npc = ctx.npc_id;
        if ctx.is_created() {
            let page = (npc == CLAUDIA_ATHEBALDT).then_some("31001-01.htm");
            return Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string));
        }
        let cond = ctx.cond();
        let has = |ctx: &QuestCtx, item| ctx.quest_items_count(item) > 0;
        let page = match npc {
            CLAUDIA_ATHEBALDT => (cond == 1).then_some("31001-07.html"),
            JOHN => match cond {
                1 => Some("32576-01.html"),
                2 => Some("32576-03.html"),
                _ => None,
            },
            RAYMOND => match cond {
                2 => (has(ctx, IDENTITY_CARD) && ctx.transform_id() != DISGUISED)
                    .then_some("30289-01.html"),
                3 if has(ctx, IDENTITY_CARD) => Some(if has(ctx, SHUNAIMANS_CONTRACT) {
                    "30289-06.html"
                } else {
                    "30289-09.html"
                }),
                4 => Some("30289-12.html"),
                _ => None,
            },
            LIGHT_OF_DAWN => (cond == 3 && has(ctx, IDENTITY_CARD)).then_some("31001-07.html"),
            PASSWORD_ENTRY_DEVICE if cond == 3 && has(ctx, IDENTITY_CARD) => {
                ctx.teleport_to(RITUAL.0, RITUAL.1, RITUAL.2);
                Some("32577-02.html")
            }
            SHELF if cond == 3 && !has(ctx, SHUNAIMANS_CONTRACT) => {
                ctx.give_items(SHUNAIMANS_CONTRACT, 1);
                Some("32580-02.html")
            }
            DARKNESS_OF_DAWN => {
                (cond == 3 && !has(ctx, SHUNAIMANS_CONTRACT)).then_some("32579-02.html")
            }
            IASON_HEINE => (cond == 4 && has(ctx, SHUNAIMANS_CONTRACT)).then_some("30969-01.html"),
            _ => None,
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
