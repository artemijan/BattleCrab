//! Seeker Supplies (10544) — port of
//! `dist/game/data/scripts/quests/Q10544_SeekerSupplies/`: Wilford sends the
//! player round Katerina, Lector, Jackson and Trevor for four supply boxes,
//! then to their race's master (cond 5–10 by race) for the reward.
//!
//! F79: Java's supply and reward buttons check no step, so a box can be
//! drawn out of turn and the master's reward (`32153-03.html`: leather
//! armor, two earrings, a necklace and experience) pays again on every
//! press, the quest finished or not; and Trevor's reminder page answers a
//! human (cond 5) only. Here each button answers at its own step, and the
//! reminder answers every race.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10544_SeekerSupplies";

// NPCs
const WILFORD: i32 = 30005;
const KATERINA: i32 = 30004;
const LECTOR: i32 = 30001;
const JACKSON: i32 = 30002;
const TREVOR: i32 = 32166;
const FRANCO: i32 = 32153; // Human
const RIVIAN: i32 = 32147; // Elf
const TOOK: i32 = 32150; // Orc
const DEVON: i32 = 32160; // Dark Elf
const MOKA: i32 = 32157; // Dwarf
const VALFAR: i32 = 32146; // Kamael

// Items
const GROCERY_SUPPLY_BOX: i32 = 39524;
const WEAPON_SUPPLY_BOX: i32 = 39522;
const ARMOR_SUPPLY_BOX: i32 = 39523;
const ACCESSORY_SUPPLY_BOX: i32 = 39525;

// Rewards
const LEATHER_SHIRT: i32 = 22;
const LEATHER_PANTS: i32 = 29;
const LEATHER_TUNIC: i32 = 429;
const LEATHER_STOCKINGS: i32 = 464;
const APPRENTICE_EARRING: i32 = 112;
const NECKLACE_OF_KNOWLEDGE: i32 = 906;

const MAX_LEVEL: i32 = 20;
/// `Race.ERTHEIA` ordinal.
const ERTHEIA: i32 = 6;

/// Each race's master, its cond and its page for another race, by `Race`
/// ordinal (human, elf, dark elf, orc, dwarf, kamael).
const MASTERS: [(i32, i32, &str); 6] = [
    (FRANCO, 5, "32153-00.html"),
    (RIVIAN, 6, "32147-00.html"),
    (DEVON, 7, "32160-00.html"),
    (TOOK, 8, "32150-00.html"),
    (MOKA, 9, "32157-00.html"),
    (VALFAR, 10, "32146-00.html"),
];

pub struct Q10544SeekerSupplies;

impl Q10544SeekerSupplies {
    /// `getHtm(player, file).replace("%name%", npc.getName())`.
    fn named(ctx: &QuestCtx, file: &str) -> String {
        ctx.get_htm(file).replace("%name%", &ctx.npc_name())
    }
}

impl QuestScript for Q10544SeekerSupplies {
    fn id(&self) -> i32 {
        10544
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10544_SeekerSupplies"
    }
    fn start_npcs(&self) -> &[i32] {
        &[WILFORD]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[
            WILFORD, KATERINA, LECTOR, JACKSON, TREVOR, FRANCO, RIVIAN, TOOK, DEVON, MOKA, VALFAR,
        ]
    }
    fn quest_items(&self) -> &[i32] {
        &[
            GROCERY_SUPPLY_BOX,
            WEAPON_SUPPLY_BOX,
            ARMOR_SUPPLY_BOX,
            ACCESSORY_SUPPLY_BOX,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("noRace.html".to_string());
        }
        if ctx.player_level() > MAX_LEVEL
            || !ctx
                .other_quest_completed(crate::scripts::quests::q10543_shedding_weight::QUEST_NAME)
        {
            return Some("noLevel.html".to_string());
        }
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30005-02.htm" | "30005-03.htm" => Some(event.to_string()),
            "30005-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                Some(event.to_string())
            }
            "30004-02.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
                ctx.give_items(GROCERY_SUPPLY_BOX, 1);
                Some(event.to_string())
            }
            "30001-02.html" if ctx.is_cond(2) => {
                // `qs.setCond(0); qs.setCond(3, true)`: the step back to 0
                // makes the move to 3 a skip, so the journal's completed-step
                // flags mark step 2 as skipped from here on, as in Java.
                ctx.set_cond(0, false);
                ctx.set_cond(3, true);
                ctx.give_items(WEAPON_SUPPLY_BOX, 1);
                Some(event.to_string())
            }
            "30002-02.html" if ctx.is_cond(3) => {
                ctx.set_cond(4, true);
                ctx.give_items(ARMOR_SUPPLY_BOX, 1);
                Some(event.to_string())
            }
            "32166-02.html" if ctx.is_cond(4) => {
                if let Some(&(_, cond, _)) = MASTERS.get(ctx.player_race() as usize) {
                    ctx.set_cond(cond, true);
                }
                ctx.give_items(ACCESSORY_SUPPLY_BOX, 1);
                Some(event.to_string())
            }
            "32153-02.html" if (5..=10).contains(&ctx.cond()) => {
                Some(Self::named(ctx, "32153-02.html"))
            }
            "32153-03.html" if (5..=10).contains(&ctx.cond()) => {
                if ctx.is_mage_class() {
                    ctx.give_items(LEATHER_TUNIC, 1);
                    ctx.give_items(LEATHER_STOCKINGS, 1);
                } else {
                    ctx.give_items(LEATHER_SHIRT, 1);
                    ctx.give_items(LEATHER_PANTS, 1);
                }
                ctx.give_items(APPRENTICE_EARRING, 2);
                ctx.give_items(NECKLACE_OF_KNOWLEDGE, 1);
                ctx.add_exp_and_sp(2630, 10);
                ctx.exit_quest(false, true);
                Some(Self::named(ctx, "32153-03.html"))
            }
            _ => None,
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let mut html = ctx.no_quest_html();
        if ctx.is_created() {
            if ctx.npc_id == WILFORD {
                html = "30005-01.htm".to_string();
            }
        } else if ctx.is_started() {
            let cond = ctx.cond();
            let page = match (ctx.npc_id, cond) {
                (WILFORD, 1) => Some("30005-05.html"),
                (KATERINA, 1) => Some("30004-01.html"),
                (KATERINA, 2) => Some("30004-03.html"),
                (LECTOR, 2) => Some("30001-01.html"),
                (LECTOR, 3) => Some("30001-03.html"),
                (JACKSON, 3) => Some("30002-01.html"),
                (JACKSON, 4) => Some("30002-03.html"),
                (TREVOR, 4) => Some("32166-01.html"),
                (TREVOR, 5..=10) => Some("32166-03.html"),
                _ => None,
            };
            if let Some(page) = page {
                html = page.to_string();
            } else if let Some(race) = MASTERS
                .iter()
                .position(|&(npc, c, _)| npc == ctx.npc_id && c == cond)
            {
                html = if ctx.player_race() as usize == race {
                    Self::named(ctx, "32153-01.html")
                } else {
                    MASTERS[race].2.to_string()
                };
            }
        } else {
            html = ctx.already_completed_html();
        }
        Some(html)
    }
}
