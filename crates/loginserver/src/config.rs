use commons::config::PropertiesParser;

#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a key of Server.ini or Database.ini"
)]
pub struct LoginConfig {
    pub login_bind_address: String,
    pub port_login: u16,
    pub tls_key_file: std::path::PathBuf,
    pub game_server_login_host: String,
    pub game_server_login_port: u16,

    pub database_url: String,
    pub database_max_connections: u32,

    pub login_try_before_ban: i32,
    pub login_block_after_ban: i32,
    /// Off unless set: an unknown game server is sent players and may set
    /// access levels and passwords.
    pub accept_new_gameserver: bool,

    pub enable_flood_protection: bool,
    pub fast_connection_limit: i32,
    pub normal_connection_time: i32,
    pub fast_connection_time: i32,
    pub max_connection_per_ip: i32,

    pub show_licence: bool,
    pub show_pi_agreement: bool,
    pub auto_create_accounts: bool,
    pub datapack_root: String,

    pub login_server_schedule_restart: bool,
    pub login_server_schedule_restart_time: i64,

    pub backup_database: bool,
    pub backup_path: String,
    pub backup_days: i32,
    pub backup_interval_hours: i32,

    /// Security: the status channel has no authentication, only the loopback
    /// address protects it.
    pub internal_status_bind_address: String,
    /// 0 disables the channel.
    pub internal_status_port: u16,
}

pub const LOGIN_CONFIG_FILE: &str = "dist/login/config/Server.ini";
pub const LOGIN_DATABASE_CONFIG_FILE: &str = "dist/login/config/Database.ini";

/// The login server resolves its files from the repository root, so anything
/// beside `Server.ini` must be resolved against this.
pub const LOGIN_ROOT: &str = "dist/login/";

impl LoginConfig {
    #[must_use]
    pub fn load() -> Self {
        Self::from_parsers(
            &PropertiesParser::load(LOGIN_CONFIG_FILE),
            &PropertiesParser::load(LOGIN_DATABASE_CONFIG_FILE),
        )
    }

    #[must_use]
    pub fn from_parsers(p: &PropertiesParser, db: &PropertiesParser) -> Self {
        Self {
            internal_status_bind_address: p.get_string("InternalStatusBindAddress", "127.0.0.1"),
            internal_status_port: p.get_number("InternalStatusPort", 7778),
            login_bind_address: p.get_string("LoginserverHostname", "0.0.0.0"),
            port_login: p.get_number("LoginserverPort", 2106),
            tls_key_file: std::path::Path::new(LOGIN_ROOT)
                .join(p.get_string("TlsKeyFile", "../tls.key")),
            game_server_login_host: p.get_string("LoginHostname", "127.0.0.1"),
            game_server_login_port: p.get_number("LoginPort", 9014),

            database_url: db.get_string("URL", "jdbc:sqlite:./data/l2jmobius.db"),
            database_max_connections: db.get_number::<u32>("MaximumDatabaseConnections", 5).max(1),

            login_try_before_ban: p.get_int("LoginTryBeforeBan", 5),
            login_block_after_ban: p.get_int("LoginBlockAfterBan", 900),
            accept_new_gameserver: p.get_bool("AcceptNewGameServer", false),

            enable_flood_protection: p.get_bool("EnableFloodProtection", true),
            fast_connection_limit: p.get_int("FastConnectionLimit", 15),
            normal_connection_time: p.get_int("NormalConnectionTime", 700),
            fast_connection_time: p.get_int("FastConnectionTime", 350),
            max_connection_per_ip: p.get_int("MaxConnectionPerIP", 50),

            show_licence: p.get_bool("ShowLicence", true),
            show_pi_agreement: p.get_bool("ShowPIAgreement", false),
            auto_create_accounts: p.get_bool("AutoCreateAccounts", true),
            datapack_root: p.get_string("DatapackRoot", "."),

            login_server_schedule_restart: p.get_bool("LoginRestartSchedule", false),
            // An `i32` of hours, so that its seconds fit.
            login_server_schedule_restart_time: i64::from(p.get_int("LoginRestartTime", 24)),

            backup_database: db.get_bool("BackupDatabase", false),
            backup_path: db.get_string("BackupPath", "../backup/"),
            backup_days: db.get_int("BackupDays", 30),
            backup_interval_hours: db.get_int("BackupIntervalHours", 24),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_config_keeps_the_game_server_port_closed() {
        let shipped = include_str!("../../../dist/login/config/Server.ini");
        for server_ini in [shipped, ""] {
            let config = LoginConfig::from_parsers(
                &PropertiesParser::from_content("Server.ini", server_ini),
                &PropertiesParser::from_content("Database.ini", ""),
            );
            assert_eq!(config.game_server_login_host, "127.0.0.1");
            assert!(!config.accept_new_gameserver);
        }
    }
}
