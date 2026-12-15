//! `ai/others/Servitors` and `ai/others/DivineBeast`: what a few summons do
//! once they are out.
//!
//! - `ClanFlag` — the Clan Flag blesses its summoner's clan and curses the
//!   clans at war with it, every 3 s for 30 minutes, and falls when the
//!   summoner or their clan is gone.
//! - `GateOfUnlimitedSummoning` — the Death Gates root (by gate level) and
//!   pull around themselves for 30 s.
//! - `TreeOfLife` — the trees heal their owner's party every 8 s.
//! - `DivineBeast` — the Divine Beast leaves when its owner stops being the
//!   transformation that called it.

use crate::game_loop::quests::{QuestCtx, QuestScript};

// ---------------------------------------------------------------------------
// ClanFlag
// ---------------------------------------------------------------------------

const CLAN_FLAG: i32 = 19269;
const CLAN_RISING: (i32, i32) = (15095, 1);
const CLAN_CURSE: (i32, i32) = (15096, 1);

pub struct ClanFlag;

impl QuestScript for ClanFlag {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ClanFlag"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/Servitors"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[CLAN_FLAG]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        ctx.add_timer("END_OF_LIFE", 1_800_000, npc, 0);
        ctx.add_timer("SKILL_CAST", 1000, npc, 0);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        match event {
            "SKILL_CAST" => {
                let summoner_clan = clan_of(ctx, ctx.npc_summoner(npc));
                if let Some(clan) = summoner_clan {
                    for target in ctx.visible_players(npc, 2000) {
                        if crate::game_loop::helpers::is_dead(ctx.world, target)
                            || !ctx.can_see(npc, target)
                        {
                            continue;
                        }
                        let Some(target_clan) = clan_of(ctx, target) else {
                            continue;
                        };
                        if target_clan == clan {
                            ctx.apply_skill_effects(CLAN_RISING.0, CLAN_RISING.1, npc, target);
                        } else if crate::game_loop::clans::wars::at_war_between(
                            ctx.world,
                            target_clan,
                            clan,
                        ) {
                            ctx.apply_skill_effects(CLAN_CURSE.0, CLAN_CURSE.1, npc, target);
                        }
                    }
                    ctx.add_timer("SKILL_CAST", 3000, npc, 0);
                    return;
                }
                ctx.add_timer("END_OF_LIFE", 100, npc, 0);
            }
            "END_OF_LIFE" => {
                ctx.cancel_timer("SKILL_CAST", npc, 0);
                ctx.delete_npc_of(npc);
            }
            _ => {}
        }
    }
}

fn clan_of(ctx: &QuestCtx, oid: i32) -> Option<i32> {
    if oid == 0 {
        return None;
    }
    crate::game_loop::clans::clan_of(ctx.world, oid)
}

// ---------------------------------------------------------------------------
// GateOfUnlimitedSummoning
// ---------------------------------------------------------------------------

/// The four Death Gates and their Gate Root level.
const DEATH_GATES: [(i32, i32); 4] = [(14927, 1), (15200, 2), (15201, 3), (15202, 4)];
const DEATH_GATE_IDS: [i32; 4] = [14927, 15200, 15201, 15202];
const GATE_ROOT: i32 = 11289;
const GATE_VORTEX: i32 = 11291;

pub struct GateOfUnlimitedSummoning;

impl QuestScript for GateOfUnlimitedSummoning {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "GateOfUnlimitedSummoning"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/Servitors"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &DEATH_GATE_IDS
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        let summoner = ctx.npc_summoner(npc);
        let summoned_by_player = summoner != 0
            && ctx
                .world
                .objects
                .has_component::<crate::model::Player>(&summoner);
        if summoned_by_player {
            ctx.add_timer("SKILL_CAST_SLOW", 1000, npc, 0);
            ctx.add_timer("SKILL_CAST_DAMAGE", 2000, npc, 0);
            ctx.add_timer("END_OF_LIFE", 30_000, npc, 0);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        match event {
            "SKILL_CAST_SLOW" => {
                let level = DEATH_GATES
                    .iter()
                    .find(|(id, _)| *id == ctx.npc_id)
                    .map_or(0, |(_, l)| *l);
                if level > 0 {
                    ctx.npc_cast(npc, npc, GATE_ROOT, level);
                }
                ctx.add_timer("SKILL_CAST_SLOW", 3000, npc, 0);
            }
            "SKILL_CAST_DAMAGE" => {
                ctx.npc_cast(npc, npc, GATE_VORTEX, 1);
                ctx.add_timer("SKILL_CAST_DAMAGE", 2000, npc, 0);
            }
            "END_OF_LIFE" => {
                ctx.cancel_timer("SKILL_CAST_SLOW", npc, 0);
                ctx.cancel_timer("SKILL_CAST_DAMAGE", npc, 0);
                ctx.delete_npc_of(npc);
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// TreeOfLife
// ---------------------------------------------------------------------------

const TREES_OF_LIFE: [i32; 5] = [14933, 14943, 15010, 15011, 15154];

pub struct TreeOfLife;

impl QuestScript for TreeOfLife {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "TreeOfLife"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/Servitors"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn summon_spawn_npcs(&self) -> &[i32] {
        &TREES_OF_LIFE
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_summon_spawn(&self, ctx: &mut QuestCtx) {
        let owner = ctx.player;
        ctx.add_timer("HEAL", 3000, 0, owner);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let owner = ctx.player;
        if event != "HEAL" || owner == 0 {
            return;
        }
        // `player.getFirstServitor()`.
        let Some(tree) = crate::game_loop::servitor::servitors_of(ctx.world, owner)
            .first()
            .copied()
        else {
            return;
        };
        let Some(tree_id) = crate::game_loop::npc::npc_id_of(ctx.world, tree) else {
            return;
        };
        if !TREES_OF_LIFE.contains(&tree_id) {
            return;
        }
        let heal = ctx
            .world
            .data
            .npc_data
            .get(tree_id)
            .and_then(|t| t.ai_skill_params.get("s_tree_heal").copied());
        if let Some((skill_id, level)) = heal {
            ctx.npc_cast(tree, tree, skill_id, level);
        }
        ctx.add_timer("HEAL", 8000, 0, owner);
    }
}

// ---------------------------------------------------------------------------
// DivineBeast
// ---------------------------------------------------------------------------

const DIVINE_BEAST: i32 = 14870;
const DIVINE_BEAST_TRANSFORMATION: i32 = 258;

pub struct DivineBeast;

impl QuestScript for DivineBeast {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "DivineBeast"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn summon_spawn_npcs(&self) -> &[i32] {
        &[DIVINE_BEAST]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_summon_spawn(&self, ctx: &mut QuestCtx) {
        let owner = ctx.player;
        ctx.add_repeating_timer("VALIDATE_TRANSFORMATION", 2000, 0, owner);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let owner = ctx.player;
        let servitors = crate::game_loop::servitor::servitors_of(ctx.world, owner);
        if owner == 0 || servitors.is_empty() {
            ctx.cancel_timer(event, 0, owner);
            return;
        }
        let transform_id = ctx
            .world
            .objects
            .get_component::<crate::model::Player>(&owner)
            .map_or(0, |p| p.transform_id);
        if transform_id != DIVINE_BEAST_TRANSFORMATION {
            ctx.cancel_timer(event, 0, owner);
            for servitor in servitors {
                crate::game_loop::servitor::unsummon(ctx.world, servitor);
            }
        }
    }
}
