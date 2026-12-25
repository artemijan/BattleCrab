//! Wings of Sand (455) — port of
//! `dist/game/data/scripts/quests/Q00455_WingsOfSand/`: the Separated
//! Souls' daily from 80. A dragon of the Dragon Valley may leave a Large
//! Baby Dragon for each party member in range; one or two of them buy as
//! many rolls on the reward table. F176: the start button answered from any
//! state; the port starts only a new quest. F202: the baby dragons dropped
//! for anyone who held the quest in any state, finished ones included,
//! moving their cond; the port gives them only while the quest runs.
//! Round 9: the pages are answered only at a Separated Soul, and the
//! party range is measured flat and from both edges, as Java's
//! `checkIfInRange(.., false)`.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use data::model::quest::state;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00455_WingsOfSand";

const SEPARATED_SOULS: [i32; 8] = [32864, 32865, 32866, 32867, 32868, 32869, 32870, 32891];
const MONSTERS: [i32; 7] = [
    25718, // Emerald Horn
    25719, // Dust Rider
    25720, // Bleeding Fly
    25721, // Black Dagger Wing
    25722, // Shadow Summoner
    25723, // Spike Slasher
    25724, // Muscle Bomber
];
const LARGE_BABY_DRAGON: i32 = 17250;
const ARMOR_PARTS: [i32; 17] = [
    15660, 15661, 15662, 15663, 15664, 15665, 15666, 15667, 15668, 15669, 15670, 15671, 15672,
    15673, 15674, 15675, 15691,
];
const MIN_LEVEL: i32 = 80;
const CHANCE: i32 = 350;

/// `getRandom(min, max)`, both ends included.
fn between(ctx: &QuestCtx, min: i32, max: i32) -> i32 {
    min + ctx.roll(max - min + 1)
}

/// One roll on the reward table per baby dragon, then the day is done.
fn reward(ctx: &mut QuestCtx) {
    for _ in 1..ctx.cond() {
        let chance = ctx.roll(1000);
        let parts = i64::from(between(ctx, 1, 2));
        let (item, count) = match chance {
            c if c < 50 => (between(ctx, 15815, 15825), 1), // weapon recipes
            c if c < 100 => (between(ctx, 15792, 15808), parts), // armor recipes
            c if c < 150 => (between(ctx, 15809, 15811), parts), // jewelry recipes
            c if c < 250 => (
                ARMOR_PARTS[ctx.roll(ARMOR_PARTS.len() as i32) as usize],
                parts,
            ),
            c if c < 500 => (between(ctx, 15634, 15644), parts), // weapon parts
            c if c < 750 => (between(ctx, 15769, 15771), parts), // jewelry parts
            c if c < 900 => (between(ctx, 9552, 9557), 1),       // crystals
            c if c < 970 => (6578, 1), // Blessed Scroll: Enchant Armor (S)
            _ => (6577, 1),            // Blessed Scroll: Enchant Weapon (S)
        };
        ctx.give_items(item, count);
    }
    ctx.exit_quest_type(QuestType::Daily, true);
}

pub struct Q00455WingsOfSand;

impl QuestScript for Q00455WingsOfSand {
    fn id(&self) -> i32 {
        455
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00455_WingsOfSand"
    }
    fn start_npcs(&self) -> &[i32] {
        &SEPARATED_SOULS
    }
    fn talk_npcs(&self) -> &[i32] {
        &SEPARATED_SOULS
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[LARGE_BABY_DRAGON]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() || !SEPARATED_SOULS.contains(&ctx.npc_id) || ctx.player_level() < MIN_LEVEL
        {
            return None;
        }
        match event {
            "32864-02.htm" | "32864-03.htm" | "32864-04.htm" => {}
            "32864-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows.
                if ctx.is_created() {
                    ctx.start_quest();
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some("32864-08.html".to_string());
            }
            ctx.set_state(state::CREATED);
        }
        let page = if ctx.is_created() {
            (ctx.player_level() >= MIN_LEVEL).then_some("32864-01.htm")
        } else {
            match ctx.cond() {
                1 => Some("32864-06.html"),
                2 | 3 => {
                    reward(ctx);
                    Some("32864-07.html")
                }
                _ => None,
            }
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        // `checkIfInRange(range, npc, player, false)`: flat, and widened by
        // both collision radii.
        fn radius(world: &crate::game_loop::world::World, oid: i32) -> f64 {
            world
                .objects
                .get_component::<data::model::components::space::Collision>(&oid)
                .map_or(0.0, |c| c.radius)
        }
        let npc = ctx.npc;
        let range = f64::from(ctx.world.cfg.character.alt_party_range) + radius(ctx.world, npc);
        for member in ctx.players_for_each(true, false) {
            ctx.retarget(member);
            let reach = range + radius(ctx.world, member);
            if !ctx.has_qs()
                || !ctx.is_started()
                || !crate::game_loop::space::distance::within_2d(ctx.world, member, npc, reach)
                || ctx.roll(1000) >= CHANCE
            {
                continue;
            }
            ctx.give_items(LARGE_BABY_DRAGON, 1);
            ctx.play_sound(quest_sounds::ITEMGET);
            match ctx.quest_items_count(LARGE_BABY_DRAGON) {
                1 => ctx.set_cond(2, true),
                2 => ctx.set_cond(3, true),
                _ => {}
            }
        }
    }
}
