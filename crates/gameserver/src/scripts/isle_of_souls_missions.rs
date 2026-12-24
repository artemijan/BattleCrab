//! Penny's missions to the Isle of Souls (567, 568, 10567) — port of
//! `Q00567_BasicMissionIsleOfSouls`, `Q00568_SpecialMissionNornilsCave` and
//! `Q10567_SpecialMissionNornilsGarden` in `dist/game/data/scripts/quests/`,
//! one script three times: by Tapoy, whose Mysterious Journey (10386) must be
//! done, to Hesed, and two dailies. 10567 is done once, and wants Soulless One
//! (10387) instead of the dailies.
//!
//! F176 on the start buttons. F215: the button that takes the mission led
//! nowhere; yesterday's dailies counted for today; the buttons of the way set
//! the quest back at any step, and Hesed's gave a scroll of escape with every
//! click, while using it took the player's own as well; Penny had nothing to
//! say at conds 3 to 5, nor Tapoy on sending the player on; and the first
//! click on the next day said "no quest". F225: 10567 has all but the dailies'
//! faults, and paid at any step.
//!
//! The pages are the Altar of Evil mission's (562), down to the names.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::scripts::isle_of_souls_dailies as dailies;
use crate::scripts::q10386_mysterious_journey::MYSTERIOUS_JOURNEY;
use crate::scripts::q10387_soulless_one::SOULLESS_ONE;

const PENNY: i32 = 34413;
const HESED: i32 = 33780;
const TAPOY: i32 = 30499;
const SCROLL_OF_ESCAPE_TOWN_OF_ADEN: i32 = 48413;
const TOWN_OF_ADEN: (i32, i32, i32) = (146632, 26760, -2213);
/// Hesed has given the scroll home.
const SCROLL_GIVEN: &str = "scroll";

pub struct IsleOfSoulsMission {
    id: i32,
    name: &'static str,
    html_dir: &'static str,
    levels: (i32, i32),
    /// What Hesed wants done today; for 10567, done at all.
    wanted: &'static [&'static str],
    daily: bool,
    /// The scroll of escape to the place.
    scroll: i32,
    exp: i64,
    sp: i64,
    guild_points: i32,
}

pub const Q00567: IsleOfSoulsMission = IsleOfSoulsMission {
    id: 567,
    name: "Q00567_BasicMissionIsleOfSouls",
    html_dir: "quests/Q00567_BasicMissionIsleOfSouls",
    levels: (93, 94),
    wanted: &[
        dailies::UNCOVER_THE_SECRET,
        dailies::MORE_AGGRESSIVE_OPERATION,
    ],
    daily: true,
    scroll: 47059,
    exp: 973_202_790,
    sp: 973_200,
    guild_points: 260,
};

pub const Q00568: IsleOfSoulsMission = IsleOfSoulsMission {
    id: 568,
    name: "Q00568_SpecialMissionNornilsCave",
    html_dir: "quests/Q00568_SpecialMissionNornilsCave",
    levels: (93, 95),
    wanted: &[dailies::REACTING_TO_A_CRISIS, dailies::HEAD_ON_CRASH],
    daily: true,
    scroll: 39503,
    exp: 2_386_605_060,
    sp: 2_386_560,
    guild_points: 260,
};

pub const Q10567: IsleOfSoulsMission = IsleOfSoulsMission {
    id: 10567,
    name: "Q10567_SpecialMissionNornilsGarden",
    html_dir: "quests/Q10567_SpecialMissionNornilsGarden",
    levels: (93, 96),
    wanted: &[SOULLESS_ONE],
    daily: false,
    scroll: 39503,
    exp: 1_193_302_530,
    sp: 1_193_280,
    guild_points: 130,
};

impl IsleOfSoulsMission {
    fn wanted_done(&self, ctx: &QuestCtx) -> bool {
        self.wanted.iter().all(|quest| {
            if self.daily {
                ctx.other_quest_done_today(quest)
            } else {
                ctx.other_quest_completed(quest)
            }
        })
    }
}

impl QuestScript for IsleOfSoulsMission {
    fn id(&self) -> i32 {
        self.id
    }
    fn name(&self) -> &'static str {
        self.name
    }
    fn html_dir(&self) -> &'static str {
        self.html_dir
    }
    fn start_npcs(&self) -> &[i32] {
        &[PENNY]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[PENNY, HESED, TAPOY]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let level = ctx.player_level();
        let page = if level < self.levels.0 || level > self.levels.1 {
            "nolevel.html"
        } else if ctx.faction_level(Faction::AdventureGuild) < 5 {
            "34413-00.htm"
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
            "34413-02.htm" | "34413-03.htm" | "34413-05.html" | "34413-06.html"
            | "34413-07.html" | "30499-02.html" | "33780-02.html" => {}
            "34413-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34413-08.html" if ctx.is_cond(1) => ctx.set_cond(2, true),
            "30499-03.html" if ctx.is_cond(2) => ctx.set_cond(3, true),
            "33780-03.html" if ctx.is_cond(4) => ctx.set_cond(5, true),
            "33780-05.html" if ctx.is_cond(6) => {
                if ctx.get_int(SCROLL_GIVEN) == 0 {
                    ctx.set_var(SCROLL_GIVEN, "1");
                    ctx.give_items(SCROLL_OF_ESCAPE_TOWN_OF_ADEN, 1);
                }
            }
            "usescroll" if ctx.is_cond(6) => {
                if ctx.get_int(SCROLL_GIVEN) == 1
                    && ctx.take_items(SCROLL_OF_ESCAPE_TOWN_OF_ADEN, 1)
                {
                    ctx.set_var(SCROLL_GIVEN, "2");
                    let (x, y, z) = TOWN_OF_ADEN;
                    ctx.teleport_to(x, y, z);
                }
                return None;
            }
            "34413-10.html" if !ctx.is_cond(6) => {
                // 567 and 568: Java's answer to a click before the dailies
                // are done. 10567 has none.
                return (self.daily && ctx.is_started()).then(|| "34413-08.html".to_string());
            }
            "34413-10.html" => {
                ctx.give_items(self.scroll, 1);
                ctx.add_exp_and_sp(self.exp, self.sp);
                ctx.add_faction_points(Faction::AdventureGuild, self.guild_points);
                if self.daily {
                    ctx.exit_quest_type(QuestType::Daily, true);
                } else {
                    ctx.exit_quest(false, true);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() && !self.daily {
            return Some(ctx.already_completed_html());
        }
        if ctx.is_completed() && ctx.npc_id == PENNY {
            if !ctx.is_now_available() {
                return Some(ctx.already_completed_daily_html());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (PENNY, _) if ctx.is_created() => "34413-01.htm",
            _ if !ctx.is_started() => return Some(ctx.no_quest_html()),
            (PENNY, 1) => "34413-05.html",
            (PENNY, 2..=5) => "34413-08.html",
            (PENNY, _) => "34413-09.html",
            (TAPOY, 2) => "30499-01.html",
            (TAPOY, 3) if ctx.other_quest_completed(MYSTERIOUS_JOURNEY) => {
                ctx.set_cond(4, true);
                "30499-04.html"
            }
            (TAPOY, 3) => "30499-03.html",
            (TAPOY, 4) => "30499-04.html",
            (HESED, 4) => "33780-01.html",
            (HESED, 5) if self.wanted_done(ctx) => {
                ctx.set_cond(6, true);
                "33780-04.html"
            }
            (HESED, 5) => "33780-03.html",
            (HESED, 6) => "33780-04.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
