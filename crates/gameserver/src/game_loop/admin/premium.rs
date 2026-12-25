//! Premium-account commands — `AdminPremium` (`//premium_menu` + the
//! `//premium_add1|add2|add3|info|remove <account>` subcommands). Ports the
//! `PremiumManager` account-premium store: an in-memory `World.premium` cache
//! (`account_name` lowercase → enddate millis) mirroring `_premiumData`, with
//! immediate write-through to `account_premium`. All operate on a typed account
//! name (online or offline) and re-render `premium_menu.htm` afterwards, like
//! the Java handler.

use crate::game_loop::helpers::send_to_client;
use crate::world::World;

use super::send_message;

/// `Config.PREMIUM_SYSTEM_ENABLED` — now read from
/// `config/Custom/PremiumSystem.ini` via [`crate::config::PremiumConfig`]
/// (G16 replaced the previously inlined `true` with the real loader).
pub(crate) fn premium_system_enabled(world: &World) -> bool {
    world.cfg.premium.enabled
}

/// Java `Player.hasPremiumStatus()` — `PREMIUM_SYSTEM_ENABLED && _premiumStatus`.
///
/// Java caches the flag on the `Player` at login (`PremiumManager` loads the
/// account's row then); this port keeps the whole `account_premium` table in
/// `World.premium` and resolves through the character's account name, so a
/// `//premium_add`/`//premium_remove` while the player is online takes effect
/// immediately rather than at next login.
pub(crate) fn has_premium_status(world: &World, object_id: i32) -> bool {
    if !premium_system_enabled(world) {
        return false;
    }
    let Some(p) = world
        .objects
        .get_component::<crate::model::Player>(&object_id)
    else {
        return false;
    };
    get_premium_expiration(world, &p.account) > commons::util::now_millis()
}

/// Whether the account may start a Balthus Knight: `BalthusKnightsEnabled` 2
/// for all, 1 for those with premium.
pub(crate) fn may_start_balthus_knight(world: &World, account: &str) -> bool {
    match world.cfg.balthus_knights.enabled {
        0 => false,
        1 => get_premium_expiration(world, account) > commons::util::now_millis(),
        _ => true,
    }
}

/// One day of premium in milliseconds — the unit `_bbspremium` grants (Java
/// `addPremiumTime(account, premiumDays, DAYS)`).
pub(crate) const DAY_MILLIS: i64 = 86_400_000;

/// One month of premium = 30 days (Java `addPremiumTime(account, months * 30,
/// DAYS)`), in milliseconds.
const MONTH_MILLIS: i64 = 30 * DAY_MILLIS;

/// The account a `//premium_*` subcommand acts on: the typed argument, or —
/// when none is given — the account of the GM's current target.
///
/// **This is a step past Java.** `AdminPremium` there takes an account name and
/// nothing else; with no argument it answers "Please enter a valid account
/// name" and stops. Selecting the character and clicking the menu button is the
/// obvious gesture, though, and the menu's own buttons pass no argument, so the
/// target is used as the fallback (GitHub #5). The error message is kept for
/// the case where there is no argument *and* no player targeted.
fn account_arg(world: &World, client_id: u32, object_id: i32, args: &[&str]) -> Option<String> {
    if let Some(&typed) = args.first() {
        return Some(typed.to_string());
    }
    crate::game_loop::combat::target::current(world, object_id)
        .and_then(|target| world.objects.get_component::<crate::model::Player>(&target))
        .map(|p| p.account.clone())
        .or_else(|| {
            send_message(world, client_id, "Please enter a valid account name.");
            None
        })
}

/// `AdminPremium.useAdminCommand` — route a `//premium_*` command and always
/// re-render the menu afterwards (Java sends the `premium_menu.htm`
/// `NpcHtmlMessage` at the end regardless of subcommand).
pub(super) fn admin_premium(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    command: &str,
    args: &[&str],
) {
    match command {
        "admin_premium_add1" => add_premium(world, client_id, object_id, 1, args),
        "admin_premium_add2" => add_premium(world, client_id, object_id, 2, args),
        "admin_premium_add3" => add_premium(world, client_id, object_id, 3, args),
        "admin_premium_info" => view_premium(world, client_id, object_id, args),
        "admin_premium_remove" => remove_premium(world, client_id, object_id, args),
        // "admin_premium_menu" and anything else: just (re)show the menu.
        _ => {}
    }
    super::menu::show_admin_html(world, client_id, "premium_menu.htm");
}

/// `AdminPremium.addPremiumStatus` — grant `months` × 30 days of premium.
fn add_premium(world: &mut World, client_id: u32, object_id: i32, months: i64, args: &[&str]) {
    let Some(account) = account_arg(world, client_id, object_id, args) else {
        return;
    };
    let account = account.as_str();
    if !premium_system_enabled(world) {
        send_message(world, client_id, "Premium system is disabled.");
        return;
    }
    let enddate = add_premium_time(world, account, months * MONTH_MILLIS);
    send_message(
        world,
        client_id,
        &format!(
            "Account {account} will now have premium status until {}.",
            format_datetime(enddate)
        ),
    );
    // Java re-arms the PA-point timer for that account's online character, if
    // any. Note the `break`: the first match wins, so a dual-boxed account only
    // gets one of its characters re-armed. `pc_cafe::run` re-checks
    // `PC_CAFE_RETAIL_LIKE` itself.
    if let Some(oid) = online_player_of(world, account) {
        super::super::character::pc_cafe::run(world, oid);
    }
}

/// `AdminPremium.viewPremiumInfo`.
fn view_premium(world: &World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some(account) = account_arg(world, client_id, object_id, args) else {
        return;
    };
    let account = account.as_str();
    if !premium_system_enabled(world) {
        send_message(world, client_id, "Premium system is disabled.");
        return;
    }
    let expiration = get_premium_expiration(world, account);
    if expiration > 0 {
        send_message(
            world,
            client_id,
            &format!(
                "Account {account} has premium status until {}.",
                format_datetime(expiration)
            ),
        );
    } else {
        send_message(
            world,
            client_id,
            &format!("Account {account} has no premium status."),
        );
    }
}

/// `AdminPremium.removePremium`.
fn remove_premium(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some(account) = account_arg(world, client_id, object_id, args) else {
        return;
    };
    let account = account.as_str();
    if !premium_system_enabled(world) {
        send_message(world, client_id, "Premium system is disabled.");
        return;
    }
    if get_premium_expiration(world, account) > 0 {
        // `removePremiumStatus(account, true)`: the first online character of
        // the account that has premium is told it is gone.
        if let Some(oid) =
            online_player_of(world, account).filter(|&oid| has_premium_status(world, oid))
        {
            send_premium_state(world, oid, false);
        }
        let key = account.to_lowercase();
        world.premium.remove(&key);
        let _ = world
            .db
            .send(crate::db::DbCommand::DeletePremium { account_name: key });
        send_message(
            world,
            client_id,
            &format!("Account {account} has no longer premium status."),
        );
    } else {
        send_message(
            world,
            client_id,
            &format!("Account {account} has no premium status."),
        );
    }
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
    // Java then walks the online players for the first of this account and,
    // unless it already had premium, `setPremiumStatus(true)` →
    // `ExBrPremiumState`.
    let gaining = online_player_of(world, account).filter(|&oid| !has_premium_status(world, oid));
    world.premium.insert(key.clone(), new_end);
    let _ = world.db.send(crate::db::DbCommand::StorePremium {
        account_name: key,
        enddate: new_end,
    });
    if let Some(oid) = gaining {
        send_premium_state(world, oid, true);
    }
    // `stopExpireTask` + `startExpireTask(player, newPremiumExpiration - now)`
    // for that first online character, gaining or not.
    if let Some(oid) = online_player_of(world, account) {
        arm_expire(world, oid, new_end, now);
    }
    new_end
}

/// `startExpireTask(player, end - now)`. The task carries the expiry it is
/// for, so re-arming needs no cancel: the stale one finds a different end.
fn arm_expire(world: &mut World, object_id: i32, end: i64, now: i64) {
    let at = world.tick + crate::model::ticks::ms_to_ticks((end - now).max(0));
    world.scheduler.schedule(
        at,
        crate::scheduler::ScheduledTask::PremiumExpire { object_id, end },
    );
}

/// `PremiumExpireTask.run` → `setPremiumStatus(false)`: the badge goes. The
/// row stays until the next login clears it, as in Java.
pub(crate) fn handle_expire(world: &mut World, object_id: i32, end: i64) {
    if !premium_system_enabled(world) {
        return;
    }
    let Some(account) = world
        .objects
        .get_component::<crate::model::Player>(&object_id)
        .map(|p| p.account.clone())
    else {
        return;
    };
    if get_premium_expiration(world, &account) != end
        || crate::game_loop::helpers::client_for_player(world, object_id).is_none()
    {
        return;
    }
    send_premium_state(world, object_id, false);
}

/// The first in-game character of `account` (Java's `World.getPlayers()`
/// walk with `equalsIgnoreCase` and `break`).
fn online_player_of(world: &World, account: &str) -> Option<i32> {
    world.clients.values().find_map(|cs| match cs {
        crate::session::ClientSession::InGame(s) => {
            let oid = s.player_object_id();
            world
                .objects
                .get_component::<crate::model::Player>(&oid)
                .filter(|p| p.account.eq_ignore_ascii_case(account))
                .map(|_| oid)
        }
        _ => None,
    })
}

/// `Player.setPremiumStatus` → `ExBrPremiumState` to the player.
fn send_premium_state(world: &World, object_id: i32, premium: bool) {
    crate::game_loop::helpers::send_to_player(
        world,
        object_id,
        crate::network::server_packets::ex_br_premium_state(object_id, premium),
    );
}

/// `PremiumManager`'s `OnPlayerLogin` listener, registered only with the
/// premium system on: `setPremiumStatus(expiration > now)` sends the flag,
/// arms the expiry while premium lasts, and drops an expired row
/// (`removePremiumStatus(account, false)`).
pub(crate) fn on_enter_world(world: &mut World, object_id: i32) {
    if !premium_system_enabled(world) {
        return;
    }
    let Some(account) = world
        .objects
        .get_component::<crate::model::Player>(&object_id)
        .map(|p| p.account.clone())
    else {
        return;
    };
    let now = commons::util::now_millis();
    let expiration = get_premium_expiration(world, &account);
    send_premium_state(world, object_id, expiration > now);
    if expiration > now {
        arm_expire(world, object_id, expiration, now);
    } else if expiration > 0 {
        let key = account.to_lowercase();
        world.premium.remove(&key);
        let _ = world
            .db
            .send(crate::db::DbCommand::DeletePremium { account_name: key });
    }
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
/// reports the effective rate rather than the multiplier. The markup is
/// Java's, row by row (the two layouts differ in spacing and rule wording).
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
    // The rates are Java `float`s, printed by `Float.toString`: a whole value
    // keeps its ".0" ("x2.0"), which `{:?}` on an `f32` matches.
    let f = |v: f64| format!("{:?}", v as f32);
    let fm = |a: f64, b: f64| format!("{:?}", (a as f32) * (b as f32));
    let rates = [
        ("Rate XP", r.rate_xp, p.rate_xp),
        ("Rate SP", r.rate_sp, p.rate_sp),
        (
            "Drop Chance",
            r.death_drop_chance_multiplier,
            p.rate_drop_chance,
        ),
        (
            "Drop Amount",
            r.death_drop_amount_multiplier,
            p.rate_drop_amount,
        ),
        (
            "Spoil Chance",
            r.spoil_drop_chance_multiplier,
            p.rate_spoil_chance,
        ),
        (
            "Spoil Amount",
            r.spoil_drop_amount_multiplier,
            p.rate_spoil_amount,
        ),
    ];
    let mut html = String::new();
    if end_date == 0 {
        html.push_str("<html><body><title>Account Details</title><center><table>");
        html.push_str(
            "<tr><td><center>Account Status: <font color=\"LEVEL\">Normal<br></font></td></tr>",
        );
        // Java's base rows: the first two end `<br1>`, the four drop/spoil
        // rows carry a stray `<br>` after the row, the last `<br><br>`.
        for (i, (label, base, _)) in rates.iter().enumerate() {
            let tail = match i {
                0 | 1 => "<br1></font></td></tr>",
                5 => "<br><br></font></td></tr><br>",
                _ => "<br1></font></td></tr><br>",
            };
            html.push_str(&format!(
                "<tr><td>{label}: <font color=\"LEVEL\"> x{}{tail}",
                f(*base)
            ));
        }
        html.push_str("<tr><td><center>Premium Info & Rules<br></td></tr>");
        for (label, base, mult) in &rates {
            html.push_str(&format!(
                "<tr><td>{label}: <font color=\"LEVEL\"> x{}<br1></font></td></tr>",
                fm(*base, *mult)
            ));
        }
        html.push_str(concat!(
            "<tr><td> <font color=\"70FFCA\">1. Premium benefits CAN NOT BE TRANSFERED.<br1></font></td></tr>",
            "<tr><td> <font color=\"70FFCA\">2. Premium does not effect party members.<br1></font></td></tr>",
            "<tr><td> <font color=\"70FFCA\">3. Premium benefits effect ALL characters in same account.</font></td></tr>",
        ));
    } else {
        html.push_str("<html><body><title>Premium Account Details</title><center><table>");
        html.push_str(
            "<tr><td><center>Account Status: <font color=\"LEVEL\">Premium<br></font></td></tr>",
        );
        for (i, (label, base, mult)) in rates.iter().enumerate() {
            // Java's Rate SP row has two spaces before `<br1>`.
            let gap = if i == 1 { "  " } else { " " };
            html.push_str(&format!(
                "<tr><td>{label}: <font color=\"LEVEL\">x{}{gap}<br1></font></td></tr>",
                fm(*base, *mult)
            ));
        }
        html.push_str(&format!(
            "<tr><td>Expires: <font color=\"00A5FF\">{}</font></td></tr>",
            format_datetime(end_date)
        ));
        html.push_str(&format!(
            "<tr><td>Current Date: <font color=\"70FFCA\">{}<br><br></font></td></tr>",
            format_datetime(commons::util::now_millis())
        ));
        html.push_str(concat!(
            "<tr><td><center>Premium Info & Rules<br></center></td></tr>",
            "<tr><td><font color=\"70FFCA\">1. Premium accounts CAN NOT BE TRANSFERED.<br1></font></td></tr>",
            "<tr><td><font color=\"70FFCA\">2. Premium does not effect party members.<br1></font></td></tr>",
            "<tr><td><font color=\"70FFCA\">3. Premium account effects ALL characters in same account.<br><br><br></font></td></tr>",
            "<tr><td><center>Thank you for supporting our server.</td></tr>",
        ));
    }
    html.push_str("</table></center></body></html>");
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
