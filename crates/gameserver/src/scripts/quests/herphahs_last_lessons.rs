//! Herphah's last three lessons (10563–10565) — port of
//! `Q10563_ControlOfPower`, `Q10564_ProveProgress` and
//! `Q10565_NothingIsImpossible` in `dist/game/data/scripts/quests/`: the
//! fourth, fifth and sixth amity level with the Adventure Guild.
//!
//! F176 on the start buttons. F223: the menu's rows worked at any step, the
//! reward among them and without the amity; 10565 told who had not done 10564
//! that it was over, for which another page was there; and Penny spoke
//! Herphah's first page.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10560_way_of_wandering_knight::{HERPHAH, PA_ART_OF_SEDUCTION, PENNY};
use crate::scripts::quests::q10562_take_up_arms::QUEST_NAME as TAKE_UP_ARMS;
use data::enums::Faction;

const Q10563_NAME: &str = "Q10563_ControlOfPower";
const Q10564_NAME: &str = "Q10564_ProveProgress";

const SOULSHOT_R_EVENT: i32 = 33780;
const BLESSED_SPIRITSHOT_R_EVENT: i32 = 33794;
const PEARL: i32 = 38895;
const DIAMOND: i32 = 38890;
const OLD_ELEMENTAL_SHIRT: i32 = 47005;
const ADVENTURE_GUILD_SUPPLY_BOX: i32 = 48470;
const LEVELS: std::ops::RangeInclusive<i32> = 85..=99;

pub struct HerphahsLesson {
    id: i32,
    name: &'static str,
    html_dir: &'static str,
    /// The lesson before, and the page for who has not had it.
    after: &'static str,
    not_yet: &'static str,
    /// The page for who is done, where there is one.
    done: Option<&'static str>,
    amity: i32,
    exp_sp: (i64, i64),
    items: &'static [(i32, i64)],
}

pub const Q10563: HerphahsLesson = HerphahsLesson {
    id: 10563,
    name: Q10563_NAME,
    html_dir: "quests/Q10563_ControlOfPower",
    after: TAKE_UP_ARMS,
    not_yet: "02a",
    done: None,
    amity: 4,
    exp_sp: (11_008_498_436, 9_907_649),
    items: &[
        (SOULSHOT_R_EVENT, 10_000),
        (BLESSED_SPIRITSHOT_R_EVENT, 10_000),
        (PA_ART_OF_SEDUCTION, 15),
        (PEARL, 1),
        (DIAMOND, 1),
    ],
};

pub const Q10564: HerphahsLesson = HerphahsLesson {
    id: 10564,
    name: Q10564_NAME,
    html_dir: "quests/Q10564_ProveProgress",
    after: Q10563_NAME,
    not_yet: "02a",
    done: None,
    amity: 5,
    exp_sp: (20_325_099_190, 18_292_589),
    items: &[
        (SOULSHOT_R_EVENT, 10_000),
        (BLESSED_SPIRITSHOT_R_EVENT, 10_000),
        (PA_ART_OF_SEDUCTION, 20),
        (OLD_ELEMENTAL_SHIRT, 1),
    ],
};

pub const Q10565: HerphahsLesson = HerphahsLesson {
    id: 10565,
    name: "Q10565_NothingIsImpossible",
    html_dir: "quests/Q10565_NothingIsImpossible",
    after: Q10564_NAME,
    not_yet: "02b",
    done: Some("02a"),
    amity: 6,
    exp_sp: (67_680_174_062, 60_912_157),
    items: &[
        (SOULSHOT_R_EVENT, 20_000),
        (BLESSED_SPIRITSHOT_R_EVENT, 20_000),
        (PA_ART_OF_SEDUCTION, 20),
        (ADVENTURE_GUILD_SUPPLY_BOX, 1),
    ],
};

impl HerphahsLesson {
    fn herphah(&self, page: &str) -> String {
        format!("herphah_q{}_{page}.htm", self.id)
    }

    fn penny(&self, page: &str) -> String {
        format!("adventurer_penny_q{}_{page}.htm", self.id)
    }

    fn amity_reached(&self, ctx: &QuestCtx) -> bool {
        ctx.faction_level(Faction::AdventureGuild) >= self.amity
    }
}

impl QuestScript for HerphahsLesson {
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
        &[HERPHAH]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HERPHAH, PENNY]
    }
    fn menu_select_npcs(&self) -> &[i32] {
        &[HERPHAH, PENNY]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let level = ctx.player_level();
        if level < *LEVELS.start() {
            return Some(self.herphah("02"));
        }
        if level > *LEVELS.end() {
            return Some(ctx.no_quest_html());
        }
        (!ctx.other_quest_completed(self.after)).then(|| self.herphah(self.not_yet))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "quest_accept"
            || !ctx.has_qs()
            || !ctx.is_created()
            || self.start_condition_html(ctx).is_some()
        {
            return None;
        }
        ctx.start_quest();
        Some(self.herphah("05"))
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(match self.done {
                Some(page) if ctx.npc_id == HERPHAH => self.herphah(page),
                _ => ctx.already_completed_html(),
            });
        }
        Some(match (ctx.npc_id, ctx.cond()) {
            (HERPHAH, _) if ctx.is_created() => self.herphah("01"),
            (HERPHAH, 1) => self.herphah("06"),
            (HERPHAH, 2) => self.herphah("07"),
            (HERPHAH, 3) => self.herphah("08"),
            (PENNY, 1) => self.penny("01"),
            (PENNY, 2) if self.amity_reached(ctx) => self.penny("04"),
            (PENNY, 2) => self.penny("03"),
            (PENNY, 3) => self.penny("06"),
            _ => ctx.no_quest_html(),
        })
    }

    fn on_menu_select(&self, ctx: &mut QuestCtx, ask: i32, reply: i32) {
        if ask != self.id || !ctx.has_qs() {
            return;
        }
        let page = match (ctx.npc_id, reply, ctx.cond()) {
            (HERPHAH, 1, _) if ctx.is_created() => self.herphah("03"),
            (HERPHAH, 2, _) if ctx.is_created() => self.herphah("04"),
            (PENNY, 1, 1) => {
                ctx.set_cond(2, false);
                self.penny("02")
            }
            (PENNY, 2, 2) if self.amity_reached(ctx) => {
                ctx.set_cond(3, false);
                self.penny("05")
            }
            (HERPHAH, 9, 3) => {
                ctx.exit_quest(false, true);
                ctx.add_exp_and_sp(self.exp_sp.0, self.exp_sp.1);
                for &(item, count) in self.items {
                    ctx.give_items(item, count);
                }
                self.herphah("09")
            }
            _ => return,
        };
        ctx.show_html_file(&page);
    }
}
