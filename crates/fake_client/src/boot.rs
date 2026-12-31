//! Servers of the run's own: a migrated throwaway database, the login and game
//! server binaries beside this one, and ports nothing else uses.

use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub struct Servers {
    pub login: SocketAddr,
    pub db_url: String,
    /// The fingerprint of the key both servers use.
    pub key: String,
    pub dir: PathBuf,
    children: Vec<Child>,
}

fn free_port() -> Result<u16, String> {
    TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .map(|a| a.port())
        .map_err(|e| e.to_string())
}

impl Servers {
    pub fn start() -> Result<Self, String> {
        let bin = std::env::current_exe().map_err(|e| e.to_string())?;
        let bin = bin.parent().ok_or("no directory beside the binary")?;
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
        let dir = std::env::temp_dir().join(format!("fake-client-{}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let db_url = format!(
            "jdbc:sqlite:{}?journal_mode=WAL&busy_timeout=5000",
            dir.join("world.db").display()
        );
        let exe = |name: &str| {
            let path = bin.join(name);
            path.exists().then_some(path).ok_or(format!(
                "{name} is not built; run: cargo build --release -p loginserver -p gameserver -p migration -p fake_client"
            ))
        };
        let migrated = Command::new(exe("l2r-migrate")?)
            .args(["up", "-u", &db_url])
            .output()
            .map_err(|e| e.to_string())?;
        if !migrated.status.success() {
            return Err(String::from_utf8_lossy(&migrated.stderr).into_owned());
        }

        let key_file = dir.join("tls.key");
        let key = commons::tls::ServerKey::generate();
        key.save_new(&key_file).map_err(|e| e.to_string())?;

        let (login, link, game) = (free_port()?, free_port()?, free_port()?);
        let mut s = Self {
            login: ([127, 0, 0, 1], login).into(),
            db_url,
            key: key.fingerprint(),
            dir,
            children: Vec::new(),
        };
        let spawn = |name: &str, prefix: &str, extra: &[(&str, String)]| {
            let log = std::fs::File::create(s.dir.join(format!("{name}.log")))
                .map_err(|e| e.to_string())?;
            let err = log.try_clone().map_err(|e| e.to_string())?;
            let mut c = Command::new(exe(name)?);
            c.current_dir(root)
                .env(format!("{prefix}DATABASE_URL"), &s.db_url)
                .env(format!("{prefix}MONITOR_INTERNALMONITORPORT"), "0")
                .env(format!("{prefix}SERVER_TLSKEYFILE"), &key_file)
                // The console output below is the log; files would land in the
                // datapack, beside those of a server that is up there.
                .env(format!("{prefix}LOGGING_FILEENABLE"), "False")
                .env(format!("{prefix}LOGGING_ERRORFILEENABLE"), "False")
                .env(format!("{prefix}LOGGING_AUDITENABLE"), "False")
                .stdout(Stdio::from(log))
                .stderr(Stdio::from(err));
            for (k, v) in extra {
                c.env(format!("{prefix}SERVER_{k}"), v);
            }
            c.spawn().map_err(|e| format!("{name}: {e}"))
        };
        let login_server = spawn(
            "loginserver",
            "DIST_LOGIN_CONFIG_",
            &[
                // A scenario's `login NAME` is a new account.
                ("AUTOCREATEACCOUNTS", "True".into()),
                ("LOGINSERVERHOSTNAME", "127.0.0.1".into()),
                ("LOGINSERVERPORT", login.to_string()),
                ("LOGINHOSTNAME", "127.0.0.1".into()),
                ("LOGINPORT", link.to_string()),
                // The database is new, so the game server is not in it yet.
                ("ACCEPTNEWGAMESERVER", "True".into()),
                ("INTERNALSTATUSPORT", "0".into()),
                // Every client of the run comes from one address.
                ("ENABLEFLOODPROTECTION", "False".into()),
            ],
        )?;
        let spawned = spawn(
            "gameserver",
            "CONFIG_",
            &[
                ("LOGINHOST", "127.0.0.1".into()),
                ("LOGINPORT", link.to_string()),
                ("GAMESERVERHOSTNAME", "127.0.0.1".into()),
                ("GAMESERVERPORT", game.to_string()),
            ],
        )?;
        s.children = vec![login_server, spawned];

        let start = Instant::now();
        while !s.game_log().contains("registered as Server") {
            for c in &mut s.children {
                if let Ok(Some(code)) = c.try_wait() {
                    return Err(format!(
                        "a server stopped ({code}); logs in {}",
                        s.dir.display()
                    ));
                }
            }
            if start.elapsed() > Duration::from_secs(90) {
                return Err(format!(
                    "the game server did not start; logs in {}",
                    s.dir.display()
                ));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Ok(s)
    }

    pub fn game_log(&self) -> String {
        std::fs::read(self.dir.join("gameserver.log"))
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default()
    }

    /// Warnings, errors and panics the game server logged once it was up.
    pub fn complaints(&self) -> Vec<String> {
        self.game_log()
            .lines()
            .skip_while(|l| !l.contains("registered as Server"))
            .filter(|l| [" WARN", "ERROR", "panicked"].iter().any(|w| l.contains(w)))
            .map(plain)
            .collect()
    }
}

/// A log line without its colours.
fn plain(line: &str) -> String {
    let mut out = String::new();
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            for c in chars.by_ref() {
                if c.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

impl Drop for Servers {
    fn drop(&mut self) {
        for c in self.children.iter_mut().rev() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}
