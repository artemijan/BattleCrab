//! Belas — port of `ai/areas/GardenOfSpirits/Belas`: teleports the holders
//! of a Mark of Trust to either side of the Garden of Spirits.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const BELAS: i32 = 34056;
const EAST: (i32, i32, i32) = (-41168, 79507, -4000);
const WEST: (i32, i32, i32) = (-59485, 79782, -4104);
const MARK_OF_TRUST_MID_GRADE: i32 = 45843;
const MARK_OF_TRUST_HIGH_GRADE: i32 = 45848;

pub struct Belas;

impl QuestScript for Belas {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "Belas"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/GardenOfSpirits/Belas"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[BELAS]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[BELAS]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("34056.html".into())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let (x, y, z) = match event {
            "34056-01.html" => return Some(event.into()),
            "West" => WEST,
            "East" => EAST,
            _ => return None,
        };
        if ctx.quest_items_count(MARK_OF_TRUST_MID_GRADE) == 0
            && ctx.quest_items_count(MARK_OF_TRUST_HIGH_GRADE) == 0
        {
            return Some("34056-02.html".into());
        }
        ctx.teleport_to(x, y, z);
        None
    }
}
