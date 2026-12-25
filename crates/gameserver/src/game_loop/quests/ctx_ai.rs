//! The orders an instance script gives an NPC through its [`QuestCtx`]:
//! follow, move-to, run, heading and `broadcastInfo`, hate and damage
//! between NPCs, death, the display effect, a skill's effects applied from
//! the NPC, and a player's movie.

use super::QuestCtx;
use crate::game_loop::combat::{DamageHit, apply_physical_damage};
use crate::game_loop::helpers;
use crate::game_loop::npc::ai;
use crate::game_loop::space::position::region_cell_of;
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

    /// `npc.getAI().setIntention(Intention.FOLLOW, target)` —
    /// `CreatureAI.onIntentionFollow`: refused (silently, an NPC has no client
    /// for the `ActionFailed`) while the NPC cannot cast or is casting, cannot
    /// move, is dead or would follow itself; else `clientStopAutoAttack`
    /// (`AutoAttackStop` when the NPC was in combat) and `startFollow`.
    pub fn npc_follow_intention(&mut self, npc: i32, target: i32) {
        if self.simulated
            || npc == target
            || crate::game_loop::skills::abnormal::all_skills_disabled(self.world, npc)
            || self
                .world
                .objects
                .has_component::<crate::model::components::combat::Casting>(&npc)
            || crate::game_loop::skills::abnormal::is_movement_disabled(self.world, npc)
            || helpers::is_dead(self.world, npc)
        {
            return;
        }
        crate::game_loop::combat::npc_client_stop_auto_attack(self.world, npc);
        ai::follow::start_follow_intention(self.world, npc, target);
    }

    /// `npc.getAI().stopFollow()` and `setIntention(Intention.IDLE)`.
    pub fn npc_stop_follow(&mut self, npc: i32) {
        if self.simulated {
            return;
        }
        ai::follow::give_up(self.world, npc);
    }

    /// `npc.getAI().setIntention(Intention.MOVE_TO, loc)`: refused while the
    /// NPC casts or cannot act, else the swing is aborted and the walk starts.
    pub fn npc_move_to(&mut self, npc: i32, (x, y, z): (i32, i32, i32)) {
        if self.simulated
            || crate::game_loop::skills::abnormal::is_blocked_from_actions(self.world, npc)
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

    /// `Attackable.returnHome()`: the aggro list cleared, then MOVE_TO the
    /// spawn point (the gait is left as it is).
    pub fn npc_return_home(&mut self, npc: i32) {
        if self.simulated {
            return;
        }
        ai::clear_aggro(self.world, npc);
        if let Some(home) = self.npc_spawn_point(npc) {
            self.npc_move_to(npc, home);
        }
    }

    /// `npc.setInvisible(value)`.
    pub fn npc_set_invisible(&mut self, npc: i32, value: bool) {
        if self.simulated {
            return;
        }
        crate::game_loop::space::visibility::set_npc_invisible(self.world, npc, value);
    }

    /// `npc.isInvisible()`.
    pub fn npc_is_invisible(&self, npc: i32) -> bool {
        self.world
            .objects
            .has_component::<crate::model::components::space::HiddenNpc>(&npc)
    }

    /// `npc.removeSeenCreature(creature)`: the sweep takes it for new again.
    pub fn npc_forget_seen(&mut self, npc: i32, creature: i32) {
        use crate::model::components::space::SeenCreatures;
        if let Some(seen) = self.world.objects.get_component_mut::<SeenCreatures>(&npc) {
            seen.0.remove(&creature);
        }
    }

    /// `npc.setRunning()`.
    pub fn npc_set_running(&mut self, npc: i32) {
        if self.simulated {
            return;
        }
        ai::set_running(self.world, npc);
    }

    /// `npc.setWalking()`.
    pub fn npc_set_walking(&mut self, npc: i32) {
        if !self.simulated {
            ai::set_walking(self.world, npc);
        }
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

    /// `Quest.addAttackPlayerDesire(npc, playable)`: 999 hate on the target
    /// (the monster AI attacks from its hate list), then
    /// [`Self::npc_attack_desire`].
    pub fn npc_attack_player_desire(&mut self, npc: i32, target: i32) {
        self.npc_add_damage_hate(npc, target, 0.0, 999.0);
        self.npc_attack_desire(npc, target);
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
        let (Some(region), Some(pkt)) = (
            region_cell_of(self.world, npc),
            crate::game_loop::space::visibility::npc_info_bytes(self.world, npc),
        ) else {
            return;
        };
        let instance = helpers::instance_of(self.world, npc);
        crate::game_loop::net::broadcast::broadcast_near_region_in(
            self.world, region, instance, &pkt,
        );
    }

    /// `npc.broadcastPacket(new OnEventTrigger(emitterId, enabled))`: a
    /// client-side emitter switched on or off for everyone near `npc`.
    pub fn npc_broadcast_event_trigger(&mut self, npc: i32, emitter_id: i32, enabled: bool) {
        if self.simulated {
            return;
        }
        let Some(region) = region_cell_of(self.world, npc) else {
            return;
        };
        let pkt = crate::network::enter_world::event_trigger(emitter_id, enabled);
        let instance = helpers::instance_of(self.world, npc);
        crate::game_loop::net::broadcast::broadcast_near_region_in(
            self.world, region, instance, &pkt,
        );
    }

    /// `npc.sendChannelingEffect(target, state)`.
    pub fn npc_send_channeling_effect(&mut self, npc: i32, target: i32, state: i32) {
        if self.simulated {
            return;
        }
        let Some(region) = region_cell_of(self.world, npc) else {
            return;
        };
        let pkt = crate::network::server_packets::ex_show_channeling_effect(npc, target, state);
        let instance = helpers::instance_of(self.world, npc);
        crate::game_loop::net::broadcast::broadcast_near_region_in(
            self.world, region, instance, &pkt,
        );
    }

    /// `npc.abortAttack()`.
    pub fn npc_abort_attack(&mut self, npc: i32) {
        if self.simulated {
            return;
        }
        crate::game_loop::combat::abort_attack(self.world, npc);
    }

    /// `npc.abortCast()`.
    pub fn npc_abort_cast(&mut self, npc: i32) {
        if !self.simulated {
            crate::game_loop::skills::cast::abort_cast(self.world, npc);
        }
    }

    /// `npc.broadcastSocialAction(id)`.
    pub fn npc_social_action(&mut self, npc: i32, action_id: i32) {
        if !self.simulated {
            let pkt = crate::network::server_packets::social_action(npc, action_id);
            crate::game_loop::net::broadcast::broadcast_from(self.world, npc, &pkt);
        }
    }

    /// `npc.setShowSummonAnimation(true)`, from `on_spawn`: those near see the
    /// NPC appear as one summoned.
    pub fn npc_show_summon_animation(&mut self) {
        if let Some(npc) = self
            .world
            .objects
            .get_component_mut::<crate::model::npc::Npc>(&self.npc)
        {
            npc.show_summon_animation = true;
        }
    }

    /// `npc.stopMove(null)`.
    pub fn npc_stop_move(&mut self, npc: i32) {
        if !self.simulated {
            ai::stop_npc(self.world, npc);
        }
    }

    /// `npc.asAttackable().clearAggroList()`.
    pub fn npc_clear_aggro(&mut self, npc: i32) {
        if !self.simulated {
            ai::clear_aggro(self.world, npc);
        }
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
                .is_some_and(|n| n.friendly_ai(&self.world.data))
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

    /// `npc.reduceCurrentHp(amount, attacker, null)`: the three-argument call,
    /// so the whole `Creature.reduceCurrentHp` (`apply_physical_damage`) —
    /// the hit, the attacker's `sendDamageMessage` (its Olympiad tally
    /// included), the `SiegeFlag` warning — and the `Summon`/`Doppelganger`
    /// received-damage line (`overload`).
    pub fn npc_reduce_current_hp(&mut self, npc: i32, amount: f64, attacker: i32) {
        self.reduce_current_hp(npc, amount, attacker, None);
    }

    /// `npc.reduceCurrentHp(amount, attacker, skill)` with a skill: the same
    /// call, the skill riding along to the damage events and the `onAttack`
    /// it queues.
    pub fn npc_reduce_current_hp_by_skill(
        &mut self,
        npc: i32,
        amount: f64,
        attacker: i32,
        skill: (i32, i32),
    ) {
        self.reduce_current_hp(npc, amount, attacker, Some(skill));
    }

    fn reduce_current_hp(
        &mut self,
        npc: i32,
        amount: f64,
        attacker: i32,
        skill: Option<(i32, i32)>,
    ) {
        if self.simulated {
            return;
        }
        let hit = match skill {
            None => DamageHit {
                overload: true,
                ..DamageHit::default()
            },
            Some((id, level)) => DamageHit {
                magic: self
                    .world
                    .data
                    .skill_data
                    .get(id, level)
                    .is_some_and(|s| s.magic_type == 1),
                skill_id: id,
                overload: true,
                ..DamageHit::SKILL
            },
        };
        // The `onAttack` this hit queues sees this call's skill, not that of
        // a hit the script is answering (Java threads `skill` straight
        // through): a script that halves an NPC on a skill hit, as
        // `FaeronTrainingGrounds` does, would otherwise hear its own null-skill
        // blow as another skill hit and strike again.
        let outer = std::mem::replace(&mut self.world.quest_attack_skill, skill.map(|s| s.0));
        apply_physical_damage(self.world, attacker, npc, amount, hit);
        self.world.quest_attack_skill = outer;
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

    /// `npc.setSeeThroughSilentMove(true)`.
    pub fn npc_sees_silent_move(&mut self, npc: i32) {
        if !self.simulated {
            self.world
                .objects
                .add_components(&npc, crate::model::components::combat::SeesSilentMove);
        }
    }

    /// `npc.setAutoAttackable(true)`.
    pub fn npc_set_auto_attackable(&mut self, npc: i32) {
        if !self.simulated {
            self.world
                .objects
                .add_components(&npc, crate::model::components::combat::AutoAttackableNpc);
        }
    }

    /// `npc.disableCoreAI(true)`.
    pub fn npc_disable_core_ai(&mut self, npc: i32) {
        if !self.simulated {
            self.world
                .objects
                .add_components(&npc, crate::model::components::combat::CoreAiDisabled);
        }
    }

    /// `npc.disableCoreAI(false)`.
    pub fn npc_enable_core_ai(&mut self, npc: i32) {
        if !self.simulated {
            self.world
                .objects
                .remove_component::<crate::model::components::combat::CoreAiDisabled>(&npc);
        }
    }

    /// `npc.isCoreAIDisabled()`.
    pub fn npc_core_ai_disabled(&self, npc: i32) -> bool {
        self.world
            .objects
            .has_component::<crate::model::components::combat::CoreAiDisabled>(&npc)
    }

    /// `npc.asAttackable().setIsRaidMinion(true)`.
    pub fn npc_set_raid_minion(&mut self, npc: i32) {
        if !self.simulated {
            let flag = crate::game_loop::npc::minions::RaidMinion;
            self.world.objects.add_components(&npc, flag);
        }
    }

    /// `npc.setImmobilized(value)`.
    pub fn npc_set_immobilized(&mut self, npc: i32, value: bool) {
        use crate::model::components::combat::Immobilized;
        if self.simulated {
            return;
        }
        if value {
            self.world.objects.add_components(&npc, Immobilized);
        } else {
            self.world.objects.remove_component::<Immobilized>(&npc);
        }
        // `Summon.setImmobilized`'s follow memory.
        if self
            .world
            .objects
            .has_component::<crate::model::components::summons::ServitorOf>(&npc)
        {
            crate::game_loop::servitor::set_immobilized_follow(self.world, npc, value);
        }
    }

    /// `DecayTaskManager.cancel(npc)`: the corpse stays until a script
    /// removes it.
    pub fn npc_cancel_decay(&mut self, npc: i32) {
        if self.simulated {
            return;
        }
        if let Some(n) = self.world.objects.get_component_mut::<Npc>(&npc) {
            n.decay_at_tick = crate::game_loop::npc::NO_DECAY;
        }
    }

    /// `npc.asAttackable().getMostHated()`.
    pub fn npc_most_hated(&self, npc: i32) -> Option<i32> {
        self.world
            .objects
            .get_component::<AggroList>(&npc)
            .and_then(AggroList::most_hated)
    }

    /// `npc.getEffectList().startAbnormalVisualEffect(visual)`, or
    /// `stopAbnormalVisualEffect`; `visual` is the client id. A player does as
    /// well as an NPC.
    pub fn npc_set_abnormal_visual(&mut self, npc: i32, visual: i16, on: bool) {
        use crate::model::components::player::AdminVisuals;
        if self.simulated {
            return;
        }
        let objects = &mut self.world.objects;
        let mut pinned = objects
            .get_component::<AdminVisuals>(&npc)
            .map_or_else(Vec::new, |v| v.0.clone());
        pinned.retain(|&v| v != visual);
        if on {
            pinned.push(visual);
        }
        objects.add_components(&npc, AdminVisuals(pinned));
        if helpers::is_playable(self.world, npc) {
            crate::game_loop::admin::flags::push_admin_visuals(self.world, npc);
        } else {
            crate::game_loop::npc::introduce_npc(self.world, npc);
        }
    }

    /// `npc.setInvul(value)`.
    pub fn npc_set_invul(&mut self, npc: i32, value: bool) {
        if self.simulated {
            return;
        }
        crate::game_loop::npc::set_invul(self.world, npc, value);
    }

    /// `npc.setTargetable(value)`: whoever had it as their target lets it go
    /// and stops their blow or cast. The client has the state from `NpcInfo`
    /// alone, so a change goes out to all around (Java tells only those who
    /// come later).
    pub fn npc_set_targetable(&mut self, npc: i32, value: bool) {
        use crate::model::components::player::AdminFlags;
        if self.simulated {
            return;
        }
        let before = crate::game_loop::combat::target::is_targetable(self.world, npc);
        if !value && before {
            // Players and NPCs alike (`forEachVisibleObject(this,
            // Creature.class, …)`); an attackable holder's `setTarget(null)`
            // strikes the NPC off its aggro list.
            let mut holders =
                crate::game_loop::combat::target::release_target_holders(self.world, npc);
            holders.extend(crate::game_loop::npc::ai::hate::release_npc_target_holders(
                self.world, npc,
            ));
            for holder in holders {
                crate::game_loop::combat::abort_attack(self.world, holder);
                crate::game_loop::skills::cast::abort_cast(self.world, holder);
            }
        }
        match self.world.objects.get_component_mut::<AdminFlags>(&npc) {
            Some(f) => {
                f.untargetable = !value;
                f.targetable_forced = value;
            }
            None => self.world.objects.add_components(
                &npc,
                AdminFlags {
                    untargetable: !value,
                    targetable_forced: value,
                    ..Default::default()
                },
            ),
        }
        if crate::game_loop::combat::target::is_targetable(self.world, npc) != before {
            crate::game_loop::npc::introduce_npc(self.world, npc);
        }
    }

    /// `object.isTargetable()`.
    pub fn is_targetable(&self, oid: i32) -> bool {
        crate::game_loop::combat::target::is_targetable(self.world, oid)
    }

    /// `npc.setRandomWalking(false)` and
    /// `npc.asAttackable().setCanReturnToSpawnPoint(false)`: it goes where the
    /// script sends it, and stays there.
    pub fn npc_stay_put(&mut self, npc: i32) {
        use crate::game_loop::npc::spawn_scripts::SpawnActivity;
        if self.simulated {
            return;
        }
        let random_animation = self.npc_random_animation(npc);
        self.world.objects.add_components(
            &npc,
            SpawnActivity {
                random_walk: false,
                random_animation,
                return_home: false,
            },
        );
    }

    /// `npc.setRandomWalking(value)`; an NPC that walks about goes home again
    /// when it has strayed.
    pub fn npc_set_random_walking(&mut self, npc: i32, value: bool) {
        use crate::game_loop::npc::spawn_scripts::SpawnActivity;
        if self.simulated {
            return;
        }
        let random_animation = self.npc_random_animation(npc);
        self.world.objects.add_components(
            &npc,
            SpawnActivity {
                random_walk: value,
                random_animation,
                return_home: true,
            },
        );
    }

    /// `npc.isRandomAnimationEnabled()`: the spawn's override if any, else
    /// the template's flag.
    fn npc_random_animation(&self, npc: i32) -> bool {
        let template_flag = self
            .world
            .objects
            .get_component::<Npc>(&npc)
            .is_some_and(|n| n.random_animation(&self.world.data));
        crate::game_loop::npc::spawn_scripts::random_animation_enabled(
            self.world,
            npc,
            template_flag,
        )
    }

    /// `npc.setRandomAnimation(false)`.
    pub fn npc_no_random_animation(&mut self, npc: i32) {
        use crate::game_loop::npc::spawn_scripts::SpawnActivity;
        if self.simulated {
            return;
        }
        let was = self.world.objects.get_component::<SpawnActivity>(&npc);
        let random_walk = match was {
            Some(activity) => activity.random_walk,
            None => {
                crate::game_loop::npc::npc_template(self.world, npc).is_some_and(|t| t.random_walk)
            }
        };
        let return_home = was.is_none_or(|a| a.return_home);
        self.world.objects.add_components(
            &npc,
            SpawnActivity {
                random_walk,
                random_animation: false,
                return_home,
            },
        );
    }

    /// `WalkingManager.getInstance().startMoving(npc, route)`.
    pub fn npc_start_route(&mut self, npc: i32, route: &str) {
        if !self.simulated {
            crate::game_loop::npc::walkers::start_route(self.world, npc, route);
        }
    }

    /// `WalkingManager.getInstance().cancelMoving(npc)`.
    pub fn npc_cancel_route(&mut self, npc: i32) {
        if !self.simulated {
            crate::game_loop::npc::walkers::cancel_route(self.world, npc);
        }
    }

    /// Whom a `FriendlyNpc` is fighting: the target of its ATTACK intention.
    pub fn npc_prey(&self, npc: i32) -> Option<i32> {
        self.world
            .objects
            .get_component::<crate::model::npc::NpcAi>(&npc)
            .filter(|ai| ai.intention == crate::model::npc::NpcIntention::Attack && ai.target != 0)
            .map(|ai| ai.target)
    }

    /// `creature.stopSkillEffects(skill)`.
    pub fn stop_skill_effects(&mut self, oid: i32, skill_id: i32) {
        if !self.simulated {
            crate::game_loop::skills::effects::handle_buff_expire(self.world, oid, skill_id);
        }
    }

    /// `creature.isAffectedBySkill(skillId)`.
    pub fn is_affected_by_skill(&self, oid: i32, skill_id: i32) -> bool {
        self.world
            .objects
            .get_component::<crate::model::components::skills::Buffs>(&oid)
            .is_some_and(|b| b.0.iter().any(|b| b.skill_id == skill_id))
    }

    /// `creature.getCurrentHpPercent()` as a fraction; 0 for one that has
    /// left the world.
    pub fn hp_fraction_of(&self, oid: i32) -> f64 {
        helpers::hp_fraction(self.world, oid).unwrap_or(0.0)
    }

    /// `creature.getCurrentMpPercent()` as a fraction.
    pub fn mp_fraction_of(&self, oid: i32) -> f64 {
        self.world
            .objects
            .get_component::<crate::model::components::stats::Vitals>(&oid)
            .filter(|v| v.max_mp > 0)
            .map_or(0.0, |v| v.cur_mp / f64::from(v.max_mp))
    }

    /// `creature.setCurrentHp(maxHp * fraction + currentHp)`, up to the
    /// maximum.
    pub fn restore_hp_fraction(&mut self, oid: i32, fraction: f64) {
        use crate::model::components::stats::Vitals;
        if self.simulated {
            return;
        }
        let Some(v) = self
            .world
            .objects
            .get_component_mut::<Vitals>(&oid)
            .filter(|v| !v.dead)
        else {
            return;
        };
        let max = f64::from(v.max_hp);
        v.cur_hp = (v.cur_hp + max * fraction).min(max);
        if helpers::is_playable(self.world, oid) {
            crate::game_loop::skills::effects::broadcast_vitals(self.world, oid);
        } else {
            crate::game_loop::skills::instant::broadcast_hp_bar(self.world, oid, 0);
        }
    }

    /// `npc.setCurrentHp(npc.getMaxHp() * share)`.
    pub fn npc_set_hp_share(&mut self, npc: i32, share: f64) {
        use crate::model::components::stats::Vitals;
        if let Some(v) = self.world.objects.get_component_mut::<Vitals>(&npc) {
            v.cur_hp = f64::from(v.max_hp) * share;
        }
        crate::game_loop::skills::instant::broadcast_hp_bar(self.world, npc, 0);
    }

    /// `npc.doCast(skill)`: on the NPC itself for a `SELF` skill, else on
    /// `target`.
    pub fn npc_do_cast(&mut self, npc: i32, target: i32, (id, level): (i32, i32)) -> bool {
        let on_self = self
            .world
            .data
            .skill_data
            .get(id, level)
            .is_some_and(|s| s.target_type == crate::model::skill::target::TargetType::Self_);
        self.npc_cast(npc, if on_self { npc } else { target }, id, level)
    }

    /// `npc.setUndying(value)`.
    pub fn npc_set_undying(&mut self, npc: i32, value: bool) {
        use crate::model::components::player::AdminFlags;
        if self.simulated {
            return;
        }
        match self.world.objects.get_component_mut::<AdminFlags>(&npc) {
            Some(f) => f.undying = value,
            None => self.world.objects.add_components(
                &npc,
                AdminFlags {
                    undying: value,
                    ..Default::default()
                },
            ),
        }
    }

    /// `npc.doAutoAttack(target)`: one blow from where it stands.
    pub fn npc_do_auto_attack(&mut self, npc: i32, target: i32) {
        if self.simulated {
            return;
        }
        crate::game_loop::combat::attack::do_auto_attack(self.world, npc, target);
    }

    /// `npc.getMaxHp()`, 0 without vitals.
    pub fn npc_max_hp(&self, npc: i32) -> f64 {
        self.world
            .objects
            .get_component::<crate::model::components::stats::Vitals>(&npc)
            .map_or(0.0, |v| f64::from(v.max_hp))
    }

    /// `player.getTarget()`'s object id.
    pub fn player_target(&self) -> Option<i32> {
        crate::game_loop::combat::target::current(self.world, self.player)
    }

    /// `npc.getTarget()`'s object id.
    pub fn npc_target(&self, npc: i32) -> Option<i32> {
        crate::game_loop::combat::target::current(self.world, npc)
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

    /// `GeoEngine.canSeeTarget(a, b)` between two objects.
    pub fn can_see(&self, a: i32, b: i32) -> bool {
        let pos = |oid| crate::game_loop::space::position::maybe_position(self.world, oid);
        let (Some(from), Some(to)) = (pos(a), pos(b)) else {
            return false;
        };
        crate::game_loop::space::position::can_see_object(self.world, a, &from, b, &to)
    }

    /// `SkillCaster.triggerCast(npc, player, skill)`.
    pub fn npc_trigger_cast_on_player(&mut self, skill_id: i32, level: i32) {
        self.npc_trigger_cast(self.player, skill_id, level);
    }

    /// `SkillCaster.triggerCast(npc, target, skill)`: the in-context NPC
    /// applies the skill at once, no cast time.
    pub fn npc_trigger_cast(&mut self, target: i32, skill_id: i32, level: i32) {
        if self.simulated {
            return;
        }
        let Some(skill) = crate::game_loop::skills::skill_by_id(self.world, skill_id, level) else {
            return;
        };
        crate::game_loop::skills::cast::trigger_cast(self.world, self.npc, target, skill);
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

    /// `playMovie(player, movie)`; `movie_id` is the `Movie` client id.
    pub fn play_movie(&mut self, player: i32, movie_id: i32) {
        if self.simulated {
            return;
        }
        crate::game_loop::admin::effects::play_movie(self.world, player, movie_id);
    }

    /// `playMovie(List|Set<Player>, movie)`: one movie shared by `players`, so
    /// an Esc vote of half of them ends it for all.
    pub fn play_movie_group(&mut self, players: &[i32], movie_id: i32) {
        if self.simulated {
            return;
        }
        crate::game_loop::admin::effects::play_movie_group(self.world, players, movie_id);
    }
}
