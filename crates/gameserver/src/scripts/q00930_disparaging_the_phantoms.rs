//! Disparaging The Phantoms (930) — port of
//! `dist/game/data/scripts/quests/Q00930_DisparagingThePhantoms/`: Three or
//! six of the mutated vipers, which the phantoms of the desert call when they
//! fall, for Sporcha, daily, from 99 after "Kefensis' Illusion", with the
//! Blackbird Clan's trust. F237: the larger mission was offered to those the
//! clan trusts least. F176 on the start button. F237: the larger missions
//! could be taken by a forged button, or changed for another once under way.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::network::server_packets::quest_sounds;

const SPORCHA: i32 = 34230;
const VIPER: i32 = 23389;
const VIPER_CHERKIA: i32 = 23796;
const SMAUG: i32 = 23384;
const LUNATIKAN: i32 = 23385;
const JABBERWOK: i32 = 23386;
const KANZAROTH: i32 = 23387;
const KANDILOTH: i32 = 23388;
const GARION: i32 = 23395;
const GARION_NETI: i32 = 23396;
const DESERT_WENDIGO: i32 = 23397;
const KORAZA: i32 = 23398;
const BEND_BEETLE: i32 = 23399;
const VIPE: [i32; 2] = [23389, 23796];
const BASIC_SUPPLY_BOX: i32 = 47356;
const INTERMEDIATE_SUPPLY_BOX: i32 = 47357;
const ADVANCED_SUPPLY_BOX: i32 = 47358;
const MIN_LEVEL: i32 = 99;

fn trust(ctx: &QuestCtx) -> i32 {
    ctx.faction_level(Faction::BlackbirdClan)
}
fn missions(ctx: &QuestCtx) -> &'static str {
    match trust(ctx) {
        ..5 => "34230-04.htm",
        _ => "34230-04a.htm",
    }
}
const KILLED: &str = "killed_23389";
pub struct Q00930DisparagingThePhantoms;

impl QuestScript for Q00930DisparagingThePhantoms {
    fn id(&self) -> i32 {
        930
    }

    fn name(&self) -> &'static str {
        "Q00930_DisparagingThePhantoms"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00930_DisparagingThePhantoms"
    }

    fn start_npcs(&self) -> &[i32] {
        &[SPORCHA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[SPORCHA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[
            23389,
            23796,
            VIPER,
            VIPER_CHERKIA,
            SMAUG,
            LUNATIKAN,
            JABBERWOK,
            KANZAROTH,
            KANDILOTH,
            GARION,
            GARION_NETI,
            DESERT_WENDIGO,
            KORAZA,
            BEND_BEETLE,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed("Q10457_KefensisIllusion")
            || ctx.faction_level(Faction::BlackbirdClan) < 4)
            .then(|| "34230-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34230-02.htm" | "34230-03.htm" | "34230-04.htm" | "34230-04a.htm"
            | "34230-06.html" | "34230-06a.html" => {}
            "select_mission" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                return Some(missions(ctx).to_string());
            }
            "return" => {
                return Some(missions(ctx).to_string());
            }
            "34230-07.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            "34230-07a.html" if ctx.is_cond(1) && trust(ctx) >= 5 => {
                ctx.set_cond(3, true);
            }
            "34230-10.html" if ctx.cond() > 3 => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                let size = ctx.cond() - 3;
                let (rare, some, most) = match size {
                    1 => (
                        ADVANCED_SUPPLY_BOX,
                        INTERMEDIATE_SUPPLY_BOX,
                        BASIC_SUPPLY_BOX,
                    ),
                    _ => (
                        ADVANCED_SUPPLY_BOX,
                        BASIC_SUPPLY_BOX,
                        INTERMEDIATE_SUPPLY_BOX,
                    ),
                };
                let prize = match ctx.roll(100) {
                    ..2 => rare,
                    2..20 => some,
                    _ => most,
                };
                ctx.give_items(prize, 1);
                ctx.add_exp_and_sp(
                    12_113_489_880 * i64::from(size),
                    12_113_460 * i64::from(size),
                );
                ctx.add_faction_points(Faction::BlackbirdClan, 100 * size);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some(ctx.already_completed_daily_html());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "34230-01.htm",
            (_, 1) if ctx.is_started() => missions(ctx),
            (_, 2) if ctx.is_started() => "34230-08.html",
            (_, 3) if ctx.is_started() => "34230-08a.html",
            (_, _) if ctx.is_started() => "34230-09.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if ctx.cond() < 2
            || !ctx.in_range_of_npc(ctx.player, ctx.world.cfg.character.alt_party_range, true)
        {
            return;
        }
        if !VIPE.contains(&ctx.npc_id) {
            let called = if ctx.roll(100) < 25 {
                VIPER
            } else if ctx.roll(100) < 25 {
                VIPER_CHERKIA
            } else {
                return;
            };
            let Some((x, y, z, _)) = ctx.npc_location(ctx.npc) else {
                return;
            };
            if let Some(mob) = ctx.add_spawn(called, (x, y, z, 0), true, 120_000, 0) {
                let player = ctx.player;
                ctx.npc_attack_player_desire(mob, player);
            }
            return;
        }
        let cond = ctx.cond();
        if cond > 3 || ctx.roll(100) >= 25 {
            return;
        }
        let killed = ctx.get_int(KILLED) + 1;
        ctx.set_var(KILLED, killed.to_string());
        // Java plays the item sound for every one, and the step's on top
        // at the last.
        ctx.play_sound(quest_sounds::ITEMGET);
        if killed >= (cond - 1) * 3 {
            ctx.set_cond(cond + 2, true);
        }
        ctx.send_npc_log_list();
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if ctx.cond() < 2 {
            return Vec::new();
        }
        vec![(VIPER, false, ctx.get_int(KILLED))]
    }
}
