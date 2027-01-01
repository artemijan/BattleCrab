//! May use `commons` and plain types elsewhere in `data`, never a higher crate.

use commons::config::IniSection;
pub mod attribute_system;
pub mod auto_play;
pub mod auto_potions;
pub mod balthus_knights;
pub mod bot_report;
pub mod captcha;
pub mod champion;
pub mod character;
pub mod chat_filter;
pub mod classes;
pub mod community_board;
pub mod custom_misc;
pub mod custom_pvp;
pub mod dualbox;
pub mod feature;
pub mod flood_protector;
pub mod general;
pub mod geoengine;
pub mod hexid;
pub mod ipconfig;
pub mod network;
pub mod npc;
pub mod offline_trade;
pub mod premium;
pub mod rates;
pub mod secondary_auth;
pub mod security;
pub mod sell_buffs;
pub mod server;
pub mod training_camp;

pub use attribute_system::AttributeSystemConfig;
pub use auto_play::AutoPlayConfig;
pub use auto_potions::AutoPotionsConfig;
pub use bot_report::BotReportConfig;
pub use captcha::CaptchaConfig;
pub use champion::ChampionConfig;
pub use character::CharacterConfig;
pub use chat_filter::ChatFilterConfig;
pub use community_board::CommunityBoardConfig;
pub use custom_misc::{
    AllowedRacesConfig, BankingConfig, BossAnnouncementsConfig, CustomMailConfig, CustomMiscConfig,
};
pub use custom_pvp::{
    ChatModerationConfig, NoblessMasterConfig, PvpRewardConfig, PvpTitleColorConfig,
    RandomSpawnsConfig,
};
pub use dualbox::DualboxConfig;
pub use feature::FeatureConfig;
pub use flood_protector::FloodProtectorsConfig;
pub use general::GeneralConfig;
pub use geoengine::GeoEngineConfig;
pub use hexid::HexId;
pub use ipconfig::IpConfig;
pub use npc::NpcConfig;
pub use offline_trade::OfflineTradeConfig;
pub use premium::PremiumConfig;
pub use secondary_auth::SecondaryAuthConfig;
pub use sell_buffs::SellBuffsConfig;
pub use training_camp::TrainingCampConfig;
pub mod ceremony_of_chaos;
pub mod common;
pub mod gracia_seeds;
pub mod grand_boss;
pub mod olympiad;
pub mod pvp;
pub mod underground_coliseum;

pub use balthus_knights::BalthusKnightsConfig;
pub use ceremony_of_chaos::CeremonyOfChaosConfig;
pub use gracia_seeds::GraciaSeedsConfig;
pub use grand_boss::GrandBossConfig;
pub use olympiad::OlympiadConfig;
pub use pvp::PvpConfig;
pub use rates::RatesConfig;
pub use security::SecurityConfig;
pub use server::ServerConfig;
pub use underground_coliseum::UndergroundColiseumConfig;

#[derive(Debug, Clone, Default)]
pub struct CombatConfig {
    pub server: ServerConfig,
    pub character: CharacterConfig,
    pub npc: NpcConfig,
    pub rates: RatesConfig,
    pub pvp: PvpConfig,
    pub olympiad: OlympiadConfig,
    pub ceremony_of_chaos: CeremonyOfChaosConfig,
    pub underground_coliseum: UndergroundColiseumConfig,
    pub grand_boss: GrandBossConfig,
    pub gracia_seeds: GraciaSeedsConfig,
    pub balthus_knights: BalthusKnightsConfig,
    pub general: GeneralConfig,
    pub community_board: CommunityBoardConfig,
    pub premium: PremiumConfig,
    pub feature: FeatureConfig,
    pub offline_trade: OfflineTradeConfig,
    pub dualbox: DualboxConfig,
    pub champion: ChampionConfig,
    pub banking: BankingConfig,
    pub boss_announcements: BossAnnouncementsConfig,
    pub custom_misc: CustomMiscConfig,
    pub allowed_races: AllowedRacesConfig,
    pub pvp_reward: PvpRewardConfig,
    pub pvp_title_color: PvpTitleColorConfig,
    pub random_spawns: RandomSpawnsConfig,
    pub chat_moderation: ChatModerationConfig,
    pub nobless_master: NoblessMasterConfig,
    pub game_server_hosts: Vec<String>,
    pub sell_buffs: SellBuffsConfig,
    pub auto_potions: AutoPotionsConfig,
    pub captcha: CaptchaConfig,
    pub custom_mail: CustomMailConfig,
    pub auto_play: AutoPlayConfig,
    pub flood_protector: FloodProtectorsConfig,
    pub chat_filter: ChatFilterConfig,
    pub bot_report: BotReportConfig,
    pub attribute_system: AttributeSystemConfig,
    pub training_camp: TrainingCampConfig,
    pub secondary_auth: SecondaryAuthConfig,
}

pub struct Config {
    pub server: ServerConfig,
    pub character: CharacterConfig,
    pub feature: FeatureConfig,
    pub general: GeneralConfig,
    pub geoengine: GeoEngineConfig,
    pub npc: NpcConfig,
    pub rates: RatesConfig,
    pub pvp: PvpConfig,
    pub olympiad: OlympiadConfig,
    pub ceremony_of_chaos: CeremonyOfChaosConfig,
    pub underground_coliseum: UndergroundColiseumConfig,
    pub grand_boss: GrandBossConfig,
    pub gracia_seeds: GraciaSeedsConfig,
    pub balthus_knights: BalthusKnightsConfig,
    pub community_board: CommunityBoardConfig,
    pub premium: PremiumConfig,
    pub offline_trade: OfflineTradeConfig,
    pub dualbox: DualboxConfig,
    pub champion: ChampionConfig,
    pub banking: BankingConfig,
    pub boss_announcements: BossAnnouncementsConfig,
    pub custom_misc: CustomMiscConfig,
    pub allowed_races: AllowedRacesConfig,
    pub pvp_reward: PvpRewardConfig,
    pub pvp_title_color: PvpTitleColorConfig,
    pub random_spawns: RandomSpawnsConfig,
    pub chat_moderation: ChatModerationConfig,
    pub nobless_master: NoblessMasterConfig,
    pub sell_buffs: SellBuffsConfig,
    pub auto_potions: AutoPotionsConfig,
    pub captcha: CaptchaConfig,
    pub custom_mail: CustomMailConfig,
    pub auto_play: AutoPlayConfig,
    pub flood_protector: FloodProtectorsConfig,
    pub network: network::NetworkConfig,
    pub security: SecurityConfig,
    pub chat_filter: ChatFilterConfig,
    pub bot_report: BotReportConfig,
    pub attribute_system: AttributeSystemConfig,
    pub training_camp: TrainingCampConfig,
    pub secondary_auth: SecondaryAuthConfig,

    pub ip_config: IpConfig,

    pub hex_id: Vec<u8>,
    pub server_id: i32,
    pub hexid_path: String,

    pub reserve_host_on_login: bool,
    pub server_gmonly: bool,
}

/// Leading `./` is stripped before joining; absolute paths are returned
/// untouched.
pub(crate) fn datapack_path(root: &str, value: &str) -> String {
    if std::path::Path::new(value).is_absolute() {
        return value.to_string();
    }
    format!("{root}{}", value.trim_start_matches("./"))
}

impl Config {
    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }

    /// `root` is a prefix joined onto each path: it ends in `/` or is empty.
    /// The process is not chdir'ed, so non-datapack paths such as the SQLite
    /// `URL` resolve against the start directory.
    #[must_use]
    pub fn load_from(root: &str) -> Self {
        let server = ServerConfig::load_from(root);
        let character = CharacterConfig::load_from(root);
        let feature = FeatureConfig::load_from(root);
        let general = GeneralConfig::load_from(root);
        let server_gm_only = general.server_gm_only;
        let geoengine = GeoEngineConfig::load_from(root);
        let npc = NpcConfig::load_from(root);
        let rates = RatesConfig::load_from(root);
        let pvp = PvpConfig::load_from(root);
        let olympiad = OlympiadConfig::load_from(root);
        let ceremony_of_chaos = CeremonyOfChaosConfig::load_from(root);
        let underground_coliseum = UndergroundColiseumConfig::load_from(root);
        let grand_boss = GrandBossConfig::load_from(root);
        let gracia_seeds = GraciaSeedsConfig::load_from(root);
        let balthus_knights = BalthusKnightsConfig::load_from(root);
        let community_board = CommunityBoardConfig::load_from(root);
        let premium = PremiumConfig::load_from(root);
        let offline_trade = OfflineTradeConfig::load_from(root);
        let dualbox = DualboxConfig::load_from(root);
        let champion = ChampionConfig::load_from(root);
        let banking = BankingConfig::load_from(root);
        let boss_announcements = BossAnnouncementsConfig::load_from(root);
        let custom_misc = CustomMiscConfig::load_from(root);
        let allowed_races = AllowedRacesConfig::load_from(root);
        let pvp_reward = PvpRewardConfig::load_from(root);
        let pvp_title_color = PvpTitleColorConfig::load_from(root);
        let random_spawns = RandomSpawnsConfig::load_from(root);
        let chat_moderation = ChatModerationConfig::load_from(root);
        let nobless_master = NoblessMasterConfig::load_from(root);
        let sell_buffs = SellBuffsConfig::load_from(root);
        let auto_potions = AutoPotionsConfig::load_from(root);
        let captcha = CaptchaConfig::load_from(root);
        let custom_mail = CustomMailConfig::load_from(root);
        let auto_play = AutoPlayConfig::load_from(root);
        let flood_protector = FloodProtectorsConfig::load_from(root);
        let network = network::NetworkConfig::load_from(root);
        let security = SecurityConfig::load_from(root);
        let chat_filter = ChatFilterConfig::load_from(root);
        let bot_report = BotReportConfig::load_from(root);
        let attribute_system = AttributeSystemConfig::load_from(root);
        let training_camp = TrainingCampConfig::load_from(root);
        let secondary_auth = SecondaryAuthConfig::load_from(root);
        let ip_config = IpConfig::load_from(root);
        let hex = HexId::load_from(root, server.request_id);
        Self {
            server,
            character,
            feature,
            general,
            geoengine,
            npc,
            rates,
            pvp,
            olympiad,
            ceremony_of_chaos,
            underground_coliseum,
            grand_boss,
            gracia_seeds,
            balthus_knights,
            community_board,
            premium,
            offline_trade,
            dualbox,
            champion,
            banking,
            boss_announcements,
            custom_misc,
            allowed_races,
            pvp_reward,
            pvp_title_color,
            random_spawns,
            chat_moderation,
            nobless_master,
            sell_buffs,
            auto_potions,
            captcha,
            custom_mail,
            auto_play,
            flood_protector,
            network,
            security,
            chat_filter,
            bot_report,
            attribute_system,
            training_camp,
            secondary_auth,
            ip_config,
            hexid_path: hex.path.clone(),
            hex_id: hex.hex_id,
            server_id: hex.server_id,
            reserve_host_on_login: false,
            server_gmonly: server_gm_only,
        }
    }

    #[must_use]
    pub fn combat(&self) -> CombatConfig {
        CombatConfig {
            server: self.server.clone(),
            character: self.character.clone(),
            npc: self.npc.clone(),
            rates: self.rates.clone(),
            pvp: self.pvp,
            olympiad: self.olympiad.clone(),
            ceremony_of_chaos: self.ceremony_of_chaos.clone(),
            underground_coliseum: self.underground_coliseum.clone(),
            grand_boss: self.grand_boss.clone(),
            gracia_seeds: self.gracia_seeds.clone(),
            balthus_knights: self.balthus_knights.clone(),
            general: self.general.clone(),
            community_board: self.community_board.clone(),
            premium: self.premium.clone(),
            feature: self.feature.clone(),
            offline_trade: self.offline_trade.clone(),
            dualbox: self.dualbox.clone(),
            champion: self.champion.clone(),
            banking: self.banking.clone(),
            boss_announcements: self.boss_announcements.clone(),
            custom_misc: self.custom_misc.clone(),
            allowed_races: self.allowed_races.clone(),
            pvp_reward: self.pvp_reward.clone(),
            pvp_title_color: self.pvp_title_color.clone(),
            random_spawns: self.random_spawns.clone(),
            chat_moderation: self.chat_moderation.clone(),
            nobless_master: self.nobless_master.clone(),
            game_server_hosts: self.ip_config.hosts().to_vec(),
            sell_buffs: self.sell_buffs.clone(),
            auto_potions: self.auto_potions.clone(),
            captcha: self.captcha.clone(),
            custom_mail: self.custom_mail.clone(),
            auto_play: self.auto_play.clone(),
            flood_protector: self.flood_protector.clone(),
            chat_filter: self.chat_filter.clone(),
            bot_report: self.bot_report.clone(),
            attribute_system: self.attribute_system.clone(),
            training_camp: self.training_camp.clone(),
            secondary_auth: self.secondary_auth.clone(),
        }
    }
}

#[cfg(test)]
mod datapack_path_tests {
    use super::datapack_path;

    #[test]
    fn an_ini_path_joins_onto_the_datapack_root() {
        for (root, value, expected, why) in [
            (
                "dist/game/",
                "data/html",
                "dist/game/data/html",
                "a relative path is under the root",
            ),
            (
                "dist/game/",
                "./data/geodata/",
                "dist/game/data/geodata/",
                "the leading `./` the inis use is stripped",
            ),
            // Trimming `../` like `./` would silently move the backups inside
            // the datapack.
            (
                "dist/game/",
                "../backup/",
                "dist/game/../backup/",
                "`../` still leaves the datapack",
            ),
            (
                "dist/game/",
                "/srv/l2/geodata",
                "/srv/l2/geodata",
                "an absolute path is left alone",
            ),
            (
                "",
                "./data/geodata/",
                "data/geodata/",
                "an empty root is the working directory",
            ),
        ] {
            assert_eq!(datapack_path(root, value), expected, "{why}");
        }
    }
}
