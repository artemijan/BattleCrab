//! The Wrath of the Giants (10776) — port of
//! `dist/game/data/scripts/quests/Q10776_TheWrathOfTheGiants/`: Belkadhi's
//! regeneration core goes into a destroyed device deep in Cruma Tower, which
//! wakes the giant Narsides; he turns on the Ertheia with two minions and
//! must be put down.
//!
//! F174: the device wakes Narsides for anyone with the quest at any step,
//! and Narsides's two buttons work for any player, not only the one who woke
//! him; and when the enraged Narsides dies, his two-minute despawn timer
//! still runs and clears the device of whoever claimed it next. The port
//! wakes him at cond 1–3, answers only his owner, and stops the timer when
//! he dies. Round 8: the device's button, sent by hand at another NPC
//! (Belkadhi), claimed that NPC and woke Narsides from it; the port takes
//! it only at the device.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10776_TheWrathOfTheGiants";

// NPCs
const BELKADHI: i32 = 30485;
const DESTROYED_DEVICE: i32 = 32366;
const NARSIDES: i32 = 33992;
const ENRAGED_GIANT_NARSIDES: i32 = 27534;
const GIANT_MINION: i32 = 27535;
const REGENERATION_DEVICE_CORE: i32 = 39716;
const NARSIDES_LOC: (i32, i32, i32, i32) = (16422, 113281, -9064, 0);
const MINIONS_LOC: [(i32, i32, i32, i32); 2] =
    [(16313, 113301, -9064, 0), (16515, 113298, -9064, 0)];

const MIN_LEVEL: i32 = 46;
const ERTHEIA: i32 = 6;
const CURSED_ERTHEIA_I_WILL_KILL_YOU_ALL: i32 = 1802542;

pub struct Q10776TheWrathOfTheGiants;

/// The device's claim cleared: no title, free to wake Narsides again.
fn free_device(ctx: &mut QuestCtx, device: i32) {
    if device == 0 {
        return;
    }
    ctx.set_npc_title(device, String::new());
    ctx.set_npc_script_value_of(device, 0);
    ctx.npc_broadcast_info(device);
}

impl QuestScript for Q10776TheWrathOfTheGiants {
    fn id(&self) -> i32 {
        10776
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10776_TheWrathOfTheGiants"
    }
    fn start_npcs(&self) -> &[i32] {
        &[BELKADHI]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[BELKADHI, DESTROYED_DEVICE, NARSIDES]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[ENRAGED_GIANT_NARSIDES]
    }
    fn quest_items(&self) -> &[i32] {
        &[REGENERATION_DEVICE_CORE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let refused = ctx.player_race() != ERTHEIA
            || ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed(
                crate::scripts::quests::q10775_in_search_of_an_ancient_giant::QUEST_NAME,
            );
        refused.then(|| "30485-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let npc = ctx.npc;
        let owner = ctx.npc_script_value_of(npc) == ctx.player;
        match event {
            "30485-02.htm" | "33992-02.html" | "33992-03.html" | "30485-07.html" => {}
            "30485-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.give_items(REGENERATION_DEVICE_CORE, 1);
                }
            }
            "spawn_narsides" => {
                if ctx.npc_id != DESTROYED_DEVICE
                    || !ctx.is_started()
                    || !(1..=3).contains(&ctx.cond())
                {
                    return None;
                }
                if ctx.npc_script_value_of(npc) != 0 {
                    return Some("32366-02.html".to_string());
                }
                ctx.set_cond(2, true);
                ctx.set_npc_script_value_of(npc, ctx.player);
                let name = ctx.player_name();
                ctx.set_npc_title(npc, name);
                ctx.npc_broadcast_info(npc);
                if let Some(narsides) = ctx.add_spawn(NARSIDES, NARSIDES_LOC, false, 0, 0) {
                    ctx.set_npc_summoner(narsides, npc);
                    ctx.set_npc_script_value_of(narsides, ctx.player);
                    ctx.add_timer("DESPAWN_NARSIDES", 62000, narsides, 0);
                }
                return None;
            }
            "33992-04.html" => {
                if owner && (ctx.is_cond(2) || ctx.is_cond(3)) {
                    ctx.set_cond(3, true);
                }
            }
            "spawn_mob" => {
                if owner && ctx.has_timer("DESPAWN_NARSIDES", npc, 0) {
                    ctx.npc_say_of(npc, CURSED_ERTHEIA_I_WILL_KILL_YOU_ALL);
                    ctx.cancel_timer("DESPAWN_NARSIDES", npc, 0);
                    ctx.add_timer("SPAWN_MINIONS", 4000, npc, ctx.player);
                }
                return None;
            }
            "30485-08.html" => {
                if ctx.is_cond(4) {
                    ctx.give_story_quest_reward();
                    ctx.add_exp_and_sp(10046941, 1161);
                    ctx.exit_quest(false, true);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = match ctx.npc_id {
            BELKADHI if ctx.is_created() => Some("30485-01.htm"),
            BELKADHI if ctx.is_completed() => return Some(ctx.already_completed_html()),
            BELKADHI => match ctx.cond() {
                1 => Some("30485-04.html"),
                2 | 3 => Some("30485-05.html"),
                4 => Some("30485-06.html"),
                _ => None,
            },
            _ if !ctx.is_started() => None,
            DESTROYED_DEVICE => (1..=3).contains(&ctx.cond()).then_some("32366-01.html"),
            _ => (ctx.npc_script_value_of(ctx.npc) == ctx.player
                && (ctx.is_cond(2) || ctx.is_cond(3)))
            .then_some("33992-01.html"),
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs() && ctx.is_cond(3) {
            ctx.set_cond(4, true);
            let master = ctx.npc;
            ctx.cancel_timer("MASTER_DESPAWN", master, 0);
            let device = ctx.npc_summoner(master);
            free_device(ctx, device);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        if npc == 0 {
            return;
        }
        match event {
            "DESPAWN_NARSIDES" => {
                if crate::game_loop::npc::npc_id_of(ctx.world, npc) == Some(NARSIDES) {
                    let device = ctx.npc_summoner(npc);
                    free_device(ctx, device);
                    ctx.delete_npc_of(npc);
                }
            }
            "SPAWN_MINIONS" => {
                if ctx.player != 0 {
                    for loc in MINIONS_LOC {
                        if let Some(mob) = ctx.add_spawn(GIANT_MINION, loc, false, 120000, 0) {
                            ctx.npc_attack_player_desire(mob, ctx.player);
                        }
                    }
                    ctx.add_timer("SPAWN_MASTER", 2000, npc, ctx.player);
                }
            }
            "SPAWN_MASTER" => {
                if let Some(master) =
                    ctx.add_spawn(ENRAGED_GIANT_NARSIDES, NARSIDES_LOC, false, 0, 0)
                {
                    let device = ctx.npc_summoner(npc);
                    ctx.set_npc_summoner(master, device);
                    if ctx.player != 0 {
                        ctx.npc_attack_player_desire(master, ctx.player);
                    }
                    ctx.add_timer("MASTER_DESPAWN", 120000, master, 0);
                }
                ctx.delete_npc_of(npc);
            }
            "MASTER_DESPAWN" => {
                let device = ctx.npc_summoner(npc);
                free_device(ctx, device);
                ctx.delete_npc_of(npc);
            }
            _ => {}
        }
    }
}
