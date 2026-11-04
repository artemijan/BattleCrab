//! The orders an instance script gives an NPC through its [`QuestCtx`]:
//! follow, move-to, run, heading and `broadcastInfo`, hate and damage
//! between NPCs, death, the display effect, a skill's effects applied from
//! the NPC, and a player's movie.

use super::QuestCtx;
use crate::game_loop::combat::{DamageHit, npc_receive_damage};
use crate::game_loop::helpers;
use crate::game_loop::npc::ai;
use crate::model::components::space::Position;
use crate::model::npc::{AggroList, Npc};

impl QuestCtx<'_> {
    /// `npc.getAI().startFollow(target)`.
    pub fn npc_start_follow(&mut self, npc: i32, target: i32) {
        if self.simulated {
            return;
        }
        ai::follow::start_follow(self.world, npc, target);
    }

    /// `npc.getAI().setIntention(Intention.MOVE_TO, loc)`: refused while the
    /// NPC casts or cannot act, else the swing is aborted and the walk starts.
    pub fn npc_move_to(&mut self, npc: i32, (x, y, z): (i32, i32, i32)) {
        if self.simulated
            || crate::game_loop::abnormal::is_blocked_from_actions(self.world, npc)
            || self
                .world
                .objects
                .has_component::<crate::model::components::combat::Casting>(&npc)
        {
            return;
        }
        crate::game_loop::combat::abort_attack(self.world, npc);
        ai::set_move_to_intention(self.world, npc, x, y, z);
    }

    /// `npc.setRunning()`.
    pub fn npc_set_running(&mut self, npc: i32) {
        if self.simulated {
            return;
        }
        ai::set_running(self.world, npc);
    }

    /// `Quest.addAttackDesire(npc, target)`: run, then the ATTACK intention
    /// on `target`. Only a `FriendlyNpc` takes the order; the monster AI
    /// reads its victim from the hate list, which callers seed instead.
    pub fn npc_attack_desire(&mut self, npc: i32, target: i32) {
        if self.simulated {
            return;
        }
        ai::set_running(self.world, npc);
        if self.npc_is_friendly(npc) {
            ai::friendly::set_attack_intention(self.world, npc, target);
        }
    }

    /// `npc.teleToLocation(new Location(x, y, z))`, heading 0.
    pub fn npc_teleport(&mut self, npc: i32, (x, y, z): (i32, i32, i32)) {
        if self.simulated {
            return;
        }
        crate::game_loop::npc::relocate_npc(self.world, npc, x, y, z, 0);
    }

    /// `npc.getHeading()`.
    pub fn npc_heading(&self, npc: i32) -> i32 {
        self.world
            .objects
            .get_component::<Position>(&npc)
            .map_or(0, |p| p.heading)
    }

    /// `npc.setHeading(heading)` — server side only; `broadcastInfo` shows it.
    pub fn npc_set_heading(&mut self, npc: i32, heading: i32) {
        if self.simulated {
            return;
        }
        if let Some(p) = self.world.objects.get_component_mut::<Position>(&npc) {
            p.heading = heading;
        }
    }

    /// `npc.broadcastInfo()` — a fresh `NpcInfo` to everyone who sees it.
    pub fn npc_broadcast_info(&mut self, npc: i32) {
        if self.simulated {
            return;
        }
        crate::game_loop::npc::broadcast_npc_info(self.world, npc);
    }

    /// `npc.abortAttack()`.
    pub fn npc_abort_attack(&mut self, npc: i32) {
        if self.simulated {
            return;
        }
        crate::game_loop::combat::abort_attack(self.world, npc);
    }

    /// `npc.asAttackable().addDamageHate(attacker, damage, hate)`. A
    /// `FriendlyNpc` takes none from a playable or another friendly; a zero
    /// hate from a non-player still counts as 1.
    pub fn npc_add_damage_hate(&mut self, npc: i32, attacker: i32, damage: f64, hate: f64) {
        if self.simulated || npc == attacker {
            return;
        }
        let friendly = |oid: i32| {
            self.world
                .objects
                .get_component::<Npc>(&oid)
                .is_some_and(|n| n.friendly_ai(self.world))
        };
        if friendly(npc) && (helpers::is_playable(self.world, attacker) || friendly(attacker)) {
            return;
        }
        let is_player = self
            .world
            .objects
            .has_component::<crate::model::Player>(&attacker);
        if let Some(aggro) = self.world.objects.get_component_mut::<AggroList>(&npc) {
            let entry = aggro.0.entry(attacker).or_default();
            entry.damage += damage;
            entry.hate += if hate == 0.0 && !is_player { 1.0 } else { hate };
        }
    }

    /// `npc.reduceCurrentHp(amount, attacker, null)`.
    pub fn npc_reduce_current_hp(&mut self, npc: i32, amount: f64, attacker: i32) {
        if self.simulated {
            return;
        }
        npc_receive_damage(self.world, npc, attacker, amount, DamageHit::default());
    }

    /// `npc.doDie(killer)`.
    pub fn npc_do_die(&mut self, npc: i32, killer: i32) {
        if self.simulated {
            return;
        }
        crate::game_loop::npc::npc_do_die(self.world, npc, killer);
    }

    /// `npc.setDisplayEffect(state)`.
    pub fn npc_set_display_effect(&mut self, npc: i32, state: i32) {
        if self.simulated {
            return;
        }
        crate::game_loop::admin::effects::set_display_effect(self.world, npc, state);
    }

    /// `new SkillHolder(id, level).getSkill().applyEffects(effector, effected)`.
    pub fn apply_skill_effects(&mut self, skill_id: i32, level: i32, effector: i32, effected: i32) {
        if self.simulated {
            return;
        }
        let Some(skill) = self.world.data.skill_data.get(skill_id, level).cloned() else {
            return;
        };
        crate::game_loop::skills::effects::apply_skill_effects(
            self.world, effector, effected, &skill,
        );
    }

    /// `getEffectList().startAbnormalVisualEffect(ave)` (`on`) or
    /// `stopAbnormalVisualEffect(ave)`, then the visual update: a player's
    /// own and everyone's view, or the NPC's `NpcInfo`. `name` is Java's
    /// `AbnormalVisualEffect` constant; an unknown one does nothing.
    pub fn set_abnormal_visual(&mut self, oid: i32, name: &str, on: bool) {
        use crate::model::components::player::AdminVisuals;
        if self.simulated {
            return;
        }
        let Some(ave) = crate::model::skill::abnormal::abnormal_visual_client_id(name) else {
            return;
        };
        let world = &mut *self.world;
        let mut visuals = world
            .objects
            .get_component::<AdminVisuals>(&oid)
            .cloned()
            .unwrap_or_default();
        visuals.0.retain(|&v| v != ave);
        if on {
            visuals.0.push(ave);
        }
        world.objects.add_components(&oid, visuals);
        if world.objects.has_component::<crate::model::Player>(&oid) {
            crate::game_loop::admin::flags::push_admin_visuals(world, oid);
        } else {
            crate::game_loop::npc::broadcast_npc_info(world, oid);
        }
    }

    /// `object.isInvisible()`.
    pub fn is_invisible(&self, oid: i32) -> bool {
        crate::game_loop::space::visibility::is_hidden(self.world, oid)
    }

    /// `object.setInvisible(invisible)`.
    pub fn set_invisible(&mut self, oid: i32, invisible: bool) {
        if self.simulated {
            return;
        }
        crate::game_loop::space::visibility::set_invisible(self.world, oid, invisible);
    }

    /// `getEffectList().getBuffInfoBySkillId(id).getSkill().getLevel()`.
    pub fn buff_level(&self, oid: i32, skill_id: i32) -> Option<i32> {
        self.world
            .objects
            .get_component::<crate::model::components::skills::Buffs>(&oid)
            .and_then(|b| b.0.iter().find(|e| e.skill_id == skill_id))
            .map(|e| e.skill_level)
    }

    /// `creature.isCastingNow()`.
    pub fn is_casting_now(&self, oid: i32) -> bool {
        self.world
            .objects
            .has_component::<crate::model::components::combat::Casting>(&oid)
    }

    /// `creature.isMovementDisabled()`: crowd control, `isAlikeDead`, and
    /// for an NPC a template that cannot move.
    pub fn is_movement_disabled(&self, oid: i32) -> bool {
        crate::game_loop::skills::abnormal::is_movement_disabled(self.world, oid)
            || helpers::is_alike_dead(self.world, oid)
            || crate::game_loop::npc::npc_template(self.world, oid).is_some_and(|t| !t.can_move)
    }

    /// `creature.getCurrentHpPercent()`: `(int) (hp * 100 / maxHp)`.
    pub fn current_hp_percent(&self, oid: i32) -> i32 {
        self.world
            .objects
            .get_component::<crate::model::components::stats::Vitals>(&oid)
            .map_or(0, |v| {
                (v.cur_hp * 100.0 / f64::from(v.max_hp).max(1.0)) as i32
            })
    }

    /// `creature.getTarget()`'s object id.
    pub fn target_of(&self, oid: i32) -> Option<i32> {
        self.world
            .objects
            .get_component::<crate::model::components::combat::TargetRef>(&oid)
            .and_then(|t| t.0)
    }

    /// `npc.setUndying(undying)`: HP stops at 1 while it holds.
    pub fn set_npc_undying(&mut self, npc: i32, undying: bool) {
        if self.simulated {
            return;
        }
        let mut flags = self
            .world
            .objects
            .get_component::<crate::model::components::player::AdminFlags>(&npc)
            .copied()
            .unwrap_or_default();
        flags.undying = undying;
        self.world.objects.add_components(&npc, flags);
    }

    /// `npc.doCast(skill)`: at the NPC's current target, itself when it has
    /// none.
    pub fn npc_do_cast(&mut self, npc: i32, skill_id: i32, level: i32) -> bool {
        let target = self.target_of(npc).unwrap_or(npc);
        self.npc_cast(npc, target, skill_id, level)
    }

    /// `npc.getAI().getIntention() == Intention.ATTACK`.
    pub fn npc_is_attacking(&self, npc: i32) -> bool {
        self.world
            .objects
            .get_component::<crate::model::npc::NpcAi>(&npc)
            .is_some_and(|ai| ai.intention == crate::model::npc::NpcIntention::Attack)
    }

    /// `npc.getAI().setIntention(Intention.ACTIVE)` (and `IDLE`, which the
    /// NPC AI treats the same): stop following and fall back to the scan.
    pub fn npc_set_active(&mut self, npc: i32) {
        if self.simulated {
            return;
        }
        ai::set_active_intention(self.world, npc);
    }

    /// `GeoEngine.canSeeTarget(a, b)` between two objects' positions.
    pub fn can_see(&self, a: i32, b: i32) -> bool {
        let pos = |oid| crate::game_loop::space::position::pos_of(self.world, oid);
        let (Some((x, y, z)), Some((tx, ty, tz))) = (pos(a), pos(b)) else {
            return false;
        };
        self.world.geo.can_see_target(x, y, z, tx, ty, tz)
    }

    /// `World.forEachVisibleObject(oid, Creature.class, …)`: the living
    /// creatures in `oid`'s region block.
    pub fn visible_creatures(&mut self, oid: i32) -> Vec<i32> {
        crate::game_loop::space::visibility::visible_creatures(self.world, oid)
    }

    /// `giveStoryQuestReward(npc, player)`: with `StoryQuestRewardBuff`, the
    /// NPC trigger-casts the story-quest buff (27580) on the player.
    pub fn give_story_quest_reward(&mut self) {
        if self.simulated || !self.world.cfg.general.story_quest_reward_buff {
            return;
        }
        let Some(skill) = crate::game_loop::skills::skill_by_id(self.world, 27580, 1) else {
            return;
        };
        crate::game_loop::skills::cast::trigger_cast(self.world, self.npc, self.player, skill);
    }

    /// `SkillCaster.triggerCast(caster, target, skill)`.
    pub fn trigger_cast(&mut self, skill_id: i32, level: i32, caster: i32, target: i32) {
        if self.simulated {
            return;
        }
        let Some(skill) = crate::game_loop::skills::skill_by_id(self.world, skill_id, level) else {
            return;
        };
        crate::game_loop::skills::cast::trigger_cast(self.world, caster, target, skill);
    }

    /// `playMovie(player, movie)`; `movie_id` is the `Movie` client id.
    pub fn play_movie(&mut self, player: i32, movie_id: i32) {
        if self.simulated {
            return;
        }
        crate::game_loop::admin::effects::play_movie(self.world, player, movie_id);
    }
}
