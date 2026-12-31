use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::name_of_evil;
use commons::util::lookup;
use network::server_packets::quest_sounds;

const MUSHIKA: i32 = 32114;
const KARAKAWEI: i32 = 32117;
const ULU_KAIMU: i32 = 32119;
const BALU_KAIMU: i32 = 32120;
const CHUTA_KAIMU: i32 = 32121;
const PUZZLE_FLOURISH: i32 = 5089;
const ORNITHOMIMUS_CLAW: i32 = 8779;
const DEINONYCHUS_BONE: i32 = 8780;
const EPITAPH_OF_WISDOM: i32 = 8781;
const GAZKH_FRAGMENT: i32 = 8782;
const MIN_LEVEL: i32 = 76;
const PREREQ: &str = "Q00124_MeetingTheElroki";

fn has(ctx: &QuestCtx, item: i32) -> bool {
    ctx.quest_items_count(item) > 0
}

/// (Ornithomimus id, claw drop chance out of 1000).
const CLAW_CHANCES: [(i32, i32); 5] = [
    (22200, 661),
    (22202, 661),
    (22201, 330),
    (22219, 327),
    (22224, 327),
];

/// (Deinonychus id, bone drop chance out of 1000).
const BONE_CHANCES: [(i32, i32); 5] = [
    (22203, 651),
    (22205, 651),
    (22204, 326),
    (22220, 319),
    (22225, 319),
];

const KILL_NPCS: &[i32] = &[
    22200, 22201, 22202, 22219, 22224, 22203, 22204, 22205, 22220, 22225,
];

struct Riddle {
    pillar: i32,
    cond: i32,
    /// The word, each letter also the variable that remembers it.
    letters: [&'static str; 4],
    /// What follows the letter in the event of its button.
    button: &'static str,
}

const ULU_RIDDLE: Riddle = Riddle {
    pillar: ULU_KAIMU,
    cond: 5,
    letters: ["T", "E", "P", "U"],
    button: "_One",
};
const BALU_RIDDLE: Riddle = Riddle {
    pillar: BALU_KAIMU,
    cond: 6,
    letters: ["T", "O", "O2", "N"],
    button: "_Two",
};
const CHUTA_RIDDLE: Riddle = Riddle {
    pillar: CHUTA_KAIMU,
    cond: 7,
    letters: ["W", "A", "G", "U"],
    button: "_Three",
};

impl Riddle {
    fn forget(&self, ctx: &mut QuestCtx) {
        for letter in self.letters {
            ctx.unset(letter);
        }
    }

    fn answer(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == format!("{}-07.html", self.pillar) {
            self.forget(ctx);
            return Some(event.to_string());
        }
        let letter = event.strip_suffix(self.button)?;
        let place = self.letters.iter().position(|l| *l == letter)?;
        ctx.set_var(letter, "1");
        let page = match place {
            0 => "04",
            1 => "05",
            2 => "06",
            _ => {
                let spelled = self.letters.iter().all(|l| ctx.get_int(l) > 0);
                let solved = ctx.is_cond(self.cond) && spelled;
                if solved {
                    ctx.set_var("Memo", "1");
                }
                self.forget(ctx);
                if solved { "08" } else { "07" }
            }
        };
        Some(format!("{}-{page}.html", self.pillar))
    }
}

pub struct Q00125TheNameOfEvil1;

impl QuestScript for Q00125TheNameOfEvil1 {
    fn id(&self) -> i32 {
        125
    }
    fn name(&self) -> &'static str {
        "Q00125_TheNameOfEvil1"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00125_TheNameOfEvil1"
    }
    fn start_npcs(&self) -> &[i32] {
        &[MUSHIKA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[MUSHIKA, KARAKAWEI, ULU_KAIMU, BALU_KAIMU, CHUTA_KAIMU]
    }
    fn kill_npcs(&self) -> &[i32] {
        KILL_NPCS
    }
    fn quest_items(&self) -> &[i32] {
        &[
            ORNITHOMIMUS_CLAW,
            DEINONYCHUS_BONE,
            EPITAPH_OF_WISDOM,
            GAZKH_FRAGMENT,
        ]
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let cond = ctx.cond();
        let html = match ctx.npc_id {
            MUSHIKA => mushika_talk(ctx, cond),
            KARAKAWEI if ctx.is_started() => karakawei_talk(ctx, cond),
            ULU_KAIMU if ctx.is_started() => riddle_talk(ctx, &ULU_RIDDLE, ["18", "19"]),
            BALU_KAIMU if ctx.is_started() => riddle_talk(ctx, &BALU_RIDDLE, ["17", "18"]),
            CHUTA_KAIMU if ctx.is_started() => chuta_talk(ctx, cond),
            _ => ctx.no_quest_html(),
        };
        Some(html)
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        let riddles = [&ULU_RIDDLE, &BALU_RIDDLE, &CHUTA_RIDDLE];
        if let Some(page) = riddles.iter().find_map(|riddle| riddle.answer(ctx, event)) {
            return Some(page);
        }
        match event {
            "32114-05.html" => {
                name_of_evil::start_after(ctx, MIN_LEVEL, PREREQ)?;
                Some(event.to_string())
            }
            "32114-08.html" => {
                if ctx.is_cond(1) {
                    ctx.give_items(GAZKH_FRAGMENT, 1);
                    ctx.set_cond(2, true);
                }
                Some(event.to_string())
            }
            "32117-09.html" => {
                if ctx.is_cond(2) {
                    ctx.set_cond(3, true);
                }
                Some(event.to_string())
            }
            "32117-15.html" => {
                if ctx.is_cond(4) {
                    ctx.set_cond(5, true);
                }
                Some(event.to_string())
            }
            "32119-18.html" => {
                if ctx.is_cond(5) {
                    ctx.set_cond(6, true);
                    ctx.unset("Memo");
                }
                Some(event.to_string())
            }
            "32120-17.html" => {
                if ctx.is_cond(6) {
                    ctx.set_cond(7, true);
                    ctx.unset("Memo");
                }
                Some(event.to_string())
            }
            "32121-11.html" => {
                ctx.set_var("Memo", "2");
                Some(event.to_string())
            }
            "32121-16.html" => {
                ctx.set_var("Memo", "3");
                Some(event.to_string())
            }
            "32121-18.html" => {
                if ctx.is_cond(7) && has(ctx, GAZKH_FRAGMENT) {
                    ctx.give_items(EPITAPH_OF_WISDOM, 1);
                    ctx.take_items(GAZKH_FRAGMENT, -1);
                    ctx.set_cond(8, true);
                    ctx.unset("Memo");
                }
                Some(event.to_string())
            }
            #[expect(
                clippy::case_sensitive_file_extension_comparisons,
                reason = "our own page names are lower case"
            )]
            _ if event.ends_with(".html") || event.ends_with(".htm") => Some(event.to_string()),
            _ => None,
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.retarget_random_party_member_on_cond(3) {
            return;
        }
        if let Some(chance) = lookup(&CLAW_CHANCES, ctx.npc_id) {
            if ctx.quest_items_count(ORNITHOMIMUS_CLAW) < 2 && ctx.roll(1000) < chance {
                ctx.give_items(ORNITHOMIMUS_CLAW, 1);
                ctx.play_sound(quest_sounds::ITEMGET);
            }
        } else if let Some(chance) = lookup(&BONE_CHANCES, ctx.npc_id)
            && ctx.quest_items_count(DEINONYCHUS_BONE) < 2
            && ctx.roll(1000) < chance
        {
            ctx.give_items(DEINONYCHUS_BONE, 1);
            ctx.play_sound(quest_sounds::ITEMGET);
        }
        if ctx.quest_items_count(ORNITHOMIMUS_CLAW) == 2
            && ctx.quest_items_count(DEINONYCHUS_BONE) == 2
        {
            ctx.set_cond(4, true);
        }
    }
}

fn mushika_talk(ctx: &mut QuestCtx, cond: i32) -> String {
    let pages = ["32114-01a.htm", "32114-01.htm", "32114-01b.htm"];
    if let Some(page) = name_of_evil::offer_after(ctx, MIN_LEVEL, PREREQ, pages) {
        return page;
    }
    match cond {
        1 => "32114-09.html".to_string(),
        2 => "32114-10.html".to_string(),
        3..=7 => "32114-11.html".to_string(),
        8 => {
            if has(ctx, EPITAPH_OF_WISDOM) {
                ctx.add_exp_and_sp(859_195, 86_603);
                ctx.exit_quest(false, true);
                "32114-12.html".to_string()
            } else {
                ctx.no_quest_html()
            }
        }
        _ => ctx.no_quest_html(),
    }
}

fn karakawei_talk(ctx: &mut QuestCtx, cond: i32) -> String {
    match cond {
        1 => "32117-01.html".to_string(),
        2 => "32117-02.html".to_string(),
        3 => "32117-10.html".to_string(),
        4 => {
            if ctx.quest_items_count(ORNITHOMIMUS_CLAW) >= 2
                && ctx.quest_items_count(DEINONYCHUS_BONE) >= 2
            {
                ctx.take_items(ORNITHOMIMUS_CLAW, -1);
                ctx.take_items(DEINONYCHUS_BONE, -1);
                "32117-11.html".to_string()
            } else {
                ctx.no_quest_html()
            }
        }
        5 => "32117-16.html".to_string(),
        6 | 7 => "32117-17.html".to_string(),
        8 => "32117-18.html".to_string(),
        _ => ctx.no_quest_html(),
    }
}

fn present_puzzle(ctx: &QuestCtx) {
    ctx.cast_visual_at(ctx.npc, ctx.player, PUZZLE_FLOURISH, 1, 1000, 0);
}

fn riddle_talk(ctx: &mut QuestCtx, riddle: &Riddle, [solved, later]: [&str; 2]) -> String {
    let cond = ctx.cond();
    let asks = riddle.cond;
    let page = if (1..asks).contains(&cond) {
        "01"
    } else if cond == asks && ctx.get_int("Memo") == 0 {
        present_puzzle(ctx);
        riddle.forget(ctx);
        "02"
    } else if cond == asks {
        "09"
    } else if cond == asks + 1 {
        solved
    } else {
        later
    };
    format!("{}-{page}.html", ctx.npc_id)
}

fn chuta_talk(ctx: &mut QuestCtx, cond: i32) -> String {
    match cond {
        1..=6 => "32121-01.html".to_string(),
        7 => {
            if ctx.get_int("Memo") == 0 {
                present_puzzle(ctx);
                CHUTA_RIDDLE.forget(ctx);
                "32121-02.html".to_string()
            } else {
                match ctx.get_int("Memo") {
                    1 => "32121-09.html".to_string(),
                    2 => "32121-19.html".to_string(),
                    3 => "32121-20.html".to_string(),
                    _ => ctx.no_quest_html(),
                }
            }
        }
        8 => "32121-21.html".to_string(),
        _ => ctx.no_quest_html(),
    }
}
