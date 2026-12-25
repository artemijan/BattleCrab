//! The five missions of Best Choice (10575–10579) — port of
//! `Q10575_LetsGoFishing`, `Q10576_GlitteringWeapons`,
//! `Q10577_TemperARustingBlade`, `Q10578_TheSoulOfASword` and
//! `Q10579_ContainingTheAttributePower` in `dist/game/data/scripts/quests/`:
//! Santiago teaches fishing, and four blacksmiths enchanting, augmenting, soul
//! crystals and attributes, each on practice gear. Each is worth a certificate.
//!
//! F176 on the start buttons. F224: four of the five paid at any step, and the
//! buttons that hand out the practice gear did so as often as pressed; four
//! pages were asked for that are not there, two of them at the first step, and
//! Santiago's had no button, so a closed window ended the mission; one button
//! of Ferris' did nothing; and three practice stones may all fail, which left
//! no way on: Ferris gives three more.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10566_best_choice::{MIN_LEVEL, QUEST_NAME as BEST_CHOICE};
use data::model::inventory::{Inventory, ItemInstance};
use network::server_packets::quest_sounds;

const PRACTICE_FISH: i32 = 46736;
const PRACTICE_BAIT: i32 = 46737;
const PRACTICE_FISHING_ROD: i32 = 46738;
const FISHING_SHOT: i32 = 38154;
const REWARD_FISHING_ROD_PACK: i32 = 46739;
const BAIT: i32 = 48537;
const FISH_NEEDED: i32 = 5;
const FISH_COUNT_VAR: &str = "FishWinCount";
const CATCH_PRACTICE_FISH: i32 = 557512;

const ENCHANT_SWORD: i32 = 48170;
const ENCHANT_SCROLL: i32 = 48171;

const AUGMENT_WEAPON: i32 = 36717;
const AUGMENT_SPIRIT_STONE: i32 = 36718;
const AUGMENT_GEMSTONE: i32 = 36719;

const SOUL_STORMBRINGER: i32 = 46629;
const SOUL_CRYSTAL: i32 = 46526;
const SOUL_GEMSTONE: i32 = 36722;

const ATTRIBUTE_SWORD: i32 = 48168;
/// The only practice stone there is: whatever element is chosen, it is fire.
const ATTRIBUTE_STONE: i32 = 48169;

pub struct Mission {
    id: i32,
    pub name: &'static str,
    html_dir: &'static str,
    npc: i32,
    items: &'static [i32],
    pub certificate: i32,
    /// The pages for who is too young and who has no Best Choice, where there
    /// are any.
    too_young: Option<&'static str>,
    no_best_choice: Option<&'static str>,
    start: &'static str,
    /// Pages that only tell, and the client's help page that opens with them.
    plain: &'static [(&'static str, Option<i32>)],
    /// What the teacher says at cond 1, 2 …; the last is when it is done.
    talk: &'static [&'static str],
    reward: &'static str,
    extra: &'static [(i32, i64)],
}

pub const Q10575: Mission = Mission {
    id: 10575,
    name: "Q10575_LetsGoFishing",
    html_dir: "quests/Q10575_LetsGoFishing",
    npc: 34138,
    items: &[PRACTICE_BAIT, PRACTICE_FISH, PRACTICE_FISHING_ROD],
    certificate: 48173,
    too_young: Some("noLevel.html"),
    no_best_choice: Some("99.html"),
    start: "02.htm",
    plain: &[("03.html", None), ("04.html", None)],
    talk: &["02.htm", "05.html", "06.html"],
    reward: "07.html",
    extra: &[(FISHING_SHOT, 60), (REWARD_FISHING_ROD_PACK, 1), (BAIT, 60)],
};

pub const Q10576: Mission = Mission {
    id: 10576,
    name: "Q10576_GlitteringWeapons",
    html_dir: "quests/Q10576_GlitteringWeapons",
    npc: 30471,
    items: &[ENCHANT_SWORD, ENCHANT_SCROLL],
    certificate: 48174,
    too_young: None,
    no_best_choice: None,
    start: "03.htm",
    plain: &[
        ("02.htm", None),
        ("04.html", Some(56)),
        ("05.html", None),
        ("07.html", None),
        ("11.html", Some(56)),
        ("12.html", None),
        ("13.html", Some(38)),
        ("14.html", None),
    ],
    talk: &["03.htm", "07.html", "15.html", "09.html"],
    reward: "10.html",
    extra: &[],
};

pub const Q10577: Mission = Mission {
    id: 10577,
    name: "Q10577_TemperARustingBlade",
    html_dir: "quests/Q10577_TemperARustingBlade",
    npc: 30677,
    items: &[AUGMENT_WEAPON, AUGMENT_SPIRIT_STONE, AUGMENT_GEMSTONE],
    certificate: 48175,
    too_young: Some("noLevel.html"),
    no_best_choice: Some("99.html"),
    start: "03.htm",
    plain: &[("02.htm", None), ("04.html", Some(57)), ("05.html", None)],
    talk: &["03.htm", "09.html", "07.html"],
    reward: "08.html",
    extra: &[],
};

pub const Q10578: Mission = Mission {
    id: 10578,
    name: "Q10578_TheSoulOfASword",
    html_dir: "quests/Q10578_TheSoulOfASword",
    npc: 31316,
    items: &[SOUL_STORMBRINGER, SOUL_CRYSTAL, SOUL_GEMSTONE],
    certificate: 48176,
    too_young: Some("noLevel.html"),
    no_best_choice: Some("99.html"),
    start: "03.htm",
    plain: &[
        ("02.htm", None),
        ("04.html", None),
        ("05.html", Some(40)),
        ("11.html", None),
    ],
    talk: &["09.html", "10.html", "07.html"],
    reward: "08.html",
    extra: &[],
};

pub const Q10579: Mission = Mission {
    id: 10579,
    name: "Q10579_ContainingTheAttributePower",
    html_dir: "quests/Q10579_ContainingTheAttributePower",
    npc: 30847,
    items: &[ATTRIBUTE_SWORD, ATTRIBUTE_STONE],
    certificate: 48177,
    too_young: None,
    no_best_choice: Some("99.html"),
    start: "03.htm",
    plain: &[
        ("02.htm", None),
        ("04.html", Some(58)),
        ("05.html", None),
        ("06.html", None),
        ("07.html", None),
        ("12.html", Some(58)),
        ("13.html", None),
        ("14.html", None),
        ("15.html", None),
        ("16.html", Some(41)),
    ],
    talk: &["04.html", "08.html", "11.html", "09.html"],
    reward: "10.html",
    extra: &[],
};

/// The player's practice piece.
fn piece<'a>(ctx: &'a QuestCtx, item_id: i32) -> Option<&'a ItemInstance> {
    ctx.world
        .objects
        .get_component::<Inventory>(&ctx.player)
        .and_then(|inv| inv.first_of_item(item_id))
}

impl Mission {
    fn page(&self, page: &str) -> String {
        format!("{}-{page}", self.npc)
    }

    /// The cond at which the work is done.
    fn done(&self) -> i32 {
        self.talk.len() as i32
    }

    /// A button that hands out practice gear, or moves the mission on.
    fn step(&self, ctx: &mut QuestCtx, page: &str) -> Option<&'static str> {
        match (self.id, page, ctx.cond()) {
            (10575, "05.html", 1) => {
                ctx.tutorial_show_id(111);
                ctx.set_cond(2, true);
                ctx.give_items(PRACTICE_BAIT, 50);
                ctx.give_items(PRACTICE_FISHING_ROD, 1);
                Some("05.html")
            }
            (10576, "06.html", 1) => {
                ctx.tutorial_show_id(38);
                ctx.give_items(ENCHANT_SWORD, 1);
                ctx.give_items(ENCHANT_SCROLL, 7);
                ctx.set_cond(2, true);
                Some("06.html")
            }
            (10576, "08.html", 2) => {
                if self.holds_all(ctx) {
                    return Some("16.html");
                }
                self.take_all(ctx);
                ctx.give_items(ENCHANT_SWORD, 1);
                ctx.give_items(ENCHANT_SCROLL, 3);
                ctx.set_cond(3, true);
                Some("08.html")
            }
            (10577, "06.html", 1) => {
                ctx.tutorial_show_id(39);
                ctx.give_items(AUGMENT_WEAPON, 1);
                ctx.give_items(AUGMENT_SPIRIT_STONE, 1);
                ctx.give_items(AUGMENT_GEMSTONE, 20);
                ctx.set_cond(2, true);
                Some("06.html")
            }
            (10578, "06.html", 1 | 2) => {
                ctx.tutorial_show_id(36);
                if self.holds_all(ctx) {
                    return Some("12.html");
                }
                self.take_all(ctx);
                ctx.give_items(SOUL_STORMBRINGER, 1);
                ctx.give_items(SOUL_CRYSTAL, 1);
                ctx.give_items(SOUL_GEMSTONE, 10);
                ctx.set_cond(2, true);
                Some("06.html")
            }
            (10579, "08.html", 1) => {
                ctx.set_cond(2, true);
                Some("08.html")
            }
            (10579, _, 2) => {
                let page = [
                    "fire.html",
                    "water.html",
                    "earth.html",
                    "wind.html",
                    "holy.html",
                    "dark.html",
                ]
                .into_iter()
                .find(|&p| p == page)?;
                ctx.tutorial_show_id(41);
                ctx.give_items(ATTRIBUTE_SWORD, 1);
                ctx.give_items(ATTRIBUTE_STONE, 3);
                ctx.set_cond(3, true);
                Some(page)
            }
            _ => None,
        }
    }

    fn holds_all(&self, ctx: &QuestCtx) -> bool {
        self.items.iter().all(|&i| ctx.quest_items_count(i) > 0)
    }

    fn take_all(&self, ctx: &mut QuestCtx) {
        for &item in self.items {
            ctx.take_items(item, -1);
        }
    }
}

impl QuestScript for Mission {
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
        std::slice::from_ref(&self.npc)
    }
    fn talk_npcs(&self) -> &[i32] {
        std::slice::from_ref(&self.npc)
    }
    fn quest_items(&self) -> &[i32] {
        self.items
    }
    fn handles_global_events(&self) -> bool {
        true
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            let page = self.too_young.map(str::to_string);
            return Some(page.unwrap_or_else(|| ctx.no_quest_html()));
        }
        if ctx.other_quest_cond(BEST_CHOICE) == 0 {
            let page = self.no_best_choice.map(|p| self.page(p));
            return Some(page.unwrap_or_else(|| ctx.no_quest_html()));
        }
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let page = event.strip_prefix(&self.page(""))?;
        if page == self.start {
            if ctx.is_created() {
                if self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
        } else if page == self.reward {
            if !ctx.is_cond(self.done()) {
                return None;
            }
            ctx.add_exp_and_sp(597_699_960, 597_690);
            ctx.give_items(self.certificate, 1);
            for &(item, count) in self.extra {
                ctx.give_items(item, count);
            }
            ctx.exit_quest(false, true);
        } else if let Some(&(_, help)) = self.plain.iter().find(|(p, _)| *p == page) {
            if let Some(id) = help {
                ctx.tutorial_show_id(id);
            }
        } else {
            return self.step(ctx, page).map(|p| self.page(p));
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        if ctx.is_created() {
            return Some(self.page("01.htm"));
        }
        if self.id == 10579 && ctx.is_cond(3) && ctx.quest_items_count(ATTRIBUTE_STONE) == 0 {
            ctx.give_items(ATTRIBUTE_STONE, 3);
            return Some(self.page("14.html"));
        }
        let page = self.talk.get(ctx.cond() as usize - 1)?;
        Some(self.page(page))
    }

    fn on_fishing(&self, ctx: &mut QuestCtx, win: bool) {
        if self.id != 10575 || !win || !ctx.has_qs() || !ctx.is_cond(2) {
            return;
        }
        let count = ctx.get_int(FISH_COUNT_VAR) + 1;
        ctx.set_var(FISH_COUNT_VAR, count.to_string());
        ctx.send_npc_log_list();
        if count >= FISH_NEEDED {
            ctx.set_cond(3, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn on_item_improved(&self, ctx: &mut QuestCtx, item_id: i32) {
        if !ctx.has_qs() || !ctx.is_started() {
            return;
        }
        let cond = ctx.cond();
        let Some(item) = piece(ctx, item_id) else {
            return;
        };
        let learned = match (self.id, item_id) {
            (10576, ENCHANT_SWORD) => {
                (cond == 2 && item.enchant_level >= 7) || (cond == 3 && item.enchant_level >= 3)
            }
            (10577, AUGMENT_WEAPON) => cond == 2 && item.is_augmented(),
            (10578, SOUL_STORMBRINGER) => cond == 2 && item.ensoul_options != [0; 2],
            (10579, ATTRIBUTE_SWORD) => cond == 3 && !item.attributes.is_empty(),
            _ => false,
        };
        if learned {
            ctx.set_cond(self.done(), true);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if self.id != 10575 || !ctx.is_cond(2) {
            return Vec::new();
        }
        vec![(CATCH_PRACTICE_FISH, true, ctx.get_int(FISH_COUNT_VAR))]
    }
}
