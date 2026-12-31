//! The per-client packet rate limiter, table-driven from the opcode at
//! dispatch. A handler that can drop a packet for its own reason first has no
//! table row and calls [`gate`] itself, so a dropped packet never charges the
//! interval.

use crate::game_loop::helpers::kick_client;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::config::flood_protector::{
    FloodAction, FloodProtectorConfig, FloodProtectorsConfig, FloodPunishment,
};
use data::model::Player;
use data::model::punishment::{PunishmentAffect, PunishmentType};
use network::client_packets::{ex_opcodes as exop, opcodes as cop};

/// The gate counts game-loop ticks, not wall-clock time, so an overrunning loop
/// does not widen the windows.
const MILLIS_IN_TICK: i64 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloodOutcome {
    Allow,
    Reject,
    RejectAndPunish(FloodPunishment),
}

impl FloodOutcome {
    pub fn is_allowed(self) -> bool {
        matches!(self, FloodOutcome::Allow)
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct ProtectorState {
    /// Tick when the next request is due; with a burst it may run ahead of the
    /// clock. 0 = never used, which always passes.
    next_tick: i64,
    count: i32,
    logged: bool,
}

/// Lives on the `Session`, so a flood cannot be reset by going back to the
/// lobby.
#[derive(Debug, Clone)]
pub struct FloodProtectors {
    slots: [ProtectorState; FloodAction::COUNT],
}

impl Default for FloodProtectors {
    fn default() -> Self {
        Self::new()
    }
}

impl FloodProtectors {
    pub fn new() -> Self {
        Self {
            slots: [ProtectorState::default(); FloodAction::COUNT],
        }
    }

    pub fn can_perform(
        &mut self,
        action: FloodAction,
        cfg: &FloodProtectorConfig,
        now_tick: i64,
        who: impl std::fmt::Display,
    ) -> FloodOutcome {
        if !cfg.is_enabled() {
            return FloodOutcome::Allow;
        }

        let slot = &mut self.slots[action.index()];
        let wait = slot.next_tick - cfg.burst_ticks() - now_tick;
        if wait > 0 {
            if cfg.log_flooding && !slot.logged {
                let early = (i64::from(cfg.interval) - wait) * MILLIS_IN_TICK;
                tracing::warn!(
                    "{}: {who} called command {} ~{early} ms after previous command.",
                    action.type_name(),
                    action.type_name()
                );
                slot.logged = true;
            }
            slot.count += 1;

            // The count is not reset after a punishment, so every further
            // flooded request punishes again.
            if cfg.punishment_limit > 0
                && slot.count >= cfg.punishment_limit
                && cfg.punishment_type != FloodPunishment::None
            {
                return FloodOutcome::RejectAndPunish(cfg.punishment_type);
            }
            return FloodOutcome::Reject;
        }

        if slot.count > 0 && cfg.log_flooding {
            tracing::warn!(
                "{}: {who} issued {} extra requests within ~{} ms.",
                action.type_name(),
                slot.count,
                i64::from(cfg.interval) * MILLIS_IN_TICK
            );
        }
        slot.next_tick = slot.next_tick.max(now_tick) + i64::from(cfg.interval);
        slot.logged = false;
        slot.count = 0;
        FloodOutcome::Allow
    }

    pub fn check(
        &mut self,
        action: FloodAction,
        cfg: &FloodProtectorsConfig,
        now_tick: i64,
        who: impl std::fmt::Display,
    ) -> FloodOutcome {
        self.can_perform(action, cfg.get(action), now_tick, who)
    }
}

pub fn action_for_opcode(opcode: u8) -> Option<FloodAction> {
    Some(match opcode {
        // Not `RequestBuySeed` or `RequestPackageSend`: their handlers charge
        // the slot themselves, and a row here would charge twice and refuse
        // every purchase. `RequestCrystallizeItem` is not limited.
        cop::REQUEST_HENNA_EQUIP | cop::REQUEST_HENNA_REMOVE | cop::REQUEST_RECIPE_BOOK_DESTROY => {
            FloodAction::Transaction
        }

        // `ATTACK` shares the `AttackRequest` handler, so both are charged.
        cop::ACTION | cop::ATTACK | cop::ATTACK_REQUEST => FloodAction::PlayerAction,

        cop::CHARACTER_RESTORE | cop::CHARACTER_SELECT => FloodAction::CharacterSelect,

        // Not `RequestPetUseItem`: its handler charges the slot after the
        // no-pet return.
        cop::USE_ITEM => FloodAction::UseItem,

        cop::REQUEST_RECIPE_ITEM_MAKE_SELF | cop::REQUEST_RECIPE_SHOP_MAKE_ITEM => {
            FloodAction::Manufacture
        }

        cop::MULTI_SELL_CHOOSE => FloodAction::MultiSell,

        cop::SAY2 | cop::REQUEST_SEND_FRIEND_MSG => FloodAction::Chat,

        _ => return None,
    })
}

pub fn action_for_ex_opcode(sub: u16) -> Option<FloodAction> {
    Some(match sub {
        // Not the three post-attachment packets: their handlers charge the slot
        // after the mail-disabled return.
        exop::REQUEST_BID_ITEM_AUCTION | exop::EX_PLEDGE_CONTRIBUTION_REWARD => {
            FloodAction::Transaction
        }

        exop::REQUEST_EX_ENCHANT_SKILL
        | exop::EX_PLEDGE_MISSION_REWARD
        | exop::REQUEST_TARGET_ACTION_MENU => FloodAction::PlayerAction,
        exop::REQUEST_INFO_ITEM_AUCTION => FloodAction::ItemAuction,

        // A search walks and sorts the whole board and the other three write to
        // the database.
        exop::REQUEST_PLEDGE_RECRUIT_BOARD_SEARCH
        | exop::REQUEST_PLEDGE_DRAFT_LIST_SEARCH
        | exop::REQUEST_PLEDGE_RECRUIT_BOARD_ACCESS
        | exop::REQUEST_PLEDGE_WAITING_APPLY
        | exop::REQUEST_PLEDGE_DRAFT_LIST_APPLY => FloodAction::ClanSearch,

        _ => return None,
    })
}

pub(crate) fn refuse_opcode(world: &mut World, client_id: u32, opcode: u8) {
    match opcode {
        cop::REQUEST_HENNA_REMOVE => {
            crate::game_loop::helpers::send_action_failed(world, client_id);
        }
        // A flooded `MultiSellChoose` drops the open list, so it cannot be
        // exchanged against once the burst subsides.
        cop::MULTI_SELL_CHOOSE => {
            if let Some(player) = world.player_oid(client_id) {
                world
                    .objects
                    .remove_component::<data::model::components::commerce::ActiveMultisell>(
                        &player,
                    );
            }
        }
        cop::SAY2 | cop::REQUEST_SEND_FRIEND_MSG => {
            crate::game_loop::helpers::send_message(world, client_id, "You are chatting too fast.");
        }
        _ => {}
    }
}

pub(crate) fn refuse_ex_opcode(world: &mut World, client_id: u32, sub: u16) {
    match sub {
        exop::REQUEST_BID_ITEM_AUCTION => {
            crate::game_loop::helpers::send_message(world, client_id, "You are bidding too fast.");
        }
        exop::REQUEST_TARGET_ACTION_MENU => {
            crate::game_loop::helpers::send_action_failed(world, client_id);
        }
        exop::REQUEST_PLEDGE_RECRUIT_BOARD_SEARCH
        | exop::REQUEST_PLEDGE_DRAFT_LIST_SEARCH
        | exop::REQUEST_PLEDGE_RECRUIT_BOARD_ACCESS
        | exop::REQUEST_PLEDGE_WAITING_APPLY
        | exop::REQUEST_PLEDGE_DRAFT_LIST_APPLY => crate::game_loop::helpers::send_message(
            world,
            client_id,
            "You are using the clan entry window too fast.",
        ),
        _ => {}
    }
}

pub(crate) fn allows_transaction(world: &mut World, client_id: u32, too_fast: &str) -> bool {
    let allowed = gate(world, client_id, FloodAction::Transaction);
    if !allowed {
        crate::game_loop::helpers::send_message(world, client_id, too_fast);
    }
    allowed
}

pub(crate) fn gate(world: &mut World, client_id: u32, action: FloodAction) -> bool {
    // A client with no player attached is never GM-exempt, however privileged
    // the account.
    let gm = world
        .player_oid(client_id)
        .and_then(|oid| world.objects.get_component::<Player>(&oid))
        .is_some_and(|p| p.is_gm(&world.data));
    if gm {
        return true;
    }

    let now_tick = world.tick.to_i64();
    let who = log_who(world, client_id);
    let outcome = match world.clients.get_mut(&client_id) {
        Some(session) => {
            session
                .flood_mut()
                .check(action, &world.cfg.flood_protector, now_tick, &who)
        }
        None => return true,
    };

    match outcome {
        FloodOutcome::Allow => true,
        FloodOutcome::Reject => false,
        FloodOutcome::RejectAndPunish(punishment) => {
            apply_punishment(world, client_id, action, punishment);
            false
        }
    }
}

fn log_who(world: &World, client_id: u32) -> String {
    use crate::game_loop::session::ClientSession;
    match world.clients.get(&client_id) {
        Some(ClientSession::InGame(s)) => {
            let oid = s.player_object_id();
            world
                .objects
                .get_component::<Player>(&oid)
                .map_or_else(String::new, |p| format!("{}({oid}) ", p.name))
        }
        Some(ClientSession::Entering(s)) => {
            let p = &s.player().player;
            format!("{}({}) ", p.name, p.object_id)
        }
        Some(ClientSession::Authenticated(s)) => format!("{} ", s.account()),
        Some(ClientSession::InLobby(s)) => format!("{} ", s.account()),
        Some(ClientSession::Connecting(s)) => s.conn.addr.ip().to_string(),
        None => String::new(),
    }
}

fn apply_punishment(
    world: &mut World,
    client_id: u32,
    action: FloodAction,
    punishment: FloodPunishment,
) {
    let type_name = action.type_name();
    let who = log_who(world, client_id);
    let time_millis = world.cfg.flood_protector.get(action).punishment_time_millis;
    // `time_millis` is a duration; the punishment manager wants an absolute
    // expiry, where 0 means forever.
    let expiration = if time_millis > 0 {
        commons::util::now_millis() + time_millis
    } else {
        0
    };
    let forever_or = |suffix: &str| {
        if time_millis <= 0 {
            "forever".to_string()
        } else {
            format!("for {} mins.{suffix}", time_millis / 60_000)
        }
    };

    match punishment {
        FloodPunishment::Kick => {
            tracing::warn!("{type_name}: {who} kicked for flooding");
            kick_client(world, client_id);
        }
        FloodPunishment::Ban => {
            let Some(account) = world.clients.get(&client_id).and_then(|s| s.account()) else {
                tracing::warn!(
                    "{type_name}: client {client_id} flooded past the punishment limit \
                     but has no account to ban"
                );
                return;
            };
            let account = account.to_string();
            tracing::warn!("{type_name}: {who} banned for flooding {}", forever_or(""));
            crate::game_loop::moderation::punishment::start_punishment(
                world,
                account,
                PunishmentAffect::Account,
                PunishmentType::Ban,
                expiration,
                String::new(),
                type_name.clone(),
            );
        }
        FloodPunishment::Jail => {
            let Some(char_id) = world.player_oid(client_id).filter(|id| *id > 0) else {
                return;
            };
            tracing::warn!("{type_name}: {who} jailed for flooding {}", forever_or(""));
            crate::game_loop::moderation::punishment::start_punishment(
                world,
                char_id.to_string(),
                PunishmentAffect::Character,
                PunishmentType::Jail,
                expiration,
                String::new(),
                type_name.clone(),
            );
        }
        FloodPunishment::None => {}
    }
}

#[cfg(test)]
const UNMAPPED_ACTIONS: [FloodAction; 8] = [
    FloodAction::RollDice,
    FloodAction::ItemPetSummon,
    FloodAction::GlobalChat,
    FloodAction::Subclass,
    FloodAction::HeroVoice,
    FloodAction::SendMail,
    FloodAction::DropItem,
    FloodAction::ServerBypass,
];

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(interval: i32) -> FloodProtectorConfig {
        FloodProtectorConfig {
            interval,
            ..Default::default()
        }
    }

    #[test]
    fn one_request_per_interval() {
        let mut fp = FloodProtectors::new();
        let c = cfg(10);
        let a = FloodAction::Transaction;

        assert_eq!(fp.can_perform(a, &c, 1000, 1), FloodOutcome::Allow);
        assert_eq!(
            fp.can_perform(a, &c, 1000, 1),
            FloodOutcome::Reject,
            "same tick"
        );
        assert_eq!(
            fp.can_perform(a, &c, 1009, 1),
            FloodOutcome::Reject,
            "one tick short of the window"
        );
        assert_eq!(
            fp.can_perform(a, &c, 1010, 1),
            FloodOutcome::Allow,
            "the window opens exactly at start + interval"
        );
    }

    #[test]
    fn a_burst_passes_and_refills_one_per_interval() {
        let mut fp = FloodProtectors::new();
        let c = FloodProtectorConfig {
            burst: 3,
            ..cfg(10)
        };
        let mut allowed = |tick: i64| {
            (0..20)
                .filter(|_| fp.can_perform(FloodAction::Chat, &c, tick, 1).is_allowed())
                .count()
        };
        assert_eq!(allowed(1000), 3, "the burst");
        assert_eq!(allowed(1009), 0, "one tick short of the interval");
        assert_eq!(allowed(1010), 1, "one interval gives one back");
        assert_eq!(allowed(1030), 2, "two intervals give two back");
        assert_eq!(allowed(9000), 3, "a long wait gives no more than the burst");
    }

    #[test]
    fn interval_zero_never_refuses() {
        let mut fp = FloodProtectors::new();
        let c = cfg(0);
        for _ in 0..100 {
            assert_eq!(
                fp.can_perform(FloodAction::UseItem, &c, 500, 1),
                FloodOutcome::Allow
            );
        }
    }

    #[test]
    fn slots_do_not_share_state() {
        let mut fp = FloodProtectors::new();
        let c = cfg(10);
        assert!(
            fp.can_perform(FloodAction::Transaction, &c, 100, 1)
                .is_allowed()
        );
        assert!(
            !fp.can_perform(FloodAction::Transaction, &c, 100, 1)
                .is_allowed()
        );
        assert!(
            fp.can_perform(FloodAction::DropItem, &c, 100, 1)
                .is_allowed(),
            "a different protector has its own window"
        );
    }

    #[test]
    fn punishment_fires_at_the_limit_of_refusals_in_one_window() {
        use FloodPunishment::{Ban, Kick, None};
        let cases = [
            ("the third refusal", 3, Kick, &[(100, "+--!!")][..]),
            ("limit 0 never punishes", 0, Ban, &[(100, "+---------")]),
            ("type none never punishes", 1, None, &[(100, "+---")]),
            (
                "the count restarts with the window",
                3,
                Kick,
                &[(100, "+--"), (110, "+--!")],
            ),
        ];
        for (label, punishment_limit, punishment_type, bursts) in cases {
            let mut fp = FloodProtectors::new();
            let c = FloodProtectorConfig {
                punishment_limit,
                punishment_type,
                ..cfg(10)
            };
            for &(tick, expected) in bursts {
                let got: String = expected
                    .chars()
                    .map(
                        |_| match fp.can_perform(FloodAction::Transaction, &c, tick, 1) {
                            FloodOutcome::Allow => '+',
                            FloodOutcome::Reject => '-',
                            FloodOutcome::RejectAndPunish(p) => {
                                assert_eq!(p, punishment_type, "{label}");
                                '!'
                            }
                        },
                    )
                    .collect();
                assert_eq!(got, expected, "{label}, tick {tick}");
            }
        }
    }

    #[test]
    fn every_slot_is_mapped_or_explicitly_unmapped() {
        let mapped: rustc_hash::FxHashSet<FloodAction> = (0u8..=255)
            .filter_map(action_for_opcode)
            .chain((0u16..=0x200).filter_map(action_for_ex_opcode))
            .collect();
        for action in FloodAction::ALL {
            let is_unmapped = UNMAPPED_ACTIONS.contains(&action);
            assert_eq!(
                mapped.contains(&action),
                !is_unmapped,
                "{} is in neither the opcode table nor the documented-unmapped list",
                action.type_name()
            );
        }
    }

    #[test]
    fn packets_charged_elsewhere_or_nowhere_have_no_row() {
        // The ex envelope must not be charged, or every extended packet would
        // pay twice.
        assert_eq!(action_for_opcode(cop::EX_PACKET), None);
        assert_eq!(action_for_opcode(cop::REQUEST_CRYSTALLIZE_ITEM), None);
        assert_eq!(action_for_opcode(cop::MOVE_TO_LOCATION), None);
        for opcode in [
            cop::REQUEST_BUY_SEED,
            cop::REQUEST_DESTROY_ITEM,
            cop::REQUEST_PREVIEW_ITEM,
            cop::REQUEST_DROP_ITEM,
            cop::REQUEST_BYPASS_TO_SERVER,
            cop::REQUEST_PACKAGE_SEND,
            cop::REQUEST_PET_USE_ITEM,
        ] {
            assert_eq!(action_for_opcode(opcode), None, "{opcode:#x}");
        }
        for sub in [exop::REQUEST_POST_ATTACHMENT, exop::REQUEST_SEND_POST] {
            assert_eq!(action_for_ex_opcode(sub), None, "{sub:#x}");
        }
    }
}
