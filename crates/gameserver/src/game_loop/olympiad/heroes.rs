//! Heroes: the boot-loaded crown, login re-apply, `claim_hero`, the
//! season-end hero computation, the hero diary and the `ExHeroList` roll.

use super::HERO_ACTION_GAINED_HERO;
use super::HERO_SOCIAL_ACTION;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::net::broadcast;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::olympiad::FightRecord;
use db::DbCommand;
use db::HeroRow;
use network::server_packets as sp;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;
/// Apply the boot-loaded `heroes` rows (Java `Hero.init`) into the live crown.
pub(crate) fn apply_heroes_loaded(
    world: &mut World,
    heroes: Vec<HeroRow>,
    counts: Vec<(i32, i32)>,
    diary: Vec<(i32, i64, i8, i32)>,
    fights: Vec<(i32, FightRecord)>,
) {
    world.olympiad.hero_fights.clear();
    apply_hero_fights(world, fights);
    world.olympiad.heroes = heroes.iter().map(|h| (h.char_id, h.class_id)).collect();
    // `COMPLETE_HEROS`: the count of every hero there has been, so one who sat
    // a round out counts on when crowned again.
    world.olympiad.hero_counts = counts.into_iter().collect();
    for h in &heroes {
        world.olympiad.hero_counts.insert(h.char_id, h.count);
    }
    world.olympiad.claimed_heroes = heroes
        .iter()
        .filter(|h| h.claimed)
        .map(|h| h.char_id)
        .collect();
    world.olympiad.hero_info = heroes
        .iter()
        .map(|h| {
            (
                h.char_id,
                data::model::olympiad::HeroInfo {
                    name: h.name.clone(),
                    clan_id: h.clan_id,
                    message: h.message.clone(),
                },
            )
        })
        .collect();
    // Group the diary entries by hero (already oldest-first from the query).
    let mut hero_diary: rustc_hash::FxHashMap<i32, Vec<data::model::olympiad::DiaryEntry>> =
        rustc_hash::FxHashMap::default();
    for (char_id, time, action, param) in diary {
        hero_diary
            .entry(char_id)
            .or_default()
            .push(data::model::olympiad::DiaryEntry {
                time,
                action,
                param,
            });
    }
    world.olympiad.hero_diary = hero_diary;
    tracing::info!("GameLoop: loaded {} Olympiad heroes.", heroes.len());
}

/// On enter-world, apply hero status to a crowned character (Java
/// `Player.setHero(Hero.isHero(objectId))` — crowned **and** claimed, so a
/// hero who has not visited the monument yet logs in without the status).
pub(crate) fn on_enter_world(world: &mut World, object_id: i32) {
    if world.olympiad.is_hero(object_id) {
        crate::game_loop::admin::hero::set_hero(world, object_id, true);
    }
}

/// Java `Hero.claimHero`: the crowned character collects the status — at the
/// Monument of Heroes, or through a GM's `//givehero`. Marks the crown claimed
/// (in memory and in `heroes.claimed`), pays the clan its reputation, grants
/// hero status/skills, plays the hero animation, and logs the deed in the diary.
///
/// The caller is responsible for the eligibility gate
/// ([`OlympiadState::is_unclaimed_hero`]); Java's `claimHero` itself would
/// happily crown a non-hero, and both of its call sites check first.
pub(crate) fn claim_hero(world: &mut World, object_id: i32) {
    world.olympiad.claimed_heroes.insert(object_id);
    let _ = world.db.send(DbCommand::ClaimHero { char_id: object_id });

    // "Clan member $c1 was named a hero. $s2 points have been added to your Clan
    // Reputation." — clan level 5+ only, and the reputation is the clan's, not
    // the hero's.
    let (clan_id, name) = world
        .objects
        .get_component::<Player>(&object_id)
        .map(|p| (p.clan_id, p.name.clone()))
        .unwrap_or((0, String::new()));
    let points = world.cfg.feature.hero_points;
    if clan_id != 0 && world.clans.get(&clan_id).is_some_and(|c| c.level >= 5) {
        crate::game_loop::clans::add_clan_reputation(world, clan_id, points);
        let sm = sp::system_message_with(
            sm_ids::CLAN_MEMBER_C1_WAS_NAMED_A_HERO_S2_POINTS_HAVE_BEEN_ADDED_TO_YOUR_CLAN_REPUTATION,
            &[SmParam::Text(name), SmParam::Int(points)],
        );
        for member in crate::game_loop::clans::online_members(world, clan_id) {
            crate::game_loop::helpers::send_to_player(world, member, sm.clone());
        }
    }

    crate::game_loop::admin::hero::set_hero(world, object_id, true);
    // `broadcastPacket(new SocialAction(objectId, 20016))` — the hero animation.
    broadcast::broadcast_including_self(
        world,
        object_id,
        &sp::social_action(object_id, HERO_SOCIAL_ACTION),
    );
    crate::game_loop::character::player_info::broadcast_user_info(world, object_id);
    // `setHeroGained` — the diary's "gained hero" entry. Java then reloads the
    // diary from the table (`loadDiary`); the live copy already holds every
    // row, so appending the new one gives the same list.
    record_hero_diary(world, object_id, HERO_ACTION_GAINED_HERO, 0);
    // `HERO_MESSAGE.put(objectId, "")`, which Java's shutdown writes back: a
    // re-crowned hero starts with no words, as the `heroes` row is kept.
    if let Some(info) = world.olympiad.hero_info.get_mut(&object_id) {
        info.message.clear();
    }
    let _ = world.db.send(DbCommand::UpdateHeroMessage {
        char_id: object_id,
        message: String::new(),
    });
}

/// Java `Hero.setDiaryData` with the live half of `setRBkilled` /
/// `setCastleTaken` / `claimHero`'s reload: write the `heroes_diary` row and
/// append it to the diary the window reads, so it shows without a restart.
pub(crate) fn record_hero_diary(world: &mut World, char_id: i32, action: i32, param: i32) {
    let time = commons::util::now_millis();
    let _ = world.db.send(DbCommand::SaveHeroDiary {
        char_id,
        time,
        action,
        param,
    });
    world
        .olympiad
        .hero_diary
        .entry(char_id)
        .or_default()
        .push(data::model::olympiad::DiaryEntry {
            time,
            action: action as i8,
            param,
        });
}

/// `Olympiad.sortHerosToBe`: for each class of the `SIXTH_CLASS_GROUP`, the
/// noble of that class with the most points becomes its hero: at least
/// `OlympiadMinMatchesForPoints` matches, and one of them won.
pub(crate) fn compute_heroes(world: &World) -> Vec<(i32, i32)> {
    let mut heroes = Vec::new();
    for hero_class in world.data.categories.ids("SIXTH_CLASS_GROUP") {
        let best = world
            .olympiad
            .nobles
            .iter()
            .filter(|(_, n)| {
                n.class_id == hero_class
                    && n.comp_done >= world.cfg.olympiad.min_matches_for_points
                    && n.comp_won > 0
            })
            .max_by_key(|(_, n)| (n.points, n.comp_done, n.comp_won));
        if let Some((&char_id, _)) = best {
            heroes.push((char_id, hero_class));
        }
    }
    heroes
}

/// The `olympiad_fights` of the heroes, read at boot and after each crowning.
pub(crate) fn apply_hero_fights(world: &mut World, fights: Vec<(i32, FightRecord)>) {
    for (char_id, fight) in fights {
        world
            .olympiad
            .hero_fights
            .entry(char_id)
            .or_default()
            .push(fight);
    }
}

/// `Hero.showHeroFights` (`_match?class=<classId>&page=<n>`): the bouts of the
/// hero holding `classId`, oldest first.
pub(crate) fn show_hero_fights(world: &mut World, client_id: u32, args: &str) {
    const PER_PAGE: usize = 20;
    let Some((class_id, page, char_id)) = hero_page(world, args) else {
        return;
    };
    let Some(template) = crate::game_loop::helpers::read_htm_for_client(
        world,
        client_id,
        format!("{}data/html/olympiad/herohistory.htm", world.data.root),
    ) else {
        return;
    };
    let name = world
        .olympiad
        .hero_info
        .get(&char_id)
        .map(|i| i.name.clone())
        .unwrap_or_default();
    let fights = world
        .olympiad
        .hero_fights
        .get(&char_id)
        .cloned()
        .unwrap_or_default();
    let count = |won: Option<bool>| fights.iter().filter(|f| f.won == won).count();
    let start = (page - 1).saturating_mul(PER_PAGE);
    let mut list = String::new();
    for (row, fight) in fights.iter().skip(start).take(PER_PAGE).enumerate() {
        let bg = if row % 2 == 0 {
            "<table width=270 bgcolor=\"131210\">"
        } else {
            "<table width=270>"
        };
        let result = match fight.won {
            Some(true) => "<font color=\"00ff00\">victory</font>",
            Some(false) => "<font color=\"ff0000\">loss</font>",
            None => "<font color=\"ffff00\">draw</font>",
        };
        let classed = if fight.classed {
            "<font color=\"FFFF99\">cls</font>"
        } else {
            "<font color=\"999999\">non-cls</font>"
        };
        let opponent_class = world
            .data
            .class_list
            .class_name(fight.opponent_class)
            .unwrap_or_default();
        list.push_str(&format!(
            "<tr><td>{bg}<tr><td width=220><font color=\"LEVEL\">{}</font>&nbsp;&nbsp;{result}</td>\
             <td width=50 align=right>{classed}</td></tr>\
             <tr><td width=220>vs {} ({opponent_class})</td><td width=50 align=right>({})</td></tr>\
             <tr><td colspan=2>&nbsp;</td></tr></table></td></tr>",
            fight_date(fight.start),
            fight.opponent,
            fight_time(fight.time),
        ));
    }
    let button = |label: &str, page: usize| {
        format!(
            "<button value=\"{label}\" action=\"bypass _match?class={class_id}&page={page}\" \
             width=60 height=25 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\">"
        )
    };
    let prev = if start + PER_PAGE < fights.len() {
        button("Prev", page + 1)
    } else {
        String::new()
    };
    let next = if page > 1 {
        button("Next", page - 1)
    } else {
        String::new()
    };
    let html = template
        .replace("%heroname%", &name)
        .replace("%list%", &list)
        .replace("%buttprev%", &prev)
        .replace("%buttnext%", &next)
        .replace("%win%", &count(Some(true)).to_string())
        .replace("%draw%", &count(None).to_string())
        .replace("%loos%", &count(Some(false)).to_string());
    send_to_client(world, client_id, sp::npc_html_message(0, &html));
}

/// `yyyy-MM-dd HH:mm`.
fn fight_date(millis: i64) -> String {
    let (y, m, d, hour, minute, _) = commons::util::civil_from_millis(millis);
    format!("{y:04}-{m:02}-{d:02} {hour:02}:{minute:02}")
}

/// `Hero.calcFightTime`: `mm:ss`.
fn fight_time(millis: i64) -> String {
    let seconds = millis / 1000;
    format!("{:02}:{:02}", seconds / 60 % 60, seconds % 60)
}

/// Java `Hero.showHeroDiary` (`_diary?class=<classId>&page=<n>`): render the
/// paginated notable-deeds log of the hero holding `classId`. Java's
/// `new NpcHtmlMessage()` carries no NPC object id (0).
pub(crate) fn show_hero_diary(world: &mut World, client_id: u32, args: &str) {
    const PER_PAGE: usize = 10;
    let Some((class_id, page, char_id)) = hero_page(world, args) else {
        return;
    };
    let Some(info) = world.olympiad.hero_info.get(&char_id).cloned() else {
        return;
    };
    let Some(template) = crate::game_loop::helpers::read_htm_for_client(
        world,
        client_id,
        format!("{}data/html/olympiad/herodiary.htm", world.data.root),
    ) else {
        return;
    };

    // Entries newest-first; slice the requested page.
    let empty = Vec::new();
    let entries = world.olympiad.hero_diary.get(&char_id).unwrap_or(&empty);
    let total = entries.len();
    let mut list = String::new();
    let mut color = true;
    let start = (page - 1) * PER_PAGE;
    let mut last = start;
    for (i, entry) in entries.iter().rev().enumerate().skip(start).take(PER_PAGE) {
        last = i;
        let date = diary_date(entry.time);
        let action = diary_action_text(world, entry.action, entry.param);
        let bg = if color {
            "<table width=270 bgcolor=\"131210\">"
        } else {
            "<table width=270>"
        };
        list.push_str(&format!(
            "<tr><td>{bg}<tr><td width=270><font color=\"LEVEL\">{date}:xx</font></td></tr>\
             <tr><td width=270>{action}</td></tr><tr><td>&nbsp;</td></tr></table></td></tr>"
        ));
        color = !color;
    }

    // Pagination buttons (Java's prev = older page, next = newer page).
    let prev = if total > 0 && last < total - 1 {
        format!(
            "<button value=\"Prev\" action=\"bypass _diary?class={class_id}&page={}\" \
             width=60 height=25 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\">",
            page + 1
        )
    } else {
        String::new()
    };
    let next = if page > 1 {
        format!(
            "<button value=\"Next\" action=\"bypass _diary?class={class_id}&page={}\" \
             width=60 height=25 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\">",
            page - 1
        )
    } else {
        String::new()
    };

    let html = template
        .replace("%heroname%", &info.name)
        .replace("%list%", &list)
        .replace("%buttprev%", &prev)
        .replace("%buttnext%", &next)
        // The hero's own words, as text: Java pastes them as html, so a hero could
        // put buttons on a page that everyone reads.
        .replace(
            "%message%",
            &crate::game_loop::helpers::html_text(&info.message),
        );
    // `diaryReply.disableValidation()`: the diary lines are the hero's text.
    crate::game_loop::helpers::send_html_unvalidated(
        world,
        client_id,
        sp::npc_html_message(0, &html),
    );
}

/// Format one diary entry's action (Java `showHeroDiary`'s three `ACTION_*`
/// cases): 1 raid-killed (NPC name), 2 hero-gained, 3 castle-taken (castle name).
fn diary_action_text(world: &World, action: i8, param: i32) -> String {
    match action {
        1 => world
            .data
            .npc_data
            .get(param)
            .map(|t| format!("{} was defeated", t.name))
            .unwrap_or_default(),
        2 => "Gained Hero status".to_string(),
        3 => world
            .castles
            .iter()
            .find(|c| c.id == param)
            .map(|c| format!("{} Castle was successfuly taken", c.name))
            .unwrap_or_default(),
        _ => String::new(),
    }
}

/// What a `?class=<classId>&page=<n>` link asks for: the class, the page (from
/// 1) and the hero holding that class. `None` when no hero does.
fn hero_page(world: &World, args: &str) -> Option<(i32, usize, i32)> {
    let class_id = query_param(args, "class").unwrap_or(0);
    let page = query_param(args, "page").unwrap_or(1).max(1) as usize;
    let &(char_id, _) = world
        .olympiad
        .heroes
        .iter()
        .find(|(_, cls)| *cls == class_id)?;
    Some((class_id, page, char_id))
}

/// Read an integer `key` from a `?a=1&b=2` query string.
fn query_param(args: &str, key: &str) -> Option<i32> {
    args.trim_start_matches('?')
        .split('&')
        .find_map(|kv| kv.strip_prefix(key)?.strip_prefix('=')?.parse().ok())
}

/// Java `SimpleDateFormat("yyyy-MM-dd HH")` on the diary timestamp (UTC, like the
/// rest of the port). Hinnant's civil-from-days.
fn diary_date(millis: i64) -> String {
    let (y, m, d, hour, _, _) = commons::util::civil_from_millis(millis);
    format!("{y:04}-{m:02}-{d:02} {hour:02}")
}

/// Java `ExHeroList` (`Hero.getHeroes`): send the current heroes' roll — name,
/// class, and (resolved from the live clan registry) clan/ally names + crests +
/// the times-been-a-hero count.
pub(crate) fn send_hero_list(world: &World, client_id: u32) {
    let rows: Vec<sp::HeroListRow> = world
        .olympiad
        .heroes
        .iter()
        .map(|&(char_id, class_id)| {
            let info = world.olympiad.hero_info.get(&char_id);
            let name = info.map(|i| i.name.clone()).unwrap_or_default();
            let clan = info.and_then(|i| world.clans.get(&i.clan_id));
            let (clan_name, clan_crest) = clan
                .map(|c| (c.name.clone(), c.crest_id))
                .unwrap_or_default();
            let (ally_name, ally_crest) = clan
                .filter(|c| c.ally_id != 0)
                .map(|c| (c.ally_name.clone(), c.ally_crest_id))
                .unwrap_or_default();
            sp::HeroListRow {
                name,
                class_id,
                clan_name,
                clan_crest,
                ally_name,
                ally_crest,
                count: world
                    .olympiad
                    .hero_counts
                    .get(&char_id)
                    .copied()
                    .unwrap_or(0),
            }
        })
        .collect();
    send_to_client(world, client_id, sp::ex_hero_list(&rows));
}

/// `RequestWriteHeroWords`: a hero sets the words atop their diary, up to
/// 300 characters. Java keeps them in `HERO_MESSAGE` and writes the
/// `heroes` row at shutdown; this writes it at once.
pub(crate) fn handle_request_write_hero_words(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, words)) =
        crate::game_loop::helpers::player_and_fields::<String>(world, client_id, body)
    else {
        return;
    };
    let is_hero = world
        .objects
        .get_component::<data::model::Player>(&player)
        .is_some_and(|p| p.is_hero);
    if !is_hero || words.encode_utf16().count() > 300 {
        return;
    }
    if let Some(info) = world.olympiad.hero_info.get_mut(&player) {
        info.message = words.clone();
    }
    let _ = world.db.send(db::DbCommand::UpdateHeroMessage {
        char_id: player,
        message: words,
    });
}

#[cfg(test)]
mod diary_tests {
    use super::{diary_date, query_param};

    #[test]
    fn query_param_reads_class_and_page() {
        assert_eq!(query_param("?class=88&page=2", "class"), Some(88));
        assert_eq!(query_param("?class=88&page=2", "page"), Some(2));
        assert_eq!(query_param("?class=88", "page"), None);
    }

    #[test]
    fn diary_date_formats_utc_year_month_day_hour() {
        // 2024-01-01 00:00:00 UTC = epoch day 19723.
        let ms = 19723i64 * 86_400_000;
        assert_eq!(diary_date(ms), "2024-01-01 00");
        // + 13h30m → hour 13, same day.
        assert_eq!(
            diary_date(ms + 13 * 3_600_000 + 30 * 60_000),
            "2024-01-01 13"
        );
    }
}
