//! Fade to Black (10289) — port of
//! `dist/game/data/scripts/quests/Q10289_FadeToBlack/`: after Secret Mission
//! (10288), from 82, Greymore wants the raid boss Anays's Mark of Splendor
//! and trades it for a Moirai recipe. In a party one member gets it, the
//! others a Mark of Darkness (worth extra exp). F176, and F207: a member
//! given the Darkness mark could never earn the Splendor one, the Leather
//! Boots recipe was the Boots one, and the ring, earring and necklace
//! recipes were Vesper helmets.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const QUEST_NAME: &str = "Q10289_FadeToBlack";

const GREYMORE: i32 = 32757;
const ANAYS: i32 = 25701;
const MARK_OF_SPLENDOR: i32 = 15527;
const MARK_OF_DARKNESS: i32 = 15528;
const MIN_LEVEL: i32 = 82;

/// `(recipe, adena)` for the buttons `11`–`30`, in 32757-08.html's order.
const REWARDS: [(i32, i64); 20] = [
    (15775, 420_920), // Helmet
    (15776, 420_920), // Leather Helmet
    (15777, 420_920), // Circlet
    (15778, 0),       // Breastplate
    (15779, 168_360), // Leather Breastplate
    (15780, 168_360), // Tunic
    (15781, 252_540), // Gaiters
    (15782, 357_780), // Leather Leggings
    (15783, 357_780), // Stockings
    (15784, 505_100), // Gauntlets
    (15785, 505_100), // Leather Gloves
    (15786, 505_100), // Gloves
    (15787, 505_100), // Boots
    (15788, 505_100), // Leather Boots
    (15789, 505_100), // Shoes
    (15790, 496_680), // Sigil
    (15791, 496_680), // Shield
    (15812, 563_860), // Ring
    (15813, 509_040), // Earring
    (15814, 454_240), // Necklace
];

pub struct Q10289FadeToBlack;

/// One member's mark for Anays. `ctx` is this quest's context for them.
fn give_mark(ctx: &mut QuestCtx, lucky: bool) {
    if !ctx.has_qs() || !ctx.is_started() || !(1..3).contains(&ctx.cond()) {
        return;
    }
    let (mark, cond) = if lucky {
        (MARK_OF_SPLENDOR, 3)
    } else {
        (MARK_OF_DARKNESS, 2)
    };
    ctx.give_items(mark, 1);
    ctx.set_cond(cond, true);
}

impl QuestScript for Q10289FadeToBlack {
    fn id(&self) -> i32 {
        10289
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10289_FadeToBlack"
    }
    fn start_npcs(&self) -> &[i32] {
        &[GREYMORE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[GREYMORE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[ANAYS]
    }
    fn quest_items(&self) -> &[i32] {
        &[MARK_OF_SPLENDOR, MARK_OF_DARKNESS]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || !ctx
                .other_quest_completed(crate::scripts::quests::q10288_secret_mission::QUEST_NAME))
        .then(|| "32757-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let splendor = ctx.is_cond(3) && ctx.quest_items_count(MARK_OF_SPLENDOR) > 0;
        match event {
            "32757-02.htm" => {}
            "32757-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "32757-06.html" => {
                let page = if splendor {
                    "32757-08.html"
                } else if ctx.is_cond(2) && ctx.quest_items_count(MARK_OF_DARKNESS) > 0 {
                    "32757-07.html"
                } else {
                    event
                };
                return Some(page.to_string());
            }
            _ => {
                let choice = event.parse::<usize>().ok()?.checked_sub(11)?;
                let &(recipe, adena) = REWARDS.get(choice)?;
                if !splendor {
                    return None;
                }
                ctx.reward_items(recipe, 1);
                if adena > 0 {
                    ctx.give_adena(adena, true);
                }
                let marks = ctx.quest_items_count(MARK_OF_DARKNESS);
                if marks > 0 {
                    ctx.add_exp_and_sp(55_983 * marks, 136_500 * marks);
                }
                ctx.exit_quest(false, true);
                return Some("32757-09.html".to_string());
            }
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            "32757-01.htm"
        } else if ctx.is_completed() {
            "32757-10.html"
        } else if ctx.is_cond(1) {
            "32757-04.html"
        } else {
            "32757-05.html"
        };
        Some(page.to_string())
    }

    /// `getRandomPartyMemberState(killer, -1, 3, anays)` with
    /// `checkPartyMember` (cond below 3) picks one member, who must stand in
    /// party range; the whole party is then rewarded.
    fn on_kill(&self, ctx: &mut QuestCtx) {
        let killer = ctx.player;
        let party = ctx.party_members();
        let members = if party.is_empty() {
            vec![killer]
        } else {
            party
        };
        let mut pool = Vec::new();
        for &member in &members {
            let wants_mark = ctx
                .with_player_quest(member, QUEST_NAME, |qs| {
                    qs.has_qs() && qs.is_started() && qs.cond() < 3
                })
                .unwrap_or(false);
            if wants_mark {
                let weight = if member == killer { 3 } else { 1 };
                pool.extend(std::iter::repeat_n(member, weight));
            }
        }
        if pool.is_empty() {
            return;
        }
        let pick = pool[ctx.roll(pool.len() as i32) as usize];
        let range = ctx.world.cfg.character.alt_party_range;
        if !ctx.in_range_of_npc(pick, range, true) {
            return;
        }
        let lucky = ctx.roll(members.len() as i32) as usize;
        for (i, &member) in members.iter().enumerate() {
            ctx.with_player_quest(member, QUEST_NAME, |qs| give_mark(qs, i == lucky));
        }
    }
}
