//! Noblesse Soul Testing (10369) — port of
//! `dist/game/data/scripts/quests/Q10369_NoblesseSoulTesting/`: the noblesse's
//! trial on a subclass, from Cerenas' dream to Eva's Avatar: water, leather,
//! fire and a fossil for the spirit Lanya, and a seed of help planted, once,
//! from 75. F176 on the start button. Eva's Hidden Space is
//! [`crate::scripts::instances::evas_hidden_space`]. F237: at 75 itself the quest could be taken
//! but never moved on; the party's luck fell on members at another step.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

const CERENAS: i32 = 31281;
const ONE_WHO_EATS_PROPHECIES: i32 = 27482;
const EVAS_AVATAR: i32 = 33686;
const LANYA: i32 = 33696;
const HELPING_TREE_SUMMON_DEVICE: i32 = 19293;
const HELPING_TREE: i32 = 27486;
const INVISIBLE_NPC_NOBLE: i32 = 27484;
const INVISIBLE_NPC_NOBLE_2: i32 = 27487;
const FLAME_FLOWER: i32 = 33735;
const SUMMONING_STONE: i32 = 34912;
const NOVELLA_PROPHECY: i32 = 34886;
const EMPTY_HOT_SPRINGS_WATER_BOTTLE: i32 = 34887;
const HOT_SPRINGS_WATER_BOTTLE: i32 = 34888;
const DURABLE_LEATHER: i32 = 34889;
const TROWEL: i32 = 34890;
const FIRE_ENERGY: i32 = 34891;
const HARD_FOSSIL_CONTAINING_WATER_ENERGY: i32 = 34892;
const SACK_CONTAINING_INGREDIENTS: i32 = 34913;
const HELPING_SEED: i32 = 34961;
const ASHES_OF_REMNANTS: i32 = 34962;
const DIMENSIONAL_DIAMOND: i32 = 7562;
const STEEL_COIN: i32 = 37045;
const NOBLESSE_TIARA: i32 = 7694;
const SOE_HOT_SPRINGS: i32 = 34978;
const SOE_ADEN_CASTLE: i32 = 34981;
const SOE_RUNE_CASTLE: i32 = 34982;
const SOE_ISLE_OF_PRAYER: i32 = 34980;
const SOE_FORGE_OF_GODS: i32 = 34979;
const SOE_SECRET_ROOM: i32 = 39517;
const EMPTY_WATER_SKILL: (i32, i32) = (9443, 1);
const TROWEL_SKILL: (i32, i32) = (9442, 1);
const HELPING_SEED_SKILL: (i32, i32) = (9444, 1);
const NOBLESSE_PRESENTATION: (i32, i32) = (18176, 1);
const HOT_SPRINGS: [i32; 4] = [21320, 21322, 21323, 21314];
const MIN_LEVEL: i32 = 75;
const MOVIE_SC_NOBLE_OPENING: i32 = 99;
const MOVIE_SC_NOBLE_ENDING: i32 = 100;
const CONGRATULATIONS_YOU_ARE_NOW_A_NOBLESSE: i32 = 1802581;
const OPEN_THE_ITEM_SCREEN_AND_DOUBLE_CLICK_THE_EMPTY_WATER_BOTTLE: i32 = 574905;
const IF_YOU_DOUBLE_CLICK_THE_HELPING_SEED_ITEM_A_TREE_OF_HELPING_WILL_BE_PLANTED: i32 = 574908;
const IF_YOU_DOUBLE_CLICK_THE_EMPTY_BOTTLE_IT_WILL_BECOME_FULL_OF_WATER: i32 = 574906;
const CLICK_THE_FLAME_FLOWER_THEN_DOUBLE_CLICK_THE_TROWEL: i32 = 574907;
const CLICK_ON_THE_SUMMONING_STONE_TO_TALK_TO_LANYA_THE_WATER_SPIRIT: i32 = 1802584;

const BOTTLE_HINT: &str = "bottle_hint";
const HELPING_TREE_MS: u64 = 300_000;
/// The two places of the helping tree, and how near its device stands.
const TREES: [(i32, i32, i32, i32); 2] = [(148223, 14869, -1368, 23), (22036, -49785, -1296, 23)];
const TREE_RANGE: f64 = 2000.0;
fn can_progress(ctx: &QuestCtx) -> bool {
    ctx.has_qs() && ctx.is_started() && ctx.player_level() >= MIN_LEVEL && ctx.is_subclass_active()
}
fn call_lanya(ctx: &QuestCtx) {
    ctx.send_screen_message_npc_string(
        CLICK_ON_THE_SUMMONING_STONE_TO_TALK_TO_LANYA_THE_WATER_SPIRIT,
        2,
        5000,
    );
}
pub struct Q10369NoblesseSoulTesting;

impl QuestScript for Q10369NoblesseSoulTesting {
    fn id(&self) -> i32 {
        10369
    }

    fn name(&self) -> &'static str {
        "Q10369_NoblesseSoulTesting"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10369_NoblesseSoulTesting"
    }

    fn start_npcs(&self) -> &[i32] {
        &[CERENAS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[CERENAS, EVAS_AVATAR, LANYA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[
            ONE_WHO_EATS_PROPHECIES,
            21320,
            21322,
            21323,
            21314,
            22261,
            22262,
            22263,
            22264,
            22265,
            22266,
        ]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[FLAME_FLOWER, HELPING_TREE_SUMMON_DEVICE, HELPING_TREE]
    }

    fn spawn_npcs(&self) -> &[i32] {
        &[INVISIBLE_NPC_NOBLE_2, FLAME_FLOWER, LANYA, HELPING_TREE]
    }

    fn creature_see_npcs(&self) -> &[i32] {
        &[INVISIBLE_NPC_NOBLE]
    }

    fn skill_see_npcs(&self) -> &[i32] {
        &[
            INVISIBLE_NPC_NOBLE,
            FLAME_FLOWER,
            HELPING_TREE_SUMMON_DEVICE,
        ]
    }

    fn quest_items(&self) -> &[i32] {
        &[
            SUMMONING_STONE,
            NOVELLA_PROPHECY,
            EMPTY_HOT_SPRINGS_WATER_BOTTLE,
            HOT_SPRINGS_WATER_BOTTLE,
            DURABLE_LEATHER,
            TROWEL,
            FIRE_ENERGY,
            HARD_FOSSIL_CONTAINING_WATER_ENERGY,
            HELPING_SEED,
            ASHES_OF_REMNANTS,
            SOE_HOT_SPRINGS,
            SOE_ADEN_CASTLE,
            SOE_RUNE_CASTLE,
            SOE_ISLE_OF_PRAYER,
            SOE_FORGE_OF_GODS,
            SOE_SECRET_ROOM,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("31281-13.htm".to_string())
        } else if !ctx.is_subclass_active() {
            // `addCondIsSubClassActive("")`: an empty page, so the quest is
            // not listed for a main class and a click on it shows nothing.
            Some(String::new())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31281-02.htm" => {}
            "startQuest" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
                let player = ctx.player;
                ctx.play_movie(player, MOVIE_SC_NOBLE_OPENING);
                return None;
            }
            // Lanya's spare bottle, for one who lost it before filling it.
            // Java asks for cond 5, a step before the first bottle is handed
            // out, so the button could never give one; cond 6 is the step
            // the bottle belongs to.
            "bottle" => {
                if ctx.is_cond(6)
                    && can_progress(ctx)
                    && ctx.quest_items_count(EMPTY_HOT_SPRINGS_WATER_BOTTLE) == 0
                    && ctx.quest_items_count(HOT_SPRINGS_WATER_BOTTLE) == 0
                {
                    ctx.give_items(EMPTY_HOT_SPRINGS_WATER_BOTTLE, 1);
                    return None;
                }
                return Some("33696-01.html".to_string());
            }
            _ if !can_progress(ctx) => {
                return None;
            }
            "31281-04.html" | "33686-02.html" => {}
            "31281-05.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            "movieQuest" if ctx.is_cond(3) => {
                ctx.set_cond(4, true);
                let player = ctx.player;
                ctx.play_movie(player, MOVIE_SC_NOBLE_ENDING);
                return None;
            }
            "31281-09.html" if ctx.is_cond(4) && (ctx.quest_items_count(NOVELLA_PROPHECY) > 0) => {
                ctx.take_items(NOVELLA_PROPHECY, -1);
                ctx.set_cond(5, true);
            }
            "33686-03.html" if ctx.is_cond(5) => {
                ctx.give_items(EMPTY_HOT_SPRINGS_WATER_BOTTLE, 1);
                ctx.give_items(SOE_HOT_SPRINGS, 1);
                ctx.give_items(SUMMONING_STONE, 1);
                ctx.set_cond(6, true);
            }
            "33686-06.html" if ctx.is_cond(15) => {
                ctx.take_items(SACK_CONTAINING_INGREDIENTS, -1);
                ctx.take_items(SUMMONING_STONE, -1);
                ctx.give_items(HELPING_SEED, 1);
                let scroll = if ctx.roll(2) == 0 {
                    SOE_RUNE_CASTLE
                } else {
                    SOE_ADEN_CASTLE
                };
                ctx.give_items(scroll, 1);
                ctx.set_cond(16, true);
            }
            "33696-03.html" if ctx.is_cond(7) => {
                ctx.set_cond(8, true);
                ctx.take_items(HOT_SPRINGS_WATER_BOTTLE, -1);
                ctx.take_items(EMPTY_HOT_SPRINGS_WATER_BOTTLE, -1);
            }
            "33696-06.html" if ctx.is_cond(9) => {
                ctx.set_cond(10, true);
                ctx.take_items(DURABLE_LEATHER, -1);
                ctx.give_items(TROWEL, 1);
                ctx.give_items(SOE_FORGE_OF_GODS, 1);
            }
            "33696-09.html" if ctx.is_cond(11) => {
                ctx.set_cond(12, true);
                ctx.take_items(FIRE_ENERGY, -1);
                ctx.take_items(TROWEL, 1);
                ctx.give_items(SOE_ISLE_OF_PRAYER, 1);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() && ctx.npc_id == CERENAS {
            return Some("31281-12.html".to_string());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (CERENAS, _) if ctx.is_created() => "31281-01.htm",
            (_, _) if ctx.is_started() && !can_progress(ctx) => {
                return Some(ctx.no_quest_html());
            }
            (CERENAS, 1) if ctx.is_started() => "31281-03.html",
            (CERENAS, 2) if ctx.is_started() => "31281-06.html",
            (CERENAS, 3) if ctx.is_started() => "31281-07.html",
            (CERENAS, 4) if ctx.is_started() => "31281-08.html",
            (CERENAS, 5) if ctx.is_started() => "31281-10.html",
            (CERENAS, 14) if ctx.is_started() => {
                crate::scripts::instances::evas_hidden_space::enter(ctx);
                return None;
            }
            (CERENAS, 17) if ctx.is_started() => "31281-11.html",
            (EVAS_AVATAR, 5) if ctx.is_started() => "33686-01.html",
            (EVAS_AVATAR, 6) if ctx.is_started() => "33686-04.html",
            (EVAS_AVATAR, 15) if ctx.is_started() => "33686-05.html",
            (EVAS_AVATAR, 16) if ctx.is_started() => "33686-06.html",
            (EVAS_AVATAR, 18) if ctx.is_started() => {
                let player = ctx.player;
                ctx.npc_cast(
                    player,
                    player,
                    NOBLESSE_PRESENTATION.0,
                    NOBLESSE_PRESENTATION.1,
                );
                ctx.send_screen_message_npc_string(CONGRATULATIONS_YOU_ARE_NOW_A_NOBLESSE, 2, 5000);
                ctx.give_items(DIMENSIONAL_DIAMOND, 10);
                ctx.give_items(NOBLESSE_TIARA, 1);
                ctx.take_items(ASHES_OF_REMNANTS, -1);
                ctx.give_items(STEEL_COIN, 87);
                ctx.add_exp_and_sp(12_625_440, 0);
                ctx.exit_quest(false, true);
                // `player.setNobleLevel(1)`, after the exit and only once the
                // quest is really completed: the quest window's simulated
                // talk reaches this arm too, and its exit changes nothing.
                if ctx.is_completed() {
                    crate::game_loop::admin::hero::set_noble(ctx.world, player, true);
                }
                "33686-07.html"
            }
            (LANYA, 7) if ctx.is_started() => "33696-02.html",
            (LANYA, 8) if ctx.is_started() => "33696-04.html",
            (LANYA, 9) if ctx.is_started() => "33696-05.html",
            (LANYA, 10) if ctx.is_started() => "33696-07.html",
            (LANYA, 11) if ctx.is_started() => "33696-08.html",
            (LANYA, 12) if ctx.is_started() => "33696-10.html",
            (LANYA, 13) if ctx.is_started() => {
                ctx.set_cond(14, true);
                ctx.take_items(HARD_FOSSIL_CONTAINING_WATER_ENERGY, -1);
                ctx.give_items(SACK_CONTAINING_INGREDIENTS, 1);
                ctx.give_items(SOE_SECRET_ROOM, 1);
                "33696-11.html"
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let id = ctx.npc_id;
        let (step, item, needed) = if id == ONE_WHO_EATS_PROPHECIES {
            (2, NOVELLA_PROPHECY, 1)
        } else if HOT_SPRINGS.contains(&id) {
            (8, DURABLE_LEATHER, 10)
        } else {
            (12, HARD_FOSSIL_CONTAINING_WATER_ENERGY, 10)
        };
        if !ctx.retarget_random_party_member(step, 1) || !can_progress(ctx) {
            return;
        }
        ctx.give_items(item, 1);
        if ctx.quest_items_count(item) < needed {
            ctx.play_sound(quest_sounds::ITEMGET);
            return;
        }
        ctx.set_cond(step + 1, true);
        if step != 2 {
            call_lanya(ctx);
        }
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        if ctx.player == 0 || !ctx.has_qs() || !ctx.is_started() {
            return;
        }
        if ctx.is_cond(6) && !(ctx.quest_items_count(HOT_SPRINGS_WATER_BOTTLE) > 0) {
            ctx.send_screen_message_npc_string(
                OPEN_THE_ITEM_SCREEN_AND_DOUBLE_CLICK_THE_EMPTY_WATER_BOTTLE,
                2,
                5000,
            );
            ctx.start_quest_timer(BOTTLE_HINT, 5000);
        } else if ctx.is_cond(16) && (ctx.quest_items_count(HELPING_SEED) > 0) {
            ctx.send_screen_message_npc_string(
                IF_YOU_DOUBLE_CLICK_THE_HELPING_SEED_ITEM_A_TREE_OF_HELPING_WILL_BE_PLANTED,
                2,
                5000,
            );
        }
    }

    fn on_timer(&self, ctx: &mut QuestCtx, name: &str) {
        if name == BOTTLE_HINT {
            ctx.send_screen_message_npc_string(
                IF_YOU_DOUBLE_CLICK_THE_EMPTY_BOTTLE_IT_WILL_BECOME_FULL_OF_WATER,
                2,
                5000,
            );
        }
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        let summoner = ctx.npc_summoner(npc);
        match ctx.npc_id {
            INVISIBLE_NPC_NOBLE_2 if summoner != 0 => {
                ctx.retarget(summoner);
                if ctx.has_qs()
                    && ctx.is_cond(6)
                    && (ctx.quest_items_count(HOT_SPRINGS_WATER_BOTTLE) > 0)
                {
                    ctx.set_cond(7, true);
                }
            }
            LANYA if summoner != 0 => {
                ctx.retarget(summoner);
                if ctx.has_qs() && ctx.is_started() {
                    let name = ctx.player_name();
                    ctx.set_npc_title(npc, name);
                    ctx.npc_broadcast_info(npc);
                }
            }
            FLAME_FLOWER | HELPING_TREE => {
                ctx.npc_disable_core_ai(npc);
                ctx.npc_set_undying(npc, true);
            }
            _ => {}
        }
    }

    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, _skill_level: i32, targets: &[i32]) {
        if !ctx.has_qs() {
            return;
        }
        let npc = ctx.npc;
        match ctx.npc_id {
            INVISIBLE_NPC_NOBLE if skill_id == EMPTY_WATER_SKILL.0 && ctx.is_cond(6) => {
                ctx.set_cond(7, true);
                call_lanya(ctx);
            }
            FLAME_FLOWER
                if skill_id == TROWEL_SKILL.0 && targets.contains(&npc) && ctx.is_cond(10) =>
            {
                ctx.give_items(FIRE_ENERGY, 1);
                if ctx.quest_items_count(FIRE_ENERGY) >= 5 {
                    ctx.set_cond(11, true);
                    call_lanya(ctx);
                } else {
                    ctx.play_sound(quest_sounds::ITEMGET);
                }
                let player = ctx.player;
                ctx.npc_do_die(npc, player);
            }
            HELPING_TREE_SUMMON_DEVICE
                if skill_id == HELPING_SEED_SKILL.0
                    && targets.contains(&npc)
                    && ctx.is_cond(16) =>
            {
                ctx.set_cond(17, true);
                ctx.give_items(ASHES_OF_REMNANTS, 1);
                let Some((x, y, ..)) = ctx.npc_location(npc) else {
                    return;
                };
                let near = |tree: &&(i32, i32, i32, i32)| {
                    f64::from(x - tree.0).hypot(f64::from(y - tree.1)) <= TREE_RANGE
                };
                if let Some(&tree) = TREES.iter().find(near) {
                    ctx.add_spawn(HELPING_TREE, tree, false, HELPING_TREE_MS, 0);
                }
            }
            _ => {}
        }
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.has_qs() && ctx.is_cond(10) {
            ctx.send_screen_message_npc_string(
                CLICK_THE_FLAME_FLOWER_THEN_DOUBLE_CLICK_THE_TROWEL,
                2,
                5000,
            );
        }
        None
    }
}
