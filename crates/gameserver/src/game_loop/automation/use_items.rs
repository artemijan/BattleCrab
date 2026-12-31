use crate::game_loop::character::inventory;
use crate::game_loop::helpers::hp_pair;
use crate::game_loop::helpers::is_alike_dead;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::helpers::is_playable;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::skills::item_skills;
use crate::game_loop::skills::known_level;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::combat::Casting;
use data::model::components::player::{AutoPlaySettings, AutoUseSettings};
use data::model::components::skills::SkillBook;
use data::model::inventory::Inventory;
use data::model::skill::Skill;
use data::model::skill::target::{AffectScope, TargetType};
use std::fmt::Write as _;

use crate::game_loop::helpers::client_for_player;

const REUSE_MARGIN_SECS: u64 = 3;

pub(crate) fn tick_period() -> u64 {
    data::model::ticks::ms_to_ticks(300u64)
}

pub(crate) fn tick(world: &mut World) {
    let active: Vec<i32> = world
        .in_game_player_oids()
        .filter(|oid| {
            crate::game_loop::automation::play::settings(world, *oid)
                .is_some_and(|s: AutoPlaySettings| s.active)
        })
        .collect();
    for player_oid in active {
        run_for_player(world, player_oid);
    }
}

fn run_for_player(world: &mut World, player_oid: i32) {
    let blocked = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.sitting || p.is_mounted())
        || is_alike_dead(world, player_oid)
        || crate::game_loop::skills::abnormal::is_blocked_from_actions(world, player_oid)
        || crate::game_loop::skills::abnormal::is_control_blocked(world, player_oid);
    if blocked {
        return;
    }
    let in_peace = crate::game_loop::space::zones::has_zone_flag(
        world,
        player_oid,
        data::zone_data::ZoneKind::Peace,
    ) || crate::game_loop::space::sayune::in_sayune_zone(world, player_oid);

    if world.cfg.auto_play.item && !in_peace {
        use_supply_items(world, player_oid);
    }
    if world.cfg.auto_play.potion && !in_peace {
        use_potion(world, player_oid);
    }
    if world.cfg.auto_play.skill {
        if !in_peace {
            cast_buffs(world, player_oid);
        }
        if crate::game_loop::automation::play::is_auto_playing(world, player_oid) {
            cast_attack_skills(world, player_oid);
        }
    }
}

fn use_supply_items(world: &mut World, player_oid: i32) {
    let ids = setting_list(world, player_oid, |s| &s.supply_items);
    'items: for item_id in ids {
        if crate::game_loop::helpers::is_teleporting(world, player_oid) {
            break;
        }
        let Some(item_object_id) = inventory::carried_item(world, player_oid, item_id) else {
            forget_item(world, player_oid, item_id);
            continue;
        };
        let Some(template) = world.data.item_data.get(item_id) else {
            continue;
        };
        if !crate::game_loop::items::conditions::check_condition(world, player_oid, template, false)
        {
            continue;
        }
        for (skill_id, level) in item_skills(world, item_id) {
            if crate::game_loop::skills::abnormal::has_buff(world, player_oid, skill_id) {
                continue 'items;
            }
            if let Some(skill) = world.data.skill_data.get(skill_id, level)
                && (crate::game_loop::skills::cast::has_skill_reuse(world, player_oid, skill)
                    || crate::game_loop::skills::conditions::check_cast(
                        world, player_oid, skill, player_oid,
                    )
                    .is_err())
            {
                continue 'items;
            }
        }
        use_reusable(world, player_oid, item_object_id, item_id);
    }
}

fn use_reusable(world: &mut World, player_oid: i32, item_object_id: i32, item_id: i32) {
    use crate::game_loop::items::item_reuse;
    let Some(reuse) = item_reuse::ready_with(world, player_oid, item_object_id, item_id) else {
        return;
    };
    if crate::game_loop::items::use_item_by_object_id(world, player_oid, item_object_id)
        && reuse > 0
    {
        item_reuse::stamp(
            world,
            player_oid,
            item_object_id,
            item_id,
            reuse,
            i64::from(reuse),
        );
    }
}

fn use_potion(world: &mut World, player_oid: i32) {
    let percent = crate::game_loop::automation::play::settings(world, player_oid)
        .map_or(0, |s| s.potion_percent);
    if percent <= 0 {
        return;
    }
    let Some((cur, max)) = hp_pair(world, player_oid) else {
        return;
    };
    if max <= 0.0 || (cur / max) * 100.0 >= f64::from(percent) {
        return;
    }
    let item_id = world
        .objects
        .get_component::<AutoUseSettings>(&player_oid)
        .map_or(0, |s| s.potion_item);
    if item_id <= 0 {
        return;
    }
    let Some(item_object_id) = inventory::carried_item(world, player_oid, item_id) else {
        let mut s = settings(world, player_oid);
        s.potion_item = 0;
        store(world, player_oid, s);
        return;
    };
    use_reusable(world, player_oid, item_object_id, item_id);
}

fn cast_buffs(world: &mut World, player_oid: i32) {
    let ids = setting_list(world, player_oid, |s| &s.buffs);
    for skill_id in ids {
        if busy_casting(world, player_oid)
            || crate::game_loop::combat::is_mid_swing(world, player_oid)
            || crate::game_loop::helpers::is_teleporting(world, player_oid)
        {
            return;
        }
        let found = known_level(world, player_oid, skill_id)
            .map(|level| (player_oid, level))
            .or_else(|| summon_with_skill(world, player_oid, skill_id, false));
        let Some((caster, level)) = found else {
            forget_skill(world, player_oid, skill_id, true);
            continue;
        };
        let Some(skill) = world.data.skill_data.get(skill_id, level).cloned() else {
            continue;
        };
        let target = crate::game_loop::combat::target::current(world, player_oid);
        // The check is made against the player, whoever casts.
        if !can_cast_buff(world, player_oid, target, &skill) {
            continue;
        }
        let on_target = target.filter(|&t| is_playable(world, t)).is_some_and(|t| {
            let owner = crate::game_loop::servitor::owner_of(world, t).unwrap_or(t);
            let peaceful = world
                .objects
                .get_component::<data::model::components::combat::PvpState>(&owner)
                .is_none_or(|p| p.flag == 0)
                && world
                    .objects
                    .get_component::<Player>(&owner)
                    .is_some_and(|p| p.reputation >= 0);
            peaceful || same_party(world, owner, player_oid)
        });
        let forced = if on_target {
            None
        } else if target.is_some_and(|t| is_playable(world, t))
            && crate::game_loop::skills::abnormal::has_buff(world, caster, skill_id)
        {
            continue;
        } else {
            Some(caster)
        };
        if caster != player_oid {
            summon_do_cast(world, caster, forced.or(target), &skill);
            continue;
        }
        if let Some(cid) = client_for_player(world, player_oid) {
            crate::game_loop::skills::cast::use_magic_on(
                world, cid, player_oid, skill_id, false, false, forced,
            );
        }
    }
}

/// Two players with no party do not share one, or a flagged or red stranger
/// would get buffs.
fn same_party(world: &World, a: i32, b: i32) -> bool {
    let party = |oid| crate::game_loop::party::command_channel::party_id_of(world, oid);
    party(a).is_some_and(|p| party(b) == Some(p))
}

fn can_cast_buff(world: &World, player_oid: i32, target: Option<i32>, skill: &Skill) -> bool {
    if skill.affect_scope == AffectScope::SummonExceptMaster
        || skill.target_type == TargetType::Summon
    {
        let servitors = crate::game_loop::servitor::servitors_of(world, player_oid);
        if servitors.is_empty()
            || servitors
                .iter()
                .all(|&s| crate::game_loop::skills::abnormal::has_buff(world, s, skill.id))
        {
            return false;
        }
    }
    if let Some(t) = target
        && is_alike_dead(world, t)
        && !matches!(
            skill.target_type,
            TargetType::Self_ | TargetType::NpcBody | TargetType::PcBody
        )
    {
        return false;
    }
    let playable_target = match target {
        Some(t) if is_playable(world, t) && skill.target_type != TargetType::Self_ => t,
        _ => player_oid,
    };
    if playable_target != player_oid
        && distance_3d(world, player_oid, playable_target)
            .is_none_or(|d| d > f64::from(skill.cast_range))
    {
        return false;
    }
    if !can_use_magic(world, player_oid, playable_target, skill) {
        return false;
    }
    let buffs = world
        .objects
        .get_component::<data::model::components::skills::Buffs>(&playable_target);
    let by_skill = buffs.and_then(|b| b.0.iter().find(|a| a.skill_id == skill.id));
    let by_type = buffs.and_then(|b| b.0.iter().find(|a| a.abnormal_type == skill.abnormal_type));
    if let Some(a) = by_type {
        if let Some(b) = by_skill {
            let left_secs = b.expires_at_tick.saturating_sub(world.tick) / 10;
            return a.skill_id == b.skill_id
                && (left_secs <= REUSE_MARGIN_SECS || b.skill_level < skill.level);
        }
        return a.abnormal_level < skill.abnormal_level || a.abnormal_type == "NONE";
    }
    by_skill.is_none()
}

fn can_use_magic(world: &World, caster: i32, target: i32, skill: &Skill) -> bool {
    if skill.item_consume_count > 0
        && world
            .objects
            .get_component::<Inventory>(&caster)
            .map_or(0, |i| i.count_of(skill.item_consume_id))
            < i64::from(skill.item_consume_count)
    {
        return false;
    }
    if world
        .objects
        .get_component::<Player>(&caster)
        .is_some_and(|p| p.charges < skill.charge_consume_count)
    {
        return false;
    }
    let mp = skill.mp_initial_consume + skill.mp_consume;
    if mp > 0
        && world
            .objects
            .get_component::<data::model::components::stats::Vitals>(&caster)
            .is_none_or(|v| v.cur_mp < f64::from(mp))
    {
        return false;
    }
    if skill.id == 254
        && world
            .objects
            .get_component::<data::model::npc::Npc>(&target)
            .is_some_and(|n| n.spoiler_object_id != 0)
    {
        return false;
    }
    let attach_busy =
        skill.attach_skills.iter().any(|&(required, attached)| {
            crate::game_loop::skills::abnormal::has_buff(world, caster, required)
                && (world.data.skill_data.get(attached, 1).is_some_and(|s| {
                    crate::game_loop::skills::cast::has_skill_reuse(world, caster, s)
                }) || crate::game_loop::skills::abnormal::has_buff(world, caster, attached))
        });
    if attach_busy {
        return false;
    }
    !crate::game_loop::skills::cast::is_skill_disabled(world, caster, skill)
        && crate::game_loop::skills::conditions::check_cast(world, caster, skill, target).is_ok()
}

fn cast_attack_skills(world: &mut World, player_oid: i32) {
    let count = setting_list(world, player_oid, |s| &s.skills).len();
    for _ in 0..count {
        if busy_casting(world, player_oid)
            || crate::game_loop::helpers::is_teleporting(world, player_oid)
        {
            return;
        }
        let target = crate::game_loop::combat::target::current(world, player_oid);
        let mut s = settings(world, player_oid);
        if s.skill_index >= s.skills.len() {
            s.skill_index = 0;
        }
        let Some(&skill_id) = s.skills.get(s.skill_index) else {
            return;
        };
        let found = known_level(world, player_oid, skill_id)
            .map(|level| (player_oid, level))
            .or_else(|| summon_with_skill(world, player_oid, skill_id, true));
        let Some((caster, level)) = found else {
            s.skills.retain(|&x| x != skill_id);
            s.skill_index = 0;
            store(world, player_oid, s);
            return;
        };
        if caster != player_oid
            && world
                .objects
                .has_component::<data::model::components::summons::PetOf>(&caster)
            && world
                .data
                .skill_data
                .get(skill_id, level)
                .is_some_and(|sk| {
                    crate::game_loop::skills::cast::is_skill_disabled(world, caster, sk)
                })
        {
            s.skill_index += 1;
            store(world, player_oid, s);
            return;
        }
        if target == Some(player_oid) {
            store(world, player_oid, s);
            return;
        }
        let Some(target) = target.filter(|&t| !is_dead(world, t)) else {
            crate::game_loop::combat::forget_queued_skill(world, player_oid);
            store(world, player_oid, s);
            return;
        };
        if crate::game_loop::space::zones::has_zone_flag(
            world,
            target,
            data::zone_data::ZoneKind::Peace,
        ) || !crate::game_loop::combat::target::attackable::is_auto_attackable(
            world, player_oid, target,
        ) {
            store(world, player_oid, s);
            return;
        }
        if crate::game_loop::npc::npc_template(world, target)
            .is_some_and(data::npc_data::NpcTemplate::is_guard)
            && !matches!(
                crate::game_loop::automation::play::settings(world, player_oid)
                    .map_or(0, |p| p.next_target_mode),
                0 | 3
            )
        {
            store(world, player_oid, s);
            return;
        }
        s.skill_index += 1;
        store(world, player_oid, s);
        let Some(skill) = world.data.skill_data.get(skill_id, level).cloned() else {
            continue;
        };
        if !can_use_magic(world, caster, target, &skill) {
            continue;
        }
        if caster != player_oid {
            crate::game_loop::servitor::summon_use_magic(
                world, player_oid, caster, &skill, true, false,
            );
            return;
        }
        if let Some(cid) = client_for_player(world, player_oid) {
            crate::game_loop::skills::cast::use_magic(
                world, cid, player_oid, skill_id, true, false,
            );
        }
        return;
    }
}

fn summon_with_skill(
    world: &World,
    player_oid: i32,
    skill_id: i32,
    pet_tree: bool,
) -> Option<(i32, i32)> {
    crate::game_loop::servitor::summons_of(world, player_oid)
        .into_iter()
        .find_map(|summon| {
            summon_skill_level(world, summon, skill_id, pet_tree).map(|level| (summon, level))
        })
}

fn summon_skill_level(
    world: &World,
    summon_oid: i32,
    skill_id: i32,
    pet_tree: bool,
) -> Option<i32> {
    let t = crate::game_loop::npc::npc_template(world, summon_oid)?;
    t.skill_list
        .iter()
        .find(|&&(id, _)| id == skill_id)
        .map(|&(_, level)| level)
        .or_else(|| {
            pet_tree
                .then(|| world.data.pet_skills.known_level(t.id, skill_id))
                .flatten()
        })
}

/// A summon keeps no target of its own, so the owner's target stands in for it.
fn summon_do_cast(world: &mut World, summon_oid: i32, selected: Option<i32>, skill: &Skill) {
    let Some(target) = crate::game_loop::skills::cast::resolve_handler_target(
        world,
        summon_oid,
        selected.unwrap_or(0),
        skill.target_type,
        skill,
        false,
    ) else {
        return;
    };
    crate::game_loop::npc::cast::cast_checked(world, summon_oid, target, skill);
}

pub(crate) fn reset_skill_order(world: &mut World, player_oid: i32) {
    world.comp_edit(player_oid, |s: &mut AutoUseSettings| s.skill_index = 0);
}

const PAGE_LIMIT: usize = 7;

const SIEGE_SKILLS: [i32; 4] = [19034, 19035, 247, 326];

pub(crate) fn handle_voiced(
    world: &mut World,
    client_id: u32,
    player_oid: i32,
    command: &str,
    params: Option<&str>,
) {
    let parts: Vec<&str> = params.map_or_default(|p| p.split(' ').collect());
    let toggle_id = parts.get(1).and_then(|v| v.parse::<i32>().ok());
    let requested_page = match params {
        None => 1,
        Some(_) => parts[0].parse::<i64>().unwrap_or(1),
    };
    let (file, token, empty, entries) = match command {
        "playskills" => {
            let skills = skill_entries(world, player_oid);
            if let Some(id) = toggle_id
                && world.cfg.auto_play.skill
                && let Some(skill) = skills.iter().find(|sk| sk.id == id)
            {
                let bad = skill.is_bad();
                let mut s = settings(world, player_oid);
                toggle_in(if bad { &mut s.skills } else { &mut s.buffs }, id);
                store(world, player_oid, s);
            }
            let s = settings(world, player_oid);
            let rows: Vec<PageRow> = skills
                .iter()
                .map(|sk| PageRow {
                    id: sk.id,
                    icon: sk.icon.clone(),
                    name: sk.name.clone(),
                    on: s.buffs.contains(&sk.id) || s.skills.contains(&sk.id),
                })
                .collect();
            ("Skills.htm", "%skills%", "No skills found.", rows)
        }
        "playitems" => {
            let items = item_entries(world, player_oid, false);
            if let Some(id) = toggle_id
                && world.cfg.auto_play.item
                && items.contains(&id)
            {
                let mut s = settings(world, player_oid);
                toggle_in(&mut s.supply_items, id);
                store(world, player_oid, s);
            }
            let s = settings(world, player_oid);
            let rows = item_rows(world, &items, |id| s.supply_items.contains(&id));
            ("Items.htm", "%items%", "No items found.", rows)
        }
        _ => {
            let items = item_entries(world, player_oid, true);
            if let Some(id) = toggle_id
                && world.cfg.auto_play.potion
                && items.contains(&id)
            {
                let mut s = settings(world, player_oid);
                s.potion_item = if s.potion_item == id { 0 } else { id };
                store(world, player_oid, s);
            }
            let potion = settings(world, player_oid).potion_item;
            let rows = item_rows(world, &items, |id| potion == id);
            ("Potion.htm", "%items%", "No potions found.", rows)
        }
    };
    let body = page_body(command, empty, &entries, requested_page);
    let html = crate::game_loop::helpers::read_htm_for(
        world,
        player_oid,
        format!("{}data/html/mods/AutoPlay/{file}", world.data.root),
    )
    .unwrap_or_else(|| format!("<html><body>{token}</body></html>"))
    .replace(token, &body);
    send_to_client(
        world,
        client_id,
        network::server_packets::npc_html_message(0, &html),
    );
}

struct PageRow {
    id: i32,
    icon: String,
    name: String,
    on: bool,
}

fn toggle_in(list: &mut Vec<i32>, id: i32) {
    if let Some(pos) = list.iter().position(|&x| x == id) {
        list.remove(pos);
    } else {
        list.push(id);
    }
}

/// Listed by id. A skill matching a worn item's skill (same id and level) is
/// struck, even a learned one.
fn skill_entries(world: &World, player_oid: i32) -> Vec<Skill> {
    let mut book: Vec<(i32, i32)> = world
        .objects
        .get_component::<SkillBook>(&player_oid)
        .map_or_default(|b| b.0.iter().map(|(id, lv)| (*id, *lv)).collect());
    if let Some(clan) = world
        .objects
        .get_component::<data::model::components::skills::ClanSkills>(&player_oid)
    {
        for (&id, &lv) in &clan.0 {
            if !book.iter().any(|&(b, _)| b == id) {
                book.push((id, lv));
            }
        }
    }
    let worn: Vec<(i32, i32)> = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&player_oid)
        .map_or_default(|inv| {
            inv.equipped_items()
                .into_iter()
                .filter_map(|it| world.data.item_data.get(it.item_id))
                .flat_map(|t| {
                    t.item_skills
                        .iter()
                        .copied()
                        .chain(t.typed_skills.iter().map(|s| (s.skill_id, s.level)))
                        .collect::<Vec<_>>()
                })
                .collect()
        });
    book.sort_unstable();
    book.retain(|(id, _)| !SIEGE_SKILLS.contains(id));
    for summon in crate::game_loop::servitor::summons_of(world, player_oid) {
        let Some(t) = crate::game_loop::npc::npc_template(world, summon) else {
            continue;
        };
        for entry in t
            .skill_list
            .iter()
            .copied()
            .chain(world.data.pet_skills.known_skills(t.id))
        {
            if !book.contains(&entry) {
                book.push(entry);
            }
        }
    }
    book.into_iter()
        .filter(|entry| !worn.contains(entry))
        .filter(|(id, _)| !world.cfg.auto_play.disabled_skills.contains(id))
        .filter_map(|(id, lv)| world.data.skill_data.get(id, lv))
        .filter(|sk| !is_passive(sk) && !is_toggle(sk))
        .cloned()
        .collect()
}

fn item_entries(world: &World, player_oid: i32, potions: bool) -> Vec<i32> {
    let mut out = Vec::new();
    let Some(inv) = world.comp_opt::<Inventory>(player_oid) else {
        return out;
    };
    for item_id in inv.items().iter().map(|i| i.item_id) {
        if out.contains(&item_id) || world.cfg.auto_play.disabled_items.contains(&item_id) {
            continue;
        }
        let Some(t) = world.data.item_data.get(item_id) else {
            continue;
        };
        if t.kind != data::item_data::kinds::ItemKind::Etc {
            continue;
        }
        let mut skills = t
            .item_skills
            .iter()
            .copied()
            .chain(t.typed_skills.iter().map(|s| (s.skill_id, s.level)));
        let fits = skills.any(|(id, lv)| {
            world.data.skill_data.get(id, lv).is_some_and(|sk| {
                let hp_recover = sk.abnormal_type == "HP_RECOVER";
                if potions {
                    hp_recover
                } else {
                    is_continuous(sk) && !hp_recover
                }
            })
        });
        if fits {
            out.push(item_id);
        }
    }
    out
}

fn item_rows(world: &World, items: &[i32], on: impl Fn(i32) -> bool) -> Vec<PageRow> {
    items
        .iter()
        .map(|&id| PageRow {
            id,
            icon: world.data.item_data.icon(id).to_string(),
            name: item_name(world, id),
            on: on(id),
        })
        .collect()
}

fn page_body(command: &str, empty: &str, rows: &[PageRow], requested: i64) -> String {
    let max = rows.len().div_ceil(PAGE_LIMIT);
    let page = usize::try_from(requested.max(1))
        .unwrap_or(usize::MAX)
        .min(max);
    let start = page.saturating_sub(1) * PAGE_LIMIT;
    let slice = &rows[start.min(rows.len())..(page * PAGE_LIMIT).min(rows.len())];
    if slice.is_empty() {
        return format!("<center><br>{empty}<br></center>");
    }
    let mut sb = String::new();
    for (row, r) in slice.iter().enumerate() {
        sb.push_str(if row % 2 == 0 {
            "<table width=\"295\" bgcolor=\"000000\"><tr>"
        } else {
            "<table width=\"295\"><tr>"
        });
        let (name, zoom) = if r.on {
            (r.name.clone(), "zoomout")
        } else {
            (
                format!("<font color=\"B09878\">{}</font>", r.name),
                "zoomin",
            )
        };
        let _ = write!(
            sb,
            "<td height=40 width=40><img src=\"{}\" width=32 height=32></td><td width=190>{name}</td><td><button value=\" \" action=\"bypass voice .{command} {page} {}\" width=32 height=32 back=\"L2UI_CH3.mapbutton_{zoom}2\" fore=\"L2UI_CH3.mapbutton_{zoom}1\"></td>",
            r.icon, r.id
        );
        sb.push_str("</tr></table><img src=\"L2UI.SquareGray\" width=295 height=1>");
    }
    sb.push_str("<br><img src=\"L2UI.SquareGray\" width=295 height=1><table width=\"100%\" bgcolor=000000><tr>");
    if page > 1 {
        let _ = write!(
            sb,
            "<td align=left width=70><a action=\"bypass voice .{command} {}\"><font color=\"CDB67F\">Previous</font></a></td>",
            page - 1
        );
    } else {
        sb.push_str("<td align=left width=70><font color=\"B09878\">Previous</font></td>");
    }
    let _ = write!(sb, "<td align=center width=100>Page {page} of {max}</td>");
    if page < max {
        let _ = write!(
            sb,
            "<td align=right width=70><a action=\"bypass voice .{command} {}\"><font color=\"CDB67F\">Next</font></a></td>",
            page + 1
        );
    } else {
        sb.push_str("<td align=right width=70><font color=\"B09878\">Next</font></td>");
    }
    sb.push_str("</tr></table><img src=\"L2UI.SquareGray\" width=295 height=1>");
    sb
}

fn is_passive(skill: &Skill) -> bool {
    skill.operate_code == "P"
}

fn is_toggle(skill: &Skill) -> bool {
    matches!(skill.operate_code.as_str(), "T" | "TG" | "AU")
}

fn is_continuous(skill: &Skill) -> bool {
    matches!(
        skill.operate_code.as_str(),
        "A2" | "A3" | "A4" | "A5" | "A6" | "DA2" | "DA4" | "DA5"
    )
}

pub(crate) fn settings(world: &World, player_oid: i32) -> AutoUseSettings {
    world.comp_or_default(player_oid)
}

fn setting_list(
    world: &World,
    player_oid: i32,
    pick: fn(&AutoUseSettings) -> &Vec<i32>,
) -> Vec<i32> {
    world.comp_or(player_oid, Vec::default(), |s: &AutoUseSettings| {
        pick(s).clone()
    })
}

fn store(world: &mut World, player_oid: i32, s: AutoUseSettings) {
    world.objects.add_components(&player_oid, s);
}

fn forget_item(world: &mut World, player_oid: i32, item_id: i32) {
    let mut s = settings(world, player_oid);
    s.supply_items.retain(|&x| x != item_id);
    store(world, player_oid, s);
}

fn forget_skill(world: &mut World, player_oid: i32, skill_id: i32, buff: bool) {
    let mut s = settings(world, player_oid);
    if buff {
        s.buffs.retain(|&x| x != skill_id);
    } else {
        s.skills.retain(|&x| x != skill_id);
    }
    store(world, player_oid, s);
}

fn item_name(world: &World, item_id: i32) -> String {
    world
        .data
        .item_data
        .get(item_id)
        .map_or_else(|| format!("Item {item_id}"), |t| t.name.clone())
}

fn busy_casting(world: &World, player_oid: i32) -> bool {
    world.has::<Casting>(player_oid)
}

fn distance_3d(world: &World, a: i32, b: i32) -> Option<f64> {
    crate::game_loop::space::position::positions_of(world, a, b).map(|(p, q)| p.distance_3d(&q))
}
