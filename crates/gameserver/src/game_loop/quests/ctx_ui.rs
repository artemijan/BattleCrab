//! `QuestCtx` tutorial-window and screen helpers, plus
//! ground-item drops near the NPC.

use super::QuestCtx;
use super::load_quest_html;
use data::model::components::social::Quests;
use data::model::quest;
use network::server_packets;
impl<'w> QuestCtx<'w> {
    // --- Tutorial window / global-event helpers ----------------------------

    /// `QuestState.isMemoState`: the variable itself, with no STARTED gate.
    pub fn is_memo_state(&self, value: i32) -> bool {
        self.get_int(quest::MEMO_VAR) == value
    }

    /// Another quest's `getMemoState` (with Java's STARTED gate).
    pub fn other_quest_memo_state(&self, quest_name: &str) -> i32 {
        self.world
            .objects
            .get_component::<Quests>(&self.player)
            .and_then(|q| q.0.get(quest_name))
            .map(|qs| {
                if qs.is_started() {
                    qs.get_int(quest::MEMO_VAR)
                } else {
                    0
                }
            })
            .unwrap_or(0)
    }

    /// `player.getQuestState(name)` of another script, worked through: `f`
    /// runs on that script's context for the same player and NPC. `None`
    /// when no script has the name.
    pub fn with_other_quest<R>(
        &mut self,
        quest_name: &str,
        f: impl FnOnce(&mut QuestCtx<'_>) -> R,
    ) -> Option<R> {
        let script = self.world.quests.by_name(quest_name)?;
        let mut ctx = QuestCtx::new(self.world, self.client_id, self.player, self.npc, script);
        ctx.simulated = self.simulated;
        Some(f(&mut ctx))
    }

    /// `ScriptManager.getScript(name).notifyEvent(event, npc, null)`: another
    /// script's `onEvent`, with no player; its returned page goes nowhere.
    pub fn notify_script_event(&mut self, script_name: &str, event: &str, npc: i32) {
        if self.simulated {
            return;
        }
        let Some(script) = self.world.quests.by_name(script_name) else {
            return;
        };
        let mut ctx = QuestCtx::new(self.world, 0, 0, npc, script.clone());
        script.on_event(&mut ctx, event);
    }

    /// `ScriptManager.getScript(name).onEvent(event, npc, player)`: another
    /// script's `onEvent` for this context's player and NPC; its returned
    /// page goes nowhere. Nothing happens when no script has the name.
    pub fn forward_script_event(&mut self, script_name: &str, event: &str) {
        if self.simulated {
            return;
        }
        let Some(script) = self.world.quests.by_name(script_name) else {
            return;
        };
        let mut ctx = QuestCtx::new(
            self.world,
            self.client_id,
            self.player,
            self.npc,
            script.clone(),
        );
        script.on_event(&mut ctx, event);
    }

    /// `otherPlayer.getQuestState(name)`, worked through: `f` runs on that
    /// script's context for `player` (with no NPC). `None` when no script has
    /// the name.
    pub fn with_player_quest<R>(
        &mut self,
        player: i32,
        quest_name: &str,
        f: impl FnOnce(&mut QuestCtx<'_>) -> R,
    ) -> Option<R> {
        let script = self.world.quests.by_name(quest_name)?;
        let client_id =
            crate::game_loop::helpers::client_for_player(self.world, player).unwrap_or(0);
        let mut ctx = QuestCtx::new(self.world, client_id, player, 0, script);
        ctx.simulated = self.simulated;
        Some(f(&mut ctx))
    }

    /// Whether the player has a quest state for another quest at all (Java
    /// `player.getQuestState(name) != null`).
    pub fn has_other_quest_state(&self, quest_name: &str) -> bool {
        self.world
            .objects
            .get_component::<Quests>(&self.player)
            .is_some_and(|q| q.0.contains_key(quest_name))
    }

    /// Write a var on *another* quest's state (Java
    /// `getQuestState(name).set(...)`). No-op when the player has no state for that quest.
    pub fn set_other_quest_var(&mut self, quest_name: &str, var: &str, value: impl Into<String>) {
        if let Some(qs) = self
            .world
            .objects
            .get_component_mut::<Quests>(&self.player)
            .and_then(|q| q.0.get_mut(quest_name))
        {
            qs.vars.insert(var.to_string(), value.into());
        }
    }

    /// `Quest.showHtmlFile(player, file)`, for a script that is not asked for
    /// a page (`on_menu_select`).
    pub fn show_html_file(&mut self, filename: &str) {
        if self.simulated {
            return;
        }
        let script = self.script.clone();
        super::render::show_html_file(self.world, self.client_id, self.npc, &script, filename);
    }

    /// `TutorialShowHtml` with the content of a file from the script's html
    /// dir (Java `showTutorialHtml(getHtm(player, file))`).
    pub fn tutorial_show_html_file(&mut self, filename: &str) {
        let html = load_quest_html(self.world, self.player, &self.script, filename)
            .unwrap_or_else(|| format!("<html><body>File {filename} not found.</body></html>"));
        self.send(server_packets::tutorial_show_html(&html));
    }

    /// `new TutorialShowHtml(html)` with html the script already built.
    pub fn tutorial_show_html(&mut self, html: &str) {
        self.send(server_packets::tutorial_show_html(html));
    }

    /// `TutorialShowHtml` with `LARGE_WINDOW` and a page of the client's.
    pub fn tutorial_show_client_page(&mut self, path: &str) {
        self.send(server_packets::tutorial_show_client_page(path));
    }

    /// `new TutorialShowQuestionMark(markId, markType)`.
    pub fn tutorial_show_question_mark(&mut self, mark_id: i32, mark_type: u8) {
        self.send(server_packets::tutorial_show_question_mark(
            mark_id, mark_type,
        ));
    }

    /// `player.sendPacket(ExShowUsm.X)`: the client plays USM video
    /// `video_id`.
    pub fn show_usm(&mut self, video_id: i32) {
        self.send(server_packets::ex_show_usm(video_id));
    }

    /// `player.sendPacket(new ExCallToChangeClass(classId, false))`.
    pub fn send_call_to_change_class(&mut self, class_id: i32) {
        self.send(server_packets::ex_call_to_change_class(class_id, false));
    }

    /// `player.sendPacket(new ExChangeToAwakenedClass(classId))`.
    pub fn send_change_to_awakened_class(&mut self, class_id: i32) {
        self.send(server_packets::ex_change_to_awakened_class(class_id));
    }

    /// `player.sendPacket(new ExSendUIEvent(player, hide, countUp,
    /// startTime, endTime, npcString))`, times in seconds.
    pub fn send_ui_event(
        &mut self,
        hide: bool,
        count_up: bool,
        start_time: i32,
        end_time: i32,
        npc_string_id: i32,
    ) {
        self.send(server_packets::ex_send_ui_event(
            self.player,
            hide,
            count_up,
            start_time,
            end_time,
            npc_string_id,
        ));
    }

    /// `player.sendPacket(new NpcHtmlMessage(npc.getObjectId(),
    /// getHtm(player, file)))`: one of the script's files as a plain chat
    /// window, never the quest window its `.htm` name would pick.
    pub fn send_plain_html(&mut self, filename: &str) {
        let html = self.get_htm(filename);
        self.send(server_packets::npc_html_message(self.npc, &html));
    }

    /// `player.sendPacket(ExShowQuestInfo.STATIC_PACKET)`: the client's quest
    /// information window.
    pub fn show_quest_info(&self) {
        self.send(server_packets::ex_show_quest_info());
    }

    /// `MultisellData.separateAndSend(list_id, player, npc, false)`.
    pub fn show_multisell(&mut self, list_id: i32) {
        if self.simulated {
            return;
        }
        crate::game_loop::commerce::multisell::separate_and_send(
            self.world,
            self.client_id,
            self.player,
            Some(self.npc),
            list_id,
            false,
        );
    }

    /// `npc.showChatWindow(player)`: the in-context NPC's own landing page,
    /// for an `onFirstTalk` that falls back to it.
    pub fn show_npc_chat_window(&mut self) {
        if self.simulated {
            return;
        }
        crate::game_loop::combat::target::npc_chat::show_chat_window(
            self.world,
            self.client_id,
            self.npc,
            0,
        );
    }

    /// `npc.showChatWindow(player, page)`.
    pub fn show_chat_page(&mut self, page: i32) {
        if self.simulated {
            return;
        }
        let (client_id, npc) = (self.client_id, self.npc);
        crate::game_loop::combat::target::npc_chat::show_chat_window(
            self.world, client_id, npc, page,
        );
    }

    /// `player.sendPacket(new PlaySound(3, sound, 0, 0, 0, 0, 0))`: an NPC
    /// voice line (`Npcdialog1.*`).
    pub fn play_voice(&mut self, sound: &str) {
        self.send(server_packets::play_npc_voice(sound));
    }

    /// `new SystemMessage(id).addInt(value)`.
    pub fn send_sm_int(&self, message_id: i16, value: i32) {
        self.send(server_packets::system_message_with(
            message_id,
            &[server_packets::SmParam::Int(value)],
        ));
    }

    pub fn tutorial_close_html(&mut self) {
        self.send(server_packets::tutorial_close_html());
    }

    /// `player.clearHtmlActions(HtmlActionScope.TUTORIAL_HTML)`. Only the
    /// `ON_PLAYER_BYPASS` handlers call it, which never run simulated.
    pub fn clear_tutorial_html_actions(&mut self) {
        crate::game_loop::client::bypass::clear_html_actions(
            self.world,
            self.client_id,
            network::html_actions::HtmlActionScope::TutorialHtml,
        );
    }

    /// `new ExTutorialShowId(id)` — the client's built-in tutorial step.
    pub fn tutorial_show_id(&mut self, id: i32) {
        self.send(server_packets::ex_tutorial_show_id(id));
    }

    /// `new PlaySound(2, voice, 0, 0, 0, 0, 0)` — a tutorial voice with no
    /// position.
    pub fn play_unplaced_voice(&mut self, voice: &str) {
        self.send(server_packets::play_tutorial_voice(voice, 0, 0, 0));
    }

    /// `playTutorialVoice` — a `PlaySound(2, voice, …)` anchored at the
    /// player's position.
    pub fn play_tutorial_voice(&mut self, voice: &str) {
        let Some(pos) = self
            .world
            .objects
            .get_component::<data::model::components::space::Position>(&self.player)
            .copied()
        else {
            return;
        };
        self.send(server_packets::play_tutorial_voice(
            voice, pos.x, pos.y, pos.z,
        ));
    }

    /// `ExShowScreenMessage` (the tutorial uses TOP_CENTER = 2).
    pub fn show_screen_message(&mut self, text: &str, position: i32, time_ms: i32) {
        self.send(server_packets::ex_show_screen_message(
            text, position, time_ms,
        ));
    }

    /// `player.setTarget(object)`: the acting player now targets `object`.
    pub fn set_player_target(&mut self, object: i32) {
        if self.simulated {
            return;
        }
        crate::game_loop::combat::target::set_target(
            self.world,
            self.client_id,
            self.player,
            Some(object),
        );
    }

    /// `player.setTarget(null)`.
    pub fn clear_player_target(&mut self) {
        if self.simulated {
            return;
        }
        crate::game_loop::combat::target::set_target(self.world, self.client_id, self.player, None);
    }

    /// The template id of whatever the player currently targets, 0 when
    /// nothing / not an NPC (Java `player.getTarget().getId()`).
    pub fn player_target_npc_id(&self) -> i32 {
        crate::game_loop::combat::target::current(self.world, self.player)
            .and_then(|oid| {
                self.world
                    .objects
                    .get_component::<data::model::npc::Npc>(&oid)
            })
            .map(|n| n.npc_id)
            .unwrap_or(0)
    }

    /// `Npc.dropItem(player, itemId, count)`: the item on the ground beside
    /// the involved NPC, as a monster's drop lands — scattered within 70 on x
    /// and y, 20 above, pulled back to a walkable cell, one object per piece
    /// of a non-stackable (`MultipleItemDrop`) — and locked for the acting
    /// player (`ground_items::lock_npc_drop`).
    pub fn drop_item_from_npc(&mut self, item_id: i32, count: i64) {
        if self.simulated || self.world.data.item_data.get(item_id).is_none() {
            return;
        }
        let (npc, player) = (self.npc, self.player);
        crate::game_loop::items::ground_items::drop_item_from_npc(
            self.world, npc, item_id, count, player,
        );
    }

    /// Ground items of `item_id` within `radius` (2D) of the involved NPC
    /// (Java's `World.getVisibleObjectsInRange` gem-count cap).
    pub fn count_ground_items_near_npc(&self, item_id: i32, radius: f64) -> usize {
        let Some(npos) = self
            .world
            .objects
            .get_component::<data::model::components::space::Position>(&self.npc)
        else {
            return 0;
        };
        self.world
            .ground_item_regions
            .values()
            .flat_map(|v| v.iter())
            .filter(|oid| {
                self.world
                    .objects
                    .get_component::<data::model::components::commerce::GroundItem>(oid)
                    .is_some_and(|g| g.item_id == item_id)
                    && self
                        .world
                        .objects
                        .get_component::<data::model::components::space::Position>(oid)
                        .is_some_and(|p| npos.distance_2d(p) <= radius)
            })
            .count()
    }
}
