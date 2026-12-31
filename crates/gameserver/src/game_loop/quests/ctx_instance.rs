use super::QuestCtx;
use crate::game_loop::helpers::{instance_of, is_dead};
use crate::game_loop::npc::npc_id_of;
use crate::game_loop::space::instances;
use crate::game_loop::space::position::{maybe_position, region_cell_of};
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::instance_data::TemplateParam;
use data::model::components::space::Position;
use data::model::region::RegionKey;

struct Viewpoint {
    oid: i32,
    region: RegionKey,
    at: Position,
    instance: i32,
}

impl Viewpoint {
    fn of(world: &World, oid: i32) -> Option<Self> {
        Some(Self {
            oid,
            region: region_cell_of(world, oid)?,
            at: maybe_position(world, oid)?,
            instance: instance_of(world, oid),
        })
    }

    fn sees(&self, world: &World, other: i32, range: Option<i32>) -> bool {
        let near = |range: i32| {
            maybe_position(world, other)
                .is_some_and(|there| self.at.distance_3d(&there) <= f64::from(range))
        };
        other != self.oid && instance_of(world, other) == self.instance && range.is_none_or(near)
    }
}

impl QuestCtx<'_> {
    /// 0 outside any instance. An NPC that has left the world still answers
    /// with the instance it was spawned into (NPC ids are never reused).
    pub fn npc_instance(&self) -> i32 {
        if self.world.has::<data::model::npc::Npc>(self.npc) {
            return instance_of(self.world, self.npc);
        }
        self.world
            .instances
            .iter()
            .find(|(_, inst)| inst.npcs.contains(&self.npc))
            .map_or(0, |(id, _)| id)
    }

    pub fn instance_template(&self, instance_id: i32) -> i32 {
        self.world
            .instances
            .get(instance_id)
            .map_or(0, |i| i.template_id)
    }

    pub fn player_instance(&self) -> i32 {
        instance_of(self.world, self.player)
    }

    pub fn enter_by_button(
        &mut self,
        event: &str,
        entrance: i32,
        template_id: i32,
    ) -> Option<String> {
        if event == "enterInstance" && self.npc_id == entrance {
            self.enter_instance(template_id);
        }
        None
    }

    /// `instance_id` when it is made from `template_id`, else 0.
    pub fn instance_of_template(&self, instance_id: i32, template_id: i32) -> i32 {
        let is_it = self.instance_template(instance_id) == template_id;
        if is_it { instance_id } else { 0 }
    }

    pub fn is_extreme(&self, instance_id: i32, common: i32, extreme: i32) -> Option<bool> {
        let template = self.instance_template(instance_id);
        [common, extreme]
            .contains(&template)
            .then_some(template == extreme)
    }

    pub fn enter_instance(&mut self, template_id: i32) -> Option<i32> {
        if self.simulated {
            return None;
        }
        instances::enter_instance(self.world, self.player, self.npc, template_id)
    }

    pub fn instance_template_conditions_pass(&mut self, template_id: i32) -> bool {
        self.simulated
            || instances::template_conditions_pass(self.world, self.player, self.npc, template_id)
    }

    pub fn instance_status(&self, instance_id: i32) -> i32 {
        self.world.instances.status(instance_id)
    }

    pub fn set_instance_status(&mut self, instance_id: i32, status: i32) {
        self.world.instances.set_status(instance_id, status);
    }

    pub fn instance_param(&self, instance_id: i32, key: &str) -> i64 {
        self.world.instances.get_var(instance_id, key)
    }

    pub fn set_instance_param(&mut self, instance_id: i32, key: &str, value: i64) {
        self.world.instances.set_var(instance_id, key, value);
    }

    pub fn spawn_instance_group(&mut self, instance_id: i32, name: &str) -> Vec<i32> {
        instances::spawn_group(self.world, instance_id, name)
    }

    pub fn spawn_in_instance(
        &mut self,
        instance_id: i32,
        npc_id: i32,
        (x, y, z, heading): (i32, i32, i32, i32),
    ) -> Option<i32> {
        instances::spawn_npc(self.world, instance_id, npc_id, x, y, z, heading)
    }

    pub fn open_close_instance_door(&mut self, instance_id: i32, door_id: i32, open: bool) {
        instances::open_close_door(self.world, instance_id, door_id, open);
    }

    pub fn instance_door(&self, instance_id: i32, door_id: i32) -> Option<i32> {
        instances::find_door(self.world, instance_id, door_id)
    }

    pub fn instance_door_attackable(&mut self, instance_id: i32, door_id: i32) {
        if let Some(door) = self.instance_door(instance_id, door_id) {
            self.world
                .objects
                .add_components(&door, data::model::door::AttackableDoor);
        }
    }

    pub fn finish_instance(&mut self, instance_id: i32, delay_min: i32) {
        instances::finish_instance(self.world, instance_id, delay_min);
    }

    pub fn destroy_instance(&mut self, instance_id: i32) {
        self.act(|ctx| instances::destroy(ctx.world, instance_id));
    }

    pub fn leave_instance_to(&mut self, loc: (i32, i32, i32)) {
        let world = self.player_instance();
        if self.simulated || world == 0 {
            return;
        }
        self.finish_instance(world, 0);
        self.teleport_to(loc.0, loc.1, loc.2);
    }

    pub fn instance_set_reenter_time(&mut self, instance_id: i32) {
        self.act(|ctx| instances::set_reenter_time(ctx.world, instance_id));
    }

    pub fn instance_npc(&self, instance_id: i32, npc_id: i32) -> Option<i32> {
        self.instance_npcs(instance_id, npc_id).into_iter().next()
    }

    /// In milliseconds; -1 without an end.
    pub fn instance_remaining_ms(&self, instance_id: i32) -> i64 {
        self.world
            .instances
            .get(instance_id)
            .and_then(|i| i.end_tick)
            .map_or(-1, |end| end.saturating_sub(self.world.tick).to_i64() * 100)
    }

    pub fn instance_alive_npcs(&self, instance_id: i32, npc_id: i32) -> Vec<i32> {
        self.instance_npcs(instance_id, npc_id)
            .into_iter()
            .filter(|&oid| !is_dead(self.world, oid))
            .collect()
    }

    pub fn instance_all_alive_npcs(&self, instance_id: i32) -> Vec<i32> {
        self.world.instances.get(instance_id).map_or_default(|i| {
            i.npcs
                .iter()
                .copied()
                .filter(|oid| {
                    self.world
                        .objects
                        .has_component::<data::model::npc::Npc>(oid)
                        && !is_dead(self.world, *oid)
                })
                .collect()
        })
    }

    pub fn instance_alive_monsters(&self, instance_id: i32) -> Vec<i32> {
        self.instance_all_alive_npcs(instance_id)
            .into_iter()
            .filter(|&oid| {
                crate::game_loop::npc::npc_template(self.world, oid)
                    .is_some_and(data::npc_data::NpcTemplate::is_monster)
            })
            .collect()
    }

    /// The group name ignores case.
    pub fn instance_group_npcs(&self, instance_id: i32, name: &str) -> Vec<i32> {
        let template = self.instance_template(instance_id);
        let Some(template) = self.world.data.instance_templates.get(template) else {
            return Vec::new();
        };
        let in_group = |oid: &i32| {
            self.world
                .objects
                .get_component::<data::model::components::space::InstanceSpawn>(oid)
                .and_then(|s| template.groups.get(s.group_idx))
                .is_some_and(|g| g.name.eq_ignore_ascii_case(name))
        };
        let mut npcs = self.instance_all_alive_npcs(instance_id);
        npcs.retain(in_group);
        npcs
    }

    pub fn instance_group_lives(&self, instance_id: i32, name: &str) -> bool {
        !self.instance_group_npcs(instance_id, name).is_empty()
    }

    pub fn despawn_instance_group(&mut self, instance_id: i32, name: &str) {
        self.act(|ctx| instances::despawn_group(ctx.world, instance_id, name));
    }

    pub fn instance_show_usm(&self, instance_id: i32, video_id: i32) {
        instances::broadcast_to_instance(
            self.world,
            instance_id,
            &network::server_packets::ex_show_usm(video_id),
        );
    }

    pub fn has_instance_to_return_to(&self) -> bool {
        self.world
            .instances
            .allowed_instance_of(self.player)
            .is_some()
    }

    pub fn remove_instance_npcs(&mut self, instance_id: i32) {
        self.act(|ctx| instances::remove_npcs(ctx.world, instance_id));
    }

    fn instance_npcs(&self, instance_id: i32, npc_id: i32) -> Vec<i32> {
        self.world.instances.get(instance_id).map_or_default(|i| {
            i.npcs
                .iter()
                .copied()
                .filter(|&oid| npc_id_of(self.world, oid) == Some(npc_id))
                .collect()
        })
    }

    pub fn play_movie_in_instance(&mut self, instance_id: i32, movie: i32) {
        for player in self.instance_players(instance_id) {
            self.play_movie(player, movie);
        }
    }

    pub fn instance_players(&self, instance_id: i32) -> Vec<i32> {
        let mut players: Vec<i32> = self
            .world
            .instances
            .get(instance_id)
            .map_or_default(|i| i.members.keys().copied().collect());
        players.sort_unstable();
        players
    }

    pub fn instance_first_player(&self, instance_id: i32) -> Option<i32> {
        self.world
            .instances
            .get(instance_id)
            .and_then(|i| i.members.keys().min().copied())
    }

    /// (x, y, z, heading)
    pub fn instance_template_location(
        &self,
        instance_id: i32,
        key: &str,
    ) -> Option<(i32, i32, i32, i32)> {
        match *self.instance_template_param(instance_id, key)? {
            TemplateParam::Location(x, y, z, heading) => Some((x, y, z, heading)),
            _ => None,
        }
    }

    pub fn instance_template_param(&self, instance_id: i32, key: &str) -> Option<&TemplateParam> {
        let template = self.instance_template(instance_id);
        self.world
            .data
            .instance_templates
            .get(template)?
            .params
            .get(key)
    }

    pub fn instance_template_str(&self, instance_id: i32, key: &str) -> Option<String> {
        match self.instance_template_param(instance_id, key)? {
            TemplateParam::Value(v) => Some(v.clone()),
            _ => None,
        }
    }

    pub fn instance_template_int(&self, instance_id: i32, key: &str) -> i32 {
        self.instance_template_str(instance_id, key)
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    }

    pub fn instance_screen_message_npc_string(
        &mut self,
        instance_id: i32,
        npc_string_id: i32,
        position: i32,
        time: i32,
        show_effect: bool,
        params: &[&str],
    ) {
        self.act(|ctx| {
            let pkt = network::server_packets::ex_show_screen_message_npc_string_effect(
                npc_string_id,
                position,
                time,
                show_effect,
                params,
            );
            instances::broadcast_to_instance(ctx.world, instance_id, &pkt);
        });
    }

    pub fn instance_countdown(&self, instance_id: i32, seconds: i32, npc_string_id: i32) {
        for player in self.instance_players(instance_id) {
            let pkt = network::server_packets::ex_send_ui_event(
                player,
                false,
                false,
                seconds,
                0,
                npc_string_id,
            );
            crate::game_loop::helpers::send_to_player(self.world, player, pkt);
        }
    }

    pub fn instance_play_music(&self, instance_id: i32, sound: &str) {
        let pkt = network::server_packets::play_music(sound);
        instances::broadcast_to_instance(self.world, instance_id, &pkt);
    }

    pub fn instance_zone_state(&self, instance_id: i32, state: i32) {
        let pkt = network::server_packets::ex_change_client_effect_info(0, 0, state);
        instances::broadcast_to_instance(self.world, instance_id, &pkt);
    }

    pub fn instance_event_trigger(&self, instance_id: i32, emitter_id: i32, enabled: bool) {
        let pkt = network::enter_world::event_trigger(emitter_id, enabled);
        instances::broadcast_to_instance(self.world, instance_id, &pkt);
    }

    pub fn instance_earthquake(&self, instance_id: i32, at: i32, intensity: i32, duration: i32) {
        if self.simulated {
            return;
        }
        let Some(p) = maybe_position(self.world, at) else {
            return;
        };
        let pkt = network::server_packets::earthquake(p.x, p.y, p.z, intensity, duration);
        instances::broadcast_to_instance(self.world, instance_id, &pkt);
    }

    pub fn visible_npcs(&self, oid: i32, range: Option<i32>) -> Vec<i32> {
        let Some(eye) = Viewpoint::of(self.world, oid) else {
            return Vec::new();
        };
        self.world
            .npcs_visible_from(eye.region)
            .into_iter()
            .filter(|&n| eye.sees(self.world, n, range))
            .collect()
    }

    pub fn visible_monsters(&self, oid: i32, range: i32) -> Vec<i32> {
        let mut found = self.visible_npcs(oid, Some(range));
        found.retain(|&npc| {
            crate::game_loop::npc::npc_template(self.world, npc)
                .is_some_and(data::npc_data::NpcTemplate::is_monster)
        });
        found
    }

    pub fn visible_players(&self, oid: i32, range: i32) -> Vec<i32> {
        let Some(eye) = Viewpoint::of(self.world, oid) else {
            return Vec::new();
        };
        self.world
            .players_visible_from(eye.region)
            .filter(|&p| eye.sees(self.world, p, Some(range)))
            .collect()
    }

    pub fn npc_is_friendly(&self, npc: i32) -> bool {
        self.world
            .comp_is::<data::model::npc::Npc>(npc, |n| n.friendly_ai(&self.world.data))
    }

    pub fn npc_is_attackable_class(&self, npc: i32) -> bool {
        crate::game_loop::npc::npc_template(self.world, npc)
            .is_some_and(data::npc_data::NpcTemplate::is_attackable_class)
    }
}
