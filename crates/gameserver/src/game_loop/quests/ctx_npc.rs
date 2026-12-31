use super::QuestCtx;
use super::load_quest_html;
use crate::game_loop::helpers::client_for_player;
use crate::game_loop::helpers::hp_fraction;
use crate::game_loop::net::broadcast;
use crate::game_loop::npc::cast;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::space::position::pos_of;
use crate::game_loop::space::position::positions_of;
use crate::game_loop::world::World;
use data::model::components::social::Quests;
use data::model::components::stats::Vitals;
use data::model::inventory::{Inventory, ItemInstance};
use data::model::npc::Npc;
use data::model::quest::state;
use data::model::ticks::ms_to_ticks;
use network::server_packets;

const NO_LEVEL_REWARD: &str = "<html><body>You cannot receive quest rewards as your character's level is lower than the minimum required for the quest.</body></html>";
const QUEST_COMPLETED: &str = "<html><body>This quest has already been completed.</body></html>";

impl QuestCtx<'_> {
    pub fn npc_is_spoiled(&self) -> bool {
        self.world
            .comp_is::<Npc>(self.npc, |n| n.spoiler_object_id != 0)
    }

    pub fn npc_spoiler_object_id(&self) -> i32 {
        self.world
            .comp_or(self.npc, 0, |n: &data::model::npc::Npc| n.spoiler_object_id)
    }

    pub fn delete_npc(&mut self) {
        self.delete_npc_of(self.npc);
    }

    /// The NPC's escort goes with it, and a spawn-list NPC respawns after its
    /// line's time.
    pub fn delete_npc_of(&mut self, npc: i32) {
        self.act(|ctx| crate::game_loop::npc::death::delete_me(ctx.world, npc));
    }

    pub fn npc_leaves_saying(&mut self, npc_string_id: i32) {
        if !self.is_oid_dead(self.npc) {
            self.npc_say_of(self.npc, npc_string_id);
            self.delete_npc();
        }
    }

    pub fn spawn_attacker(&mut self, npc_id: i32, random_offset: bool) -> Option<i32> {
        let target = self.player;
        self.spawn_attacker_on(npc_id, random_offset, target)
    }

    pub fn spawn_attacker_on(
        &mut self,
        npc_id: i32,
        random_offset: bool,
        target_oid: i32,
    ) -> Option<i32> {
        let spawned = self.spawn_near_npc(npc_id, random_offset)?;
        crate::game_loop::ai::seed_attack(self.world, spawned, target_oid);
        Some(spawned)
    }

    pub fn owner_servitor(&self) -> Option<i32> {
        crate::game_loop::servitor::first_servitor(self.world, self.player)
    }

    /// The object id of the collar that summoned the pet; a servitor is not a
    /// pet.
    pub fn pet_control_object_id(&self) -> Option<i32> {
        let pet = crate::game_loop::servitor::pet_of(self.world, self.player)?;
        self.world
            .comp_opt::<data::model::components::summons::PetOf>(pet)
            .map(|p| p.collar_object_id)
    }

    /// The summon that landed the blow, else the player.
    pub fn killing_playable(&self) -> i32 {
        if !self.attack_is_summon {
            return self.player;
        }
        crate::game_loop::servitor::first_servitor(self.world, self.player)
            .or_else(|| crate::game_loop::servitor::pet_of(self.world, self.player))
            .unwrap_or(self.player)
    }

    pub fn has_summon(&self) -> bool {
        crate::game_loop::servitor::pet_of(self.world, self.player).is_some()
            || crate::game_loop::servitor::first_servitor(self.world, self.player).is_some()
    }

    fn item_in_bag(&self, item_id: i32) -> Option<&ItemInstance> {
        let bag = self.world.comp_opt::<Inventory>(self.player)?;
        bag.first_of_item(item_id)
    }

    pub fn item_object_id(&self, item_id: i32) -> Option<i32> {
        self.item_in_bag(item_id).map(|item| item.object_id)
    }

    pub fn item_enchant_level(&self, item_id: i32) -> Option<i32> {
        self.item_in_bag(item_id).map(|item| item.enchant_level)
    }

    /// Same instance, and centre to centre within `range` plus both collision
    /// radii; [`Self::in_range_of_npc`] adds no radii.
    pub fn check_if_in_range(&self, other_oid: i32, range: i32, include_z: bool) -> bool {
        use crate::game_loop::helpers::instance_of;
        use data::model::components::space::Collision;
        if instance_of(self.world, self.npc) != instance_of(self.world, other_oid) {
            return false;
        }
        let radius = |oid: i32| self.world.comp_or(oid, 0.0, |c: &Collision| c.radius);
        let reach = f64::from(range) + radius(self.npc) + radius(other_oid);
        self.within(other_oid, reach, include_z)
    }

    /// Centre to centre, no radii, any instance; `include_z` makes it 3D.
    pub fn in_range_of_npc(&self, other_oid: i32, range: i32, include_z: bool) -> bool {
        self.within(other_oid, f64::from(range), include_z)
    }

    pub fn player_in_party_range(&self) -> bool {
        self.in_range_of_npc(self.player, self.world.cfg.character.alt_party_range, true)
    }

    fn within(&self, other_oid: i32, range: f64, include_z: bool) -> bool {
        let Some((a, b)) = positions_of(self.world, self.npc, other_oid) else {
            return false;
        };
        let distance = if include_z {
            a.distance_3d(&b)
        } else {
            a.distance_2d(&b)
        };
        distance <= range
    }

    pub fn npcs_near(&self, npc_id: i32, range: i32) -> Vec<i32> {
        self.world
            .npcs_by_id
            .get(&npc_id)
            .into_iter()
            .flatten()
            .copied()
            .filter(|&oid| {
                oid != self.npc
                    && !crate::game_loop::helpers::is_dead(self.world, oid)
                    && self.in_range_of_npc(oid, range, true)
            })
            .collect()
    }

    pub fn schedule_despawn(&mut self, npc_oid: i32, delay_ms: u64) {
        self.act(|ctx| {
            let fire_at = ctx.world.tick + ms_to_ticks(delay_ms);
            ctx.world
                .scheduler
                .schedule(fire_at, ScheduledTask::DespawnNpc { npc_oid });
        });
    }

    pub fn make_npc_attack(&mut self, target_oid: i32) {
        self.act(|ctx| crate::game_loop::ai::seed_attack(ctx.world, ctx.npc, target_oid));
    }

    pub fn npc_say_text(&mut self, text: &str) {
        self.act(|ctx| crate::game_loop::npc::say::npc_say_text(ctx.world, ctx.npc, text));
    }

    pub fn broadcast_npc_text(&mut self, npc_oid: i32, text: &str) {
        self.act(|ctx| crate::game_loop::npc::say::npc_say_text(ctx.world, npc_oid, text));
    }

    pub fn seed_npc_attack(&mut self, npc_oid: i32, target_oid: i32) {
        self.act(|ctx| crate::game_loop::ai::seed_attack(ctx.world, npc_oid, target_oid));
    }

    /// 0.0 to 1.0. A missing or zero-max target reads as full health, so a
    /// threshold test fails closed.
    pub fn npc_hp_ratio(&self) -> f64 {
        hp_fraction(self.world, self.npc).unwrap_or(1.0)
    }

    /// A real cast with the skill's effects, unlike
    /// [`QuestCtx::cast_visual_at`]. Returns whether it started.
    pub fn npc_cast(
        &mut self,
        caster_oid: i32,
        target_oid: i32,
        skill_id: i32,
        level: i32,
    ) -> bool {
        !self.simulated && cast::cast_skill(self.world, caster_oid, target_oid, skill_id, level)
    }

    /// An unknown skill counts as disabled.
    pub fn npc_skill_disabled(&self, npc: i32, skill_id: i32, level: i32) -> bool {
        crate::game_loop::skills::skill_by_id(self.world, skill_id, level).is_none_or(|skill| {
            crate::game_loop::skills::cast::is_skill_disabled(self.world, npc, &skill)
        })
    }

    pub fn cast_visual_at(
        &self,
        caster_oid: i32,
        target_oid: i32,
        skill_id: i32,
        level: i32,
        hit_time: i32,
        reuse_delay: i32,
    ) {
        if self.simulated {
            return;
        }
        let at = |oid: i32| {
            self.world
                .comp_opt::<data::model::components::space::Position>(oid)
                .map(|p| (oid, p.x, p.y, p.z))
        };
        let (Some(caster), Some(target)) = (at(caster_oid), at(target_oid)) else {
            return;
        };
        let pkt = server_packets::magic_skill_use_raw(
            caster,
            target,
            skill_id,
            level,
            hit_time,
            reuse_delay,
            crate::game_loop::skills::cast::skill_world_position(self.world, caster_oid),
        );
        broadcast::broadcast_from(self.world, caster_oid, &pkt);
    }

    /// Two visual self-casts, on the NPC and on the player.
    pub fn cast_visual(&mut self, skill_id: i32, level: i32) {
        self.act(|ctx| {
            for oid in [ctx.player, ctx.npc] {
                let pos = maybe_position(ctx.world, oid);
                if let Some(pos) = pos {
                    let pkt = server_packets::magic_skill_use_raw(
                        (oid, pos.x, pos.y, pos.z),
                        (oid, pos.x, pos.y, pos.z),
                        skill_id,
                        level,
                        6000,
                        0,
                        crate::game_loop::skills::cast::skill_world_position(ctx.world, oid),
                    );
                    broadcast::broadcast_from(ctx.world, oid, &pkt);
                }
            }
        });
    }

    pub fn is_oid_dead(&self, oid: i32) -> bool {
        self.world.comp_or(oid, true, |v: &Vitals| v.dead)
    }

    pub fn spawn_attacker_at(&mut self, npc_id: i32, x: i32, y: i32, z: i32) -> Option<i32> {
        if self.simulated {
            return None;
        }
        let spawned = spawn_world_npc(self.world, npc_id, x, y, z, -1)?;
        self.link_summoned(spawned);
        crate::game_loop::ai::seed_attack(self.world, spawned, self.player);
        Some(spawned)
    }

    pub fn spawn_near_npc(&mut self, npc_id: i32, random_offset: bool) -> Option<i32> {
        if self.simulated {
            return None;
        }
        let (mut x, mut y, z) = pos_of(self.world, self.npc)?;
        let heading = self.npc_heading(self.npc);
        if random_offset {
            let (dx, dy) = crate::game_loop::npc::spawn::random_spawn_offset(self.world);
            (x, y) = (x + dx, y + dy);
        }
        let spawned = spawn_world_npc(self.world, npc_id, x, y, z, heading)?;
        self.link_summoned(spawned);
        Some(spawned)
    }

    /// The offset is ±50..100 per axis, a despawn delay of 0 never despawns,
    /// and instance 0 is the open world.
    pub fn add_spawn(
        &mut self,
        npc_id: i32,
        (mut x, mut y, z, heading): (i32, i32, i32, i32),
        random_offset: bool,
        despawn_ms: u64,
        instance_id: i32,
    ) -> Option<i32> {
        if self.simulated || (x == 0 && y == 0) {
            return None;
        }
        if random_offset {
            let (dx, dy) = crate::game_loop::npc::spawn::random_spawn_offset(self.world);
            (x, y) = (x + dx, y + dy);
        }
        let spawned = if instance_id > 0 {
            crate::game_loop::space::instances::spawn_npc(
                self.world,
                instance_id,
                npc_id,
                x,
                y,
                z,
                heading,
            )?
        } else {
            spawn_world_npc(self.world, npc_id, x, y, z, heading)?
        };
        if despawn_ms > 0 {
            self.schedule_despawn(spawned, despawn_ms);
        }
        Some(spawned)
    }

    pub fn npc_spawn_point(&self, npc: i32) -> Option<(i32, i32, i32)> {
        self.world.comp_opt::<Npc>(npc).map(|npc| npc.spawn_loc)
    }

    /// (x, y, z, heading)
    pub fn npc_location(&self, npc: i32) -> Option<(i32, i32, i32, i32)> {
        let (x, y, z) = pos_of(self.world, npc)?;
        Some((x, y, z, self.npc_heading(npc)))
    }

    pub fn set_npc_summoner(&mut self, npc: i32, summoner: i32) {
        self.act(|ctx| {
            ctx.world.objects.add_components(
                &npc,
                data::model::components::summons::SummonerRef(summoner),
            );
        });
    }

    /// A runtime spawn carries a placeholder `spawn_ref`, so a spawn line's
    /// parameters count only when the line names this NPC's id and x/y.
    pub fn npc_param(&self, npc: i32, name: &str) -> Option<String> {
        let n = self.world.comp_opt::<Npc>(npc)?;
        let (t, g, l) = n.spawn_ref;
        let line = self
            .world
            .data
            .spawn_data
            .spawns
            .get(t)
            .and_then(|t| t.groups.get(g))
            .and_then(|g| g.npcs.get(l))
            .filter(|d| {
                d.npc_id == n.npc_id
                    && d.loc
                        .is_none_or(|p| (p.x, p.y) == (n.spawn_loc.0, n.spawn_loc.1))
            });
        let instance_line = || {
            let spawn = self
                .world
                .comp_opt::<data::model::components::space::InstanceSpawn>(npc)?;
            let instance = crate::game_loop::helpers::instance_of(self.world, npc);
            let template = self.world.instances.get(instance)?.template_id;
            self.world
                .data
                .instance_templates
                .get(template)?
                .groups
                .get(spawn.group_idx)?
                .npcs
                .get(spawn.npc_idx)?
                .parameters
                .get(name)
        };
        line.and_then(|d| d.parameters.get(name))
            .or_else(instance_line)
            .or_else(|| {
                self.world
                    .data
                    .npc_data
                    .get(n.npc_id)
                    .and_then(|t| t.ai_params.get(name))
            })
            .cloned()
    }

    pub fn npc_param_int(&self, npc: i32, name: &str, default: i32) -> i32 {
        self.npc_param(npc, name)
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    }

    fn npc_change_hands(&mut self, npc: i32, change: impl FnOnce(&mut data::model::npc::Npc)) {
        self.act(|ctx| {
            ctx.world.comp_edit(npc, change);
            crate::game_loop::npc::introduce_npc(ctx.world, npc);
        });
    }

    pub fn npc_set_rhand(&mut self, npc: i32, item_id: i32) {
        self.npc_change_hands(npc, |n| n.rhand_override = Some(item_id));
    }

    pub fn npc_set_lhand(&mut self, npc: i32, item_id: i32) {
        self.npc_change_hands(npc, |n| n.lhand_override = Some(item_id));
    }

    /// 0 for none.
    pub fn npc_summoner(&self, npc: i32) -> i32 {
        self.world.comp_or(
            npc,
            0,
            |s: &data::model::components::summons::SummonerRef| s.0,
        )
    }

    pub fn npc_title(&self, npc: i32) -> String {
        self.world
            .comp_opt::<Npc>(npc)
            .and_then(|n| n.title_override.clone())
            .unwrap_or_default()
    }

    /// `text` of `None` restores the NPC's own title.
    pub fn npc_set_strings(&mut self, npc: i32, name: i32, title: i32, text: Option<String>) {
        self.act(|ctx| {
            if let Some(n) = ctx.world.objects.get_component_mut::<Npc>(&npc) {
                n.name_string = name;
                n.title_string = title;
                n.title_override = text;
            }
            ctx.npc_broadcast_info(npc);
        });
    }

    pub fn set_npc_title(&mut self, npc: i32, title: String) {
        self.act(|ctx| crate::game_loop::npc::set_npc_title(ctx.world, npc, title));
    }

    /// Re-targets this ctx at a random party member in range and returns
    /// whether one was found. `condition` -1 means any STARTED state, else
    /// exactly that cond; the original player is weighted `player_chance`
    /// times.
    pub fn retarget_random_party_member(&mut self, condition: i32, player_chance: i32) -> bool {
        let name = self.script.name();
        let qualifies = |world: &World, oid: i32| {
            world
                .objects
                .get_component::<Quests>(&oid)
                .and_then(|q| q.0.get(name))
                .is_some_and(|qs| {
                    if condition == -1 {
                        qs.state == state::STARTED
                    } else {
                        qs.state == state::STARTED && qs.cond() == condition
                    }
                })
        };
        let killer = self.player;
        let members: Vec<i32> =
            crate::game_loop::party::party_members(self.world, killer).unwrap_or_default();
        let in_range = |world: &World, oid: i32, npc: i32| {
            use crate::game_loop::helpers::instance_of;
            npc == 0
                || (instance_of(world, oid) == instance_of(world, npc)
                    && crate::game_loop::space::distance::within_3d_collision(
                        world,
                        oid,
                        npc,
                        f64::from(world.cfg.character.alt_party_range),
                    ))
        };
        if members.is_empty() {
            return qualifies(self.world, killer) && in_range(self.world, killer, self.npc);
        }
        let mut candidates: Vec<i32> = Vec::new();
        if qualifies(self.world, killer) {
            for _ in 0..player_chance.max(1) {
                candidates.push(killer);
            }
        }
        for &m in &members {
            if m != killer && qualifies(self.world, m) {
                candidates.push(m);
            }
        }
        if candidates.is_empty() {
            return false;
        }
        let pick = *self.world.pick(&candidates);
        if !in_range(self.world, pick, self.npc) {
            return false;
        }
        self.retarget(pick);
        true
    }

    /// Like [`Self::retarget_random_party_member`] but unweighted. Solo, no
    /// range check; in a party, range is measured from the player's target.
    pub fn retarget_random_party_member_on_cond(&mut self, cond: i32) -> bool {
        let name = self.script.name();
        let on_cond = |world: &World, oid: i32| {
            world
                .objects
                .get_component::<Quests>(&oid)
                .and_then(|q| q.0.get(name))
                .is_some_and(|qs| qs.state == state::STARTED && qs.cond() == cond)
        };
        let player = self.player;
        let members: Vec<i32> =
            crate::game_loop::party::party_members(self.world, player).unwrap_or_default();
        if members.is_empty() {
            return on_cond(self.world, player);
        }
        let target = crate::game_loop::combat::target::current(self.world, player)
            .filter(|&t| maybe_position(self.world, t).is_some())
            .unwrap_or(player);
        let instance = crate::game_loop::helpers::instance_of(self.world, player);
        let range = f64::from(self.world.cfg.character.alt_party_range);
        let candidates: Vec<i32> = members
            .into_iter()
            .filter(|&m| {
                on_cond(self.world, m)
                    && crate::game_loop::helpers::instance_of(self.world, m) == instance
                    && crate::game_loop::space::distance::within_3d(self.world, m, target, range)
            })
            .collect();
        if candidates.is_empty() {
            return false;
        }
        let pick = *self.world.pick(&candidates);
        self.retarget(pick);
        true
    }

    pub fn retarget(&mut self, player: i32) {
        self.player = player;
        self.client_id = client_for_player(self.world, player).unwrap_or(0);
    }

    pub fn spawn_bystander_at(&mut self, npc_id: i32, x: i32, y: i32, z: i32) -> Option<i32> {
        if self.simulated {
            return None;
        }
        let spawned = spawn_world_npc(self.world, npc_id, x, y, z, 0)?;
        self.link_summoned(spawned);
        Some(spawned)
    }

    fn link_summoned(&mut self, spawned: i32) {
        use data::model::components::summons::SummonedNpcs;
        let npc = self.npc;
        match self.world.objects.get_component_mut::<SummonedNpcs>(&npc) {
            Some(list) => list.0.push(spawned),
            None => self
                .world
                .objects
                .add_components(&npc, SummonedNpcs(vec![spawned])),
        }
    }

    /// Dead but undecayed NPCs still count.
    pub fn summoned_npc_count(&self) -> usize {
        use data::model::components::summons::SummonedNpcs;
        self.world
            .comp_opt::<SummonedNpcs>(self.npc)
            .map_or(0, |l| {
                l.0.iter()
                    .filter(|oid| self.world.objects.has_component::<Npc>(oid))
                    .count()
            })
    }

    /// 0 when unset.
    pub fn npc_var_int(&self, key: &str) -> i32 {
        self.world
            .comp_opt::<Npc>(self.npc)
            .and_then(|n| n.vars.get(key).copied())
            .unwrap_or(0)
    }

    pub fn set_npc_var_int(&mut self, key: &str, value: i32) {
        self.set_npc_var_int_of(self.npc, key, value);
    }

    pub fn npc_var_int_of(&self, npc: i32, key: &str) -> i32 {
        self.world
            .comp_opt::<Npc>(npc)
            .and_then(|n| n.vars.get(key).copied())
            .unwrap_or(0)
    }

    pub fn set_npc_var_int_of(&mut self, npc: i32, key: &str, value: i32) {
        self.act(|ctx| {
            ctx.world.comp_edit(npc, |n: &mut data::model::npc::Npc| {
                n.vars.insert(key.to_string(), value);
            });
        });
    }

    /// 0 when bare-handed.
    pub fn equipped_weapon_id(&self) -> i32 {
        self.world
            .comp_opt::<Inventory>(self.player)
            .map_or(0, |inv| {
                inv.paperdoll_item_id(data::model::inventory::PaperdollSlot::RHand)
            })
    }

    pub fn is_bare_or_fist_handed(&self) -> bool {
        let weapon = self.equipped_weapon_id();
        if weapon == 0 {
            return true;
        }
        matches!(
            self.world.data.item_data.weapon_type(weapon),
            data::item_data::kinds::WeaponType::Fist | data::item_data::kinds::WeaponType::DualFist
        )
    }

    /// Reaches players within 1250; [`Self::npc_say_known_of`] has no radius.
    pub fn npc_say(&mut self, npc_string_id: i32) {
        self.npc_say_of(self.npc, npc_string_id);
    }

    pub fn npc_say_known_of(&mut self, npc: i32, npc_string_id: i32) {
        self.act(|ctx| crate::game_loop::npc::say::npc_say_known(ctx.world, npc, npc_string_id));
    }

    pub fn npc_say_of(&mut self, npc: i32, npc_string_id: i32) {
        self.act(|ctx| crate::game_loop::npc::say::npc_say(ctx.world, npc, npc_string_id));
    }

    pub fn npc_creature_say(&mut self, npc_string_id: i32, params: &[&str]) {
        self.act(|ctx| {
            crate::game_loop::npc::say::npc_creature_say(
                ctx.world,
                ctx.npc,
                data::enums::ChatType::NpcGeneral,
                npc_string_id,
                params,
            );
        });
    }

    pub fn npc_say_typed(&mut self, npc: i32, chat_type: i32, npc_string_id: i32) {
        self.act(|ctx| {
            crate::game_loop::npc::say::npc_say_typed(ctx.world, npc, chat_type, npc_string_id);
        });
    }

    /// Known in `on_kill` only.
    pub fn npc_overhit_damage(&self) -> Option<f64> {
        self.world
            .comp_opt::<data::model::components::combat::Overhit>(self.npc)
            .map(|o| o.damage)
    }

    pub fn npc_attackers(&self) -> Vec<i32> {
        let Some(list) = self.world.comp_opt::<data::model::npc::AggroList>(self.npc) else {
            return Vec::new();
        };
        list.0
            .keys()
            .copied()
            .filter(|oid| {
                self.world
                    .objects
                    .get_component::<data::model::Player>(oid)
                    .is_some()
            })
            .collect()
    }

    pub fn npc_say_params(&mut self, npc_string_id: i32, params: &[&str]) {
        if self.simulated {
            return;
        }
        let Some(npc_id) = crate::game_loop::npc::say::display_id(self.world, self.npc) else {
            return;
        };
        let pkt = server_packets::npc_say_params(self.npc, npc_id, npc_string_id, params);
        crate::game_loop::npc::say::broadcast_say(self.world, self.npc, 22, &pkt);
    }

    pub fn npc_say_to_player(&mut self, npc_string_id: i32) {
        let Some(npc_id) = crate::game_loop::npc::say::display_id(self.world, self.npc) else {
            return;
        };
        let pkt = server_packets::npc_say(self.npc, npc_id, npc_string_id);
        self.send(pkt);
    }

    pub fn npc_say_typed_to_player(&mut self, chat_type: i32, npc_string_id: i32) {
        let Some(npc_id) = crate::game_loop::npc::say::display_id(self.world, self.npc) else {
            return;
        };
        let pkt = server_packets::npc_say_typed(self.npc, npc_id, chat_type, npc_string_id);
        self.send(pkt);
    }

    fn server_page(&self, name: &str, fallback: &str) -> String {
        let path = format!("{}data/html/{name}", self.world.data.root);
        let page = crate::game_loop::helpers::read_htm_for(self.world, self.player, path);
        page.unwrap_or_else(|| fallback.to_string())
    }

    pub fn no_quest_level_reward_html(&self) -> String {
        self.server_page("noquestlevelreward.html", NO_LEVEL_REWARD)
    }

    pub fn already_completed_html(&self) -> String {
        self.server_page("alreadyCompleted.html", QUEST_COMPLETED)
    }

    pub fn already_completed_daily_html(&self) -> String {
        self.server_page("alreadyCompletedDaily.html", &self.already_completed_html())
    }

    /// Empty when the file is missing.
    pub fn get_htm(&self, filename: &str) -> String {
        load_quest_html(self.world, self.player, &self.script, filename).unwrap_or_default()
    }

    pub fn npc_name(&self) -> String {
        crate::game_loop::npc::npc_template(self.world, self.npc).map_or_default(|t| t.name.clone())
    }

    pub fn item_name(&self, item_id: i32) -> String {
        self.world
            .data
            .item_data
            .get(item_id)
            .map_or_default(|t| t.name.clone())
    }

    pub fn start_quest_timer(&mut self, name: &str, delay_ms: u64) {
        self.start_quest_timer_full(name, delay_ms, self.npc, self.player, false);
    }

    /// 0 for no NPC. A timer bound to an NPC stops when that NPC decays.
    pub fn start_quest_timer_on(&mut self, name: &str, delay_ms: u64, npc: i32) {
        self.start_quest_timer_full(name, delay_ms, npc, self.player, false);
    }

    /// 0 for no NPC or player; a repeating timer runs until cancelled.
    pub fn start_quest_timer_full(
        &mut self,
        name: &str,
        delay_ms: u64,
        npc: i32,
        player: i32,
        repeating: bool,
    ) {
        self.act(|ctx| {
            super::timers::start_quest_timer(
                ctx.world,
                ctx.script.name(),
                name,
                delay_ms,
                npc,
                player,
                repeating,
            );
        });
    }

    pub fn cancel_quest_timer(&mut self, name: &str) {
        let (npc, player) = (self.npc, self.player);
        super::timers::cancel_quest_timer(self.world, self.script.name(), name, npc, player);
    }

    pub fn cancel_quest_timer_on(&mut self, name: &str, npc: i32) {
        let player = self.player;
        super::timers::cancel_quest_timer(self.world, self.script.name(), name, npc, player);
    }

    pub fn cancel_quest_timers(&mut self, name: &str) {
        super::timers::cancel_quest_timers(self.world, self.script.name(), name);
    }
}

fn spawn_world_npc(
    world: &mut World,
    npc_id: i32,
    x: i32,
    y: i32,
    z: i32,
    heading: i32,
) -> Option<i32> {
    let oid = crate::game_loop::npc::spawn::spawn_npc_at(world, npc_id, x, y, z, heading)?;
    crate::game_loop::npc::introduce_npc(world, oid);
    crate::game_loop::walkers::on_npc_spawn(world, oid, npc_id);
    crate::game_loop::npc::minions::spawn_minions(world, oid);
    Some(oid)
}
