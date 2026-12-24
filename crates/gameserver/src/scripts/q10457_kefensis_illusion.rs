//! Kefensis Illusion (10457) — port of
//! `dist/game/data/scripts/quests/Q10457_KefensisIllusion/`: the three signs
//! of Kefensis in the desert of Hellbound for Devianne: a thirst, a viper's
//! shape, and the viper itself, once, from 99 with the Blackbird Clan's trust
//! after "Elikia's Letter". F176 on the start button. F237: the pay was there
//! for the button alone.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const DEVIANNE: i32 = 31590;
const VIPER: i32 = 23389;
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
const DESERT_THIRST: (i32, i32) = (16697, 1);
const MIN_LEVEL: i32 = 99;

const VIPER_MS: u64 = 120_000;
pub struct Q10457KefensisIllusion;

impl QuestScript for Q10457KefensisIllusion {
    fn id(&self) -> i32 {
        10457
    }

    fn name(&self) -> &'static str {
        "Q10457_KefensisIllusion"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10457_KefensisIllusion"
    }

    fn start_npcs(&self) -> &[i32] {
        &[DEVIANNE]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[DEVIANNE]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[
            VIPER,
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
            || !ctx.other_quest_completed("Q10455_ElikiasLetter")
            || ctx.faction_level(Faction::BlackbirdClan) < 4)
            .then(|| "31590-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31590-02.htm" | "31590-03.htm" => {}
            "31590-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "31590-07.html" if ctx.is_cond(4) => {
                ctx.give_adena(2_373_300, true);
                ctx.add_exp_and_sp(3_876_316_782, 9_303_137);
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
            (_, _) if ctx.is_created() => "31590-01.htm",
            (_, 4) if ctx.is_started() => "31590-06.html",
            (_, _) if ctx.is_started() => "31590-05.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if !ctx.is_started()
            || !ctx.in_range_of_npc(ctx.player, ctx.world.cfg.character.alt_party_range, true)
            || ctx.roll(100) >= 25
        {
            return;
        }
        let (npc, player) = (ctx.npc, ctx.player);
        let viper = ctx.npc_id == VIPER;
        match ctx.cond() {
            1 if !viper => {
                ctx.npc_cast(npc, player, DESERT_THIRST.0, DESERT_THIRST.1);
                ctx.set_cond(2, true);
            }
            step @ (2 | 3) if !viper => {
                let Some((x, y, z, _)) = ctx.npc_location(npc) else {
                    return;
                };
                if let Some(mob) = ctx.add_spawn(VIPER, (x, y, z, 0), true, VIPER_MS, 0) {
                    ctx.npc_add_damage_hate(mob, player, 0.0, 5.0);
                    ctx.npc_attack_desire(mob, player);
                }
                if step == 2 {
                    ctx.set_cond(3, true);
                }
            }
            3 => ctx.set_cond(4, true),
            _ => {}
        }
    }
}
