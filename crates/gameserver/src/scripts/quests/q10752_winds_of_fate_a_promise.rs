use crate::game_loop::quests::tables::{
    Cond::{Category, Race},
    StartRule, Step,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10751_winds_of_fate_encounters::{
    self as q10751, ERTHEIA, TOP_CENTER, transfer, tutorial_bypass,
};
use commons::number::ToNumber;

pub const QUEST_NAME: &str = "Q10752_WindsOfFateAPromise";

const KATALIN: i32 = 33943;
const AYANTHE: i32 = 33942;
const KARLA: i32 = 33933;
const SIEGMUND: i32 = 31321;
const LOMBERT: i32 = 31317;
const MYSTERIOUS_WIZARD: i32 = 31522;
const TOMBSTONE: i32 = 31523;
const GHOST_OF_VON_HELLMAN: i32 = 31524;
const BROKEN_BOOKSHELF: i32 = 31526;

const NAVARI_MARK: i32 = 39536;
const PROPHECY_MACHINE_FRAGMENT: i32 = 39537;
pub(in crate::scripts) const KAIN_PROPHECY_MACHINE_FRAGMENT: i32 = 39538;
const SOULSHOT: i32 = 1467;
const SPIRITSHOT: i32 = 3952;
const BLESSED_SCROLL_OF_RESURRECTION: i32 = 33518;
const PAULINAS_EQUIPMENT_SET: i32 = 46852;

const TELEPORT_LOC: (i32, i32, i32) = (-81948, 249_635, -3371);
const GHOST_SPAWN_LOC: (i32, i32, i32, i32) = (51483, -54407, -3160, 0);

const MIN_LEVEL: i32 = 76;
const GHOST_MS: u64 = 20000;
const GHOST_UNTIL_VAR: &str = "ghost_until";
const RIPPER: i32 = 186;
const STRATOMANCER: i32 = 187;

const TALK_TO_THE_GHOST_OF_VON_HELLMANN: i32 = 1_802_589;
const TIME_TO_MOVE_ONTO_THE_NEXT_PLACE: i32 = 1_802_509;
pub(in crate::scripts) const MAGISTER_AYANTHE_HAS_SENT_A_LETTER: i32 = 1_802_611;
pub(in crate::scripts) const MASTER_KATALIN_HAS_SENT_A_LETTER: i32 = 1_802_610;

const START: &[StartRule] = &[
    (Race(ERTHEIA), ""),
    (Category("ERTHEIA_SECOND_CLASS_GROUP"), ""),
];

const TALK_NPCS: &[i32] = &[
    KATALIN,
    AYANTHE,
    KARLA,
    SIEGMUND,
    LOMBERT,
    MYSTERIOUS_WIZARD,
    GHOST_OF_VON_HELLMAN,
    TOMBSTONE,
    BROKEN_BOOKSHELF,
];

const PAYOUT: &[Step] = &[
    Step::AdenaExact(1_599_120),
    Step::Give(SOULSHOT, 8000),
    Step::Give(SPIRITSHOT, 8000),
    Step::Give(BLESSED_SCROLL_OF_RESURRECTION, 3),
    Step::Give(PAULINAS_EQUIPMENT_SET, 1),
    Step::ExpSp(42_000_000, 0),
    Step::Finish,
];

pub struct Q10752WindsOfFateAPromise;

impl Q10752WindsOfFateAPromise {
    /// Returns whether the transfer was made.
    fn change_class(ctx: &mut QuestCtx, cond: i32, new_class: i32) -> bool {
        transfer(ctx, cond, new_class, (24, PAYOUT))
    }

    /// Moves `from` to `from + 1`; returns whether the step was taken.
    fn step(ctx: &mut QuestCtx, from: i32) -> bool {
        if ctx.is_cond(from) {
            ctx.set_cond(from + 1, true);
            return true;
        }
        false
    }

    fn created_talk(ctx: &QuestCtx, own_side: bool, own: &str, refuse: &str) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            return Some(refuse.to_string());
        }
        if !ctx.has_other_quest_state(q10751::QUEST_NAME) {
            return None;
        }
        if ctx.other_quest_completed(q10751::QUEST_NAME) && own_side {
            return Some(own.to_string());
        }
        Some(refuse.to_string())
    }
}

pub(in crate::scripts) fn show_side_letter(ctx: &mut QuestCtx, quest_id: i32) {
    let letter = if ctx.is_mage_class() {
        MAGISTER_AYANTHE_HAS_SENT_A_LETTER
    } else {
        MASTER_KATALIN_HAS_SENT_A_LETTER
    };
    ctx.send_screen_message_npc_string(letter, TOP_CENTER, 10000);
    ctx.tutorial_show_question_mark(quest_id, 1);
}

pub(in crate::scripts) fn popup_by_mark(ctx: &mut QuestCtx, quest: i32, mark_id: i32, part: i32) {
    if mark_id != quest || ctx.has_qs() {
        return;
    }
    let (voice, page) = if ctx.is_mage_class() {
        ("aris", "popup1.html")
    } else {
        ("katrina", "popup2.html")
    };
    ctx.play_voice(&format!("Npcdialog1.{voice}_quest_{part}"));
    ctx.tutorial_show_html_file(page);
}

impl QuestScript for Q10752WindsOfFateAPromise {
    fn id(&self) -> i32 {
        10752
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10752_WindsOfFateAPromise"
    }
    fn start_npcs(&self) -> &[i32] {
        &[KATALIN, AYANTHE]
    }
    fn talk_npcs(&self) -> &[i32] {
        TALK_NPCS
    }
    fn quest_items(&self) -> &[i32] {
        &[
            NAVARI_MARK,
            PROPHECY_MACHINE_FRAGMENT,
            KAIN_PROPHECY_MACHINE_FRAGMENT,
        ]
    }
    fn handles_global_events(&self) -> bool {
        true
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33933-02.html" | "33933-03.html" | "33943-02.htm" | "33943-03.htm"
            | "33943-04.htm" | "33942-02.htm" | "33942-03.htm" | "33942-04.htm"
            | "31522-02.html" | "31522-03.html" | "31522-04.html" | "31321-02.html"
            | "31317-02.html" | "31317-03.html" | "31317-04.html" | "31523-02.html"
            | "31524-02.html" | "31526-02.html" | "33933-07.html" | "33933-08.html"
            | "33943-08.html" | "33943-09.html" | "33942-08.html" | "33942-11.html" => {
                return Some(event.to_string());
            }
            "33942-05.html" | "33943-05.html" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
                return Some(event.to_string());
            }
            "33933-04.html" => {
                if ctx.is_cond(1) {
                    ctx.give_items(NAVARI_MARK, 1);
                    ctx.give_items(PROPHECY_MACHINE_FRAGMENT, 1);
                    ctx.set_cond(2, true);
                    return Some(event.to_string());
                }
            }
            "31321-03.html" | "31317-05.html" | "31522-05.html" | "31526-03.html" => {
                let from = match event {
                    "31321-03.html" => 2,
                    "31317-05.html" => 3,
                    "31522-05.html" => 4,
                    _ => 7,
                };
                if Self::step(ctx, from) {
                    return Some(event.to_string());
                }
            }
            "31523-03.html" => {
                // The ghost is called on the step 5 to 6, and again on 6 for
                // one who let it leave.
                Self::step(ctx, 5);
                if ctx.is_cond(6) {
                    ctx.send_screen_message_npc_string(
                        TALK_TO_THE_GHOST_OF_VON_HELLMANN,
                        TOP_CENTER,
                        5000,
                    );
                    let now = commons::util::now_millis() / 1000;
                    if now >= i64::from(ctx.get_int(GHOST_UNTIL_VAR)) {
                        ctx.add_spawn(GHOST_OF_VON_HELLMAN, GHOST_SPAWN_LOC, true, GHOST_MS, 0);
                        let until = now + (GHOST_MS / 1000).to_i64();
                        ctx.set_var(GHOST_UNTIL_VAR, until.to_string());
                    }
                    return Some(event.to_string());
                }
            }
            "31524-03.html" => {
                if ctx.is_cond(6) {
                    ctx.set_cond(7, true);
                    ctx.send_screen_message_npc_string(
                        TIME_TO_MOVE_ONTO_THE_NEXT_PLACE,
                        TOP_CENTER,
                        5000,
                    );
                    return Some(event.to_string());
                }
            }
            "checkClass" => {
                if ctx.is_cond(9) {
                    ctx.take_items(NAVARI_MARK, -1);
                    ctx.take_items(PROPHECY_MACHINE_FRAGMENT, -1);
                    ctx.take_items(KAIN_PROPHECY_MACHINE_FRAGMENT, -1);
                    if ctx.is_mage_class() {
                        ctx.set_cond(10, true);
                        return Some("33933-10.html".to_string());
                    }
                    ctx.set_cond(11, true);
                    return Some("33933-09.html".to_string());
                }
            }
            "33942-12.html" => {
                if Self::change_class(ctx, 10, STRATOMANCER) {
                    return Some(event.to_string());
                }
            }
            "33943-10.html" if Self::change_class(ctx, 11, RIPPER) => {
                return Some(event.to_string());
            }
            _ => {}
        }
        None
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let mage = ctx.is_mage_class();
        if ctx.is_created() {
            return match ctx.npc_id {
                KATALIN => Self::created_talk(ctx, !mage, "33943-01.htm", "33943-12.html"),
                AYANTHE => Self::created_talk(ctx, mage, "33942-01.htm", "33942-09.html"),
                _ => Some(ctx.no_quest_html()),
            };
        }
        let cond = ctx.cond();
        let html = match (ctx.npc_id, cond) {
            (KATALIN, 1) => "33943-06.html",
            (KATALIN, 11) => "33943-07.html",
            (AYANTHE, 1) => "33942-06.html",
            (AYANTHE, 10) => "33942-07.html",
            (KARLA, 1) => "33933-01.html",
            (KARLA, 2) => "33933-05.html",
            (KARLA, 9) => "33933-06.html",
            (KARLA, 10) => "33933-12.html",
            (KARLA, 11) => "33933-11.html",
            (SIEGMUND, 2) => "31321-01.html",
            (SIEGMUND, 3) => "31321-04.html",
            (LOMBERT, 3) => "31317-01.html",
            (LOMBERT, 4) => "31317-06.html",
            (MYSTERIOUS_WIZARD, 4) => "31522-01.html",
            (MYSTERIOUS_WIZARD, 5) => "31522-06.html",
            (TOMBSTONE, 5 | 6) => "31523-01.html",
            (TOMBSTONE, 7) => "31523-03.html",
            (GHOST_OF_VON_HELLMAN, 6) => "31524-01.html",
            (GHOST_OF_VON_HELLMAN, 7) => "31524-03.html",
            (BROKEN_BOOKSHELF, 7) => "31526-01.html",
            (BROKEN_BOOKSHELF, 8) => "31526-03.html",
            (BROKEN_BOOKSHELF, 9) => "31526-04.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(html.to_string())
    }

    fn on_tutorial_mark(&self, ctx: &mut QuestCtx, mark_id: i32) {
        popup_by_mark(ctx, self.id(), mark_id, 1);
    }

    fn on_player_bypass(&self, ctx: &mut QuestCtx, command: &str) {
        tutorial_bypass(ctx, self.id(), command, TELEPORT_LOC);
    }

    fn on_level_changed(&self, ctx: &mut QuestCtx, old_level: i32, new_level: i32) {
        if ctx.world.cfg.character.disable_tutorial {
            return;
        }
        if !ctx.has_qs()
            && ctx.player_race() == ERTHEIA
            && old_level < new_level
            && new_level >= MIN_LEVEL
            && ctx.is_in_category("ERTHEIA_SECOND_CLASS_GROUP")
        {
            show_side_letter(ctx, self.id());
        }
    }

    fn on_login(&self, ctx: &mut QuestCtx) {
        if ctx.world.cfg.character.disable_tutorial {
            return;
        }
        if !ctx.has_qs()
            && ctx.player_race() == ERTHEIA
            && ctx.player_level() >= MIN_LEVEL
            && ctx.is_in_category("ERTHEIA_SECOND_CLASS_GROUP")
        {
            show_side_letter(ctx, self.id());
        }
    }
}
