//! `config/FloodProtector.ini` — port of `Config.loadFloodProtectorConfigs` and
//! `gameserver/util/FloodProtectorConfig.java`.
//!
//! Independent rate limiters, each "one request per N game ticks"
//! (1 tick = 100 ms, the game loop's own `TICK`). Exceeding the interval drops
//! the request; exceeding `PunishmentLimit` *within* an interval additionally
//! kicks / bans the account / jails the character.
//!
//! Fifteen are Java's. Two are not: `Chat` covers every chat line whatever its
//! channel, and `ClanSearch` the clan entry board. So is the `Burst` key, which
//! lets a slot take several requests at once before the interval counts.
//!
//! **Four of Java's fifteen have no `java/` call site** — but they are not all
//! dead: `RollDice`, `ItemPetSummon` and `HeroVoice` are called from the
//! **datapack scripts** (`handlers/itemhandlers/RollingDice.java`,
//! `SummonItems.java`, `handlers/chathandlers/ChatHeroVoice.java` — the same
//! `java/`-only grep blind spot `game_loop::social::chat`'s header describes, which
//! long mislabelled all four as dead here). `HeroVoice` is consumed by
//! `game_loop::social::chat::channels::hero_voice`; the two item-handler slots await their
//! handlers. `GlobalChat` alone is unreachable *on this dist*:
//! `ChatShout`/`ChatTrade` consult it only under `GlobalChatAllowed = global`,
//! and this dist ships `on`. `Chat` is what limits shout and trade there.

use enum_ordinalize::Ordinalize;

use commons::config::{IniSection, PropertiesParser};

/// The protector slots. The discriminant doubles as the index into
/// `FloodProtectorsConfig::by_action` and into the per-client runtime state,
/// so the two arrays cannot drift out of step with this list.
///
/// The variant's name is the ini key stem: `FloodProtector<stem>Interval` and
/// friends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Ordinalize, strum::IntoStaticStr)]
#[strum(const_into_str)]
#[repr(usize)]
#[ordinalize(variants(pub const ALL, doc = "Every slot, in discriminant order."))]
#[ordinalize(variant_count(pub const COUNT, doc = "How many slots there are."))]
pub enum FloodAction {
    UseItem = 0,
    RollDice,
    ItemPetSummon,
    HeroVoice,
    GlobalChat,
    Subclass,
    DropItem,
    ServerBypass,
    MultiSell,
    Transaction,
    Manufacture,
    SendMail,
    CharacterSelect,
    ItemAuction,
    PlayerAction,
    /// Not Java's: every chat line, on any channel, and friend messages.
    Chat,
    /// Not Java's: the clan entry board's searches and applications.
    ClanSearch,
}

/// Every slot with its default interval and burst, used when the key is absent,
/// in discriminant order.
///
/// Java's slots have Java's **code** defaults, which are not always what the
/// shipped ini says (`ServerBypass` defaults to 1 here but ships 5,
/// `PlayerAction` defaults to 3 but ships 1): a missing key must land on the
/// Java default, not on the dist value. Their burst is 1, Java's behaviour, and
/// has no key. Of the two Java lacks, a chat macro sends its twelve lines at
/// once, and the clan entry window asks for several lists as it opens.
const DEFAULTS: [(FloodAction, i32, i32); FloodAction::COUNT] = [
    (FloodAction::UseItem, 4, 1),
    (FloodAction::RollDice, 42, 1),
    (FloodAction::ItemPetSummon, 16, 1),
    (FloodAction::HeroVoice, 100, 1),
    (FloodAction::GlobalChat, 5, 1),
    (FloodAction::Subclass, 20, 1),
    (FloodAction::DropItem, 10, 1),
    (FloodAction::ServerBypass, 1, 1),
    (FloodAction::MultiSell, 1, 1),
    (FloodAction::Transaction, 10, 1),
    (FloodAction::Manufacture, 3, 1),
    (FloodAction::SendMail, 100, 1),
    (FloodAction::CharacterSelect, 30, 1),
    (FloodAction::ItemAuction, 9, 1),
    (FloodAction::PlayerAction, 3, 1),
    (FloodAction::Chat, 5, 12),
    (FloodAction::ClanSearch, 5, 10),
];

impl FloodAction {
    #[must_use]
    pub fn index(self) -> usize {
        self as usize
    }

    /// Java `FloodProtectorConfig.FLOOD_PROTECTOR_TYPE` — the name that leads
    /// every log line, kept verbatim so operator-facing output matches.
    #[must_use]
    pub fn type_name(self) -> String {
        format!("{}FloodProtector", self.into_str())
    }
}

/// `FloodProtector<X>PunishmentType` — Java compares the raw string against
/// `"kick"`, `"ban"` and `"jail"`, so anything else (including the shipped
/// `none`) applies no punishment at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, strum::EnumString)]
#[strum(serialize_all = "lowercase")]
pub enum FloodPunishment {
    #[default]
    #[strum(serialize = "none", serialize = "")]
    None,
    /// Close the connection (Java `Disconnection.of(client).defaultSequence`).
    Kick,
    /// `PunishmentAffect.ACCOUNT` + `PunishmentType.BAN`.
    Ban,
    /// `PunishmentAffect.CHARACTER` + `PunishmentType.JAIL`.
    Jail,
}

impl FloodPunishment {
    fn parse(raw: &str) -> Self {
        raw.parse().unwrap_or_else(|_| {
            // Java falls through its if/else chain silently; the warning is
            // ours, so a typo'd punishment type is not mistaken for "off".
            tracing::warn!(
                "FloodProtector: unknown PunishmentType '{raw}' — no punishment applied."
            );
            FloodPunishment::None
        })
    }
}

/// One protector slot's settings (Java `FloodProtectorConfig`).
#[derive(Debug, Clone, Copy, Default)]
pub struct FloodProtectorConfig {
    /// Game ticks (100 ms) in which only one request is allowed. **`0` disables
    /// the protector** — `UseItem` ships `0` "to match retail".
    pub interval: i32,
    /// Not Java's: requests taken at once before the interval counts. Each
    /// interval gives one back. 0 and 1 are both Java's one per interval.
    pub burst: i32,
    pub log_flooding: bool,
    /// Requests inside one interval before the punishment fires. `0` = never
    /// punish, which is what every slot ships on this dist.
    pub punishment_limit: i32,
    pub punishment_type: FloodPunishment,
    /// Absolute duration in **milliseconds** (Java multiplies the ini's minutes
    /// by 60000). `0` = forever.
    pub punishment_time_millis: i64,
}

impl FloodProtectorConfig {
    /// A protector with `interval <= 0` is off: Java's `curTick < _nextGameTick`
    /// can never hold once the interval stops advancing the next tick past the
    /// current one, so every request passes.
    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.interval > 0
    }

    /// Ticks of interval a client may run up ahead of time.
    #[must_use]
    pub fn burst_ticks(&self) -> i64 {
        (i64::from(self.burst) - 1).max(0) * i64::from(self.interval)
    }
}

/// All slots, indexed by [`FloodAction::index`].
#[derive(Debug, Clone)]
pub struct FloodProtectorsConfig {
    by_action: [FloodProtectorConfig; FloodAction::COUNT],
}

impl Default for FloodProtectorsConfig {
    /// Java's code defaults (what an absent `FloodProtector.ini` would give):
    /// every interval and burst at its built-in value, no logging, no punishment.
    fn default() -> Self {
        let mut by_action = [FloodProtectorConfig::default(); FloodAction::COUNT];
        for (action, interval, burst) in DEFAULTS {
            by_action[action.index()] = FloodProtectorConfig {
                interval,
                burst,
                ..Default::default()
            };
        }
        Self { by_action }
    }
}

impl FloodProtectorsConfig {
    #[must_use]
    pub fn get(&self, action: FloodAction) -> &FloodProtectorConfig {
        &self.by_action[action.index()]
    }

    /// Every slot off — an ini of all-zero intervals, which is a configuration
    /// Java accepts and the dist already uses for `UseItem`.
    ///
    /// The game-loop test fixtures start here **on purpose**: those tests drive
    /// whole interactions (deposit → withdraw → assert) from a single game
    /// tick, which the shipped 1-second `Transaction` window would refuse, and
    /// silently throttled fixtures are how a real assertion gets weakened to
    /// make a test pass again. The protector's own behaviour is covered by
    /// `game_loop::tests::flood_tests`, which turns it back on explicitly.
    #[must_use]
    pub fn disabled() -> Self {
        Self {
            by_action: [FloodProtectorConfig::default(); FloodAction::COUNT],
        }
    }

    /// Turn **one** slot off (interval 0), leaving the others as they
    /// are — the middle ground between the shipped config and [`disabled`].
    ///
    /// For a test that exercises a real flow through a protector whose only
    /// effect on it is a wait: the e2e client re-selects a character within
    /// milliseconds, which no human does and the 3-second `CharacterSelect`
    /// window would swallow. Reach for this rather than [`disabled`] so the
    /// remaining protectors still gate the flow being tested.
    ///
    /// [`disabled`]: Self::disabled
    pub fn disable(&mut self, action: FloodAction) {
        self.by_action[action.index()].interval = 0;
    }
}

impl IniSection for FloodProtectorsConfig {
    const FILE: &'static str = "config/FloodProtector.ini";

    fn from_parser(p: &PropertiesParser) -> Self {
        let mut by_action = [FloodProtectorConfig::default(); FloodAction::COUNT];
        for (action, interval, burst) in DEFAULTS {
            let stem = action.into_str();
            by_action[action.index()] = FloodProtectorConfig {
                interval: p.get_int(&format!("FloodProtector{stem}Interval"), interval),
                // Only the slots Java lacks have the key.
                burst: match burst {
                    1 => 1,
                    burst => p.get_int(&format!("FloodProtector{stem}Burst"), burst),
                },
                log_flooding: p.get_bool(&format!("FloodProtector{stem}LogFlooding"), false),
                punishment_limit: p.get_int(&format!("FloodProtector{stem}PunishmentLimit"), 0),
                punishment_type: FloodPunishment::parse(
                    p.get_string(&format!("FloodProtector{stem}PunishmentType"), "none")
                        .trim(),
                ),
                // Java: `getInt(...) * 60000L` — the ini is in minutes.
                punishment_time_millis: i64::from(
                    p.get_int(&format!("FloodProtector{stem}PunishmentTime"), 0),
                ) * 60_000,
            };
        }
        Self { by_action }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parser(body: &str) -> PropertiesParser {
        PropertiesParser::from_content("FloodProtector.ini", body)
    }

    /// The shipped dist values, read through the real key names.
    #[test]
    fn reads_the_dist_shape() {
        let p = parser(
            "FloodProtectorUseItemInterval = 0\n\
             FloodProtectorTransactionInterval = 10\n\
             FloodProtectorTransactionLogFlooding = True\n\
             FloodProtectorTransactionPunishmentLimit = 5\n\
             FloodProtectorTransactionPunishmentType = jail\n\
             FloodProtectorTransactionPunishmentTime = 3\n",
        );
        let cfg = FloodProtectorsConfig::from_parser(&p);

        let tx = cfg.get(FloodAction::Transaction);
        assert_eq!(tx.interval, 10);
        assert!(tx.log_flooding);
        assert_eq!(tx.punishment_limit, 5);
        assert_eq!(tx.punishment_type, FloodPunishment::Jail);
        assert_eq!(
            tx.punishment_time_millis, 180_000,
            "the ini is in minutes; Java stores millis"
        );

        assert!(
            !cfg.get(FloodAction::UseItem).is_enabled(),
            "interval 0 disables the protector — the dist ships UseItem off to match retail"
        );
    }

    /// A key that is absent must land on Java's **code** default, not on
    /// whatever the dist happens to ship: `ServerBypass` defaults to 1 tick in
    /// `Config.java` while the shipped ini says 5.
    #[test]
    fn missing_keys_fall_back_to_the_java_code_defaults() {
        let cfg = FloodProtectorsConfig::from_parser(&parser(""));
        assert_eq!(cfg.get(FloodAction::ServerBypass).interval, 1);
        assert_eq!(cfg.get(FloodAction::PlayerAction).interval, 3);
        assert_eq!(cfg.get(FloodAction::RollDice).interval, 42);
        assert_eq!(cfg.get(FloodAction::UseItem).interval, 4);
        assert_eq!(
            cfg.get(FloodAction::Transaction).punishment_type,
            FloodPunishment::None
        );
    }

    /// `Burst` is 1 and has no key, so Java's slots keep Java's behaviour. The two
    /// slots Java lacks are on, with room for a macro, even without their keys:
    /// a server updated without its ini is protected too.
    #[test]
    fn burst_is_one_but_for_the_two_new_slots() {
        let cfg = FloodProtectorsConfig::from_parser(&parser("FloodProtectorDropItemBurst = 3\n"));
        assert_eq!(cfg.get(FloodAction::Transaction).burst_ticks(), 0);
        assert_eq!(cfg.get(FloodAction::DropItem).burst_ticks(), 0);
        let chat = FloodProtectorsConfig::from_parser(&parser("FloodProtectorChatBurst = 3\n"));
        assert_eq!(chat.get(FloodAction::Chat).burst_ticks(), 10);
        for (action, burst) in [(FloodAction::Chat, 12), (FloodAction::ClanSearch, 10)] {
            let slot = cfg.get(action);
            assert_eq!((slot.interval, slot.burst), (5, burst));
        }
    }

    /// Java's punishment dispatch is three string equality tests, so an
    /// unrecognised value is silently "no punishment" rather than an error.
    #[test]
    fn an_unknown_punishment_type_disables_the_punishment() {
        let cfg = FloodProtectorsConfig::from_parser(&parser(
            "FloodProtectorDropItemPunishmentType = explode\n",
        ));
        assert_eq!(
            cfg.get(FloodAction::DropItem).punishment_type,
            FloodPunishment::None
        );
    }

    /// The index/table pairing is load-bearing: every slot must round-trip
    /// through its own discriminant, or two protectors share one counter.
    #[test]
    fn every_action_indexes_its_own_slot() {
        for (i, (action, ..)) in DEFAULTS.iter().enumerate() {
            assert_eq!(action.index(), i, "{} is misplaced", action.type_name());
        }
    }
}
