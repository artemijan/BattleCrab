use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

const KLUMP: i32 = 30845;
const RED_GEM: i32 = 8765;
const ZIGGOS_GEMSTONE: i32 = 8868;
const MIN_LEVEL: i32 = 61;
const REQUIRED_CHIP_COUNT: i64 = 50;

/// (`npc_id`, value): the drop needs value < random(1000), so a higher value
/// drops more rarely.
const MONSTERS: [(i32, i32); 31] = [
    (20672, 357),
    (20673, 357),
    (20674, 583),
    (20955, 358),
    (20958, 283),
    (20959, 455),
    (20961, 365),
    (20962, 348),
    (20965, 457),
    (20968, 418),
    (20972, 350),
    (20973, 453),
    (21002, 315),
    (21004, 320),
    (21006, 335),
    (21008, 462),
    (21010, 397),
    (21278, 483),
    (21279, 483),
    (21280, 483),
    (21286, 515),
    (21287, 515),
    (21288, 515),
    (21508, 493),
    (21510, 527),
    (21513, 562),
    (21515, 598),
    (21520, 458),
    (21526, 552),
    (21530, 488),
    (21535, 573),
];

fn strip_suit(mut v: i32) -> i32 {
    if v >= 57 {
        v -= 56;
    } else if v >= 43 {
        v -= 42;
    } else if v >= 29 {
        v -= 28;
    } else if v >= 15 {
        v -= 14;
    }
    v
}

fn card_glyph(v: i32) -> &'static str {
    match v {
        1 => "!",
        2 => "=",
        3 => "T",
        4 => "V",
        5 => "O",
        6 => "P",
        7 => "S",
        8 => "E",
        9 => "H",
        10 => "A",
        11 => "R",
        12 => "D",
        13 => "I",
        14 => "N",
        _ => "ERROR",
    }
}

/// Encodes the matches in two digits: the first group of equal cards counts in
/// tens, the second in ones; a matched card is not compared again.
fn count_matches(hand: [i32; 5]) -> i32 {
    if !hand.iter().all(|card| (1..=14).contains(card)) {
        return 0;
    }
    let mut count = 0;
    let mut cards = hand.map(Some);
    for first in 0..4 {
        let card = cards[first];
        let worth = if count % 100 < 10 {
            10
        } else if count % 10 == 0 {
            1
        } else {
            break;
        };
        if card.is_none() {
            continue;
        }
        for other in cards[first + 1..]
            .iter_mut()
            .filter(|other| **other == card)
        {
            count += worth;
            *other = None;
        }
    }
    count
}

pub struct Q00662AGameOfCards;

impl Q00662AGameOfCards {
    fn chips(ctx: &QuestCtx) -> i64 {
        ctx.quest_items_count(RED_GEM)
    }

    /// Returns (card 1, card 2, card 3, card 4, card 5, face-up bit mask).
    fn hand(ctx: &QuestCtx) -> (i32, i32, i32, i32, i32, i32) {
        let v1 = ctx.get_int("v1");
        let ex = ctx.get_int("ExMemoState");
        let i5 = ex % 100;
        let i9 = ex / 100;
        let i1 = v1 % 100;
        let i2 = (v1 % 10000) / 100;
        let i3 = (v1 % 1_000_000) / 10000;
        let i4 = (v1 % 100_000_000) / 1_000_000;
        (i1, i2, i3, i4, i5, i9)
    }

    /// Bit n-1 of i9 marks card n as face-up.
    fn render_cards(base: String, cards: [i32; 5], i9: i32) -> String {
        let mut html = base;
        for (idx, &card) in cards.iter().enumerate() {
            let n = idx + 1;
            let face_up = (i9 % (1 << n)) >= (1 << idx);
            let (color, cell) = (format!("FontColor{n}"), format!("Cell{n}"));
            if face_up {
                html = html
                    .replace(&color, "FF6F6F")
                    .replace(&cell, card_glyph(card));
            } else {
                html = html.replace(&color, "FFFF00").replace(&cell, "?");
            }
        }
        html
    }

    fn deal(ctx: &mut QuestCtx) {
        let (mut r1, mut r2, mut r3, mut r4, mut r5) = (0, 0, 0, 0, 0);
        // The five raw values must differ; the folded values may collide, which
        // is how pairs form.
        while r1 == r2
            || r1 == r3
            || r1 == r4
            || r1 == r5
            || r2 == r3
            || r2 == r4
            || r2 == r5
            || r3 == r4
            || r3 == r5
            || r4 == r5
        {
            r1 = ctx.roll(70) + 1;
            r2 = ctx.roll(70) + 1;
            r3 = ctx.roll(70) + 1;
            r4 = ctx.roll(70) + 1;
            r5 = ctx.roll(70) + 1;
        }
        let (i1, i2, i3, i4, i5) = (
            strip_suit(r1),
            strip_suit(r2),
            strip_suit(r3),
            strip_suit(r4),
            strip_suit(r5),
        );
        ctx.set_var(
            "v1",
            (i4 * 1_000_000 + i3 * 10000 + i2 * 100 + i1).to_string(),
        );
        ctx.set_var("ExMemoState", i5.to_string());
        ctx.take_items(RED_GEM, REQUIRED_CHIP_COUNT);
    }

    /// The hand code is two digits, the sizes of the two largest match groups:
    /// 40 four of a kind, 30 three, 21 or 12 two pairs, 10 one pair, 0 none.
    /// Returns the result page.
    fn score(ctx: &mut QuestCtx, hand: [i32; 5]) -> &'static str {
        let i6 = count_matches(hand);
        ctx.set_var("ExMemoState", "0");
        ctx.set_var("v1", "0");
        match i6 {
            40 => {
                ctx.give_items(ZIGGOS_GEMSTONE, 43);
                ctx.give_items(959, 3);
                ctx.give_items(729, 1);
                "30845-13.html"
            }
            30 => {
                ctx.give_items(959, 2);
                ctx.give_items(951, 2);
                "30845-14.html"
            }
            21 | 12 => {
                ctx.give_items(729, 1);
                ctx.give_items(947, 2);
                ctx.give_items(955, 1);
                "30845-15.html"
            }
            20 => {
                ctx.give_items(951, 2);
                "30845-16.html"
            }
            11 => {
                ctx.give_items(951, 1);
                "30845-17.html"
            }
            10 => {
                ctx.give_items(956, 2);
                "30845-18.html"
            }
            _ => "30845-19.html",
        }
    }
}

impl QuestScript for Q00662AGameOfCards {
    fn id(&self) -> i32 {
        662
    }
    fn name(&self) -> &'static str {
        "Q00662_AGameOfCards"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00662_AGameOfCards"
    }
    fn start_npcs(&self) -> &[i32] {
        &[KLUMP]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[KLUMP]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MOB_IDS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_created() {
            return Some(
                if ctx.player_level() < MIN_LEVEL {
                    "30845-02.html"
                } else {
                    "30845-01.htm"
                }
                .to_string(),
            );
        }
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        if ctx.get_int("ExMemoState") != 0 {
            let (i1, i2, i3, i4, i5, i9) = Self::hand(ctx);
            let html = ctx.get_htm("30845-11a.html");
            return Some(Self::render_cards(html, [i1, i2, i3, i4, i5], i9));
        }
        Some(
            if Self::chips(ctx) < REQUIRED_CHIP_COUNT {
                "30845-04.html"
            } else {
                "30845-05.html"
            }
            .to_string(),
        )
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30845-03.htm" => {
                if ctx.player_level() >= MIN_LEVEL {
                    if ctx.is_created() {
                        ctx.start_quest();
                    }
                    return Some(event.to_string());
                }
                None
            }
            "30845-06.html" | "30845-08.html" | "30845-09.html" | "30845-09a.html"
            | "30845-09b.html" | "30845-10.html" => Some(event.to_string()),
            "30845-07.html" => {
                ctx.exit_quest(true, true);
                Some(event.to_string())
            }
            "return" => Some(
                if Self::chips(ctx) < REQUIRED_CHIP_COUNT {
                    "30845-04.html"
                } else {
                    "30845-05.html"
                }
                .to_string(),
            ),
            "30845-11.html" => {
                if Self::chips(ctx) >= REQUIRED_CHIP_COUNT {
                    Self::deal(ctx);
                    return Some(event.to_string());
                }
                None
            }
            "turncard1" | "turncard2" | "turncard3" | "turncard4" | "turncard5" => {
                let (i1, i2, i3, i4, i5, mut i9) = Self::hand(ctx);
                let n: i32 = event["turncard".len()..].parse().unwrap_or(1);
                let bit = 1 << (n - 1);
                if (i9 % (bit * 2)) < bit {
                    i9 += bit;
                }
                if (i9 % 32) < 31 {
                    ctx.set_var("ExMemoState", (i9 * 100 + i5).to_string());
                }
                let result = if (i9 % 32) < 31 {
                    Some(ctx.get_htm("30845-12.html"))
                } else {
                    let file = Self::score(ctx, [i1, i2, i3, i4, i5]);
                    Some(ctx.get_htm(file))
                };
                result.map(|html| Self::render_cards(html, [i1, i2, i3, i4, i5], i9))
            }
            "playagain" => Some(
                if Self::chips(ctx) < REQUIRED_CHIP_COUNT {
                    "30845-21.html"
                } else {
                    "30845-20.html"
                }
                .to_string(),
            ),
            _ => None,
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let Some(&(_, value)) = MONSTERS.iter().find(|(id, _)| *id == ctx.npc_id) else {
            return;
        };
        // The killer is in the draw twice on purpose, and again among the party
        // members.
        let killer = ctx.player;
        let mut candidates = vec![killer, killer];
        candidates.extend(ctx.party_members().into_iter().filter(|&m| {
            ctx.world
                .objects
                .get_component::<data::model::components::social::Quests>(&m)
                .is_some_and(|q| q.0.contains_key(self.name()))
        }));
        let pick = *ctx.pick(&candidates);
        let range = f64::from(ctx.world.cfg.character.alt_party_range);
        if !crate::game_loop::space::distance::within_2d(ctx.world, ctx.npc, pick, range)
            || value >= ctx.roll(1000)
        {
            return;
        }
        ctx.retarget(pick);
        if ctx.has_qs() {
            ctx.give_items(RED_GEM, 1);
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }
}

static MOB_IDS: [i32; 31] = [
    20672, 20673, 20674, 20955, 20958, 20959, 20961, 20962, 20965, 20968, 20972, 20973, 21002,
    21004, 21006, 21008, 21010, 21278, 21279, 21280, 21286, 21287, 21288, 21508, 21510, 21513,
    21515, 21520, 21526, 21530, 21535,
];
