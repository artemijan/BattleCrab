use super::*;

pub(crate) fn connect(world: &mut World, id: u32) -> UnboundedReceiver<bytes::Bytes> {
    let (out_tx, out_rx) = tokio::sync::mpsc::unbounded_channel();
    world.clients.insert(
        id,
        ClientSession::Connecting(Session::new(id, out_tx, "127.0.0.1:1".parse().unwrap())),
    );
    out_rx
}

pub(crate) fn auth_login_body(name: &str, key: SessionKey) -> Vec<u8> {
    // Field order: name, playKey2, playKey1, loginKey1, loginKey2.
    let mut w = PacketWriter::new();
    w.write_string(name);
    w.write_i32(key.play_ok2);
    w.write_i32(key.play_ok1);
    w.write_i32(key.login_ok1);
    w.write_i32(key.login_ok2);
    w.into_bytes()
}

pub(crate) fn pvit(world: &World, oid: i32) -> Vitals {
    *world.vitals(oid)
}

pub(crate) fn hp_of(world: &World, oid: i32) -> f64 {
    world.comp_opt::<Vitals>(oid).map_or(0.0, |v| v.cur_hp)
}

pub(crate) fn pcp(world: &World, oid: i32) -> PlayerVitals {
    *world.comp::<PlayerVitals>(oid)
}

pub(crate) fn nvit(world: &World, oid: i32) -> Vitals {
    *world.vitals(oid)
}

/// About 2 % of swings miss whatever the accuracy, so sample several;
/// `crit_hit` is restored by the next stat recompute, so re-apply after buffing
/// or equipping.
pub(crate) fn pin_swing_damage(world: &mut World, oid: i32) {
    let p = world.comp_mut::<CombatStats>(oid);
    p.crit_hit = 0.0;
    p.accuracy = 10_000;
    p.random_dmg = 0;
}

pub(crate) fn pcs(world: &World, oid: i32) -> CombatStats {
    *world.comp::<CombatStats>(oid)
}

pub(crate) fn dummy_char(object_id: i32, name: &str) -> CharData {
    CharData::for_test(object_id, name, "bob", (1, 2, 3))
}

pub(crate) fn assert_list_opens_lobby(
    world: &mut World,
    out_rx: &mut UnboundedReceiver<bytes::Bytes>,
    listed: CharData,
) {
    on_characters_loaded(world, 1, "bob", vec![listed], true);
    assert!(matches!(
        world.clients.get(&1),
        Some(ClientSession::InLobby(_))
    ));
    let list = out_rx.try_recv().unwrap();
    assert_eq!(list[0], server_packets::opcodes::CHARACTER_SELECTION_INFO);
}

pub(crate) fn character_create_body(name: &str, class_id: i32) -> Vec<u8> {
    // Field order: name, race, isFemale, classId, 6 stat ints, hairStyle,
    // hairColor, face.
    let mut w = PacketWriter::new();
    w.write_string(name);
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(class_id);
    for _ in 0..6 {
        w.write_i32(0);
    }
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(0);
    w.into_bytes()
}

pub(crate) fn lobby_session(
    client_id: u32,
    out_tx: UnboundedSender<bytes::Bytes>,
    account: &str,
    chars: Vec<CharData>,
) -> Session<session::InLobby> {
    Session::new(client_id, out_tx, "127.0.0.1:1".parse().unwrap())
        .into_authenticated(account.into(), SessionKey::new(1, 2, 3, 4))
        .into_lobby(chars)
}

pub(crate) fn answer_select(world: &mut World, client_id: u32, chr: Option<CharData>) {
    let Some(ClientSession::InLobby(s)) = world.clients.get(&client_id) else {
        panic!("client {client_id} is not in the lobby");
    };
    let request = s.state.pending_select.expect("a select waits").request;
    crate::game_loop::client::lobby::select::on_selected_character_loaded(
        world, client_id, request, chr,
    );
}

pub(crate) fn is_entering(world: &World, client_id: u32) -> bool {
    let client = world.clients.get(&client_id);
    matches!(client, Some(ClientSession::Entering(_)))
}

pub(crate) fn select_unchanged(world: &mut World, client_id: u32, slot: i32) {
    let Some(ClientSession::InLobby(s)) = world.clients.get(&client_id) else {
        panic!("client {client_id} is not in the lobby");
    };
    let chr = s.char_at(slot).cloned();
    crate::game_loop::client::lobby::select::handle_character_select(
        world,
        client_id,
        &slot.to_le_bytes(),
    );
    answer_select(world, client_id, chr);
}

pub(crate) fn entering_session(
    client_id: u32,
    out_tx: UnboundedSender<bytes::Bytes>,
    chars: Vec<CharData>,
    bundle: PlayerData,
) -> Session<session::Entering> {
    lobby_session(client_id, out_tx, "bob", chars).into_entering(bundle)
}

pub(crate) fn get_test_session(
    client_id: u32,
    out_tx: UnboundedSender<bytes::Bytes>,
    bundle: PlayerData,
) -> Session<session::Entering> {
    entering_session(client_id, out_tx, vec![], bundle)
}

pub(crate) fn ingame_bundle(
    world: &mut World,
    client_id: u32,
    chars: Vec<CharData>,
    bundle: PlayerData,
) -> UnboundedReceiver<bytes::Bytes> {
    let (out_tx, out_rx) = tokio::sync::mpsc::unbounded_channel();
    let (session, spawn) = entering_session(client_id, out_tx, chars, bundle).into_ingame();
    crate::game_loop::client::lobby::enter_world::spawn_into(spawn, world);
    world
        .clients
        .insert(client_id, ClientSession::InGame(session));
    out_rx
}

pub(crate) fn ingame_caster(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    x: i32,
    y: i32,
) -> UnboundedReceiver<bytes::Bytes> {
    let mut chr = dummy_char(object_id, &format!("P{object_id}"));
    chr.level = 5;
    chr.cur_mp = 50.0;
    chr.cur_hp = 100.0;
    chr.x = x;
    chr.y = y;
    chr.z = 0;
    chr.skills = vec![(1177, 1, 0), (1015, 1, 0), (1068, 1, 0), (91, 1, 0)];
    let player = Player::from_char(&world.data, &chr);
    let out_rx = ingame_bundle(world, client_id, vec![], player);
    world.comp_mut::<PlayerVitals>(object_id).cur_cp = 100.0;
    out_rx
}

fn char_at(object_id: i32, (x, y, z): (i32, i32, i32)) -> CharData {
    let mut chr = dummy_char(object_id, &format!("P{object_id}"));
    chr.x = x;
    chr.y = y;
    chr.z = z;
    chr
}

pub(crate) fn ingame_player(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    x: i32,
    y: i32,
    z: i32,
) -> UnboundedReceiver<bytes::Bytes> {
    let chr = char_at(object_id, (x, y, z));
    let bundle = Player::from_char(&world.data, &chr);
    ingame_bundle(world, client_id, vec![], bundle)
}

pub(crate) fn with_player(mut world: World, oid: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let rx = ingame_player(&mut world, 1, oid, 0, 0, 0);
    (world, rx)
}

pub(crate) fn one_player(oid: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = quest_test_world();
    let mut rx = ingame_player(&mut world, 1, oid, 1000, 1000, -3000);
    drain(&mut rx);
    (world, rx)
}

pub(crate) fn with_dist_items(
    mut world: World,
    oid: i32,
) -> (World, UnboundedReceiver<bytes::Bytes>) {
    world.data.item_data = dist::items_owned();
    with_player(world, oid)
}

pub(crate) fn with_caster(mut world: World, oid: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let rx = ingame_caster(&mut world, 1, oid, 0, 0);
    (world, rx)
}

pub(crate) fn with_two_casters(
    world: World,
    oid: i32,
    other: i32,
    apart: i32,
) -> (World, [UnboundedReceiver<bytes::Bytes>; 2]) {
    let (mut world, rx) = with_caster(world, oid);
    let other_rx = ingame_caster(&mut world, 2, other, apart, 0);
    (world, [rx, other_rx])
}

pub(crate) fn expect_store_player(db_rx: &mut db::CmdRx) -> db::PlayerSaveData {
    match db_rx.try_recv() {
        Ok(db::DbCommand::StorePlayer { save }) => *save,
        _ => panic!("expected a StorePlayer DB command"),
    }
}

pub(crate) fn entering_player(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    x: i32,
    y: i32,
    z: i32,
) -> UnboundedReceiver<bytes::Bytes> {
    let chr = char_at(object_id, (x, y, z));
    entering_char(world, client_id, &chr)
}

pub(crate) fn entering_char(
    world: &mut World,
    client_id: u32,
    chr: &CharData,
) -> UnboundedReceiver<bytes::Bytes> {
    let player = Player::from_char(&world.data, chr);
    let (out_tx, out_rx) = tokio::sync::mpsc::unbounded_channel();
    let s = get_test_session(client_id, out_tx, player);
    world
        .clients
        .insert(client_id, ClientSession::Entering(Box::new(s)));
    out_rx
}

pub(crate) fn player_shortcuts(world: &World, oid: i32) -> Vec<Shortcut> {
    world.comp::<Shortcuts>(oid).iter().copied().collect()
}

pub(crate) fn make_party(world: &mut World, members: &[i32], rule: LootRule) -> u32 {
    let id = world.next_party_id;
    world.next_party_id += 1;
    let seq = world.next_request_seq();
    let mut p = model::party::Party::new(members[0], rule, seq);
    for &m in &members[1..] {
        p.members.push(m);
    }
    world.parties.insert(id, p);
    for &m in members {
        world.objects.add_components(&m, PartyRef(id));
    }
    id
}

pub(crate) fn start_olympiad_match(world: &mut World, oid: i32, opponent: i32) {
    use model::olympiad::{CompetitionType, Fighter, MatchState, OlympiadMatch};
    let [one, two] = [oid, opponent].map(|id| {
        Fighter::new(
            id,
            crate::game_loop::helpers::player_name_or_empty(world, id),
            0,
        )
    });
    let mut m = OlympiadMatch::new(0, CompetitionType::NonClassed, one, two);
    m.state = MatchState::BattleCountdownFirst;
    world.olympiad.matches.push(m);
    world.olympiad.in_mode.extend([oid, opponent]);
}

pub(crate) fn seed_friendship(world: &mut World, a: i32, b: i32) {
    let info = |world: &World, oid: i32| {
        let p = world.player(oid);
        FriendInfo {
            char_id: oid,
            name: p.name.clone(),
            level: p.level,
            class_id: p.class_id,
        }
    };
    let (ia, ib) = (info(world, a), info(world, b));
    world.comp_mut::<Friends>(a).0.push(ib);
    world.comp_mut::<Friends>(b).0.push(ia);
}

fn edit_modifiers<R>(
    world: &mut World,
    object_id: i32,
    edit: impl FnOnce(&mut model::components::stats::StatModifiers) -> R,
) {
    if let Some(m) = world.objects.get_component_mut(&object_id) {
        edit(m);
    }
}

pub(crate) fn set_add_modifier(world: &mut World, object_id: i32, stat: Stat, value: f64) {
    edit_modifiers(world, object_id, |m| m.add.insert(stat, value));
}

pub(crate) fn set_mul_modifier(world: &mut World, object_id: i32, stat: Stat, value: f64) {
    edit_modifiers(world, object_id, |m| m.mul.insert(stat, value));
}

pub(crate) fn stack_mul_modifier(world: &mut World, object_id: i32, stat: Stat, factor: f64) {
    edit_modifiers(world, object_id, |m| {
        *m.mul.entry(stat).or_insert(1.0) *= factor;
    });
}

#[track_caller]
pub(crate) fn set_level(world: &mut World, object_id: i32, level: i32) {
    world.player_mut(object_id).level = level;
}

pub(crate) fn set_level_race(world: &mut World, object_id: i32, level: i32, race: i32) {
    set_level(world, object_id, level);
    world.player_mut(object_id).race = race;
}

pub(crate) fn set_level_class(world: &mut World, object_id: i32, level: i32, class_id: i32) {
    set_level(world, object_id, level);
    let p = world.player_mut(object_id);
    p.class_id = class_id;
    p.base_class_id = class_id;
}

pub(crate) fn set_level_race_class(
    world: &mut World,
    object_id: i32,
    level: i32,
    race: i32,
    class_id: i32,
) {
    set_level_race(world, object_id, level, race);
    set_level_class(world, object_id, level, class_id);
}

pub(crate) fn ingame_player_access(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    access_level: i32,
) -> UnboundedReceiver<bytes::Bytes> {
    let mut chr = dummy_char(object_id, &format!("P{object_id}"));
    chr.access_level = access_level;
    let bundle = Player::from_char(&world.data, &chr);
    ingame_bundle(world, client_id, vec![], bundle)
}

/// Every class template has a random damage spread of 10, for swings and nukes,
/// so a test comparing two hits must switch it off.
pub(crate) fn zero_random_damage(world: &mut World, oid: i32) {
    world.comp_edit(oid, |cs: &mut CombatStats| cs.random_dmg = 0);
}

pub(crate) fn hp(world: &World, oid: i32) -> f64 {
    world.vitals(oid).cur_hp
}

pub(crate) fn mp_of(world: &World, oid: i32) -> f64 {
    world.vitals(oid).cur_mp
}

pub(crate) fn health(world: &World, npc: i32) -> f64 {
    let v = world.vitals(npc);
    v.cur_hp / f64::from(v.max_hp)
}

pub(crate) fn intention(world: &World, oid: i32) -> NpcIntention {
    world.comp::<NpcAi>(oid).intention
}

pub(crate) fn pos(world: &World, oid: i32) -> (i32, i32) {
    let p = world.position(oid);
    (p.x, p.y)
}

pub(crate) fn exp_and_sp(world: &World, oid: i32) -> (i64, i64) {
    let p = world.player(oid);
    (p.exp, p.sp)
}

pub(crate) fn vitality_of(world: &World, oid: i32) -> i32 {
    world.player(oid).vitality_points
}

pub(crate) fn at(world: &World, oid: i32) -> (i32, i32, i32) {
    let p = world.position(oid);
    (p.x, p.y, p.z)
}

pub(crate) fn walking_to(world: &World, oid: i32) -> Option<(i32, i32)> {
    let moving = world.comp_opt::<Movement>(oid);
    moving.map(|Movement(m)| (m.dest_x, m.dest_y))
}

pub(crate) fn class_id(world: &World, player: i32) -> i32 {
    world.player(player).class_id
}

pub(crate) fn player(world: &World, player: i32) -> &Player {
    world.player(player)
}

pub(crate) fn stand(world: &mut World, player: i32, at: (i32, i32, i32)) {
    set_position(world, player, at);
    world.set_player_region(player, data::model::region::region_of(at.0, at.1, at.2));
}

pub(crate) fn put_in_party(world: &mut World, leader: i32, member: i32) {
    use data::model::components::social::PartyRef;
    use data::model::party::{LootRule, Party};

    let party_id = world.next_party_id;
    world.next_party_id += 1;
    let mut party = Party::new(leader, LootRule::FindersKeepers, 0);
    party.members.push(member);
    world.parties.insert(party_id, party);
    world.objects.add_components(&leader, PartyRef(party_id));
    world.objects.add_components(&member, PartyRef(party_id));
}

fn set_admin_flags(world: &mut World, oid: i32, set: impl FnOnce(&mut AdminFlags)) {
    let mut flags = AdminFlags::default();
    set(&mut flags);
    world.objects.add_components(&oid, flags);
}

pub(crate) fn make_invul(world: &mut World, oid: i32) {
    set_admin_flags(world, oid, |f| f.invul = true);
}

/// Only cannot die: an invulnerable target would be struck off a mob's hate
/// list when it weighs its targets.
pub(crate) fn make_undying(world: &mut World, oid: i32) {
    set_admin_flags(world, oid, |f| f.undying = true);
}

pub(crate) fn set_hp_pool(world: &mut World, oid: i32, cur: f64, max: i32) {
    let v = world.vitals_mut(oid);
    (v.max_hp, v.cur_hp) = (max, cur);
}

/// The client reports that it has loaded in after a teleport.
pub(crate) fn finish_teleport(world: &mut World, player: i32) {
    let client = crate::game_loop::helpers::client_for_player(world, player).unwrap();
    crate::game_loop::death::handle_appearing(world, client);
}

pub(crate) fn open_sell_store(
    world: &mut World,
    oid: i32,
    item_object_id: i32,
    count: i64,
    price: i64,
) {
    world.objects.add_components(
        &oid,
        data::model::components::commerce::PrivateStore {
            items: vec![data::model::components::commerce::StoreItem {
                object_id: item_object_id,
                item_id: 1458,
                count,
                price,
                enchant: 0,
            }],
            title: "cheap crystals".into(),
            packaged: false,
            locked: false,
        },
    );
    if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
        p.store_type = 1;
    }
}

pub(crate) fn set_hp_fraction(world: &mut World, oid: i32, fraction: f64) {
    let v = world.vitals_mut(oid);
    v.cur_hp = f64::from(v.max_hp) * fraction;
}

pub(crate) fn fill_mp_pool(world: &mut World, oid: i32, max: i32) {
    let v = world.vitals_mut(oid);
    v.max_mp = max;
    v.cur_mp = f64::from(max);
}

pub(crate) fn set_vitality(world: &mut World, oid: i32, points: i32) {
    world.player_mut(oid).vitality_points = points;
}

pub(crate) fn set_walking(world: &mut World, oid: i32, from_x: i32, to_x: i32, ticks: u64) {
    let walk = model::movement::MoveData {
        start_x: from_x,
        start_y: 0,
        start_z: 0,
        dest_x: to_x,
        dest_y: 0,
        dest_z: 0,
        start_tick: world.tick,
        total_ticks: ticks,
        speed: 0.0,
        geo_path: None,
        progress: None,
        last_broadcast_tick: None,
    };
    world
        .objects
        .add_components(&oid, model::components::space::Movement(walk));
}

#[track_caller]
pub(crate) fn move_of(world: &World, oid: i32) -> model::movement::MoveData {
    let movement = world.comp_opt::<model::components::space::Movement>(oid);
    movement.expect("they are moving").0.clone()
}

pub(crate) fn set_running(world: &mut World, oid: i32, speed: f64) {
    let speeds = world.comp_mut::<model::components::stats::Speeds>(oid);
    speeds.run_spd = speed;
    speeds.running = true;
}

pub(crate) fn heal_up(world: &mut World, oids: &[i32]) {
    for &oid in oids {
        let v = world.vitals_mut(oid);
        v.cur_hp = f64::from(v.max_hp);
        v.cur_mp = f64::from(v.max_mp);
    }
}

pub(crate) fn accepted_challenge(
    world: &mut World,
    rival: i32,
    rival_client: u32,
    party_duel: bool,
) {
    let party_duel = i32::from(party_duel);
    let name = world.player(rival).name.clone();
    let challenge = packet_body(&[&name.as_str(), &party_duel]);
    combat::duel::handle_request_duel_start(world, 1, &challenge);
    let yes = packet_body(&[&party_duel, &0, &1]);
    combat::duel::handle_request_duel_answer(world, rival_client, &yes);
}

pub(crate) fn with_gm_and_other(
    gm: i32,
    other: i32,
) -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, ..) = admin_world();
    let [gm_rx, other_rx] = enter_with_access(&mut world, [(gm, 100), (other, 0)]);
    (world, gm_rx, other_rx)
}

pub(crate) fn with_gm_targeting(
    gm: i32,
    other: i32,
) -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, gm_rx, other_rx) = with_gm_and_other(gm, other);
    let target = model::components::combat::TargetRef(Some(other));
    world.objects.add_components(&gm, target);
    (world, gm_rx, other_rx)
}

pub(crate) fn enter_with_access<const N: usize>(
    world: &mut World,
    players: [(i32, i32); N],
) -> [UnboundedReceiver<bytes::Bytes>; N] {
    let mut client_id = 0;
    let mut queues = players.map(|(oid, access_level)| {
        client_id += 1;
        ingame_player_access(world, client_id, oid, access_level)
    });
    for rx in &mut queues {
        drain(rx);
    }
    queues
}

pub(crate) fn accepted_duel(
    world: &mut World,
    a: i32,
    b: i32,
) -> (
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let a_rx = ingame_caster(world, 1, a, 0, 0);
    let b_rx = ingame_caster(world, 2, b, 100, 0);
    heal_up(world, &[a, b]);
    accepted_challenge(world, b, 2, false);
    (a_rx, b_rx)
}

#[track_caller]
pub(crate) fn drop_while_fighting(world: &mut World, client_id: u32, oid: i32, ticks: u64) {
    let until = world.tick + ticks;
    let fight = world.comp_mut::<model::components::combat::AttackState>(oid);
    fight.stance_until_tick = until;
    on_disconnect(world, client_id);
    let here = world.objects.has_component::<Player>(&oid);
    assert!(here, "fighting: the character stays for the combat time");
}

#[track_caller]
pub(crate) fn assert_still_playing(world: &World, oid: i32) {
    let here = world.objects.has_component::<Player>(&oid);
    assert!(here, "{oid} is in the world");
    let session = world.clients.get(&1);
    assert!(matches!(session, Some(ClientSession::InGame(_))));
}

#[track_caller]
pub(crate) fn assert_attacking(world: &World, oid: i32, what: &str) {
    let intent = world.comp_opt::<Intent>(oid).map(|i| &i.0);
    let attacking = matches!(intent, Some(model::PlayerIntent::Attack { .. }));
    assert!(attacking, "{what}");
}

pub(crate) fn ingame_runner(
    world: &mut World,
    oid: i32,
    x: i32,
    y: i32,
) -> UnboundedReceiver<bytes::Bytes> {
    let rx = ingame_player(world, 1, oid, x, y, 0);
    set_running(world, oid, 100.0);
    rx
}
