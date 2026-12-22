//! Celestiel — port of `ai/areas/EnchantedValley/Celestiel`: teleports the
//! Mother Tree Guardians' friends (faction level 2) across the Enchanted
//! Valley.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const CELESTIEL: i32 = 34234;
const SOUTH: (i32, i32, i32) = (110815, 59655, -3720);
const NORTH: (i32, i32, i32) = (124040, 43970, -3720);
const VOICES: [&str; 2] = [
    "Npcdialog1.selestiel_faction_1",
    "Npcdialog1.selestiel_faction_2",
];

pub struct Celestiel;

impl QuestScript for Celestiel {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "Celestiel"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/EnchantedValley/Celestiel"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[CELESTIEL]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[CELESTIEL]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let voice = VOICES[ctx.roll(2) as usize];
        ctx.play_voice(voice);
        Some("34234.html".into())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let (x, y, z) = match event {
            "34234-1.html" | "34234-2.html" | "34234-3.html" | "34234-4.html" => {
                return Some(event.into());
            }
            "south" => SOUTH,
            "north" => NORTH,
            _ => return None,
        };
        if ctx.faction_level(Faction::MotherTreeGuardians) < 2 {
            return Some("34234-5.html".into());
        }
        ctx.teleport_to(x, y, z);
        None
    }
}
