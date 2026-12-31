use enum_ordinalize::Ordinalize;

use commons::config::{IniSection, PropertiesParser};

/// The discriminant indexes `FloodProtectorsConfig::by_action` and the
/// per-client state. The variant name is the ini key stem
/// (`FloodProtector<stem>Interval`).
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
    Chat,
    ClanSearch,
}

/// In discriminant order. A missing key falls back to these built-in defaults,
/// which can differ from the shipped ini; burst is 1 except for the two slots
/// that need a macro's worth at once.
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

    #[must_use]
    pub fn type_name(self) -> String {
        format!("{}FloodProtector", self.into_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, strum::EnumString)]
#[strum(serialize_all = "lowercase")]
pub enum FloodPunishment {
    #[default]
    #[strum(serialize = "none", serialize = "")]
    None,
    Kick,
    Ban,
    Jail,
}

impl FloodPunishment {
    fn parse(raw: &str) -> Self {
        raw.parse().unwrap_or_else(|_| {
            tracing::warn!(
                "FloodProtector: unknown PunishmentType '{raw}' — no punishment applied."
            );
            FloodPunishment::None
        })
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct FloodProtectorConfig {
    /// Game ticks (100 ms) in which only one request is allowed; 0 disables the
    /// protector.
    pub interval: i32,
    /// Requests taken at once before the interval counts; each interval gives
    /// one back. 0 and 1 both mean one per interval.
    pub burst: i32,
    pub log_flooding: bool,
    /// Requests inside one interval before the punishment fires; 0 means never.
    pub punishment_limit: i32,
    pub punishment_type: FloodPunishment,
    /// Milliseconds (the ini is in minutes); 0 means forever.
    pub punishment_time_millis: i64,
}

impl FloodProtectorConfig {
    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.interval > 0
    }

    #[must_use]
    pub fn burst_ticks(&self) -> i64 {
        (i64::from(self.burst) - 1).max(0) * i64::from(self.interval)
    }
}

#[derive(Debug, Clone)]
pub struct FloodProtectorsConfig {
    by_action: [FloodProtectorConfig; FloodAction::COUNT],
}

impl Default for FloodProtectorsConfig {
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

    /// Game-loop tests start with every slot off because they drive whole
    /// interactions within one tick.
    #[must_use]
    pub fn disabled() -> Self {
        Self {
            by_action: [FloodProtectorConfig::default(); FloodAction::COUNT],
        }
    }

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

    /// The two extra slots are on even without their keys, so a server updated
    /// without its ini is protected too.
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

    #[test]
    fn every_action_indexes_its_own_slot() {
        for (i, (action, ..)) in DEFAULTS.iter().enumerate() {
            assert_eq!(action.index(), i, "{} is misplaced", action.type_name());
        }
    }
}
