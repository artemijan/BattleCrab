//! Supply And Demand (10739) — port of
//! `dist/game/data/scripts/quests/Q10739_SupplyAndDemand/`: Evna's weapon
//! box goes to Denya, Pelu and Ceri, each swapping in the next box, and
//! Sivanthe pays with a set of leather armor and jewelry.

use crate::game_loop::quests::tables::{
    Cond::{Finished, Levels, Race},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10739_SupplyAndDemand";

const EVNA: i32 = 33935;
const DENYA: i32 = 33934;
const PELU: i32 = 33936;
const CERI: i32 = 33937;
const SIVANTHE: i32 = 33951;

const WEAPON_SUPPLY_BOX: i32 = 39522;
const ARMOR_SUPPLY_BOX: i32 = 39523;
const GROCERY_SUPPLY_BOX: i32 = 39524;
const ACCESSORY_SUPPLY_BOX: i32 = 39525;
const LEATHER_SHIRT: i32 = 22;
const LEATHER_PANTS: i32 = 29;
const APPRENTICE_EARRING: i32 = 112;
const NECKLACE_OF_KNOWLEDGE: i32 = 906;

const MIN_LEVEL: i32 = 6;
const MAX_LEVEL: i32 = 20;
/// `Race.ERTHEIA` ordinal.
const ERTHEIA: i32 = 6;
const TOP_CENTER: i32 = 2;
const CHECK_YOUR_EQUIPMENT_IN_YOUR_INVENTORY: i32 = 1_802_620;

/// Who may take the quest.
const START: &[StartRule] = &[
    (Race(ERTHEIA), ""),
    (Levels(MIN_LEVEL, MAX_LEVEL), "33935-05.htm"),
    (
        Finished(super::q10738_an_inner_beauty::QUEST_NAME),
        "33935-05.htm",
    ),
];

pub struct Q10739SupplyAndDemand;

impl QuestScript for Q10739SupplyAndDemand {
    fn id(&self) -> i32 {
        10739
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10739_SupplyAndDemand"
    }
    fn start_npcs(&self) -> &[i32] {
        &[EVNA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[EVNA, DENYA, PELU, CERI, SIVANTHE]
    }
    fn quest_items(&self) -> &[i32] {
        &[
            WEAPON_SUPPLY_BOX,
            ARMOR_SUPPLY_BOX,
            GROCERY_SUPPLY_BOX,
            ACCESSORY_SUPPLY_BOX,
        ]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let step = |ctx: &mut QuestCtx, from: i32, item: i32| {
            if ctx.is_cond(from) {
                ctx.set_cond(from + 1, true);
                ctx.give_items(item, 1);
            }
        };
        match event {
            "33935-02.htm" => {}
            // F85: Java hands out a weapon box on every press.
            "33935-03.htm" => {
                if ctx.is_created() && self.start_condition_html(ctx).is_none() {
                    ctx.start_quest();
                    ctx.give_items(WEAPON_SUPPLY_BOX, 1);
                }
            }
            "33934-02.html" => step(ctx, 1, ARMOR_SUPPLY_BOX),
            "33936-02.html" => step(ctx, 2, GROCERY_SUPPLY_BOX),
            "33937-02.html" => step(ctx, 3, ACCESSORY_SUPPLY_BOX),
            _ => return None,
        }
        Some(event.to_string())
    }

    #[expect(clippy::match_same_arms, reason = "each NPC's pages together")]
    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let started = ctx.is_started();
        let cond = ctx.cond();
        let html = match ctx.npc_id {
            EVNA if ctx.is_created() => "33935-01.htm".to_string(),
            EVNA if started => "33935-04.html".to_string(),
            EVNA if ctx.is_completed() => ctx.already_completed_html(),
            DENYA if started && cond == 1 => "33934-01.html".to_string(),
            DENYA if started && cond == 2 => "33934-03.html".to_string(),
            PELU if started && cond == 2 => "33936-01.html".to_string(),
            PELU if started && cond == 3 => "33936-03.html".to_string(),
            CERI if started && cond == 3 => "33937-01.html".to_string(),
            CERI if started && cond == 4 => "33937-03.html".to_string(),
            SIVANTHE if started && cond == 4 => {
                ctx.give_items(LEATHER_SHIRT, 1);
                ctx.give_items(LEATHER_PANTS, 1);
                ctx.give_items(APPRENTICE_EARRING, 2);
                ctx.give_items(NECKLACE_OF_KNOWLEDGE, 1);
                ctx.add_exp_and_sp(8136, 0);
                ctx.send_screen_message_npc_string(
                    CHECK_YOUR_EQUIPMENT_IN_YOUR_INVENTORY,
                    TOP_CENTER,
                    10000,
                );
                ctx.exit_quest(false, true);
                "33951-01.html".to_string()
            }
            SIVANTHE if ctx.is_completed() => ctx.already_completed_html(),
            _ => ctx.no_quest_html(),
        };
        Some(html)
    }
}
