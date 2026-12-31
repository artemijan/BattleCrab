use entities::sea_orm::ConnectionTrait;

use crate::session::AccountInfo;

/// A database error also reads as "no such account", so the login fails.
pub async fn select_account_info<C: ConnectionTrait>(
    db: &C,
    login: &str,
    now_millis: i64,
) -> Option<AccountInfo> {
    let row = entities::repo::accounts::find_with_ban(db, login, now_millis)
        .await
        .ok()??;
    Some(AccountInfo {
        // Must be lowercase: `authed_clients` is keyed by it and matched
        // against the game server's lowercase account.
        login: row.model.login.unwrap_or_default().to_lowercase(),
        pass_hash: row.model.password.unwrap_or_default(),
        access_level: row.effective_access_level,
        last_server: row.model.last_server.unwrap_or_default(),
    })
}

pub async fn update_account_info<C: ConnectionTrait>(
    db: &C,
    login: &str,
    ip: &str,
    now_millis: i64,
) {
    let _ = entities::repo::accounts::touch(db, login, ip, now_millis).await;
}

/// Returns `(whitelist, blacklist)`.
pub async fn select_ipauth<C: ConnectionTrait>(db: &C, login: &str) -> (Vec<String>, Vec<String>) {
    entities::repo::accounts::ip_auth(db, login)
        .await
        .unwrap_or_default()
}
