//! The `NewQuestData` quest window's quests: the Essence race lines,
//! `quests/Q10001_SedricksBestPupil` through `Q10164_ToTheWorld` (the
//! tutorial chains, `table.rs`), and the hunting and level quests,
//! `Q10301_MoreExperience` through `Q19911_LevelUpTo90` (`hunting.rs`).
//!
//! The 311 Java scripts are copies of a few shapes. Each [`RaceQuest`] field
//! names one place where a copy departs from the others, and the tables set
//! them per quest as the Java files do.
//!
//! Every quest answers the window's three events, `ACCEPT`, `TELEPORT` and
//! `COMPLETE`, and owns the first talk of its `NewQuestData` start and end
//! NPCs, which it answers with a dialog and the NPC's own chat window.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::model::quest::{cond_type, dialog_type};
use crate::network::server_packets::quest_sounds;

mod hunting;
mod table;

/// What `ACCEPT` does after `startQuest`.
pub(crate) enum Accept {
    Plain,
    /// `onEvent("TELEPORT", npc, player)`.
    Teleport,
    /// `rewardPlayer(player)` (Q10139).
    Reward,
    /// `giveItems(player, id, count)` (the shot quests).
    Gift(i32, i64),
}

/// The `TELEPORT` event's shape.
pub(crate) enum Teleport {
    /// No state: teleport to the start location and set ACT, which does not
    /// stick on a CREATED state, then the accept dialog. STARTED: teleport to
    /// the quest location, and when that is the end location, DONE and the
    /// end dialog. DONE: teleport to the end location and the end dialog.
    Standard,
    /// [`Teleport::Standard`] without the quest location's DONE and end
    /// dialog (Q10148, Q10149).
    NoArrivalDone,
    /// No state: create and start it with no condition check. The quest and
    /// end location trips only teleport (Q10115).
    StartsQuest,
    /// [`Teleport::Standard`] whose no-state trip takes ACT and sends the
    /// accept dialog only when the quest location is the start location
    /// (Q10510).
    StartIsQuestLocation,
}

/// The `COMPLETE` event's `ExClassChangeSetAlarm`, for a first-class-group
/// class.
pub(crate) enum Alarm {
    None,
    ClassChange,
    /// The alarm and a tutorial voice (Q10162).
    ClassChangeWithVoice(&'static str),
}

/// A next quest's dialog, sent when the player has no state for it.
pub(crate) struct Offer {
    pub id: i32,
    pub name: &'static str,
    pub dialog: i32,
}

/// Where `COMPLETE` offers the next quest.
pub(crate) enum Next {
    /// Inside the DONE branch.
    OnDone(Offer),
    /// After the DONE branch: on every `COMPLETE` with a state.
    Always(Offer),
    /// Inside the DONE branch: the first of the two the player can start.
    OnDoneFirstStartable(Offer, Offer),
    /// Inside the DONE branch: by the character's sex (Q10127).
    OnDoneBySex { female: Offer, male: Offer },
    /// No next quest.
    None,
}

/// `onFirstTalk`'s shape. Every one ends with `npc.showChatWindow(player)`.
pub(crate) enum FirstTalk {
    /// A talk goal: STARTED fills the count, sets DONE and sends the end
    /// dialog; DONE sends the end dialog.
    Arrival,
    /// NONE (with count 0 when `count_zero`) sends the start dialog; DONE
    /// the end dialog.
    Dialogs { count_zero: bool },
    /// No state: the start dialog if startable. STARTED: the accept dialog.
    /// DONE: `COMPLETE`, then the end dialog (Q10164).
    OfferOrFinish,
}

/// `onKill`, for the quest's monsters while STARTED.
pub(crate) enum Kill {
    None,
    /// The goal at once: count, DONE, notification. `act` also takes ACT.
    Instant {
        act: bool,
    },
    /// One toward the goal: a goal item while short of it (with the item-get
    /// sound when `itemget_sound`), else the count; DONE at the goal.
    Count {
        itemget_sound: bool,
    },
    /// [`Kill::Count`] that hands out the goal item without the shortfall
    /// check.
    Collect,
}

/// `ON_PLAYER_LOGIN`, for the line's opening quests, gated on the tutorial
/// and on being startable and not completed.
pub(crate) enum Login {
    None,
    Voice(&'static str),
    /// `isMageClass() ? mage : fighter`.
    VoiceByClass {
        mage: &'static str,
        fighter: &'static str,
    },
    StartDialog,
}

/// The class transfer quests' class test on `ON_PLAYER_PROFESSION_CHANGE`.
pub(crate) enum Transfer {
    /// `!isCompleted() && isInCategory(SECOND_CLASS_GROUP)`.
    SecondClassGroup,
    /// `!isCompleted() && classId > id`.
    Above(i32),
    /// `(!isCompleted() && classId > fighter) || classId > mage`.
    AboveEither { fighter: i32, mage: i32 },
    /// `!isCompleted() && isInCategory(THIRD_CLASS_GROUP)`, at login too
    /// (Q10304).
    ThirdClassGroup,
}

pub(crate) struct RaceQuest {
    pub id: i32,
    pub name: &'static str,
    pub monsters: &'static [i32],
    pub accept: Accept,
    pub teleport: Teleport,
    /// `rewardPlayer` after the exit.
    pub reward: bool,
    pub alarm: Alarm,
    pub next: Next,
    pub first_talk: FirstTalk,
    pub kill: Kill,
    pub login: Login,
    /// The class transfer quests: their login, profession change, quest
    /// accept and level change listeners.
    pub transfer: Option<Transfer>,
    /// `ON_PLAYER_ITEM_ADD` on this item: the start dialog and `ACCEPT`
    /// (Q10162).
    pub item_add: &'static [i32],
    /// `ON_PLAYER_QUEST_COMPLETE`: with no state, the accept dialog if
    /// startable.
    pub quest_complete_offer: bool,
    /// The level quests' level: reached at `ACCEPT` or on a level change, it
    /// fills the goal; a level change with no state offers the quest.
    pub level: Option<i32>,
}

/// Every race line quest, for the registry.
pub(crate) fn all() -> Vec<RaceQuest> {
    let mut quests = table::race_quests();
    quests.extend(hunting::hunting_quests());
    quests
}

/// `player.sendPacket(new ExQuestDialog(id, type))` when the player has no
/// state for `name`.
fn offer(ctx: &mut QuestCtx, offer: &Offer) {
    if !ctx.has_other_quest_state(offer.name) {
        ctx.send_quest_dialog(offer.id, offer.dialog);
    }
}

impl RaceQuest {
    fn goal_count(ctx: &QuestCtx) -> i32 {
        ctx.quest_data().map_or(-1, |q| q.goal.count)
    }

    fn accept(&self, ctx: &mut QuestCtx) {
        if !ctx.can_start_quest() {
            return;
        }
        ctx.ensure_qs();
        if ctx.is_started() || ctx.is_completed() {
            return;
        }
        ctx.start_quest();
        match self.accept {
            Accept::Plain => {}
            Accept::Teleport => self.teleport(ctx),
            Accept::Reward => ctx.reward_player(),
            Accept::Gift(item_id, count) => ctx.give_items(item_id, count),
        }
        if let Some(level) = self.level
            && ctx.player_level() == level
        {
            Self::finish_goal(ctx);
        }
    }

    fn teleport(&self, ctx: &mut QuestCtx) {
        let Some(location) = ctx.quest_data().map(|q| q.location) else {
            return;
        };
        if !ctx.has_qs() {
            if let Teleport::StartsQuest = self.teleport {
                ctx.ensure_qs();
                ctx.start_quest();
            } else {
                if !ctx.can_start_quest() {
                    return;
                }
                ctx.ensure_qs();
                if location.start_location_id > 0 {
                    let loc = ctx.teleport_list_location(location.start_location_id);
                    let at_quest_location =
                        !matches!(self.teleport, Teleport::StartIsQuestLocation)
                            || location.quest_location_id == location.start_location_id;
                    if ctx.teleport_to_quest_location(loc) && at_quest_location {
                        ctx.set_cond_step(cond_type::ACT);
                        ctx.send_accept_dialog();
                    }
                }
                return;
            }
        }
        if ctx.is_cond(cond_type::STARTED) {
            if location.quest_location_id > 0 {
                let loc = ctx.teleport_list_location(location.quest_location_id);
                let arrived = ctx.teleport_to_quest_location(loc);
                // Q10164 also casts Cognition (1048260) here from the null
                // npc of a window request; its quest and end locations
                // differ, so the branch never runs.
                if matches!(
                    self.teleport,
                    Teleport::Standard | Teleport::StartIsQuestLocation
                ) && arrived
                    && location.quest_location_id == location.end_location_id
                {
                    ctx.set_cond_step(cond_type::DONE);
                    ctx.send_end_dialog();
                }
            }
        } else if ctx.is_cond(cond_type::DONE)
            && !ctx.is_completed()
            && location.end_location_id > 0
        {
            let loc = ctx.teleport_list_location(location.end_location_id);
            let arrived = ctx.teleport_to_quest_location(loc);
            if arrived && !matches!(self.teleport, Teleport::StartsQuest) {
                ctx.send_end_dialog();
            }
        }
    }

    fn complete(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if ctx.is_cond(cond_type::DONE) && !ctx.is_completed() {
            ctx.exit_quest(false, true);
            if self.reward {
                ctx.reward_player();
            }
            if !matches!(self.alarm, Alarm::None) && ctx.is_in_category("FIRST_CLASS_GROUP") {
                ctx.send_class_change_alarm();
                if let Alarm::ClassChangeWithVoice(voice) = self.alarm {
                    ctx.play_tutorial_voice(voice);
                }
            }
            match &self.next {
                Next::OnDone(o) => offer(ctx, o),
                Next::OnDoneFirstStartable(first, second) => {
                    if crate::game_loop::quests::new_quest::can_start_quest(
                        ctx.world, ctx.player, first.id,
                    ) {
                        offer(ctx, first);
                    } else if crate::game_loop::quests::new_quest::can_start_quest(
                        ctx.world, ctx.player, second.id,
                    ) {
                        offer(ctx, second);
                    }
                }
                Next::OnDoneBySex { female, male } => {
                    let is_female = ctx
                        .world
                        .objects
                        .get_component::<crate::model::Player>(&ctx.player)
                        .is_some_and(|p| p.is_female);
                    offer(ctx, if is_female { female } else { male });
                }
                Next::Always(_) | Next::None => {}
            }
        }
        if let Next::Always(o) = &self.next {
            offer(ctx, o);
        }
    }

    /// The quest's goal reached outside the window: count, DONE and the
    /// notification.
    fn finish_goal(ctx: &mut QuestCtx) {
        let goal = Self::goal_count(ctx);
        ctx.set_count(goal);
        ctx.set_cond_step(cond_type::DONE);
        ctx.send_quest_notification();
    }

    fn transfer_applies(&self, ctx: &QuestCtx, gate: &Transfer) -> bool {
        if !ctx.has_qs() {
            return false;
        }
        let class_id = ctx.player_class_id();
        match *gate {
            Transfer::SecondClassGroup => {
                !ctx.is_completed() && ctx.is_in_category("SECOND_CLASS_GROUP")
            }
            Transfer::Above(id) => !ctx.is_completed() && class_id > id,
            Transfer::AboveEither { fighter, mage } => {
                (!ctx.is_completed() && class_id > fighter) || class_id > mage
            }
            Transfer::ThirdClassGroup => {
                !ctx.is_completed() && ctx.is_in_category("THIRD_CLASS_GROUP")
            }
        }
    }

    /// The transfer quests' login and profession change listeners: the goal
    /// once the class qualifies, unless the count already says so.
    fn transfer_check(&self, ctx: &mut QuestCtx, gate: &Transfer) {
        if self.transfer_applies(ctx, gate) && ctx.count() != Self::goal_count(ctx) {
            Self::finish_goal(ctx);
        }
    }
}

impl QuestScript for RaceQuest {
    fn id(&self) -> i32 {
        self.id
    }

    fn name(&self) -> &'static str {
        self.name
    }

    fn html_dir(&self) -> &'static str {
        "quests"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn kill_npcs(&self) -> &[i32] {
        // Q10010 registers its monsters without an `onKill`; listening would
        // change nothing.
        if let Kill::None = self.kill {
            &[]
        } else {
            self.monsters
        }
    }

    fn item_add_ids(&self) -> &[i32] {
        self.item_add
    }

    fn handles_global_events(&self) -> bool {
        !matches!(self.login, Login::None)
            || self.transfer.is_some()
            || self.quest_complete_offer
            || self.level.is_some()
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "ACCEPT" => self.accept(ctx),
            "TELEPORT" => self.teleport(ctx),
            "COMPLETE" => self.complete(ctx),
            _ => {}
        }
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let id = self.id;
        match self.first_talk {
            FirstTalk::Arrival => {
                if ctx.has_qs() && !ctx.is_completed() {
                    if ctx.is_cond(cond_type::STARTED) {
                        if ctx.is_started() {
                            let goal = Self::goal_count(ctx);
                            ctx.set_count(goal);
                            ctx.set_cond_step(cond_type::DONE);
                            ctx.send_quest_dialog(id, dialog_type::END);
                        }
                    } else if ctx.is_cond(cond_type::DONE) {
                        ctx.send_quest_dialog(id, dialog_type::END);
                    }
                }
            }
            FirstTalk::Dialogs { count_zero } => {
                if ctx.has_qs() && !ctx.is_completed() {
                    if (!count_zero || ctx.count() == 0) && ctx.is_cond(cond_type::NONE) {
                        ctx.send_quest_dialog(id, dialog_type::START);
                    } else if ctx.is_cond(cond_type::DONE) {
                        ctx.send_quest_dialog(id, dialog_type::END);
                    }
                }
            }
            FirstTalk::OfferOrFinish => {
                if !ctx.has_qs() {
                    if ctx.can_start_quest() {
                        ctx.send_quest_dialog(id, dialog_type::START);
                    }
                } else if !ctx.is_completed() {
                    if ctx.is_cond(cond_type::STARTED) {
                        ctx.send_quest_dialog(id, dialog_type::ACCEPT);
                    } else if ctx.is_cond(cond_type::DONE) {
                        self.complete(ctx);
                        ctx.send_quest_dialog(id, dialog_type::END);
                    }
                }
            }
        }
        ctx.show_npc_chat_window();
        None
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let active = match self.kill {
            Kill::None => return,
            Kill::Instant { act: true } => {
                ctx.is_cond(cond_type::STARTED) || ctx.is_cond(cond_type::ACT)
            }
            _ => ctx.is_cond(cond_type::STARTED),
        };
        if !ctx.has_qs() || !active {
            return;
        }
        if let Kill::Instant { .. } = self.kill {
            Self::finish_goal(ctx);
            return;
        }
        let Some(goal) = ctx.quest_data().map(|q| q.goal) else {
            return;
        };
        if goal.item_id > 0 {
            match self.kill {
                Kill::Collect => {
                    ctx.give_items(goal.item_id, 1);
                    let count = ctx.quest_items_count(goal.item_id) as i32;
                    ctx.set_count(count);
                }
                _ => {
                    if (ctx.quest_items_count(goal.item_id) as i32) < goal.count {
                        ctx.give_items(goal.item_id, 1);
                        let count = ctx.quest_items_count(goal.item_id) as i32;
                        ctx.set_count(count);
                        if let Kill::Count {
                            itemget_sound: true,
                        } = self.kill
                        {
                            ctx.play_sound(quest_sounds::ITEMGET);
                        }
                    }
                }
            }
        } else {
            let count = ctx.count();
            if count < goal.count {
                ctx.set_count(count + 1);
            }
        }
        if ctx.count() >= goal.count {
            ctx.set_cond_step(cond_type::DONE);
            ctx.send_quest_notification();
        }
    }

    fn on_login(&self, ctx: &mut QuestCtx) {
        if let Some(gate) = &self.transfer {
            // The login check is `SECOND_CLASS_GROUP` in every race line
            // transfer quest, whatever its profession change check says;
            // Q10304 checks its own.
            let gate = match gate {
                Transfer::ThirdClassGroup => gate,
                _ => &Transfer::SecondClassGroup,
            };
            self.transfer_check(ctx, gate);
            return;
        }
        if matches!(self.login, Login::None) || ctx.world.cfg.character.disable_tutorial {
            return;
        }
        if !ctx.can_start_quest() || (ctx.has_qs() && ctx.is_completed()) {
            return;
        }
        match self.login {
            Login::None => {}
            Login::Voice(voice) => ctx.play_tutorial_voice(voice),
            Login::VoiceByClass { mage, fighter } => {
                let voice = if ctx.is_mage_class() { mage } else { fighter };
                ctx.play_tutorial_voice(voice);
            }
            Login::StartDialog => ctx.send_quest_dialog(self.id, dialog_type::START),
        }
    }

    fn on_profession_change(&self, ctx: &mut QuestCtx) {
        if let Some(gate) = &self.transfer {
            self.transfer_check(ctx, gate);
        }
    }

    /// Any quest accepted, this one included, finishes a started transfer
    /// quest: Java's listener does not look at which quest it was.
    fn on_quest_accept(&self, ctx: &mut QuestCtx, _quest_id: i32) {
        if self.transfer.is_some() && ctx.has_qs() && !ctx.is_completed() {
            ctx.set_cond_step(cond_type::DONE);
            ctx.send_quest_notification();
        }
    }

    fn on_level_changed(&self, ctx: &mut QuestCtx, _old_level: i32, _new_level: i32) {
        if self.transfer.is_none() && self.level.is_none() {
            return;
        }
        if !ctx.has_qs() && ctx.can_start_quest() {
            ctx.send_quest_dialog(self.id, dialog_type::ACCEPT);
        } else if let Some(level) = self.level
            && ctx.has_qs()
            && ctx.is_started()
            && !ctx.is_completed()
            && ctx.player_level() == level
        {
            Self::finish_goal(ctx);
        }
    }

    fn on_quest_complete(&self, ctx: &mut QuestCtx, _quest_id: i32) {
        if self.quest_complete_offer && !ctx.has_qs() && ctx.can_start_quest() {
            ctx.send_quest_dialog(self.id, dialog_type::ACCEPT);
        }
    }

    fn on_item_add(&self, ctx: &mut QuestCtx, _item_id: i32) {
        if !ctx.can_start_quest() {
            return;
        }
        if !ctx.has_qs() || !ctx.is_started() {
            ctx.send_quest_dialog(self.id, dialog_type::START);
            self.accept(ctx);
        }
    }
}
