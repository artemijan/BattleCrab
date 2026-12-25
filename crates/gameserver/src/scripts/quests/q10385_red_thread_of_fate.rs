//! Red Thread of Fate (10385) — port of
//! `dist/game/data/scripts/quests/Q10385_RedThreadOfFate/`: Raina's errand
//! that opens the subclasses. A letter leads through Heine, the Garden of Eva
//! and the Forge of the Gods; five gifts are laid down at five places of the
//! past, and the Mother Tree shows the player Talking Island as it was
//! ([`crate::scripts::instances::talking_island_past`]).
//!
//! F176 on the start button. F246: the five places had no quest button on
//! their pages, so nothing said what to do there, and whoever left the past
//! had no way back in and could not finish; they answer the player at once.
//! The Brightest Light is spent at Shilen's altar, so a player who lost to the
//! messenger, or met a restart, had nothing to call him with; the altar calls
//! him again. The film's end was a plain event that closed whatever instance
//! the button's NPC stood in.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::instances::talking_island_past;
use crate::scripts::quests::q10751_winds_of_fate_encounters::TOP_CENTER;

pub const QUEST_NAME: &str = "Q10385_RedThreadOfFate";

const RAINA: i32 = 33491;
const MORELYN: i32 = 30925;
const LANYA: i32 = 33783;
const LADY_OF_THE_LAKE: i32 = 31745;
const NERUPA: i32 = 30370;
const ENFEUX: i32 = 31519;
const INNOCENTIN: i32 = 31328;
const VULCAN: i32 = 31539;
const MIXING_URN: i32 = 31149;
const WESLEY: i32 = 30166;
const HEINE_WATER_SOURCE: i32 = 33784;
const ALTAR_OF_SHILEN: i32 = 33785;
const MOTHER_TREE: i32 = 33786;
const PAAGRIO_TEMPLE: i32 = 33787;
const DESERTED_DWARVEN_HOUSE: i32 = 33788;
const CAVE_OF_SOULS: i32 = 33789;
const DARIN: i32 = 33748;
const ROXXY: i32 = 33749;
const BIOTIN: i32 = 30031;
const INVISIBLE_ANGHEL_WATERFALL_NPC: i32 = 19544;
const SHILEN_MESSENGER: i32 = 27492;
/// The places of the past.
const PLACES: [i32; 5] = [
    ALTAR_OF_SHILEN,
    MOTHER_TREE,
    PAAGRIO_TEMPLE,
    DESERTED_DWARVEN_HOUSE,
    CAVE_OF_SOULS,
];

const MYSTERIOUS_LETTER: i32 = 36072;
const WATER_FROM_THE_GARDEN_OF_EVA: i32 = 36066;
const CLEAREST_WATER: i32 = 36067;
const BRIGHTEST_LIGHT: i32 = 36068;
const PUREST_SOUL: i32 = 36069;
const FIERCEST_FLAME: i32 = 36070;
const FONDEST_HEART: i32 = 36071;
const SOE_VALLEY_OF_SAINTS: i32 = 39514;
const SOE_FORGE_OF_THE_GODS: i32 = 39515;
const SOE_IVORY_TOWER: i32 = 39516;
const SOE_DWARVEN_VILLAGE: i32 = 40309;
const VULCAN_TRUE_GOLD: i32 = 36113;
const VULCAN_PURE_SILVER: i32 = 36114;
const VULCAN_BLOOD_FIRE: i32 = 36115;
const DIMENSIONAL_DIAMOND: i32 = 7562;

const LANYA_AT: (i32, i32, i32) = (80_732, 254_670, -10_360);
const LADY_AT: (i32, i32, i32) = (143_218, 43_916, -3024);
const ANGHEL_WATERFALL: (i32, i32, i32) = (172_458, 90_314, -1984);
const VULCAN_AT: (i32, i32, i32) = (180_162, -111_760, -5824);
const MESSENGER_AT: (i32, i32, i32, i32) = (28_767, 11_030, -4232, 0);

/// Each gift's skill, where it is laid down, and at which step.
const GIFTS: [(i32, i32, i32); 5] = [
    (DESERTED_DWARVEN_HOUSE, 9583, 14),
    (PAAGRIO_TEMPLE, 9582, 15),
    (ALTAR_OF_SHILEN, 9580, 16),
    (CAVE_OF_SOULS, 9581, 17),
    (MOTHER_TREE, 9579, 18),
];
const SUB_PRESENTATION: i32 = 18177;

const MIN_LEVEL: i32 = 85;
const ERTHEIA: i32 = 6;
const SOCIAL_BOW: i32 = 7;
const ROXXY_VAR: &str = "roxxy_npc_check";
const DARIN_VAR: &str = "darin_npc_check";
/// `Movie.SC_SUB_QUEST`, and how long it runs.
const SC_SUB_QUEST: i32 = 75;
const FILM_MS: u64 = 35_000;

const READ_THE_MYSTERIOUS_LETTER: i32 = 1802523;
const I_DIDNT_GET_TO_PUT_IN_ONE_WORD: i32 = 18556;
const SCROLL_TO_THE_VALLEY_OF_SAINTS: i32 = 1802602;
const SCROLL_TO_THE_FORGE_OF_THE_GODS: i32 = 1802603;
const SCROLL_TO_IVORY_TOWER: i32 = 1802604;
const SPEAK_WITH_ROXXY: i32 = 1802018;
const SPEAK_WITH_DARIN: i32 = 1802017;
const GO_OUTSIDE_THE_TEMPLE: i32 = 1802019;
const YOU_CAN_NOW_ACCESS_A_SUBCLASS: i32 = 1802582;
const USE_THE_FONDEST_HEART: i32 = 1802526;
const USE_THE_FIERCEST_FLAME: i32 = 1802527;
const USE_THE_BRIGHTEST_LIGHT: i32 = 1802528;
const USE_THE_PUREST_SOUL: i32 = 1802529;
const USE_THE_CLEAREST_WATER: i32 = 1802530;
const YOU_HAVE_REACHED_ANGHEL_WATERFALL: i32 = 1802525;
const YOU_MUST_DEFEAT_SHILENS_MESSENGER: i32 = 18564;
const HOW_DARE_YOU_DESECRATE_THE_ALTAR: i32 = 18563;

pub struct Q10385RedThreadOfFate;

fn banner(ctx: &QuestCtx, line: i32) {
    ctx.send_screen_message_npc_string(line, TOP_CENTER, 5000);
}

fn go(ctx: &mut QuestCtx, (x, y, z): (i32, i32, i32)) {
    ctx.teleport_to(x, y, z);
}

/// Shilen's Messenger comes up at the altar, unless one is there.
fn call_messenger(ctx: &mut QuestCtx) {
    if !ctx.npcs_near(SHILEN_MESSENGER, 2000).is_empty() {
        return;
    }
    banner(ctx, YOU_MUST_DEFEAT_SHILENS_MESSENGER);
    if let Some(messenger) = ctx.add_spawn(SHILEN_MESSENGER, MESSENGER_AT, false, 0, 0) {
        ctx.npc_say_of(messenger, HOW_DARE_YOU_DESECRATE_THE_ALTAR);
        let player = ctx.player;
        ctx.npc_attack_player_desire(messenger, player);
    }
}

/// What a place of the past has to say at this step.
fn at_place(ctx: &mut QuestCtx) -> Option<&'static str> {
    let (hint, page) = match (ctx.npc_id, ctx.cond()) {
        (DESERTED_DWARVEN_HOUSE, 14) => (USE_THE_FONDEST_HEART, "33788-01.html"),
        (PAAGRIO_TEMPLE, 15) => (USE_THE_FIERCEST_FLAME, "33787-01.html"),
        (ALTAR_OF_SHILEN, 16) if ctx.quest_items_count(BRIGHTEST_LIGHT) == 0 => {
            // F246: the light is spent.
            call_messenger(ctx);
            return None;
        }
        (ALTAR_OF_SHILEN, 16) => (USE_THE_BRIGHTEST_LIGHT, "33785-01.html"),
        (CAVE_OF_SOULS, 17) => (USE_THE_PUREST_SOUL, "33789-01.html"),
        (MOTHER_TREE, 18) => (USE_THE_CLEAREST_WATER, "33786-01.html"),
        (MOTHER_TREE, 19..=21) => {
            ctx.enter_instance(talking_island_past::TEMPLATE_ID);
            return None;
        }
        _ => return None,
    };
    banner(ctx, hint);
    Some(page)
}

/// Whether [`at_place`] has anything for the player.
fn awaited(ctx: &QuestCtx) -> bool {
    let cond = ctx.cond();
    ctx.is_started()
        && (GIFTS.iter().any(|g| g.0 == ctx.npc_id && g.2 == cond)
            || ctx.npc_id == MOTHER_TREE && (19..=21).contains(&cond))
}

impl QuestScript for Q10385RedThreadOfFate {
    fn id(&self) -> i32 {
        10385
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10385_RedThreadOfFate"
    }
    fn start_npcs(&self) -> &[i32] {
        &[RAINA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[
            RAINA,
            MORELYN,
            LANYA,
            LADY_OF_THE_LAKE,
            NERUPA,
            ENFEUX,
            INNOCENTIN,
            VULCAN,
            MIXING_URN,
            WESLEY,
            HEINE_WATER_SOURCE,
            ALTAR_OF_SHILEN,
            MOTHER_TREE,
            PAAGRIO_TEMPLE,
            DESERTED_DWARVEN_HOUSE,
            CAVE_OF_SOULS,
            DARIN,
            ROXXY,
            BIOTIN,
        ]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &PLACES
    }
    fn skill_see_npcs(&self) -> &[i32] {
        &PLACES
    }
    fn kill_npcs(&self) -> &[i32] {
        &[SHILEN_MESSENGER]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[INVISIBLE_ANGHEL_WATERFALL_NPC]
    }
    fn quest_items(&self) -> &[i32] {
        &[
            MYSTERIOUS_LETTER,
            WATER_FROM_THE_GARDEN_OF_EVA,
            CLEAREST_WATER,
            BRIGHTEST_LIGHT,
            PUREST_SOUL,
            FIERCEST_FLAME,
            FONDEST_HEART,
            VULCAN_TRUE_GOLD,
            VULCAN_PURE_SILVER,
            VULCAN_BLOOD_FIRE,
            SOE_VALLEY_OF_SAINTS,
            SOE_FORGE_OF_THE_GODS,
            SOE_IVORY_TOWER,
            SOE_DWARVEN_VILLAGE,
        ]
    }
    fn handles_global_events(&self) -> bool {
        true
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL || !ctx.is_in_category("SIXTH_CLASS_GROUP") {
            return Some("33491-08.htm".to_string());
        }
        (ctx.player_race() == ERTHEIA).then(|| "33491-09.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let cond = ctx.cond();
        let shown = match event {
            "33491-02.htm" | "31745-03.html" | "31745-04.html" | "31745-05.html"
            | "30370-02.html" | "30370-03.html" | "31539-02.html" | "31539-03.html"
            | "30166-02.html" | "31539-07.html" | "31539-08.html" | "33748-02.html"
            | "30031-02.html" | "33751-01.html" | "33751-02.html" => true,
            "33491-03.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.set_cond(2, false);
                    ctx.set_cond(1, false);
                    ctx.give_items(MYSTERIOUS_LETTER, 1);
                }
                // `setCond(2)` and back: the arrow over Morelyn.
                banner(ctx, READ_THE_MYSTERIOUS_LETTER);
                true
            }
            "30925-02.html" if cond == 1 => {
                ctx.set_cond(2, true);
                true
            }
            "33783-02.html" if cond == 2 => {
                ctx.set_cond(3, true);
                ctx.npc_say(I_DIDNT_GET_TO_PUT_IN_ONE_WORD);
                true
            }
            "31745-02.html" if cond == 6 => {
                if ctx.is_memo_state(0) {
                    ctx.set_memo_state(1);
                    ctx.take_items(WATER_FROM_THE_GARDEN_OF_EVA, -1);
                }
                true
            }
            "31745-06.html" if cond == 6 || cond == 7 => {
                if cond == 6 {
                    ctx.set_cond(7, true);
                    ctx.give_items(CLEAREST_WATER, 1);
                }
                go(ctx, ANGHEL_WATERFALL);
                cond == 6
            }
            "30370-04.html" if cond == 7 => {
                ctx.set_cond(8, true);
                ctx.give_items(BRIGHTEST_LIGHT, 1);
                ctx.give_items(SOE_VALLEY_OF_SAINTS, 1);
                banner(ctx, SCROLL_TO_THE_VALLEY_OF_SAINTS);
                true
            }
            "31519-02.html" if cond == 8 => {
                ctx.set_cond(9, true);
                ctx.give_items(PUREST_SOUL, 1);
                true
            }
            "31328-02.html" if cond == 9 => {
                ctx.set_cond(10, true);
                ctx.give_items(SOE_FORGE_OF_THE_GODS, 1);
                banner(ctx, SCROLL_TO_THE_FORGE_OF_THE_GODS);
                true
            }
            "31539-04.html" if cond == 10 => {
                ctx.set_cond(11, true);
                for item in [
                    VULCAN_TRUE_GOLD,
                    VULCAN_PURE_SILVER,
                    VULCAN_BLOOD_FIRE,
                    SOE_IVORY_TOWER,
                ] {
                    ctx.give_items(item, 1);
                }
                banner(ctx, SCROLL_TO_IVORY_TOWER);
                true
            }
            "31149-02.html" if cond == 11 => {
                ctx.set_cond(12, true);
                for item in [VULCAN_TRUE_GOLD, VULCAN_PURE_SILVER, VULCAN_BLOOD_FIRE] {
                    ctx.take_items(item, 1);
                }
                true
            }
            "30166-03.html" if cond == 12 || cond == 13 => {
                if cond == 12 {
                    ctx.set_cond(13, true);
                }
                go(ctx, VULCAN_AT);
                cond == 12
            }
            "31539-09.html" if cond == 13 => {
                ctx.set_cond(14, true);
                ctx.give_items(FIERCEST_FLAME, 1);
                ctx.give_items(FONDEST_HEART, 1);
                ctx.give_items(SOE_DWARVEN_VILLAGE, 1);
                true
            }
            "33748-03.html" if cond == 19 => {
                if ctx.get_var(ROXXY_VAR).is_some() {
                    ctx.set_cond(20, true);
                } else {
                    banner(ctx, SPEAK_WITH_ROXXY);
                    ctx.set_var(DARIN_VAR, "1");
                }
                true
            }
            "33749-02.html" if cond == 19 => {
                if ctx.get_var(DARIN_VAR).is_some() {
                    ctx.set_cond(20, true);
                    true
                } else {
                    banner(ctx, SPEAK_WITH_DARIN);
                    ctx.set_var(ROXXY_VAR, "1");
                    return Some("33749-03.html".to_string());
                }
            }
            "30031-03.html" if cond == 20 => {
                ctx.set_cond(21, true);
                // The past waits for one who has not met the knight.
                ctx.set_memo_state(1);
                banner(ctx, GO_OUTSIDE_THE_TEMPLE);
                true
            }
            "33491-06.html" if cond == 22 => {
                banner(ctx, YOU_CAN_NOW_ACCESS_A_SUBCLASS);
                let player = ctx.player;
                ctx.cast_visual_at(player, player, SUB_PRESENTATION, 1, 0, 0);
                ctx.give_items(DIMENSIONAL_DIAMOND, 40);
                ctx.exit_quest(false, true);
                true
            }
            "teleportLanya" if cond == 4 || cond == 5 => {
                if cond == 4 {
                    ctx.set_cond(5, true);
                }
                go(ctx, LANYA_AT);
                false
            }
            "teleportLady" if cond == 5 || cond == 6 => {
                if cond == 5 {
                    ctx.set_cond(6, true);
                    ctx.give_items(WATER_FROM_THE_GARDEN_OF_EVA, 1);
                }
                go(ctx, LADY_AT);
                false
            }
            "movieQuest" if cond == 21 => {
                let player = ctx.player;
                ctx.play_movie(player, SC_SUB_QUEST);
                ctx.add_timer("movie_end", FILM_MS, 0, player);
                ctx.set_cond(22, true);
                false
            }
            _ => false,
        };
        shown.then(|| event.to_string())
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let world = ctx.player_instance();
        if event == "movie_end" && ctx.instance_template(world) == talking_island_past::TEMPLATE_ID
        {
            ctx.finish_instance(world, 0);
        }
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if awaited(ctx) {
            return at_place(ctx).map(str::to_string);
        }
        ctx.show_npc_chat_window();
        None
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let npc = ctx.npc_id;
        if ctx.is_completed() {
            let page = (npc == RAINA).then(|| "33491-07.html".to_string());
            return Some(page.unwrap_or_else(|| ctx.no_quest_html()));
        }
        if ctx.is_created() {
            let page = (npc == RAINA).then(|| "33491-01.htm".to_string());
            return Some(page.unwrap_or_else(|| ctx.no_quest_html()));
        }
        if awaited(ctx) {
            return at_place(ctx).map(str::to_string);
        }
        let page = match (npc, ctx.cond()) {
            (RAINA, 1) => "33491-04.html",
            (RAINA, 22) => "33491-05.html",
            (MORELYN, 1) => "30925-01.html",
            (MORELYN, 2) => "30925-03.html",
            (LANYA, 2) => "33783-01.html",
            (LANYA, 3) => "33783-03.html",
            (LANYA, 4 | 5) => "33783-04.html",
            (HEINE_WATER_SOURCE, 5 | 6) => "33784-01.html",
            (LADY_OF_THE_LAKE, 6) => "31745-01.html",
            (LADY_OF_THE_LAKE, 7) => "31745-05.html",
            (NERUPA, 7) => "30370-01.html",
            (NERUPA, 8) => "30370-05.html",
            (ENFEUX, 8) => "31519-01.html",
            (ENFEUX, 9) => "31519-03.html",
            (INNOCENTIN, 9) => "31328-01.html",
            (INNOCENTIN, 10) => "31328-03.html",
            (VULCAN, 10) => "31539-01.html",
            (VULCAN, 11) => "31539-05.html",
            (VULCAN, 13) => "31539-06.html",
            (VULCAN, 14) => "31539-10.html",
            (MIXING_URN, 11) => "31149-01.html",
            (MIXING_URN, 12) => "31149-03.html",
            (WESLEY, 12) => "30166-01.html",
            (WESLEY, 13) => "30166-02.html",
            (DARIN, 19) if ctx.get_var(DARIN_VAR).is_some() => "33748-03.html",
            (DARIN, 19) => "33748-01.html",
            (DARIN, 20) => "33748-04.html",
            (ROXXY, 19) if ctx.get_var(ROXXY_VAR).is_some() => "33749-03.html",
            (ROXXY, 19) => "33749-01.html",
            (ROXXY, 20) => "33749-04.html",
            (BIOTIN, 20) => "30031-01.html",
            (BIOTIN, 21) => "30031-04.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    /// A bow before Lanya.
    fn on_social_action(&self, ctx: &mut QuestCtx, action_id: i32) {
        if action_id != SOCIAL_BOW || !ctx.is_cond(3) || ctx.player_target_npc_id() != LANYA {
            return;
        }
        let Some(lanya) = ctx.player_target() else {
            return;
        };
        if crate::game_loop::space::distance::within_3d(ctx.world, lanya, ctx.player, 120.0) {
            ctx.set_cond(4, true);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.is_cond(16) {
            ctx.set_cond(17, true);
        }
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, creature: i32) {
        if creature == ctx.player && ctx.is_cond(7) {
            banner(ctx, YOU_HAVE_REACHED_ANGHEL_WATERFALL);
        }
    }

    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, _level: i32, targets: &[i32]) {
        let cond = ctx.cond();
        if !ctx.is_started()
            || !targets.contains(&ctx.npc)
            || !GIFTS.contains(&(ctx.npc_id, skill_id, cond))
        {
            return;
        }
        if ctx.npc_id == ALTAR_OF_SHILEN {
            call_messenger(ctx);
            return;
        }
        ctx.set_cond(cond + 1, true);
        if ctx.npc_id == MOTHER_TREE {
            ctx.enter_instance(talking_island_past::TEMPLATE_ID);
        }
    }
}
