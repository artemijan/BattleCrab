//! The Fishermans Other Hobby (938) — port of
//! `dist/game/data/scripts/quests/Q00938_TheFishermansOtherHobby/`: Forty
//! nimble fish for the fishing guild, again and again, from 85. F176 on the
//! start button.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const OFULLE: i32 = 31572;
const LINNAEUS: i32 = 31577;
const PERELIN: i32 = 31563;
const BLEAKER: i32 = 31567;
const CYANO: i32 = 31569;
const PAMFUS: i32 = 31568;
const LANOSCO: i32 = 31570;
const HUFS: i32 = 31571;
const MONAKAN: i32 = 31573;
const BERIX: i32 = 31576;
const LITULON: i32 = 31575;
const WILLIE: i32 = 31574;
const HILGENDORF: i32 = 31578;
const PLATIS: i32 = 31696;
const KLAUS: i32 = 31579;
const BATIDAE: i32 = 31989;
const EINDARKNER: i32 = 31697;
const GALBA: i32 = 32007;
const SANTIAGO: i32 = 34138;
const SANTIAGOS_REEL_FRAGMENT: i32 = 47562;
const MIN_LEVEL: i32 = 85;
const NIMBLE_FISH: i32 = 47551;

const NIMBLE_FISH_NEEDED: i64 = 40;
pub struct Q00938TheFishermansOtherHobby;

impl QuestScript for Q00938TheFishermansOtherHobby {
    fn id(&self) -> i32 {
        938
    }

    fn name(&self) -> &'static str {
        "Q00938_TheFishermansOtherHobby"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00938_TheFishermansOtherHobby"
    }

    fn start_npcs(&self) -> &[i32] {
        &[
            OFULLE, LINNAEUS, PERELIN, BLEAKER, CYANO, PAMFUS, LANOSCO, HUFS, MONAKAN, BERIX,
            LITULON, WILLIE, HILGENDORF, PLATIS, KLAUS, BATIDAE, EINDARKNER, GALBA, SANTIAGO,
        ]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[
            OFULLE, LINNAEUS, PERELIN, BLEAKER, CYANO, PAMFUS, LANOSCO, HUFS, MONAKAN, BERIX,
            LITULON, WILLIE, HILGENDORF, PLATIS, KLAUS, BATIDAE, EINDARKNER, GALBA, SANTIAGO,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "noLevel.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "Guild-02.htm" | "Guild-03.htm" => {}
            "Guild-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "Guild-07.html"
                if ctx.is_cond(2) && ctx.quest_items_count(NIMBLE_FISH) >= NIMBLE_FISH_NEEDED =>
            {
                ctx.take_items(NIMBLE_FISH, NIMBLE_FISH_NEEDED);
                ctx.give_items(SANTIAGOS_REEL_FRAGMENT, 2);
                ctx.add_faction_points(Faction::FishingGuild, 100);
                ctx.exit_quest(true, true);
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
            (_, _) if ctx.is_created() => "Guild-01.htm",
            (_, 1) if ctx.is_started() => "Guild-05.html",
            (_, _) if ctx.is_started() => "Guild-06.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_fishing(&self, ctx: &mut QuestCtx, win: bool) {
        if !win || !ctx.has_qs() || !ctx.is_cond(1) {
            return;
        }
        if ctx.quest_items_count(NIMBLE_FISH) >= NIMBLE_FISH_NEEDED {
            ctx.set_cond(2, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn handles_global_events(&self) -> bool {
        true
    }
}
