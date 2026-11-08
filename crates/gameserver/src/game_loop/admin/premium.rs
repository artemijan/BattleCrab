//! `AdminPremium` (`//premium_menu`, `//premium_add1|2|3`, `//premium_info`,
//! `//premium_remove`) and `PremiumManager`'s store: `World.premium`
//! (lower-cased key → end date) mirroring `_premiumData`, written through to
//! `account_premium`. The key is the account under `AccountWidePremium`,
//! else the character name.
//!
//! Port shape: the status is read live from the store, where Java caches it
//! on the `Player` at login and clears it with an expire task, so a grant
//! reaches every online character of the account at once (Java's
//! `addPremiumTime` flags only the first it finds).

use crate::game_loop::helpers::send_to_client;
use crate::world::World;

use super::{send_message, send_sys_message};

/// `Config.PREMIUM_SYSTEM_ENABLED` — now read from
/// `config/Custom/PremiumSystem.ini` via [`crate::config::PremiumConfig`]
/// (G16 replaced the previously inlined `true` with the real loader).
pub(crate) fn premium_system_enabled(world: &World) -> bool {
    world.cfg.premium.enabled
}

/// Java `Player.hasPremiumStatus()` — `PREMIUM_SYSTEM_ENABLED && _premiumStatus`.
pub(crate) fn has_premium_status(world: &World, object_id: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::Player>(&object_id)
        .is_some_and(|p| account_has_premium(world, premium_key(world, &p.account, &p.name)))
}

/// `PremiumManager`'s key for a character: `ACCOUNT_WIDE_PREMIUM ?
/// getAccountName() : getName()`.
pub(crate) fn premium_key<'a>(world: &World, account: &'a str, name: &'a str) -> &'a str {
    if world.cfg.premium.account_wide {
        account
    } else {
        name
    }
}

/// [`has_premium_status`] by key, for a character not yet in the world (the
/// enter-world burst runs before the spawn).
pub(crate) fn account_has_premium(world: &World, key: &str) -> bool {
    premium_system_enabled(world)
        && get_premium_expiration(world, key) > commons::util::now_millis()
}

/// One day of premium in milliseconds — the unit `_bbspremium` grants (Java
/// `addPremiumTime(account, premiumDays, DAYS)`).
pub(crate) const DAY_MILLIS: i64 = 86_400_000;

/// One month of premium = 30 days (Java `addPremiumTime(account, months * 30,
/// DAYS)`), in milliseconds.
const MONTH_MILLIS: i64 = 30 * DAY_MILLIS;

/// `AdminPremium.onCommand`. The name is the command past its word and one
/// character (`substring(19)`, `substring(21)` for remove), so a bare
/// command is "Please enter a valid account name." and a trailing space is
/// the empty name. Every command ends on `premium_menu.htm`, so
/// `//premium_menu` sends it twice.
///
/// A step past Java, kept from GitHub #5: the bare command acts on the
/// targeted player's key instead, since the menu's own buttons pass no name.
pub(super) fn admin_premium(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    if full == "admin_premium_menu" {
        super::menu::show_admin_html(world, client_id, "premium_menu.htm");
    } else {
        for (word, months) in [
            ("admin_premium_add1", 1),
            ("admin_premium_add2", 2),
            ("admin_premium_add3", 3),
            ("admin_premium_info", 0),
            ("admin_premium_remove", -1),
        ] {
            if !full.starts_with(word) {
                continue;
            }
            match name_arg(world, object_id, full, word.len() + 1) {
                Some(name) => match months {
                    0 => view_premium(world, client_id, &name),
                    -1 => remove_premium(world, client_id, &name),
                    m => add_premium(world, client_id, m, &name),
                },
                None => send_sys_message(world, client_id, "Please enter a valid account name."),
            }
            break;
        }
    }
    super::menu::show_admin_html(world, client_id, "premium_menu.htm");
}

/// `command.substring(from)`, else (GitHub #5) the target's premium key.
fn name_arg(world: &World, object_id: i32, full: &str, from: usize) -> Option<String> {
    if let Some(name) = full.get(from..) {
        return Some(name.to_string());
    }
    let target = crate::game_loop::combat::target::current(world, object_id)?;
    world
        .objects
        .get_component::<crate::model::Player>(&target)
        .map(|p| premium_key(world, &p.account, &p.name).to_string())
}

/// `"Account "` under `AccountWidePremium`, else `"Player "`.
fn entity_type(world: &World) -> &'static str {
    if world.cfg.premium.account_wide {
        "Account "
    } else {
        "Player "
    }
}

/// `AdminPremium.addPremiumStatus` — `months` × 30 days.
///
/// Kept from Java: the PC-cafe re-arm under `PcCafeRetailLike` goes to the
/// first online player whose account name `matches` the typed name as a
/// regular expression.
fn add_premium(world: &mut World, client_id: u32, months: i64, name: &str) {
    if !premium_system_enabled(world) {
        send_message(world, client_id, "Premium system is disabled.");
        return;
    }
    add_premium_time(world, name, months * MONTH_MILLIS);
    let until = format_datetime(get_premium_expiration(world, name));
    send_message(
        world,
        client_id,
        &format!(
            "{}{name} will now have premium status until {until}.",
            entity_type(world)
        ),
    );
    if !world.cfg.premium.pc_cafe_retail_like {
        return;
    }
    let Ok(re) = regex::Regex::new(&format!("^(?:{name})$")) else {
        return;
    };
    let online = world.clients.values().find_map(|cs| match cs {
        crate::session::ClientSession::InGame(s) => {
            let oid = s.player_object_id();
            world
                .objects
                .get_component::<crate::model::Player>(&oid)
                .filter(|p| re.is_match(&p.account))
                .map(|_| oid)
        }
        _ => None,
    });
    if let Some(oid) = online {
        super::super::character::pc_cafe::run(world, oid);
    }
}

/// `AdminPremium.viewPremiumInfo`.
fn view_premium(world: &World, client_id: u32, name: &str) {
    if !premium_system_enabled(world) {
        send_message(world, client_id, "Premium system is disabled.");
        return;
    }
    let expiration = get_premium_expiration(world, name);
    let text = if expiration > 0 {
        format!(
            "{}{name} has premium status until {}.",
            entity_type(world),
            format_datetime(expiration)
        )
    } else {
        format!("{}{name} has no premium status.", entity_type(world))
    };
    send_message(world, client_id, &text);
}

/// `AdminPremium.removePremium`.
fn remove_premium(world: &mut World, client_id: u32, name: &str) {
    if !premium_system_enabled(world) {
        send_message(world, client_id, "Premium system is disabled.");
        return;
    }
    let text = if get_premium_expiration(world, name) > 0 {
        let key = name.to_lowercase();
        world.premium.remove(&key);
        let _ = world
            .db
            .send(crate::db::DbCommand::DeletePremium { account_name: key });
        format!("{}{name} has no longer premium status.", entity_type(world))
    } else {
        format!("{}{name} has no premium status.", entity_type(world))
    };
    send_message(world, client_id, &text);
}

/// Java `PremiumManager.getPremiumExpiration` — the cached enddate, or 0.
fn get_premium_expiration(world: &World, account: &str) -> i64 {
    world
        .premium
        .get(&account.to_lowercase())
        .copied()
        .unwrap_or(0)
}

/// Java `PremiumManager.addPremiumTime` — extend from `max(now, current)` by
/// `duration` ms, cache it, and write through to `account_premium`. Returns the
/// new enddate.
pub(crate) fn add_premium_time(world: &mut World, account: &str, duration_millis: i64) -> i64 {
    let key = account.to_lowercase();
    let now = commons::util::now_millis();
    let new_end = now.max(get_premium_expiration(world, account)) + duration_millis;
    world.premium.insert(key.clone(), new_end);
    let _ = world.db.send(crate::db::DbCommand::StorePremium {
        account_name: key,
        enddate: new_end,
    });
    new_end
}

/// Format a UTC epoch-millis timestamp as `dd.MM.yyyy HH:mm` (Java uses
/// `SimpleDateFormat` in the server's local zone; UTC here, as no time-zone crate
/// is pulled in — a documented cosmetic deviation).
pub(crate) fn format_datetime(millis: i64) -> String {
    let (year, month, day, hour, minute, _) = commons::util::civil_from_millis(millis);
    format!("{day:02}.{month:02}.{year:04} {hour:02}:{minute:02}")
}

/// `handlers/voicedcommandhandlers/Premium` — the `.premium` account panel.
///
/// Two layouts, chosen by whether the account has time left: a "Normal" page
/// that advertises what premium *would* give, and a "Premium" page showing the
/// rates in force plus the expiry. Java builds both by hand in a
/// `StringBuilder` and sends them as `NpcHtmlMessage(5)`.
///
/// The rates shown are Java's arithmetic verbatim: the premium multiplier is
/// applied *on top of* the base rate (`RATE_XP * PREMIUM_RATE_XP`), so the page
/// reports the effective rate rather than the multiplier.
pub(crate) fn show_premium_panel(world: &World, client_id: u32, object_id: i32) {
    let Some(player) = world
        .objects
        .get_component::<crate::model::Player>(&object_id)
    else {
        return;
    };
    let end_date = get_premium_expiration(world, &player.account);
    let r = &world.cfg.rates;
    let p = &world.cfg.premium;
    // Java prints raw `double`s, so a 1.0 rate reads "x1.0" rather than "x1".
    let row = |label: &str, value: f64| {
        format!("<tr><td>{label}: <font color=\"LEVEL\"> x{value}<br1></font></td></tr>")
    };
    let premium_rows = format!(
        "{}{}{}{}{}{}",
        row("Rate XP", r.rate_xp * p.rate_xp),
        row("Rate SP", r.rate_sp * p.rate_sp),
        row(
            "Drop Chance",
            r.death_drop_chance_multiplier * p.rate_drop_chance
        ),
        row(
            "Drop Amount",
            r.death_drop_amount_multiplier * p.rate_drop_amount
        ),
        row(
            "Spoil Chance",
            r.spoil_drop_chance_multiplier * p.rate_spoil_chance
        ),
        row(
            "Spoil Amount",
            r.spoil_drop_amount_multiplier * p.rate_spoil_amount
        ),
    );
    const RULES: &str = concat!(
        "<tr><td> <font color=\"70FFCA\">1. Premium benefits CAN NOT BE TRANSFERED.<br1></font></td></tr>",
        "<tr><td> <font color=\"70FFCA\">2. Premium does not effect party members.<br1></font></td></tr>",
        "<tr><td> <font color=\"70FFCA\">3. Premium benefits effect ALL characters in same account.</font></td></tr>",
    );
    let html = if end_date == 0 {
        format!(
            "<html><body><title>Account Details</title><center><table>\
             <tr><td><center>Account Status: <font color=\"LEVEL\">Normal<br></font></td></tr>\
             {}{}{}{}{}{}\
             <tr><td><center>Premium Info &amp; Rules<br></td></tr>\
             {premium_rows}{RULES}</table></center></body></html>",
            row("Rate XP", r.rate_xp),
            row("Rate SP", r.rate_sp),
            row("Drop Chance", r.death_drop_chance_multiplier),
            row("Drop Amount", r.death_drop_amount_multiplier),
            row("Spoil Chance", r.spoil_drop_chance_multiplier),
            row("Spoil Amount", r.spoil_drop_amount_multiplier),
        )
    } else {
        format!(
            "<html><body><title>Premium Account Details</title><center><table>\
             <tr><td><center>Account Status: <font color=\"LEVEL\">Premium<br></font></td></tr>\
             {premium_rows}\
             <tr><td>Expires: <font color=\"00A5FF\">{}</font></td></tr>\
             <tr><td>Current Date: <font color=\"70FFCA\">{}<br><br></font></td></tr>\
             <tr><td><center>Premium Info &amp; Rules<br></center></td></tr>\
             {RULES}\
             <tr><td><center>Thank you for supporting our server.</td></tr>\
             </table></center></body></html>",
            format_datetime(end_date),
            format_datetime(commons::util::now_millis()),
        )
    };
    send_to_client(
        world,
        client_id,
        crate::network::server_packets::npc_html_message(5, &html),
    );
}

#[cfg(test)]
mod tests {
    use super::format_datetime;

    #[test]
    fn formats_known_timestamps() {
        assert_eq!(format_datetime(0), "01.01.1970 00:00");
        // 2021-01-01 00:00:00 UTC = 1609459200 s.
        assert_eq!(format_datetime(1_609_459_200_000), "01.01.2021 00:00");
        // 2021-03-01 13:45:00 UTC = 1614606300 s (leap-year boundary check).
        assert_eq!(format_datetime(1_614_606_300_000), "01.03.2021 13:45");
    }
}
