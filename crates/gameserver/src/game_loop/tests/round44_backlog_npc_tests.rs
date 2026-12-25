//! Round 44 backlog, "npc" slice: the NPC tail found with the fake players —
//! `Guard.isAutoAttackable` for a monster, `CreatureAI.onActionDeath`'s walk,
//! `callSkill`'s per-target consequences for player casters only,
//! `AnnouncePkPvP`, `Guard.onAction`'s fake first-click attack — and the fake
//! players' loot (`FakePlayerCanDropItems` / `FakePlayerCanPickup`)
//! (`docs/salvation/parity-audit-2026-12-24-round44-backlog-npc.md`).
//! Deterministic: the one drop roll runs on a seeded RNG.

use super::*;
use crate::data::NpcData;
use crate::game_loop::npc::fake_player;
use crate::model::components::commerce::GroundItem;

const ME: i32 = 3001;
/// `custom/fpc_combat.xml`'s Siegfield (type Monster, aggressive).
const SIEGFIELD: i32 = 81_001;
/// `custom/fpc_passive.xml`'s Evi, re-typed `Guard` under a new id.
const EVI: i32 = 80_000;
const FAKE_GUARD_ID: i32 = 81_950;
const FPC: i32 = NPC_OID + 4_400;
const FAKE_GUARD: i32 = NPC_OID + 4_401;
const MOB_ID: i32 = 990_441;
const MOB: i32 = NPC_OID + 4_410;
const GUARD_ID: i32 = 990_442;
const GUARD: i32 = NPC_OID + 4_411;
const TOTEM_ID: i32 = 990_443;
const TOTEM: i32 = NPC_OID + 4_412;
const FOLK_ID: i32 = 990_444;
const FOLK: i32 = NPC_OID + 4_413;
/// A stackable etc item for the drop list.
const LOOT: i32 = 990_445;

/// The fake-player system on with Siegfield 100 from the player, a fake
/// player typed `Guard` 50 off, a monster, a town guard.
fn npc_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.cfg.custom_misc.fake_players_enabled = true;
    world
        .data
        .npc_data
        .insert_fake_player_for_test(NpcData::shipped_fake_template_for_test(SIEGFIELD));
    let mut guard = NpcData::shipped_fake_template_for_test(EVI);
    guard.id = FAKE_GUARD_ID;
    guard.display_id = FAKE_GUARD_ID;
    guard.type_name = "Guard".into();
    guard.name = "Fake Guard".into();
    world.data.npc_data.insert_fake_player_for_test(guard);
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    add_test_npc(&mut world, FPC, SIEGFIELD, "Monster", 94, 100, 0, 0);
    add_test_npc(&mut world, FAKE_GUARD, FAKE_GUARD_ID, "Guard", 94, 50, 0, 0);
    register_npc(&mut world, MOB_ID, "Monster", 99);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 99, 200, 0, 0);
    register_npc(&mut world, GUARD_ID, "Guard", 80);
    add_test_npc(&mut world, GUARD, GUARD_ID, "Guard", 80, 0, 200, 0);
    drain(&mut rx);
    (world, rx)
}

fn running(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<Speeds>(&oid)
        .is_some_and(|s| s.running)
}

fn set_running(world: &mut World, oid: i32) {
    world
        .objects
        .get_component_mut::<Speeds>(&oid)
        .unwrap()
        .running = true;
}

/// `Guard.isAutoAttackable`: `attacker.isMonster() && !attacker.isFakePlayer()`
/// opens a guard to a monster; a player and a fake monster still find it
/// closed.
#[test]
fn a_guard_is_open_to_a_monster() {
    let (world, _rx) = npc_world();
    use crate::game_loop::combat::target::is_auto_attackable;
    assert!(is_auto_attackable(&world, MOB, GUARD), "a monster may");
    assert!(!is_auto_attackable(&world, ME, GUARD), "a player may not");
    assert!(
        !is_auto_attackable(&world, FPC, GUARD),
        "a fake player of a monster type may not"
    );
}

/// `CreatureAI.onActionDeath`: `if (!isPlayable() && !isFakePlayer())
/// setWalking()` — a monster that died running walks; a fake player keeps
/// running.
#[test]
fn a_dying_npc_walks_unless_a_fake_player() {
    let (mut world, mut rx) = npc_world();
    set_running(&mut world, MOB);
    set_running(&mut world, FPC);
    game_loop::npc::npc_do_die(&mut world, MOB, ME);
    assert!(!running(&world, MOB), "the corpse walks");
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p.as_slice() == server_packets::change_move_type(MOB, false).as_slice()),
        "ChangeMoveType to the viewer"
    );
    game_loop::npc::npc_do_die(&mut world, FPC, ME);
    assert!(running(&world, FPC), "a fake player's corpse keeps running");
}

/// `callSkill`'s `caster.asPlayer() != null`: a player, and a symbol totem a
/// player summoned, carry the per-target consequences; a monster, a totem a
/// monster summoned and a quest-summoned Folk (no `asPlayer`) do not.
#[test]
fn only_a_player_caster_carries_the_skill_consequences() {
    let (mut world, _rx) = npc_world();
    register_npc(&mut world, TOTEM_ID, "EffectPoint", 80);
    add_test_npc(&mut world, TOTEM, TOTEM_ID, "EffectPoint", 80, 0, 50, 0);
    register_npc(&mut world, FOLK_ID, "Folk", 80);
    add_test_npc(&mut world, FOLK, FOLK_ID, "Folk", 80, 0, 60, 0);
    use crate::model::components::summons::SummonerRef;
    assert!(caster_has_player(&world, ME));
    assert!(!caster_has_player(&world, MOB), "a monster");
    world.objects.add_components(&TOTEM, SummonerRef(MOB));
    assert!(!caster_has_player(&world, TOTEM), "a monster's totem");
    world.objects.add_components(&TOTEM, SummonerRef(ME));
    assert!(caster_has_player(&world, TOTEM), "a player's totem");
    world.objects.add_components(&FOLK, SummonerRef(ME));
    assert!(
        !caster_has_player(&world, FOLK),
        "a plain NPC has no asPlayer"
    );
}

/// `AnnouncePkPvP` on: killing an unflagged fake player is announced to
/// everyone online as a PK (`$s1`, 1987); off, nothing is.
#[test]
fn a_pk_on_a_fake_player_is_announced() {
    let (mut world, mut rx) = npc_world();
    world.cfg.custom_misc.fake_player_kill_karma = true;
    let killer = crate::game_loop::helpers::player_name_or_empty(&world, ME);
    let line = server_packets::system_message_with(
        server_packets::sm_ids::S1_3,
        &[server_packets::SmParam::Text(format!(
            "{killer} has slaughtered Siegfield"
        ))],
    );
    fake_player::on_killed(&mut world, FPC, ME);
    assert!(!drain(&mut rx).contains(&line), "AnnouncePkPvP off");
    world.cfg.custom_misc.announce_pk_pvp = true;
    fake_player::on_killed(&mut world, FPC, ME);
    assert!(drain(&mut rx).contains(&line));
}

/// Without `AnnouncePkPvPNormalMessage` the PvP line goes out on the
/// announcement channel; the `$killer`/`$target` template is the config's.
#[test]
fn a_pvp_on_a_fake_player_is_announced_on_the_announcement_channel() {
    let (mut world, mut rx) = npc_world();
    world.cfg.custom_misc.fake_player_kill_pvp = true;
    world.cfg.custom_misc.announce_pk_pvp = true;
    world.cfg.custom_misc.announce_pk_pvp_normal_message = false;
    world.cfg.custom_misc.announce_pvp_msg = "$target fell to $killer".into();
    world
        .objects
        .get_component_mut::<model::npc::Npc>(&FPC)
        .unwrap()
        .script_value = 1;
    let killer = crate::game_loop::helpers::player_name_or_empty(&world, ME);
    let say = server_packets::creature_say(
        0,
        crate::enums::ChatType::Announcement,
        "",
        &format!("Siegfield fell to {killer}"),
        None,
    );
    fake_player::on_killed(&mut world, FPC, ME);
    assert!(drain(&mut rx).contains(&say));
}

/// `Player.doDie`'s announcement for a fake player killer (`fpcKill`): a PK
/// on an unflagged player names the fake player.
#[test]
fn a_fake_player_killing_a_player_is_announced() {
    let (mut world, mut rx) = npc_world();
    world.cfg.custom_misc.announce_pk_pvp = true;
    let victim = crate::game_loop::helpers::player_name_or_empty(&world, ME);
    let line = server_packets::system_message_with(
        server_packets::sm_ids::S1_3,
        &[server_packets::SmParam::Text(format!(
            "Siegfield has slaughtered {victim}"
        ))],
    );
    crate::game_loop::combat::death::player_do_die(&mut world, ME, FPC);
    assert!(drain(&mut rx).contains(&line));
}

/// `Guard.onAction`'s `isFakePlayer() && isInCombat()`: the click that selects
/// a fighting fake guard already sets the attack intention; one not fighting
/// is only selected.
#[test]
fn a_fighting_fake_guard_is_attacked_on_the_first_click() {
    let (mut world, _rx) = npc_world();
    let attacking = |world: &World| {
        matches!(
            world.objects.get_component::<Intent>(&ME).map(|i| &i.0),
            Some(model::PlayerIntent::Attack { target_object_id }) if *target_object_id == FAKE_GUARD
        )
    };
    handle_action(&mut world, 1, &action_body(FAKE_GUARD, 0));
    assert!(!attacking(&world), "not fighting: selected only");
    handle_action(&mut world, 1, &action_body(GUARD, 0));
    world
        .objects
        .get_component_mut::<crate::model::components::combat::AttackState>(&FAKE_GUARD)
        .unwrap()
        .auto_attacking = true;
    handle_action(&mut world, 1, &action_body(FAKE_GUARD, 0));
    assert!(attacking(&world), "fighting: attacked on selection");
}

/// A monster with one sure drop line of [`LOOT`], killed by the fake player.
fn kill_mob_by_fake(world: &mut World) {
    world
        .data
        .item_data
        .insert_for_test(crate::data::item_data::template::ItemTemplate {
            item_id: LOOT,
            name: "Loot".into(),
            kind: crate::data::item_data::kinds::ItemKind::Etc,
            is_stackable: true,
            ..crate::data::item_data::template::ItemTemplate::for_test()
        });
    let mut t = world.data.npc_data.get(MOB_ID).unwrap().clone();
    t.drop_list_death = vec![crate::data::npc_data::DropHolder {
        item_id: LOOT,
        min: 3,
        max: 3,
        chance: 100.0,
        lucky: false,
    }];
    world.data.npc_data.insert_for_test(t);
    world.cfg.character.auto_loot = false;
    world.cfg.character.auto_loot_item_ids.clear();
    world
        .objects
        .get_component_mut::<AggroList>(&MOB)
        .unwrap()
        .0
        .entry(FPC)
        .or_default()
        .damage = 50.0;
    *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
    game_loop::npc::npc_do_die(world, MOB, FPC);
}

fn ground_loot(world: &mut World) -> Vec<i32> {
    let mut out = Vec::new();
    world
        .objects
        .for_each_mut::<(&GroundItem, &Position)>(|(g, _)| {
            if g.item_id == LOOT {
                out.push(g.object_id);
            }
        });
    out
}

fn fake_drops(world: &World) -> Vec<i32> {
    world
        .objects
        .get_component::<fake_player::FakePlayerDrops>(&FPC)
        .map(|d| d.0.clone())
        .unwrap_or_default()
}

/// Both keys off: a fake player's kill drops nothing.
#[test]
fn a_fake_players_kill_drops_nothing_without_the_key() {
    let (mut world, _rx) = npc_world();
    kill_mob_by_fake(&mut world);
    assert!(ground_loot(&mut world).is_empty());
    assert!(fake_drops(&world).is_empty());
}

/// `FakePlayerCanDropItems` + `FakePlayerCanPickup`: the drop lands on the
/// ground, protected for the fake player and on its drop list; out of combat
/// it walks to the item past 50, then picks it up — off the ground and off
/// the list.
#[test]
fn a_fake_player_drops_and_picks_up_its_loot() {
    let (mut world, _rx) = npc_world();
    world.cfg.custom_misc.fake_player_can_drop_items = true;
    world.cfg.custom_misc.fake_player_can_pickup = true;
    kill_mob_by_fake(&mut world);
    let items = ground_loot(&mut world);
    assert_eq!(items.len(), 1, "one stack on the ground");
    let item = items[0];
    assert_eq!(fake_drops(&world), vec![item]);
    let g = world.objects.get_component::<GroundItem>(&item).unwrap();
    assert_eq!((g.count, g.protect_owner), (3, FPC));

    let at = *world.objects.get_component::<Position>(&item).unwrap();
    *world.objects.get_component_mut::<Position>(&FPC).unwrap() = Position {
        x: at.x + 400,
        ..at
    };
    assert!(fake_player::think_pickup(&mut world, FPC));
    assert!(
        world.objects.has_component::<GroundItem>(&item),
        "walking there"
    );
    assert!(running(&world, FPC), "and running");
    *world.objects.get_component_mut::<Position>(&FPC).unwrap() = Position { x: at.x + 20, ..at };
    assert!(fake_player::think_pickup(&mut world, FPC));
    assert!(
        !world.objects.has_component::<GroundItem>(&item),
        "picked up"
    );
    assert!(fake_drops(&world).is_empty());
    assert!(
        !fake_player::think_pickup(&mut world, FPC),
        "no list: the aggro pick runs"
    );
}

/// `FakePlayerCanDropItems` alone: the loot lands but the fake player does
/// not go after it.
#[test]
fn without_pickup_the_loot_just_lands() {
    let (mut world, _rx) = npc_world();
    world.cfg.custom_misc.fake_player_can_drop_items = true;
    kill_mob_by_fake(&mut world);
    assert_eq!(ground_loot(&mut world).len(), 1);
    assert!(fake_drops(&world).is_empty());
}
