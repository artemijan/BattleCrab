//! `ai/bosses/Glakias`: `GlakiasEasy` (Reggiesys' Glakias, 29136) and
//! `GlakiasHard` (Slicing's Glakias, 29138), the Frost Lord's Castle raid
//! bosses' skill AI.
//!
//! Each hit on a fighting Glakias that is not mid-cast has a 40% chance to
//! pick one of four slots from its table, and a slot holding a usable skill
//! is cast at the attacker. The two Java classes are one shape with
//! different ids and tables, so they are one [`Glakias`] with two
//! constructors.
//!
//! # Java quirks kept
//!
//! - **The high-HP table never runs**: `getCurrentHp() / getMaxHp()` is a
//!   fraction, compared against 45, so the "< 45" table is used from the
//!   first hit.
//! - Only the first form is registered for attacks, so the second form's
//!   tables (29137, 29139) never run.
//! - Easy's tables leave slot 0 (and slot 3 at high HP) empty: a roll on
//!   one casts nothing.
//! - The kill registration does nothing.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const EMPEROR_THUNDER: i32 = 48378;
const EMPEROR_SMASH: i32 = 48377;
const ENHANCEMENT: i32 = 48372;
const EMPEROR_TORNADO: i32 = 48382;
const EMPEROR_CRYSTAL: i32 = 48383;
const SUMMON_GLAKIAS: i32 = 48373;
const ICE_STORM: i32 = 48381;
const ICE_CHAIN: i32 = 48374;

type Table = [Option<(i32, i32)>; 4];

/// One form's tables: above and below 45.
struct Tables {
    high: Table,
    low: Table,
}

/// `GlakiasEasy` and `GlakiasHard`.
pub struct Glakias {
    name: &'static str,
    ids: [i32; 1],
    second: i32,
    first_form: Tables,
    second_form: Tables,
}

impl Glakias {
    pub const fn easy() -> Self {
        Self {
            name: "GlakiasEasy",
            ids: [29136],
            second: 29137,
            first_form: Tables {
                high: [
                    None,
                    Some((EMPEROR_THUNDER, 1)),
                    Some((EMPEROR_SMASH, 1)),
                    None,
                ],
                low: [
                    None,
                    Some((EMPEROR_THUNDER, 2)),
                    Some((EMPEROR_SMASH, 2)),
                    Some((ENHANCEMENT, 1)),
                ],
            },
            second_form: Tables {
                high: [
                    None,
                    Some((EMPEROR_TORNADO, 1)),
                    Some((EMPEROR_CRYSTAL, 1)),
                    None,
                ],
                low: [
                    None,
                    Some((EMPEROR_CRYSTAL, 2)),
                    Some((EMPEROR_TORNADO, 2)),
                    Some((ENHANCEMENT, 1)),
                ],
            },
        }
    }

    pub const fn hard() -> Self {
        Self {
            name: "GlakiasHard",
            ids: [29138],
            second: 29139,
            first_form: Tables {
                high: [
                    Some((EMPEROR_THUNDER, 2)),
                    Some((EMPEROR_SMASH, 2)),
                    Some((ICE_CHAIN, 1)),
                    Some((ICE_STORM, 1)),
                ],
                low: [
                    Some((ICE_STORM, 2)),
                    Some((ICE_CHAIN, 2)),
                    Some((ENHANCEMENT, 1)),
                    Some((SUMMON_GLAKIAS, 2)),
                ],
            },
            second_form: Tables {
                high: [
                    Some((ENHANCEMENT, 1)),
                    Some((ICE_CHAIN, 1)),
                    Some((EMPEROR_SMASH, 2)),
                    Some((ICE_STORM, 1)),
                ],
                low: [
                    Some((ICE_STORM, 2)),
                    Some((ICE_CHAIN, 2)),
                    Some((ENHANCEMENT, 2)),
                    Some((SUMMON_GLAKIAS, 2)),
                ],
            },
        }
    }

    /// `manageGlakiasSkills` / `manageTwoGlakiasSkills`.
    fn manage_skills(ctx: &mut QuestCtx, npc: i32, player: i32, tables: &Tables) {
        if ctx.is_casting_now(npc)
            || ctx
                .world
                .objects
                .has_component::<crate::model::components::combat::CoreAiDisabled>(&npc)
            || !crate::game_loop::combat::has_attack_stance(ctx.world, npc)
        {
            return;
        }
        // `getCurrentHp() / getMaxHp()` against 45.
        let ratio = ctx.npc_hp_ratio();
        let mut skill = None;
        if ratio > 45.0 {
            if ctx.world.roll(100) < 40 {
                skill = tables.high[ctx.world.roll(4) as usize];
            }
        } else if ratio < 45.0 && ctx.world.roll(100) < 40 {
            skill = tables.low[ctx.world.roll(4) as usize];
        }
        let Some((id, level)) = skill else {
            return;
        };
        let usable = crate::game_loop::skills::skill_by_id(ctx.world, id, level)
            .is_some_and(|s| crate::game_loop::npc::cast::check_use_conditions(ctx.world, npc, &s));
        if usable {
            ctx.world.objects.add_components(
                &npc,
                crate::model::components::combat::TargetRef(Some(player)),
            );
            ctx.npc_do_cast(npc, id, level);
        }
    }
}

impl QuestScript for Glakias {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        self.name
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Glakias"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn attack_npcs(&self) -> &[i32] {
        &self.ids
    }
    fn kill_npcs(&self) -> &[i32] {
        &self.ids
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_attack(&self, ctx: &mut QuestCtx) {
        let (npc, attacker) = (ctx.npc, ctx.player);
        if ctx.npc_id == self.ids[0] {
            Self::manage_skills(ctx, npc, attacker, &self.first_form);
        } else if ctx.npc_id == self.second {
            Self::manage_skills(ctx, npc, attacker, &self.second_form);
        }
    }
}
