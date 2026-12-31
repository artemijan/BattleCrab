//! Pailaka - Song of Ice and Fire (128) — port of
//! `dist/game/data/scripts/quests/Q00128_PailakaSongOfIceAndFire/`: Adler's
//! way through the Forgotten Temple: the sword reforged by the Inspector with
//! water and fire, and Adiantum at its end; once, between 49 and 55. F176 on
//! the start button. F237: the pay was there for any button, at any step.

use crate::game_loop::quests::tables::{
    Cond::{MaxLevel, MinLevel},
    StartRule, TalkPage,
    When::{At, Between, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

const ADLER1: i32 = 32497;
const ADLER2: i32 = 32510;
const SINAI: i32 = 32500;
const INSPECTOR: i32 = 32507;
const HILLAS: i32 = 18610;
const PAPION: i32 = 18609;
const KINSUS: i32 = 18608;
const GARGOS: i32 = 18607;
const ADIANTUM: i32 = 18620;
const SWORD: i32 = 13034;
const ENH_SWORD1: i32 = 13035;
const ENH_SWORD2: i32 = 13036;
const BOOK1: i32 = 13130;
const BOOK2: i32 = 13131;
const BOOK3: i32 = 13132;
const BOOK4: i32 = 13133;
const BOOK5: i32 = 13134;
const BOOK6: i32 = 13135;
const BOOK7: i32 = 13136;
const WATER_ESSENCE: i32 = 13038;
const FIRE_ESSENCE: i32 = 13039;
const SHIELD_POTION: i32 = 13032;
const HEAL_POTION: i32 = 13033;
const FIRE_ENHANCER: i32 = 13040;
const WATER_ENHANCER: i32 = 13041;
const SCROLL_OF_ESCAPE: i32 = 736;
const MIN_LEVEL: i32 = 49;
const MAX_LEVEL: i32 = 55;

/// `Instance.finishInstance()`: the configured time to leave.
const FINISH_MIN: i32 = 5;
const PAPION_SPOT: (i32, i32, i32, i32) = (-53903, 181_484, -4555, 30456);
const KINSUS_SPOT: (i32, i32, i32, i32) = (-61415, 181_418, -4818, 63852);
const GARGOS_SPOT: (i32, i32, i32, i32) = (-61354, 183_624, -4821, 63613);
const ADIANTUM_SPOT: (i32, i32, i32, i32) = (-53297, 185_027, -4617, 1512);
const ADLER_SPOT: (i32, i32, i32, i32) = (-53297, 185_027, -4617, 33486);

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "32497-05.htm"),
    (MaxLevel(MAX_LEVEL), "32497-06.htm"),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ADLER1, Created, "32497-01.htm"),
    (ADLER1, At(1), "32497-01.htm"),
    (ADLER1, Started, "32497-00.htm"),
    (ADLER1, Completed, "32497-07.htm"),
    (SINAI, At(1), "32500-01.htm"),
    (SINAI, Started, "32500-00.htm"),
    (INSPECTOR, At(1), "32507-01.htm"),
    (INSPECTOR, At(2), "32507-02.htm"),
    (INSPECTOR, At(3), "32507-03.htm"),
    (INSPECTOR, Between(4, 5), "32507-05.htm"),
    (INSPECTOR, At(6), "32507-06.htm"),
    (INSPECTOR, Started, "32507-09.htm"),
    (ADLER2, At(9), "32510-01.htm"),
    (ADLER2, Completed, "32510-00.htm"),
];

const QUEST_ITEMS: &[i32] = &[
    SWORD,
    ENH_SWORD1,
    ENH_SWORD2,
    BOOK1,
    BOOK2,
    BOOK3,
    BOOK4,
    BOOK5,
    BOOK6,
    BOOK7,
    WATER_ESSENCE,
    FIRE_ESSENCE,
    SHIELD_POTION,
    HEAL_POTION,
    FIRE_ENHANCER,
    WATER_ENHANCER,
];

pub struct Q00128PailakaSongOfIceAndFire;

impl QuestScript for Q00128PailakaSongOfIceAndFire {
    fn id(&self) -> i32 {
        128
    }

    fn name(&self) -> &'static str {
        "Q00128_PailakaSongOfIceAndFire"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00128_PailakaSongOfIceAndFire"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ADLER1]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ADLER1, ADLER2, SINAI, INSPECTOR]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[HILLAS, PAPION, KINSUS, GARGOS, ADIANTUM]
    }

    fn quest_items(&self) -> &[i32] {
        QUEST_ITEMS
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32500-02.htm" | "32500-03.htm" | "32500-04.htm" | "32500-05.htm" | "32497-02.htm"
            | "32507-07.htm" | "32497-04.htm" => {}
            "32497-03.htm" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
            "32500-06.htm" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
                ctx.give_items(SWORD, 1);
                ctx.give_items(BOOK1, 1);
            }
            "32507-04.htm" if ctx.is_cond(3) => {
                ctx.set_cond(4, true);
                ctx.take_items(SWORD, -1);
                ctx.take_items(WATER_ESSENCE, -1);
                ctx.take_items(BOOK2, -1);
                ctx.give_items(BOOK3, 1);
                ctx.give_items(ENH_SWORD1, 1);
            }
            "32507-08.htm" if ctx.is_cond(6) => {
                ctx.set_cond(7, true);
                ctx.take_items(ENH_SWORD1, -1);
                ctx.take_items(BOOK5, -1);
                ctx.take_items(FIRE_ESSENCE, -1);
                ctx.give_items(ENH_SWORD2, 1);
                ctx.give_items(BOOK6, 1);
            }
            "226" | "160" | "72" | "232" | "192" | "194" | "263" | "193" | "173" | "281"
            | "298" | "71"
                if ctx.is_cond(9) =>
            {
                let instance = ctx.npc_instance();
                if instance > 0 {
                    ctx.finish_instance(instance, FINISH_MIN);
                }
                ctx.exit_quest(false, true);
                ctx.give_adena(187_200, true);
                ctx.give_items(event.parse().unwrap_or_default(), 1);
                ctx.give_items(SCROLL_OF_ESCAPE, 1);
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(1_860_000, 446);
                }
                return Some("32510-02.htm".to_string());
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if !ctx.is_started() {
            return;
        }
        let cond = ctx.cond();
        let (at, take, give, next) = match ctx.npc_id {
            HILLAS => (
                2,
                BOOK1,
                &[BOOK2, WATER_ESSENCE][..],
                Some((PAPION, PAPION_SPOT)),
            ),
            PAPION => (4, BOOK3, &[BOOK4][..], Some((KINSUS, KINSUS_SPOT))),
            KINSUS => (
                5,
                BOOK4,
                &[BOOK5, FIRE_ESSENCE][..],
                Some((GARGOS, GARGOS_SPOT)),
            ),
            GARGOS => (7, BOOK6, &[BOOK7][..], Some((ADIANTUM, ADIANTUM_SPOT))),
            _ => (
                8,
                BOOK7,
                &[][..],
                (cond == 8).then_some((ADLER2, ADLER_SPOT)),
            ),
        };
        if cond == at {
            ctx.take_items(take, -1);
            for &item in give {
                ctx.give_items(item, 1);
            }
            ctx.set_cond(at + 1, at == 8);
            if at != 8 {
                ctx.play_sound(quest_sounds::ITEMGET);
            }
        }
        if let Some((npc, spot)) = next {
            let instance = ctx.npc_instance();
            ctx.add_spawn(npc, spot, false, 0, instance);
        }
    }

    fn on_level_changed(&self, ctx: &mut QuestCtx, old_level: i32, new_level: i32) {
        if old_level < new_level && new_level == MIN_LEVEL {
            ctx.tutorial_show_question_mark(self.id(), 1);
        }
    }

    fn on_tutorial_mark(&self, ctx: &mut QuestCtx, mark_id: i32) {
        if mark_id == self.id() {
            ctx.tutorial_show_html_file("popup.html");
        }
    }

    fn handles_global_events(&self) -> bool {
        true
    }
}
