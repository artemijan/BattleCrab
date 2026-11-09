//! Port of the game-server sections of `org.l2jmobius.Config`.
//!
//! Reads the **existing** `dist/game/config/*.ini` files verbatim through the
//! shared [`PropertiesParser`](commons::config::PropertiesParser). Ported
//! incrementally: each milestone adds the ini files / keys its subsystem needs.

pub mod achievement_box;
pub mod aden_laboratory;
pub mod attendance;
pub mod auto_play;
pub mod auto_potions;
pub mod bot_report;
pub mod captcha;
pub mod champion;
pub mod character;
pub mod chat_filter;
pub mod class_balance;
pub mod community_board;
pub mod custom_misc;
pub mod custom_pvp;
pub mod dualbox;
pub mod feature;
pub mod flood_protector;
pub mod fort_siege;
pub mod game_assistant;
pub mod general;
pub mod geoengine;
pub mod hexid;
pub mod hunt_pass;
pub mod ipconfig;
pub mod magic_lamp;
pub mod multilingual;
pub mod network;
pub mod npc;
pub mod offline_play;
pub mod offline_trade;
pub mod orc_fortress;
pub mod premium;
pub mod prison;
pub mod random_craft;
pub mod rates;
pub mod relic_system;
pub mod resurrect_by_payment;
pub mod security;
pub mod sell_buffs;
pub mod server;
pub mod siege;
pub mod timeline;
pub mod training_camp;
pub mod vip;
pub mod world_exchange;

pub use achievement_box::AchievementBoxConfig;
pub use aden_laboratory::AdenLaboratoryConfig;
pub use attendance::AttendanceRewardsConfig;
pub use auto_play::AutoPlayConfig;
pub use auto_potions::AutoPotionsConfig;
pub use bot_report::BotReportConfig;
pub use captcha::CaptchaConfig;
pub use champion::ChampionConfig;
pub use character::CharacterConfig;
pub use chat_filter::ChatFilterConfig;
pub use class_balance::ClassBalanceConfig;
pub use community_board::CommunityBoardConfig;
pub use custom_misc::{
    AllowedRacesConfig, BankingConfig, BossAnnouncementsConfig, CancelReturnConfig,
    ClientUiFeaturesConfig, CustomDepositableItemsConfig, CustomMailConfig, CustomMiscConfig,
    FakePlayersConfig, FreeMountsConfig, MerchantZeroSellPriceConfig, NpcStatMultipliersConfig,
    RebirthConfig, ScreenWelcomeMessageConfig, ServerTimeConfig, StartingConfig, TransmogConfig,
    WeddingConfig,
};
pub use custom_pvp::{
    CustomNpcConfig, FactionSystemConfig, PvpAnnounceConfig, PvpRewardConfig, PvpTitleColorConfig,
    RandomSpawnsConfig,
};
pub use dualbox::DualboxConfig;
pub use feature::FeatureConfig;
pub use flood_protector::FloodProtectorsConfig;
pub use fort_siege::FortSiegeConfig;
pub use game_assistant::GameAssistantConfig;
pub use general::GeneralConfig;
pub use geoengine::GeoEngineConfig;
pub use hexid::HexId;
pub use hunt_pass::HuntPassConfig;
pub use ipconfig::IpConfig;
pub use magic_lamp::MagicLampConfig;
pub use multilingual::MultilingualConfig;
pub use npc::NpcConfig;
pub use offline_play::OfflinePlayConfig;
pub use offline_trade::OfflineTradeConfig;
pub use premium::PremiumConfig;
pub use relic_system::RelicSystemConfig;
pub use resurrect_by_payment::ResurrectByPaymentConfig;
pub use sell_buffs::SellBuffsConfig;
pub use timeline::TimelineConfig;
pub use training_camp::TrainingCampConfig;
pub use vip::VipSystemConfig;
pub use world_exchange::WorldExchangeConfig;
mod common;
pub mod grand_boss;
pub mod olympiad;
pub mod pvp;

pub use grand_boss::GrandBossConfig;
pub use olympiad::OlympiadConfig;
pub use orc_fortress::OrcFortressConfig;
pub use prison::PrisonConfig;
pub use pvp::PvpConfig;
pub use random_craft::RandomCraftConfig;
pub use rates::RatesConfig;
pub use security::SecurityConfig;
pub use server::ServerConfig;
pub use siege::SiegeConfig;

/// The config keys the combat/AI/reward systems read at runtime, bundled so
/// they travel to the game thread as one value (`World.cfg`). Tests get Java
/// defaults via `Default` (notably ×1 rates).
#[derive(Debug, Clone, Default)]
pub struct CombatConfig {
    /// `ipconfig.xml`'s server addresses (Java `GAME_SERVER_HOSTS`), which
    /// `//punishment_add` refuses to ban.
    pub game_server_hosts: Vec<String>,
    /// `Server.ini`: the restart settings, `MaximumOnlineUsers` and the server
    /// list fields the game loop reads. The network half is read once at boot
    /// in `main`.
    pub server: ServerConfig,
    pub character: CharacterConfig,
    pub npc: NpcConfig,
    pub rates: RatesConfig,
    /// `PVP.ini` — flag timers, reputation bounds, the (inert) anti-feed block.
    pub pvp: PvpConfig,
    /// `Olympiad.ini` — the season clock, point economy and match rules.
    pub olympiad: OlympiadConfig,
    /// `GrandBoss.ini` respawn windows, read by the grand-boss lifecycle.
    pub grand_boss: GrandBossConfig,
    /// General.ini runtime keys the game thread reads (ground-item auto-destroy,
    /// …). The GM-startup keys of `GeneralConfig` travel separately via
    /// `data.gm`; this carries the rest.
    pub general: GeneralConfig,
    /// Community board (BBS) settings + the buff/teleport whitelists.
    pub community_board: CommunityBoardConfig,
    /// `Custom/PremiumSystem.ini` — the account-premium reward multipliers.
    pub premium: PremiumConfig,
    /// `Feature.ini` — the wyvern-riding gates (WyvernManager reads them).
    pub feature: FeatureConfig,
    /// `Custom/OfflineTrade.ini` — the offline-shop lifecycle.
    pub offline_trade: OfflineTradeConfig,
    /// `Custom/OfflinePlay.ini` — `.offlineplay` and its boot restore.
    pub offline_play: OfflinePlayConfig,
    /// `Custom/MultilingualSupport.ini` — the player's language.
    pub multilingual: MultilingualConfig,
    /// `Custom/DualboxCheck.ini` — the per-IP participation caps.
    pub dualbox: DualboxConfig,
    /// `Custom/ChampionMonsters.ini` — the champion-monster lottery and its
    /// stat / reward multipliers.
    pub champion: ChampionConfig,
    /// `Custom/Banking.ini` — the adena ↔ goldbar voiced commands.
    pub banking: BankingConfig,
    /// `Custom/Rebirth.ini` — the rebirth NPC.
    pub rebirth: RebirthConfig,
    /// `Custom/MerchantZeroSellPrice.ini`.
    pub merchant_zero_sell_price: MerchantZeroSellPriceConfig,
    /// `Custom/ServerTime.ini`.
    pub server_time: ServerTimeConfig,
    /// `Custom/FreeMounts.ini`.
    pub free_mounts: FreeMountsConfig,
    /// `Custom/CancelReturn.ini`.
    pub cancel_return: CancelReturnConfig,
    /// `Custom/ClassBalance.ini`.
    pub class_balance: ClassBalanceConfig,
    /// `FortSiege.ini`.
    pub fort_siege: FortSiegeConfig,
    /// `Siege.ini`'s scalar keys and relics.
    pub siege: SiegeConfig,
    /// `Custom/Timeline.ini`.
    pub timeline: TimelineConfig,
    /// `Custom/ScreenWelcomeMessage.ini`.
    pub screen_welcome_message: ScreenWelcomeMessageConfig,
    /// `Custom/CustomDepositableItems.ini`.
    pub custom_depositable_items: CustomDepositableItemsConfig,
    /// `Custom/NpcStatMultipliers.ini`.
    pub npc_stat_multipliers: NpcStatMultipliersConfig,
    /// `Custom/FactionSystem.ini` — Good against Evil.
    pub faction: FactionSystemConfig,
    /// `Custom/StartingLocation.ini` + `Custom/StartingTitle.ini`.
    pub starting: StartingConfig,
    /// `Custom/Transmog.ini`.
    pub transmog: TransmogConfig,
    /// `Custom/Wedding.ini`.
    pub wedding: WeddingConfig,
    /// `Custom/FakePlayers.ini`.
    pub fake_players: FakePlayersConfig,
    /// `Custom/BossAnnouncements.ini` — the server-wide boss spawn lines.
    pub boss_announcements: BossAnnouncementsConfig,
    /// `Custom/OnlineInfo.ini` + `PrivateStoreRange.ini` + `WalkerBotProtection.ini`.
    pub custom_misc: CustomMiscConfig,
    /// `Custom/AllowedPlayerRaces.ini` — read by character creation, which runs
    /// on the game thread like everything else.
    pub allowed_races: AllowedRacesConfig,
    /// `Custom/PvpRewardItem.ini` — the per-kill item payout.
    pub pvp_reward: PvpRewardConfig,
    pub pvp_announce: PvpAnnounceConfig,
    /// `Custom/PvpTitleColor.ini` — the PvP-count title/colour ladder.
    pub pvp_title_color: PvpTitleColorConfig,
    /// `Custom/RandomSpawns.ini` — the monster spawn-point jitter.
    pub random_spawns: RandomSpawnsConfig,
    /// `Custom/ChatModeration.ini` + `Custom/NoblessMaster.ini`.
    pub custom_npc: CustomNpcConfig,
    /// `Custom/SellBuffs.ini` — the player buff shop.
    pub sell_buffs: SellBuffsConfig,
    /// `Custom/AutoPotions.ini` — the `.apon` self-healing loop.
    pub auto_potions: AutoPotionsConfig,
    /// `Custom/CustomMailManager.ini` — the inbound mail table poll.
    pub custom_mail: CustomMailConfig,
    /// `Custom/ClientUiFeatures.ini` — the Damage Meter window.
    pub client_ui: ClientUiFeaturesConfig,
    /// `General.ini`'s auto-play block — the auto-hunt loops.
    pub auto_play: AutoPlayConfig,
    /// `WorldExchange.ini` — the world exchange market.
    pub world_exchange: WorldExchangeConfig,
    /// `Player.ini`'s die recovery by payment block.
    pub resurrect_by_payment: ResurrectByPaymentConfig,
    /// `RelicSystem.ini` — the relic window.
    pub relic_system: RelicSystemConfig,
    /// `HuntPass.ini` — the Season Pass.
    pub hunt_pass: HuntPassConfig,
    /// `GameAssistant.ini` — `ExOpenHtml`'s merchant page.
    pub game_assistant: GameAssistantConfig,
    /// `Custom/VipSystem.ini` — the VIP tiers.
    pub vip: VipSystemConfig,
    /// `MagicLamp.ini` — the magic lamp.
    pub magic_lamp: MagicLampConfig,
    /// `TrainingCamp.ini` — the training camp.
    pub training_camp: TrainingCampConfig,
    /// `AttendanceRewards.ini` — the attendance check.
    pub attendance: AttendanceRewardsConfig,
    /// `Custom/Captcha.ini` — the anti-bot captcha.
    pub captcha: CaptchaConfig,
    /// `AdenLaboratory.ini` — the Aden laboratory.
    pub aden_laboratory: AdenLaboratoryConfig,
    /// `RandomCraft.ini` — random craft.
    pub random_craft: RandomCraftConfig,
    /// `AchievementBox.ini` — the achievement box.
    pub achievement_box: AchievementBoxConfig,
    /// `Prison.ini` — the Underground Labyrinth prison.
    pub prison: PrisonConfig,
    /// `OrcFortress.ini` — the Orc Fortress battle.
    pub orc_fortress: OrcFortressConfig,
    /// `FloodProtector.ini` — the per-client packet rate limits, read by the
    /// dispatch gate.
    pub flood_protector: FloodProtectorsConfig,
    /// The `Say2` filters — `chatfilter.txt` + `BanChatChannels`.
    pub chat_filter: ChatFilterConfig,
    /// `General.ini`'s bot-report block + `BotReportPunishments.xml`.
    pub bot_report: BotReportConfig,
}

/// Aggregate of every loaded config section, owned for the process lifetime
/// (mirrors the giant static `Config` class, but as an owned value we pass
/// around rather than global mutable state — decision #4).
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
    pub grand_boss: GrandBossConfig,
    pub community_board: CommunityBoardConfig,
    pub premium: PremiumConfig,
    pub offline_trade: OfflineTradeConfig,
    pub offline_play: OfflinePlayConfig,
    pub multilingual: MultilingualConfig,
    pub dualbox: DualboxConfig,
    pub champion: ChampionConfig,
    pub banking: BankingConfig,
    pub rebirth: RebirthConfig,
    pub merchant_zero_sell_price: MerchantZeroSellPriceConfig,
    pub server_time: ServerTimeConfig,
    pub free_mounts: FreeMountsConfig,
    pub cancel_return: CancelReturnConfig,
    pub class_balance: ClassBalanceConfig,
    pub fort_siege: FortSiegeConfig,
    pub siege: SiegeConfig,
    pub timeline: TimelineConfig,
    pub screen_welcome_message: ScreenWelcomeMessageConfig,
    pub custom_depositable_items: CustomDepositableItemsConfig,
    pub npc_stat_multipliers: NpcStatMultipliersConfig,
    pub faction: FactionSystemConfig,
    pub starting: StartingConfig,
    pub transmog: TransmogConfig,
    pub wedding: WeddingConfig,
    pub fake_players: FakePlayersConfig,
    pub boss_announcements: BossAnnouncementsConfig,
    pub custom_misc: CustomMiscConfig,
    pub allowed_races: AllowedRacesConfig,
    pub pvp_reward: PvpRewardConfig,
    pub pvp_announce: PvpAnnounceConfig,
    pub pvp_title_color: PvpTitleColorConfig,
    pub random_spawns: RandomSpawnsConfig,
    pub custom_npc: CustomNpcConfig,
    pub sell_buffs: SellBuffsConfig,
    pub auto_potions: AutoPotionsConfig,
    pub custom_mail: CustomMailConfig,
    pub client_ui: ClientUiFeaturesConfig,
    pub auto_play: AutoPlayConfig,
    pub world_exchange: WorldExchangeConfig,
    pub resurrect_by_payment: ResurrectByPaymentConfig,
    pub relic_system: RelicSystemConfig,
    pub hunt_pass: HuntPassConfig,
    pub game_assistant: GameAssistantConfig,
    pub vip: VipSystemConfig,
    pub magic_lamp: MagicLampConfig,
    pub training_camp: TrainingCampConfig,
    pub attendance: AttendanceRewardsConfig,
    pub captcha: CaptchaConfig,
    pub aden_laboratory: AdenLaboratoryConfig,
    pub random_craft: RandomCraftConfig,
    pub achievement_box: AchievementBoxConfig,
    pub prison: PrisonConfig,
    pub orc_fortress: OrcFortressConfig,
    pub flood_protector: FloodProtectorsConfig,
    /// `Network.ini` — the outbound drop policy (Java `ConnectionConfig`).
    pub network: network::NetworkConfig,
    /// `Security.ini` — transport-level flood limits (no Java counterpart).
    pub security: SecurityConfig,
    pub chat_filter: ChatFilterConfig,
    pub bot_report: BotReportConfig,

    /// Network (subnet, host) pairs advertised to the login server.
    pub ip_config: IpConfig,

    /// Game-server identity on the login server (`hexid.txt` / generated).
    pub hex_id: Vec<u8>,
    pub server_id: i32,

    /// Whether the login server should reserve the GS host on login
    /// (`RESERVE_HOST_ON_LOGIN`) — still a stock default, the key is not in
    /// any `.ini` this port reads.
    pub reserve_host_on_login: bool,
    /// `General.ini`'s `ServerGMOnly` (**False** here): register with the login
    /// server as `STATUS_GM_ONLY` rather than `STATUS_AUTO`.
    ///
    /// Java also restores *this* value when a shutdown is aborted
    /// (`Shutdown.java`: `setServerStatus(SERVER_GMONLY ? GM_ONLY : AUTO)`),
    /// which is the difference between a cancelled restart reopening the server
    /// and reopening it to GMs only.
    pub server_gmonly: bool,
}

/// Joins a datapack-relative path from an ini file onto the datapack root.
///
/// Leading `./` is stripped first, because the shipped inis write paths as
/// `./data/geodata/` and `{root}./data/...` would only work by accident.
/// Absolute paths are returned untouched: an operator who wrote one meant it,
/// and silently reinterpreting it under the datapack would be worse than
/// ignoring the root.
pub(crate) fn datapack_path(root: &str, value: &str) -> String {
    if std::path::Path::new(value).is_absolute() {
        return value.to_string();
    }
    format!("{root}{}", value.trim_start_matches("./"))
}

impl Config {
    /// Java: `Config.load(ServerMode.GAME)`. Reads from the process working
    /// directory; `load_from` is the form that takes an explicit datapack root.
    pub fn load() -> Self {
        Self::load_from("")
    }

    /// Loads every ini under `root`, which is a **prefix** joined directly onto
    /// each file's relative path — so it must end in `/` (or be empty, meaning
    /// the working directory). Same convention as `GameData::load_from`.
    ///
    /// This is what lets the server run without chdir'ing into `dist/game`:
    /// the datapack is addressed explicitly, so paths that are *not* part of
    /// the datapack — above all the SQLite `URL`, which is shared with the
    /// login server — keep resolving against the directory the process was
    /// actually started in.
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
        let grand_boss = GrandBossConfig::load_from(root);
        let community_board = CommunityBoardConfig::load_from(root);
        let premium = PremiumConfig::load_from(root);
        let offline_trade = OfflineTradeConfig::load_from(root);
        let offline_play = OfflinePlayConfig::load_from(root);
        let multilingual = MultilingualConfig::load_from(root);
        let dualbox = DualboxConfig::load_from(root);
        let champion = ChampionConfig::load_from(root);
        let banking = BankingConfig::load_from(root);
        let rebirth = RebirthConfig::load_from(root);
        let merchant_zero_sell_price = MerchantZeroSellPriceConfig::load_from(root);
        let server_time = ServerTimeConfig::load_from(root);
        let free_mounts = FreeMountsConfig::load_from(root);
        let cancel_return = CancelReturnConfig::load_from(root);
        let class_balance = ClassBalanceConfig::load_from(root);
        let fort_siege = FortSiegeConfig::load_from(root);
        let siege = SiegeConfig::load_from(root);
        let timeline = TimelineConfig::load_from(root);
        let screen_welcome_message = ScreenWelcomeMessageConfig::load_from(root);
        let custom_depositable_items = CustomDepositableItemsConfig::load_from(root);
        let npc_stat_multipliers = NpcStatMultipliersConfig::load_from(root);
        let faction = FactionSystemConfig::load_from(root);
        let starting = StartingConfig::load_from(root);
        let transmog = TransmogConfig::load_from(root);
        let wedding = WeddingConfig::load_from(root);
        let fake_players = FakePlayersConfig::load_from(root);
        let boss_announcements = BossAnnouncementsConfig::load_from(root);
        let custom_misc = CustomMiscConfig::load_from(root);
        let allowed_races = AllowedRacesConfig::load_from(root);
        let pvp_reward = PvpRewardConfig::load_from(root);
        let pvp_announce = PvpAnnounceConfig::load_from(root);
        let pvp_title_color = PvpTitleColorConfig::load_from(root);
        let random_spawns = RandomSpawnsConfig::load_from(root);
        let custom_npc = CustomNpcConfig::load_from(root);
        let sell_buffs = SellBuffsConfig::load_from(root);
        let auto_potions = AutoPotionsConfig::load_from(root);
        let custom_mail = CustomMailConfig::load_from(root);
        let client_ui = ClientUiFeaturesConfig::load_from(root);
        let auto_play = AutoPlayConfig::load_from(root);
        let world_exchange = WorldExchangeConfig::load_from(root);
        let resurrect_by_payment = ResurrectByPaymentConfig::load_from(root);
        let relic_system = RelicSystemConfig::load_from(root);
        let hunt_pass = HuntPassConfig::load_from(root);
        let game_assistant = GameAssistantConfig::load_from(root);
        let vip = VipSystemConfig::load_from(root);
        let magic_lamp = MagicLampConfig::load_from(root);
        let training_camp = TrainingCampConfig::load_from(root);
        let attendance = AttendanceRewardsConfig::load_from(root);
        let captcha = CaptchaConfig::load_from(root);
        let aden_laboratory = AdenLaboratoryConfig::load_from(root);
        let random_craft = RandomCraftConfig::load_from(root);
        let achievement_box = AchievementBoxConfig::load_from(root);
        let prison = PrisonConfig::load_from(root);
        let orc_fortress = OrcFortressConfig::load_from(root);
        let flood_protector = FloodProtectorsConfig::load_from(root);
        let network = network::NetworkConfig::load_from(root);
        let security = SecurityConfig::load_from(root);
        let chat_filter = ChatFilterConfig::load_from(root);
        let bot_report = BotReportConfig::load_from(root);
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
            grand_boss,
            community_board,
            premium,
            offline_trade,
            offline_play,
            multilingual,
            dualbox,
            champion,
            banking,
            rebirth,
            merchant_zero_sell_price,
            server_time,
            free_mounts,
            cancel_return,
            class_balance,
            fort_siege,
            siege,
            timeline,
            screen_welcome_message,
            custom_depositable_items,
            npc_stat_multipliers,
            faction,
            starting,
            transmog,
            wedding,
            fake_players,
            boss_announcements,
            custom_misc,
            allowed_races,
            pvp_reward,
            pvp_announce,
            pvp_title_color,
            random_spawns,
            custom_npc,
            sell_buffs,
            auto_potions,
            custom_mail,
            client_ui,
            auto_play,
            world_exchange,
            resurrect_by_payment,
            relic_system,
            hunt_pass,
            game_assistant,
            vip,
            magic_lamp,
            training_camp,
            attendance,
            captcha,
            aden_laboratory,
            random_craft,
            achievement_box,
            prison,
            orc_fortress,
            flood_protector,
            network,
            security,
            chat_filter,
            bot_report,
            ip_config,
            hex_id: hex.hex_id,
            server_id: hex.server_id,
            reserve_host_on_login: false,
            // `General.ini`'s `ServerGMOnly` — this used to be a hard-coded
            // `false` beside a note saying "wired to config in a later
            // milestone". The status it drives is what the login server shows
            // in the server list, so an operator who set the key was
            // advertising an open server while believing it closed.
            server_gmonly: server_gm_only,
        }
    }

    /// The runtime bundle the game thread keeps on `World`.
    pub fn combat(&self) -> CombatConfig {
        CombatConfig {
            game_server_hosts: self.ip_config.hosts().to_vec(),
            server: self.server.clone(),
            character: self.character.clone(),
            npc: self.npc.clone(),
            rates: self.rates.clone(),
            pvp: self.pvp,
            olympiad: self.olympiad.clone(),
            grand_boss: self.grand_boss.clone(),
            general: self.general.clone(),
            community_board: self.community_board.clone(),
            premium: self.premium.clone(),
            feature: self.feature.clone(),
            offline_trade: self.offline_trade.clone(),
            offline_play: self.offline_play.clone(),
            multilingual: self.multilingual.clone(),
            dualbox: self.dualbox.clone(),
            champion: self.champion.clone(),
            banking: self.banking.clone(),
            rebirth: self.rebirth.clone(),
            merchant_zero_sell_price: self.merchant_zero_sell_price.clone(),
            server_time: self.server_time.clone(),
            free_mounts: self.free_mounts.clone(),
            cancel_return: self.cancel_return.clone(),
            class_balance: self.class_balance.clone(),
            fort_siege: self.fort_siege.clone(),
            siege: self.siege.clone(),
            timeline: self.timeline.clone(),
            screen_welcome_message: self.screen_welcome_message.clone(),
            custom_depositable_items: self.custom_depositable_items.clone(),
            npc_stat_multipliers: self.npc_stat_multipliers.clone(),
            faction: self.faction.clone(),
            starting: self.starting.clone(),
            transmog: self.transmog.clone(),
            wedding: self.wedding.clone(),
            fake_players: self.fake_players.clone(),
            boss_announcements: self.boss_announcements.clone(),
            custom_misc: self.custom_misc.clone(),
            allowed_races: self.allowed_races.clone(),
            pvp_reward: self.pvp_reward.clone(),
            pvp_announce: self.pvp_announce.clone(),
            pvp_title_color: self.pvp_title_color.clone(),
            random_spawns: self.random_spawns.clone(),
            custom_npc: self.custom_npc.clone(),
            sell_buffs: self.sell_buffs.clone(),
            auto_potions: self.auto_potions.clone(),
            custom_mail: self.custom_mail.clone(),
            client_ui: self.client_ui.clone(),
            auto_play: self.auto_play.clone(),
            world_exchange: self.world_exchange.clone(),
            resurrect_by_payment: self.resurrect_by_payment.clone(),
            relic_system: self.relic_system.clone(),
            hunt_pass: self.hunt_pass.clone(),
            game_assistant: self.game_assistant.clone(),
            vip: self.vip.clone(),
            magic_lamp: self.magic_lamp.clone(),
            training_camp: self.training_camp.clone(),
            attendance: self.attendance.clone(),
            captcha: self.captcha.clone(),
            aden_laboratory: self.aden_laboratory.clone(),
            random_craft: self.random_craft.clone(),
            achievement_box: self.achievement_box.clone(),
            prison: self.prison.clone(),
            orc_fortress: self.orc_fortress.clone(),
            flood_protector: self.flood_protector.clone(),
            chat_filter: self.chat_filter.clone(),
            bot_report: self.bot_report.clone(),
        }
    }
}

#[cfg(test)]
mod datapack_path_tests {
    use super::datapack_path;

    #[test]
    fn joins_relative_paths_onto_the_root() {
        assert_eq!(
            datapack_path("dist/game/", "data/html"),
            "dist/game/data/html"
        );
    }

    #[test]
    fn strips_the_leading_dot_slash_the_inis_actually_use() {
        // The shipped values are written this way; `{root}./data/...` would
        // only work by accident of path normalisation.
        assert_eq!(
            datapack_path("dist/game/", "./data/geodata/"),
            "dist/game/data/geodata/"
        );
    }

    #[test]
    fn keeps_parent_traversal_so_backup_path_still_escapes_the_datapack() {
        // BackupPath is `../backup/`, i.e. dist/backup — trimming this the way
        // `./` is trimmed would silently relocate backups inside the datapack.
        assert_eq!(
            datapack_path("dist/game/", "../backup/"),
            "dist/game/../backup/"
        );
    }

    #[test]
    fn leaves_absolute_paths_alone() {
        assert_eq!(
            datapack_path("dist/game/", "/srv/l2/geodata"),
            "/srv/l2/geodata"
        );
    }

    #[test]
    fn an_empty_root_is_the_working_directory() {
        assert_eq!(datapack_path("", "./data/geodata/"), "data/geodata/");
    }
}
