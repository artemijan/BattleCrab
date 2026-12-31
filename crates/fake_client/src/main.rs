//! `fake-client` plays a scenario against a running server, as a game client.
//!
//! See `scenarios/README.md` for the language.
//!
//! Depends on `commons`, `entities`, `data` and `network`: it reuses the
//! server's packet layer and datapack, never `gameserver` itself.

mod boot;
mod net;
mod opcodes;
mod script;
mod world;

use std::net::SocketAddr;

const USAGE: &str = "\
usage: fake-client <scenario.txt ...|-> [options]

  -                a scenario from standard input, run line by line as it is typed
  --login ADDR     play on this login server instead of starting servers
  --server-key F   the fingerprint of its key, which it logs at its start
  --server-id N    the game server to pick from its list (default 1)
  --db URL         its database, for characters marked `gm`
  --keep-going     go on after a failed line
  -v               print every packet
";

#[tokio::main]
async fn main() {
    let mut files = Vec::new();
    let mut o = script::Options {
        server_id: 1,
        ..Default::default()
    };
    let mut login: Option<SocketAddr> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| usage());
        match a.as_str() {
            "--login" => login = Some(value().parse().unwrap_or_else(|_| usage())),
            "--server-key" => o.server_key = value(),
            "--server-id" => o.server_id = value().parse().unwrap_or_else(|_| usage()),
            "--db" => o.db = Some(value()),
            "--keep-going" => o.keep_going = true,
            "-v" => o.verbose = true,
            _ if a.starts_with("--") => usage(),
            _ => files.push(a),
        }
    }
    if files.is_empty() || (login.is_some() && o.server_key.is_empty()) {
        usage();
    }

    let mut servers = None;
    o.login = match login {
        Some(a) => a,
        None => {
            let s = boot::Servers::start().unwrap_or_else(|e| {
                eprintln!("error: {e}");
                std::process::exit(2);
            });
            println!("servers up on {}, logs in {}", s.login, s.dir.display());
            o.db = Some(s.db_url.clone());
            o.server_key = s.key.clone();
            let a = s.login;
            servers = Some(s);
            a
        }
    };

    let mut failed = 0;
    for (n, f) in files.iter().enumerate() {
        println!("\n=== {f}");
        match script::run(f, n, &o).await {
            Ok(()) => println!("PASS {f}"),
            Err(e) => {
                failed += 1;
                println!("FAIL {f}: {e}");
            }
        }
    }
    if let Some(s) = servers {
        let complaints = s.complaints();
        for c in &complaints {
            println!("server: {c}");
        }
        if complaints.iter().any(|c| !c.contains(" WARN")) {
            failed += 1;
        }
        if failed == 0 {
            let _ = std::fs::remove_dir_all(&s.dir);
        }
        drop(s);
    }
    println!(
        "\n{} of {} passed",
        files.len().saturating_sub(failed),
        files.len()
    );
    std::process::exit(i32::from(failed > 0));
}

fn usage() -> ! {
    eprint!("{USAGE}");
    std::process::exit(2);
}
