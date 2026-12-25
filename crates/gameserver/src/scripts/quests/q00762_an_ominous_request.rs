//! An Ominous Request (762) — port of
//! `dist/game/data/scripts/quests/Q00762_AnOminousRequest/`: the Mysterious
//! Wizard's daily for non-Ertheia mages at 65–70 in the Forest of the Dead.
//! Fifty Monster Bones open the hand-in, and every Monster Blood gathered
//! after them raises the pay. F176: the start button checks nothing; the
//! port checks race, level and class group. F196: Java lists the Requiem
//! Priest twice, so each one killed rolled the drop twice; the port lists it
//! once. Round 22: the offer after the daily reset checks the start
//! conditions.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::scripts::quests::q10751_winds_of_fate_encounters::TOP_CENTER;
use data::model::quest::state;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00762_AnOminousRequest";

const MYSTERIOUS_WIZARD: i32 = 31522;
const MONSTERS: [i32; 38] = [
    21547, // Corrupted Knight
    21551, // Resurrected Royal Guard
    21553, // Trampled Man
    21557, // Bone Snatcher
    21559, // Bone Maker
    21561, // Sacrificed Man
    21563, // Bone Collector
    21565, // Bone Animator
    21567, // Bone Slayer
    21570, // Ghost of Betrayer
    21572, // Bone Sweeper
    21574, // Bone Grinder
    21578, // Behemoth Zombie
    21580, // Bone Caster
    21581, // Bone Puppeteer
    21583, // Bone Scavenger
    21587, // Vampire Warrior
    21590, // Vampire Magister
    21593, // Vampire Warlord
    21596, // Requiem Lord
    21599, // Requiem Priest
    21549, // Corrupted Royal Guard
    21555, // Slaughter Executioner
    21560, // Bone Shaper
    21562, // Guillotine's Ghost
    21564, // Skull Collector
    21566, // Skull Animator
    21568, // Devil Bat
    21571, // Ghost of Rebel Soldier
    21573, // Atrox
    21576, // Ghost of Guillotine
    21579, // Ghost of Rebel Leader
    21582, // Vampire Soldier
    21585, // Vampire Magician
    21586, // Vampire Adept
    21588, // Vampire Wizard
    21591, // Vampire Magister
    21595, // Vampire Warlord
];
// Items
const BONE: i32 = 36670; // Monster Bone
const BLOOD: i32 = 36671; // Monster Blood
const STEEL_DOOR_BOX: i32 = 37391; // Steel Door Guild Reward Box (Low-grade)
/// Minimum blood count, exp, sp and boxes, best first.
const REWARD: [(i64, i64, i64, i64); 10] = [
    (900, 141_403_500, 33_930, 10),
    (800, 127_263_150, 30_537, 9),
    (700, 113_122_800, 27_144, 8),
    (600, 98_982_450, 23_751, 7),
    (500, 84_842_100, 20_358, 6),
    (400, 70_701_750, 16_965, 5),
    (300, 56_546_400, 13_572, 4),
    (200, 42_421_050, 10_179, 3),
    (100, 28_280_700, 6789, 2),
    (0, 14_140_350, 3393, 1),
];
const MIN_LEVEL: i32 = 65;
const MAX_LEVEL: i32 = 70;
const ERTHEIA: i32 = 6;
const CLASS_GROUP: &str = "MAGE_GROUP";
const YOU_CAN_GATHER_MORE: i32 = 1802544;

pub struct Q00762AnOminousRequest;

impl QuestScript for Q00762AnOminousRequest {
    fn id(&self) -> i32 {
        762
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00762_AnOminousRequest"
    }
    fn start_npcs(&self) -> &[i32] {
        &[MYSTERIOUS_WIZARD]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[MYSTERIOUS_WIZARD]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[BONE, BLOOD]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("31522-10.html".to_string());
        }
        let refused =
            ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "").is_some() || !ctx.is_in_category(CLASS_GROUP);
        refused.then(|| "31522-11.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31522-02.htm" | "31522-03.htm" | "31522-07.html" | "31522-08.html" => {}
            "31522-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "31522-09.html" if ctx.is_started() && ctx.is_cond(2) => {
                let count = ctx.quest_items_count(BLOOD);
                let &(_, exp, sp, boxes) = REWARD.iter().find(|r| count >= r.0)?;
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(exp, sp);
                }
                ctx.give_items(STEEL_DOOR_BOX, boxes);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some(ctx.already_completed_daily_html());
            }
            ctx.set_state(state::CREATED);
            // Java offers `01` straight after the reset, past the start
            // conditions (race, level band, mage group) the dispatcher reads
            // for every other new quest; the port reads them here too, as
            // round 7 did for 764.
            if let Some(html) = self.start_condition_html(ctx) {
                return Some(html);
            }
        }
        Some(
            if ctx.is_created() {
                "31522-01.htm"
            } else if ctx.is_cond(1) {
                "31522-05.html"
            } else {
                "31522-06.html"
            }
            .to_string(),
        )
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || ctx.cond() > 2 || ctx.roll(100) >= 15 {
            return;
        }
        if ctx.quest_items_count(BONE) < 50 {
            ctx.give_items(BONE, 1);
            ctx.play_sound(quest_sounds::ITEMGET);
            if ctx.quest_items_count(BONE) >= 50 {
                ctx.set_cond(2, true);
                ctx.send_screen_message_npc_string(YOU_CAN_GATHER_MORE, TOP_CENTER, 6000);
            }
        } else {
            ctx.give_items(BLOOD, 1);
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }
}
