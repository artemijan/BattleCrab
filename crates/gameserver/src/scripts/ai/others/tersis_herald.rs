//! `TersisHerald` — port of `ai/others/TersisHerald`. When Antharas, Valakas or
//! Lindvior falls the whole world is told, and Tersi's Heralds stand in the
//! nine towns for four hours, handing out Fall of the Dragon.
//!
//! F139: Java arms `TEXT_SPAM` once, so the heralds shout a single time five
//! minutes in and never again (its `cancelQuestTimer` aims at the wrong
//! timer list too). The port shouts every five minutes until they leave.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const HERALD: i32 = 4326;
const ANTHARAS: i32 = 29068;
const VALAKAS: i32 = 29028;
const LINDVIOR: i32 = 29240;

/// Fall of the Dragon.
const DRAGON_BUFF: (i32, i32) = (23312, 1);

const SPAWNS: [(i32, i32, i32, i32); 9] = [
    (-13865, 122_081, -2984, 32768),  // Gludio
    (16200, 142_823, -2696, 17736),   // Dion
    (83273, 148_396, -3400, 0),       // Giran
    (82272, 53278, -1488, 16384),     // Oren
    (147_134, 25925, -2008, 48679),   // Aden
    (111_620, 219_189, -3536, 49152), // Heine
    (148_166, -55833, -2776, 53663),  // Goddard
    (44153, -48520, -792, 32768),     // Rune
    (86971, -142_772, -1336, 14324),  // Schuttgart
];

const DESPAWN_MS: u64 = 4 * 60 * 60 * 1000;
const SPAM_MS: u64 = 300_000;
/// "Show respect to the heroes…", "Shout to celebrate the victory…",
/// "Praise the achievement of the heroes…".
const SPAM_MSGS: [i32; 3] = [1_910_172, 1_910_173, 1_910_174];
const TOP_CENTER: i32 = 2;

pub struct TersisHerald;

/// The heralds standing now. Nothing else spawns 4326, so the live ones are
/// Java's `SPAWNED_NPCS`.
fn heralds(ctx: &QuestCtx) -> Vec<i32> {
    ctx.world.npcs_with_id(HERALD).to_vec()
}

impl QuestScript for TersisHerald {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "TersisHerald"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/TersisHerald"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HERALD]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HERALD]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[HERALD]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[ANTHARAS, VALAKAS, LINDVIOR]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{HERALD}.html"))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "giveBuff" {
            if crate::game_loop::skills::abnormal::has_buff(ctx.world, ctx.player, DRAGON_BUFF.0) {
                return Some(format!("{HERALD}-01.html"));
            }
            let (npc, player) = (ctx.npc, ctx.player);
            ctx.npc_cast(npc, player, DRAGON_BUFF.0, DRAGON_BUFF.1);
        }
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        match event {
            "DESPAWN_NPCS" => {
                ctx.cancel_timer("TEXT_SPAM", 0, 0);
                for herald in heralds(ctx) {
                    ctx.delete_npc_of(herald);
                }
            }
            "TEXT_SPAM" => {
                for herald in heralds(ctx) {
                    let line = SPAM_MSGS[ctx.roll(SPAM_MSGS.len() as i32) as usize];
                    ctx.npc_say_of(herald, line);
                }
            }
            _ => {}
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let line = match ctx.npc_id {
            // "The evil Land Dragon Antharas has been defeated by brave
            // heroes!!!"
            ANTHARAS => 901_900_150,
            // "The evil Fire Dragon Valakas has been defeated!"
            VALAKAS => 901_900_151,
            // "Honorable warriors have driven off Lindvior, the evil wind
            // dragon!"
            LINDVIOR => 14_211_715,
            _ => return,
        };
        ctx.world.broadcast_to_all_online(
            &network::server_packets::ex_show_screen_message_npc_string_effect(
                line,
                TOP_CENTER,
                10_000,
                true,
                &[],
            ),
        );
        ctx.cancel_timer("DESPAWN_NPCS", 0, 0);
        if heralds(ctx).is_empty() {
            for (x, y, z, heading) in SPAWNS {
                ctx.add_spawn(HERALD, (x, y, z, heading), false, 0, 0);
            }
            ctx.cancel_timer("TEXT_SPAM", 0, 0);
            ctx.add_repeating_timer("TEXT_SPAM", SPAM_MS, 0, 0);
        }
        ctx.add_timer("DESPAWN_NPCS", DESPAWN_MS, 0, 0);
    }
}
