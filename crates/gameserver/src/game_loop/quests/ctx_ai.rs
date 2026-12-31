use super::QuestCtx;
use crate::game_loop::combat::{DamageHit, apply_physical_damage};
use crate::game_loop::helpers;
use crate::game_loop::npc::ai;
use crate::game_loop::skills::effects;
use crate::game_loop::space::position::region_cell_of;
use crate::game_loop::space::visibility;
use bevy_ecs::component::Component;
use data::model::components::space::Position;
use data::model::npc::{AggroList, Npc};

impl QuestCtx<'_> {
    pub fn npc_start_follow(&mut self, npc: i32, target: i32) {
        self.act(|ctx| ai::follow::start_follow(ctx.world, npc, target));
    }

    pub fn npc_follow_intention(&mut self, npc: i32, target: i32) {
        if self.simulated
            || npc == target
            || crate::game_loop::skills::abnormal::all_skills_disabled(self.world, npc)
            || self
                .world
                .has::<data::model::components::combat::Casting>(npc)
            || crate::game_loop::skills::abnormal::is_movement_disabled(self.world, npc)
            || helpers::is_dead(self.world, npc)
        {
            return;
        }
        crate::game_loop::combat::npc_client_stop_auto_attack(self.world, npc);
        ai::follow::start_follow_intention(self.world, npc, target);
    }

    pub fn npc_stop_follow(&mut self, npc: i32) {
        self.act(|ctx| ai::follow::give_up(ctx.world, npc));
    }

    pub fn npc_move_to(&mut self, npc: i32, (x, y, z): (i32, i32, i32)) {
        if self.simulated
            || crate::game_loop::skills::abnormal::is_blocked_from_actions(self.world, npc)
            || self
                .world
                .has::<data::model::components::combat::Casting>(npc)
        {
            return;
        }
        crate::game_loop::combat::abort_attack(self.world, npc);
        ai::set_move_to_intention(self.world, npc, x, y, z);
    }

    pub fn npc_return_home(&mut self, npc: i32) {
        self.act(|ctx| {
            ai::clear_aggro(ctx.world, npc);
            if let Some(home) = ctx.npc_spawn_point(npc) {
                ctx.npc_move_to(npc, home);
            }
        });
    }

    pub fn npc_set_invisible(&mut self, npc: i32, value: bool) {
        self.act(|ctx| visibility::set_npc_invisible(ctx.world, npc, value));
    }

    pub fn npc_is_invisible(&self, npc: i32) -> bool {
        self.world
            .has::<data::model::components::space::HiddenNpc>(npc)
    }

    pub fn npc_forget_seen(&mut self, npc: i32, creature: i32) {
        use data::model::components::space::SeenCreatures;
        if let Some(seen) = self.world.objects.get_component_mut::<SeenCreatures>(&npc) {
            seen.0.remove(&creature);
        }
    }

    pub fn npc_set_running(&mut self, npc: i32) {
        self.act(|ctx| ai::set_running(ctx.world, npc));
    }

    pub fn npc_set_walking(&mut self, npc: i32) {
        self.act(|ctx| ai::set_walking(ctx.world, npc));
    }

    /// Only a `FriendlyNpc` takes this order; monsters pick victims from the
    /// hate list, so seed that instead.
    pub fn npc_attack_desire(&mut self, npc: i32, target: i32) {
        self.act(|ctx| {
            ai::set_running(ctx.world, npc);
            if ctx.npc_is_friendly(npc) {
                ai::friendly::set_attack_intention(ctx.world, npc, target);
            }
        });
    }

    pub fn npc_attack_player_desire(&mut self, npc: i32, target: i32) {
        self.npc_add_damage_hate(npc, target, 0.0, 999.0);
        self.npc_attack_desire(npc, target);
    }

    pub fn npc_teleport(&mut self, npc: i32, (x, y, z): (i32, i32, i32)) {
        self.act(|ctx| crate::game_loop::npc::relocate_npc(ctx.world, npc, x, y, z, 0));
    }

    pub fn npc_heading(&self, npc: i32) -> i32 {
        self.world.comp_or(npc, 0, |p: &Position| p.heading)
    }

    /// Server side only; the client sees it after `npc_broadcast_info`.
    pub fn npc_set_heading(&mut self, npc: i32, heading: i32) {
        self.act(|ctx| {
            crate::game_loop::space::position::set_heading(ctx.world, npc, heading);
        });
    }

    fn broadcast_near_npc(&mut self, npc: i32, pkt: &[u8]) {
        let Some(region) = region_cell_of(self.world, npc) else {
            return;
        };
        self.act(|ctx| {
            let instance = helpers::instance_of(ctx.world, npc);
            crate::game_loop::net::broadcast::broadcast_near_region_in(
                ctx.world, region, instance, pkt,
            );
        });
    }

    pub fn npc_broadcast_info(&mut self, npc: i32) {
        if let Some(pkt) = visibility::npc_info_bytes(self.world, npc) {
            self.broadcast_near_npc(npc, &pkt);
        }
    }

    pub fn npc_broadcast_event_trigger(&mut self, npc: i32, emitter_id: i32, enabled: bool) {
        let pkt = network::enter_world::event_trigger(emitter_id, enabled);
        self.broadcast_near_npc(npc, &pkt);
    }

    pub fn npc_send_channeling_effect(&mut self, npc: i32, target: i32, state: i32) {
        if self.simulated {
            return;
        }
        let Some(region) = region_cell_of(self.world, npc) else {
            return;
        };
        let pkt = network::server_packets::ex_show_channeling_effect(npc, target, state);
        let instance = helpers::instance_of(self.world, npc);
        crate::game_loop::net::broadcast::broadcast_near_region_in(
            self.world, region, instance, &pkt,
        );
    }

    pub fn npc_abort_attack(&mut self, npc: i32) {
        self.act(|ctx| crate::game_loop::combat::abort_attack(ctx.world, npc));
    }

    pub fn npc_abort_cast(&mut self, npc: i32) {
        self.act(|ctx| crate::game_loop::skills::cast::abort_cast(ctx.world, npc));
    }

    pub fn npc_social_action(&mut self, npc: i32, action_id: i32) {
        self.act(|ctx| {
            let pkt = network::server_packets::social_action(npc, action_id);
            crate::game_loop::net::broadcast::broadcast_from(ctx.world, npc, &pkt);
        });
    }

    pub fn npc_show_summon_animation(&mut self) {
        if let Some(npc) = self
            .world
            .objects
            .get_component_mut::<data::model::npc::Npc>(&self.npc)
        {
            npc.show_summon_animation = true;
        }
    }

    pub fn npc_stop_move(&mut self, npc: i32) {
        self.act(|ctx| ai::stop_npc(ctx.world, npc));
    }

    pub fn npc_clear_aggro(&mut self, npc: i32) {
        self.act(|ctx| ai::clear_aggro(ctx.world, npc));
    }

    /// A `FriendlyNpc` takes no hate from a playable or another friendly; zero
    /// hate from a non-player counts as 1.
    pub fn npc_add_damage_hate(&mut self, npc: i32, attacker: i32, damage: f64, hate: f64) {
        if self.simulated || npc == attacker {
            return;
        }
        let friendly = |oid: i32| {
            self.world
                .comp_is::<Npc>(oid, |n| n.friendly_ai(&self.world.data))
        };
        if friendly(npc) && (helpers::is_playable(self.world, attacker) || friendly(attacker)) {
            return;
        }
        let is_player = self.world.has::<data::model::Player>(attacker);
        if let Some(aggro) = self.world.objects.get_component_mut::<AggroList>(&npc) {
            let entry = aggro.0.entry(attacker).or_default();
            entry.damage += damage;
            entry.hate += if hate == 0.0 && !is_player { 1.0 } else { hate };
        }
    }

    pub fn npc_reduce_current_hp(&mut self, npc: i32, amount: f64, attacker: i32) {
        self.reduce_current_hp(npc, amount, attacker, None);
    }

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
        // The queued `onAttack` must see this call's skill, not that of the hit
        // being answered, or a script can take its own blow for another skill
        // hit and strike again.
        let outer = std::mem::replace(&mut self.world.quest_attack_skill, skill.map(|s| s.0));
        apply_physical_damage(self.world, attacker, npc, amount, hit);
        self.world.quest_attack_skill = outer;
    }

    pub fn npc_do_die(&mut self, npc: i32, killer: i32) {
        self.act(|ctx| crate::game_loop::npc::death::npc_do_die(ctx.world, npc, killer));
    }

    pub fn npc_set_display_effect(&mut self, npc: i32, state: i32) {
        self.act(|ctx| crate::game_loop::admin::effects::set_display_effect(ctx.world, npc, state));
    }

    fn npc_mark(&mut self, npc: i32, mark: impl Component) {
        self.act(|ctx| ctx.world.objects.add_components(&npc, mark));
    }

    pub fn npc_sees_silent_move(&mut self, npc: i32) {
        self.npc_mark(npc, data::model::components::combat::SeesSilentMove);
    }

    pub fn npc_set_auto_attackable(&mut self, npc: i32) {
        self.npc_mark(npc, data::model::components::combat::AutoAttackableNpc);
    }

    pub fn npc_disable_core_ai(&mut self, npc: i32) {
        self.npc_mark(npc, data::model::components::combat::CoreAiDisabled);
    }

    pub fn npc_enable_core_ai(&mut self, npc: i32) {
        self.act(|ctx| {
            ctx.world
                .objects
                .remove_component::<data::model::components::combat::CoreAiDisabled>(&npc)
        });
    }

    pub fn npc_core_ai_disabled(&self, npc: i32) -> bool {
        self.world
            .has::<data::model::components::combat::CoreAiDisabled>(npc)
    }

    pub fn npc_set_raid_minion(&mut self, npc: i32) {
        self.act(|ctx| {
            let flag = crate::game_loop::npc::minions::RaidMinion;
            ctx.world.objects.add_components(&npc, flag);
        });
    }

    pub fn npc_set_immobilized(&mut self, npc: i32, value: bool) {
        use data::model::components::combat::Immobilized;
        if self.simulated {
            return;
        }
        if value {
            self.world.objects.add_components(&npc, Immobilized);
        } else {
            self.world.objects.remove_component::<Immobilized>(&npc);
        }
        if self
            .world
            .has::<data::model::components::summons::ServitorOf>(npc)
        {
            crate::game_loop::servitor::set_immobilized_follow(self.world, npc, value);
        }
    }

    pub fn npc_cancel_decay(&mut self, npc: i32) {
        self.act(|ctx| {
            ctx.world.comp_edit(npc, |n: &mut Npc| {
                n.decay_at_tick = crate::game_loop::npc::death::NO_DECAY;
            });
        });
    }

    pub fn npc_most_hated(&self, npc: i32) -> Option<i32> {
        self.world
            .comp_opt::<AggroList>(npc)
            .and_then(AggroList::most_hated)
    }

    pub fn npc_set_abnormal_visual(&mut self, npc: i32, visual: i16, on: bool) {
        use data::model::components::player::AdminVisuals;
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

    pub fn npc_set_invul(&mut self, npc: i32, value: bool) {
        self.act(|ctx| crate::game_loop::npc::set_invul(ctx.world, npc, value));
    }

    pub fn npc_set_targetable(&mut self, npc: i32, value: bool) {
        use data::model::components::player::AdminFlags;
        if self.simulated {
            return;
        }
        let before = crate::game_loop::combat::target::is_targetable(self.world, npc);
        if !value && before {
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

    pub fn is_targetable(&self, oid: i32) -> bool {
        crate::game_loop::combat::target::is_targetable(self.world, oid)
    }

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

    fn npc_random_animation(&self, npc: i32) -> bool {
        let template_flag = self
            .world
            .comp_is::<Npc>(npc, |n| n.random_animation(&self.world.data));
        crate::game_loop::npc::spawn_scripts::random_animation_enabled(
            self.world,
            npc,
            template_flag,
        )
    }

    pub fn npc_no_random_animation(&mut self, npc: i32) {
        use crate::game_loop::npc::spawn_scripts::SpawnActivity;
        if self.simulated {
            return;
        }
        let was = self.world.comp_opt::<SpawnActivity>(npc);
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

    pub fn npc_start_route(&mut self, npc: i32, route: &str) {
        self.act(|ctx| crate::game_loop::npc::walkers::start_route(ctx.world, npc, route));
    }

    pub fn npc_cancel_route(&mut self, npc: i32) {
        self.act(|ctx| crate::game_loop::npc::walkers::cancel_route(ctx.world, npc));
    }

    pub fn npc_prey(&self, npc: i32) -> Option<i32> {
        self.world
            .comp_opt::<data::model::npc::NpcAi>(npc)
            .filter(|ai| ai.intention == data::model::npc::NpcIntention::Attack && ai.target != 0)
            .map(|ai| ai.target)
    }

    pub fn stop_skill_effects(&mut self, oid: i32, skill_id: i32) {
        self.act(|ctx| effects::handle_buff_expire(ctx.world, oid, skill_id));
    }

    pub fn is_affected_by_skill(&self, oid: i32, skill_id: i32) -> bool {
        self.world
            .comp_is::<data::model::components::skills::Buffs>(oid, |b| {
                b.0.iter().any(|b| b.skill_id == skill_id)
            })
    }

    /// 0 for one that has left the world.
    pub fn hp_fraction_of(&self, oid: i32) -> f64 {
        helpers::hp_fraction(self.world, oid).unwrap_or(0.0)
    }

    pub fn mp_fraction_of(&self, oid: i32) -> f64 {
        self.world
            .comp_opt::<data::model::components::stats::Vitals>(oid)
            .filter(|v| v.max_mp > 0)
            .map_or(0.0, |v| v.cur_mp / f64::from(v.max_mp))
    }

    pub fn restore_hp_fraction(&mut self, oid: i32, fraction: f64) {
        use data::model::components::stats::Vitals;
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
            crate::game_loop::skills::instant::heal::broadcast_hp_bar(self.world, oid, 0);
        }
    }

    pub fn npc_set_hp_share(&mut self, npc: i32, share: f64) {
        use data::model::components::stats::Vitals;
        if let Some(v) = self.world.objects.get_component_mut::<Vitals>(&npc) {
            v.cur_hp = f64::from(v.max_hp) * share;
        }
        crate::game_loop::skills::instant::heal::broadcast_hp_bar(self.world, npc, 0);
    }

    pub fn npc_do_cast(&mut self, npc: i32, target: i32, (id, level): (i32, i32)) -> bool {
        let on_self = self
            .world
            .data
            .skill_data
            .get(id, level)
            .is_some_and(|s| s.target_type == data::model::skill::target::TargetType::Self_);
        self.npc_cast(npc, if on_self { npc } else { target }, id, level)
    }

    pub fn npc_set_undying(&mut self, npc: i32, value: bool) {
        use data::model::components::player::AdminFlags;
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

    pub fn npc_do_auto_attack(&mut self, npc: i32, target: i32) {
        self.act(|ctx| crate::game_loop::combat::attack::do_auto_attack(ctx.world, npc, target));
    }

    pub fn npc_max_hp(&self, npc: i32) -> f64 {
        self.world
            .comp_or(npc, 0.0, |v: &data::model::components::stats::Vitals| {
                f64::from(v.max_hp)
            })
    }

    pub fn player_target(&self) -> Option<i32> {
        crate::game_loop::combat::target::current(self.world, self.player)
    }

    pub fn npc_target(&self, npc: i32) -> Option<i32> {
        crate::game_loop::combat::target::current(self.world, npc)
    }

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

    pub fn npc_is_attacking(&self, npc: i32) -> bool {
        self.world.comp_is::<data::model::npc::NpcAi>(npc, |ai| {
            ai.intention == data::model::npc::NpcIntention::Attack
        })
    }

    pub fn npc_set_active(&mut self, npc: i32) {
        self.act(|ctx| ai::set_active_intention(ctx.world, npc));
    }

    pub fn can_see(&self, a: i32, b: i32) -> bool {
        let pos = |oid| crate::game_loop::space::position::maybe_position(self.world, oid);
        let (Some(from), Some(to)) = (pos(a), pos(b)) else {
            return false;
        };
        crate::game_loop::space::position::can_see_object(self.world, a, &from, b, &to)
    }

    pub fn npc_trigger_cast_on_player(&mut self, skill_id: i32, level: i32) {
        self.npc_trigger_cast(self.player, skill_id, level);
    }

    pub fn npc_trigger_cast(&mut self, target: i32, skill_id: i32, level: i32) {
        if self.simulated {
            return;
        }
        let Some(skill) = crate::game_loop::skills::skill_by_id(self.world, skill_id, level) else {
            return;
        };
        crate::game_loop::skills::cast::trigger_cast(self.world, self.npc, target, skill);
    }

    pub fn give_story_quest_reward(&mut self) {
        if self.simulated || !self.world.cfg.general.story_quest_reward_buff {
            return;
        }
        let Some(skill) = crate::game_loop::skills::skill_by_id(self.world, 27580, 1) else {
            return;
        };
        crate::game_loop::skills::cast::trigger_cast(self.world, self.npc, self.player, skill);
    }

    pub fn play_movie(&mut self, player: i32, movie_id: i32) {
        self.act(|ctx| crate::game_loop::admin::effects::play_movie(ctx.world, player, movie_id));
    }

    /// One movie shared by `players`: an Esc vote of half of them ends it for
    /// all.
    pub fn play_movie_group(&mut self, players: &[i32], movie_id: i32) {
        self.act(|ctx| {
            crate::game_loop::admin::effects::play_movie_group(ctx.world, players, movie_id);
        });
    }
}
