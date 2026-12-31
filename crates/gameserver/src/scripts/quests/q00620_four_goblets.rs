//! Four Goblets (620) — `quests/Q00620_FourGoblets`. The level-74-80 Imperial
//! Tomb (Tomb of the Ancient Kings) quest: kill the tomb's undead for Ancient
//! Relics, Grave Passes and Sealed Boxes, and the four Guardian bosses for the
//! four Goblets of the four kings. Ghost of Wigoth / the Chamberlain open Sealed
//! Boxes for a random treasure or trade 1,000 Relics for a Sealed-recipe; the
//! four goblets returned to the Nameless Spirit yield the Antique Brooch (free
//! tomb re-entry). Repeatable.
//!
//! F72: Java hands a boss's goblet to `getRandomPartyMember(killer, 3)`, but
//! the quest only has conds 1 and 2, so no goblet ever drops. Here it goes
//! to a cond-1 party member, still within Java's 1000 of the boss.
//! F73: the 1000-relic recipe trade gives `qs.getInt(event)`, a variable
//! never set, so item 0. Here it gives the recipe the button names.
//! F74: the Chamberlain's box opening (`19`) takes a box without checking for
//! one, and in its fourth roll branch a misplaced brace hands out an A/B/S
//! weapon enchant scroll every time, on top of any armor scroll; Wigoth's
//! opening (`11`) never shows its nothing-inside pages (`reward == 0` hangs
//! off the roll chain). Both open a box only if there is one, with
//! Wigoth's table, and show the empty-box pages when nothing came out.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use commons::unsigned::ToUnsigned;
use network::server_packets::quest_sounds;

// NPCs
const NAMELESS_SPIRIT: i32 = 31453;
const GHOST_OF_WIGOTH_1: i32 = 31452;
const GHOST_OF_WIGOTH_2: i32 = 31454;
const CONQ_SM: i32 = 31921;
const EMPER_SM: i32 = 31922;
const SAGES_SM: i32 = 31923;
const JUDGE_SM: i32 = 31924;
const GHOST_CHAMBERLAIN_1: i32 = 31919;
const GHOST_CHAMBERLAIN_2: i32 = 31920;
// Items
const ADENA: i32 = 57;
const ANTIQUE_BROOCH: i32 = 7262;
const ENTRANCE_PASS: i32 = 7075;
const GRAVE_PASS: i32 = 7261;
const RELIC: i32 = 7254;
const SEALED_BOX: i32 = 7255;
const GOBLETS: [i32; 4] = [7256, 7257, 7258, 7259];
// Bosses
const BOSS_1: i32 = 25339;
const BOSS_2: i32 = 25342;
const BOSS_3: i32 = 25346;
const BOSS_4: i32 = 25349;
// Misc
const MIN_LEVEL: i32 = 74;
const MAX_LEVEL: i32 = 80;
/// Tomb undead kill-ids (Java iterates 18120..=18256).
const TOMB_LO: i32 = 18120;
const TOMB_HI: i32 = 18256;

fn count(ctx: &QuestCtx, item: i32) -> i64 {
    ctx.quest_items_count(item)
}

fn goblet_count(ctx: &QuestCtx) -> i64 {
    GOBLETS.iter().map(|&g| count(ctx, g)).sum()
}

fn has_all_goblets(ctx: &QuestCtx) -> bool {
    GOBLETS.iter().all(|&g| count(ctx, g) >= 1)
}

/// One try at the treasure of a Sealed Box: its chance out of 1,000, and its
/// prizes as `(the roll out of 1,000 stays below, item, count)`.
type Try = (i32, &'static [(i32, i32, i64)]);

/// The four treasures of a Sealed Box besides plain adena: each has two tries,
/// the second only when the first fails.
const TREASURES: [[Try; 2]; 4] = [
    [
        (
            848,
            &[
                (43, 1884, 42),
                (66, 1895, 36),
                (184, 1876, 4),
                (250, 1881, 6),
                (287, 5549, 8),
                (484, 1874, 1),
                (681, 1889, 1),
                (799, 1877, 1),
                (902, 1894, 1),
                (1000, 4043, 1),
            ],
        ),
        (
            323,
            &[
                (335, 1888, 1),
                (556, 4040, 1),
                (725, 1890, 1),
                (872, 5550, 1),
                (962, 1893, 1),
                (986, 4046, 1),
                (1000, 4048, 1),
            ],
        ),
    ],
    [
        (
            847,
            &[
                (148, 1878, 8),
                (175, 1882, 24),
                (273, 1879, 4),
                (322, 1880, 6),
                (357, 1885, 6),
                (554, 1875, 1),
                (685, 1883, 1),
                (803, 5220, 1),
                (901, 4039, 1),
                (1000, 4044, 1),
            ],
        ),
        (
            251,
            &[
                (350, 1887, 1),
                (587, 4042, 1),
                (798, 1886, 1),
                (922, 4041, 1),
                (966, 1892, 1),
                (996, 1891, 1),
                (1000, 4047, 1),
            ],
        ),
    ],
    [
        (31, &[(223, 730, 1), (893, 948, 1), (1000, 960, 1)]),
        (50, &[(202, 729, 1), (928, 947, 1), (1000, 959, 1)]),
    ],
    [
        (
            329,
            &[
                (88, 6698, 1),
                (185, 6699, 1),
                (238, 6700, 1),
                (262, 6701, 1),
                (292, 6702, 1),
                (356, 6703, 1),
                (420, 6704, 1),
                (482, 6705, 1),
                (554, 6706, 1),
                (576, 6707, 1),
                (640, 6708, 1),
                (704, 6709, 1),
                (777, 6710, 1),
                (799, 6711, 1),
                (863, 6712, 1),
                (927, 6713, 1),
                (1000, 6714, 1),
            ],
        ),
        (
            54,
            &[
                (100, 6688, 1),
                (198, 6689, 1),
                (298, 6690, 1),
                (398, 6691, 1),
                (499, 7579, 1),
                (601, 6693, 1),
                (703, 6694, 1),
                (801, 6695, 1),
                (902, 6696, 1),
                (1000, 6697, 1),
            ],
        ),
    ],
];

/// Rolls one try, and gives its prize if it succeeds; whether it did.
fn try_treasure(ctx: &mut QuestCtx, (chance, prizes): Try) -> bool {
    if ctx.roll(1000) >= chance {
        return false;
    }
    let roll = ctx.roll(1000);
    if let Some(&(_, item, count)) = prizes.iter().find(|(below, ..)| roll < *below) {
        ctx.give_items(item, count);
    }
    true
}

/// Open a Sealed Box: consume one and roll the treasure table (Java's identical
/// events "11" and "19"). Returns `true` if some reward was granted.
fn open_sealed_box(ctx: &mut QuestCtx) -> bool {
    if !ctx.take_items(SEALED_BOX, 1) {
        return false;
    }
    match ctx.roll(5) {
        0 => {
            ctx.give_items(ADENA, 10000);
            true
        }
        kind => TREASURES[kind.to_usize() - 1]
            .into_iter()
            .any(|treasure| try_treasure(ctx, treasure)),
    }
}

const TALK_NPCS: &[i32] = &[
    NAMELESS_SPIRIT,
    GHOST_OF_WIGOTH_1,
    GHOST_OF_WIGOTH_2,
    CONQ_SM,
    EMPER_SM,
    SAGES_SM,
    JUDGE_SM,
    GHOST_CHAMBERLAIN_1,
    GHOST_CHAMBERLAIN_2,
];

pub struct Q00620FourGoblets;

impl QuestScript for Q00620FourGoblets {
    fn id(&self) -> i32 {
        620
    }
    fn name(&self) -> &'static str {
        "Q00620_FourGoblets"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00620_FourGoblets"
    }
    fn start_npcs(&self) -> &[i32] {
        &[NAMELESS_SPIRIT]
    }
    fn talk_npcs(&self) -> &[i32] {
        TALK_NPCS
    }
    fn kill_npcs(&self) -> &[i32] {
        // The whole tomb-undead range (18120..=18256) plus the four bosses.
        static IDS: std::sync::OnceLock<Vec<i32>> = std::sync::OnceLock::new();
        IDS.get_or_init(|| {
            let mut v: Vec<i32> = (TOMB_LO..=TOMB_HI).collect();
            v.extend([BOSS_1, BOSS_2, BOSS_3, BOSS_4]);
            v
        })
    }
    fn quest_items(&self) -> &[i32] {
        &[
            ANTIQUE_BROOCH,
            SEALED_BOX,
            7256,
            7257,
            7258,
            7259,
            GRAVE_PASS,
            ENTRANCE_PASS,
        ]
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let html = match ctx.npc_id {
            NAMELESS_SPIRIT => nameless_talk(ctx),
            GHOST_OF_WIGOTH_1 => match ctx.cond() {
                1 if goblet_count(ctx) == 1 => "31452-01.html".to_string(),
                1 if goblet_count(ctx) > 1 => "31452-02.html".to_string(),
                2 => "31452-02.html".to_string(),
                _ => ctx.no_quest_html(),
            },
            GHOST_OF_WIGOTH_2 => wigoth2_talk(ctx),
            CONQ_SM => "31921-E.htm".to_string(),
            EMPER_SM => "31922-E.htm".to_string(),
            SAGES_SM => "31923-E.htm".to_string(),
            JUDGE_SM => "31924-E.htm".to_string(),
            GHOST_CHAMBERLAIN_1 => "31919-1.htm".to_string(),
            _ => ctx.no_quest_html(),
        };
        Some(html)
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "accept" => {
                let lvl = ctx.player_level();
                if !ctx.is_created() {
                    None
                } else if (MIN_LEVEL..=MAX_LEVEL).contains(&lvl) {
                    ctx.start_quest();
                    ctx.give_items(ENTRANCE_PASS, 1);
                    Some("31453-13.htm".to_string())
                } else {
                    Some("31453-12.htm".to_string())
                }
            }
            // Open a Sealed Box at Ghost of Wigoth 2 ("11") or Chamberlain ("19").
            "11" | "19" => {
                if count(ctx, SEALED_BOX) < 1 {
                    return None;
                }
                let (ok, none_a, none_b) = if event == "11" {
                    ("31454-13.htm", "31454-14.htm", "31454-15.htm")
                } else {
                    ("31919-3.htm", "31919-4.htm", "31919-5.htm")
                };
                if open_sealed_box(ctx) {
                    Some(ok.to_string())
                } else if ctx.roll(2) == 0 {
                    Some(none_a.to_string())
                } else {
                    Some(none_b.to_string())
                }
            }
            // Turn in all four goblets for the Antique Brooch.
            "12" => {
                if has_all_goblets(ctx) {
                    for g in GOBLETS {
                        ctx.take_items(g, -1);
                    }
                    if count(ctx, ANTIQUE_BROOCH) < 1 {
                        ctx.give_items(ANTIQUE_BROOCH, 1);
                    }
                    ctx.set_cond(2, true);
                    Some("31453-16.htm".to_string())
                } else {
                    Some("31453-14.htm".to_string())
                }
            }
            "13" => {
                ctx.exit_quest(true, true);
                Some("31453-18.htm".to_string())
            }
            "14" => Some(if ctx.cond() == 2 {
                "31453-19.htm".to_string()
            } else {
                "31453-13.htm".to_string()
            }),
            // Chamberlain teleports (free with the brooch, else a Grave Pass).
            "15" => tomb_teleport(ctx, 178_298, -84574, -7216, "31919-0.htm"),
            "16" => tomb_teleport(ctx, 186_942, -75602, -2834, "31920-0.htm"),
            "17" => {
                // Nameless Spirit's teleport out (always allowed).
                if count(ctx, ANTIQUE_BROOCH) >= 1 {
                    ctx.teleport_to(169_590, -90218, -2914);
                    None
                } else {
                    ctx.take_items(GRAVE_PASS, 1);
                    ctx.teleport_to(169_590, -90218, -2914);
                    Some("31452-6.htm".to_string())
                }
            }
            "18" => Some(
                match goblet_count(ctx) {
                    0..=2 => "31452-3.htm",
                    3 => "31452-4.htm",
                    _ => "31452-5.htm",
                }
                .to_string(),
            ),
            // Trade 1,000 Relics for the recipe the button names (F73).
            "6881" | "6883" | "6885" | "6887" | "7580" | "6891" | "6893" | "6895" | "6897"
            | "6899" => {
                if ctx.take_items(RELIC, 1000) {
                    if let Ok(recipe) = event.parse::<i32>() {
                        ctx.give_items(recipe, 1);
                    }
                    Some("31454-17.htm".to_string())
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let npc_id = ctx.npc_id;
        if ctx.has_qs() && ctx.cond() > 0 && (TOMB_LO..=TOMB_HI).contains(&npc_id) {
            if ctx.roll(100) < 15 {
                ctx.give_items(SEALED_BOX, 1);
                ctx.play_sound(quest_sounds::ITEMGET);
            }
            if count(ctx, GRAVE_PASS) < 1 {
                ctx.give_items(GRAVE_PASS, 1);
            }
            if count(ctx, RELIC) < 1000 {
                ctx.give_items(RELIC, 1);
            }
        }
        // A boss yields its king's goblet (once) to a cond-1 party member
        // within 1000 (F72).
        let goblet = match npc_id {
            BOSS_1 => GOBLETS[0],
            BOSS_2 => GOBLETS[1],
            BOSS_3 => GOBLETS[2],
            BOSS_4 => GOBLETS[3],
            _ => return,
        };
        if ctx.retarget_random_party_member_on_cond(1)
            && crate::game_loop::space::distance::within_3d(ctx.world, ctx.npc, ctx.player, 1000.0)
            && count(ctx, goblet) < 1
        {
            ctx.give_items(goblet, 1);
        }
    }
}

/// A Chamberlain teleport into the tomb: free with the Antique Brooch, else it
/// costs a Grave Pass; without either, the refusal html.
fn tomb_teleport(ctx: &mut QuestCtx, x: i32, y: i32, z: i32, refuse: &str) -> Option<String> {
    if count(ctx, ANTIQUE_BROOCH) >= 1 {
        ctx.teleport_to(x, y, z);
        None
    } else if count(ctx, GRAVE_PASS) >= 1 {
        ctx.take_items(GRAVE_PASS, 1);
        ctx.teleport_to(x, y, z);
        None
    } else {
        Some(refuse.to_string())
    }
}

fn nameless_talk(ctx: &QuestCtx) -> String {
    if ctx.is_created() {
        return if (MIN_LEVEL..=MAX_LEVEL).contains(&ctx.player_level()) {
            "31453-1.htm".to_string()
        } else {
            "31453-12.htm".to_string()
        };
    }
    match ctx.cond() {
        1 => {
            if has_all_goblets(ctx) {
                "31453-15.htm".to_string()
            } else {
                "31453-14.htm".to_string()
            }
        }
        2 => "31453-17.htm".to_string(),
        _ => ctx.no_quest_html(),
    }
}

fn wigoth2_talk(ctx: &QuestCtx) -> String {
    let relics = count(ctx, RELIC) >= 1000;
    let boxes = count(ctx, SEALED_BOX) >= 1;
    let all = has_all_goblets(ctx);
    let many = goblet_count(ctx) > 1;
    match (relics, boxes) {
        (true, true) => {
            if all {
                "31454-4.htm"
            } else if many {
                "31454-8.htm"
            } else {
                "31454-12.htm"
            }
        }
        (true, false) => {
            if all {
                "31454-3.htm"
            } else if many {
                "31454-7.htm"
            } else {
                "31454-11.htm"
            }
        }
        (false, true) => {
            if all {
                "31454-2.htm"
            } else if many {
                "31454-6.htm"
            } else {
                "31454-10.htm"
            }
        }
        (false, false) => {
            if all {
                "31454-1.htm"
            } else if many {
                "31454-5.htm"
            } else {
                "31454-9.htm"
            }
        }
    }
    .to_string()
}
