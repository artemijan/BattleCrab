//! Legendary Tales (254) — port of
//! `dist/game/data/scripts/quests/Q00254_LegendaryTales/`: Gilmore wants a
//! Large Dragon Skull from each of the seven dragons of the Dragon Valley
//! from 80 on, and pays a Vesper weapon of the player's choice. F176: the
//! start button checks nothing; the port checks level and state. F202: a
//! dragon's death gave a skull to every party member on the quest wherever
//! they stood; the port gives it to those in party range. Round 9: the
//! buttons, the Vesper reward's included, are answered only at Gilmore.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00254_LegendaryTales";

const GILMORE: i32 = 30754;
/// The seven dragons, in Java's `Bosses` order (each one's bit in `raids`),
/// with the page Gilmore shows once it is down and the one before.
const BOSSES: [(i32, &str, &str); 7] = [
    (25718, "30754-22.html", "30754-16.html"), // Emerald Horn
    (25719, "30754-23.html", "30754-17.html"), // Dust Rider
    (25720, "30754-24.html", "30754-18.html"), // Bleeding Fly
    (25721, "30754-25.html", "30754-19.html"), // Black Dagger Wing
    (25722, "30754-26.html", "30754-16.html"), // Shadow Summoner
    (25723, "30754-27.html", "30754-17.html"), // Spike Slasher
    (25724, "30754-28.html", "30754-18.html"), // Muscle Bomber
];
const MONSTERS: [i32; 7] = [25718, 25719, 25720, 25721, 25722, 25723, 25724];
/// The Vesper weapons the reward page offers.
const VESPERS: [i32; 11] = [
    13457, 13458, 13459, 13460, 13461, 13462, 13463, 13464, 13465, 13466, 13467,
];
const LARGE_DRAGON_SKULL: i32 = 17249;
const MIN_LEVEL: i32 = 80;
const SKULLS: i64 = 7;

fn mask(boss: i32) -> i32 {
    BOSSES
        .iter()
        .position(|&(id, ..)| id == boss)
        .map_or(0, |bit| 1 << bit)
}

fn killed(ctx: &QuestCtx, boss: i32) -> bool {
    let bit = mask(boss);
    ctx.get_int("raids") & bit == bit
}

pub struct Q00254LegendaryTales;

impl QuestScript for Q00254LegendaryTales {
    fn id(&self) -> i32 {
        254
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00254_LegendaryTales"
    }
    fn start_npcs(&self) -> &[i32] {
        &[GILMORE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[GILMORE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[LARGE_DRAGON_SKULL]
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            if ctx.player_level() < MIN_LEVEL {
                "30754-00.htm"
            } else {
                "30754-01.htm"
            }
        } else if ctx.is_completed() {
            "30754-29.html"
        } else {
            let count = ctx.quest_items_count(LARGE_DRAGON_SKULL);
            match ctx.cond() {
                1 if count > 0 => "30754-14.htm",
                1 => "30754-06.html",
                2 if count < SKULLS => "30754-12.htm",
                2 => "30754-07.html",
                _ => return Some(ctx.no_quest_html()),
            }
        };
        Some(page.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        if ctx.npc_id != GILMORE {
            return None;
        }
        match event {
            "30754-05.html" => {
                if !ctx.is_created() || ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_html());
                }
                ctx.start_quest();
                return Some(event.to_string());
            }
            "30754-02.html" | "30754-03.html" | "30754-04.htm" | "30754-08.html"
            | "30754-15.html" | "30754-20.html" | "30754-21.html" => {
                return Some(event.to_string());
            }
            _ => {}
        }
        let Ok(id) = event.parse::<i32>() else {
            return Some(ctx.no_quest_html());
        };
        if let Some(&(boss, down, not_yet)) = BOSSES.iter().find(|(b, ..)| *b == id) {
            return Some(if killed(ctx, boss) { down } else { not_yet }.to_string());
        }
        if VESPERS.contains(&id)
            && ctx.is_cond(2)
            && ctx.quest_items_count(LARGE_DRAGON_SKULL) >= SKULLS
        {
            ctx.reward_items(id, 1);
            ctx.exit_quest(false, true);
            return Some("30754-09.html".to_string());
        }
        Some(ctx.no_quest_html())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let (npc, boss) = (ctx.npc, ctx.npc_id);
        let range = f64::from(ctx.world.cfg.character.alt_party_range);
        for member in ctx.players_for_each(true, false) {
            ctx.retarget(member);
            if !ctx.has_qs()
                || !ctx.is_cond(1)
                || killed(ctx, boss)
                || !crate::game_loop::space::distance::within_3d(ctx.world, member, npc, range)
            {
                continue;
            }
            let raids = ctx.get_int("raids") | mask(boss);
            ctx.set_var("raids", raids.to_string());
            ctx.give_items(LARGE_DRAGON_SKULL, 1);
            if ctx.quest_items_count(LARGE_DRAGON_SKULL) < SKULLS {
                ctx.play_sound(quest_sounds::ITEMGET);
            } else {
                ctx.set_cond(2, true);
            }
        }
    }
}
