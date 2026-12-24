//! Kamael Disarray (10537) — port of
//! `dist/game/data/scripts/quests/Q10537_KamaelDisarray/`: the kamael among
//! the giants' trackers: thirty lesser giants raised with Retbach's shine
//! stone, his report to Krenaht, and his end, once, from 100 with the Giant
//! Trackers' trust. F176 on the start button. F237: every button of Retbach's
//! and Krenaht's worked at any step, and his last scene, with the killers it
//! calls, could be played over and over.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const KRENAHT: i32 = 34237;
const RETBACH: i32 = 34218;
const STHOR: i32 = 34224;
const VETLE: i32 = 34225;
const LESSER_GIANT_SOLDIER: i32 = 23748;
const ESSENCE_LASSER_GIANTS: i32 = 23754;
const ROOT_LASSER_GIANTS: i32 = 23749;
const MINIONS_SHINE_STONE: i32 = 46748;
const MINIONS_REPOT: i32 = 46756;
const ELEXIR_OF_LIFE: i32 = 37097;
const ELEXIR_OF_MIND: i32 = 37098;
const ELEXIR_OF_CP: i32 = 37099;
const INJECT_SHINE_ENERGY: i32 = 18583;
const MIN_LEVEL: i32 = 100;
const HELPING_THE_EVOLUTION_OF_THE_LESSER_GIANT: i32 = 553706;

/// How many giants, under the name the log has always kept them.
const KILLED: &str = "AncientGhosts";
const NEEDED: i32 = 30;
const SCENE_MS: u64 = 15_000;
const RAISED_MS: u64 = 60_000;
pub struct Q10537KamaelDisarray;

impl QuestScript for Q10537KamaelDisarray {
    fn id(&self) -> i32 {
        10537
    }

    fn name(&self) -> &'static str {
        "Q10537_KamaelDisarray"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10537_KamaelDisarray"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KRENAHT]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KRENAHT, RETBACH]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[LESSER_GIANT_SOLDIER]
    }

    fn skill_see_npcs(&self) -> &[i32] {
        &[ESSENCE_LASSER_GIANTS, ROOT_LASSER_GIANTS]
    }

    fn quest_items(&self) -> &[i32] {
        &[MINIONS_REPOT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.faction_level(Faction::GiantTrackers) < 2 || ctx.player_level() < MIN_LEVEL)
            .then(|| "34237-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34237-02.htm" | "34237-03.htm" | "34218-02.html" | "34218-03.html"
            | "34237-08.html" => {}
            "34237-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34218-04.html" if ctx.is_cond(1) => {
                ctx.give_items(MINIONS_SHINE_STONE, 1);
                ctx.set_cond(2, true);
            }
            "34218-06.html"
                if ctx.is_cond(3) && ctx.other_quest_completed("Q10538_GiantsEvolution") =>
            {
                ctx.take_items(MINIONS_SHINE_STONE, -1);
                ctx.give_items(MINIONS_REPOT, 1);
                ctx.set_cond(4, true);
            }
            "34237-07.html" if ctx.is_cond(4) => {
                ctx.take_items(MINIONS_REPOT, -1);
                ctx.set_cond(5, true);
            }
            "spawn" if ctx.is_cond(5) => {
                ctx.add_spawn(STHOR, (183825, 47249, -4360, 13558), false, SCENE_MS, 0);
                if let Some(vetle) =
                    ctx.add_spawn(VETLE, (183872, 47271, -4360, 28150), false, SCENE_MS, 0)
                {
                    let retbach = ctx.npc;
                    ctx.set_npc_var_int_of(vetle, "retbach", retbach);
                    ctx.start_quest_timer_on("attack", 8_000, vetle);
                }
                ctx.set_cond(6, true);
                return None;
            }
            "34237-10.html" if ctx.is_cond(6) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.add_exp_and_sp(7_382_592_000, 17_718_120);
                ctx.give_items(ELEXIR_OF_LIFE, 8);
                ctx.give_items(ELEXIR_OF_MIND, 8);
                ctx.give_items(ELEXIR_OF_CP, 4);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (KRENAHT, _) if ctx.is_created() => "34237-01.htm",
            (KRENAHT, 4) if ctx.is_started() => "34237-06.html",
            (KRENAHT, 5) if ctx.is_started() => "34237-08.html",
            (KRENAHT, 6) if ctx.is_started() => "34237-09.html",
            (KRENAHT, _) if ctx.is_started() => "34237-05.html",
            (RETBACH, 1) if ctx.is_started() => "34218-01.html",
            (RETBACH, 2) if ctx.is_started() => "34218-04.html",
            (RETBACH, 3)
                if ctx.is_started() && ctx.other_quest_completed("Q10538_GiantsEvolution") =>
            {
                "34218-05.html"
            }
            (RETBACH, 3) if ctx.is_started() => "34218-07.html",
            (RETBACH, 4) if ctx.is_started() => "34218-06.html",
            (RETBACH, 5) if ctx.is_started() => "34218-08.html",
            (RETBACH, 6) if ctx.is_started() => "34218-09.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if !ctx.is_cond(2) {
            return;
        }
        let killed = ctx.get_int(KILLED) + 1;
        ctx.set_var(KILLED, killed.to_string());
        // Java plays the item sound for every one, and the step's on top
        // at the last.
        ctx.play_sound(quest_sounds::ITEMGET);
        if killed >= NEEDED {
            ctx.set_cond(3, true);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(2) {
            return Vec::new();
        }
        vec![(
            HELPING_THE_EVOLUTION_OF_THE_LESSER_GIANT,
            true,
            ctx.get_int(KILLED),
        )]
    }

    fn on_timer(&self, ctx: &mut QuestCtx, name: &str) {
        let vetle = ctx.npc;
        let retbach = ctx.npc_var_int("retbach");
        match name {
            "attack" => {
                ctx.npc_attack_desire(vetle, retbach);
                ctx.start_quest_timer("strike", 6_000);
            }
            "strike" => ctx.npc_reduce_current_hp(retbach, 1_000_000.0, vetle),
            _ => {}
        }
    }

    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, _skill_level: i32, _targets: &[i32]) {
        if skill_id != INJECT_SHINE_ENERGY || !ctx.has_qs() || !ctx.is_cond(2) {
            return;
        }
        let (npc, player) = (ctx.npc, ctx.player);
        if ctx.roll(100) >= 30 || !ctx.is_affected_by_skill(npc, INJECT_SHINE_ENERGY) {
            return;
        }
        let Some(spot) = ctx.npc_location(npc) else {
            return;
        };
        if let Some(giant) = ctx.add_spawn(LESSER_GIANT_SOLDIER, spot, false, RAISED_MS, 0) {
            ctx.npc_attack_player_desire(giant, player);
        }
        ctx.delete_npc();
    }
}
