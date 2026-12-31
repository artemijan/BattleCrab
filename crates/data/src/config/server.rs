use commons::config::PropertiesParser;

/// Relative to the datapack root, not the working directory. The SQLite `URL`
/// is deliberately not: it resolves against the executable's directory, because
/// the login server shares the database.
pub const SERVER_CONFIG_FILE: &str = "config/Server.ini";
pub const DATABASE_CONFIG_FILE: &str = "config/Database.ini";
pub const THREADS_CONFIG_FILE: &str = "config/Threads.ini";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameTemplate(pub String);

impl Default for NameTemplate {
    fn default() -> Self {
        Self(".*".to_string())
    }
}

impl std::ops::Deref for NameTemplate {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

impl From<&str> for NameTemplate {
    fn from(s: &str) -> Self {
        Self(s.to_string())
    }
}

#[derive(Debug, Clone, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the on/off keys of Server.ini"
)]
pub struct ServerConfig {
    pub gameserver_hostname: String,
    pub port_game: u16,
    pub game_server_login_host: String,
    pub game_server_login_port: u16,
    pub tls_key_file: String,
    pub request_id: i32,
    pub accept_alternate_id: bool,
    pub enable_hardware_info: bool,

    pub database_url: String,
    pub database_login: String,
    pub database_password: String,
    pub database_max_connections: u32,
    pub database_test_connections: bool,
    pub backup_database: bool,
    pub backup_path: String,
    pub backup_days: i32,

    pub datapack_root: String,
    pub script_root: String,

    pub pet_name_template: NameTemplate,
    pub clan_name_template: NameTemplate,
    pub char_name_template: NameTemplate,
    pub max_characters_number_per_account: i32,
    pub maximum_online_users: i32,

    pub protocol_list: Vec<i32>,
    /// Bitmask; `KeyPacket` derives its `isClassic` flag from bit 0x400.
    pub server_list_type: i32,
    pub server_list_age: i32,
    pub server_list_bracket: bool,

    pub scheduled_thread_pool_size: i32,
    pub instant_thread_pool_size: i32,
    pub threads_for_loading: bool,

    pub deadlock_detector: bool,
    pub deadlock_check_interval: i32,
    pub restart_on_deadlock: bool,

    pub server_restart_schedule_enabled: bool,
    pub server_restart_schedule_message: bool,
    pub server_restart_schedule_countdown: i32,
    pub server_restart_schedule: Vec<String>,
    pub server_restart_days: Vec<i32>,

    pub precautionary_restart_enabled: bool,
    pub precautionary_restart_percentage: i32,
    pub precautionary_restart_delay: i32,
}

impl ServerConfig {
    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }

    #[must_use]
    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load_rel(root, SERVER_CONFIG_FILE);
        let db = PropertiesParser::load_rel(root, DATABASE_CONFIG_FILE);
        let threads = PropertiesParser::load_rel(root, THREADS_CONFIG_FILE);

        let protocol_list = p.get_list("AllowedProtocolRevisions", "603;606;607", ';');
        let server_restart_schedule = p
            .get_string("ServerRestartSchedule", "08:00")
            .split(',')
            .map(|s| s.trim().to_string())
            .collect();
        let server_restart_days = p.get_list("ServerRestartDays", "", ',');

        Self {
            gameserver_hostname: p.get_string("GameserverHostname", "0.0.0.0"),
            port_game: p.get_number("GameserverPort", 7777),
            game_server_login_port: p.get_number("LoginPort", 9014),
            game_server_login_host: p.get_string("LoginHost", "127.0.0.1"),
            tls_key_file: super::datapack_path(root, &p.get_string("TlsKeyFile", "../tls.key")),
            request_id: p.get_int("RequestServerID", 0),
            accept_alternate_id: p.get_bool("AcceptAlternateID", true),
            enable_hardware_info: p.get_bool("EnableHardwareInfo", false),

            database_url: db.get_string("URL", "jdbc:sqlite:./data/l2jmobius.db"),
            database_login: db.get_string("Login", "root"),
            database_password: db.get_string("Password", ""),
            database_max_connections: db
                .get_number::<u32>("MaximumDatabaseConnections", 10)
                .max(1),
            database_test_connections: db.get_bool("TestDatabaseConnections", false),
            backup_database: db.get_bool("BackupDatabase", false),
            backup_path: super::datapack_path(root, &db.get_string("BackupPath", "../backup/")),
            backup_days: db.get_int("BackupDays", 30),

            datapack_root: super::datapack_path(root, &p.get_string("DatapackRoot", ".")),
            script_root: super::datapack_path(root, &p.get_string("ScriptRoot", "./data/scripts")),

            pet_name_template: NameTemplate(p.get_string("PetNameTemplate", ".*")),
            clan_name_template: NameTemplate(p.get_string("ClanNameTemplate", ".*")),
            char_name_template: NameTemplate(p.get_string("CnameTemplate", ".*")),
            max_characters_number_per_account: p.get_int("CharMaxNumber", 7),
            maximum_online_users: p.get_int("MaximumOnlineUsers", 100),

            protocol_list,
            server_list_type: parse_server_type(&p.get_string("ServerListType", "Free")),
            server_list_age: p.get_int("ServerListAge", 0),
            server_list_bracket: p.get_bool("ServerListBrackets", false),

            scheduled_thread_pool_size: threads.get_int("ScheduledThreadPoolSize", -1),
            instant_thread_pool_size: threads.get_int("InstantThreadPoolSize", -1),
            threads_for_loading: threads.get_bool("ThreadsForLoading", false),

            deadlock_detector: p.get_bool("DeadlockWatcher", true),
            deadlock_check_interval: p.get_int("DeadlockCheckInterval", 20),
            restart_on_deadlock: p.get_bool("RestartOnDeadlock", false),

            server_restart_schedule_enabled: p.get_bool("ServerRestartScheduleEnabled", false),
            server_restart_schedule_message: p.get_bool("ServerRestartScheduleMessage", false),
            server_restart_schedule_countdown: p.get_int("ServerRestartScheduleCountdown", 600),
            server_restart_schedule,
            server_restart_days,

            precautionary_restart_enabled: p.get_bool("PrecautionaryRestartEnabled", false),
            precautionary_restart_percentage: p.get_int("PrecautionaryRestartPercentage", 95),
            precautionary_restart_delay: p.get_int_times("PrecautionaryRestartDelay", 60, 1000),
        }
    }
}

#[must_use]
pub fn parse_server_type(types: &str) -> i32 {
    let mut server_type = 0;
    for c_type in types.split(',') {
        server_type |= match c_type.trim().to_lowercase().as_str() {
            "normal" => 0x01,
            "relax" => 0x02,
            "test" => 0x04,
            "broad" => 0x08,
            "restricted" => 0x10,
            "event" => 0x20,
            "free" => 0x40,
            "world" => 0x100,
            "new" => 0x200,
            "classic" => 0x400,
            _ => 0,
        };
    }
    server_type
}
