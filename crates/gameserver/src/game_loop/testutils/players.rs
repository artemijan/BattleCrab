//! Players: getting one in, and what is true of them.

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
    // readImpl order: name, playKey2, playKey1, loginKey1, loginKey2.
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

/// `oid`'s current HP, or `0.0` once it has no `Vitals` — a corpse that has
/// been cleaned up reads as dead rather than panicking.
pub(crate) fn hp_of(world: &World, oid: i32) -> f64 {
    world
        .objects
        .get_component::<Vitals>(&oid)
        .map(|v| v.cur_hp)
        .unwrap_or(0.0)
}

pub(crate) fn pcp(world: &World, oid: i32) -> PlayerVitals {
    *world.comp::<PlayerVitals>(oid)
}

pub(crate) fn nvit(world: &World, oid: i32) -> Vitals {
    *world.vitals(oid)
}

/// Pin a swinger's auto-attack damage to a single number: no crit, no random
/// spread, and as little miss as the formula permits.
///
/// **Accuracy cannot buy a certain hit.** `Formulas.calcHitMiss` clamps its
/// chance to `980/1000`, so ~2 % of swings miss whatever the accuracy reads —
/// a test that samples one swing and compares it to another will flake about
/// once in fifty runs. Sample defensively (min or mean over several swings)
/// rather than trusting a single hit.
///
/// `crit_hit` is likewise only pinned until the next stat recompute, which
/// restores it from the class template — so a test that buffs or equips
/// between measurements has to re-apply this.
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
    CharData {
        object_id,
        name: name.into(),
        account_name: "bob".into(),
        level: 1,
        max_hp: 80,
        cur_hp: 80.0,
        max_mp: 30,
        cur_mp: 30.0,
        cur_cp: 0.0,
        face: 0,
        hair_style: 0,
        hair_color: 0,
        sex: 0,
        x: 1,
        y: 2,
        z: 3,
        heading: 0,
        lost_exp_on_death: 0,
        online_time: 0,
        exp: 0,
        sp: 0,
        reputation: 0,
        pk_kills: 0,
        raidboss_points: 0,
        pvp_kills: 0,
        rec_have: 0,
        rec_left: 20,
        clan_id: 0,
        clan_privs: 0,
        clan_create_expiry_time: 0,
        clan_join_expiry_time: 0,
        create_date: "2026-01-15".to_string(),
        power_grade: 0,
        pledge_type: 0,
        race: 0,
        class_id: 0,
        base_class_id: 0,
        delete_time: 0,
        last_access: 0,
        vitality_points: 0,
        pccafe_points: 0,
        fame: 0,
        bookmark_slot: 0,
        bookmarks: Vec::new(),
        prime_points: 0,
        account_vars: Vec::new(),
        title: String::new(),
        title_color: data::model::APPEARANCE_DEFAULT_TITLE_COLOR,
        friend_memos: Vec::new(),
        premium_items: Vec::new(),
        contacts: Vec::new(),
        access_level: 0,
        noble: false,
        exalted: false,
        faction: 0,
        subclasses: Vec::new(),
        lvl_joined_academy: 0,
        apprentice: 0,
        sponsor: 0,
        char_slot: 0,
        items: vec![],
        skills: vec![],
        skills_by_index: Default::default(),
        hennas_by_index: Default::default(),
        shortcuts_by_index: Default::default(),
        hennas: vec![],
        recipe_book: vec![],
        variables: vec![],
        daily_missions: vec![],
        pets: vec![],
        summons: vec![],
        summon_effects: Default::default(),
        shortcuts: vec![],
        macros: vec![],
        friends: vec![],
        quests: Default::default(),
        skill_reuses: vec![],
        skill_buffs: vec![],
        item_reuses: vec![],
        effects_by_index: Default::default(),
        dwarven_recipes_by_index: Default::default(),
    }
}

pub(crate) fn character_create_body(name: &str, class_id: i32) -> Vec<u8> {
    // readImpl: name, race, isFemale, classId, 6 stat ints, hairStyle, hairColor, face.
    let mut w = PacketWriter::new();
    w.write_string(name);
    w.write_i32(0); // race
    w.write_i32(0); // isFemale
    w.write_i32(class_id);
    for _ in 0..6 {
        w.write_i32(0);
    }
    w.write_i32(0); // hairStyle
    w.write_i32(0); // hairColor
    w.write_i32(0); // face
    w.into_bytes()
}

/// A session authenticated as `account` and sitting in the lobby with `chars`
/// on the list — the first two rungs every test session climbs.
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

/// The database's answer to the select `client_id` has pending.
pub(crate) fn answer_select(world: &mut World, client_id: u32, chr: Option<CharData>) {
    let Some(ClientSession::InLobby(s)) = world.clients.get(&client_id) else {
        panic!("client {client_id} is not in the lobby");
    };
    let request = s.state.pending_select.expect("a select waits").request;
    crate::game_loop::client::lobby::select::on_selected_character_loaded(
        world, client_id, request, chr,
    );
}

/// `CharacterSelect` whose row in the database is still what the list shows.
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

/// The next rung: entering the world as `bundle`. `chars` only matters to the
/// tests that read the account's character list back.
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

/// The last rung: `bundle` in-game as `client_id` — session, spawn and client
/// map — with its outbound queue handed back.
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

/// An `InGame` level-5 player knowing every `cast_test_world` skill, with
/// full MP/CP.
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

/// Puts a bare `Player` (built from `dummy_char`) straight into `InGame`,
/// the same session-transition chain the other tests use, and returns its
/// outbound packet receiver.
pub(crate) fn ingame_player(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    x: i32,
    y: i32,
    z: i32,
) -> UnboundedReceiver<bytes::Bytes> {
    let mut chr = dummy_char(object_id, &format!("P{object_id}"));
    chr.x = x;
    chr.y = y;
    chr.z = z;
    let bundle = Player::from_char(&world.data, &chr);
    ingame_bundle(world, client_id, vec![], bundle)
}

/// The next queued DB command, which must be a `StorePlayer`; returns its
/// full save payload.
pub(crate) fn expect_store_player(db_rx: &mut db::CmdRx) -> db::PlayerSaveData {
    match db_rx.try_recv() {
        Ok(db::DbCommand::StorePlayer { save }) => *save,
        _ => panic!("expected a StorePlayer DB command"),
    }
}

/// A client in the `Entering` state (post-CharSelected), ready for
/// `handle_enter_world` — unlike `ingame_player`, which skips the enter-world
/// packet path entirely.
pub(crate) fn entering_player(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    x: i32,
    y: i32,
    z: i32,
) -> UnboundedReceiver<bytes::Bytes> {
    let mut chr = dummy_char(object_id, &format!("P{object_id}"));
    chr.x = x;
    chr.y = y;
    chr.z = z;
    let player = Player::from_char(&world.data, &chr);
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

/// Directly install a formed party (the invite flow has its own tests).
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

/// Put `oid` and `opponent` into the arena of stadium 0 before the battle: the
/// fixture the `isInOlympiadMode` gates are tested against.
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

/// Write a flat stat modifier onto `object_id` — the `add` map
/// `StatModifiers` keeps, as a landed buff would. A no-op when the object has
/// no modifiers component, which in these fixtures means it was never spawned.
pub(crate) fn set_add_modifier(world: &mut World, object_id: i32, stat: Stat, value: f64) {
    if let Some(m) = world
        .objects
        .get_component_mut::<model::components::stats::StatModifiers>(&object_id)
    {
        m.add.insert(stat, value);
    }
}

/// [`set_add_modifier`] for the multiplicative `mul` map.
pub(crate) fn set_mul_modifier(world: &mut World, object_id: i32, stat: Stat, value: f64) {
    if let Some(m) = world
        .objects
        .get_component_mut::<model::components::stats::StatModifiers>(&object_id)
    {
        m.mul.insert(stat, value);
    }
}

/// Stack a multiplier onto whatever `stat` already carries in the `mul` map
/// (identity 1.0) — what a second buff of the same kind does, rather than
/// replacing the first like [`set_mul_modifier`].
pub(crate) fn stack_mul_modifier(world: &mut World, object_id: i32, stat: Stat, factor: f64) {
    if let Some(m) = world
        .objects
        .get_component_mut::<model::components::stats::StatModifiers>(&object_id)
    {
        *m.mul.entry(stat).or_insert(1.0) *= factor;
    }
}

/// Set a spawned player's level in place, leaving everything else alone. The
/// tolerant `if let` is the shape every call site already used: the player is
/// always spawned first, so a miss would mean a broken fixture, not a case to
/// handle.
pub(crate) fn set_level(world: &mut World, object_id: i32, level: i32) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.level = level;
    }
}

/// Retune a spawned player's level and race in place, leaving the class as
/// spawned — the setup every race-gated dialogue test needs.
pub(crate) fn set_level_race(world: &mut World, object_id: i32, level: i32, race: i32) {
    let p = world.player_mut(object_id);
    p.level = level;
    p.race = race;
}

/// Level and class, with `base_class_id` following `class_id` — every caller
/// that sets one sets the other. Race is left as spawned.
pub(crate) fn set_level_class(world: &mut World, object_id: i32, level: i32, class_id: i32) {
    let p = world.player_mut(object_id);
    p.level = level;
    p.class_id = class_id;
    p.base_class_id = class_id;
}

/// Level, race and class together — the class-quest / class-transfer setup.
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

/// Like [`ingame_player`] but with a chosen access level (0 = user).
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

/// Switch off a caster's random-damage spread (`Stat.RANDOM_DAMAGE`, 10 on
/// every class template). Java multiplies both swings **and** nukes by
/// `1 + Rnd.get(-r, r)/100`, so any test that compares two hits has to remove
/// it or compare a distribution.
pub(crate) fn zero_random_damage(world: &mut World, oid: i32) {
    if let Some(cs) = world.objects.get_component_mut::<CombatStats>(&oid) {
        cs.random_dmg = 0;
    }
}

// Helpers several test files used to carry their own copy of.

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

pub(crate) fn vitality_of(world: &World, oid: i32) -> i32 {
    world.player(oid).vitality_points
}

pub(crate) fn at(world: &World, oid: i32) -> (i32, i32, i32) {
    let p = world.position(oid);
    (p.x, p.y, p.z)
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

/// Drop two players into one party directly — the invite/accept packet dance
/// is exercised in `social_tests`; here only the resulting state matters.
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

pub(crate) fn make_invul(world: &mut World, oid: i32) {
    let flags = AdminFlags {
        invul: true,
        ..Default::default()
    };
    world.objects.add_components(&oid, flags);
}

/// `oid` at `cur` of `max` HP.
pub(crate) fn set_hp_pool(world: &mut World, oid: i32, cur: f64, max: i32) {
    let v = world.vitals_mut(oid);
    (v.max_hp, v.cur_hp) = (max, cur);
}

pub(crate) fn set_vitality(world: &mut World, oid: i32, points: i32) {
    world.player_mut(oid).vitality_points = points;
}
