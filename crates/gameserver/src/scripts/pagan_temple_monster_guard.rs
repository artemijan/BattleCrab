//! Port of `instances/PaganTemple/MonsterGuard/PaganTempleMonsterGuard.java`
//! — the Triol priests' guards and the Praetorians' Triol Revelations in the
//! Pagan Temple (1021).
//!
//! A Triol Priest (22651) or High Priest (22656) at 80 % HP calls three
//! Priest Guards and two Guard Warriors once, each sent at a random player
//! from its hate list; they go when the priest dies. A Praetorian's death
//! raises the first Triol Revelation group not already standing, which
//! Eli's altar teleport needs.
//!
//! Java quirks kept:
//! - The guards come anywhere a priest is hit, not only in the temple.
//! - Their heading is `calculateHeadingFrom(x, y)`, the angle of the
//!   priest's coordinates themselves.
//! - With no player on the hate list, Java throws after the first guard, so
//!   only that one comes.

use super::pagan_temple_manager::INSTANCE_TEMPLATE_ID;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const TRIOL_PRIEST: i32 = 22651;
const TRIOL_HIGH_PRIEST: i32 = 22656;
const TRIOL_PRIEST_GUARD_01: i32 = 22657;
const TRIOL_PRIEST_GUARD_WARRIOR_02: i32 = 22658;
const ANDREAS_PRAETORIANS: [i32; 3] = [29215, 29216, 29226];
const KILL_NPCS: &[i32] = &[TRIOL_PRIEST, TRIOL_HIGH_PRIEST, 29215, 29216, 29226];

const GUARD_SPAWNED: &str = "GUARD_SPAWNED";

/// `LocationUtil.calculateHeadingFrom(dx, dy)`.
fn heading_from(dx: i32, dy: i32) -> i32 {
    let mut angle = f64::from(dy).atan2(f64::from(dx)).to_degrees();
    if angle < 0.0 {
        angle += 360.0;
    }
    (angle * 182.044444444) as i32
}

pub struct PaganTempleMonsterGuard;

impl QuestScript for PaganTempleMonsterGuard {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "PaganTempleMonsterGuard"
    }
    fn html_dir(&self) -> &'static str {
        "instances/PaganTemple/MonsterGuard"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[TRIOL_PRIEST, TRIOL_HIGH_PRIEST]
    }
    fn kill_npcs(&self) -> &[i32] {
        KILL_NPCS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if crate::game_loop::helpers::is_dead(ctx.world, npc)
            || ctx.current_hp_percent(npc) > 80
            || ctx.npc_var_int(GUARD_SPAWNED) != 0
        {
            return;
        }
        let aggro_players: Vec<i32> = ctx
            .world
            .objects
            .get_component::<crate::model::npc::AggroList>(&npc)
            .map(|a| {
                a.0.keys()
                    .copied()
                    .filter(|oid| ctx.world.objects.has_component::<crate::model::Player>(oid))
                    .collect()
            })
            .unwrap_or_default();
        ctx.set_npc_var_int(GUARD_SPAWNED, 1);
        let Some((x, y, z, _)) = ctx.npc_location(npc) else {
            return;
        };
        let instance_id = ctx.npc_instance();
        let heading = heading_from(x, y);
        for guard_id in [
            TRIOL_PRIEST_GUARD_01,
            TRIOL_PRIEST_GUARD_01,
            TRIOL_PRIEST_GUARD_01,
            TRIOL_PRIEST_GUARD_WARRIOR_02,
            TRIOL_PRIEST_GUARD_WARRIOR_02,
        ] {
            let Some(guard) = ctx.add_spawn(guard_id, (x, y, z, heading), true, 0, instance_id)
            else {
                continue;
            };
            ctx.link_summoned(guard);
            if aggro_players.is_empty() {
                return;
            }
            let target = aggro_players[ctx.world.roll(aggro_players.len() as i32) as usize];
            ctx.npc_set_running(guard);
            ctx.seed_npc_attack(guard, target);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let instance_id = ctx.player_instance();
        if ctx.instance_template(instance_id) != INSTANCE_TEMPLATE_ID {
            return;
        }
        if ctx.npc_id == TRIOL_PRIEST || ctx.npc_id == TRIOL_HIGH_PRIEST {
            for guard in ctx.summoned_npcs() {
                ctx.delete_npc_of(guard);
            }
        } else if ANDREAS_PRAETORIANS.contains(&ctx.npc_id) {
            for index in 1..=10 {
                let group = format!("TRIOLS_REVALATION_{index}");
                if !crate::game_loop::space::instances::npcs_of_group(
                    ctx.world,
                    instance_id,
                    &group,
                )
                .is_empty()
                {
                    continue;
                }
                if let Some(&revalation) = ctx
                    .spawn_npcs_group(instance_id, &group, false, true)
                    .first()
                {
                    ctx.set_npc_script_value_of(revalation, index);
                    break;
                }
            }
        }
    }
}
