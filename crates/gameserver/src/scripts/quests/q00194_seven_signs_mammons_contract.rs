//! Seven Signs, Mammon's Contract (194) — port of
//! `dist/game/data/scripts/quests/Q00194_SevenSignsMammonsContract/`: after
//! 193, Sir Gustav's movie, then Colin's three disguises: as a frog for the
//! Frog King's bead, as a child for Granny Tess' candy pouch, and as a
//! native for Kuta's glove; Claudia pays. F176: the start button checks
//! nothing; the port checks level, 193 and state. F203: the frog, Tess and
//! Kuta handed over their items to a player out of disguise (their talk
//! asks for it, their buttons did not); the port asks the disguise there
//! too. Round 9: Colin's buttons work only at Colin, who casts the
//! disguises.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00194_SevenSignsMammonsContract";

const SIR_GUSTAV_ATHEBALDT: i32 = 30760;
const CLAUDIA_ATHEBALDT: i32 = 31001;
const COLIN: i32 = 32571;
const FROG: i32 = 32572;
const TESS: i32 = 32573;
const KUTA: i32 = 32574;
const ATHEBALDTS_INTRODUCTION: i32 = 13818;
const MIN_LEVEL: i32 = 79;
const SSQ_CONTRACT_OF_MAMMON: i32 = 10;

/// One of Colin's disguises.
struct Disguise {
    /// The step the player spends in it.
    cond: i32,
    skill: i32,
    form: i32,
    /// What the one it fools hands over.
    item: i32,
    giver: i32,
    /// Colin's buttons: put it on again, take it off, hand the item in.
    again: &'static str,
    off: &'static str,
    hand_in: &'static str,
}

const DISGUISES: [Disguise; 3] = [
    Disguise {
        cond: 4,
        skill: 6201,
        form: 111,
        item: 13820, // Frog King's Bead
        giver: FROG,
        again: "32571-07.html",
        off: "32571-09.html",
        hand_in: "32571-11.html",
    },
    Disguise {
        cond: 7,
        skill: 6202,
        form: 112,
        item: 13821, // Granny Tess' Candy Pouch
        giver: TESS,
        again: "32571-15.html",
        off: "32571-17.html",
        hand_in: "32571-19.html",
    },
    Disguise {
        cond: 10,
        skill: 6203,
        form: 124,
        item: 13819, // Native's Glove
        giver: KUTA,
        again: "32571-23.html",
        off: "32571-25.html",
        hand_in: "32571-27.html",
    },
];

fn disguise(cond: i32) -> Option<&'static Disguise> {
    DISGUISES.iter().find(|d| d.cond == cond)
}

pub struct Q00194SevenSignsMammonsContract;

impl Q00194SevenSignsMammonsContract {
    /// Colin puts the disguise of `cond` on the player.
    fn disguise(ctx: &mut QuestCtx, cond: i32) {
        if let Some(d) = disguise(cond) {
            let (npc, player) = (ctx.npc, ctx.player);
            ctx.npc_cast(npc, player, d.skill, 1);
        }
    }
}

impl QuestScript for Q00194SevenSignsMammonsContract {
    fn id(&self) -> i32 {
        194
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00194_SevenSignsMammonsContract"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SIR_GUSTAV_ATHEBALDT]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[
            SIR_GUSTAV_ATHEBALDT,
            COLIN,
            FROG,
            TESS,
            KUTA,
            CLAUDIA_ATHEBALDT,
        ]
    }
    fn quest_items(&self) -> &[i32] {
        &[ATHEBALDTS_INTRODUCTION, 13819, 13820, 13821]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let refused = ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed(
                crate::scripts::quests::q00193_seven_signs_dying_message::QUEST_NAME,
            );
        refused.then(|| "30760-05.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        // Colin's buttons cast his disguise from `npc` (Java `npc.doCast`)
        // and move the step; sent by hand at another NPC, Java has that NPC
        // cast it. Java means Colin.
        if event.starts_with("32571-") && ctx.npc_id != COLIN {
            return None;
        }
        let cond = ctx.cond();
        let form = ctx.transform_id();
        let has = |ctx: &QuestCtx, item| ctx.quest_items_count(item) > 0;
        // Colin's buttons for the disguise of the step.
        for d in &DISGUISES {
            let holding = has(ctx, d.item);
            if event == d.again && cond == d.cond && form != d.form && !holding {
                Self::disguise(ctx, d.cond);
                return Some(event.to_string());
            }
            if event == d.off && cond == d.cond && form == d.form && !holding {
                ctx.stop_all_effects();
                return Some(event.to_string());
            }
            if event == d.hand_in && cond == d.cond + 1 && holding {
                ctx.take_items(d.item, -1);
                ctx.set_cond(d.cond + 2, true);
                if form == d.form {
                    ctx.stop_all_effects();
                }
                return Some(event.to_string());
            }
        }
        // The ones each disguise fools; F203: only in it.
        let fooled = |giver: i32| {
            DISGUISES
                .iter()
                .any(|d| d.giver == giver && cond == d.cond && form == d.form)
        };
        let shown = match event {
            "30760-02.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                true
            }
            "30760-03.html" => cond == 1,
            "30760-04.html" if cond == 1 => {
                ctx.play_sound(quest_sounds::MIDDLE);
                true
            }
            "showmovie" => {
                if cond == 1 {
                    ctx.set_cond(2, true);
                    let player = ctx.player;
                    ctx.play_movie(player, SSQ_CONTRACT_OF_MAMMON);
                }
                false
            }
            "30760-07.html" if cond == 2 => {
                ctx.give_items(ATHEBALDTS_INTRODUCTION, 1);
                ctx.set_cond(3, true);
                true
            }
            "32571-03.html" | "32571-04.html" => cond == 3 && has(ctx, ATHEBALDTS_INTRODUCTION),
            "32571-05.html" if cond == 3 && has(ctx, ATHEBALDTS_INTRODUCTION) => {
                ctx.take_items(ATHEBALDTS_INTRODUCTION, -1);
                Self::disguise(ctx, 4);
                ctx.set_cond(4, true);
                true
            }
            "32571-13.html" if cond == 6 => {
                Self::disguise(ctx, 7);
                ctx.set_cond(7, true);
                true
            }
            "32571-21.html" if cond == 9 => {
                Self::disguise(ctx, 10);
                ctx.set_cond(10, true);
                true
            }
            "32572-03.html" | "32572-04.html" => fooled(FROG),
            "32573-03.html" => fooled(TESS),
            "32574-03.html" | "32574-04.html" => fooled(KUTA),
            "32572-05.html" | "32573-04.html" | "32574-05.html" => {
                let giver = match event {
                    "32572-05.html" => FROG,
                    "32573-04.html" => TESS,
                    _ => KUTA,
                };
                if !fooled(giver) {
                    return None;
                }
                let item = disguise(cond).map_or(0, |d| d.item);
                ctx.give_items(item, 1);
                ctx.set_cond(cond + 1, true);
                true
            }
            "31001-02.html" => cond == 12,
            "31001-03.html" if cond == 12 => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some("level_check.html".to_string());
                }
                ctx.add_exp_and_sp(52518015, 5817677);
                ctx.exit_quest(false, true);
                true
            }
            _ => false,
        };
        shown.then(|| event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let npc = ctx.npc_id;
        if ctx.is_created() {
            let page = (npc == SIR_GUSTAV_ATHEBALDT).then_some("30760-01.htm");
            return Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string));
        }
        let cond = ctx.cond();
        let form = ctx.transform_id();
        let has = |ctx: &QuestCtx, item| ctx.quest_items_count(item) > 0;
        let page = match npc {
            SIR_GUSTAV_ATHEBALDT => match cond {
                1 => Some("30760-02.html"),
                2 => Some("30760-06.html"),
                3 if has(ctx, ATHEBALDTS_INTRODUCTION) => Some("30760-08.html"),
                _ => None,
            },
            COLIN => match cond {
                1 | 2 => Some("32571-01.html"),
                3 => has(ctx, ATHEBALDTS_INTRODUCTION).then_some("32571-02.html"),
                4 | 7 | 10 => disguise(cond).and_then(|d| {
                    let (out, in_) = match cond {
                        4 => ("32571-06.html", "32571-08.html"),
                        7 => ("32571-14.html", "32571-16.html"),
                        _ => ("32571-22.html", "32571-24.html"),
                    };
                    (!has(ctx, d.item)).then_some(if form != d.form { out } else { in_ })
                }),
                5 => has(ctx, 13820).then_some("32571-10.html"),
                6 => Some("32571-12.html"),
                8 => has(ctx, 13821).then_some("32571-18.html"),
                9 => Some("32571-20.html"),
                11 => has(ctx, 13819).then_some("32571-26.html"),
                12 => Some("32571-28.html"),
                _ => None,
            },
            FROG => match cond {
                1..=3 => Some("32572-01.html"),
                4 => Some(if form == 111 {
                    "32572-02.html"
                } else {
                    "32572-06.html"
                }),
                5 => (has(ctx, 13820) && form == 111).then_some("32572-07.html"),
                _ => None,
            },
            TESS => match cond {
                1..=6 => Some("32573-01.html"),
                7 => Some(if form == 112 {
                    "32573-02.html"
                } else {
                    "32573-05.html"
                }),
                8 => (has(ctx, 13821) && form == 112).then_some("32573-06.html"),
                _ => None,
            },
            KUTA => match cond {
                1..=9 => Some("32574-01.html"),
                10 => Some(if form == 124 {
                    "32574-02.html"
                } else {
                    "32574-06.html"
                }),
                11 => (has(ctx, 13819) && form == 124).then_some("32574-07.html"),
                _ => None,
            },
            CLAUDIA_ATHEBALDT => (cond == 12).then_some("31001-01.html"),
            _ => None,
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
