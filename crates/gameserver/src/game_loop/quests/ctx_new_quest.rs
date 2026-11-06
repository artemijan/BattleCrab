//! [`QuestCtx`]'s `NewQuestData` half: the Essence quest helpers on `Quest`
//! (`getQuestData`, `canStartQuest`, `rewardPlayer`,
//! `teleportToQuestLocation`, `sendAcceptDialog` / `sendEndDialog`).

use super::QuestCtx;
use super::new_quest;
use crate::data::new_quest_data::NewQuest;
use crate::model::quest::dialog_type;
use crate::network::server_packets;

impl QuestCtx<'_> {
    /// `getQuestData()`, cloned out of the world.
    pub fn quest_data(&self) -> Option<NewQuest> {
        self.world.data.new_quests.get(self.quest_id()).cloned()
    }

    /// `canStartQuest(player)`.
    pub fn can_start_quest(&self) -> bool {
        new_quest::can_start_quest(self.world, self.player, self.quest_id())
    }

    /// `player.sendPacket(new ExQuestDialog(questId, type))`.
    pub fn send_quest_dialog(&self, quest_id: i32, dialog_type: i32) {
        self.send(server_packets::ex_quest_dialog(quest_id, dialog_type));
    }

    /// `player.sendPacket(ExClassChangeSetAlarm.STATIC_PACKET)`.
    pub fn send_class_change_alarm(&self) {
        self.send(server_packets::ex_class_change_set_alarm());
    }

    /// `sendAcceptDialog`: the accept dialog, 2 s later.
    pub fn send_accept_dialog(&mut self) {
        if !self.simulated {
            new_quest::schedule_quest_dialog(
                self.world,
                self.player,
                self.quest_id(),
                dialog_type::ACCEPT,
            );
        }
    }

    /// `sendEndDialog`: the end dialog, 2 s later.
    pub fn send_end_dialog(&mut self) {
        if !self.simulated {
            new_quest::schedule_quest_dialog(
                self.world,
                self.player,
                self.quest_id(),
                dialog_type::END,
            );
        }
    }

    /// The location of teleport list entry `id` (`TeleportListData.getTeleport(id)
    /// .getLocation()`).
    pub fn teleport_list_location(&self, id: i32) -> Option<(i32, i32, i32)> {
        self.world.data.teleport_list.get(id).map(|t| t.location())
    }

    /// `teleportToQuestLocation(player, loc)`: the teleport window's checks,
    /// then the Teleport skill toward `loc`.
    pub fn teleport_to_quest_location(&mut self, loc: Option<(i32, i32, i32)>) -> bool {
        if self.simulated {
            return false;
        }
        crate::game_loop::space::teleport_list::teleport_to_quest_location(
            self.world,
            self.client_id,
            self.player,
            loc,
        )
    }

    /// `rewardPlayer(player)`: the reward items, then `rewardLevel` (the exp
    /// up to that level and a full heal, only when below it), then the raw
    /// `rewardExp` and `rewardSp` through the stat object, each followed by
    /// a `broadcastUserInfo`.
    pub fn reward_player(&mut self) {
        if self.simulated {
            return;
        }
        let Some(quest) = self.quest_data() else {
            return;
        };
        let reward = quest.rewards;
        for &(item_id, count) in &reward.items {
            self.reward_items(item_id, count);
        }
        let world = &mut *self.world;
        let player = self.player;
        let info = crate::game_loop::character::player_info::broadcast_user_info;
        if reward.level > 0 {
            let player_exp = world
                .objects
                .get_component::<crate::model::Player>(&player)
                .map_or(0, |p| p.exp);
            let target_exp = world.data.experience.exp_for_level(reward.level);
            if player_exp < target_exp {
                crate::game_loop::death::add_exp_and_sp(
                    world,
                    player,
                    (target_exp - player_exp) as f64,
                    0.0,
                    false,
                );
                crate::game_loop::helpers::restore_hp_mp(world, player);
                if let Some(pv) = world
                    .objects
                    .get_component_mut::<crate::model::components::stats::PlayerVitals>(&player)
                {
                    pv.cur_cp = pv.max_cp as f64;
                }
                info(world, player);
            }
        }
        if reward.exp > 0 {
            crate::game_loop::death::add_exp(world, player, reward.exp);
            info(world, player);
        }
        if reward.sp > 0 {
            let _ = crate::game_loop::death::add_sp(world, player, reward.sp);
            info(world, player);
        }
    }
}
