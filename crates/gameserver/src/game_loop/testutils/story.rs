//! Quests and raids with one player at one spot. Imported by name: its
//! helpers know who the player is.

use super::*;
use commons::number::ToNumber;
use data::model::command_channel::CommandChannel;
use data::model::components::social::Quests;

const SIZRAK: i32 = 33_669;

pub(crate) const PLAYER: i32 = 7401;

pub(crate) const SPOT: (i32, i32, i32) = (-114_500, 255_000, -1440);

/// An NPC next to the player.
pub(crate) fn npc_here(world: &mut World, npc_id: i32) -> i32 {
    game_loop::npc::spawn::spawn_npc_at(world, npc_id, SPOT.0 + 50, SPOT.1, SPOT.2, 0)
        .expect("spawned")
}

pub(crate) fn ti_world(level: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, rx) = dist_player(PLAYER, SPOT);
    set_level(&mut world, PLAYER, level);
    (world, rx)
}

/// The player at `level`, of `race` and `class`, having spoken to `npc_id`
/// next to them.
pub(crate) fn at_folk(
    npc_id: i32,
    level: i32,
    race: i32,
    class: i32,
) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, rx) = ti_world(level);
    set_level_race_class(&mut world, PLAYER, level, race, class);
    let npc = npc_here(&mut world, npc_id);
    world.objects.add_components(&PLAYER, LastFolkNpc(npc));
    (world, rx, npc)
}

/// Kill `npc_id` next to the player.
pub(crate) fn kill(world: &mut World, npc_id: i32) {
    let mob = npc_here(world, npc_id);
    game_loop::npc::death::npc_do_die(world, mob, PLAYER);
}

pub(crate) fn complete(world: &mut World, quest: &str) {
    let qs = world.comp_mut::<model::components::social::Quests>(PLAYER);
    qs.0.entry(quest.to_string()).or_default().state = model::quest::state::COMPLETED;
}

pub(crate) fn give_quest(world: &mut World, player: i32, quest: &str, cond: &str) {
    let mut quests = Quests::default();
    let qs = quests.0.entry(quest.to_string()).or_default();
    qs.state = model::quest::state::STARTED;
    qs.vars.insert("cond".into(), cond.into());
    world.objects.add_components(&player, quests);
}

/// The player's blow that leaves `ratio` of the HP.
pub(crate) fn strike(world: &mut World, npc: i32, ratio: f64) {
    let vitals = world.vitals_mut(npc);
    vitals.cur_hp = f64::from(vitals.max_hp) * ratio;
    combat::npc_receive_damage(world, npc, PLAYER, 1.0, combat::DamageHit::SKILL);
}

/// Two parties of seven, the least the extreme temple takes.
pub(crate) const RAID: [i32; 14] = [
    PLAYER, 7_901, 7_902, 7_903, 7_904, 7_905, 7_906, 7_911, 7_912, 7_913, 7_914, 7_915, 7_916,
    7_917,
];

/// A command channel of fourteen before Sizrak, none of whom can be hurt.
pub(crate) fn raid() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, rx) = ti_world(97);
    world.cfg.general.instance_finish_time_min = 5;
    let p = game_loop::space::position::pos_of(&world, PLAYER).unwrap();
    for (i, &mate) in RAID.iter().enumerate().skip(1) {
        let _rx = ingame_player(&mut world, i.to_u32() + 1, mate, p.0, p.1, p.2);
        set_level(&mut world, mate, 97);
    }
    for member in RAID {
        make_undying(&mut world, member);
    }
    make_party(&mut world, &RAID[..7], LootRule::FindersKeepers);
    make_party(&mut world, &RAID[7..], LootRule::FindersKeepers);
    let party =
        |world: &World, of: i32| game_loop::party::command_channel::party_id_of(world, of).unwrap();
    let mut channel = CommandChannel::new(PLAYER, party(&world, PLAYER), 97);
    channel.parties.push(party(&world, RAID[7]));
    world.command_channels.insert(1, channel);
    let sizrak = npc_here(&mut world, SIZRAK);
    (world, rx, sizrak)
}

/// A [`raid`] at `level` before `npc_id`, who takes it to the grand boss
/// `boss`; `limits` says how many it must be.
pub(crate) fn raid_before(
    npc_id: i32,
    boss: i32,
    level: i32,
    limits: impl FnOnce(&mut data::config::grand_boss::GrandBossConfig),
) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, rx, _) = raid();
    world.grand_bosses.insert(boss, test_grand_boss(boss));
    limits(&mut world.cfg.grand_boss);
    for member in RAID {
        set_level(&mut world, member, level);
    }
    let npc = npc_here(&mut world, npc_id);
    (world, rx, npc)
}

pub(crate) fn appear(world: &mut World) {
    for client in 1..=RAID.len().to_u32() {
        game_loop::death::handle_appearing(world, client);
    }
}

/// The boss's casts over `seconds`, the raid keeping `off` from him, or
/// standing where it is.
pub(crate) fn casts(world: &mut World, boss: i32, off: Option<i32>, seconds: u64) -> Vec<i32> {
    let mut seen = Vec::new();
    // One begun before does not count.
    let mut casting = casting_skill(world, boss);
    for _ in 0..seconds * 10 {
        if let Some(off) = off {
            let (x, y, z) = game_loop::space::position::pos_of(world, boss).unwrap();
            for member in RAID {
                game_loop::space::position::set_position(world, member, (x + off, y, z));
            }
        }
        advance_world(world, 1);
        let now = casting_skill(world, boss);
        if now != casting {
            seen.extend(now);
            casting = now;
        }
    }
    seen
}

pub(crate) fn open_chat(world: &mut World, npc: i32) {
    handle_request_bypass_to_server(world, 1, &bypass_body(&format!("npc_{npc}_Chat 0")));
}

/// The `talk_page` `quest` answers a talk with.
pub(crate) fn talk_page(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    npc: i32,
    quest: &str,
) -> String {
    page_after(world, rx, |w| talk(w, npc, quest))
}

/// The page `act` is answered with, whatever was sent before it.
pub(crate) fn page_after(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    act: impl FnOnce(&mut World),
) -> String {
    let seen = seen_after(world, rx, act);
    seen.iter()
        .find_map(|p| decode_any_html(p))
        .unwrap_or_default()
}

pub(crate) fn guild_points(world: &World) -> i32 {
    game_loop::helpers::player_var_int(world, PLAYER, "ADVENTURE_GUILD", 0)
}

/// A new NPC wherever the player now stands.
pub(crate) fn beside(world: &mut World, npc_id: i32) -> i32 {
    let (x, y, z) = at(world, PLAYER);
    game_loop::npc::spawn::spawn_npc_at(world, npc_id, x + 30, y, z, 0).expect("spawned")
}

pub(crate) fn warp_to_npc(world: &mut World, npc: i32) {
    let (x, y, z) = at(world, npc);
    game_loop::death::teleport_player(world, PLAYER, x + 30, y, z);
    game_loop::death::handle_appearing(world, 1);
}

/// The live NPCs of `npc_id` in the player's instance.
pub(crate) fn inner(world: &World, npc_id: i32) -> Vec<i32> {
    let Some(instance) = world.instances.get(inside(world)) else {
        return Vec::new();
    };
    let mut npcs: Vec<i32> = instance
        .npcs
        .iter()
        .copied()
        .filter(|&o| {
            game_loop::npc::npc_id_of(world, o) == Some(npc_id)
                && world
                    .objects
                    .get_component::<Vitals>(&o)
                    .is_some_and(|v| !v.dead)
        })
        .collect();
    npcs.sort_unstable();
    npcs
}

/// The player's instance, 0 outside.
pub(crate) fn inside(world: &World) -> i32 {
    game_loop::helpers::instance_of(world, PLAYER)
}

pub(crate) const MATE: i32 = 7402;

/// A party mate holding `quest` at `cond`, standing `offset` from the player.
pub(crate) fn mate_on(world: &mut World, quest: &str, cond: i32, offset: i32) {
    let p = world.position(PLAYER);
    let (x, y, z) = (p.x + offset, p.y, p.z);
    let _rx = ingame_player(world, 2, MATE, x, y, z);
    set_level(world, MATE, 85);
    let mut quests = Quests::default();
    let qs = quests.0.entry(quest.to_string()).or_default();
    qs.state = model::quest::state::STARTED;
    qs.vars.insert("cond".into(), cond.to_string());
    world.objects.add_components(&MATE, quests);
    put_in_party(world, PLAYER, MATE);
}

pub(crate) fn new_day(world: &mut World, quest: &str) {
    world
        .comp_mut::<Quests>(PLAYER)
        .0
        .get_mut(quest)
        .unwrap()
        .vars
        .insert(model::quest::RESTART_VAR.into(), "0".into());
}

/// A quest state left CREATED, as by an earlier talk while eligible: the
/// start button then reaches the script's own checks.
pub(crate) fn created(world: &mut World, quest: &str) {
    let qs = world.comp_mut::<model::components::social::Quests>(PLAYER);
    qs.0.entry(quest.to_string()).or_default().state = model::quest::state::CREATED;
}

/// Kills `npc_id` until the quest leaves `cond` (the drops are rolled).
pub(crate) fn kill_until(world: &mut World, quest: &str, npc_id: i32, cond: i32) {
    for _ in 0..2000 {
        if quest_cond(world, PLAYER, quest) != Some(cond) {
            return;
        }
        kill(world, npc_id);
    }
    panic!("{quest} stuck at cond {cond}");
}

/// A kill where every roll comes out as `roll`.
pub(crate) fn kill_rolling(world: &mut World, npc_id: i32, roll: i32) {
    let mob = npc_here(world, npc_id);
    world.force_rolls([roll; 200]);
    game_loop::npc::death::npc_do_die(world, mob, PLAYER);
    world.clear_forced_rolls();
}

pub(crate) fn letter(world: &mut World, id: i32) {
    crate::game_loop::quests::dispatch::notify_tutorial_mark(world, 1, PLAYER, id);
    crate::game_loop::quests::dispatch::handle_tutorial_bypass(
        world,
        1,
        &format!("Q{id}_teleport"),
        true,
    );
}

/// The player's class takes the letter `(id, quest)`, which leaves its quest at
/// cond 2, and not `other`, which is for another class.
#[track_caller]
pub(crate) fn assert_letter_is_for_the_class(
    world: &mut World,
    (id, quest): (i32, &str),
    other: (i32, &str),
) {
    letter(world, other.0);
    let refused = quest_cond(world, PLAYER, other.1);
    assert_eq!(refused, None, "the other class's letter");
    letter(world, id);
    assert_eq!(quest_cond(world, PLAYER, quest), Some(2));
}

/// [`ti_world`] with the player shielded by `shield`, [`make_invul`] or
/// [`make_undying`].
fn shielded_world(
    level: i32,
    shield: fn(&mut World, i32),
) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, rx) = ti_world(level);
    shield(&mut world, PLAYER);
    game_loop::quests::handle_creature_see_sweep(&mut world);
    (world, rx)
}

pub(crate) fn unhurt_world(level: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    shielded_world(level, make_invul)
}

/// [`unhurt_world`] whose NPCs look about them and whose instances last 5
/// minutes once finished.
pub(crate) fn hardy(level: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, rx) = unhurt_world(level);
    world.cfg.general.instance_finish_time_min = 5;
    // The sweep that boot starts; it goes on by itself.
    game_loop::quests::handle_creature_see_sweep(&mut world);
    (world, rx)
}

/// A player who only cannot die, so that monsters go on hating him.
pub(crate) fn undying_world(level: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    shielded_world(level, make_undying)
}

/// The player kills each of `npcs`.
pub(crate) fn slay_all(world: &mut World, npcs: &[i32]) {
    for &npc in npcs {
        slay(world, PLAYER, npc);
    }
}

pub(crate) fn stand_at(world: &mut World, npc: i32) {
    let (x, y, z) = crate::game_loop::space::position::pos_of(world, npc).unwrap();
    let me = world.position_mut(PLAYER);
    (me.x, me.y, me.z) = (x, y, z);
}
