use crate::game_loop::helpers::instance_of;
use crate::game_loop::helpers::is_alike_dead;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::helpers::is_playable;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::space::distance::collision_radius;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::space::position::positions_of;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::Player;
use data::model::components::commerce::GroundItem;
use data::model::components::player::AutoPlaySettings;
use data::model::components::space::{Movement, Position};
use data::model::components::stats::Vitals;

use crate::game_loop::combat::target;
use crate::game_loop::helpers::client_for_player;
use crate::game_loop::items::ground_items;
use crate::game_loop::space::position::region_cell_of;

pub(crate) fn tick_period() -> u64 {
    data::model::ticks::ms_to_ticks(700u64)
}
const IDLE_LIMIT: u32 = 10;
const PICKUP_RANGE: f64 = 200.0;
const PICKUP_REACH: f64 = 70.0;
const SHORT_RANGE: f64 = 600.0;
const LONG_RANGE: f64 = 1400.0;
const MAX_Z_DIFF: i32 = 800;

pub(crate) fn handle_voiced(
    world: &mut World,
    client_id: u32,
    player_oid: i32,
    command: &str,
    params: Option<&str>,
) {
    if !world.cfg.auto_play.enabled {
        return;
    }
    if world.cfg.auto_play.premium_only
        && !crate::game_loop::admin::premium::has_premium_status(world, player_oid)
    {
        const TEXT: &str = "This command is only available to premium players.";
        send_to_client(
            world,
            client_id,
            network::server_packets::ex_show_screen_message(TEXT, 2, 5000),
        );
        crate::game_loop::helpers::send_message(world, client_id, TEXT);
        send_to_client(world, client_id, network::server_packets::action_failed());
        return;
    }
    if command != "play" {
        super::use_items::handle_voiced(world, client_id, player_oid, command, params);
        return;
    }
    if let Some(params) = params {
        let lower = params.to_lowercase();
        let parts: Vec<&str> = lower.split(' ').collect();
        match parts[0] {
            "start" => start(world, client_id, player_oid),
            "stop" => {
                stop(world, player_oid);
                super::use_items::reset_skill_order(world, player_oid);
            }
            _ => apply_toggle(world, player_oid, &parts),
        }
    }
    send_panel(world, client_id, player_oid);
}

fn apply_toggle(world: &mut World, player_oid: i32, parts: &[&str]) {
    let Some(&verb) = parts.first() else {
        return;
    };
    let Some(mut s) = settings(world, player_oid) else {
        return;
    };
    match verb {
        "attack" => s.auto_attack = !s.auto_attack,
        "loot" => s.pickup = !s.pickup,
        "respect" => s.respectful_hunting = !s.respectful_hunting,
        "range" => s.short_range = !s.short_range,
        "mode0" => s.next_target_mode = 0,
        "mode1" => s.next_target_mode = 1,
        "mode2" => s.next_target_mode = 2,
        "mode3" => s.next_target_mode = 3,
        "percent" => match parts.get(1) {
            Some(v) if !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()) => {
                s.potion_percent = v.parse::<i32>().map_or(100, |v| v.clamp(0, 100));
            }
            _ => return,
        },
        _ => return,
    }
    store(world, player_oid, s);
}

pub(crate) fn is_auto_playing(world: &World, player_oid: i32) -> bool {
    world.comp_is::<AutoPlaySettings>(player_oid, |s| s.active)
}

fn start(world: &mut World, client_id: u32, player_oid: i32) {
    let Some(mut s) = settings(world, player_oid) else {
        return;
    };
    if s.active {
        return;
    }
    s.active = true;
    store(world, player_oid, s);
    crate::game_loop::combat::spawn_protection::on_action_request(world, client_id, player_oid);
}

pub(crate) fn stop(world: &mut World, player_oid: i32) {
    if !is_auto_playing(world, player_oid) {
        return;
    }
    if let Some(s) = world
        .objects
        .get_component_mut::<AutoPlaySettings>(&player_oid)
    {
        s.active = false;
    }
    let mut summons = crate::game_loop::servitor::servitors_of(world, player_oid);
    summons.extend(crate::game_loop::servitor::pet::pet_of(world, player_oid));
    for summon in summons {
        if let Some(l) = world
            .objects
            .get_component_mut::<data::model::components::summons::ServitorOf>(&summon)
        {
            l.following = true;
        }
    }
    reset_idle(world, player_oid);
    super::use_items::reset_skill_order(world, player_oid);
}

fn send_panel(world: &World, client_id: u32, player_oid: i32) {
    let Some(s) = settings(world, player_oid) else {
        return;
    };
    let checkbox = |on: bool| {
        if on {
            "L2UI.CheckBox_checked"
        } else {
            "L2UI.CheckBox"
        }
    };
    let radio = |on: bool| {
        if on {
            "L2UI_CH3.radiobutton2"
        } else {
            "L2UI_CH3.radiobutton1"
        }
    };
    let cfg = &world.cfg.auto_play;
    let mut html = crate::game_loop::helpers::read_htm_for(
        world,
        player_oid,
        format!("{}data/html/mods/AutoPlay/Main.htm", world.data.root),
    )
    .unwrap_or_else(|| "<html><body>Auto Play</body></html>".to_string());
    html = html
        .replace("%attack%", checkbox(s.auto_attack))
        .replace("%loot%", checkbox(s.pickup))
        .replace("%respect%", checkbox(s.respectful_hunting))
        // Inverted: the box means "long range".
        .replace("%range%", checkbox(!s.short_range))
        .replace("%mode0%", radio(s.next_target_mode == 0))
        .replace("%mode1%", radio(s.next_target_mode == 1))
        .replace("%mode2%", radio(s.next_target_mode == 2))
        .replace("%mode3%", radio(s.next_target_mode == 3))
        .replace("%skill_button%", if cfg.skill { SKILL_BUTTON } else { "" })
        .replace("%item_button%", if cfg.item { ITEM_BUTTON } else { "" })
        .replace(
            "%potion_button%",
            if cfg.potion { POTION_BUTTON } else { "" },
        )
        // After the potion block, which carries its own `%percent%`.
        .replace("%percent%", &s.potion_percent.to_string())
        .replace(
            "%status_button%",
            if s.active { STOP_BUTTON } else { START_BUTTON },
        );
    send_to_client(
        world,
        client_id,
        network::server_packets::npc_html_message(0, &html),
    );
}

const SKILL_BUTTON: &str = "<br><table width=295><tr><td height=31><center><button action=\"bypass voice .playskills\" value=\"Select Skills\" width=240 height=31 back=\"L2UI_CT1.HtmlWnd_DF_Level_Down\" fore=\"L2UI_CT1.HtmlWnd_DF_Level\"></center></td></tr></table>";
const ITEM_BUTTON: &str = "<br><table width=295><tr><td height=31><center><button action=\"bypass voice .playitems\" value=\"Select Supply Items\" width=240 height=31 back=\"L2UI_CT1.OlympiadWnd_DF_BuyEquip_Down\" fore=\"L2UI_CT1.OlympiadWnd_DF_BuyEquip\"></center></td></tr></table>";
const POTION_BUTTON: &str = "<br><table width=295><tr><td height=31><center><button action=\"bypass voice .playpotion\" value=\"Select Healing Potion\" width=240 height=31 back=\"L2UI_CT1.OlympiadWnd_DF_Reward_Down\" fore=\"L2UI_CT1.OlympiadWnd_DF_Reward\"></center></td></tr><tr><td height=31><center><table width=150><tr><td width=120><font color=\"CDB67F\">HP Percent (%percent%)</font></td><td><edit var=\"percentbox\" width=30 height=15></td><td><button value=\"Apply\" action=\"bypass voice .play percent $percentbox\" width=45 height=21 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\"></td></tr></table></center></td></tr></table>";
const STOP_BUTTON: &str = "<table width=295><tr><td height=31><center><table width=295><tr><td height=31><center><button action=\"bypass voice .play stop\" value=\"Stop\" width=240 height=31 back=\"L2UI_CT1.HtmlWnd_DF_Campaign_Down\" fore=\"L2UI_CT1.HtmlWnd_DF_Campaign\"></td></tr></table></center></td></tr></table>";
const START_BUTTON: &str = "<table width=295><tr><td height=31><center><table width=295><tr><td height=31><center><button action=\"bypass voice .play start\" value=\"Start\" width=240 height=31 back=\"L2UI_CT1.HtmlWnd_DF_Campaign_Down\" fore=\"L2UI_CT1.HtmlWnd_DF_Campaign\"></td></tr></table></center></td></tr></table>";

const AUTO_ATTACK_ACTION: i32 = 2;
const VAR_SETTINGS: &str = "AUTO_USE_SETTINGS";
const VAR_ACTIONS: &str = "AUTO_USE_ACTIONS";
const VAR_BUFFS: &str = "AUTO_USE_BUFFS";
const VAR_SKILLS: &str = "AUTO_USE_SKILLS";
const VAR_ITEMS: &str = "AUTO_USE_ITEMS";
const VAR_POTION: &str = "AUTO_USE_POTION";

fn int_list(world: &World, player_oid: i32, key: &str) -> Vec<i32> {
    crate::game_loop::helpers::player_var(world, player_oid, key)
        .map_or_default(|v| v.split(',').filter_map(|e| e.parse().ok()).collect())
}

fn set_int_list(world: &mut World, player_oid: i32, key: &str, list: &[i32]) {
    if list.is_empty() {
        crate::game_loop::helpers::unset_player_var(world, player_oid, key);
    } else {
        let joined: Vec<String> = list.iter().map(i32::to_string).collect();
        crate::game_loop::helpers::set_player_var(world, player_oid, key, joined.join(","));
    }
}

pub(crate) fn on_login(world: &mut World, client_id: u32, player_oid: i32) {
    if !world.cfg.auto_play.enabled {
        return;
    }
    if !world.cfg.auto_play.login_message.is_empty() {
        let packet = network::server_packets::creature_say(
            0,
            data::enums::ChatType::Announcement,
            "AutoPlay",
            &world.cfg.auto_play.login_message,
            None,
        );
        send_to_client(world, client_id, packet.clone());
        if let Some(oid) = world.player_oid(client_id) {
            crate::game_loop::social::chat::snoop::mirror_say(world, oid, &packet);
        }
    }
    let actions = int_list(world, player_oid, VAR_ACTIONS);
    let mut u = super::use_items::settings(world, player_oid);
    for (list, key) in [
        (&mut u.buffs, VAR_BUFFS),
        (&mut u.skills, VAR_SKILLS),
        (&mut u.supply_items, VAR_ITEMS),
    ] {
        for id in int_list(world, player_oid, key) {
            if !list.contains(&id) {
                list.push(id);
            }
        }
    }
    u.potion_item = crate::game_loop::helpers::player_var_int(world, player_oid, VAR_POTION, 0);
    world.objects.add_components(&player_oid, u);

    let Some(mut s) = settings(world, player_oid) else {
        return;
    };
    if actions.contains(&AUTO_ATTACK_ACTION) {
        s.auto_attack = true;
    }
    let list = int_list(world, player_oid, VAR_SETTINGS);
    if list.len() < 7 {
        store(world, player_oid, s);
        return;
    }
    s.options = list[0];
    s.potion_percent = list[5];
    s.pickup = list[2] == 1;
    s.next_target_mode = list[3];
    s.short_range = list[4] == 1;
    s.respectful_hunting = list[6] == 1;
    let resume = world.cfg.auto_play.resume && list[1] == 1;
    store(world, player_oid, s);
    if resume {
        start(world, client_id, player_oid);
    }
}

pub(crate) fn on_logout(world: &mut World, player_oid: i32) {
    if !world.cfg.auto_play.enabled {
        return;
    }
    let s = settings(world, player_oid).unwrap_or_default();
    let u = super::use_items::settings(world, player_oid);
    let actions: Vec<i32> = if s.auto_attack {
        vec![AUTO_ATTACK_ACTION]
    } else {
        Vec::new()
    };
    set_int_list(world, player_oid, VAR_ACTIONS, &actions);
    set_int_list(world, player_oid, VAR_BUFFS, &u.buffs);
    set_int_list(world, player_oid, VAR_SKILLS, &u.skills);
    set_int_list(world, player_oid, VAR_ITEMS, &u.supply_items);
    if u.potion_item < 1 {
        crate::game_loop::helpers::unset_player_var(world, player_oid, VAR_POTION);
    } else {
        crate::game_loop::helpers::set_player_var_int(world, player_oid, VAR_POTION, u.potion_item);
    }
    let list = [
        s.options,
        i32::from(s.active),
        i32::from(s.pickup),
        s.next_target_mode,
        i32::from(s.short_range),
        s.potion_percent,
        i32::from(s.respectful_hunting),
    ];
    set_int_list(world, player_oid, VAR_SETTINGS, &list);
}

pub(crate) fn tick(world: &mut World) {
    let active: Vec<i32> = world
        .in_game_player_oids()
        .filter(|oid| is_auto_playing(world, *oid))
        .collect();
    if !world.cfg.auto_play.enabled {
        for player_oid in active {
            stop(world, player_oid);
        }
        return;
    }
    for player_oid in active {
        run_for_player(world, player_oid);
    }
}

fn run_for_player(world: &mut World, player_oid: i32) {
    let busy = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.sitting)
        || world
            .objects
            .has_component::<data::model::components::combat::Casting>(&player_oid)
        || matches!(
            world
                .objects
                .get_component::<data::model::components::combat::QueuedAction>(&player_oid),
            Some(data::model::components::combat::QueuedAction::Skill { .. })
        );
    if busy {
        return;
    }
    let Some(s) = settings(world, player_oid) else {
        return;
    };

    if let Some(target) = target::current(world, player_oid).filter(|&t| is_creature(world, t)) {
        if is_alike_dead(world, target)
            || !mode_allows(world, player_oid, target, s.next_target_mode)
        {
            if try_sweep(world, player_oid, target) {
                return;
            }
            act(world, player_oid, Act::Target(None));
        } else if target::current(world, target).is_none_or(|t| t == player_oid) {
            engage(world, player_oid, target, &s);
            return;
        }
    }
    reset_idle(world, player_oid);

    if s.pickup
        && crate::game_loop::items::premium_items::inventory_under_90(world, player_oid)
        && try_pickup(world, player_oid)
    {
        return;
    }
    if let Some(found) = find_target(world, player_oid, &s) {
        act(world, player_oid, Act::Target(Some(found)));
        if s.auto_attack {
            act(world, player_oid, Act::Attack(found));
        }
    }
}

/// Only servitors, not the pet. The caller has already checked that the player
/// sees the target.
fn assist_with_servitors(world: &mut World, player_oid: i32, target: i32) {
    if !target::attackable::is_auto_attackable(world, player_oid, target) {
        return;
    }
    for summon in crate::game_loop::servitor::servitors_of(world, player_oid) {
        let busy = is_moving(world, summon)
            || is_alike_dead(world, summon)
            || crate::game_loop::skills::abnormal::is_blocked_from_actions(world, summon)
            || world
                .objects
                .get_component::<data::model::npc::NpcAi>(&summon)
                .is_some_and(|ai| ai.intention == data::model::npc::NpcIntention::Attack)
            || world
                .objects
                .has_component::<data::model::components::summons::SummonCastOrder>(&summon);
        if !busy {
            crate::game_loop::servitor::summon_attack(world, summon, target);
        }
    }
}

fn try_sweep(world: &mut World, player_oid: i32, target: i32) -> bool {
    const SPOIL: i32 = 254;
    const SWEEPER: i32 = 42;
    let Some(npc) = world
        .objects
        .get_component::<data::model::npc::Npc>(&target)
    else {
        return false;
    };
    let spoiler = npc.spoiler_object_id;
    let monster = npc
        .template(&world.data)
        .is_some_and(data::npc_data::NpcTemplate::is_monster);
    if !monster
        || !is_dead(world, target)
        || !super::use_items::settings(world, player_oid)
            .skills
            .contains(&SPOIL)
    {
        return false;
    }
    let knows_sweeper = world
        .objects
        .get_component::<data::model::components::skills::SkillBook>(&player_oid)
        .is_some_and(|b| b.0.contains_key(&SWEEPER));
    if !knows_sweeper
        || (spoiler != player_oid
            && !crate::game_loop::party::command_channel::is_in_looter_party(
                world, player_oid, spoiler,
            ))
    {
        return false;
    }
    let Some((p, t)) = positions_of(world, player_oid, target) else {
        return false;
    };
    if p.distance_2d(&t) > 40.0 {
        if !is_moving(world, player_oid) {
            move_to(world, player_oid, p, (t.x, t.y, t.z));
        }
        return true;
    }
    if let Some(cid) = client_for_player(world, player_oid) {
        crate::game_loop::skills::cast::use_magic_on(
            world,
            cid,
            player_oid,
            SWEEPER,
            false,
            false,
            Some(target),
        );
    }
    true
}

fn engage(world: &mut World, player_oid: i32, target: i32, s: &AutoPlaySettings) {
    let Some((p, t)) = positions_of(world, player_oid, target) else {
        return;
    };
    if !crate::game_loop::space::position::can_see_object(world, player_oid, &p, target, &t) {
        act(world, player_oid, Act::Target(None));
        return;
    }
    assist_with_servitors(world, player_oid, target);
    if !s.auto_attack {
        return;
    }
    let attacking = crate::game_loop::combat::is_mid_swing(world, player_oid);
    let casting = world.has::<data::model::components::combat::Casting>(player_oid);
    let disabled = is_alike_dead(world, player_oid)
        || crate::game_loop::skills::abnormal::is_blocked_from_actions(world, player_oid);
    if attacking || casting || is_moving(world, player_oid) || disabled {
        return;
    }
    let intends_attack = crate::game_loop::combat::intends_attack(world, player_oid);
    if !intends_attack {
        if target::attackable::is_auto_attackable(world, player_oid, target) {
            act(world, player_oid, Act::Attack(target));
        }
        return;
    }
    if target_in_combat(world, target) {
        return;
    }
    let Some(weapon) = crate::game_loop::combat::ranged::equipped_weapon_type(world, player_oid)
    else {
        return;
    };
    let idle = world.auto_play_idle.get(&player_oid).copied().unwrap_or(0);
    if idle > IDLE_LIMIT {
        world.auto_play_idle.remove(&player_oid);
        nudge(
            world,
            player_oid,
            target,
            crate::game_loop::combat::ranged::is_ranged(weapon),
        );
    } else {
        world.auto_play_idle.insert(player_oid, idle + 1);
    }
}

fn target_in_combat(world: &World, target: i32) -> bool {
    crate::game_loop::npc::bosses::common::in_combat(world, target)
        || world
            .objects
            .get_component::<data::model::components::combat::AttackState>(&target)
            .is_some_and(|a| a.stance_until_tick > world.tick)
}

/// A ranged player steps one collision diameter toward the target; a melee
/// player walks that far past it, to get through whatever it is stuck on.
fn nudge(world: &mut World, player_oid: i32, target: i32, ranged: bool) {
    let Some((p, t)) = positions_of(world, player_oid, target) else {
        return;
    };
    let distance = if ranged {
        collision_radius(world, player_oid)
    } else {
        collision_radius(world, player_oid) + collision_radius(world, target)
    } * 2.0;
    let angle = (f64::from(t.y) - f64::from(p.y)).atan2(f64::from(t.x) - f64::from(p.x));
    let (x1, y1) = (
        (angle.cos() * distance).to_i32(),
        (angle.sin() * distance).to_i32(),
    );
    let dest = if ranged {
        (p.x + x1, p.y + y1, p.z)
    } else {
        (t.x + x1, t.y + y1, p.z)
    };
    move_to(world, player_oid, p, dest);
}

fn move_to(world: &mut World, player_oid: i32, from: Position, dest: (i32, i32, i32)) {
    if let Some(cid) = client_for_player(world, player_oid) {
        world
            .objects
            .add_components(&player_oid, data::model::components::combat::MoveToIntent);
        crate::game_loop::space::position::move_to::start_move(
            world, cid, player_oid, from, dest, None,
        );
    }
}

fn try_pickup(world: &mut World, player_oid: i32) -> bool {
    let (Some(pos), Some(region)) = (
        maybe_position(world, player_oid),
        region_cell_of(world, player_oid),
    ) else {
        return false;
    };
    let ignored = &world.cfg.auto_play.ignored_pickup_items;
    let geo = world.geo_of(player_oid);
    let candidates: Vec<(i32, Position, i32)> = world
        .ground_items_visible_from(region)
        .into_iter()
        .filter_map(|oid| {
            let g = world.objects.get_component::<GroundItem>(&oid)?;
            if instance_of(world, oid) != instance_of(world, player_oid) {
                return None;
            }
            if ignored.contains(&g.item_id) {
                return None;
            }
            let p = world.objects.get_component::<Position>(&oid)?;
            if !geo.can_move_to_target(pos.x, pos.y, pos.z, p.x, p.y, p.z) {
                return None;
            }
            Some((oid, *p, g.owner_id))
        })
        .collect();
    for (item_oid, ipos, owner_id) in candidates {
        let d = pos.distance_2d(&ipos);
        if d > PICKUP_RANGE {
            continue;
        }
        if owner_id != 0 && owner_id != player_oid {
            continue;
        }
        if d > PICKUP_REACH {
            if !is_moving(world, player_oid) {
                move_to(world, player_oid, pos, (ipos.x, ipos.y, ipos.z));
            }
            return true;
        }
        if let Some(cid) = client_for_player(world, player_oid) {
            ground_items::pickup_ground_item(world, cid, player_oid, item_oid);
        }
        return true;
    }
    false
}

fn find_target(world: &mut World, player_oid: i32, s: &AutoPlaySettings) -> Option<i32> {
    if world.cfg.auto_play.assist_leader
        && let Some(leader) = assisted_leader(world, player_oid)
    {
        return match leader_target(world, player_oid, leader) {
            LeaderAssist::Target(target) => Some(target),
            LeaderAssist::Follow => {
                follow_leader(world, player_oid, leader);
                None
            }
            LeaderAssist::OutOfRange => None,
        };
    }
    let pos = maybe_position(world, player_oid)?;
    let region = region_cell_of(world, player_oid)?;
    // Characters mode ignores the short-range setting.
    let range = if s.short_range && s.next_target_mode != 2 {
        SHORT_RANGE
    } else {
        LONG_RANGE
    };
    let geo = world.geo_of(player_oid);
    let mut best: Option<(i32, f64)> = None;
    let candidates = world.npcs_visible_from(region).into_iter().chain(
        world
            .players_visible_from(region)
            .filter(|&o| o != player_oid),
    );
    for other in candidates {
        let Some(opos) = maybe_position(world, other) else {
            continue;
        };
        if pos.distance_2d(&opos) > range || is_alike_dead(world, other) {
            continue;
        }
        if s.respectful_hunting
            && !is_playable(world, other)
            && target::current(world, other).is_some_and(|t| {
                t != player_oid
                    && crate::game_loop::servitor::owner_of(world, t) != Some(player_oid)
            })
        {
            continue;
        }
        if !mode_allows(world, player_oid, other, s.next_target_mode) {
            continue;
        }
        if (pos.z - opos.z).abs() >= MAX_Z_DIFF
            || !crate::game_loop::space::position::can_see_object(
                world, player_oid, &pos, other, &opos,
            )
            || !geo.can_move_to_target(pos.x, pos.y, pos.z, opos.x, opos.y, opos.z)
        {
            continue;
        }
        let d = pos.distance_2d(&opos);
        if best.is_none_or(|(_, bd)| d < bd) {
            best = Some((other, d));
        }
    }
    best.map(|(oid, _)| oid)
}

fn assisted_leader(world: &World, player_oid: i32) -> Option<i32> {
    let party_id = crate::game_loop::party::command_channel::party_id_of(world, player_oid)?;
    let leader = world.parties.get(&party_id)?.leader();
    (leader != player_oid && !is_dead(world, leader)).then_some(leader)
}

enum LeaderAssist {
    Target(i32),
    Follow,
    OutOfRange,
}

fn leader_target(world: &World, player_oid: i32, leader: i32) -> LeaderAssist {
    let Some((p, l)) = positions_of(world, player_oid, leader) else {
        return LeaderAssist::OutOfRange;
    };
    if p.distance_3d(&l) >= f64::from(world.cfg.character.alt_party_range * 2) {
        return LeaderAssist::OutOfRange;
    }
    let Some(target) = target::current(world, leader) else {
        return LeaderAssist::Follow;
    };
    let attackable = crate::game_loop::npc::npc_template(world, target)
        .is_some_and(data::npc_data::NpcTemplate::is_attackable_class);
    let outsider = world.objects.has_component::<Player>(&target)
        && !crate::game_loop::party::command_channel::party_id_of(world, target).is_some_and(
            |id| {
                Some(id) == crate::game_loop::party::command_channel::party_id_of(world, player_oid)
            },
        );
    if attackable || (is_playable(world, target) && outsider) {
        LeaderAssist::Target(target)
    } else {
        LeaderAssist::Follow
    }
}

fn follow_leader(world: &mut World, player_oid: i32, leader: i32) {
    let following = matches!(
        world
            .objects
            .get_component::<data::model::components::combat::Intent>(&player_oid),
        Some(data::model::components::combat::Intent(
            data::model::PlayerIntent::Follow { .. }
        ))
    );
    let disabled = is_alike_dead(world, player_oid)
        || crate::game_loop::skills::abnormal::is_physical_attack_muted(world, player_oid)
        || crate::game_loop::skills::abnormal::is_blocked_from_actions(world, player_oid);
    if !following && !disabled {
        crate::game_loop::combat::start_follow_intent(world, player_oid, leader);
    }
}

/// Never an untargetable creature, nor an invulnerable or name-hidden NPC.
/// Modes: 1 = attackable monsters (no raids), 2 = attackable playables, 3 =
/// non-monster NPCs outside a peace zone, 0 = any NPC outside a peace zone or
/// an attackable playable.
fn mode_allows(world: &World, player_oid: i32, other: i32, mode: i32) -> bool {
    if !target::is_targetable(world, other) {
        return false;
    }
    let template = crate::game_loop::npc::npc_template(world, other);
    if let Some(t) = template
        && (npc_is_invul(world, other, t) || !t.show_name)
    {
        return false;
    }
    let is_npc = template.is_some();
    let is_monster = template.is_some_and(data::npc_data::NpcTemplate::is_monster);
    let in_peace = || {
        crate::game_loop::space::zones::has_zone_flag(
            world,
            other,
            data::zone_data::ZoneKind::Peace,
        )
    };
    let attackable = || target::attackable::is_auto_attackable(world, player_oid, other);
    match mode {
        1 => {
            is_monster
                && !template.is_some_and(data::npc_data::NpcTemplate::is_raid)
                && attackable()
        }
        2 => is_playable(world, other) && attackable(),
        3 => is_npc && !is_monster && !in_peace(),
        _ => (is_npc && !in_peace()) || (is_playable(world, other) && attackable()),
    }
}

/// Besides the GM flag, plain NPC types are invulnerable by default; only
/// attackable, folk, tower, trap, effect point, siege flag, decoy and door
/// types are not.
fn npc_is_invul(world: &World, oid: i32, t: &data::npc_data::NpcTemplate) -> bool {
    crate::game_loop::combat::damage_message::is_invul(world, oid)
        || matches!(
            t.type_name.as_str(),
            "Npc"
                | "Artefact"
                | "BroadcastingTower"
                | "CommissionManager"
                | "FlyTerrainObject"
                | "RaceManager"
                | "SchemeBuffer"
                | "TerrainObject"
        )
}

fn is_creature(world: &World, oid: i32) -> bool {
    world.has::<Vitals>(oid)
}

fn is_moving(world: &World, oid: i32) -> bool {
    world.has::<Movement>(oid)
}

#[derive(Clone, Copy)]
enum Act {
    Target(Option<i32>),
    Attack(i32),
}

fn act(world: &mut World, player_oid: i32, act: Act) {
    use crate::game_loop::combat;
    let Some(cid) = client_for_player(world, player_oid) else {
        return;
    };
    match act {
        Act::Target(target) => combat::target::set_target(world, cid, player_oid, target),
        Act::Attack(target) => combat::start_attack_intent(world, cid, player_oid, target),
    }
}

fn reset_idle(world: &mut World, player_oid: i32) {
    world.auto_play_idle.remove(&player_oid);
}

pub(crate) fn settings(world: &World, player_oid: i32) -> Option<AutoPlaySettings> {
    world
        .objects
        .get_component::<AutoPlaySettings>(&player_oid)
        .copied()
        .or(Some(AutoPlaySettings::default()))
}

fn store(world: &mut World, player_oid: i32, s: AutoPlaySettings) {
    world.objects.add_components(&player_oid, s);
}

pub(crate) fn remove(world: &mut World, player_oid: i32) {
    world.auto_play_idle.remove(&player_oid);
}
