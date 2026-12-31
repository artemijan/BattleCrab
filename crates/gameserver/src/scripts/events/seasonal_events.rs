//! The scripts of `events/` that answer while a `LongTimeEvent` runs
//! (`game_loop::events::long_time_event` keeps its dates, NPCs and drops), the
//! town shrines, and Alegria, who comes on a birthday all year round.
//!
//! F262, what Java had wrong here:
//! - Heavy Medal threw an exception for who held the last badge.
//! - Hunt for Santa paid its marks for the three blessings it had refused, and
//!   of a party it blessed only the leader got them.
//! - Lovers' Jubilee answered poverty with a page that does not exist, and a
//!   hand-made bypass took either necklace without end.
//! - Freya wanted two Adena for one, and Master Yogi one more than his prices.
//!   Under a minute before his scrolls were due again he sold them.
//! - Rudolph's reward answered with the word `reward`.
//! - Jack Sage's Memories broke off at the first one still being cast.
//! - Alegria was counted out twice: by the hat and by her timer.

use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{send_sm_to_player, send_to_player};
use crate::game_loop::quests::{QuestCtx, QuestScript, timers};
use crate::game_loop::servitor::servitors_of;
use crate::game_loop::upkeep::daily_tasks::GIVE_DANDI_SCROLL;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::skills::Buffs;
use network::server_packets::{self, SmParam, sm_ids};

pub(in crate::scripts) const ADENA: i32 = 57;
const HOUR_MS: i64 = 3_600_000;

/// The events whose NPCs have a first page, some pages that open from it and
/// buttons, and nothing more.
pub struct TownEvent {
    name: &'static str,
    html_dir: &'static str,
    npcs: &'static [i32],
    first_page: fn(npc_id: i32) -> String,
    /// The pages a button may name: Java's `case "….htm": htmltext = event`
    /// list. `None`: the script answers with whatever page it is asked for
    /// (`String htmltext = event`).
    pages: Option<&'static [&'static str]>,
    press: fn(&mut QuestCtx, event: &str) -> Option<String>,
}

impl QuestScript for TownEvent {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        self.name
    }
    fn html_dir(&self) -> &'static str {
        self.html_dir
    }
    fn start_npcs(&self) -> &[i32] {
        self.npcs
    }
    fn talk_npcs(&self) -> &[i32] {
        self.npcs
    }
    fn first_talk_npcs(&self) -> &[i32] {
        self.npcs
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some((self.first_page)(ctx.npc_id))
    }
    #[expect(
        clippy::case_sensitive_file_extension_comparisons,
        reason = "our own page names are lower case"
    )]
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event.ends_with(".htm") {
            // Round 20: a page off the script's own list answers nothing.
            let listed = self.pages.is_none_or(|pages| pages.contains(&event));
            return listed.then(|| event.to_string());
        }
        (self.press)(ctx, event)
    }
}

pub const TOWN_EVENTS: [TownEvent; 11] = [
    TownEvent {
        name: "BirthOfDraco",
        html_dir: "events/BirthOfDraco",
        npcs: &[33687],
        first_page: |_| "33687-01.htm".to_string(),
        pages: Some(&[
            "33687-01.htm",
            "33687-04.htm",
            "33687-07.htm",
            "33687-08.htm",
            "33687-09.htm",
            "howtohatch.htm",
            "lyndraco.htm",
            "rewards.htm",
        ]),
        press: birth_of_draco,
    },
    TownEvent {
        name: "EveTheFortuneTeller",
        html_dir: "events/EveTheFortuneTeller",
        npcs: &[8542],
        first_page: |_| "8542.htm".to_string(),
        pages: Some(&["8542.htm", "8542-1.htm"]),
        // Both of her games are the Lucky Game, which the config keeps shut.
        press: |_, _| None,
    },
    TownEvent {
        name: "GiftOfVitality",
        html_dir: "events/GiftOfVitality",
        npcs: &[4306],
        first_page: |_| "4306.htm".to_string(),
        pages: None,
        press: gift_of_vitality,
    },
    TownEvent {
        name: "Halloween",
        html_dir: "events/Halloween",
        npcs: &[13135],
        first_page: |_| "13135-01.htm".to_string(),
        pages: Some(&[]),
        press: |_, _| None,
    },
    TownEvent {
        name: "HeavyMedal",
        html_dir: "events/HeavyMedal",
        npcs: &[31228, 31229],
        first_page: |npc| format!("{npc}.htm"),
        pages: None,
        press: heavy_medal,
    },
    TownEvent {
        name: "HungryHorse",
        html_dir: "events/HungryHorse",
        npcs: &[34010],
        first_page: |_| "34010-01.htm".to_string(),
        pages: Some(&["34010-01.htm", "34010-02.htm"]),
        press: hungry_horse,
    },
    TownEvent {
        name: "LetterCollector",
        html_dir: "events/LetterCollector",
        npcs: &[33873],
        first_page: |_| "33873-1.htm".to_string(),
        pages: Some(&["33873-1.htm", "33873-2.htm"]),
        press: letter_collector,
    },
    TownEvent {
        name: "LoveYourGatekeeper",
        html_dir: "events/LoveYourGatekeeper",
        npcs: &[32477],
        first_page: |_| "32477.htm".to_string(),
        pages: None,
        press: love_your_gatekeeper,
    },
    TownEvent {
        name: "MasterOfEnchanting",
        html_dir: "events/MasterOfEnchanting",
        npcs: &[32599],
        first_page: |_| "32599.htm".to_string(),
        pages: None,
        press: master_of_enchanting,
    },
    TownEvent {
        name: "RedLibra",
        html_dir: "events/RedLibra",
        npcs: &[34210, 34211, 34212, 34213, 34214],
        first_page: |npc| format!("{npc}-1.htm"),
        pages: Some(&[
            "34210-1.htm",
            "34211-1.htm",
            "34211-2.htm",
            "34212-1.htm",
            "34212-2.htm",
            "34212-3.htm",
            "34213-1.htm",
            "34213-2.htm",
            "34213-3.htm",
            "34214-1.htm",
        ]),
        press: |_, _| None,
    },
    TownEvent {
        name: "ThePowerOfLove",
        html_dir: "events/ThePowerOfLove",
        npcs: &[33893],
        first_page: |_| "33893-1.htm".to_string(),
        pages: Some(&["33893-1.htm", "33893-2.htm", "33893-3.htm"]),
        press: the_power_of_love,
    },
];

/// Takes `price` Adena, if it is there.
pub(in crate::scripts) fn pay(ctx: &mut QuestCtx, price: i64) -> bool {
    ctx.quest_items_count(ADENA) >= price && ctx.take_items(ADENA, price)
}

/// Says how long until `what` is to be had again, and whether that is so.
/// The variable holds the time.
fn still_waiting(ctx: &QuestCtx, variable: &str, what: SmParam) -> bool {
    let until: i64 = ctx
        .player_var(variable)
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let left = (until - ctx.world.now_millis()) / 1000;
    if left <= 0 {
        return false;
    }
    send_sm_to_player(
        ctx.world,
        ctx.player,
        sm_ids::S1_WILL_BE_AVAILABLE_FOR_RE_USE_AFTER_S2_HR_S3_MIN,
        &[
            what,
            SmParam::Int((left / 3600).to_i32()),
            SmParam::Int((left % 3600 / 60).to_i32()),
        ],
    );
    true
}

fn wait_hours(ctx: &mut QuestCtx, variable: &str, hours: i64) {
    let until = ctx.world.now_millis() + hours * HOUR_MS;
    ctx.set_player_var(variable, &until.to_string());
}

fn cast_on_self(ctx: &mut QuestCtx, (id, level): (i32, i32)) {
    if let Some(skill) = crate::game_loop::skills::skill_by_id(ctx.world, id, level) {
        crate::game_loop::skills::cast::trigger_cast(ctx.world, ctx.player, ctx.player, skill);
    }
}

// Birth of Draco

fn birth_of_draco(ctx: &mut QuestCtx, event: &str) -> Option<String> {
    const LYN_DRACO: i32 = 33828;
    const SMALL_EGG: i32 = 34864;
    const LARGE_EGG: i32 = 34865;
    const SHATTERED_EGG: i32 = 34866;
    const SHINY_GIFT: i32 = 34868;
    match event {
        "giveFiftySmallEggs" => {
            if ctx.quest_items_count(SMALL_EGG) < 50 {
                return Some("33687-11.htm".to_string());
            }
            ctx.take_items(SMALL_EGG, 50);
            let (x, y, z, heading) = ctx.npc_location(ctx.player)?;
            ctx.add_spawn(LYN_DRACO, (x, y, z, heading + 32_500), true, 180_000, 0);
            None
        }
        "getRandomReward" => {
            if ctx.quest_items_count(SHATTERED_EGG) < 50 {
                return Some("33687-06.htm".to_string());
            }
            ctx.take_items(SHATTERED_EGG, 50);
            for prize in [SHINY_GIFT, LARGE_EGG, SMALL_EGG] {
                if ctx.roll(100) < 30 {
                    ctx.give_items(prize, 1);
                    return None;
                }
            }
            Some("33687-05.htm".to_string())
        }
        _ => None,
    }
}

// Gift of Vitality

fn gift_of_vitality(ctx: &mut QuestCtx, event: &str) -> Option<String> {
    const GIFT_OF_VITALITY: (i32, i32) = (23179, 1);
    const JOY_OF_VITALITY: (i32, i32) = (23180, 1);
    const FIGHTER: [i32; 7] = [5627, 5628, 5637, 5629, 5630, 5631, 5632];
    const MAGE: [i32; 7] = [5627, 5628, 5637, 5633, 5634, 5635, 5636];
    const SERVITOR: [i32; 11] = [
        5627, 5628, 5637, 5629, 5633, 5630, 5634, 5631, 5635, 5632, 5636,
    ];
    const REUSE: &str = "GiftOfVitality_reuse";
    /// "Only characters level 76 or more can receive the Memories".
    const MIN_LEVEL: i32 = 76;
    let page = match event {
        "vitality" => {
            if still_waiting(
                ctx,
                REUSE,
                SmParam::SkillName {
                    id: GIFT_OF_VITALITY.0,
                    level: 1,
                    sub_level: 0,
                },
            ) {
                "4306-notime.htm"
            } else {
                cast_on_self(ctx, GIFT_OF_VITALITY);
                cast_on_self(ctx, JOY_OF_VITALITY);
                wait_hours(ctx, REUSE, 5);
                "4306-okvitality.htm"
            }
        }
        "memories_player" | "memories_summon" if ctx.player_level() < MIN_LEVEL => {
            "4306-nolevel.htm"
        }
        "memories_player" => {
            for skill in if ctx.is_mage_class() { MAGE } else { FIGHTER } {
                ctx.npc_trigger_cast_on_player(skill, 1);
            }
            "4306-okbuff.htm"
        }
        "memories_summon" => {
            let servitors = servitors_of(ctx.world, ctx.player);
            if servitors.is_empty() {
                "4306-nosummon.htm"
            } else {
                for servitor in servitors {
                    for skill in SERVITOR {
                        ctx.npc_trigger_cast(servitor, skill, 1);
                    }
                }
                "4306-okbuff.htm"
            }
        }
        _ => return None,
    };
    Some(page.to_string())
}

// Heavy Medal

fn heavy_medal(ctx: &mut QuestCtx, event: &str) -> Option<String> {
    const GLITTERING_MEDAL: i32 = 6393;
    const STAKES: [i64; 4] = [5, 10, 20, 40];
    const BADGES: [i32; 4] = [6399, 6400, 6401, 6402];
    let level = BADGES
        .iter()
        .rposition(|&badge| ctx.quest_items_count(badge) > 0)
        .map_or(0, |i| i + 1);
    let stake = STAKES.get(level).copied();
    let held = ctx.quest_items_count(GLITTERING_MEDAL);
    match (event, stake) {
        ("talk", _) => Some(format!("{}-lvl-{level}.htm", ctx.npc_id)),
        ("game" | "heads" | "tails", None) => Some(format!("31229-lvl-{level}.htm")),
        ("game", Some(stake)) if held < stake => Some("31229-no.htm".to_string()),
        ("game", _) => Some("31229-game.htm".to_string()),
        ("heads" | "tails", Some(stake)) if held < stake => Some(format!("31229-{event}-10.htm")),
        ("heads" | "tails", Some(stake)) => {
            ctx.take_items(GLITTERING_MEDAL, stake);
            let mut reached = 0;
            // `getRandom(100) > WIN_CHANCE` loses: a roll of 50 still wins,
            // 51 in 100 (round 20).
            if ctx.roll(100) <= 50 {
                if level > 0 {
                    ctx.take_items(BADGES[level - 1], -1);
                }
                ctx.give_items(BADGES[level], 1);
                ctx.play_sound("ItemSound.quest_itemget");
                reached = level + 1;
            }
            Some(format!("31229-{event}-{reached}.htm"))
        }
        _ => None,
    }
}

// Hungry Horse

fn hungry_horse(ctx: &mut QuestCtx, event: &str) -> Option<String> {
    const CARROT: i32 = 40363;
    const POUCH: i32 = 40365;
    const MELODIES: [i32; 7] = [15642, 15643, 15644, 15645, 15651, 15652, 15653];
    const BLESSING_OF_LIGHT: i32 = 19036;
    let (carrots, harmony, pouches) = match event {
        "knight" => (7, 15648, 0),
        "warrior" => (7, 15649, 0),
        "wizard" => (7, 15650, 0),
        "giveCarrots40" => (40, 0, 1),
        "giveCarrots4000" => (4000, 0, 100),
        "giveCarrots40000" => (40_000, 0, 1000),
        _ => return None,
    };
    if ctx.quest_items_count(CARROT) < carrots {
        return Some("34010-03.htm".to_string());
    }
    ctx.take_items(CARROT, carrots);
    if pouches > 0 {
        ctx.give_items(POUCH, pouches);
        return Some("34010-04.htm".to_string());
    }
    for skill in MELODIES.into_iter().chain([harmony, BLESSING_OF_LIGHT]) {
        ctx.npc_trigger_cast_on_player(skill, 1);
    }
    None
}

// Letter Collector

fn letter_collector(ctx: &mut QuestCtx, event: &str) -> Option<String> {
    const A: i32 = 3875;
    const C: i32 = 3876;
    const E: i32 = 3877;
    const F: i32 = 3878;
    const G: i32 = 3879;
    const H: i32 = 3880;
    const I: i32 = 3881;
    const L: i32 = 3882;
    const N: i32 = 3883;
    const O: i32 = 3884;
    const R: i32 = 3885;
    const S: i32 = 3886;
    const T: i32 = 3887;
    const II: i32 = 3888;
    /// Tauti's axes.
    const TAUTI: [i32; 2] = [34998, 35001];
    /// Blessed Specter weapons and Blessed Seraph armor.
    const SPECTER: std::ops::Range<i32> = 18035..18049;
    const SERAPH: std::ops::Range<i32> = 18049..18066;
    const OTHER: [(i32, i64); 23] = [
        (17371, 20),
        (17754, 2000),
        (19440, 1),
        (19442, 500),
        (34945, 1),
        (34946, 1),
        (34947, 1),
        (34950, 1),
        (34951, 1),
        (34952, 1),
        (34953, 1),
        (34954, 1),
        (34955, 1),
        (35567, 1),
        (37009, 3),
        (37802, 1),
        (38101, 1),
        (38102, 1),
        (38103, 1),
        (39560, 1),
        (39561, 1),
        (39562, 1),
        (39633, 1),
    ];
    let word: &[(i32, i64)] = match event {
        "lineage" => &[(L, 1), (I, 1), (N, 1), (E, 2), (A, 1), (G, 1), (II, 1)],
        "together" => &[(T, 2), (O, 1), (G, 1), (E, 2), (H, 1), (R, 1)],
        "ncsoft" => &[(N, 1), (C, 1), (S, 1), (O, 1), (F, 1), (T, 1)],
        _ => return None,
    };
    if word.iter().any(|&(id, n)| ctx.quest_items_count(id) < n) {
        return Some("noItem.htm".to_string());
    }
    for &(id, n) in word {
        ctx.take_items(id, n);
    }
    #[expect(
        clippy::same_functions_in_if_condition,
        reason = "each test is a new roll"
    )]
    let (item, count) = if ctx.roll(100) < 1 {
        (*ctx.pick(&TAUTI), 1)
    } else if ctx.roll(100) < 3 {
        (SPECTER.start + ctx.roll(SPECTER.len().to_i32()), 1)
    } else if ctx.roll(100) < 3 {
        (SERAPH.start + ctx.roll(SERAPH.len().to_i32()), 1)
    } else {
        *ctx.pick(&OTHER)
    };
    ctx.give_items(item, count);
    Some("33873-1.htm".to_string())
}

// Love Your Gatekeeper

fn love_your_gatekeeper(ctx: &mut QuestCtx, event: &str) -> Option<String> {
    const TRANSFORMATION_STICK: i32 = 12814;
    const TRANSFORM_GATEKEEPER: (i32, i32) = (5655, 1);
    const PRICE: i64 = 10_000;
    const REUSE: &str = "LoveYourGatekeeper_reuse";
    match event {
        "transform_stick" if ctx.quest_items_count(ADENA) < PRICE => {
            return Some("32477-3.htm".to_string());
        }
        "transform_stick"
            if !still_waiting(ctx, REUSE, SmParam::ItemName(TRANSFORMATION_STICK)) =>
        {
            pay(ctx, PRICE);
            ctx.give_items(TRANSFORMATION_STICK, 1);
            wait_hours(ctx, REUSE, 24);
        }
        "transform" if !ctx.is_transformed() => {
            let (id, level) = TRANSFORM_GATEKEEPER;
            ctx.npc_cast(ctx.player, ctx.player, id, level);
        }
        _ => {}
    }
    None
}

// Master of Enchanting

const YOGI_STAFF: i32 = 13539;
const YOGI_SCROLL: i32 = 13540;

fn master_of_enchanting(ctx: &mut QuestCtx, event: &str) -> Option<String> {
    let page = match event {
        "buy_staff" => {
            if ctx.quest_items_count(YOGI_STAFF) == 0 && pay(ctx, 1_000_000) {
                ctx.give_items(YOGI_STAFF, 1);
                "32599-staffbuyed.htm"
            } else {
                "32599-staffcant.htm"
            }
        }
        "buy_scroll_24" => twenty_four_scrolls(ctx),
        "buy_scroll_1" if pay(ctx, 500_000) => {
            ctx.give_items(YOGI_SCROLL, 1);
            "32599-scroll-ok.htm"
        }
        "buy_scroll_1" => "32599-s1-no.htm",
        "buy_scroll_10" if pay(ctx, 5_000_000) => {
            ctx.give_items(YOGI_SCROLL, 10);
            "32599-scroll-ok.htm"
        }
        "buy_scroll_10" => "32599-s10-no.htm",
        "receive_reward" => {
            let enchant = ctx.item_enchant_level(YOGI_STAFF).unwrap_or(0);
            if ctx.equipped_weapon_id() == YOGI_STAFF && enchant > 3 {
                for (item, count) in yogi_rewards(ctx, enchant) {
                    ctx.give_items(item, count);
                }
                ctx.take_items(YOGI_STAFF, 1);
                "32599-rewardok.htm"
            } else {
                "32599-rewardnostaff.htm"
            }
        }
        _ => return None,
    };
    Some(page.to_string())
}

/// Every six hours, and not to who was born during the event.
fn twenty_four_scrolls(ctx: &mut QuestCtx) -> &'static str {
    const REUSE: &str = "MasterOfEnchanting";
    let begun = ctx
        .world
        .long_time_events
        .get("MasterOfEnchanting")
        .and_then(|e| e.start)
        .map(commons::util::civil_from_millis)
        .map(|d| format!("{:04}-{:02}-{:02}", d.0, d.1, d.2));
    let born = crate::game_loop::helpers::player(ctx.world, ctx.player)
        .map(|p| p.create_date.chars().take(10).collect::<String>());
    if born.zip(begun).is_some_and(|(born, begun)| born > begun) {
        return "32599-birth.htm";
    }
    let until: i64 = ctx
        .player_var(REUSE)
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let left = (until - ctx.world.now_millis()) / 1000;
    if left > 0 {
        let (hours, minutes) = ((left / 3600).to_i32(), (left % 3600 / 60).to_i32());
        let (message, params) = if hours > 0 {
            (
                sm_ids::THERE_ARE_S1_HR_AND_S2_MIN_REMAINING_UNTIL_THE_ITEM_CAN_BE_OBTAINED_AGAIN,
                vec![SmParam::Int(hours), SmParam::Int(minutes)],
            )
        } else {
            (
                sm_ids::THERE_ARE_S1_MIN_REMAINING_UNTIL_THE_ITEM_CAN_BE_OBTAINED_AGAIN,
                vec![SmParam::Int(minutes.max(1))],
            )
        };
        send_sm_to_player(ctx.world, ctx.player, message, &params);
        return "32599-scroll24.htm";
    }
    if !pay(ctx, 5_000_000) {
        return "32599-s24-no.htm";
    }
    ctx.give_items(YOGI_SCROLL, 24);
    wait_hours(ctx, REUSE, 6);
    "32599-scroll24.htm"
}

fn yogi_rewards(ctx: &QuestCtx, enchant: i32) -> Vec<(i32, i64)> {
    const FIREWORK: i32 = 6406;
    const LARGE_FIREWORK: i32 = 6407;
    const SHADOW_HATS: [i32; 3] = [13074, 13075, 13076];
    const EVENT_HATS: [i32; 3] = [13518, 13519, 13522];
    /// The soul crystals of stage 14.
    const CRYSTALS: [i32; 3] = [9570, 9571, 9572];
    const TOP_LIFE_STONE: i32 = 8762;
    let any = |of: [i32; 3]| (*ctx.pick(&of), 1);
    match enchant {
        4 => vec![(FIREWORK, 1)],
        5 => vec![(FIREWORK, 2), (LARGE_FIREWORK, 1)],
        6 => vec![(FIREWORK, 3), (LARGE_FIREWORK, 2)],
        7 => vec![any(SHADOW_HATS)],
        // Enchant scrolls, weapon and armor: D, C, B and A.
        8 => vec![(955, 1)],
        9 => vec![(955, 1), (956, 1)],
        10 => vec![(951, 1)],
        11 => vec![(951, 1), (952, 1)],
        12 => vec![(948, 1)],
        13 => vec![(729, 1)],
        14 => vec![any(EVENT_HATS)],
        // The S-grade accessory, armor and weapon chests.
        15 => vec![(13992, 1)],
        16 => vec![(TOP_LIFE_STONE, 1)],
        17 => vec![(959, 1)],
        18 => vec![(13991, 1)],
        19 => vec![(13990, 1)],
        20 => vec![any(CRYSTALS)],
        21 => vec![(TOP_LIFE_STONE, 1), (8752, 1), any(CRYSTALS)],
        // S80.
        22 => vec![(13989, 1)],
        _ => vec![(13988, 1)],
    }
}

// The Power of Love

fn the_power_of_love(ctx: &mut QuestCtx, event: &str) -> Option<String> {
    /// Each with its transformation and its summon.
    const GIFTS: [(&str, [i32; 3], &str); 3] = [
        ("ct", [37705, 37708, 37711], "33893-5.htm"),
        ("ch", [37706, 37709, 37712], "33893-6.htm"),
        ("cc", [37707, 37710, 37713], "33893-7.htm"),
    ];
    const COCOS_MAGIC: (i32, i32) = (17155, 1);
    if event == "coco_buff" {
        ctx.npc_do_cast(ctx.npc, ctx.player, COCOS_MAGIC);
        return Some("33893-4.htm".to_string());
    }
    let (_, gift, page) = GIFTS.iter().find(|(name, ..)| *name == event)?;
    if ctx.owns_at_least_one_item(&GIFTS.map(|(_, gift, _)| gift[0])) {
        return Some("33893-9.htm".to_string());
    }
    for &item in gift {
        ctx.give_items(item, 1);
    }
    Some(page.to_string())
}

/// Dandy's Dragon Weapons. His 120 PC Café points nobody has.
pub struct DandysDragonWeapons;

impl QuestScript for DandysDragonWeapons {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "DandysDragonWeapons"
    }
    fn html_dir(&self) -> &'static str {
        "events/DandysDragonWeapons"
    }
    fn start_npcs(&self) -> &[i32] {
        &[33930]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[33930]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[33930]
    }
    fn menu_select_npcs(&self) -> &[i32] {
        &[33930]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("ev_10th_dandi001.htm".to_string())
    }
    #[expect(
        clippy::case_sensitive_file_extension_comparisons,
        reason = "our own page names are lower case"
    )]
    fn on_event(&self, _ctx: &mut QuestCtx, event: &str) -> Option<String> {
        event.ends_with(".htm").then(|| event.to_string())
    }
    fn on_menu_select(&self, ctx: &mut QuestCtx, ask: i32, reply: i32) {
        const SCROLL_RELEASE_SEAL: i32 = 38847;
        const SCROLL_BOOST_WEAPON: i32 = 38848;
        match (ask, reply) {
            (-10_001_000, 1) => ctx.show_multisell(2500),
            (-10_001_000, 2) => ctx.show_multisell(3_393_001),
            (-10_001_001, 1) => {
                if ctx.player_var(GIVE_DANDI_SCROLL).is_some() {
                    ctx.show_html_file("ev_10th_dandi006.htm");
                    return;
                }
                let (scroll, page) = if ctx.roll(10) < 9 {
                    (SCROLL_RELEASE_SEAL, "ev_10th_dandi004.htm")
                } else {
                    (SCROLL_BOOST_WEAPON, "ev_10th_dandi005.htm")
                };
                ctx.give_items(scroll, 1);
                ctx.show_html_file(page);
                ctx.set_player_var(GIVE_DANDI_SCROLL, "true");
            }
            (-10_001_001, 2) => ctx.show_html_file("ev_10th_dandi009.htm"),
            _ => {}
        }
    }
}

/// Eve's pupil, who calls out beside her.
pub struct Jayce;

impl QuestScript for Jayce {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Jayce"
    }
    fn html_dir(&self) -> &'static str {
        "events/EveTheFortuneTeller"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[8540]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.add_repeating_timer("JAYCE_SHOUT", 45_000, ctx.npc, 0);
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, _event: &str) {
        /// `I_LOOK_WEST` and the two after it.
        const LINES: [i32; 3] = [2_000_155, 2_000_156, 2_000_157];
        let line = *ctx.pick(&LINES);
        // `Broadcast.toKnownPlayersInRadius(npc, …, 1000)` (round 20: was the
        // 1250 of `broadcastSay`).
        crate::game_loop::npc::say::npc_say_within(ctx.world, ctx.npc, line, 1000.0);
    }
}

/// Freya Celebration.
pub struct FreyaCelebration;

impl QuestScript for FreyaCelebration {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "FreyaCelebration"
    }
    fn html_dir(&self) -> &'static str {
        "events/FreyaCelebration"
    }
    fn start_npcs(&self) -> &[i32] {
        &[13296]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[13296]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[13296]
    }
    fn skill_see_npcs(&self) -> &[i32] {
        &[13296]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("13296.htm".to_string())
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        const FREYA_POTION: i32 = 15440;
        const REUSE: &str = "FreyaCelebration";
        if event != "give_potion" {
            return None;
        }
        if ctx.quest_items_count(ADENA) < 1 {
            let params = [SmParam::ItemName(ADENA), SmParam::Int(1)];
            send_sm_to_player(ctx.world, ctx.player, sm_ids::YOU_NEED_S2_S1_S, &params);
        } else if !still_waiting(ctx, REUSE, SmParam::ItemName(FREYA_POTION)) {
            pay(ctx, 1);
            ctx.give_items(FREYA_POTION, 1);
            wait_hours(ctx, REUSE, 20);
        }
        None
    }
    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, _level: i32, targets: &[i32]) {
        const FREYA_GIFT: i32 = 17138;
        const DEAR_S1_THINK_OF_THIS_AS_MY_APPRECIATION: i32 = 1_801_195;
        /// What she says of the bouquets that earn nothing.
        const LINES: std::ops::Range<i32> = 1_801_190..1_801_195;
        if !(9150..=9156).contains(&skill_id) || !targets.contains(&ctx.npc) {
            return;
        }
        if ctx.roll(100) < 5 {
            let name = ctx.player_name();
            // Both lines are `npc.broadcastPacket(new CreatureSay(npc,
            // NPC_GENERAL, …))`.
            ctx.npc_creature_say(DEAR_S1_THINK_OF_THIS_AS_MY_APPRECIATION, &[&name]);
            ctx.give_items(FREYA_GIFT, 1);
        } else if ctx.roll(10) < 2 {
            let line = LINES.start + ctx.roll(LINES.len().to_i32());
            ctx.npc_creature_say(line, &[]);
        }
    }
}

/// Happy Hours.
pub struct HappyHours;

const REWARD_SIBI_COINS: &str = "REWARD_SIBI_COINS";

/// `startEvent`: Sibi's coins every hour.
pub(crate) fn start_happy_hours(world: &mut World) {
    let period = HOUR_MS as u64 + 1000;
    timers::add(world, "HappyHours", REWARD_SIBI_COINS, period, 0, 0, true);
}

impl QuestScript for HappyHours {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "HappyHours"
    }
    fn html_dir(&self) -> &'static str {
        "events/HappyHours"
    }
    fn start_npcs(&self) -> &[i32] {
        &[34262]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[34262]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[34262]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("34262.htm".to_string())
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        const SUPPLY_BOX: i32 = 47399;
        match event {
            "34262-1.htm" => return Some(event.to_string()),
            "giveSupplyBox" if ctx.player_level() < 20 => {
                return Some("34262-2.htm".to_string());
            }
            "giveSupplyBox" if ctx.quest_items_count(SUPPLY_BOX) > 0 => {
                return Some("34262-3.htm".to_string());
            }
            "giveSupplyBox" => ctx.give_items(SUPPLY_BOX, 1),
            _ => {}
        }
        None
    }
    /// For all who wear the Balthus Knight's shape.
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        const BALTHUS_KNIGHT: i32 = 39171;
        const SIBIS_COIN: i32 = 49783;
        if !ctx.world.long_time_events.is_event_period("HappyHours") {
            ctx.cancel_timer(event, 0, 0);
            return;
        }
        let online: Vec<i32> = ctx.world.in_game_player_oids().collect();
        for player in online {
            if !ctx.is_affected_by_skill(player, BALTHUS_KNIGHT) {
                continue;
            }
            if let Some(added) =
                inventory::add_inventory_item_tracked(ctx.world, player, SIBIS_COIN, 20)
            {
                let changes = inventory::added_changes(ctx.world, player, &added);
                inventory::send_inventory_update(ctx.world, player, &changes);
            }
            let text = "You obtained 20 Sibi's coins.";
            let packet =
                server_packets::ex_show_screen_message_styled(text, 2, 7000, 0, true, true);
            send_to_player(ctx.world, player, packet);
            send_sm_to_player(
                ctx.world,
                player,
                sm_ids::YOU_HAVE_OBTAINED_S1_SIBI_S_COINS,
                &[SmParam::Int(20)],
            );
        }
    }
}

/// Hunt for Santa: each blessing borne to its end leaves a mark.
pub struct HuntForSanta;

/// The Stocking, the Tree and the Snowman.
const BLESSINGS: [(i32, &str); 3] = [
    (16419, "rewardBuffStocking"),
    (16420, "rewardBuffTree"),
    (16421, "rewardBuffSnowman"),
];

impl HuntForSanta {
    fn take_blessings(ctx: &mut QuestCtx) {
        for (skill, timer) in BLESSINGS {
            ctx.stop_skill_effects(ctx.player, skill);
            ctx.cancel_quest_timer_on(timer, 0);
        }
    }

    fn bless(ctx: &mut QuestCtx, blessings: &[(i32, &str)]) {
        Self::take_blessings(ctx);
        for &(skill, timer) in blessings {
            ctx.npc_trigger_cast_on_player(skill, 1);
            ctx.start_quest_timer_on(timer, 2 * HOUR_MS as u64, 0);
        }
    }

    /// All three are for a party of seven, or of three races, by its leader.
    fn bless_party(ctx: &mut QuestCtx) -> &'static str {
        if !ctx.is_in_party() {
            return "34008-3.htm";
        }
        let leader = ctx.player;
        let members = ctx.party_members();
        let races: rustc_hash::FxHashSet<i32> = members
            .iter()
            .filter_map(|&m| crate::game_loop::helpers::player(ctx.world, m))
            .map(|p| p.race)
            .collect();
        if !ctx.leads_party() || (members.len() < 7 && races.len() < 3) {
            return "34008-4.htm";
        }
        for member in members {
            ctx.retarget(member);
            if ctx.in_range_of_npc(member, 500, false) {
                Self::bless(ctx, &BLESSINGS);
            }
        }
        ctx.retarget(leader);
        "34008-2.htm"
    }
}

impl QuestScript for HuntForSanta {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "HuntForSanta"
    }
    fn html_dir(&self) -> &'static str {
        "events/HuntForSanta"
    }
    fn start_npcs(&self) -> &[i32] {
        &[34008]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[34008]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[34008]
    }
    fn handles_global_events(&self) -> bool {
        true
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("34008.htm".to_string())
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let page = match event {
            "34008.htm" | "34008-1.htm" => event,
            "receiveBuffStocking" | "receiveBuffTree" | "receiveBuffSnowman" => {
                let wanted = event.trim_start_matches("receive");
                let blessing = BLESSINGS
                    .into_iter()
                    .find(|(_, timer)| timer.ends_with(wanted))?;
                Self::bless(ctx, &[blessing]);
                "34008-2.htm"
            }
            "receiveBuffAll" => Self::bless_party(ctx),
            "changeBuff" => {
                Self::take_blessings(ctx);
                "34008-1.htm"
            }
            _ => return None,
        };
        Some(page.to_string())
    }
    fn on_timer(&self, ctx: &mut QuestCtx, _name: &str) {
        const SANTAS_MARK: i32 = 40313;
        ctx.give_items(SANTAS_MARK, 1);
    }
    /// The blessings still on go on counting.
    fn on_login(&self, ctx: &mut QuestCtx) {
        for (skill, timer) in BLESSINGS {
            let left = ctx
                .world
                .objects
                .get_component::<Buffs>(&ctx.player)
                .and_then(|buffs| buffs.0.iter().find(|b| b.skill_id == skill))
                .map(|b| b.expires_at_tick.saturating_sub(ctx.world.tick));
            if let Some(ticks) = left {
                ctx.start_quest_timer_on(timer, ticks * 100, 0);
            }
        }
    }
}

/// Lovers' Jubilee.
pub struct LoversJubilee;

impl QuestScript for LoversJubilee {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "LoversJubilee"
    }
    fn html_dir(&self) -> &'static str {
        "events/LoversJubilee"
    }
    fn start_npcs(&self) -> &[i32] {
        &[4305]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[4305]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[4305]
    }
    fn handles_global_events(&self) -> bool {
        true
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("4305-001.htm".to_string())
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        const RED_ROSE_BUD: i32 = 20905;
        const ROSE_NECKLACE: i32 = 20908;
        const IMPROVED_SPIRIT_TICKET: i32 = 20914;
        const IMPROVED_ROSE_NECKLACE: i32 = 20915;
        const SPIRIT_TEST_REPORT: i32 = 20921;
        let Some(button) = event.strip_prefix("50020_") else {
            #[expect(
                clippy::case_sensitive_file_extension_comparisons,
                reason = "our own page names are lower case"
            )]
            return event.ends_with(".htm").then(|| event.to_string());
        };
        let button: i32 = button.parse().ok()?;
        let tested = ctx.quest_items_count(SPIRIT_TEST_REPORT) > 0;
        let ticket = ctx.quest_items_count(IMPROVED_SPIRIT_TICKET) > 0;
        #[expect(clippy::match_same_arms, reason = "one row per button, in order")]
        let page = match button {
            1 if tested => "4305-010.htm",
            1 => "4305-002.htm",
            // A bud, or ten: red, blue and white.
            2..=7 => {
                let count = if button < 5 { 1 } else { 10 };
                if !pay(ctx, count * 500) {
                    ctx.send_sm(sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA);
                    return None;
                }
                ctx.give_items(RED_ROSE_BUD + (button - 2) % 3, count);
                "4305-023.htm"
            }
            8 if ticket => "4305-007.htm",
            8 => "4305-008.htm",
            9..=14 if tested => "4305-010.htm",
            9..=14 => {
                ctx.give_items(SPIRIT_TEST_REPORT, 1);
                ctx.give_items(ROSE_NECKLACE + button - 9, 1);
                "4305-025.htm"
            }
            15..=20 if !ticket => "4305-008.htm",
            15..=20 => {
                ctx.take_items(IMPROVED_SPIRIT_TICKET, 1);
                ctx.give_items(IMPROVED_ROSE_NECKLACE + button - 15, 1);
                "4305-026.htm"
            }
            _ => return None,
        };
        Some(page.to_string())
    }
    fn on_login(&self, ctx: &mut QuestCtx) {
        const LOVERS_JUBILEE: i32 = 20_100_214;
        if ctx.world.long_time_events.is_event_period("LoversJubilee") {
            let packet = server_packets::ex_br_broadcast_event_state(LOVERS_JUBILEE, 1);
            send_to_player(ctx.world, ctx.player, packet);
        }
    }
}

/// Rudolph's Blessing.
pub struct RudolphsBlessing;

const RUDOLPH_EAT: &str = "rudolph_eat";
const RUDOLPH_EVERY_MS: u64 = 600_000;

impl QuestScript for RudolphsBlessing {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "RudolphsBlessing"
    }
    fn html_dir(&self) -> &'static str {
        "events/RudolphsBlessing"
    }
    fn start_npcs(&self) -> &[i32] {
        &[13285]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[13285]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[13285]
    }
    fn handles_global_events(&self) -> bool {
        true
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("13285.htm".to_string())
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        const BRACELET_RUDOLPH: i32 = 21709;
        const ICE_CANDY_PIECE: i32 = 21915;
        const TREASURE_BOX: i32 = 21873;
        /// "2019 adena", in its pages.
        const PRICE: i64 = 2019;
        let page = match event {
            "rudolph" if ctx.quest_items_count(BRACELET_RUDOLPH) > 0 => "13285-05.htm",
            "rudolph" if !pay(ctx, PRICE) => "13285-06.htm",
            "rudolph" => {
                ctx.give_items(BRACELET_RUDOLPH, 1);
                "13285-04.htm"
            }
            "event_info" => "13285-02.htm",
            "reward" if ctx.quest_items_count(ICE_CANDY_PIECE) < 50 => "13285-03.htm",
            "reward" => {
                ctx.take_items(ICE_CANDY_PIECE, 50);
                ctx.give_items(TREASURE_BOX, 1);
                return None;
            }
            #[expect(
                clippy::case_sensitive_file_extension_comparisons,
                reason = "our own page names are lower case"
            )]
            page if page.ends_with(".htm") => page,
            _ => return None,
        };
        Some(page.to_string())
    }
    fn on_agathion(&self, ctx: &mut QuestCtx, agathion_id: i32, summoned: bool) {
        const RUDOLPH: i32 = 1598;
        if agathion_id != RUDOLPH {
            return;
        }
        if summoned {
            ctx.start_quest_timer_on(RUDOLPH_EAT, RUDOLPH_EVERY_MS, 0);
        } else {
            ctx.cancel_quest_timer_on(RUDOLPH_EAT, 0);
        }
    }
    /// Two Fresh Herbs each time, for his thanks.
    fn on_timer(&self, ctx: &mut QuestCtx, _name: &str) {
        const FRESH_HERB: i32 = 21872;
        const CUTE_TRICK: (i32, i32) = (23181, 1);
        const RUDOLPHS_BLESSING: i32 = 23297;
        if ctx.quest_items_count(FRESH_HERB) >= 2 {
            ctx.take_items(FRESH_HERB, 2);
            cast_on_self(ctx, CUTE_TRICK);
            ctx.apply_skill_effects(RUDOLPHS_BLESSING, 1, ctx.player, ctx.player);
        }
        ctx.start_quest_timer_on(RUDOLPH_EAT, RUDOLPH_EVERY_MS, 0);
    }
}

/// `EventShrines`: the light of a town's shrine, lit while an event that has
/// them runs.
pub struct EventShrines;

/// The town's zone and what lights its shrine; two more puts it out.
const SHRINES: [(i32, i32); 14] = [
    (11030, 23_206_292),
    (11031, 24_186_292),
    (11032, 24_166_292),
    (11035, 22_136_292),
    (11028, 20_226_292),
    (11029, 22_196_292),
    (11020, 22_226_292),
    (11027, 19_216_292),
    (11034, 23_246_292),
    (11025, 17_226_292),
    (11033, 21_166_292),
    (11042, 17_256_292),
    (11043, 26_206_292),
    (11022, 16_256_292),
];
const SHRINE_ZONES: [i32; 14] = {
    let mut zones = [0; 14];
    let mut i = 0;
    while i < zones.len() {
        zones[i] = SHRINES[i].0;
        i += 1;
    }
    zones
};

impl QuestScript for EventShrines {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "EventShrines"
    }
    fn html_dir(&self) -> &'static str {
        "events"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn enter_zone_ids(&self) -> &[i32] {
        &SHRINE_ZONES
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_enter_zone(&self, ctx: &mut QuestCtx, creature: i32, zone_id: i32) {
        let Some((_, light)) = SHRINES.into_iter().find(|&(zone, _)| zone == zone_id) else {
            return;
        };
        let lit = ctx.world.long_time_events.shrines_enabled();
        let trigger = if lit { light } else { light + 2 };
        let packet = network::enter_world::event_trigger(trigger, true);
        send_to_player(ctx.world, creature, packet);
    }
}

/// `CharacterBirthday`: a gatekeeper calls Alegria, who changes the Explorer
/// Hat for a Birthday Hat. (The gift by mail is `upkeep::birthday`.)
pub struct CharacterBirthday;

const ALEGRIA: i32 = 32600;
const BIRTHDAY_NPCS: [i32; 20] = [
    ALEGRIA, 30006, 30059, 30080, 30134, 30146, 30177, 30233, 30256, 30320, 30540, 30576, 30836,
    30848, 30878, 30899, 31275, 31320, 31964, 32163,
];

impl QuestScript for CharacterBirthday {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "CharacterBirthday"
    }
    fn html_dir(&self) -> &'static str {
        "events/CharacterBirthday"
    }
    fn start_npcs(&self) -> &[i32] {
        &BIRTHDAY_NPCS
    }
    fn talk_npcs(&self) -> &[i32] {
        &BIRTHDAY_NPCS
    }
    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let about = ctx
            .world
            .npcs_with_id(ALEGRIA)
            .iter()
            .filter(|&&oid| !ctx.is_oid_dead(oid))
            .count();
        if about >= 3 {
            return Some("busy.htm".to_string());
        }
        if ctx.check_if_in_range(ctx.player, 10, true) {
            return Some("tooclose.htm".to_string());
        }
        let (x, y, z, _) = ctx.npc_location(ctx.player)?;
        let alegria = ctx.add_spawn(ALEGRIA, (x + 10, y + 10, z + 20, 0), false, 0, 0)?;
        // `addSpawn(…, isSummonSpawn = true)`: she appears as one summoned
        // (round 20).
        if let Some(n) = ctx
            .world
            .objects
            .get_component_mut::<data::model::npc::Npc>(&alegria)
        {
            n.show_summon_animation = true;
        }
        ctx.add_timer("despawn_npc", 180_000, alegria, 0);
        None
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        const EXPLORER_HAT: i32 = 10250;
        const BIRTHDAY_HAT: i32 = 21594;
        if event != "change" {
            #[expect(
                clippy::case_sensitive_file_extension_comparisons,
                reason = "our own page names are lower case"
            )]
            return event.ends_with(".htm").then(|| event.to_string());
        }
        if ctx.npc_id != ALEGRIA || ctx.is_oid_dead(ctx.npc) {
            return None;
        }
        if ctx.quest_items_count(EXPLORER_HAT) == 0 {
            return Some("32600-nohat.htm".to_string());
        }
        ctx.take_items(EXPLORER_HAT, 1);
        ctx.give_items(BIRTHDAY_HAT, 1);
        ctx.npc_do_die(ctx.npc, ctx.player);
        None
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, _event: &str) {
        if !ctx.is_oid_dead(ctx.npc) {
            ctx.npc_do_die(ctx.npc, ctx.npc);
        }
    }
}
