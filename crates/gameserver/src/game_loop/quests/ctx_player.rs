//! `QuestCtx` player-side predicates and state: clan/race/class checks,
//! player variables, memo state, radar and teleports.

use super::QuestCtx;
use crate::network::server_packets;
impl<'w> QuestCtx<'w> {
    /// Java `isOwningClan` — the player's clan is `owner_id`.
    ///
    /// `owner_id == 0` means *unowned*, and nobody's clan owns an unowned
    /// residence, so that case is `false` before the player is even looked at.
    pub fn is_owning_clan(&self, owner_id: i32) -> bool {
        owner_id != 0
            && self
                .world
                .objects
                .get_component::<crate::model::Player>(&self.player)
                .is_some_and(|p| p.clan_id == owner_id)
    }

    /// `player.setPkKills(max(0, getPkKills() - count))`.
    pub fn forgive_pk_kills(&mut self, count: i32) {
        if self.simulated {
            return;
        }
        if let Some(p) = self
            .world
            .objects
            .get_component_mut::<crate::model::Player>(&self.player)
        {
            p.pk_kills = (p.pk_kills - count).max(0);
        }
        crate::game_loop::space::visibility::refresh_char_info(self.world, self.player);
    }

    /// `player.getAgathionId()`.
    pub fn agathion_id(&self) -> i32 {
        self.world
            .objects
            .get_component::<crate::model::Player>(&self.player)
            .map_or(0, |p| p.agathion_id)
    }

    /// Java `player.hasClanPrivilege(...)`: the leader holds every privilege,
    /// otherwise the member's rank privilege mask must carry the bit.
    ///
    /// `false` for a clanless player, and for one whose clan id points at
    /// nothing — the residence scripts gate every paid action on this, so an
    /// unresolvable clan must not read as "allowed".
    pub fn has_clan_privilege(&self, privilege: i32) -> bool {
        let Some(p) = self
            .world
            .objects
            .get_component::<crate::model::Player>(&self.player)
        else {
            return false;
        };
        self.world
            .clans
            .get(&p.clan_id)
            .is_some_and(|c| c.has_privilege(self.player, p.clan_privs, privilege))
    }

    /// `npc.getLevel()` — the in-context NPC's template level (regular mobs do
    /// not level up, so the template value is authoritative). 0 when unknown.
    pub fn npc_level(&self) -> i32 {
        self.world
            .data
            .npc_data
            .get(self.npc_id)
            .map(|t| t.level)
            .unwrap_or(0)
    }

    /// The `Race` ordinal (`characters.race` — 0 Human, 1 Elf, 2 Dark Elf,
    /// 3 Orc, 4 Dwarf).
    pub fn player_race(&self) -> i32 {
        self.world
            .objects
            .get_component::<crate::model::Player>(&self.player)
            .map(|p| p.race)
            .unwrap_or(0)
    }

    /// `Npc.getRace()` — the talked-to NPC's `<race>` as the same ordinal
    /// [`player_race`](QuestCtx::player_race) returns, `None` when the
    /// template declares a non-player race (or none).
    pub fn npc_race(&self) -> Option<i32> {
        self.world
            .objects
            .get_component::<crate::model::npc::Npc>(&self.npc)
            .and_then(|n| n.template(self.world))
            .and_then(|t| t.race)
    }

    /// `AbstractScript.addRadar` → `Radar.addMarker` — drop a radar marker on
    /// the player's map. Type 1 is the plain red flag the "find an NPC"
    /// services use; for a quest objective prefer [`add_quest_radar`], which
    /// the client draws as the quest pin.
    ///
    /// Java sends **two** packets here, not one: `RadarControl(2, 2, x, y, z)`
    /// clears any marker already standing at that spot, then
    /// `RadarControl(0, 1, x, y, z)` shows the new one. Dropping the leading
    /// clear — as this helper did until 2026-08-05 — leaves the client
    /// stacking duplicate flags when the same location is re-pinged, which is
    /// exactly what the "find an NPC" services do on every
    /// repeat ask. `community_board::npc_trace` already sent the pair, so the
    /// two radar paths in this port disagreed with each other.
    ///
    /// [`add_quest_radar`]: QuestCtx::add_quest_radar
    pub fn add_radar(&mut self, x: i32, y: i32, z: i32) {
        let clear = server_packets::radar_control(2, 2, x, y, z);
        self.send(clear);
        let pkt = server_packets::radar_control(0, 1, x, y, z);
        self.send(pkt);
    }

    /// `player.sendPacket(new ExShowScreenMessage(npcString, position, time))`
    /// — an on-screen banner whose text is a client-side string id.
    ///
    /// Simulated probes are suppressed, as for every other send here.
    pub fn send_screen_message_npc_string(&self, npc_string_id: i32, position: i32, time: i32) {
        self.send_screen_message_npc_string_effect(npc_string_id, position, time, false);
    }

    /// The `showOnScreenMsg(player, npcString, position, time, showEffect)`
    /// overload: [`Self::send_screen_message_npc_string`] with the effect flag.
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

    /// `player.sendPacket(SystemMessageId.X)` — a parameterless system message.
    ///
    /// Prefer this over reaching into `world.clients` from a script: it routes
    /// through [`QuestCtx::send`], which suppresses output during a simulated
    /// probe exactly as Java's `isSimulatingTalking()` guards do. A direct
    /// client send skips that and leaks packets to a player who is only being
    /// *asked* whether a dialogue would proceed.
    pub fn send_sm(&self, message_id: i16) {
        self.send(server_packets::system_message_with(message_id, &[]));
    }

    /// `RadarControl(0, 2, x, y, z)` — the *quest* marker, as Q211 sends it
    /// raw in Java. Same packet as [`add_radar`] but radar type 2, which the
    /// client renders as the quest pin rather than the red flag.
    ///
    /// [`add_radar`]: QuestCtx::add_radar
    pub fn add_quest_radar(&mut self, x: i32, y: i32, z: i32) {
        let pkt = server_packets::radar_control(0, 2, x, y, z);
        self.send(pkt);
    }

    /// `RadarControl(2, 2, 0, 0, 0)` — drop every marker on the player's map.
    /// The client has no "remove this one type-2 marker" form, so a quest that
    /// retires its marker once the objective is reached clears the board.
    pub fn clear_radar(&mut self) {
        let pkt = server_packets::radar_control(2, 2, 0, 0, 0);
        self.send(pkt);
    }

    /// `SpawnTable.getAnySpawn(npcId)` — the spawn point of any live instance
    /// of `npc_id` (the `spawn_loc` anchor, not its wandered-to position, so
    /// the marker matches Java's `Spawn.getX/Y/Z`). Java reads its spawn
    /// *table* — every registered point, spawned or not; the Rust world holds
    /// spawned objects, so this scans those. The two agree for the
    /// always-spawned town NPCs this serves; a despawned NPC yields `None`
    /// where Java would still answer.
    pub fn any_spawn_location(&mut self, npc_id: i32) -> Option<(i32, i32, i32)> {
        let oid = *self.world.npcs_with_id(npc_id).first()?;
        self.world
            .objects
            .get_component::<crate::model::npc::Npc>(&oid)
            .map(|npc| npc.spawn_loc)
    }

    /// `Player.getClan() != null` (AllianceMaster's clan gate). Clan id 0 is
    /// the no-clan sentinel.
    pub fn has_clan(&self) -> bool {
        self.world
            .objects
            .get_component::<crate::model::Player>(&self.player)
            .is_some_and(|p| p.clan_id != 0)
    }

    /// `Player.getClanId`, 0 without a clan.
    pub fn player_clan_id(&self) -> i32 {
        self.world
            .objects
            .get_component::<crate::model::Player>(&self.player)
            .map_or(0, |p| p.clan_id)
    }

    /// The level of the player's clan, 0 without one.
    pub fn player_clan_level(&self) -> i32 {
        self.world
            .clans
            .get(&self.player_clan_id())
            .map_or(0, |clan| clan.level)
    }

    /// `Player.isClanLeader` (ClanMaster's LEADER_REQUIRED gate).
    pub fn is_clan_leader(&self) -> bool {
        self.world
            .objects
            .get_component::<crate::model::Player>(&self.player)
            .is_some_and(|p| p.clan_leader)
    }

    /// `player.getNobleLevel() != 0`.
    pub fn is_noble(&self) -> bool {
        self.world
            .objects
            .get_component::<crate::model::Player>(&self.player)
            .is_some_and(|p| p.is_noble)
    }

    pub fn player_class_id(&self) -> i32 {
        self.world
            .objects
            .get_component::<crate::model::Player>(&self.player)
            .map(|p| p.class_id)
            .unwrap_or(-1)
    }

    /// Java `Player.isSubClassActive()` — true while a subclass slot is the
    /// active one (G17). Several village-master scripts refuse to talk at all
    /// in that state.
    pub fn is_subclass_active(&self) -> bool {
        self.world
            .objects
            .get_component::<crate::model::Player>(&self.player)
            .is_some_and(|p| p.class_index != 0)
    }

    /// `player.setNobleLevel(2)` and `broadcastUserInfo()`: the player is one
    /// of the Exalted.
    pub fn set_exalted(&mut self) {
        if self.simulated {
            return;
        }
        if let Some(p) = self
            .world
            .objects
            .get_component_mut::<crate::model::Player>(&self.player)
        {
            p.is_noble = true;
            p.is_exalted = true;
        }
        crate::game_loop::admin::hero::set_noble(self.world, self.player, true);
    }

    /// `player.getDualClass().getLevel()`, 0 without a dual class.
    pub fn dual_class_level(&self) -> i32 {
        self.world
            .objects
            .get_component::<crate::model::Player>(&self.player)
            .map_or(0, |p| {
                if p.is_dual_class_active() {
                    return p.level;
                }
                p.subclasses.iter().find(|s| s.dual).map_or(0, |s| s.level)
            })
    }

    /// `player.isDualClassActive()`.
    pub fn is_dual_class_active(&self) -> bool {
        self.world
            .objects
            .get_component::<crate::model::Player>(&self.player)
            .is_some_and(|p| p.is_dual_class_active())
    }

    /// `Player.isMageClass()`: the active class's `PlayerClass.isMage`.
    pub fn is_mage_class(&self) -> bool {
        crate::model::class_names::is_mage(self.player_class_id())
    }

    /// `Player.isInCategory(CategoryType.X)` against `CategoryData.xml`.
    pub fn is_in_category(&self, category: &str) -> bool {
        self.world
            .data
            .categories
            .contains(category, self.player_class_id())
    }

    /// `player.getName()`.
    pub fn player_name(&self) -> String {
        self.world
            .objects
            .get_component::<crate::model::Player>(&self.player)
            .map(|p| p.name.clone())
            .unwrap_or_default()
    }

    /// `PunishmentManager.handleIllegalPlayerAction(player, message,
    /// GeneralConfig.DEFAULT_PUNISH)`.
    pub fn punish_illegal_action(&mut self, message: &str) {
        if self.simulated {
            return;
        }
        let punishment = self.world.cfg.general.default_punish;
        crate::game_loop::moderation::punishment::handle_illegal_player_action(
            self.world,
            self.player,
            message,
            punishment,
        );
    }

    /// The village-master class transfer — routed through the G17 mechanic
    /// (`game_loop::character::subclass::set_class_id`), so it moves the *active* slot:
    /// the base class only when the player is on it. Persisted immediately
    /// through the regular `StorePlayer` snapshot.
    pub fn set_class_id(&mut self, class_id: i32) {
        if self.simulated {
            return;
        }
        // Was an unconditional `base_class_id = class_id`, which since G17
        // would rewrite the character's *base* class if a quest transfer ran
        // while a subclass was active. The shared mechanic moves the active
        // slot only, and also does `rewardSkills` + the stat/UserInfo refresh.
        crate::game_loop::character::subclass::set_class_id(self.world, self.player, class_id);
        crate::game_loop::net::store_player_now(self.world, self.player);
    }

    /// `player.isHero() || Hero.getInstance().isUnclaimedHero(objectId)`.
    pub fn is_hero_or_unclaimed_hero(&self) -> bool {
        self.world
            .objects
            .get_component::<crate::model::Player>(&self.player)
            .is_some_and(|p| p.is_hero)
            || self.world.olympiad.is_unclaimed_hero(self.player)
    }

    /// `player.isInventoryUnder80(false)`: the non-quest item count is at
    /// most 80% of the inventory limit.
    pub fn is_inventory_under_80(&self) -> bool {
        let size = self
            .world
            .objects
            .get_component::<crate::model::inventory::Inventory>(&self.player)
            .map_or(0, |inv| inv.non_quest_size(&self.world.data.item_data));
        let limit = crate::game_loop::stats::weight::inventory_limit(self.world, self.player);
        size as f64 <= f64::from(limit) * 0.8
    }

    /// `player.isInventoryUnder90(includeQuestInv)` / `isInventoryUnder80`:
    /// the item count (every item, or the non-quest ones) is at most `ratio`
    /// of the inventory limit.
    pub fn is_inventory_under(&self, ratio: f64, include_quest: bool) -> bool {
        let size = self
            .world
            .objects
            .get_component::<crate::model::inventory::Inventory>(&self.player)
            .map_or(0, |inv| {
                if include_quest {
                    inv.items().len()
                } else {
                    inv.non_quest_size(&self.world.data.item_data)
                }
            });
        let limit = crate::game_loop::stats::weight::inventory_limit(self.world, self.player);
        size as f64 <= f64::from(limit) * ratio
    }

    /// `player.getWeightPenalty()`: the weight band, 0–4.
    pub fn weight_penalty(&self) -> i32 {
        self.world
            .objects
            .get_component::<crate::model::components::stats::WeightPenalty>(&self.player)
            .map_or(0, |w| w.level)
    }

    /// `player.isMounted() || player.isTransformed()`.
    pub fn is_mounted_or_transformed(&self) -> bool {
        self.world
            .objects
            .get_component::<crate::model::Player>(&self.player)
            .is_some_and(|p| p.is_mounted() || p.transform_id != 0)
    }

    /// `player.isTransformed()`.
    pub fn is_transformed(&self) -> bool {
        self.world
            .objects
            .get_component::<crate::model::Player>(&self.player)
            .is_some_and(|p| p.transform_id != 0)
    }

    /// `player.getTransformationId()`: 0 when not transformed.
    pub fn transform_id(&self) -> i32 {
        self.world
            .objects
            .get_component::<crate::model::Player>(&self.player)
            .map_or(0, |p| p.transform_id)
    }

    /// `player.stopAllEffects()`: every timed effect ends, a transformation
    /// with it.
    pub fn stop_all_effects(&mut self) {
        if self.simulated {
            return;
        }
        crate::game_loop::skills::effects::expire_active_buffs(self.world, self.player);
    }

    /// `player.isInParty()`.
    pub fn is_in_party(&self) -> bool {
        crate::game_loop::party::command_channel::party_id_of(self.world, self.player).is_some()
    }

    /// `player.getParty().getMembers()`, empty when not in a party.
    pub fn party_members(&self) -> Vec<i32> {
        crate::game_loop::party::party_members(self.world, self.player).unwrap_or_default()
    }

    /// `player.getParty().isLeader(player)`.
    pub fn leads_party(&self) -> bool {
        crate::game_loop::party::command_channel::party_id_of(self.world, self.player)
            .and_then(|id| self.world.parties.get(&id))
            .is_some_and(|p| p.leader() == self.player)
    }

    /// `player.isInCommandChannel()`.
    pub fn is_in_command_channel(&self) -> bool {
        use crate::game_loop::party::command_channel::{cc_id_of_party, party_id_of};
        party_id_of(self.world, self.player)
            .is_some_and(|id| cc_id_of_party(self.world, id).is_some())
    }

    /// Who leads the player's command channel, or else their party; `None`
    /// without a party.
    pub fn group_leader(&self) -> Option<i32> {
        use crate::game_loop::party::command_channel::{cc_id_of_party, party_id_of};
        let party = party_id_of(self.world, self.player)?;
        match cc_id_of_party(self.world, party) {
            Some(channel) => self.world.command_channels.get(&channel).map(|c| c.leader),
            None => self.world.parties.get(&party).map(|p| p.leader()),
        }
    }

    /// Whether the player leads their party, or the command channel it is in.
    pub fn leads_group(&self) -> bool {
        self.group_leader() == Some(self.player)
    }

    /// The players `Quest.executeForEachPlayer(player, npc, isSummon,
    /// includeParty, includeCommandChannel)` hands to `actionForEachPlayer`:
    /// the whole command channel when the party is in one and it is
    /// included, else the party when that is included, else the player.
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

    /// `AttackStanceTaskManager.hasAttackStanceTask(player)`.
    pub fn has_attack_stance(&self) -> bool {
        crate::game_loop::combat::has_attack_stance(self.world, self.player)
    }

    /// `CastleManager.getCastles().stream().anyMatch(c ->
    /// c.getSiege().isInProgress())`.
    pub fn any_siege_in_progress(&self) -> bool {
        self.world
            .sieges
            .values()
            .any(|s| s.in_progress && !crate::data::zone_data::is_fort(s.castle_id))
    }

    /// `SkillTreeData.cleanSkillUponAwakening(player)`: every known skill
    /// the active class does not keep (see
    /// [`crate::data::skill_tree::SkillTreeData::kept_upon_awakening`]) and
    /// no inventory item carries is removed, with its effects and shortcuts.
    pub fn clean_skills_upon_awakening(&mut self) {
        if self.simulated {
            return;
        }
        let class_id = self.player_class_id();
        let known: Vec<(i32, i32)> = self
            .world
            .objects
            .get_component::<crate::model::components::skills::SkillBook>(&self.player)
            .map(|b| b.0.iter().map(|(&id, &lvl)| (id, lvl)).collect())
            .unwrap_or_default();
        let item_skills: std::collections::HashSet<i32> = self
            .world
            .objects
            .get_component::<crate::model::inventory::Inventory>(&self.player)
            .map(|inv| {
                inv.items()
                    .iter()
                    .filter_map(|i| self.world.data.item_data.get(i.item_id))
                    .flat_map(|t| {
                        // `getAllSkills()`: every type, not just `NORMAL`.
                        t.item_skills
                            .iter()
                            .map(|&(id, _)| id)
                            .chain(t.typed_skills.iter().map(|s| s.skill_id))
                    })
                    .collect()
            })
            .unwrap_or_default();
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

    /// `player.removeSkill(player.getKnownSkill(id))`: out of the book, its
    /// effects stopped, its shortcuts gone. Nothing for an unknown skill.
    pub fn remove_skill(&mut self, skill_id: i32) {
        let known = self
            .world
            .objects
            .get_component::<crate::model::components::skills::SkillBook>(&self.player)
            .is_some_and(|b| b.0.contains_key(&skill_id));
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

    /// `player.addSkill(skill, true)` for every entry of the player's race
    /// skill tree (`getRaceSkillTree(player.getRace())`).
    pub fn add_race_skills(&mut self) {
        if self.simulated {
            return;
        }
        let skills: Vec<(i32, i32)> = self
            .world
            .data
            .skill_trees
            .race_skill_tree(self.player_race())
            .iter()
            .map(|l| (l.skill_id, l.skill_level))
            .collect();
        if let Some(book) = self
            .world
            .objects
            .get_component_mut::<crate::model::components::skills::SkillBook>(&self.player)
        {
            book.0.extend(skills);
        }
    }

    /// `player.sendSkillList()`, after the passives the skill changes touch
    /// are re-folded; the book is stored with the rest of the player.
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
            // Java `sendSkillList`: the `AcquireSkillList` after the `SkillList`.
            crate::game_loop::character::subclass::send_acquire_skill_list(self.world, self.player);
        }
        crate::game_loop::net::store_player_now(self.world, self.player);
    }

    /// `player.teleToLocation(loc)` (TeleportWithCharm and friends).
    pub fn teleport_to(&mut self, x: i32, y: i32, z: i32) {
        if self.simulated {
            return;
        }
        crate::game_loop::death::teleport_player(self.world, self.player, x, y, z);
    }

    /// `player.teleToLocation(new Location(x, y, z, heading))`: the player
    /// lands facing `heading`.
    pub fn teleport_to_with_heading(&mut self, x: i32, y: i32, z: i32, heading: i32) {
        if self.simulated {
            return;
        }
        if let Some(pos) = self
            .world
            .objects
            .get_component_mut::<crate::model::components::space::Position>(&self.player)
        {
            pos.heading = heading;
        }
        crate::game_loop::death::teleport_player(self.world, self.player, x, y, z);
    }

    /// `player.teleToLocation(loc, true)`: landing within the configured
    /// teleport offset of the point.
    pub fn teleport_scattered(&mut self, x: i32, y: i32, z: i32) {
        if self.simulated {
            return;
        }
        crate::game_loop::death::teleport_player_scattered(self.world, self.player, x, y, z);
    }

    /// `player.getVariables().getInt(key, default)` — the *character*
    /// key/value store (`character_variables`), not the per-quest
    /// `QuestState` vars: it outlives the script's quest state and is what
    /// the `ai/others` behaviors use to remember something about a player
    /// (TeleportToRaceTrack's return point).
    pub fn player_var_int(&self, key: &str, default: i32) -> i32 {
        crate::game_loop::helpers::player_var_int(self.world, self.player, key, default)
    }

    /// `player.getVariables().getString(key, null)` — the raw value, so a
    /// caller can tell **absent** from a stored zero.
    ///
    /// [`player_var_int`] cannot: it folds both into its default. Java leans on
    /// the difference wherever a variable's *first* write is special —
    /// `giveNewbieReward` seeds `GUIDE_MISSION` to 100000 when unset but adds a
    /// digit when it exists, and those two branches disagree for a stored 0.
    ///
    /// [`player_var_int`]: QuestCtx::player_var_int
    pub fn player_var(&self, key: &str) -> Option<String> {
        crate::game_loop::helpers::player_var(self.world, self.player, key).map(str::to_string)
    }

    /// `player.getVariables().set(key, value)` (memory-first — flushed with
    /// the character like every other persisted field).
    pub fn set_player_var_int(&mut self, key: &str, value: i32) {
        if self.simulated {
            return;
        }
        crate::game_loop::helpers::set_player_var_int(self.world, self.player, key, value);
    }

    /// `player.getVariables().set(key, value)` for a string value.
    pub fn set_player_var(&mut self, key: &str, value: &str) {
        if self.simulated {
            return;
        }
        crate::game_loop::helpers::set_player_var(self.world, self.player, key, value);
    }

    /// `player.getVariables().remove(key)`.
    pub fn unset_player_var(&mut self, key: &str) {
        if self.simulated {
            return;
        }
        crate::game_loop::helpers::unset_player_var(self.world, self.player, key);
    }

    /// The involved NPC's per-instance scratch value (Java
    /// `Npc.isScriptValue`/`setScriptValue` — reset on respawn because the
    /// respawned NPC is a fresh instance).
    pub fn npc_script_value(&self) -> i32 {
        self.npc_script_value_of(self.npc)
    }

    pub fn set_npc_script_value(&mut self, value: i32) {
        self.set_npc_script_value_of(self.npc, value);
    }

    /// Any NPC's script value (`npc.getScriptValue()`).
    pub fn npc_script_value_of(&self, npc: i32) -> i32 {
        self.world
            .objects
            .get_component::<crate::model::npc::Npc>(&npc)
            .map(|n| n.script_value)
            .unwrap_or(0)
    }

    /// `npc.setScriptValue(value)` on any NPC.
    pub fn set_npc_script_value_of(&mut self, npc: i32, value: i32) {
        if self.simulated {
            return;
        }
        if let Some(n) = self
            .world
            .objects
            .get_component_mut::<crate::model::npc::Npc>(&npc)
        {
            n.script_value = value;
        }
    }

    /// `QuestState.getMemoState()` — Java stores it as the quest variable
    /// `memoState` (`QuestState.MEMO_VAR`), a second progress axis alongside
    /// `cond`: `cond` drives the client's quest window, `memoState` is the
    /// script's own bookkeeping and is never shown.
    ///
    /// 0 unless the quest is STARTED, as Java's (round 15); `is_memo_state`
    /// reads the variable as it is.
    pub fn memo_state(&self) -> i32 {
        self.started_int("memoState")
    }

    /// A quest variable as an int, 0 unless the quest is STARTED (the gate
    /// Java's `getMemoState`/`getMemoStateEx` share).
    fn started_int(&self, var: &str) -> i32 {
        if !self.is_started() {
            return 0;
        }
        self.get_int(var)
    }

    /// `QuestState.setMemoState(value)`.
    pub fn set_memo_state(&mut self, value: i32) {
        self.set_var("memoState", value.to_string());
    }

    /// `QuestState.getMemoStateEx(slot)` — a *second*, slotted memo axis
    /// (`QuestState.MEMO_EX_VAR + slot`), independent of `memoState`. Quest
    /// 417 packs two counters into one slot via tens/units arithmetic.
    /// 0 unless the quest is STARTED, as Java's (round 15).
    pub fn memo_state_ex(&self, slot: i32) -> i32 {
        self.started_int(&format!("memoStateEx{slot}"))
    }

    /// `QuestState.setMemoStateEx(slot, value)`.
    pub fn set_memo_state_ex(&mut self, slot: i32, value: i32) {
        self.set_var(&format!("memoStateEx{slot}"), value.to_string());
    }
}
