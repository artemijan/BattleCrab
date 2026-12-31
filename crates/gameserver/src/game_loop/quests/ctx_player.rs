use super::QuestCtx;
use commons::number::ToNumber;
use network::server_packets;
impl QuestCtx<'_> {
    /// `owner_id` 0 means unowned: nobody's clan owns it.
    pub fn is_owning_clan(&self, owner_id: i32) -> bool {
        owner_id != 0
            && self
                .world
                .comp_is::<data::model::Player>(self.player, |p| p.clan_id == owner_id)
    }

    pub fn forgive_pk_kills(&mut self, count: i32) {
        self.act(|ctx| {
            ctx.world
                .comp_edit(ctx.player, |p: &mut data::model::Player| {
                    p.pk_kills = p.pk_kills.saturating_sub(count).max(0);
                });
            crate::game_loop::space::visibility::refresh_char_info(ctx.world, ctx.player);
        });
    }

    pub fn agathion_id(&self) -> i32 {
        self.world
            .comp_or(self.player, 0, |p: &data::model::Player| p.agathion_id)
    }

    /// `false` for a clan id that resolves to nothing: paid actions are gated
    /// on this.
    pub fn has_clan_privilege(&self, privilege: i32) -> bool {
        let Some(p) = self.world.comp_opt::<data::model::Player>(self.player) else {
            return false;
        };
        self.world
            .clans
            .get(&p.clan_id)
            .is_some_and(|c| c.has_privilege(self.player, p.clan_privs, privilege))
    }

    pub fn npc_level(&self) -> i32 {
        self.world
            .data
            .npc_data
            .get(self.npc_id)
            .map_or(0, |t| t.level)
    }

    /// 0 Human, 1 Elf, 2 Dark Elf, 3 Orc, 4 Dwarf.
    pub fn player_race(&self) -> i32 {
        self.world
            .comp_or(self.player, 0, |p: &data::model::Player| p.race)
    }

    pub fn npc_race(&self) -> Option<i32> {
        self.world
            .comp_opt::<data::model::npc::Npc>(self.npc)
            .and_then(|n| n.template(&self.world.data))
            .and_then(|t| t.race)
    }

    /// Clears the spot before marking it, or the client stacks duplicate flags.
    pub fn add_radar(&mut self, x: i32, y: i32, z: i32) {
        let clear = server_packets::radar_control(2, 2, x, y, z);
        self.send(clear);
        let pkt = server_packets::radar_control(0, 1, x, y, z);
        self.send(pkt);
    }

    pub fn send_screen_message_npc_string(&self, npc_string_id: i32, position: i32, time: i32) {
        self.send_screen_message_npc_string_effect(npc_string_id, position, time, false);
    }

    pub fn send_screen_message_npc_string_effect(
        &self,
        npc_string_id: i32,
        position: i32,
        time: i32,
        show_effect: bool,
    ) {
        self.send(server_packets::ex_show_screen_message_npc_string_effect(
            npc_string_id,
            position,
            time,
            show_effect,
            &[],
        ));
    }

    /// Scripts send through this, not `world.clients`: it stays silent during a
    /// simulated probe.
    pub fn send_sm(&self, message_id: i16) {
        self.send(server_packets::system_message_with(message_id, &[]));
    }

    pub fn add_quest_radar(&mut self, x: i32, y: i32, z: i32) {
        let pkt = server_packets::radar_control(0, 2, x, y, z);
        self.send(pkt);
    }

    /// The client can't remove a single quest marker, so this drops them all.
    pub fn clear_radar(&mut self) {
        let pkt = server_packets::radar_control(2, 2, 0, 0, 0);
        self.send(pkt);
    }

    pub fn any_spawn_location(&mut self, npc_id: i32) -> Option<(i32, i32, i32)> {
        let oid = *self.world.npcs_with_id(npc_id).first()?;
        self.world
            .comp_opt::<data::model::npc::Npc>(oid)
            .map(|npc| npc.spawn_loc)
    }

    pub fn has_clan(&self) -> bool {
        self.world
            .comp_is::<data::model::Player>(self.player, |p| p.clan_id != 0)
    }

    pub fn player_clan_id(&self) -> i32 {
        self.world
            .comp_or(self.player, 0, |p: &data::model::Player| p.clan_id)
    }

    pub fn player_clan_level(&self) -> i32 {
        self.world
            .clans
            .get(&self.player_clan_id())
            .map_or(0, |clan| clan.level)
    }

    pub fn is_clan_leader(&self) -> bool {
        self.world
            .comp_is::<data::model::Player>(self.player, |p| p.clan_leader)
    }

    pub fn is_noble(&self) -> bool {
        self.world
            .comp_is::<data::model::Player>(self.player, |p| p.is_noble)
    }

    pub fn player_class_id(&self) -> i32 {
        self.world
            .comp_or(self.player, -1, |p: &data::model::Player| p.class_id)
    }

    pub fn has_dual_class(&self) -> bool {
        self.world
            .comp_is::<data::model::Player>(self.player, data::model::Player::has_dual_class)
    }

    pub fn is_subclass_active(&self) -> bool {
        self.world
            .comp_is::<data::model::Player>(self.player, |p| p.class_index != 0)
    }

    pub fn set_exalted(&mut self) {
        self.act(|ctx| {
            if let Some(p) = ctx
                .world
                .objects
                .get_component_mut::<data::model::Player>(&ctx.player)
            {
                p.is_noble = true;
                p.is_exalted = true;
            }
            crate::game_loop::admin::hero::set_noble(ctx.world, ctx.player, true);
        });
    }

    pub fn dual_class_level(&self) -> i32 {
        self.world
            .comp_or(self.player, 0, |p: &data::model::Player| {
                if p.is_dual_class_active() {
                    return p.level;
                }
                p.subclasses.iter().find(|s| s.dual).map_or(0, |s| s.level)
            })
    }

    pub fn is_dual_class_active(&self) -> bool {
        self.world
            .comp_is::<data::model::Player>(self.player, data::model::Player::is_dual_class_active)
    }

    pub fn is_mage_class(&self) -> bool {
        data::model::class_names::is_mage(self.player_class_id())
    }

    pub fn is_in_category(&self, category: &str) -> bool {
        self.world
            .data
            .categories
            .contains(category, self.player_class_id())
    }

    pub fn subclass_class_ids(&self) -> Vec<i32> {
        self.world
            .comp_opt::<data::model::Player>(self.player)
            .map_or_default(|p| p.subclasses.iter().map(|s| s.class_id).collect())
    }

    pub fn player_name(&self) -> String {
        self.world
            .comp_opt::<data::model::Player>(self.player)
            .map_or_default(|p| p.name.clone())
    }

    pub fn punish_illegal_action(&mut self, message: &str) {
        self.act(|ctx| {
            let punishment = ctx.world.cfg.general.default_punish;
            crate::game_loop::moderation::punishment::handle_illegal_player_action(
                ctx.world, ctx.player, message, punishment,
            );
        });
    }

    /// Changes the active slot's class: the base class only when the player is
    /// on it.
    pub fn set_class_id(&mut self, class_id: i32) {
        if self.simulated {
            return;
        }
        crate::game_loop::character::subclass::set_class_id(self.world, self.player, class_id);
        crate::game_loop::net::store_player_now(self.world, self.player);
    }

    pub fn is_hero_or_unclaimed_hero(&self) -> bool {
        self.world
            .comp_is::<data::model::Player>(self.player, |p| p.is_hero)
            || self.world.olympiad.is_unclaimed_hero(self.player)
    }

    pub fn is_inventory_under_80(&self) -> bool {
        let size = self
            .world
            .comp_or(self.player, 0, |inv: &data::model::inventory::Inventory| {
                inv.non_quest_size(&self.world.data.item_data)
            });
        let limit = crate::game_loop::stats::weight::inventory_limit(self.world, self.player);
        size.to_f64() <= f64::from(limit) * 0.8
    }

    pub fn is_inventory_under(&self, ratio: f64, include_quest: bool) -> bool {
        let size = self
            .world
            .comp_or(self.player, 0, |inv: &data::model::inventory::Inventory| {
                if include_quest {
                    inv.items().len()
                } else {
                    inv.non_quest_size(&self.world.data.item_data)
                }
            });
        let limit = crate::game_loop::stats::weight::inventory_limit(self.world, self.player);
        size.to_f64() <= f64::from(limit) * ratio
    }

    /// Weight band, 0 to 4.
    pub fn weight_penalty(&self) -> i32 {
        self.world.comp_or(
            self.player,
            0,
            |w: &data::model::components::stats::WeightPenalty| w.level,
        )
    }

    pub fn is_mounted_or_transformed(&self) -> bool {
        self.world
            .comp_is::<data::model::Player>(self.player, |p| p.is_mounted() || p.transform_id != 0)
    }

    pub fn is_transformed(&self) -> bool {
        self.world
            .comp_is::<data::model::Player>(self.player, |p| p.transform_id != 0)
    }

    pub fn transform_id(&self) -> i32 {
        self.world
            .comp_or(self.player, 0, |p: &data::model::Player| p.transform_id)
    }

    pub fn stop_all_effects(&mut self) {
        self.act(|ctx| {
            crate::game_loop::skills::effects::expire_active_buffs(ctx.world, ctx.player)
        });
    }

    pub fn is_in_party(&self) -> bool {
        crate::game_loop::party::command_channel::party_id_of(self.world, self.player).is_some()
    }

    pub fn party_members(&self) -> Vec<i32> {
        crate::game_loop::party::party_members(self.world, self.player).unwrap_or_default()
    }

    pub fn leads_party(&self) -> bool {
        crate::game_loop::party::command_channel::party_id_of(self.world, self.player)
            .and_then(|id| self.world.parties.get(&id))
            .is_some_and(|p| p.leader() == self.player)
    }

    pub fn is_in_command_channel(&self) -> bool {
        use crate::game_loop::party::command_channel::{cc_id_of_party, party_id_of};
        party_id_of(self.world, self.player)
            .is_some_and(|id| cc_id_of_party(self.world, id).is_some())
    }

    pub fn group_leader(&self) -> Option<i32> {
        use crate::game_loop::party::command_channel::{cc_id_of_party, party_id_of};
        let party = party_id_of(self.world, self.player)?;
        match cc_id_of_party(self.world, party) {
            Some(channel) => self.world.command_channels.get(&channel).map(|c| c.leader),
            None => self
                .world
                .parties
                .get(&party)
                .map(data::model::party::Party::leader),
        }
    }

    pub fn leads_group(&self) -> bool {
        self.group_leader() == Some(self.player)
    }

    pub fn players_for_each(&self, include_party: bool, include_command_channel: bool) -> Vec<i32> {
        use crate::game_loop::party::command_channel::{cc_id_of_party, cc_members, party_id_of};
        if (include_party || include_command_channel)
            && let Some(party) = party_id_of(self.world, self.player)
        {
            if include_command_channel && let Some(cc) = cc_id_of_party(self.world, party) {
                return cc_members(self.world, cc);
            }
            if include_party {
                return self.party_members();
            }
            return Vec::new();
        }
        vec![self.player]
    }

    pub fn has_attack_stance(&self) -> bool {
        crate::game_loop::combat::has_attack_stance(self.world, self.player)
    }

    pub fn any_siege_in_progress(&self) -> bool {
        self.world
            .sieges
            .values()
            .any(|s| s.in_progress && !data::zone_data::is_fort(s.castle_id))
    }

    pub fn clean_skills_upon_awakening(&mut self) {
        if self.simulated {
            return;
        }
        let class_id = self.player_class_id();
        let known: Vec<(i32, i32)> = self
            .world
            .comp_opt::<data::model::components::skills::SkillBook>(self.player)
            .map_or_default(|b| b.0.iter().map(|(&id, &lvl)| (id, lvl)).collect());
        let item_skills: rustc_hash::FxHashSet<i32> = self
            .world
            .comp_opt::<data::model::inventory::Inventory>(self.player)
            .map_or_default(|inv| {
                inv.items()
                    .iter()
                    .filter_map(|i| self.world.data.item_data.get(i.item_id))
                    .flat_map(|t| {
                        t.item_skills
                            .iter()
                            .map(|&(id, _)| id)
                            .chain(t.typed_skills.iter().map(|s| s.skill_id))
                    })
                    .collect()
            });
        for (skill_id, level) in known {
            let max_level = self.world.data.skill_data.max_level(skill_id);
            if self
                .world
                .data
                .skill_trees
                .kept_upon_awakening(class_id, skill_id, max_level, level)
                || item_skills.contains(&skill_id)
            {
                continue;
            }
            crate::game_loop::skills::remove_player_skill(self.world, self.player, skill_id);
            crate::game_loop::client::shortcuts::remove_skill_shortcuts(
                self.world,
                self.player,
                skill_id,
            );
        }
    }

    pub fn remove_skill(&mut self, skill_id: i32) {
        let known = self
            .world
            .comp_is::<data::model::components::skills::SkillBook>(self.player, |b| {
                b.0.contains_key(&skill_id)
            });
        if !known {
            return;
        }
        crate::game_loop::skills::remove_player_skill(self.world, self.player, skill_id);
        crate::game_loop::client::shortcuts::remove_skill_shortcuts(
            self.world,
            self.player,
            skill_id,
        );
    }

    pub fn add_race_skills(&mut self) {
        self.act(|ctx| {
            let skills: Vec<(i32, i32)> = ctx
                .world
                .data
                .skill_trees
                .race_skill_tree(ctx.player_race())
                .iter()
                .map(|l| (l.skill_id, l.skill_level))
                .collect();
            ctx.world.comp_edit(
                ctx.player,
                |book: &mut data::model::components::skills::SkillBook| book.0.extend(skills),
            );
        });
    }

    pub fn send_skill_list(&mut self) {
        if self.simulated {
            return;
        }
        crate::game_loop::stats::passive_skills::refresh_conditioned_passives(
            self.world,
            self.player,
        );
        if let Some(pkt) = crate::game_loop::helpers::skill_list_packet(self.world, self.player) {
            self.send(pkt);
            crate::game_loop::character::subclass::send_acquire_skill_list(self.world, self.player);
        }
        crate::game_loop::net::store_player_now(self.world, self.player);
    }

    pub fn teleport_to(&mut self, x: i32, y: i32, z: i32) {
        self.act(|ctx| crate::game_loop::death::teleport_player(ctx.world, ctx.player, x, y, z));
    }

    pub fn teleport_to_with_heading(&mut self, x: i32, y: i32, z: i32, heading: i32) {
        self.act(|ctx| {
            crate::game_loop::death::teleport_player_headed(
                ctx.world, ctx.player, x, y, z, heading,
            );
        });
    }

    pub fn teleport_scattered(&mut self, x: i32, y: i32, z: i32) {
        self.act(|ctx| {
            crate::game_loop::death::teleport_player_scattered(ctx.world, ctx.player, x, y, z);
        });
    }

    pub fn player_var_int(&self, key: &str, default: i32) -> i32 {
        crate::game_loop::helpers::player_var_int(self.world, self.player, key, default)
    }

    pub fn player_var(&self, key: &str) -> Option<String> {
        crate::game_loop::helpers::player_var(self.world, self.player, key).map(str::to_string)
    }

    pub fn set_player_var_int(&mut self, key: &str, value: i32) {
        self.set_player_var(key, &value.to_string());
    }

    pub fn set_player_var(&mut self, key: &str, value: &str) {
        self.act(|ctx| {
            crate::game_loop::helpers::set_player_var(ctx.world, ctx.player, key, value)
        });
    }

    pub fn unset_player_var(&mut self, key: &str) {
        self.act(|ctx| crate::game_loop::helpers::unset_player_var(ctx.world, ctx.player, key));
    }

    pub fn npc_script_value(&self) -> i32 {
        self.npc_script_value_of(self.npc)
    }

    pub fn set_npc_script_value(&mut self, value: i32) {
        self.set_npc_script_value_of(self.npc, value);
    }

    pub fn npc_script_value_of(&self, npc: i32) -> i32 {
        self.world
            .comp_or(npc, 0, |n: &data::model::npc::Npc| n.script_value)
    }

    pub fn set_npc_script_value_of(&mut self, npc: i32, value: i32) {
        self.act(|ctx| {
            ctx.world
                .comp_edit(npc, |n: &mut data::model::npc::Npc| n.script_value = value);
        });
    }

    pub fn memo_state(&self) -> i32 {
        self.started_int("memoState")
    }

    fn started_int(&self, var: &str) -> i32 {
        if !self.is_started() {
            return 0;
        }
        self.get_int(var)
    }

    pub fn set_memo_state(&mut self, value: i32) {
        self.set_var("memoState", value.to_string());
    }

    pub fn memo_state_ex(&self, slot: i32) -> i32 {
        self.started_int(&format!("memoStateEx{slot}"))
    }

    pub fn set_memo_state_ex(&mut self, slot: i32, value: i32) {
        self.set_var(&format!("memoStateEx{slot}"), value.to_string());
    }
}
