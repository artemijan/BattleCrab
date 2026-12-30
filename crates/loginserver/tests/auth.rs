//! M3 acceptance: RequestAuthLogin against SQLite — auto-create, wrong
//! password, temp/permanent bans, double login, failed-attempt IP ban, and
//! the dashboard's `ip_bans` list.

mod common;

use common::{login, start_server, test_config};
use commons::crypt::{hash_password, password_needs_upgrade, sha1_password, verify_password};
use loginserver::controller::AuthOutcome;

#[tokio::test]
async fn auto_create_and_login_ok() {
    let server = start_server(test_config()).await;
    let (_client, reply) = login(server.addr, "newuser", "secret").await;

    assert_eq!(reply[0], 0x03, "LoginOk opcode");
    let ok1 = i32::from_le_bytes(reply[1..5].try_into().unwrap());
    let ok2 = i32::from_le_bytes(reply[5..9].try_into().unwrap());
    assert!(ok1 != 0 || ok2 != 0, "session key should be random");

    // Account was created with a salted hash.
    let password = common::account(&server.db, "newuser").await.password;
    let password = password.expect("a password");
    assert!(verify_password("secret", &password));
    assert!(!password_needs_upgrade(&password), "salted from the start");
}

/// A no-break space (Option+Space on a Mac) is not `<= ' '`: Java's trim let
/// it through, and " tester" auto-created a second, empty account.
#[tokio::test]
async fn blanks_around_the_credentials_are_ignored() {
    let server = start_server(test_config()).await;
    let (_c, reply) = login(server.addr, "tester", "secret").await;
    assert_eq!(reply[0], 0x03);

    for (user, password) in [("\u{a0}tester", " secret"), ("Tester ", "secret\u{a0}")] {
        // Signed in, or "in use" while the login before it is: not refused.
        let (_c, reply) = login(server.addr, user, password).await;
        assert_ne!((reply[0], reply[1]), (0x01, 0x15), "{user:?} {password:?}");
    }
    let rows = entities::repo::accounts::find(&server.db, "\u{a0}tester").await;
    assert!(rows.unwrap().is_none(), "no second account");
}

/// The GM pages' account buttons take a name up to its first space, so an
/// account called "victim x" would have its owner's ban land on "victim".
#[tokio::test]
async fn a_name_of_two_words_is_not_auto_created() {
    let server = start_server(test_config()).await;
    let (_c, reply) = login(server.addr, "victim x", "secret").await;
    assert_eq!((reply[0], reply[1]), (0x01, 0x15));
    let row = entities::repo::accounts::find(&server.db, "victim x").await;
    assert!(row.unwrap().is_none());
}

#[tokio::test]
async fn wrong_password_gets_access_failed() {
    let server = start_server(test_config()).await;
    let (_c, reply) = login(server.addr, "bob", "right").await;
    assert_eq!(reply[0], 0x03);

    // Java: bad password → retriveAccountInfo null → REASON_ACCESS_FAILED (0x15).
    let (_c2, reply) = login(server.addr, "bob", "wrong").await;
    assert_eq!(reply[0], 0x01, "LoginFail opcode");
    assert_eq!(reply[1], 0x15, "REASON_ACCESS_FAILED");
}

#[tokio::test]
async fn no_autocreate_rejects_unknown_account() {
    let mut config = test_config();
    config.auto_create_accounts = false;
    let server = start_server(config).await;
    let (_c, reply) = login(server.addr, "ghost", "pw").await;
    assert_eq!(reply[0], 0x01);
    assert_eq!(reply[1], 0x15);
}

#[tokio::test]
async fn banned_account_gets_account_kicked() {
    let server = start_server(test_config()).await;
    common::insert_account(&server.db, "banned", &hash_password("pw"), -100).await;

    let (_c, reply) = login(server.addr, "banned", "pw").await;
    assert_eq!(reply[0], 0x02, "AccountKicked opcode");
    assert_eq!(
        i32::from_le_bytes(reply[1..5].try_into().unwrap()),
        0x20,
        "REASON_PERMANENTLY_BANNED"
    );
}

#[tokio::test]
async fn temp_ban_via_account_data() {
    let server = start_server(test_config()).await;
    common::insert_account(&server.db, "tempban", &hash_password("pw"), 0).await;
    // ban_temp in the future → accessLevel reads as -1.
    let future = (std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64)
        + 3_600_000;
    common::insert_account_data(&server.db, "tempban", "ban_temp", &future.to_string()).await;

    let (_c, reply) = login(server.addr, "tempban", "pw").await;
    assert_eq!(reply[0], 0x02, "AccountKicked opcode");
}

#[tokio::test]
async fn double_login_kicks_first_client() {
    let server = start_server(test_config()).await;

    let (mut first, reply) = login(server.addr, "dual", "pw").await;
    assert_eq!(reply[0], 0x03, "first login succeeds");

    // Second login on the same account: Java kicks both with ACCOUNT_IN_USE.
    let (_second, reply2) = login(server.addr, "dual", "pw").await;
    assert_eq!(reply2[0], 0x01, "LoginFail opcode");
    assert_eq!(reply2[1], 0x07, "REASON_ACCOUNT_IN_USE");

    // First client receives the kick packet.
    let kick = first.recv().await.expect("kick packet");
    assert_eq!(kick[0], 0x01);
    assert_eq!(kick[1], 0x07);
    assert!(
        first.recv().await.is_none(),
        "first connection closed after kick"
    );
}

#[tokio::test]
async fn failed_attempts_ban_ip() {
    let audit = commons::audit::testing::Recording::start("failed-logins");
    let mut config = test_config();
    config.login_try_before_ban = 2;
    let server = start_server(config).await;

    let (_c, reply) = login(server.addr, "victim", "right").await;
    assert_eq!(reply[0], 0x03);

    for _ in 0..2 {
        let (_c, reply) = login(server.addr, "victim", "wrong").await;
        assert_eq!(reply[0], 0x01);
    }

    // IP now banned: next connection gets LoginFail(REASON_NOT_AUTHED) instead
    // of Init, under the static first-packet encryption.
    assert_refused(server.addr).await;

    // On the ban list in the database, so it survives a restart and shows on
    // the dashboard — for `LoginBlockAfterBan` from now.
    let ban = common::only_ip_ban(&server.db).await;
    assert_eq!(ban.ip, "127.0.0.1");
    let (expires_at, banned_by, reason) = (ban.expires_at, ban.banned_by, ban.reason);
    assert_eq!(banned_by, "login_server");
    assert_eq!(reason, "automatic: 2 wrong passwords");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    let block = i64::from(test_config().login_block_after_ban) * 1000;
    assert!(
        expires_at > now && expires_at <= now + block,
        "{expires_at}"
    );

    let records = audit.finish(commons::audit::Category::GmAudit);
    assert_eq!(records.len(), 1, "{records:?}");
    assert_eq!(records[0]["event"], "ip_ban");
    assert_eq!(records[0]["source"], "login_server");
    assert_eq!(records[0]["ip"], "127.0.0.1");
    assert_eq!(records[0]["expires_at"], expires_at);
}

/// An account from before the salted hashes logs in with its password, and has
/// a salted one afterwards. A wrong password changes nothing.
#[tokio::test]
async fn an_old_hash_still_logs_in_and_is_replaced() {
    let server = start_server(test_config()).await;
    let old = sha1_password("secret");
    common::insert_account(&server.db, "veteran", &old, 0).await;

    let (_c, reply) = login(server.addr, "veteran", "wrong").await;
    assert_eq!(reply[0], 0x01, "LoginFail opcode");
    let stored = common::account(&server.db, "veteran").await.password;
    assert_eq!(stored.as_ref(), Some(&old), "only a login replaces it");

    let (_c, reply) = login(server.addr, "veteran", "secret").await;
    assert_eq!(reply[0], 0x03, "LoginOk opcode");
    let stored = common::account(&server.db, "veteran").await.password;
    let stored = stored.expect("a password");
    assert!(!password_needs_upgrade(&stored), "salted now");
    assert!(verify_password("secret", &stored));

    // The new hash is good for the next login: the password was right, the
    // account is just still in use.
    let (_c, reply) = login(server.addr, "veteran", "secret").await;
    assert_eq!(reply[..2], [0x01, 0x07], "REASON_ACCOUNT_IN_USE");
}

/// Logging in to an account of one's own does not buy more guesses at others.
#[tokio::test]
async fn a_login_does_not_forgive_wrong_passwords_on_other_accounts() {
    let mut config = test_config();
    config.login_try_before_ban = 3;
    let server = start_server(config).await;
    common::insert_account(&server.db, "victim", &hash_password("right"), 0).await;

    for own in ["own1", "own2"] {
        common::insert_account(&server.db, own, &hash_password("pw"), 0).await;
        let (_c, reply) = login(server.addr, "victim", "wrong").await;
        assert_eq!(reply[0], 0x01);
        let (_c, reply) = login(server.addr, own, "pw").await;
        assert_eq!(reply[0], 0x03, "below the limit");
    }
    let (_c, reply) = login(server.addr, "victim", "wrong").await;
    assert_eq!(reply[0], 0x01);
    assert_refused(server.addr).await;
}

/// Typos before the right password do not add up over several logins.
#[tokio::test]
async fn a_login_forgives_wrong_passwords_on_its_own_account() {
    let mut config = test_config();
    config.login_try_before_ban = 2;
    let server = start_server(config).await;
    common::insert_account(&server.db, "clumsy", &hash_password("right"), 0).await;

    for round in 0..3 {
        let (_c, reply) = login(server.addr, "clumsy", "wrong").await;
        assert_eq!(reply[0], 0x01);
        let (client, reply) = login(server.addr, "clumsy", "right").await;
        assert_eq!(reply[0], 0x03, "round {round}");
        drop(client);
        common::wait_until("the hang-up frees the account", async || {
            server.controller.session_key("clumsy").await.is_none()
        })
        .await;
    }
}

/// The end of a connection frees its own login, not a newer one on the account.
#[tokio::test]
async fn a_late_hang_up_leaves_the_next_login_alone() {
    let server = start_server(test_config()).await;
    let controller = &server.controller;
    let log_in = async || {
        let (kick, _kicks) = tokio::sync::mpsc::channel(1);
        let outcome = controller
            .try_auth_login("bob".into(), "pw".into(), "127.0.0.1".into(), kick)
            .await;
        match outcome {
            AuthOutcome::Success { key, .. } => Some(key),
            _ => None,
        }
    };
    let first = log_in().await.expect("the first login");
    assert!(log_in().await.is_none(), "in use; the first is kicked");
    let second = log_in().await.expect("the account is free again");

    controller.remove_authed_client("bob", first).await;
    assert_eq!(controller.session_key("bob").await, Some(second));
    controller.remove_authed_client("bob", second).await;
    assert_eq!(controller.session_key("bob").await, None);
}

/// Hashing takes a while: a password set in the meantime is not overwritten.
#[tokio::test]
async fn a_password_is_only_replaced_while_it_is_the_checked_one() {
    use entities::repo::accounts::replace_password;
    let server = start_server(test_config()).await;
    common::insert_account(&server.db, "bob", "checked", 0).await;
    assert!(
        replace_password(&server.db, "bob", "checked", "new")
            .await
            .unwrap()
    );
    assert!(
        !replace_password(&server.db, "bob", "checked", "late")
            .await
            .unwrap()
    );
    let stored = common::account(&server.db, "bob").await.password;
    assert_eq!(stored.as_deref(), Some("new"));
}

async fn assert_refused(addr: std::net::SocketAddr) {
    let stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let (mut read, _write) = stream.into_split();
    let mut first = commons::network::read_frame(&mut read, 8192)
        .await
        .unwrap()
        .expect("no packet");
    commons::crypt::NewCrypt::new(&common::STATIC_BLOWFISH_KEY).decrypt(&mut first);
    common::dec_xor_pass(&mut first);
    assert_eq!(first[0], 0x01, "LoginFail opcode");
    assert_eq!(first[1], 0x06, "REASON_NOT_AUTHED");
}

/// The dashboard writes `ip_bans`; the login server reads it per connection,
/// so a row takes effect on the next connect with no reload.
#[tokio::test]
async fn an_ip_bans_row_refuses_the_address_until_it_expires() {
    let server = start_server(test_config()).await;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;

    // Expired: no effect.
    common::insert_ip_ban(&server.db, "127.0.0.0", now - 1000).await;
    let (_c, reply) = login(server.addr, "subnet", "pw").await;
    assert_eq!(reply[0], 0x03, "an expired ban lets the client in");

    // In force, on the subnet: refused.
    common::set_ip_ban_expiry(&server.db, now + 60_000).await;
    assert_refused(server.addr).await;

    // Permanent works the same way.
    common::set_ip_ban_expiry(&server.db, 0).await;
    assert_refused(server.addr).await;
}
