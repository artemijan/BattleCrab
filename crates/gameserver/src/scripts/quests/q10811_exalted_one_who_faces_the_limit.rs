//! Exalted One Who Faces The Limit (10811) — port of
//! `dist/game/data/scripts/quests/Q10811_ExaltedOneWhoFacesTheLimit/`: Lionel
//! Hunter's first test of a noble, once, from 99: sixteen ability points spent
//! and the certificates of four who test in their turn (10812-10815). F176 on
//! the start button. F237: the step was looked at whatever the quest's own
//! state, and the mission list could be had again and again.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const LIONEL: i32 = 33907;
const LIONEL_HUNTER_MISSING_LIST: i32 = 45627;
const ELIKIA_CERTIFICATE: i32 = 45623;
const MYSTERIOUS_BUTLER_CERTIFICATE: i32 = 45624;
const SIR_ERIC_RODEMAI_CERTIFICATE: i32 = 45626;
const GALLADUCI_RODEMAI_CERTIFICATE: i32 = 45625;
const SPELLBOOK_DIGNITY_OF_THE_EXALTED: i32 = 45922;
const MIN_LEVEL: i32 = 99;
const MOVIE_SC_HONORS: i32 = 80;

const CERTIFICATES: [i32; 4] = [
    ELIKIA_CERTIFICATE,
    MYSTERIOUS_BUTLER_CERTIFICATE,
    SIR_ERIC_RODEMAI_CERTIFICATE,
    GALLADUCI_RODEMAI_CERTIFICATE,
];
const ABILITY_POINTS: i32 = 16;
/// Everything Lionel asked for is there.
fn look(ctx: &mut QuestCtx) {
    if ctx.has_qs()
        && ctx.is_cond(2)
        && CERTIFICATES
            .iter()
            .all(|&item| ctx.quest_items_count(item) > 0)
        && crate::game_loop::skills::ability::ability_points_used(ctx.world, ctx.player)
            >= ABILITY_POINTS
    {
        ctx.set_cond(3, true);
    }
}
pub struct Q10811ExaltedOneWhoFacesTheLimit;

impl QuestScript for Q10811ExaltedOneWhoFacesTheLimit {
    fn id(&self) -> i32 {
        10811
    }

    fn name(&self) -> &'static str {
        "Q10811_ExaltedOneWhoFacesTheLimit"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10811_ExaltedOneWhoFacesTheLimit"
    }

    fn start_npcs(&self) -> &[i32] {
        &[LIONEL]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[LIONEL]
    }

    fn quest_items(&self) -> &[i32] {
        &[
            LIONEL_HUNTER_MISSING_LIST,
            ELIKIA_CERTIFICATE,
            MYSTERIOUS_BUTLER_CERTIFICATE,
            SIR_ERIC_RODEMAI_CERTIFICATE,
            GALLADUCI_RODEMAI_CERTIFICATE,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || !ctx.is_noble()).then(|| "33383-07.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33383-03.html" | "33383-04.html" => {}
            "movieStart" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
                let player = ctx.player;
                ctx.play_movie(player, MOVIE_SC_HONORS);
                return None;
            }
            "33383-05.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, false);
                ctx.give_items(LIONEL_HUNTER_MISSING_LIST, 1);
            }
            "33383-09.html" if ctx.is_cond(3) => {
                ctx.give_items(SPELLBOOK_DIGNITY_OF_THE_EXALTED, 1);
                ctx.exit_quest(false, true);
            }
            "SUBQUEST_FINISHED_NOTIFY" => {
                look(ctx);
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
            (_, _) if ctx.is_created() => "33383-01.htm",
            (_, 1) if ctx.is_started() => "33383-02.html",
            (_, 2) if ctx.is_started() => "33383-06.html",
            (_, 3) if ctx.is_started() => "33383-08.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_ability_points_changed(&self, ctx: &mut QuestCtx) {
        look(ctx);
    }

    fn handles_global_events(&self) -> bool {
        true
    }
}
