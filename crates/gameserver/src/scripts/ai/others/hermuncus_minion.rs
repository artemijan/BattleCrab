//! `HermuncusMinion` — port of `ai/others/HermuncusMinion`. Hermuncus's
//! minions teleport awakened players between the level 85+ hunting grounds
//! for 150 000 adena, the level 90+ ones once they reach 90.
//!
//! F137: Java's `teleport <id>` takes any id on either list from anyone with
//! the adena, so a hand-typed bypass skips the awakening and level-90 checks
//! that only the list applies. The port answers only what the list offers.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::ai::others::page_by;
use network::server_packets::sm_ids;

/// Minion → the `NpcString` of the place it stands (0: Nornil's Cave, on no
/// list).
const MINIONS: [(i32, i32); 12] = [
    (33560, 1_010_720), // Town of Schuttgart
    (33561, 1_010_721), // Seed of Annihilation
    (33562, 1_010_722), // Bloody Swampland
    (33563, 1_010_723), // Ruins of Ye Sagira
    (33564, 1_010_724), // Ancient City Arcan
    (33565, 1_010_725), // Garden of Genesis
    (33566, 1_010_726), // Fairy Settlement
    (33567, 1_010_727), // Seal of Shilen
    (33568, 1_010_728), // Orbis Temple
    (33569, 1_010_729), // Parnassus
    (33747, 1_010_114), // Guilloutine Fortress
    (33779, 0),         // Nornil's Cave
];
const MINION_IDS: [i32; 12] = [
    33560, 33561, 33562, 33563, 33564, 33565, 33566, 33567, 33568, 33569, 33747, 33779,
];

const TELEPORTS_85: [(i32, (i32, i32, i32)); 4] = [
    (1_010_720, (86153, -143_707, -1336)),   // Town of Schuttgart
    (1_010_721, (-178_445, 154_072, 2568)),  // Seed of Annihilation
    (1_010_722, (-15826, 30477, -3616)),     // Bloody Swampland
    (1_010_723, (-116_021, 236_167, -3088)), // Ruins of Ye Sagira
];
const TELEPORTS_90: [(i32, (i32, i32, i32)); 8] = [
    (1_010_724, (207_688, 84720, -1144)),   // Ancient City Arcan
    (1_010_725, (207_129, 111_132, -2040)), // Garden of Genesis (Lv. 90)
    (1_010_726, (214_432, 79587, 824)),     // Fairy Settlement (Lv. 90)
    (1_010_727, (187_383, 20498, -3584)),   // Seal of Shilen (Lv. 95)
    (1_010_728, (198_703, 86034, -192)),    // Orbis Temple Entrance (Lv. 95)
    (1_010_114, (44725, 146_026, -3512)),   // Guilloutine Fortress
    (1_010_732, (-74377, 53701, -3672)),    // Isle of Souls Harbor
    (1_010_729, (149_358, 172_479, -952)),  // Parnassus (Lv. 97)
];

const FEE: i64 = 150_000;
const ADENA: i32 = 57;

/// The npc's first page, and the one for a player it does not serve.
const FIRST_PAGES: [&str; 2] = ["HermuncusMinion.html", "HermuncusMinion-no.html"];

pub struct HermuncusMinion;

fn awakened(ctx: &QuestCtx) -> bool {
    ctx.is_in_category("SIXTH_CLASS_GROUP")
}

/// The list this minion offers the player: the level 85 places, the level 90
/// ones from 90, less the minion's own.
fn offered(ctx: &QuestCtx) -> Vec<(i32, (i32, i32, i32))> {
    let here = MINIONS
        .iter()
        .find(|(id, _)| *id == ctx.npc_id)
        .map_or(0, |(_, loc)| *loc);
    let mut list: Vec<_> = TELEPORTS_85.to_vec();
    if ctx.player_level() >= 90 {
        list.extend(TELEPORTS_90);
    }
    list.retain(|(loc, _)| *loc != here);
    list
}

fn button(location: i32) -> String {
    format!(
        "<Button align=LEFT icon=TELEPORT action=\"bypass -h Script HermuncusMinion teleport {location}\" msg=\"811;F;{location}\"><fstring>{location}</fstring> - 150000 <fstring>1000308</fstring></Button>"
    )
}

impl QuestScript for HermuncusMinion {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "HermuncusMinion"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/HermuncusMinion"
    }
    fn start_npcs(&self) -> &[i32] {
        &MINION_IDS
    }
    fn talk_npcs(&self) -> &[i32] {
        &MINION_IDS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &MINION_IDS
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(page_by(awakened(ctx), FIRST_PAGES))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let mut words = event.split(' ').filter(|w| !w.is_empty());
        match words.next()? {
            "teleportList" => {
                if !awakened(ctx) {
                    return Some("HermuncusMinion-no.html".to_string());
                }
                let buttons: String = offered(ctx).iter().map(|(loc, _)| button(*loc)).collect();
                Some(
                    ctx.get_htm("HermuncusMinion-01.html")
                        .replace("%locations%", &buttons),
                )
            }
            "teleport" => {
                let location: i32 = words.next()?.parse().ok()?;
                if ctx.quest_items_count(ADENA) < FEE {
                    ctx.send_sm(sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA);
                    return None;
                }
                // F137: only a place the list would offer.
                if !awakened(ctx) {
                    return None;
                }
                let (_, (x, y, z)) = offered(ctx).into_iter().find(|(l, _)| *l == location)?;
                ctx.take_items(ADENA, FEE);
                ctx.teleport_to(x, y, z);
                None
            }
            _ => None,
        }
    }
}
