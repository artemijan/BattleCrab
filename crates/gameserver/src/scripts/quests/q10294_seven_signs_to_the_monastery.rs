//! Seven Signs, To the Monastery of Silence (10294) — port of
//! `dist/game/data/scripts/quests/Q10294_SevenSignsToTheMonasteryOfSilence/`:
//! after 10293, from 81, Elcadia sends the player into the monastery
//! ([`crate::scripts::instances::ssq_monastery_of_silence`]), where Eris asks for the right book
//! out of four in each of the four watchers' rooms.
//!
//! F176 on the start button. F210: a right book's button worked from
//! anywhere, at any cond and over and over, with its monsters each time;
//! Elcadia's blessing fell on herself and not on the player; Eris's reward
//! button did not ask about the subclass her page refuses; and the Odd Globe
//! would not take back a player who left before seeing Eris again. Round 9:
//! Eris's step button works only at Eris.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::instances::ssq_monastery_of_silence::{
    ELCADIA as ELCADIA_INSTANCE, ERIS, monastery_of,
};

pub const QUEST_NAME: &str = "Q10294_SevenSignsToTheMonasteryOfSilence";

const ELCADIA: i32 = 32784;
const SOLINAS_EVIL_THOUGHTS: i32 = 32793;
const JUDE_VAN_ETINA: i32 = 32797;
const RELIC_GUARDIAN: i32 = 32803;
const RELIC_WATCHER1: i32 = 32804;
const RELIC_WATCHER4: i32 = 32807;
const ODD_GLOBE: i32 = 32815;
const READING_DESK1: i32 = 32821;
const READING_DESK16: i32 = 32836;
const JUDE_EVIL_THOUGHTS: i32 = 32888;
const SOLINA_LAY_BROTHER: i32 = 22125;
const GUIDE_SOLINA: i32 = 27415;
const MIN_LEVEL: i32 = 81;

const VAMPIRIC_RAGE: i32 = 6727;
const RESIST_HOLY: i32 = 6729;
/// Wind Walk, Empower, Acumen and Berserker Spirit of Elcadia.
const MAGE_BUFFS: [i32; 4] = [6714, 6721, 6722, 6717];
/// Wind Walk, Haste, Might and Berserker Spirit of Elcadia.
const WARRIOR_BUFFS: [i32; 4] = [6714, 6715, 6716, 6717];
/// `Movie.SSQ2_HOLY_BURIAL_GROUND_CLOSING`.
const BURIAL_GROUND_CLOSING: i32 = 25;

/// The reading desks with the right books, and the mark each leaves.
const RIGHT_DESKS: [(i32, &str); 4] = [
    (READING_DESK1, "good1"),
    (32825, "good2"),
    (32829, "good3"),
    (32833, "good4"),
];

pub struct Q10294SevenSignsToTheMonastery;

fn all_books_read(ctx: &QuestCtx) -> bool {
    RIGHT_DESKS.iter().all(|&(_, mark)| ctx.get_int(mark) == 1)
}

/// The `book`th right book (from 0), opened at its own desk.
fn read_right_book(ctx: &mut QuestCtx, book: usize) -> Option<String> {
    let (desk_id, mark) = RIGHT_DESKS[book];
    if !ctx.is_cond(2) || ctx.npc_id != desk_id || ctx.get_int(mark) == 1 {
        return None;
    }
    let (desk, player, world) = (ctx.npc, ctx.player, ctx.npc_instance());
    ctx.set_var(mark, "1");
    ctx.npc_set_display_effect(desk, 1);
    match book {
        0 => ctx.add_timer("SPAWN_MOBS", 22_000, desk, player),
        1 => {
            ctx.npc_cast(desk, player, VAMPIRIC_RAGE, 1);
        }
        _ => {
            let (helper, at) = if book == 2 {
                (JUDE_VAN_ETINA, (85783, -253471, -8320, 65))
            } else {
                (SOLINAS_EVIL_THOUGHTS, (85793, -247581, -8320, 0))
            };
            if let Some(helper) = ctx.add_spawn(helper, at, false, 0, world) {
                ctx.npc_cast(helper, player, RESIST_HOLY, 1);
            }
        }
    }
    if all_books_read(ctx) {
        ctx.play_movie(player, BURIAL_GROUND_CLOSING);
    }
    Some("32821-02.html".to_string())
}

impl QuestScript for Q10294SevenSignsToTheMonastery {
    fn id(&self) -> i32 {
        10294
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10294_SevenSignsToTheMonasteryOfSilence"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ELCADIA, ODD_GLOBE, ELCADIA_INSTANCE, RELIC_GUARDIAN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[
            ELCADIA,
            ELCADIA_INSTANCE,
            ERIS,
            RELIC_GUARDIAN,
            ODD_GLOBE,
            READING_DESK1,
            32822,
            32823,
            32824,
            32825,
            32826,
            32827,
            32828,
            32829,
            32830,
            32831,
            32832,
            32833,
            32834,
            32835,
            READING_DESK16,
            JUDE_VAN_ETINA,
            SOLINAS_EVIL_THOUGHTS,
            RELIC_WATCHER1,
            32805,
            32806,
            RELIC_WATCHER4,
        ]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[ELCADIA_INSTANCE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed(
                crate::scripts::quests::q10293_seven_signs_forbidden_book::QUEST_NAME,
            ))
        .then(|| "32784-07.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let cond = ctx.cond();
        match event {
            "32784-03.htm" | "32784-04.htm" => {}
            "32784-05.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "32792-02.html" if cond == 1 => {}
            "32792-03.html" if cond == 1 && ctx.npc_id == ERIS => ctx.set_cond(2, true),
            "32792-04.html" | "32792-05.html" | "32792-06.html" | "32803-02.html"
            | "32803-03.html" | "32822-02.html"
                if cond == 2 => {}
            "32804-02.html" | "32804-04.html" | "32804-06.html" | "32804-07.html"
            | "32804-08.html" | "32804-09.html" | "32804-10.html" | "32805-02.html"
            | "32805-04.html" | "32805-06.html" | "32805-07.html" | "32805-08.html"
            | "32805-09.html" | "32805-10.html" | "32806-02.html" | "32806-04.html"
            | "32806-06.html" | "32806-07.html" | "32806-08.html" | "32806-09.html"
            | "32806-10.html" | "32807-02.html" | "32807-04.html" | "32807-06.html"
            | "32807-07.html" | "32807-08.html" | "32807-09.html" | "32807-10.html"
                if cond == 2 => {}
            "32792-08.html" if cond == 3 && ctx.npc_id == ERIS => {
                if ctx.is_subclass_active() {
                    return Some("32792-09.html".to_string());
                }
                for (_, mark) in RIGHT_DESKS {
                    ctx.unset(mark);
                }
                ctx.add_exp_and_sp(25_000_000, 2_500_000);
                ctx.exit_quest(false, true);
            }
            "BUFF" => {
                if ctx.npc_id == ELCADIA_INSTANCE && monastery_of(ctx).is_some() {
                    let buffs = if ctx.is_mage_class() {
                        MAGE_BUFFS
                    } else {
                        WARRIOR_BUFFS
                    };
                    for buff in buffs {
                        ctx.npc_trigger_cast_on_player(buff, 1);
                    }
                }
                return None;
            }
            "RIGHT_BOOK1" => return read_right_book(ctx, 0),
            "RIGHT_BOOK2" => return read_right_book(ctx, 1),
            "RIGHT_BOOK3" => return read_right_book(ctx, 2),
            "RIGHT_BOOK4" => return read_right_book(ctx, 3),
            "DONE1" | "DONE2" | "DONE3" | "DONE4" if cond == 2 => {
                let room = usize::from(event.as_bytes()[4] - b'1');
                let page = if ctx.get_int(RIGHT_DESKS[room].1) == 1 {
                    "05"
                } else {
                    "03"
                };
                return Some(format!("{}-{page}.html", RELIC_WATCHER1 + room as i32));
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, _event: &str) {
        let world = ctx.npc_instance();
        for id in [
            JUDE_EVIL_THOUGHTS,
            GUIDE_SOLINA,
            SOLINA_LAY_BROTHER,
            SOLINA_LAY_BROTHER,
        ] {
            ctx.add_spawn(id, (88655, -250591, -8320, 144), false, 0, world);
        }
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("32787.html".to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = match (ctx.npc_id, ctx.cond()) {
            (ELCADIA, _) if ctx.is_completed() => "32784-02.html",
            (ELCADIA, _) if ctx.is_created() => "32784-01.htm",
            (ELCADIA, 1) => "32784-06.html",
            (ERIS, 1) => "32792-01.html",
            (ERIS, 2) => "32792-04.html",
            (ERIS, 3) if ctx.is_subclass_active() => "32792-09.html",
            (ERIS, 3) => "32792-07.html",
            (RELIC_GUARDIAN, 2) if all_books_read(ctx) => {
                ctx.set_cond(3, true);
                "32803-04.html"
            }
            (RELIC_GUARDIAN, 2) => "32803-01.html",
            (RELIC_GUARDIAN, 3) => "32803-05.html",
            (ODD_GLOBE, _) => "32815-01.html",
            (ELCADIA_INSTANCE, 1) => "32787-01.html",
            (ELCADIA_INSTANCE, 2) => "32787-02.html",
            (desk @ READING_DESK1..=READING_DESK16, cond) => {
                match RIGHT_DESKS.iter().find(|(id, _)| *id == desk) {
                    Some((_, mark)) if ctx.get_int(mark) == 1 => "32821-03.html",
                    Some(_) if cond == 2 => return Some(format!("{desk}-01.html")),
                    None if cond == 2 => "32822-01.html",
                    _ => return Some(ctx.no_quest_html()),
                }
            }
            (
                npc @ (SOLINAS_EVIL_THOUGHTS | JUDE_VAN_ETINA | RELIC_WATCHER1..=RELIC_WATCHER4),
                2,
            ) => return Some(format!("{npc}-01.html")),
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
