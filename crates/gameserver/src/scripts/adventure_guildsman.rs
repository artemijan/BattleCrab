//! AdventureGuildsman — port of `ai/others/AdventureGuildsman`. The town
//! Adventure Guildsman: PC-point buffs, the PC Café lottery ticket and its
//! prize trades, the voucher-for-seal trades of the awakened, and the
//! R-grade talisman multisells by class group.
//!
//! - F140: Java's melody list holds four of the six melodies its page
//!   offers, so Harp (`melody 4`) and Lute (`melody 5`) throw and the
//!   "set of 6 melodies" gives four. The port has all six.
//! - F141: the page says one ticket a day after 6:30 AM, but Java sets
//!   `USED_PC_LOTTERY_TICKET` for good. The daily reset clears it.
//! - F142: the points spent and won here reach the client's counter.

use crate::game_loop::character::pc_cafe;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const ADVENTURE_GUILDSMAN: i32 = 33946;

const LOTTERY_TICKET: i32 = 15358;
/// `trade_<points>`: the prize ticket traded in for that many points.
const PRIZE_TICKETS: [(&str, i32, i32); 5] = [
    ("trade_10", 15363, 10),
    ("trade_100", 15362, 100),
    ("trade_200", 15361, 200),
    ("trade_1000", 15360, 1000),
    ("trade_10000", 15359, 10000),
];

/// `trade_seal<level>`: (voucher, seal, exp, page when the voucher is
/// missing).
const SEAL_TRADES: [(&str, i32, i32, i64, &str); 4] = [
    (
        "trade_seal85",
        17739,
        17743,
        60_000_000,
        "voucher_trader1003b.htm",
    ),
    (
        "trade_seal90",
        17740,
        17744,
        66_000_000,
        "voucher_trader2003b.htm",
    ),
    (
        "trade_seal95",
        17741,
        17745,
        68_000_000,
        "voucher_trader3003b.htm",
    ),
    (
        "trade_seal97",
        17742,
        17746,
        76_000_000,
        "voucher_trader3003b.htm",
    ),
];

const KNIGHT: (i32, i32) = (17294, 1);
const WARRIOR: (i32, i32) = (17295, 1);
const WIZARD: (i32, i32) = (17296, 1);
/// In the order of the page's `melody <n>` buttons (F140).
const GROUP_MELODY: [i32; 6] = [
    9273, // Horn Melody
    9274, // Drum Melody
    9276, // Pipe Organ Melody
    9277, // Guitar Melody
    9278, // Harp Melody
    9275, // Lute Melody
];
const GROUP_SONATA: [i32; 3] = [
    17291, // Prevailing Sonata
    17292, // Daring Sonata
    17293, // Refreshing Sonata
];

/// `CategoryType` order (Java's `EnumMap` walks it): the group and the
/// offset of its talisman multisell from each band's first.
const TALISMAN_GROUPS: [(&str, i32); 10] = [
    ("SIXTH_SIGEL_GROUP", 0),
    ("SIXTH_TIR_GROUP", 1),
    ("SIXTH_OTHEL_GROUP", 2),
    ("SIXTH_YR_GROUP", 3),
    ("SIXTH_FEOH_GROUP", 6),
    ("SIXTH_IS_GROUP", 5),
    ("SIXTH_WYNN_GROUP", 4),
    ("SIXTH_EOLH_GROUP", 7),
    ("ERTHEIA_WIZARD_GROUP", 6),
    ("ERTHEIA_FIGHTER_GROUP", 1),
];
/// `give_talisman<band>_by_class` → the band's first multisell.
const TALISMAN_BANDS: [(&str, i32); 4] = [
    ("give_talismanR_by_class", 735),
    ("give_talismanR90_by_class", 743),
    ("give_talismanR95_by_class", 751),
    ("give_talismanR99_by_class", 759),
];

pub(crate) const USED_PC_LOTTERY_TICKET: &str = "USED_PC_LOTTERY_TICKET";

const PAGES: [&str; 22] = [
    "pccafe_help_inzone001.htm",
    "pccafe_help_lottery001.htm",
    "pccafe_help_lottery002.htm",
    "adventurer_agent_town_voucher_change.htm",
    "life_crystal_merge001.htm",
    "life_crystal_merge002.htm",
    "voucher_trader1001.htm",
    "voucher_trader2001.htm",
    "voucher_trader3001.htm",
    "voucher_trader4001.htm",
    "voucher_trader1004.htm",
    "voucher_trader2004.htm",
    "voucher_trader3004.htm",
    "voucher_trader4004.htm",
    "voucher_trader1005.htm",
    "voucher_trader2005.htm",
    "voucher_trader3005.htm",
    "voucher_trader4005.htm",
    "voucher_trader1006.htm",
    "voucher_trader2006.htm",
    "voucher_trader3006.htm",
    "voucher_trader4006.htm",
];

pub struct AdventureGuildsman;

fn points(ctx: &QuestCtx) -> i32 {
    pc_cafe::points_of(ctx.world, ctx.player)
}

fn spend(ctx: &mut QuestCtx, cost: i32) {
    let left = points(ctx) - cost;
    pc_cafe::set_points(ctx.world, ctx.player, left);
}

fn landing(ctx: &QuestCtx) -> String {
    if ctx.player_level() < 40 {
        "adventurer_agent_town_77001.htm"
    } else {
        "adventurer_agent_town_77001e.htm"
    }
    .to_string()
}

/// `SkillCaster.triggerCast(npc, player, skill)` for each.
fn trigger(ctx: &mut QuestCtx, skills: &[i32]) {
    for &skill in skills {
        ctx.npc_trigger_cast_on_player(skill, 1);
    }
}

fn trade_prize(ctx: &mut QuestCtx, ticket: i32, prize: i32) -> String {
    if points(ctx) >= 200_000 {
        return "pccafe_help_lottery_fail2.htm".to_string();
    }
    if ctx.quest_items_count(ticket) > 0 && ctx.take_items(ticket, 1) {
        let total = points(ctx) + prize;
        pc_cafe::set_points(ctx.world, ctx.player, total);
        return "pccafe_help_lottery003.htm".to_string();
    }
    "pccafe_help_lottery_fail.htm".to_string()
}

impl QuestScript for AdventureGuildsman {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "AdventureGuildsman"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/AdventureGuildsman"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ADVENTURE_GUILDSMAN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ADVENTURE_GUILDSMAN]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[ADVENTURE_GUILDSMAN]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(landing(ctx))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if let Some(n) = event.strip_prefix("melody ") {
            let index = n.trim().parse::<usize>().ok()?.min(GROUP_MELODY.len() - 1);
            if points(ctx) < 20 {
                return Some("pccafe_notpoint001.htm".to_string());
            }
            let (npc, player) = (ctx.npc, ctx.player);
            ctx.npc_cast(npc, player, GROUP_MELODY[index], 1);
            spend(ctx, 20);
            return Some("pccafe_buff_1001.htm".to_string());
        }
        if let Some(&(_, ticket, prize)) = PRIZE_TICKETS.iter().find(|(e, ..)| *e == event) {
            return Some(trade_prize(ctx, ticket, prize));
        }
        if let Some(&(_, voucher, seal, exp, missing)) =
            SEAL_TRADES.iter().find(|(e, ..)| *e == event)
        {
            if !ctx.is_in_category("SIXTH_CLASS_GROUP") {
                return Some("voucher_trader1007.htm".to_string());
            }
            if ctx.quest_items_count(voucher) == 0 {
                return Some(missing.to_string());
            }
            ctx.take_items(voucher, 1);
            ctx.give_items(seal, 20);
            ctx.add_exp_and_sp(exp, 0);
            return None;
        }
        if let Some(&(_, base)) = TALISMAN_BANDS.iter().find(|(e, _)| *e == event) {
            let offset = TALISMAN_GROUPS
                .iter()
                .find(|(group, _)| ctx.is_in_category(group))
                .map(|(_, o)| *o)?;
            ctx.show_multisell(base + offset);
            return None;
        }
        if PAGES.contains(&event) {
            return Some(event.to_string());
        }
        match event {
            "pccafe_list" => Some("pccafe_list001.htm".to_string()),
            "quest_list" => {
                ctx.show_quest_info();
                None
            }
            "buff_list" => Some("pccafe_buff_1001.htm".to_string()),
            "item_list" => Some("pccafe_item001.htm".to_string()),
            "index" => Some(landing(ctx)),
            "buff_setlist" => Some("pccafe_newbuff_001.htm".to_string()),
            "buff_group" => {
                if points(ctx) < 120 {
                    return Some("pccafe_buff_1001.htm".to_string());
                }
                trigger(ctx, &GROUP_MELODY);
                spend(ctx, 120);
                None
            }
            "knight" | "warrior" | "wizard" => {
                if points(ctx) < 200 {
                    return Some("pccafe_buff_1001.htm".to_string());
                }
                let harmony = match event {
                    "knight" => KNIGHT,
                    "warrior" => WARRIOR,
                    _ => WIZARD,
                };
                trigger(ctx, &GROUP_MELODY);
                trigger(ctx, &GROUP_SONATA);
                ctx.npc_trigger_cast_on_player(harmony.0, harmony.1);
                spend(ctx, 200);
                None
            }
            "give_lottery_ticket" => {
                if ctx
                    .player_var(USED_PC_LOTTERY_TICKET)
                    .is_some_and(|v| v.eq_ignore_ascii_case("true"))
                {
                    return Some("pccafe_help_lottery_notoneday.htm".to_string());
                }
                ctx.set_player_var(USED_PC_LOTTERY_TICKET, "true");
                ctx.give_items(LOTTERY_TICKET, 1);
                None
            }
            _ => None,
        }
    }
}
