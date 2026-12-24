//! Way of the Wandering Knight (10560) — port of
//! `dist/game/data/scripts/quests/Q10560_WayOfWanderingKnight/`: Herphah's
//! first lesson. Clans, the guide's buffs, and the first amity level with the
//! Adventure Guild.
//!
//! F176 on the start button. F223: the buttons worked at any step, the reward
//! among them; Herphah and Penny had nothing to say at four steps, so a
//! window closed at the wrong moment ended the quest; and the guide had no
//! buff for a Sword Muse or a Spectral Dancer.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10560_WayOfWanderingKnight";

/// Herphah, and Penny of the Adventure Guild, in the Town of Aden.
pub const HERPHAH: i32 = 34362;
pub const PENNY: i32 = 34413;
const ADVENTURERS_GUIDE: i32 = 32327;

/// The melodies and sonatas everyone gets.
const GROUP_BUFFS: [i32; 7] = [15642, 15643, 15644, 15645, 15651, 15652, 15653];
const KNIGHTS_HARMONY: i32 = 15648;
const WARRIORS_HARMONY: i32 = 15649;
const WIZARDS_HARMONY: i32 = 15650;

pub const SOULSHOT_R: i32 = 22433;
pub const BLESSED_SPIRITSHOT_R: i32 = 22434;
pub const PA_ART_OF_SEDUCTION: i32 = 37928;
const ELEMENTARY_SEED_BRACELET: i32 = 48072;

/// The levels of 10560 to 10562.
pub const LEVELS: std::ops::RangeInclusive<i32> = 85..=97;

pub struct Q10560WayOfWanderingKnight;

impl QuestScript for Q10560WayOfWanderingKnight {
    fn id(&self) -> i32 {
        10560
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10560_WayOfWanderingKnight"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HERPHAH]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HERPHAH, PENNY, ADVENTURERS_GUIDE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (!LEVELS.contains(&ctx.player_level())).then(|| "noLevel.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match (event, ctx.cond()) {
            ("34362-02.htm" | "34362-03.htm", _) | ("34362-11.html", 4) | ("32327-02.html", 2) => {}
            ("34362-04.htm", _) => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            // The client's help on joining a clan, and on creating one.
            ("34362-05.html", 1) => ctx.tutorial_show_id(46),
            ("34362-06.html", 1) => ctx.tutorial_show_id(22),
            ("34362-07.html", 1) => ctx.set_cond(2, true),
            ("32327-03.html", 2) => {
                let buff = if ctx.is_in_category("MAGE_GROUP") {
                    "Wizard"
                } else if ctx.is_in_category("TANKER_GROUP") {
                    "Knight"
                } else {
                    "Warrior"
                };
                ctx.tutorial_show_id(25);
                return Some(ctx.get_htm(event).replace("%classbuff%", buff));
            }
            ("Wizard" | "Warrior" | "Knight", 2) => {
                for skill in GROUP_BUFFS {
                    ctx.npc_trigger_cast_on_player(skill, 1);
                }
                let harmony = match event {
                    "Wizard" => WIZARDS_HARMONY,
                    "Warrior" => WARRIORS_HARMONY,
                    _ => KNIGHTS_HARMONY,
                };
                ctx.npc_trigger_cast_on_player(harmony, 1);
                ctx.set_cond(3, true);
                return None;
            }
            ("34362-10.html", 3) => {
                ctx.tutorial_show_client_page("..\\L2Text\\help_faction.htm");
                ctx.set_cond(4, true);
            }
            ("34362-12.html", 4) => ctx.set_cond(5, true),
            ("34413-02.html", 5) => ctx.set_cond(6, true),
            ("34413-04.html", 6) => {
                if ctx.faction_level(Faction::AdventureGuild) < 1 {
                    return Some(ctx.get_htm("noAmity.html").replace("%name%", "Penny"));
                }
                ctx.set_cond(7, true);
            }
            ("34362-14.html", 6 | 7) => {
                if ctx.faction_level(Faction::AdventureGuild) < 1 {
                    return Some(ctx.get_htm("noAmity.html").replace("%name%", "Herphah"));
                }
                ctx.give_items(SOULSHOT_R, 1500);
                ctx.give_items(BLESSED_SPIRITSHOT_R, 1500);
                ctx.give_items(PA_ART_OF_SEDUCTION, 5);
                ctx.give_items(ELEMENTARY_SEED_BRACELET, 1);
                ctx.add_exp_and_sp(1_889_719_478, 1_700_747);
                ctx.exit_quest(false, true);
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
            (HERPHAH, _) if ctx.is_created() => "34362-01.htm",
            (HERPHAH, 1) => "34362-04.htm",
            (HERPHAH, 2) => "34362-08.html",
            (HERPHAH, 3) => "34362-09.html",
            (HERPHAH, 4) => "34362-10.html",
            (HERPHAH, 5) => "34362-12.html",
            (HERPHAH, 6 | 7) => "34362-13.html",
            (ADVENTURERS_GUIDE, 2) => "32327-01.html",
            (PENNY, 5) => "34413-01.html",
            (PENNY, 6) => "34413-03.html",
            (PENNY, 7) => "34413-04.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
