//! `Server.ini` — Java's `ServerConfig`, plus the database keys of
//! `Database.ini` (`DatabaseConfig`) and the pool keys of `Threads.ini`
//! (`ThreadConfig`), which Salvation split out of it.
//!
//! # The seven keys with no field here, and why each one has none
//!
//! Every other key this file ships is read below. These seven are named in
//! prose instead, because a field would imply something consults them — and
//! each was checked against the Java tree rather than assumed:
//!
//! * **`Driver`** (`Database.ini`, `org.sqlite.JDBC`) — a JDBC driver class name, loaded with
//!   `Class.forName`. This server talks to SQLite through `sqlx`, so there is
//!   no class to name; the connection string (`URL`) is the whole config.
//! * **`MySqlBinLocation`** (`Database.ini`) — where `mysqldump` lives, and Java reads it only
//!   on Windows and only from `DatabaseBackup`. There is no MySQL here, and
//!   `BackupDatabase` is `False` on this dist besides.
//! * **`KickMissingHWID`** (False) and **`MaxPlayersPerHWID`** (0) — both gate
//!   on `client.getHardwareInfo()`, which is only ever set by
//!   `RequestHardWareInfo`, an Ex packet this chronicle's client does not
//!   send. With no fingerprint to compare, and both keys off, they are inert
//!   in Java too. (`EnableHardwareInfo` — the key that reads like their
//!   switch — is itself assigned and read nowhere outside `Config.java`.)
//! * **`PrecautionaryRestartCpu`** (True) and **`PrecautionaryRestartMemory`**
//!   (False) — read only by `PrecautionaryRestartManager`, which `GameServer`
//!   creates only `if (Config.PRECAUTIONARY_RESTART_ENABLED)`. That key is
//!   **False** on this dist, so the manager never starts and neither value is
//!   ever read. The three keys that *are* fields below
//!   (`PrecautionaryRestartEnabled`/`Percentage`/`Delay`) are carried so that
//!   switching it on is a change in one place rather than a hunt — the same
//!   treatment `config::pvp` gives the anti-feed block.
//! * **`PrecautionaryRestartChecks`** (True) — assigned to a `Config` field
//!   that nothing outside `Config.java` reads, in Java as much as here.

use commons::config::PropertiesParser;

/// Matches Java's constant, and is **datapack-relative**: `Config::load_from`
/// joins it onto the datapack root.
///
/// Unlike the Java server (whose start scripts `cd` into `dist/game`), this one
/// does not change its working directory. Datapack-relative ini values —
/// `ScriptRoot`, `GeoDataPath`, `BackupPath` — are resolved against that root
/// as the config is parsed. The SQLite `URL` is deliberately not among them:
/// it resolves against the *executable's* directory (`commons::db`), because
/// the database is shared with the login server and so must be addressed
/// neither relative to this server's datapack nor to its working directory.
pub const SERVER_CONFIG_FILE: &str = "config/Server.ini";
/// The database keys — Java's `DatabaseConfig` (`commons/config`).
pub const DATABASE_CONFIG_FILE: &str = "config/Database.ini";
/// The thread-pool keys — Java's `ThreadConfig` (`commons/config`).
pub const THREADS_CONFIG_FILE: &str = "config/Threads.ini";

/// A `*NameTemplate` regex (`Server.ini`). Its default is Java's `.*`, the
/// same as a missing key, so a config built from `Default` accepts names
/// rather than refusing every one against an empty pattern.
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
pub struct ServerConfig {
    // Network binding.
    pub gameserver_hostname: String,
    pub port_game: u16,
    pub game_server_login_host: String,
    pub game_server_login_port: u16,
    pub packet_encryption: bool,
    /// `TlsKeyFile`: the key the clients know this server by.
    pub tls_key_file: String,
    pub request_id: i32,
    pub accept_alternate_id: bool,
    /// `EnableHardwareInfo` (Server.ini): whether the server collects client
    /// hardware fingerprints (False on this dist). Java gates the server-side
    /// request on it; HWID punishments only bite when it is on (G31).
    pub enable_hardware_info: bool,

    // Database.
    pub database_url: String,
    pub database_login: String,
    pub database_password: String,
    pub database_max_connections: u32,
    pub database_test_connections: bool,
    pub backup_database: bool,
    pub backup_path: String,
    pub backup_days: i32,

    // Data roots.
    pub datapack_root: String,
    pub script_root: String,

    // Player / world limits.
    pub pet_name_template: NameTemplate,
    pub clan_name_template: NameTemplate,
    pub char_name_template: NameTemplate,
    pub max_characters_number_per_account: i32,
    pub maximum_online_users: i32,

    // Protocol.
    pub protocol_list: Vec<i32>,
    /// Bitmask from `getServerTypeId` (Classic = 0x400). `KeyPacket` sends the
    /// `isClassic` flag as `(server_list_type & 0x400) == 0x400`.
    pub server_list_type: i32,
    pub server_list_age: i32,
    pub server_list_bracket: bool,

    // Thread pools (kept for parity/logging; the Rust runtime sizes itself).
    pub scheduled_thread_pool_size: i32,
    pub instant_thread_pool_size: i32,
    pub threads_for_loading: bool,

    // Stability.
    /// **Parsed and deliberately unread.** Java's `DeadlockWatcher` calls
    /// `ThreadMXBean.findDeadlockedThreads()`, which reports cycles in monitor
    /// ownership — a real hazard in Mobius, where game state is shared across a
    /// thread pool behind `synchronized`. This port owns all mutable game state
    /// on the single game thread and has **exactly one lock in the whole
    /// gameserver** (`geo::GeoEngine::nswe_overrides`), taken only as a leaf:
    /// every call site acquires it, reads or inserts, and drops it without
    /// calling out. A deadlock needs two locks ordered differently or a
    /// re-entrant acquisition; neither is expressible here, so the detector
    /// would be a thread searching for a condition the architecture excludes.
    ///
    /// A stall watchdog behind this key — restarting when the game loop stops
    /// advancing — **will not be ported**: it answers a different question
    /// (wedged loop, not lock cycle), and putting it here would tell an
    /// operator who set `DeadlockWatcher = True` that they have Java's
    /// guarantee. If wanted, it is a separate feature under its own key.
    ///
    /// Kept because an operator's `Server.ini` sets it and a silently-dropped
    /// key is worse than an honestly-inert one. **Re-check the lock count**
    /// (`rg 'Mutex<|RwLock<' crates/gameserver/src`) before assuming this still
    /// holds — the moment a second lock appears, the reasoning does not.
    pub deadlock_detector: bool,
    pub deadlock_check_interval: i32,
    pub restart_on_deadlock: bool,

    // Scheduled restart.
    pub server_restart_schedule_enabled: bool,
    pub server_restart_schedule_message: bool,
    pub server_restart_schedule_countdown: i32,
    pub server_restart_schedule: Vec<String>,
    pub server_restart_days: Vec<i32>,

    // Precautionary restart.
    pub precautionary_restart_enabled: bool,
    pub precautionary_restart_percentage: i32,
    pub precautionary_restart_delay: i32,
}

impl ServerConfig {
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load_rel(root, SERVER_CONFIG_FILE);
        let db = PropertiesParser::load_rel(root, DATABASE_CONFIG_FILE);
        let threads = PropertiesParser::load_rel(root, THREADS_CONFIG_FILE);

        let protocol_list = split_ints(
            &p.get_string("AllowedProtocolRevisions", "603;606;607"),
            ';',
        );
        let server_restart_schedule = p
            .get_string("ServerRestartSchedule", "08:00")
            .split(',')
            .map(|s| s.trim().to_string())
            .collect();
        let server_restart_days = split_ints(p.get_string("ServerRestartDays", "").trim(), ',');

        Self {
            gameserver_hostname: p.get_string("GameserverHostname", "0.0.0.0"),
            port_game: p.get_int("GameserverPort", 7777) as u16,
            game_server_login_port: p.get_int("LoginPort", 9014) as u16,
            game_server_login_host: p.get_string("LoginHost", "127.0.0.1"),
            packet_encryption: p.get_bool("PacketEncryption", false),
            tls_key_file: super::datapack_path(root, &p.get_string("TlsKeyFile", "../tls.key")),
            request_id: p.get_int("RequestServerID", 0),
            accept_alternate_id: p.get_bool("AcceptAlternateID", true),
            enable_hardware_info: p.get_bool("EnableHardwareInfo", false),

            database_url: db.get_string("URL", "jdbc:sqlite:./data/l2jmobius.db"),
            database_login: db.get_string("Login", "root"),
            database_password: db.get_string("Password", ""),
            database_max_connections: db.get_int("MaximumDatabaseConnections", 10).max(1) as u32,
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
            precautionary_restart_delay: p.get_int("PrecautionaryRestartDelay", 60) * 1000,
        }
    }
}

/// Split on `sep` and parse the trimmed pieces as ints, skipping non-numeric
/// entries (mirrors Java's per-token `NumberFormatException`/`isDigit` skip).
fn split_ints(s: &str, sep: char) -> Vec<i32> {
    s.split(sep)
        .filter_map(|tok| tok.trim().parse::<i32>().ok())
        .collect()
}

/// Port of `Config.getServerTypeId` — comma-separated type names → bitmask.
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
