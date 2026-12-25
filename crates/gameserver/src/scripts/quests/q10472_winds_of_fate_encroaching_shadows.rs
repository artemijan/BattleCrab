//! Winds of Fate: Encroaching Shadows (10472) — port of
//! `dist/game/data/scripts/quests/Q10472_WindsOfFateEncroachingShadows/`: an
//! Ertheia's way to a dual class. Navari's letter at 85, dark fragments from
//! the Altar of Evil for the two Mammons, the powers of the eight Awakening
//! Masters ([`crate::scripts::ai::areas::talking_island::awakening_master`]), Ferin's cure and Raina's gift.
//!
//! F176 on the start button. F246: the marketeer's button that drains the
//! player worked at any step and from anywhere, and the plain event
//! `teleport`, which no page has, took anyone with the quest to Talking
//! Island; it is gone.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10751_winds_of_fate_encounters::TOP_CENTER;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10472_WindsOfFateEncroachingShadows";

const NAVARI: i32 = 33931;
const ZEPHYRA: i32 = 33978;
const MOMET: i32 = 33998;
const BLACK_MARKETEER_MAMMON: i32 = 31092;
const BLACKSMITH_OF_MAMMON: i32 = 31126;
const HARDIN: i32 = 33870;
const KARLA: i32 = 33933;
const RAINA: i32 = 33491;

const MOBS: [i32; 7] = [
    23174, // Arbitor of Darkness
    23175, // Altar of Evil Spirit Offering Box
    23176, // Mutated Cerberos
    23177, // Dartanion
    23178, // Insane Phion
    23179, // Dimensional Rifter
    23180, // Hellgate Fighting Dog
];

const DARK_FRAGMENT: i32 = 40060;
const COUNTERFEIT_ATELIA: i32 = 40059;
const DARK_FRAGMENT_COUNT: i64 = 50;
const DROP_CHANCE: f64 = 0.6;

const RECIPE_TWILIGHT_NECKLACE: i32 = 36791;
const CRYSTAL_R: i32 = 17371;
const SOUL_CRYSTALS: [(&str, i32); 3] = [("red", 10480), ("blue", 10481), ("green", 10482)];
const STONES: [(&str, i32); 6] = [
    ("fire", 9546),
    ("water", 9547),
    ("earth", 9548),
    ("wind", 9549),
    ("dark", 9550),
    ("holy", 9551),
];
const SOUL_CRYSTAL_VAR: &str = "SoulCrystal";

const ABSORB_WIND: i32 = 16389;
const ATELIA_ENERGY: i32 = 16398;
const FERINS_CURE: i32 = 16399;

const MIN_LEVEL: i32 = 85;
const ERTHEIA: i32 = 6;
const QUEEN_NAVARI_HAS_SENT_A_LETTER: i32 = 575500;

pub struct Q10472WindsOfFateEncroachingShadows;

impl Q10472WindsOfFateEncroachingShadows {
    fn may_start(&self, ctx: &mut QuestCtx) -> bool {
        self.start_condition_html(ctx).is_none() && ctx.player_level() >= MIN_LEVEL
    }

    /// The mark of Navari's letter, until the quest is taken up.
    fn letter(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() && self.may_start(ctx) {
            ctx.tutorial_show_question_mark(self.id(), 1);
            ctx.send_screen_message_npc_string(QUEEN_NAVARI_HAS_SENT_A_LETTER, TOP_CENTER, 5000);
            ctx.play_sound(quest_sounds::TUTORIAL);
        }
    }

    /// Raina's two choices: a soul crystal, then the stones it comes with.
    fn choose(&self, ctx: &mut QuestCtx, choice: &str) -> Option<String> {
        if !ctx.is_cond(19) || ctx.npc_id != RAINA {
            return None;
        }
        if SOUL_CRYSTALS.iter().any(|c| c.0 == choice) {
            ctx.set_var(SOUL_CRYSTAL_VAR, choice);
            return Some("33491-05.html".to_string());
        }
        let stone = STONES.iter().find(|s| s.0 == choice)?.1;
        let colour = ctx.get_var(SOUL_CRYSTAL_VAR)?;
        let crystal = SOUL_CRYSTALS.iter().find(|c| c.0 == colour)?.1;
        if ctx.player_level() < MIN_LEVEL {
            return Some(ctx.no_quest_level_reward_html());
        }
        ctx.give_items(stone, 15);
        ctx.give_items(crystal, 1);
        ctx.add_exp_and_sp(175_739_575, 42_177);
        ctx.give_items(CRYSTAL_R, 5);
        ctx.give_items(RECIPE_TWILIGHT_NECKLACE, 1);
        ctx.exit_quest(false, true);
        Some("33491-06.html".to_string())
    }
}

/// A page that calls the player by name.
fn named(ctx: &QuestCtx, page: &str) -> String {
    ctx.get_htm(page)
        .replace("%playerName%", &ctx.player_name())
}

impl QuestScript for Q10472WindsOfFateEncroachingShadows {
    fn id(&self) -> i32 {
        10472
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10472_WindsOfFateEncroachingShadows"
    }
    fn start_npcs(&self) -> &[i32] {
        &[NAVARI]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[
            NAVARI,
            ZEPHYRA,
            MOMET,
            BLACK_MARKETEER_MAMMON,
            BLACKSMITH_OF_MAMMON,
            HARDIN,
            KARLA,
            RAINA,
        ]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MOBS
    }
    fn quest_items(&self) -> &[i32] {
        &[DARK_FRAGMENT, COUNTERFEIT_ATELIA]
    }
    fn handles_global_events(&self) -> bool {
        true
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_race() != ERTHEIA || !ctx.is_in_category("ERTHEIA_FOURTH_CLASS_GROUP"))
            .then(|| "33931-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        if let Some(choice) = event.strip_prefix("33491-")
            && !choice.ends_with(".html")
        {
            return self.choose(ctx, choice);
        }
        let cond = ctx.cond();
        let (npc, player) = (ctx.npc, ctx.player);
        let shown = match event {
            "33931-02.htm" | "33931-03.htm" | "33931-04.htm" | "33978-02.html"
            | "33998-02.html" | "33998-03.html" | "31092-07.html" | "31126-02.html"
            | "31126-03.html" | "31126-04.html" | "31126-05.html" | "31126-06.html"
            | "31126-07.html" | "33870-02.html" | "33870-03.html" | "33870-04.html"
            | "33870-08.html" | "33978-06.html" | "33933-02.html" | "33491-02.html"
            | "33491-03.html" | "33491-04.html" => true,
            "33931-05.htm" => {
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
            "33978-03.html" if cond == 1 => {
                ctx.set_cond(2, true);
                true
            }
            "33998-04.html" if cond == 2 => {
                ctx.set_cond(3, true);
                true
            }
            "31092-02.html" => return Some(named(ctx, event)),
            "31092-03.html" if cond == 3 => {
                ctx.set_cond(4, true);
                true
            }
            "31092-06.html" if cond == 5 && ctx.npc_id == BLACK_MARKETEER_MAMMON => {
                ctx.npc_cast(npc, player, ABSORB_WIND, 1);
                ctx.set_memo_state(1);
                true
            }
            "31092-08.html" if cond == 5 => {
                ctx.set_cond(6, true);
                ctx.set_memo_state(0);
                ctx.take_items(DARK_FRAGMENT, DARK_FRAGMENT_COUNT);
                true
            }
            "31126-08.html" if cond == 6 => {
                ctx.set_cond(7, true);
                ctx.give_items(COUNTERFEIT_ATELIA, 1);
                true
            }
            "33870-05.html" if cond == 7 => {
                ctx.set_cond(8, true);
                true
            }
            "33870-09.html" if cond == 16 => {
                ctx.take_items(COUNTERFEIT_ATELIA, 1);
                ctx.npc_cast(npc, player, ATELIA_ENERGY, 1);
                ctx.set_cond(17, true);
                true
            }
            "33978-07.html" if cond == 17 => {
                ctx.npc_cast(npc, player, FERINS_CURE, 1);
                ctx.set_cond(18, true);
                true
            }
            "33933-03.html" if cond == 18 => {
                ctx.set_cond(19, true);
                true
            }
            _ => false,
        };
        shown.then(|| event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let npc = ctx.npc_id;
        if ctx.is_completed() && (npc == NAVARI || npc == RAINA) {
            return Some(ctx.already_completed_html());
        }
        if ctx.is_created() && npc == NAVARI {
            return Some("33931-01.htm".to_string());
        }
        if !ctx.is_started() {
            return Some(ctx.no_quest_html());
        }
        let page = match (npc, ctx.cond()) {
            (NAVARI, 1) => "33931-06.html",
            (ZEPHYRA, 1) => "33978-01.html",
            (ZEPHYRA, 2) => "33978-04.html",
            (ZEPHYRA, 17) => "33978-05.html",
            (ZEPHYRA, 18) => "33978-08.html",
            (MOMET, 2) => "33998-01.html",
            (MOMET, 3) => "33998-05.html",
            (BLACK_MARKETEER_MAMMON, 3) => "31092-01.html",
            (BLACK_MARKETEER_MAMMON, 4) => "31092-04.html",
            (BLACK_MARKETEER_MAMMON, 5) if ctx.is_memo_state(1) => "31092-06.html",
            (BLACK_MARKETEER_MAMMON, 5) => "31092-05.html",
            (BLACK_MARKETEER_MAMMON, 6) => "31092-08.html",
            (BLACKSMITH_OF_MAMMON, 6) => "31126-01.html",
            (BLACKSMITH_OF_MAMMON, 7) => "31126-09.html",
            (HARDIN, 7) => "33870-01.html",
            (HARDIN, 8) => "33870-06.html",
            (HARDIN, 9..=15) => "33870-11.html",
            (HARDIN, 16) => "33870-07.html",
            (HARDIN, 17) => "33870-10.html",
            (KARLA, 18) => return Some(named(ctx, "33933-01.html")),
            (KARLA, 19) => "33933-04.html",
            (RAINA, 19) => return Some(named(ctx, "33491-01.html")),
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.is_cond(4)
            && ctx.give_item_randomly(DARK_FRAGMENT, 1, DARK_FRAGMENT_COUNT, DROP_CHANCE, true)
        {
            ctx.set_cond(5, false);
        }
    }

    fn on_level_changed(&self, ctx: &mut QuestCtx, old_level: i32, new_level: i32) {
        if old_level < new_level {
            self.letter(ctx);
        }
    }

    fn on_login(&self, ctx: &mut QuestCtx) {
        self.letter(ctx);
    }

    fn on_tutorial_mark(&self, ctx: &mut QuestCtx, mark_id: i32) {
        if mark_id == self.id() && self.may_start(ctx) {
            ctx.tutorial_show_html_file("popup.html");
        }
    }
}
