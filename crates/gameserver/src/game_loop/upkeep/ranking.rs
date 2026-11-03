//! Java `RankManager`: the character ranking, read from `characters` when
//! the server starts and every 30 minutes after, and the ranking window's
//! character tabs (`RequestRankingCharInfo`, `RequestRankingCharRankers`,
//! `RequestRankingCharHistory`) with `RankingHistory`, the last seven days'
//! rank and exp kept for each character. The same update reads the PvP list
//! (by total kills) and the clan list (by clan exp) for the PvP and clan
//! tabs (`RequestPvpRanking*`, `RequestPledgeRanking*`).
//!
//! The ranking takes characters of access level 0 above level 39 seen in the
//! 30 days before the server started, by exp then online time, the first
//! 500; each has its place among its race's and its base class's 500.
//!
//! Java quirks kept:
//! - The 30 days count back from the server's start, not from the update.
//! - The snapshot list is the main list itself, so every rank change the
//!   window shows is nil.
//! - The window's lists write every ranked character past the count they
//!   announce (150 for the top, 100 for a race's or a class's).
//! - Around the requester, the count is one short past the tenth place, and
//!   the server tab gives every row the requester's own snapshot ranks.
//! - The friends tab counts the requester whether ranked or not; with no
//!   friends, an unranked requester's row has no snapshot ranks.
//! - The history is stored with every character store, and its first read
//!   stores it again; it is read again only after the autosave interval.
//!
//! `RankingSkillBonuses` (the login's ranking skills) is
//! [`apply_skill_bonuses`]: the server's top 100 get a buff by tier and one
//! to three bonus passives, a race's first its race's buff and the race
//! passive, a race's first three its race's Worthy Warrior transformation.
//! The skills are added unstored, into [`OptionSkills`].
//!
//! Java quirks kept:
//! - The login takes off every ranking buff it may give but the Sylphs' and
//!   the High Elves' race buffs, and none of the transformation skills, which
//!   no store keeps anyway.
//! - The skills come after the enter-world skill list, which does not show
//!   them.
//!
//! Not kept: ties past the online time go to the lower character id, where
//! MySQL leaves them unordered; `OlympiadHideNames` (false on this dist) does
//! not hide an olympiad fighter's crown.

use crate::db::{CharRankRow, ClanRankRow, DbCommand, PvpRankRow};
use crate::enums::Race;
use crate::game_loop::character::class_change::{ClassKind, class_kind};
use crate::game_loop::helpers;
use crate::model::Player;
use crate::model::components::skills::{OptionSkills, SkillBook};
use crate::model::ranking::{PvpRanked, RankedChar, RankedClan, RankingHistoryCache};
use crate::network::server_packets as sp;
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

/// `RankManager.TIME_LIMIT`, 30 days.
const TIME_LIMIT_MS: i64 = 2_592_000_000;
const UPDATE_PERIOD_MS: i64 = 1_800_000;
/// `RankingHistory.NUM_HISTORY_DAYS`.
const HISTORY_DAYS: i32 = 7;
const MILLIS_PER_DAY: i64 = 86_400_000;

/// `SERVER_LEVEL_RANKING_1ST/2ND/3RD_CLASS`, the server tiers' buffs.
const SERVER_BUFFS: [i32; 3] = [60003, 60004, 60005];
/// `SERVER_RANKING_BENEFIT_1/2/3`.
const SERVER_BENEFITS: [i32; 3] = [60012, 60013, 60014];
/// `RACE_RANKING_BENEFIT`.
const RACE_BENEFIT: i32 = 60015;
/// The race firsts' buffs the login takes off: not the Sylphs' (46033) nor
/// the High Elves' (46034).
const REMOVED_RACE_BUFFS: [i32; 6] = [60006, 60007, 60008, 60009, 60010, 60011];
/// The Worthy Warrior transformations the login takes off.
const REMOVED_TRANSFORMS: [i32; 12] = [
    54204, 54210, 54211, 54209, 54212, 54205, 54208, 54226, 54239, 54242, 54254, 54255,
];
/// `GlobalVariablesManager.RANKING_POWER_COOLDOWN`.
const RANKING_POWER_COOLDOWN: &str = "RANKING_POWER_COOLDOWN";

/// A race's first's buff.
fn race_buff(race: Race) -> Option<i32> {
    Some(match race {
        Race::Human => 60006,
        Race::Elf => 60007,
        Race::DarkElf => 60008,
        Race::Orc => 60009,
        Race::Dwarf => 60010,
        Race::Kamael => 60011,
        Race::Sylph => 46033,
        Race::HighElf => 46034,
        _ => return None,
    })
}

/// A race's first three's transformation skill.
fn race_transform(race: Race, kind: Option<ClassKind>, female: bool) -> Option<i32> {
    let death_knight = kind == Some(ClassKind::DeathKnight);
    let assassin = kind == Some(ClassKind::Assassin);
    Some(match race {
        Race::Human if death_knight => 54208,
        Race::Human if assassin => 54242,
        Race::Human => 54204,
        Race::Elf if death_knight => 54208,
        Race::Elf => 54210,
        Race::DarkElf if death_knight => 54208,
        Race::DarkElf if assassin => 54242,
        Race::DarkElf => 54211,
        Race::Orc if kind == Some(ClassKind::Vanguard) => 54239,
        Race::Orc => 54209,
        Race::Dwarf => 54212,
        Race::Kamael => 54205,
        Race::Sylph => 54226,
        Race::HighElf if female => 54255,
        Race::HighElf => 54254,
        _ => return None,
    })
}

/// `Skill.applyEffects(player, player)` for a level-1 skill.
fn apply_buff(world: &mut World, oid: i32, skill_id: i32) {
    let Some(skill) = world.data.skill_data.get(skill_id, 1).cloned() else {
        return;
    };
    crate::game_loop::skills::effects::apply_skill_effects(world, oid, oid, &skill);
}

/// `addSkill(skill, false)`: held, never stored.
fn add_unstored_skill(world: &mut World, oid: i32, skill_id: i32) {
    if world.data.skill_data.get(skill_id, 1).is_none() {
        return;
    }
    if let Some(o) = world.objects.get_component_mut::<OptionSkills>(&oid) {
        o.0.insert(skill_id, 1);
    }
}

/// `removeSkill(skill)`, from either map, with its passive's stats.
fn remove_skill(world: &mut World, oid: i32, skill_id: i32) {
    let mut removed = false;
    if let Some(o) = world.objects.get_component_mut::<OptionSkills>(&oid) {
        removed |= o.0.remove(&skill_id).is_some();
    }
    if let Some(b) = world.objects.get_component_mut::<SkillBook>(&oid) {
        removed |= b.0.remove(&skill_id).is_some();
    }
    if removed {
        crate::game_loop::stats::context::with_stat_ctx(world, oid, |ctx| ctx.remove(skill_id));
    }
}

/// `RankingSkillBonuses.onPlayerLogin`.
pub(crate) fn apply_skill_bonuses(world: &mut World, client_id: u32, oid: i32) {
    use crate::game_loop::skills::effects::handle_buff_expire;
    for skill_id in SERVER_BUFFS
        .into_iter()
        .chain(REMOVED_RACE_BUFFS)
        .chain(REMOVED_TRANSFORMS)
    {
        handle_buff_expire(world, oid, skill_id);
    }
    for skill_id in SERVER_BENEFITS.into_iter().chain([RACE_BENEFIT]) {
        remove_skill(world, oid, skill_id);
    }
    let rank = world.char_ranking.global_rank(oid);
    let tier = match rank {
        1 => Some(0),
        2..=30 => Some(1),
        31..=100 => Some(2),
        _ => None,
    };
    if let Some(tier) = tier {
        if tier == 0 {
            let cooldown =
                crate::game_loop::upkeep::global_vars::get_i64(world, RANKING_POWER_COOLDOWN, 0);
            let now = commons::util::now_millis();
            let reuse = if cooldown > now {
                ((cooldown - now) / 1000) as i32
            } else {
                0
            };
            helpers::send_to_client(world, client_id, sp::ex_ranking_buff_zone_npc_info(reuse));
        }
        apply_buff(world, oid, SERVER_BUFFS[tier]);
        for &skill_id in &SERVER_BENEFITS[..3 - tier] {
            add_unstored_skill(world, oid, skill_id);
        }
    }
    let Some((race, female)) = world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| (Race::from_ordinal(p.race), p.is_female))
    else {
        return;
    };
    let race_rank = world.char_ranking.race_rank(oid);
    if race_rank == 1 {
        if let Some(buff) = race.and_then(race_buff) {
            apply_buff(world, oid, buff);
        }
        add_unstored_skill(world, oid, RACE_BENEFIT);
    }
    if (1..=3).contains(&race_rank) {
        let kind = class_kind(world, oid);
        if let Some(skill_id) = race.and_then(|r| race_transform(r, kind, female)) {
            add_unstored_skill(world, oid, skill_id);
        }
    }
    // `addSkill` starts a passive's stats at once.
    crate::game_loop::stats::passive_skills::recompute_conditioned_passives(world, oid);
}

/// The manager's start, once the clans are in: an update now and every 30
/// minutes.
pub(crate) fn start(world: &mut World) {
    world.char_ranking.since = commons::util::now_millis() - TIME_LIMIT_MS;
    handle_update(world);
}

/// `RankManager.update`.
pub(crate) fn handle_update(world: &mut World) {
    let _ = world.db.send(DbCommand::LoadCharacterRanking {
        since: world.char_ranking.since,
    });
    world.scheduler.schedule(
        world.tick + ms_to_ticks(UPDATE_PERIOD_MS),
        ScheduledTask::CharRankingUpdate,
    );
}

fn clan_name(world: &World, clan_id: i32) -> String {
    world
        .clans
        .get(&clan_id)
        .map(|c| c.name.clone())
        .unwrap_or_default()
}

/// The update's rows in: the clans' names as they are now (the clan list's
/// own names are the table's).
pub(crate) fn on_loaded(
    world: &mut World,
    rows: Vec<CharRankRow>,
    pvp: Vec<PvpRankRow>,
    clans: Vec<ClanRankRow>,
) {
    world.char_ranking.pvp = pvp
        .into_iter()
        .map(|r| PvpRanked {
            clan_name: clan_name(world, r.clan_id),
            char_id: r.char_id,
            name: r.name,
            level: r.level,
            class_id: r.class_id,
            race: r.race,
            kills: r.kills,
            deaths: r.deaths,
            points: r.points,
            race_rank: r.race_rank,
        })
        .collect();
    world.char_ranking.clans = clans
        .into_iter()
        .map(|r| RankedClan {
            clan_id: r.clan_id,
            clan_name: r.clan_name,
            clan_level: r.clan_level,
            leader_name: r.leader_name,
            leader_level: r.leader_level,
            exp: r.exp,
        })
        .collect();
    let list = rows
        .into_iter()
        .map(|r| RankedChar {
            clan_name: clan_name(world, r.clan_id),
            char_id: r.char_id,
            name: r.name,
            level: r.level,
            class_id: r.class_id,
            race: r.race,
            race_rank: r.race_rank,
            class_rank: r.class_rank,
        })
        .collect();
    world.char_ranking.set(list);
}

/// `RankingHistory.store`: today's rank and exp.
pub(crate) fn store_history(world: &World, char_id: i32, exp: i64, now: i64) {
    let today = (now / MILLIS_PER_DAY) as i32;
    let _ = world.db.send(DbCommand::StoreRankingHistory {
        char_id,
        day: today,
        ranking: world.char_ranking.global_rank(char_id),
        exp,
        oldest_day: today - HISTORY_DAYS + 1,
    });
}

/// `RequestRankingCharInfo`.
pub(crate) fn handle_char_info(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    helpers::send_to_client(
        world,
        client_id,
        sp::ex_ranking_char_info(&world.char_ranking.list, oid),
    );
}

/// `RequestRankingCharRankers`.
pub(crate) fn handle_char_rankers(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let (Some(group), Some(scope), Some(race), Some(class)) =
        (r.read_u8(), r.read_u8(), r.read_i32(), r.read_i32())
    else {
        return;
    };
    let Some(me) = world
        .player_oid(client_id)
        .and_then(|oid| requester(world, oid))
    else {
        return;
    };
    let pkt = sp::ex_ranking_char_rankers(
        &world.char_ranking.list,
        &me,
        world.login.server_id.unwrap_or_default(),
        group,
        scope,
        race,
        class,
    );
    helpers::send_to_client(world, client_id, pkt);
}

/// The requester as the ranking packets read it off the player.
fn requester(world: &World, oid: i32) -> Option<sp::RankRequester> {
    let p = world.objects.get_component::<Player>(&oid)?;
    Some(sp::RankRequester {
        char_id: oid,
        name: p.name.clone(),
        clan_name: world.clans.get(&p.clan_id).map(|c| c.name.clone()),
        class_id: p.class_id,
        base_class: p.base_class_id,
        base_level: if p.class_index == 0 {
            p.level
        } else {
            p.base_level
        },
        race: p.race,
        friends: world
            .objects
            .get_component::<crate::model::components::social::Friends>(&oid)
            .map(|f| f.0.iter().map(|f| f.char_id).collect())
            .unwrap_or_default(),
    })
}

/// `RequestPvpRankingMyInfo`.
pub(crate) fn handle_pvp_my_info(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    helpers::send_to_client(
        world,
        client_id,
        sp::ex_pvp_ranking_my_info(&world.char_ranking.pvp, oid),
    );
}

/// `RequestPvpRankingList`.
pub(crate) fn handle_pvp_list(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let (Some(season), Some(tab), Some(kind), Some(race)) =
        (r.read_u8(), r.read_u8(), r.read_u8(), r.read_i32())
    else {
        return;
    };
    let Some(me) = world
        .player_oid(client_id)
        .and_then(|oid| requester(world, oid))
    else {
        return;
    };
    if let Some(pkt) =
        sp::ex_pvp_ranking_list(&world.char_ranking.pvp, &me, season, tab, kind, race)
    {
        helpers::send_to_client(world, client_id, pkt);
    }
}

/// The requester's clan, `None` without one.
fn clan_of(world: &World, client_id: u32) -> Option<Option<&crate::model::clan::Clan>> {
    let oid = world.player_oid(client_id)?;
    let p = world.objects.get_component::<Player>(&oid)?;
    Some(world.clans.get(&p.clan_id))
}

/// `RequestPledgeRankingMyInfo`.
pub(crate) fn handle_pledge_my_info(world: &mut World, client_id: u32) {
    let Some(clan) = clan_of(world, client_id) else {
        return;
    };
    let pkt = sp::ex_pledge_ranking_my_info(
        &world.char_ranking.clans,
        clan.map(|c| c.id),
        clan.map_or(0, |c| c.exp),
    );
    helpers::send_to_client(world, client_id, pkt);
}

/// `RequestPledgeRankingList`.
pub(crate) fn handle_pledge_list(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(category) = commons::network::PacketReader::new(body).read_u8() else {
        return;
    };
    let Some(clan) = clan_of(world, client_id) else {
        return;
    };
    let pkt = sp::ex_pledge_ranking_list(
        &world.char_ranking.clans,
        clan.map_or(0, |c| c.id),
        category,
        |id| world.clans.get(&id).map_or(0, |c| c.members.len() as i32),
    );
    helpers::send_to_client(world, client_id, pkt);
}

/// `RequestRankingCharHistory`: the cached rows, or a read of them once the
/// cache has run out (stored first on the very first read).
pub(crate) fn handle_char_history(world: &mut World, client_id: u32) {
    handle_char_history_at(world, client_id, commons::util::now_millis());
}

pub(crate) fn handle_char_history_at(world: &mut World, client_id: u32, now: i64) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let cache = world
        .objects
        .get_component::<RankingHistoryCache>(&oid)
        .cloned()
        .unwrap_or_default();
    if now <= cache.next_update {
        helpers::send_to_client(world, client_id, sp::ex_ranking_char_history(&cache.rows));
        return;
    }
    if cache.next_update == 0 {
        let exp = world
            .objects
            .get_component::<Player>(&oid)
            .map_or(0, |p| p.exp);
        store_history(world, oid, exp, now);
    }
    let interval_ms = world.cfg.character.character_data_store_interval_ticks as i64 * 100;
    let next = RankingHistoryCache {
        next_update: now + interval_ms,
        rows: Vec::new(),
    };
    if world.objects.has_component::<RankingHistoryCache>(&oid) {
        if let Some(c) = world.objects.get_component_mut::<RankingHistoryCache>(&oid) {
            *c = next;
        }
    } else {
        world.objects.add_components(&oid, next);
    }
    let _ = world.db.send(DbCommand::LoadRankingHistory {
        client_id,
        char_id: oid,
    });
}

/// The history read back: kept and sent.
pub(crate) fn on_history_loaded(
    world: &mut World,
    client_id: u32,
    char_id: i32,
    rows: Vec<(i32, i32, i64)>,
) {
    if world.player_oid(client_id) != Some(char_id) {
        return;
    }
    if let Some(c) = world
        .objects
        .get_component_mut::<RankingHistoryCache>(&char_id)
    {
        c.rows = rows.clone();
    }
    helpers::send_to_client(world, client_id, sp::ex_ranking_char_history(&rows));
}
