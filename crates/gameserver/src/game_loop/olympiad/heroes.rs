use super::HERO_ACTION_GAINED_HERO;
use super::HERO_SOCIAL_ACTION;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::net::broadcast;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::Player;
use data::model::olympiad::FightRecord;
use db::DbCommand;
use db::HeroRow;
use network::server_packets as sp;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;
use std::fmt::Write as _;
pub(crate) fn apply_heroes_loaded(
    world: &mut World,
    heroes: &[HeroRow],
    counts: Vec<(i32, i32)>,
    diary: Vec<(i32, i64, i8, i32)>,
    fights: Vec<(i32, FightRecord)>,
) {
    world.olympiad.hero_fights.clear();
    apply_hero_fights(world, fights);
    world.olympiad.heroes = heroes.iter().map(|h| (h.char_id, h.class_id)).collect();
    world.olympiad.hero_counts = counts.into_iter().collect();
    for h in heroes {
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

pub(crate) fn on_enter_world(world: &mut World, object_id: i32) {
    if world.olympiad.is_hero(object_id) {
        crate::game_loop::admin::hero::set_hero(world, object_id, true);
    }
}

/// Does not check eligibility: the caller must check `is_unclaimed_hero` first.
pub(crate) fn claim_hero(world: &mut World, object_id: i32) {
    world.olympiad.claimed_heroes.insert(object_id);
    let _ = world.db.send(DbCommand::ClaimHero { char_id: object_id });

    let (clan_id, name) = world
        .objects
        .get_component::<Player>(&object_id)
        .map_or((0, String::new()), |p| (p.clan_id, p.name.clone()));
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
    broadcast::broadcast_including_self(
        world,
        object_id,
        &sp::social_action(object_id, HERO_SOCIAL_ACTION),
    );
    crate::game_loop::character::player_info::broadcast_user_info(world, object_id);
    record_hero_diary(world, object_id, HERO_ACTION_GAINED_HERO, 0);
    if let Some(info) = world.olympiad.hero_info.get_mut(&object_id) {
        info.message.clear();
    }
    let _ = world.db.send(DbCommand::UpdateHeroMessage {
        char_id: object_id,
        message: String::new(),
    });
}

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
            action: action.to_i8(),
            param,
        });
}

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
        .map_or_default(|i| i.name.clone());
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
        let _ = write!(
            list,
            "<tr><td>{bg}<tr><td width=220><font color=\"LEVEL\">{}</font>&nbsp;&nbsp;{result}</td>\
             <td width=50 align=right>{classed}</td></tr>\
             <tr><td width=220>vs {} ({opponent_class})</td><td width=50 align=right>({})</td></tr>\
             <tr><td colspan=2>&nbsp;</td></tr></table></td></tr>",
            fight_date(fight.start),
            fight.opponent,
            fight_time(fight.time)
        );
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

fn fight_date(millis: i64) -> String {
    let (y, m, d, hour, minute, _) = commons::util::civil_from_millis(millis);
    format!("{y:04}-{m:02}-{d:02} {hour:02}:{minute:02}")
}

fn fight_time(millis: i64) -> String {
    let seconds = millis / 1000;
    format!("{:02}:{:02}", seconds / 60 % 60, seconds % 60)
}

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

    let empty = Vec::new();
    let entries = world.olympiad.hero_diary.get(&char_id).unwrap_or(&empty);
    let total = entries.len();
    let mut list = String::new();
    let mut color = true;
    let start = (page - 1) * PER_PAGE;
    let mut last_shown = start;
    for (i, entry) in entries.iter().rev().enumerate().skip(start).take(PER_PAGE) {
        last_shown = i;
        let date = diary_date(entry.time);
        let action = diary_action_text(world, entry.action, entry.param);
        let bg = if color {
            "<table width=270 bgcolor=\"131210\">"
        } else {
            "<table width=270>"
        };
        let _ = write!(
            list,
            "<tr><td>{bg}<tr><td width=270><font color=\"LEVEL\">{date}:xx</font></td></tr>\
             <tr><td width=270>{action}</td></tr><tr><td>&nbsp;</td></tr></table></td></tr>"
        );
        color = !color;
    }

    let prev = if total > 0 && last_shown < total - 1 {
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
        // The hero's words are untrusted text: escape them, or a hero could put
        // buttons on a page everyone reads.
        .replace(
            "%message%",
            &crate::game_loop::helpers::html_text(&info.message),
        );
    crate::game_loop::helpers::send_html_unvalidated(
        world,
        client_id,
        sp::npc_html_message(0, &html),
    );
}

/// Actions: 1 raid boss killed (param = NPC id), 2 became a hero, 3 castle
/// taken (param = castle id).
fn diary_action_text(world: &World, action: i8, param: i32) -> String {
    match action {
        1 => world
            .data
            .npc_data
            .get(param)
            .map_or_default(|t| format!("{} was defeated", t.name)),
        2 => "Gained Hero status".to_string(),
        3 => world
            .castles
            .iter()
            .find(|c| c.id == param)
            .map_or_default(|c| format!("{} Castle was successfuly taken", c.name)),
        _ => String::new(),
    }
}

fn hero_page(world: &World, args: &str) -> Option<(i32, usize, i32)> {
    let class_id = query_param(args, "class").unwrap_or(0);
    let page = query_param(args, "page").unwrap_or(1).max(1).to_usize();
    let &(char_id, _) = world
        .olympiad
        .heroes
        .iter()
        .find(|(_, cls)| *cls == class_id)?;
    Some((class_id, page, char_id))
}

fn query_param(args: &str, key: &str) -> Option<i32> {
    args.trim_start_matches('?')
        .split('&')
        .find_map(|kv| kv.strip_prefix(key)?.strip_prefix('=')?.parse().ok())
}

fn diary_date(millis: i64) -> String {
    let (y, m, d, hour, _, _) = commons::util::civil_from_millis(millis);
    format!("{y:04}-{m:02}-{d:02} {hour:02}")
}

pub(crate) fn send_hero_list(world: &World, client_id: u32) {
    let rows: Vec<sp::HeroListRow> = world
        .olympiad
        .heroes
        .iter()
        .map(|&(char_id, class_id)| {
            let info = world.olympiad.hero_info.get(&char_id);
            let name = info.map_or_default(|i| i.name.clone());
            let clan = info.and_then(|i| world.clans.get(&i.clan_id));
            let (clan_name, clan_crest) = clan.map_or_default(|c| (c.name.clone(), c.crest_id));
            let (ally_name, ally_crest) = clan
                .filter(|c| c.ally_id != 0)
                .map_or_default(|c| (c.ally_name.clone(), c.ally_crest_id));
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
        info.message.clone_from(&words);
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
        assert_eq!(
            diary_date(ms + 13 * 3_600_000 + 30 * 60_000),
            "2024-01-01 13"
        );
    }
}
