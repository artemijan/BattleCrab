//! Disappeared Clan Member (10836) — port of
//! `dist/game/data/scripts/quests/Q10836_DisappearedClanMember/`: the four
//! Blackbird clan members missing in Atelia Fortress: their reports for
//! Elikia, once, from 101. F176 on the start button. F237: the clan's seal,
//! which Elikia lends by her own words and the four ask for (10837-10840), was
//! never given, so nobody could take their quests; the last button paid at any
//! step.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const ELIKIA: i32 = 34057;
const BLACKBIRD_SEAL: i32 = 46132;
const BLACKBIRD_REPORT_GLENKINCHIE: i32 = 46134;
const BLACKBIRD_REPORT_HURAK: i32 = 46135;
const BLACKBIRD_REPORT_LAFFIAN: i32 = 46136;
const BLACKBIRD_REPORT_SHERRY: i32 = 46137;
const MIN_LEVEL: i32 = 101;
const EAR: i32 = 17527;
const ELEXIR_OF_LIFE_R: i32 = 37097;
const ELEXIR_OF_MIND_R: i32 = 37098;

const REPORTS: [i32; 4] = [
    BLACKBIRD_REPORT_GLENKINCHIE,
    BLACKBIRD_REPORT_HURAK,
    BLACKBIRD_REPORT_LAFFIAN,
    BLACKBIRD_REPORT_SHERRY,
];
pub struct Q10836DisappearedClanMember;

impl QuestScript for Q10836DisappearedClanMember {
    fn id(&self) -> i32 {
        10836
    }

    fn name(&self) -> &'static str {
        "Q10836_DisappearedClanMember"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10836_DisappearedClanMember"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ELIKIA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ELIKIA]
    }

    fn quest_items(&self) -> &[i32] {
        &[
            BLACKBIRD_SEAL,
            BLACKBIRD_REPORT_GLENKINCHIE,
            BLACKBIRD_REPORT_HURAK,
            BLACKBIRD_REPORT_LAFFIAN,
            BLACKBIRD_REPORT_SHERRY,
        ]
    }

    fn item_add_items(&self) -> &[i32] {
        &REPORTS
    }

    /// Java's `ON_PLAYER_ITEM_ADD` on the four reports.
    fn on_item_add(&self, ctx: &mut QuestCtx, _item_id: i32) {
        if ctx.has_qs()
            && ctx.is_cond(1)
            && REPORTS.iter().all(|&item| ctx.quest_items_count(item) > 0)
        {
            ctx.set_cond(2, true);
        }
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "34057-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34057-02.htm" | "34057-03.htm" | "34057-07.html" => {}
            "34057-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.give_items(BLACKBIRD_SEAL, 1);
                }
            }
            "34057-08.html" if ctx.is_cond(2) => {
                ctx.give_items(EAR, 5);
                ctx.give_items(ELEXIR_OF_LIFE_R, 10);
                ctx.give_items(ELEXIR_OF_MIND_R, 10);
                ctx.exit_quest(false, true);
            }
            "REPORT"
                if ctx.is_cond(1)
                    && REPORTS.iter().all(|&item| ctx.quest_items_count(item) > 0) =>
            {
                ctx.set_cond(2, true);
                return None;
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
            (_, _) if ctx.is_created() => "34057-01.htm",
            (_, 1) if ctx.is_started() => "34057-05.html",
            (_, _) if ctx.is_started() => "34057-06.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
