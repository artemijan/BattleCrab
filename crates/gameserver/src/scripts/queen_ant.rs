//! `ai/bosses/QueenAnt`: Queen Ant in the Ant Nest.
//!
//! The queen spawns with her `Privates` (nurses, guards, royal guards) and
//! a larva. Every second her nurses heal the larva if it is hurt, else the
//! queen; every 10 s she may emote; every 5 s a queen dragged more than 2000
//! from her nest is reset and walks back. Players more than 8 levels above
//! one of hers who come into aggro range are cursed (silence for mages,
//! petrification for the rest, 1 in 4) and dropped from its hate. On her
//! death the larva goes, and royal guards and nurses killed while she lives
//! return after 280–320 s and 10 s.
//!
//! # Java quirks kept
//!
//! - **The nest zone (12012) and the larva are at the Interlude Ant Nest**
//!   (around −21600, 179482), not at Essence's queen (93069, 8925). So the
//!   spawn-time `movePlayersTo` moves whoever stands in the old nest, a boot
//!   with status ALIVE always puts her back at the nest point (the stored
//!   location is never inside the zone), and the larva the nurses heal first
//!   stands far away.
//! - `addBoss` runs twice per spawn.
//! - The `movePlayersTo` destination roll: 33% the first spot, then 50% of
//!   the rest the second (an even 33/33/33 was meant).
//! - The aggro-range curse also fires for a summon in Java (`isSummon`);
//!   the port's aggro scan reports players only.

use crate::game_loop::npc::bosses::grand_boss;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::model::components::combat::{CoreAiDisabled, Immobilized};

const QUEEN_ANT: i32 = 29001;
const LARVA: i32 = 29002;
const NURSE: i32 = 29003;
const GUARD: i32 = 29004;
const ROYAL: i32 = 29005;
const MONITORED: [i32; 5] = [QUEEN_ANT, LARVA, NURSE, GUARD, ROYAL];

const QUEEN_NEST: (i32, i32, i32) = (93069, 8925, -3904);
const LARVA_SPAWN: (i32, i32, i32) = (-21600, 179482, -5846);
const TELEPORT_ONE: (i32, i32, i32) = (-19480, 187344, -5600);
const TELEPORT_TWO: (i32, i32, i32) = (-17928, 180912, -5520);
const TELEPORT_THREE: (i32, i32, i32) = (-23808, 182368, -5600);
const NEST_ZONE: i32 = 12012;

const HEAL_MS: u64 = 1000;
const ACTION_MS: u64 = 10_000;
const DISTANCE_CHECK_MS: u64 = 5000;
const LEASH: f64 = 2000.0;
const CURSE_LEVEL_GAP: i32 = 8;
const ROYAL_RESPAWN_BASE_S: i32 = 280;
const ROYAL_RESPAWN_VARIATION_S: i32 = 40;
const NURSE_RESPAWN_MS: i64 = 10_000;
const HEAL_ONE: i32 = 4020;
const HEAL_TWO: i32 = 4024;
/// `CommonSkill.RAID_CURSE` / `RAID_CURSE2`.
const RAID_CURSE: i32 = 4215;
const RAID_CURSE2: i32 = 4515;

/// The script's fields.
#[derive(Debug, Default)]
pub struct QueenAntState {
    /// `_queenInstance`.
    pub queen: Option<i32>,
    /// `_larvaInstance`.
    pub larva: Option<i32>,
    /// `_activeNurses`.
    pub nurses: Vec<i32>,
}

fn vitals(ctx: &QuestCtx, oid: i32) -> Option<(f64, f64, bool)> {
    ctx.world
        .objects
        .get_component::<crate::model::components::stats::Vitals>(&oid)
        .map(|v| (v.cur_hp, f64::from(v.max_hp), v.dead))
}

fn is_dead(ctx: &QuestCtx, oid: i32) -> bool {
    vitals(ctx, oid).is_none_or(|(_, _, dead)| dead)
}

fn hurt(ctx: &QuestCtx, oid: Option<i32>) -> bool {
    oid.and_then(|o| vitals(ctx, o))
        .is_some_and(|(cur, max, _)| cur < max)
}

fn spawn_boss(ctx: &mut QuestCtx, queen: i32) {
    grand_boss::add_boss(ctx.world, QUEEN_ANT, queen);
    if ctx.world.data.zone_data.by_id(NEST_ZONE).is_some() {
        let to = if ctx.world.roll(100) < 33 {
            TELEPORT_ONE
        } else if ctx.world.roll(100) < 50 {
            TELEPORT_TWO
        } else {
            TELEPORT_THREE
        };
        for player in crate::game_loop::space::zones::players_in_zone(ctx.world, NEST_ZONE) {
            crate::game_loop::combat::death::teleport_player(ctx.world, player, to.0, to.1, to.2);
        }
    }
    grand_boss::add_boss(ctx.world, QUEEN_ANT, queen);
    ctx.start_quest_timer_for("action", ACTION_MS, queen, 0, true);
    ctx.start_quest_timer_for("heal", HEAL_MS, 0, 0, true);
    grand_boss::roar(ctx.world, queen, "BS01_A");
    ctx.world.queen_ant.queen = Some(queen);
    let heading = ctx.world.roll(360);
    let (x, y, z) = LARVA_SPAWN;
    ctx.world.queen_ant.larva = ctx.add_spawn(LARVA, (x, y, z, heading), false, 0, 0);
}

fn unlock(ctx: &mut QuestCtx) {
    let (x, y, z) = QUEEN_NEST;
    let Some(queen) = ctx.add_spawn(QUEEN_ANT, (x, y, z, 0), false, 0, 0) else {
        return;
    };
    grand_boss::set_status(ctx.world, QUEEN_ANT, grand_boss::ALIVE);
    spawn_boss(ctx, queen);
}

/// The `heal` beat.
fn heal(ctx: &mut QuestCtx) {
    let larva = ctx.world.queen_ant.larva;
    let queen = ctx.world.queen_ant.queen;
    let larva_needs_heal = hurt(ctx, larva);
    let queen_needs_heal = hurt(ctx, queen);
    let nurses = ctx.world.queen_ant.nurses.clone();
    for nurse in nurses {
        if is_dead(ctx, nurse) || ctx.is_casting_now(nurse) {
            continue;
        }
        // `getIntention() != CAST`: the port's cast intention is the cast.
        let not_casting = true;
        let target = ctx.target_of(nurse);
        if larva_needs_heal {
            let larva = larva.unwrap_or(0);
            if target != Some(larva) || not_casting {
                let skill = if ctx.world.roll(2) == 0 {
                    HEAL_ONE
                } else {
                    HEAL_TWO
                };
                ctx.npc_cast(nurse, larva, skill, 1);
            }
            continue;
        }
        if queen_needs_heal {
            let leader = ctx
                .world
                .objects
                .get_component::<crate::game_loop::npc::minions::MinionOf>(&nurse)
                .map(|m| m.0);
            if leader.is_some() && leader == larva {
                continue;
            }
            if let Some(queen) = queen
                && (target != Some(queen) || not_casting)
            {
                ctx.npc_cast(nurse, queen, HEAL_ONE, 1);
            }
            continue;
        }
        if not_casting && target.is_some() {
            // `setTarget(null)`.
            ctx.world
                .objects
                .add_components(&nurse, crate::model::components::combat::TargetRef(None));
        }
    }
}

/// `onAggroRangeEnter`: the curse for an over-levelled player.
fn aggro_curse(ctx: &mut QuestCtx) {
    let npc = ctx.npc;
    let player = ctx.player;
    let Some((level, class_id, gm_invisible)) = ctx
        .world
        .objects
        .get_component::<crate::model::Player>(&player)
        .map(|p| {
            (
                p.level,
                p.class_id,
                p.is_gm(&ctx.world.data) && ctx.is_invisible(player),
            )
        })
    else {
        return;
    };
    if gm_invisible {
        return;
    }
    let npc_level = crate::game_loop::npc::lvl_of_npc(ctx.world, npc).unwrap_or(0);
    if ctx.world.cfg.npc.disable_raid_curse || level - npc_level <= CURSE_LEVEL_GAP {
        return;
    }
    let curse_id = if crate::model::class_names::is_mage(class_id) {
        RAID_CURSE
    } else {
        RAID_CURSE2
    };
    let abnormal = crate::game_loop::skills::skill_by_id(ctx.world, curse_id, 1)
        .map(|s| s.abnormal_type.clone())
        .unwrap_or_default();
    let curse =
        (!crate::game_loop::skills::abnormal::has_abnormal_type(ctx.world, player, &abnormal)
            && ctx.world.roll(4) == 0)
            .then_some(curse_id);
    if let Some(curse) = curse {
        ctx.cast_visual_at(npc, player, curse, 1, 300);
        crate::game_loop::raid_curse::apply_curse(ctx.world, npc, player, curse);
    }
    // `stopHating(attacker)`.
    if let Some(aggro) = ctx
        .world
        .objects
        .get_component_mut::<crate::model::npc::AggroList>(&npc)
        && let Some(info) = aggro.0.get_mut(&player)
    {
        info.hate = 0.0;
    }
}

/// `ai/bosses/QueenAnt/QueenAnt`.
pub struct QueenAnt;

impl QuestScript for QueenAnt {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "QueenAnt"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/QueenAnt"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &MONITORED
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONITORED
    }
    fn aggro_enter_npcs(&self) -> &[i32] {
        &MONITORED
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_grand_bosses_loaded(&self, ctx: &mut QuestCtx) {
        let Some(row) = ctx.world.grand_bosses.get(&QUEEN_ANT).cloned() else {
            return;
        };
        if row.status == grand_boss::DEAD {
            let remaining = row.respawn_time - ctx.world.now_millis();
            if remaining > 0 {
                ctx.start_quest_timer_for("queen_unlock", remaining as u64, 0, 0, false);
            } else {
                unlock(ctx);
            }
        } else {
            let inside = ctx
                .world
                .data
                .zone_data
                .by_id(NEST_ZONE)
                .is_some_and(|z| z.contains(row.loc_x, row.loc_y, row.loc_z));
            let (x, y, z) = if inside {
                (row.loc_x, row.loc_y, row.loc_z)
            } else {
                QUEEN_NEST
            };
            if let Some(queen) = ctx.add_spawn(QUEEN_ANT, (x, y, z, row.heading), false, 0, 0) {
                grand_boss::restore_hp_mp(ctx.world, QUEEN_ANT, queen);
                spawn_boss(ctx, queen);
            }
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "heal" => heal(ctx),
            "action" => {
                let npc = ctx.npc;
                if npc != 0 && ctx.world.roll(3) == 0 {
                    let action = if ctx.world.roll(2) == 0 { 3 } else { 4 };
                    let pkt = crate::network::server_packets::social_action(npc, action);
                    crate::game_loop::net::broadcast::broadcast_from(ctx.world, npc, &pkt);
                }
            }
            "queen_unlock" => unlock(ctx),
            "DISTANCE_CHECK" => match ctx.world.queen_ant.queen {
                Some(queen) if !is_dead(ctx, queen) => {
                    let far = crate::game_loop::space::position::pos_of(ctx.world, queen)
                        .is_some_and(|(x, y, _)| {
                            f64::from(x - QUEEN_NEST.0).hypot(f64::from(y - QUEEN_NEST.1)) > LEASH
                        });
                    if far {
                        crate::game_loop::npc::ai::clear_aggro(ctx.world, queen);
                        ctx.npc_move_to(queen, QUEEN_NEST);
                    }
                }
                _ => ctx.cancel_quest_timers("DISTANCE_CHECK"),
            },
            _ => {}
        }
        None
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        self.on_event(ctx, event);
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        let raid_minion = crate::game_loop::npc::minions::RaidMinion;
        match ctx.npc_id {
            LARVA => {
                ctx.world
                    .objects
                    .add_components(&npc, (Immobilized, raid_minion));
                ctx.set_npc_undying(npc, false);
            }
            NURSE => {
                ctx.world
                    .objects
                    .add_components(&npc, (CoreAiDisabled, raid_minion));
                ctx.world.queen_ant.nurses.push(npc);
            }
            ROYAL | GUARD => ctx.world.objects.add_components(&npc, raid_minion),
            QUEEN_ANT => {
                ctx.cancel_timer("DISTANCE_CHECK", npc, 0);
                ctx.start_quest_timer_for("DISTANCE_CHECK", DISTANCE_CHECK_MS, npc, 0, true);
            }
            _ => {}
        }
    }

    fn on_aggro_range_enter(&self, ctx: &mut QuestCtx) {
        aggro_curse(ctx);
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if ctx.npc_id == QUEEN_ANT {
            grand_boss::roar(ctx.world, npc, "BS02_D");
            grand_boss::set_status(ctx.world, QUEEN_ANT, grand_boss::DEAD);
            let window = ctx.world.cfg.grand_boss.queen_ant;
            let delay = grand_boss::respawn_delay_ms(ctx.world, window);
            let at = ctx.world.now_millis() + delay;
            tracing::info!("Queen Ant will respawn at: {at}");
            ctx.start_quest_timer_for("queen_unlock", delay.max(0) as u64, 0, 0, false);
            ctx.cancel_timer("action", npc, 0);
            ctx.cancel_timer("heal", 0, 0);
            grand_boss::set_respawn_time(ctx.world, QUEEN_ANT, at);
            ctx.world.queen_ant.nurses.clear();
            if let Some(larva) = ctx.world.queen_ant.larva.take() {
                ctx.delete_npc_of(larva);
            }
            ctx.world.queen_ant.queen = None;
            ctx.cancel_quest_timers("DISTANCE_CHECK");
        } else if ctx
            .world
            .queen_ant
            .queen
            .is_some_and(|q| !crate::game_loop::helpers::is_alike_dead(ctx.world, q))
        {
            if ctx.npc_id == ROYAL {
                let delay =
                    (ROYAL_RESPAWN_BASE_S + ctx.world.roll(ROYAL_RESPAWN_VARIATION_S)) * 1000;
                crate::game_loop::npc::minions::schedule_minion_respawn(
                    ctx.world,
                    npc,
                    i64::from(delay),
                );
            } else if ctx.npc_id == NURSE {
                ctx.world.queen_ant.nurses.retain(|&n| n != npc);
                crate::game_loop::npc::minions::schedule_minion_respawn(
                    ctx.world,
                    npc,
                    NURSE_RESPAWN_MS,
                );
            }
        }
    }
}
