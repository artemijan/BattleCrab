//! For Forgotten Heroes (10304) — port of
//! `dist/game/data/scripts/quests/Q10304_ForForgottenHeroes/`: the Old Roll
//! of Paper starts it from 90, and Izael sends a party of seven into Fortuna
//! against Ron and those who serve him. F216; F221: the Konyar it waited for
//! (25845) is not the one who stands in Fortuna (25843).

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10302_unsettling_shadow_and_rumors::QUEST_NAME as SHADOW_AND_RUMORS;
use crate::scripts::quests::q10751_winds_of_fate_encounters::TOP_CENTER;
use network::server_packets::quest_sounds;

const QUEST_NAME: &str = "Q10304_ForForgottenHeroes";

const IZAEL: i32 = 32894;
const YUI: i32 = 25837;
const KINEN: i32 = 25840;
/// Magical Warrior Konyar, in each of his shapes.
const KONYAR_1: i32 = 25843;
const KONYAR_2: i32 = 25844;
const KONYAR_3: i32 = 25845;
const LESYINDA: i32 = 25841;
const MUKSHU: i32 = 25838;
const HORNAFI: i32 = 25839;
const YOENTUMAK: i32 = 25846;
const RON: i32 = 25825;
const ENCHANT_WEAPON_R: i32 = 17526;
const ENCHANT_ARMOR_R: i32 = 17527;
const SYNTHETIC_COKES: i32 = 36563;
const POUCH: i32 = 34861;
const OLD_ROLL_OF_PAPER: i32 = 34033;
const MIN_LEVEL: i32 = 90;
const PARTY_SIZE: usize = 7;
const YOU_CAN_USE_THE_OLD_ROLL_OF_PAPER: i32 = 530400;

pub struct Q10304ForForgottenHeroes;

fn can_start(ctx: &QuestCtx) -> bool {
    ctx.is_created()
        && ctx.player_level() >= MIN_LEVEL
        && ctx.other_quest_completed(SHADOW_AND_RUMORS)
}

fn show_mark(ctx: &mut QuestCtx) {
    ctx.tutorial_show_question_mark(10304, 1);
    ctx.play_sound(quest_sounds::TUTORIAL);
}

impl QuestScript for Q10304ForForgottenHeroes {
    fn id(&self) -> i32 {
        10304
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10304_ForForgottenHeroes"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[IZAEL]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[
            YUI, KINEN, KONYAR_1, KONYAR_2, KONYAR_3, LESYINDA, MUKSHU, HORNAFI, YOENTUMAK, RON,
        ]
    }
    fn item_talk_items(&self) -> &[i32] {
        &[OLD_ROLL_OF_PAPER]
    }
    fn handles_global_events(&self) -> bool {
        true
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32894-02.htm" | "32894-03.htm" => {}
            "32894-08.html" if ctx.is_cond(9) => {}
            "condition" => {
                // The leader of a party of seven.
                let members = ctx.party_members();
                let ready = ctx.is_in_party()
                    && members.first() == Some(&ctx.player)
                    && members.len() >= PARTY_SIZE;
                let page = if ready {
                    "32894-04.htm"
                } else {
                    "32894-05.html"
                };
                return Some(page.to_string());
            }
            "32894-06.htm" => {
                if ctx.is_cond(1) {
                    ctx.set_cond(2, true);
                }
            }
            "reward1" | "reward2" | "reward3" if ctx.is_cond(9) => {
                let items: &[(i32, i64)] = match event {
                    "reward1" => &[(SYNTHETIC_COKES, 68)],
                    "reward2" => &[(ENCHANT_WEAPON_R, 1), (ENCHANT_ARMOR_R, 1)],
                    _ => &[(POUCH, 4)],
                };
                for &(item, count) in items {
                    ctx.give_items(item, count);
                }
                ctx.add_exp_and_sp(15_197_798, 3_647);
                ctx.give_adena(47_085_998, true);
                ctx.exit_quest(false, true);
                return Some("32894-09.html".to_string());
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_item_talk(&self, ctx: &mut QuestCtx, _item_id: i32) -> Option<String> {
        ctx.ensure_qs();
        if !ctx.is_created() {
            return Some(ctx.no_quest_html());
        }
        if !can_start(ctx) {
            return Some("32894-00.htm".to_string());
        }
        ctx.start_quest();
        ctx.take_items(OLD_ROLL_OF_PAPER, -1);
        None
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = match ctx.cond() {
            _ if ctx.is_completed() => "Complete.html",
            1 => "32894-01.htm",
            2..=8 => "32894-03.htm",
            9 => "32894-07.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for member in ctx.players_for_each(true, false) {
            if !ctx.in_range_of_npc(member, range, true) {
                continue;
            }
            ctx.retarget(member);
            match (ctx.npc_id, ctx.cond()) {
                (YUI, 2) => ctx.set_cond(3, true),
                (KINEN, 3) => ctx.set_cond(4, true),
                (KONYAR_1 | KONYAR_2 | KONYAR_3, 4) => ctx.set_cond(5, true),
                (LESYINDA, 5) => ctx.set_cond(6, true),
                (MUKSHU | HORNAFI, 6) => {
                    ctx.set_var(&ctx.npc_id.to_string(), "1");
                    ctx.send_npc_log_list();
                    if [MUKSHU, HORNAFI]
                        .iter()
                        .all(|boss| ctx.get_int(&boss.to_string()) > 0)
                    {
                        ctx.set_cond(7, true);
                    }
                }
                (YOENTUMAK, 7) => ctx.set_cond(8, true),
                (RON, 8) => ctx.set_cond(9, true),
                _ => {}
            }
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(6) {
            return Vec::new();
        }
        [MUKSHU, HORNAFI]
            .map(|boss| (boss, false, ctx.get_int(&boss.to_string())))
            .to_vec()
    }

    fn on_level_changed(&self, ctx: &mut QuestCtx, old_level: i32, new_level: i32) {
        if old_level < new_level && can_start(ctx) {
            show_mark(ctx);
        }
    }

    fn on_login(&self, ctx: &mut QuestCtx) {
        if can_start(ctx) {
            show_mark(ctx);
        }
    }

    fn on_tutorial_mark(&self, ctx: &mut QuestCtx, mark_id: i32) {
        if mark_id == 10304 && can_start(ctx) {
            ctx.send_screen_message_npc_string(YOU_CAN_USE_THE_OLD_ROLL_OF_PAPER, TOP_CENTER, 8000);
            if ctx.quest_items_count(OLD_ROLL_OF_PAPER) == 0 {
                ctx.give_items(OLD_ROLL_OF_PAPER, 1);
            }
        }
    }
}
