//! Investigate the Forest (10794) — port of
//! `dist/game/data/scripts/quests/Q10794_InvestigateTheForest/`: after 10793,
//! Hatuba has the Ertheia mage kill a hundred undead near the Cursed Village,
//! then search the Tombstone there, which yields an Old Jewelry Box.
//!
//! F176: the start button checks nothing; the port checks race, level, class
//! and 10793. F194: the Tombstone's button handed out the box and moved the
//! quest on at any time, from any NPC; the port gives it only at the
//! Tombstone, after the hundred kills, once.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10793_save_the_souls::{MIN_LEVEL, ertheia_mage_start_condition_html};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10794_InvestigateTheForest";

// NPCs
const HATUBA: i32 = 33849;
const TOMBSTONE: i32 = 31531;
const MONSTERS: [i32; 28] = [
    21562, // Guillotine's Ghost
    21563, // Bone Collector
    21564, // Skull Collector
    21565, // Bone Animator
    21566, // Skull Animator
    21567, // Bone Slayer
    21568, // Devil Bat
    21570, // Ghost of Betrayer
    21571, // Ghost of Rebel Soldier
    21572, // Bone Sweeper
    21573, // Atrox
    21574, // Bone Grinder
    21576, // Ghost of Guillotine
    21578, // Behemoth Zombie
    21579, // Ghost of Rebel Leader
    21580, // Bone Caster
    21581, // Bone Puppeteer
    21582, // Vampire Soldier
    21583, // Bone Scavenger
    21585, // Vampire Magician
    21586, // Vampire Adept
    21587, // Vampire Warrior
    21588, // Vampire Wizard
    21590, // Vampire Magister
    21593, // Vampire Warlord
    21596, // Requiem Lord
    21597, // Requiem Lord
    21599, // Requiem Priest
];
// Items
const OLD_JEWELRY_BOX: i32 = 39725;
const KILL_COUNT: &str = "KillCount";
const KILL_THE_UNDEAD_NEAR_THE_CURSED_VILLAGE: i32 = 579411;

pub struct Q10794InvestigateTheForest;

impl Q10794InvestigateTheForest {
    /// The Tombstone has something for the player: a hundred kills, no box.
    fn tombstone_ready(ctx: &QuestCtx) -> bool {
        ctx.get_int(KILL_COUNT) >= 100 && ctx.quest_items_count(OLD_JEWELRY_BOX) < 1
    }
}

impl QuestScript for Q10794InvestigateTheForest {
    fn id(&self) -> i32 {
        10794
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10794_InvestigateTheForest"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HATUBA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HATUBA, TOMBSTONE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[OLD_JEWELRY_BOX]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        ertheia_mage_start_condition_html(ctx).or_else(|| {
            (!ctx.other_quest_completed(crate::scripts::quests::q10793_save_the_souls::QUEST_NAME))
                .then(|| "restriction.html".to_string())
        })
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33849-03.htm" | "33849-04.htm" => {}
            "33849-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "31531-02.html"
                if ctx.npc_id == TOMBSTONE
                    && ctx.is_started()
                    && ctx.is_cond(1)
                    && Self::tombstone_ready(ctx) =>
            {
                ctx.give_items(OLD_JEWELRY_BOX, 1);
                ctx.set_cond(2, false);
                ctx.set_cond(4, true);
            }
            "33849-08.html" if ctx.is_started() && ctx.is_cond(4) => {
                ctx.take_items(OLD_JEWELRY_BOX, -1);
                ctx.give_story_quest_reward();
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(93856309, 4072);
                }
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let mut html = ctx.no_quest_html();
        if ctx.is_created() {
            html = "33849-02.htm".to_string();
        } else if ctx.is_started() {
            if ctx.npc_id == HATUBA {
                html = if ctx.is_cond(1) {
                    "33849-06.html"
                } else {
                    "33849-07.html"
                }
                .to_string();
            } else if Self::tombstone_ready(ctx) {
                html = "31531-01.html".to_string();
            }
        } else {
            html = ctx.already_completed_html();
        }
        Some(html)
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return;
        }
        let count = ctx.get_int(KILL_COUNT) + 1;
        ctx.set_var(KILL_COUNT, count.to_string());
        if count >= 100 {
            ctx.set_cond(1, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        let count = ctx.get_int(KILL_COUNT);
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) || count == 0 {
            return Vec::new();
        }
        vec![(KILL_THE_UNDEAD_NEAR_THE_CURSED_VILLAGE, true, count)]
    }
}
