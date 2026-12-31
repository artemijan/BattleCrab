//! Gift For You (10554) — port of
//! `dist/game/data/scripts/quests/Q10554_GiftForYou/`: `McCoy`'s list of
//! supplies taken round the Balthus Knights' camp, for the box of a knight,
//! once after "What Matters More Than Ability". F176 on the start button.
//! F237: the camp's buttons worked at any step, and the last one paid.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY,
    Cond::Finished,
    StartRule, TalkPage,
    When::{At, Between, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const MCCOY: i32 = 34383;
const CAMCUD: i32 = 34385;
const SIBIS: i32 = 34384;
const TARTI: i32 = 34359;
const STIG: i32 = 34361;
const BK_REWARD_FIGHTER: i32 = 48218;
const BK_REWARD_MYSTIC: i32 = 48219;
const BK_BOX: i32 = 48220;
const BK_SUPPLY_ITEM_LIST: i32 = 48221;
const GO_FIND_AND_TALK_TO_BALTHUS_KNIGHT_CAMCUD: i32 = 1_803_441;
const GO_FIND_AND_TALK_TO_BALTHUS_KNIGHT_SIBI: i32 = 1_803_442;
const GO_FIND_AND_TALK_TO_TARTI: i32 = 1_803_443;
const TALK_TO_BALTHUS_KNIGHT_CAPTAIN_STIG_MACH: i32 = 1_803_444;
const OPEN_YOUR_INVENTORY_AND_DOUBLE_CLICK_THE_BALTHUS_KNIGHT_SUPPLY_BOX_NTO_CHECK_THE_BLESSED_SPIRITSHOTS: i32 = 1_717_900;
const OPEN_YOUR_INVENTORY_AND_DOUBLE_CLICK_THE_BALTHUS_KNIGHT_SUPPLY_BOX_NTO_CHECK_THE_SOULSHOTS:
    i32 = 1_717_899;

/// Who may take the quest.
const START: &[StartRule] = &[(
    Finished("Q10553_WhatMattersMoreThanAbility"),
    "mccoy_q10554_02.htm",
)];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (MCCOY, Created, "mccoy_q10554_01.htm"),
    (MCCOY, Started, "mccoy_q10554_06.htm"),
    (CAMCUD, Created, "balthus_camcud_q10554_01.htm"),
    (CAMCUD, At(1), "balthus_camcud_q10554_02.htm"),
    (CAMCUD, At(2), "balthus_camcud_q10554_05.htm"),
    (SIBIS, At(1), "sivis_balthus_q10554_01.htm"),
    (SIBIS, At(2), "sivis_balthus_q10554_02.htm"),
    (SIBIS, At(3), "sivis_balthus_q10554_04.htm"),
    (TARTI, Between(1, 2), "tarti_balthus_q10554_01.htm"),
    (TARTI, At(3), "tarti_balthus_q10554_02.htm"),
    (STIG, At(4), "stig_q10554_02.htm"),
    (STIG, Started, "stig_q10554_01.htm"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10554GiftForYou;

impl QuestScript for Q10554GiftForYou {
    fn id(&self) -> i32 {
        10554
    }

    fn name(&self) -> &'static str {
        "Q10554_GiftForYou"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10554_GiftForYou"
    }

    fn start_npcs(&self) -> &[i32] {
        &[MCCOY]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[MCCOY, CAMCUD, SIBIS, TARTI, STIG]
    }

    fn quest_items(&self) -> &[i32] {
        &[BK_SUPPLY_ITEM_LIST, BK_BOX]
    }

    fn menu_select_npcs(&self) -> &[i32] {
        &[MCCOY, CAMCUD, SIBIS, TARTI, STIG]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "quest_accept" => {
                // J, fixed: Java's re-press gives another supply list; the
                // screen message replays, as in Java.
                if ctx.accept_quest()? {
                    ctx.give_items(BK_SUPPLY_ITEM_LIST, 1);
                }
                ctx.send_screen_message_npc_string(
                    GO_FIND_AND_TALK_TO_BALTHUS_KNIGHT_CAMCUD,
                    2,
                    10000,
                );
                Some("mccoy_q10554_05.htm".to_string())
            }
            _ => None,
        }
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_menu_select(&self, ctx: &mut QuestCtx, ask: i32, reply: i32) {
        if ask != self.id() || !ctx.has_qs() {
            return;
        }
        let page = match (ctx.npc_id, reply) {
            (MCCOY, 1) => "mccoy_q10554_03.htm",
            (MCCOY, 2) => "mccoy_q10554_04.htm",
            (CAMCUD, 1) => {
                ctx.tutorial_show_id(56);
                "balthus_camcud_q10554_03.htm"
            }
            (CAMCUD, 2) if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
                ctx.send_screen_message_npc_string(
                    GO_FIND_AND_TALK_TO_BALTHUS_KNIGHT_SIBI,
                    2,
                    10000,
                );
                "balthus_camcud_q10554_04.htm"
            }
            (SIBIS, 1) if ctx.is_cond(2) => {
                ctx.tutorial_show_id(12);
                ctx.set_cond(3, true);
                ctx.send_screen_message_npc_string(GO_FIND_AND_TALK_TO_TARTI, 2, 10000);
                ctx.take_items(BK_SUPPLY_ITEM_LIST, 1);
                "sivis_balthus_q10554_03.htm"
            }
            (TARTI, 1) if ctx.is_cond(3) => {
                ctx.tutorial_show_id(33);
                ctx.set_cond(4, true);
                ctx.give_items(BK_BOX, 1);
                ctx.send_screen_message_npc_string(
                    TALK_TO_BALTHUS_KNIGHT_CAPTAIN_STIG_MACH,
                    2,
                    10000,
                );
                "tarti_balthus_q10554_03.htm"
            }
            (STIG, 10) if ctx.is_cond(4) => {
                ctx.exit_quest(false, true);
                ctx.tutorial_show_id(14);
                if ctx.is_in_category("BALTHUS_MAGE_CLASSES") {
                    ctx.send_screen_message_npc_string(OPEN_YOUR_INVENTORY_AND_DOUBLE_CLICK_THE_BALTHUS_KNIGHT_SUPPLY_BOX_NTO_CHECK_THE_BLESSED_SPIRITSHOTS, 2, 10000);
                    ctx.give_items(BK_REWARD_MYSTIC, 1);
                } else {
                    ctx.send_screen_message_npc_string(OPEN_YOUR_INVENTORY_AND_DOUBLE_CLICK_THE_BALTHUS_KNIGHT_SUPPLY_BOX_NTO_CHECK_THE_SOULSHOTS, 2, 10000);
                    ctx.give_items(BK_REWARD_FIGHTER, 1);
                }
                ctx.add_plain_exp_and_sp(643_615_638, 200_000);
                "stig_q10554_03.htm"
            }
            _ => return,
        };
        ctx.show_html_file(page);
    }
}
