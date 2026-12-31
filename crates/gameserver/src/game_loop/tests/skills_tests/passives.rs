use super::*;
use commons::number::ToNumber;

fn dist_char_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let mut data = GameData::for_test();
    data.player_templates = dist::player_templates_owned();
    data.stat_bonus = data::stat_bonus::StatBonus::load_from(data::DIST_GAME).into();
    data.item_data = dist::items_owned();
    data.skill_data = dist::skills_owned();
    let (link_tx, link_rx) = tokio::sync::mpsc::unbounded_channel();
    let (db_tx, db_rx) = tokio::sync::mpsc::unbounded_channel();
    (new_world(link_tx, 7, 3, 0, data, db_tx), db_rx, link_rx)
}

fn worn_items(world: &World, items: &[i32]) -> Vec<data::model::char_data::ItemRow> {
    let mut inv = Inventory::new();
    for (oid, &item_id) in (1000..).zip(items) {
        inv.add_item(&world.data.item_data, oid, item_id, 1);
        inv.equip_item(
            &world.data.item_data,
            oid,
            data::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
        );
    }
    inventory_rows(&inv)
}

#[test]
fn human_mystic_lvl1_full_loadout_matches_java_client() {
    let (mut world, _db, _link) = dist_char_world();
    world.data.skill_trees = dist::skill_trees_owned();

    let class_id = 10;

    let items = worn_items(&world, &[6, 425, 461]);

    let mut chr = dummy_char(4212, "Mystic");
    chr.class_id = class_id;
    chr.base_class_id = class_id;
    chr.items = items;
    chr.skills = world
        .data
        .skill_trees
        .initial_skills(class_id)
        .into_iter()
        .map(|(id, lvl)| (id, lvl, 0))
        .collect();

    let b = Player::from_char(&world.data, &chr);
    let c = &b.combat;
    assert_eq!(c.p_atk.to_i32(), 3, "p.atk");
    assert_eq!(c.m_atk.to_i32(), 9, "m.atk");
    assert_eq!(c.p_def.to_i32(), 52, "p.def");
    assert_eq!(c.accuracy, 34, "p.accuracy");
    assert_eq!(c.evasion, 26, "p.evasion");
    assert_eq!(c.crit_hit.to_i32(), 61, "p.critical");
    assert_eq!(c.p_atk_spd, 392, "atk speed");
    assert_eq!(b.speeds.run_spd.to_i32(), 159, "run speed");
    assert_eq!(c.m_def.to_i32(), 56, "m.def");
    assert_eq!(c.magic_accuracy, 28, "m.accuracy");
    assert_eq!(c.magic_evasion, 28, "m.evasion");
    assert_eq!(c.m_crit_hit.to_i32(), 59, "m.critical");
    assert_eq!(
        c.m_atk_spd, 599,
        "cast speed (333 × WIT 1.197 × CHA 1.002 × Spellcraft 1.5 in a robe)"
    );

    crate::game_loop::client::lobby::enter_world::spawn_into(b, &mut world);
    expertise::refresh_expertise_penalty(&mut world, 4212);
    passive_skills::refresh_conditioned_passives(&mut world, 4212);
    assert_eq!(
        pcs(&world, 4212).m_atk_spd,
        599,
        "cast speed after enter-world refresh tail"
    );
    assert_eq!(
        pcs(&world, 4212).p_atk.to_i32(),
        3,
        "p.atk after enter-world refresh tail"
    );
}

#[test]
fn spellcraft_passive_raises_mystic_cast_speed_in_a_robe() {
    let (mut world, _db, _link) = dist_char_world();

    let mut chr = dummy_char(4211, "Robe");
    chr.class_id = 10;
    chr.base_class_id = 10;
    chr.items = vec![
        paperdoll_row(1001, 6, 5),
        paperdoll_row(1002, 425, 6),
        paperdoll_row(1003, 461, 11),
    ];
    chr.skills = vec![(163, 1, 0), (118, 1, 0)];
    let bundle = Player::from_char(&world.data, &chr);
    assert_eq!(
        bundle.combat.m_atk_spd, 599,
        "Spellcraft: 399 × 1.5 in a robe"
    );
    assert_eq!(
        bundle.combat.p_atk_spd, 392,
        "Magician's Movement stays inert in a robe"
    );
    crate::game_loop::client::lobby::enter_world::spawn_into(bundle, &mut world);

    world.bag_mut(4211).unequip_item(1003);
    passive_skills::refresh_conditioned_passives(&mut world, 4211);
    assert_eq!(
        pcs(&world, 4211).m_atk_spd,
        279,
        "no robe → Spellcraft's -50%, floored at ×0.7"
    );
}

#[test]
fn human_mystic_lvl7_weapon_mastery_does_not_slow_staff_casting() {
    let (mut world, _db, _link) = dist_char_world();
    world.data.skill_trees = dist::skill_trees_owned();

    let class_id = 10;

    let items = worn_items(&world, &[6, 425, 461, 15149]);

    let mut chr = dummy_char(4213, "Mystic7");
    chr.class_id = class_id;
    chr.base_class_id = class_id;
    chr.level = 7;
    chr.items = items;
    chr.skills = world
        .data
        .skill_trees
        .all_available_skills(class_id, 7, &rustc_hash::FxHashMap::default(), true, true)
        .into_iter()
        .map(|(id, lvl)| (id, lvl, 0))
        .collect();
    assert!(
        chr.skills.iter().any(|&(id, _, _)| id == 163),
        "level-7 mystic has Spellcraft (163)"
    );
    assert!(
        chr.skills.iter().any(|&(id, _, _)| id == 249),
        "level-7 mystic has Weapon Mastery (249)"
    );

    let skills_before = chr.skills.len();
    {
        let mut skills_map: rustc_hash::FxHashMap<i32, i32> =
            chr.skills.iter().map(|&(id, lvl, _)| (id, lvl)).collect();
        death::maybe_skill_remove_on_delevel(
            &world,
            chr.object_id,
            chr.class_id,
            chr.level,
            &mut skills_map,
        );
        chr.skills = skills_map
            .into_iter()
            .map(|(id, lvl)| (id, lvl, 0))
            .collect();
    }
    assert!(
        chr.skills.iter().any(|&(id, _, _)| id == 163),
        "delevel filter kept Spellcraft (163)"
    );
    assert_eq!(
        chr.skills.len(),
        skills_before,
        "delevel filter removed no skills at level 7"
    );

    let b = Player::from_char(&world.data, &chr);
    assert_eq!(
        b.combat.m_atk_spd, 599,
        "cast speed after from_char (Spellcraft ×1.5 in a robe)"
    );
    crate::game_loop::client::lobby::enter_world::spawn_into(b, &mut world);

    expertise::refresh_expertise_penalty(&mut world, 4213);
    assert_eq!(
        pcs(&world, 4213).m_atk_spd,
        599,
        "cast speed after expertise refresh"
    );
    passive_skills::refresh_conditioned_passives(&mut world, 4213);
    assert_eq!(
        pcs(&world, 4213).m_atk_spd,
        599,
        "cast speed after conditioned-passive refresh"
    );
}

#[test]
fn shield_bow_and_blow_passives_raise_their_stats() {
    const HOPLON: i32 = 628;
    const BOW: i32 = 14;
    let (mut world, _db, _link) = dist_char_world();
    let build = |world: &World, oid: i32, item: Option<(i32, i32)>, skills: &[(i32, i32)]| {
        let mut chr = dummy_char(oid, &format!("P{oid}"));
        chr.items = item
            .map(|(item_id, slot)| paperdoll_row(oid + 1000, item_id, slot))
            .into_iter()
            .collect();
        chr.skills = skills.iter().map(|&(id, level)| (id, level, 0)).collect();
        Player::from_char(&world.data, &chr)
    };

    let mut shield = |oid: i32, skills: &[(i32, i32)]| {
        let bundle = build(&world, oid, Some((HOPLON, 7)), skills);
        crate::game_loop::client::lobby::enter_world::spawn_into(bundle, &mut world);
        let c = combat::combatant(&world, oid).expect("combatant");
        (c.shield_def, c.shield_rate)
    };
    let (bare_def, bare_rate) = shield(5201, &[]);
    let (def, rate) = shield(5202, &[(153, 4)]);
    assert_eq!(bare_def, 128.0, "no skill: raw sDef unchanged");
    assert_eq!(def, 128.0 * 1.6, "Shield Mastery 4: sDef +60 %");
    assert!(
        (rate - bare_rate * 2.0).abs() < 1e-9,
        "Shield Mastery 4: rShld +100 %, the CON bonus cancels: {rate} vs {bare_rate}"
    );

    let reach = |oid: i32, item: Option<(i32, i32)>, skills: &[(i32, i32)]| {
        build(&world, oid, item, skills).combat.atk_range
    };
    let bow = Some((BOW, 5));
    assert_eq!(reach(5401, bow, &[]), 500, "no skill: raw bow range");
    assert_eq!(reach(5402, bow, &[(431, 1)]), 550, "Archery: +50");
    assert_eq!(
        reach(5404, None, &[(431, 1)]),
        reach(5403, None, &[]),
        "Archery is inert without a bow equipped"
    );

    let blow_rate = |oid: i32, skills: &[(i32, i32)]| {
        let bundle = build(&world, oid, None, skills);
        bundle.stat_modifiers.mul.get(&Stat::BlowRate).copied()
    };
    assert_eq!(blow_rate(5501, &[]), None, "no skill: no modifier at all");
    let mul = blow_rate(5502, &[(432, 1)]).expect("Assassination's modifier");
    assert!((mul - 1.03).abs() < 1e-9, "Assassination: +3 %, got {mul}");
}

#[test]
fn ex_storage_max_count_reports_the_configured_capacities() {
    let (world, _db, _link) = dist_char_world();
    let cfg = world.cfg.character.clone();

    let fields = |bytes: &[u8]| i32s(&bytes[3..]);

    let mut bare = dummy_char(5303, "Bare");
    bare.race = 0;
    let bare_bundle = Player::from_char(&world.data, &bare);
    let f = fields(&network::enter_world::ex_storage_max_count(
        0,
        false,
        &cfg,
        bare_bundle.view().mods,
    ));
    assert_eq!(f.len(), 12, "12 ints, as Java writes");
    assert_eq!(f[0], cfg.inventory_limit(0), "inventory slots");
    assert_eq!(f[8], 0, "no belt, no Expand Inventory: no extra slots");
    assert_eq!(
        f[9], cfg.inventory_max_quest_items,
        "quest-items capacity is the 10th int"
    );

    let gm = fields(&network::enter_world::ex_storage_max_count(
        0,
        true,
        &cfg,
        bare_bundle.view().mods,
    ));
    assert_eq!(gm[0], cfg.inventory_max_gm, "GM bag");
    assert_ne!(cfg.inventory_max_gm, cfg.inventory_limit(0));

    let mut expanded = dummy_char(5304, "Expanded");
    expanded.race = 0;
    expanded.skills = vec![(1372, 3, 0)];
    let expanded_bundle = Player::from_char(&world.data, &expanded);
    let e = fields(&network::enter_world::ex_storage_max_count(
        0,
        false,
        &cfg,
        expanded_bundle.view().mods,
    ));
    assert_eq!(
        e[0],
        cfg.inventory_limit(0) + 18,
        "total includes the bonus"
    );
    assert_eq!(e[8], 18, "and the bonus is reported separately");
    assert_eq!(
        e[9], cfg.inventory_max_quest_items,
        "quest tab is untouched"
    );
}

#[test]
fn inner_rhythm_discounts_songs_and_nothing_else() {
    const INNER_RHYTHM: i32 = 428;
    const SONG: i32 = 364;
    const WIND_STRIKE: i32 = 1177;
    const OID: i32 = 7721;

    let singer = || {
        let (mut world, ..) = test_world();
        world.data = dist::game_data_owned();
        let rx = ingame_player_access(&mut world, 1, OID, 100);
        world.objects.add_components(&OID, TargetRef(Some(OID)));
        death::set_level(&mut world, OID, 78);
        let v = world.vitals_mut(OID);
        v.cur_mp = f64::from(v.max_mp);
        crate::game_loop::admin::use_admin_command(
            &mut world,
            1,
            &format!("admin_add_skill {SONG} 1"),
            false,
        );
        (world, rx)
    };
    let listed = |world: &World| {
        [SONG, WIND_STRIKE].map(|id| {
            let skill = skill_by_id(world, id, 1).expect("on the dist");
            effects::mp_consume_for(world, OID, &skill)
        })
    };
    let sing = |world: &mut World| {
        let before = mp_of(world, OID);
        handle_request_magic_skill_use(world, 1, &magic_skill_use_body(SONG, false));
        advance_world(world, 40);
        before - mp_of(world, OID)
    };

    let (mut world, _rx) = singer();
    let price = skill_by_id(&world, SONG, 1).expect("the song").mp_consume;
    let [song_cost, nuke] = listed(&world);
    assert_eq!(song_cost, price, "sanity: no discount yet");
    assert_eq!(sing(&mut world), f64::from(price), "nor in the cast");

    let (mut world, _rx) = singer();
    let discounted = price - price / 10;
    crate::game_loop::admin::use_admin_command(
        &mut world,
        1,
        &format!("admin_add_skill {INNER_RHYTHM} 1"),
        false,
    );
    assert_eq!(listed(&world), [discounted, nuke], "10 % off songs only");
    crate::game_loop::skills::remove_player_skill(&mut world, OID, INNER_RHYTHM);
    passive_skills::refresh_conditioned_passives(&mut world, OID);
    assert_eq!(
        listed(&world),
        [price, nuke],
        "unlearned, it comes back off"
    );

    crate::game_loop::admin::use_admin_command(
        &mut world,
        1,
        &format!("admin_add_skill {INNER_RHYTHM} 1"),
        false,
    );
    assert_eq!(
        sing(&mut world),
        f64::from(discounted),
        "10 % off the MP that actually leaves the bar"
    );
}

/// `AbstractConditionalHpEffect` — a stat effect that counts **only while the
/// wearer's HP is at or below `<hpPercent>`**:
///
/// ```java
/// public boolean canPump(Creature effector, Creature effected, Skill skill)
/// {
///     return (_hpPercent <= 0) || (effected.getCurrentHpPercent() <= _hpPercent);
/// }
/// ```
///
/// Four handlers extend it (`PAtk`, `PhysicalDefence`, `PhysicalEvasion`,
/// `CriticalRate`) and two learnable skills on this dist use it: **Final Frenzy
/// (290)**, +P.Atk below 30 % HP, and **Final Fortress (291)**, +P.Def. The port
/// parsed the effects but not the condition, so both bonuses were up
/// permanently — a flat damage and defence inflation for the classes that learn
/// them.
///
/// The fixture reads its numbers off the **real** skill so it cannot drift from
/// what it is modelling, and drives the whole thing through the same
/// `refresh_conditioned_passives` the equip path uses.
#[test]
fn a_below_thirty_percent_passive_only_counts_while_wounded() {
    use model::components::skills::SkillBook;
    use model::components::stats::Vitals;

    const FINAL_FRENZY: i32 = 290;
    let (mut world, ..) = cast_test_world();
    world.data.skill_data = dist::skills_owned();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);

    let frenzy = world
        .data
        .skill_data
        .get(FINAL_FRENZY, 1)
        .expect("Final Frenzy 290 on the dist");
    let (bonus, threshold) = frenzy
        .effects
        .iter()
        .find_map(|e| match e {
            model::skill::effects::SkillEffect::StatModifier(m)
                if m.stat == Stat::PhysicalAttack && m.hp_percent > 0 =>
            {
                Some((m.amount, m.hp_percent))
            }
            _ => None,
        })
        .expect("a PAtk effect carrying an hpPercent");
    assert_eq!(threshold, 30, "Java's `<hpPercent>30</hpPercent>`");
    assert!(bonus > 0.0, "and a positive P.Atk bonus");

    if let Some(book) = world.objects.get_component_mut::<SkillBook>(&3001) {
        book.0.insert(FINAL_FRENZY, 1);
    }

    let set_hp = |world: &mut World, percent: f64| {
        if let Some(v) = world.objects.get_component_mut::<Vitals>(&3001) {
            v.max_hp = 1000;
            v.cur_hp = 1000.0 * percent / 100.0;
        }
        passive_skills::refresh_conditioned_passives(world, 3001);
        pcs(world, 3001).p_atk
    };

    let healthy = set_hp(&mut world, 100.0);
    let wounded = set_hp(&mut world, 25.0);
    assert!(
        (wounded - healthy - bonus).abs() < 1e-9,
        "below 30 % the bonus is up: {wounded} vs {healthy} (+{bonus})"
    );

    assert!(
        (set_hp(&mut world, 30.0) - healthy - bonus).abs() < 1e-9,
        "exactly 30 % still counts — Java compares with `<=`"
    );
    assert!(
        (set_hp(&mut world, 31.0) - healthy).abs() < 1e-9,
        "31 % does not"
    );

    assert!(
        (set_hp(&mut world, 100.0) - healthy).abs() < 1e-9,
        "back above the band, the bonus is gone"
    );
}

#[test]
fn a_level_band_passive_follows_the_level() {
    const SANTAS_WEAPON: i32 = 8315;
    const OID: i32 = 7731;
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    let _rx = ingame_player_access(&mut world, 1, OID, 0);
    death::set_level(&mut world, OID, 19);
    world.comp_mut::<SkillBook>(OID).0.insert(SANTAS_WEAPON, 1);
    passive_skills::refresh_conditioned_passives(&mut world, OID);
    assert!(
        pumped(&world, OID, SANTAS_WEAPON),
        "level 19 is inside 1–19"
    );

    death::set_level(&mut world, OID, 20);
    assert!(!pumped(&world, OID, SANTAS_WEAPON), "level 20 is past it");

    death::set_level(&mut world, OID, 19);
    assert!(
        pumped(&world, OID, SANTAS_WEAPON),
        "and a delevel brings it back"
    );
}

#[test]
fn a_remaining_hp_passive_follows_the_bar() {
    const HUNT_DYE: i32 = 21366;
    const OID: i32 = 3011;
    let (mut world, ..) = cast_test_world();
    world.data.skill_data = dist::skills_owned();
    let _rx = ingame_caster(&mut world, 1, OID, 0, 0);
    world.comp_mut::<SkillBook>(OID).0.insert(HUNT_DYE, 1);

    let at_hp = |world: &mut World, percent: f64| {
        let v = world.vitals_mut(OID);
        v.cur_hp = f64::from(v.max_hp) * percent / 100.0;
        passive_skills::refresh_on_hp_change(world, OID);
        pumped(world, OID, HUNT_DYE)
    };
    assert!(at_hp(&mut world, 100.0), "full HP");
    assert!(at_hp(&mut world, 90.0), "90 % still counts: MORE is `>=`");
    assert!(!at_hp(&mut world, 89.0), "89 % does not");
    assert!(
        at_hp(&mut world, 95.0),
        "healed back over the line, it returns"
    );
}

#[test]
fn an_abnormal_gated_passive_follows_the_stun() {
    use crate::game_loop::skills::effects;
    use data::model::skill::effects::SkillEffect;

    const BINDING_COVER: i32 = 19249;
    const STUN: i32 = 9461;
    const CARRIER: i32 = 3021;
    const STUNNER: i32 = 3022;
    let (mut world, ..) = cast_test_world();
    world.data.skill_data = dist::skills_owned();
    let _a = ingame_caster(&mut world, 1, CARRIER, 0, 0);
    let _b = ingame_caster(&mut world, 2, STUNNER, 40, 0);
    let stun = Skill {
        id: STUN,
        level: 1,
        name: "Test stun".into(),
        operate_type: OperateType::Active,
        target_type: TargetType::Enemy,
        effect_point: -100,
        abnormal_time: 9,
        abnormal_level: 1,
        abnormal_type: "STUN".into(),
        is_debuff: true,
        activate_rate: 100,
        effects: vec![SkillEffect::BlockActions {
            allowed_skills: vec![],
        }],
        ..Skill::default()
    };
    world.data.skill_data.insert_for_test(stun.clone());
    world
        .comp_mut::<SkillBook>(CARRIER)
        .0
        .insert(BINDING_COVER, 1);
    passive_skills::refresh_conditioned_passives(&mut world, CARRIER);
    assert!(!pumped(&world, CARRIER, BINDING_COVER), "not stunned: off");

    world.clear_forced_rolls();
    world.force_rolls([0; 8]);
    effects::apply_skill_effects(&mut world, STUNNER, CARRIER, &stun);
    assert!(has_buff(&world, CARRIER, STUN), "sanity: the stun landed");
    assert!(pumped(&world, CARRIER, BINDING_COVER), "stunned: on");

    effects::handle_buff_expire(&mut world, CARRIER, STUN);
    assert!(
        !pumped(&world, CARRIER, BINDING_COVER),
        "the stun gone: off"
    );
}

#[test]
fn a_skill_list_passive_needs_one_of_its_skills() {
    use data::model::components::skills::OptionSkills;

    const MOMENTUM_MASTER: i32 = 10324;
    const TRIPLE_SONIC_SLASH: i32 = 261;
    const TOPAZ_AUGMENT: i32 = 27804;
    const TOPAZ_SPIRITSHOT: i32 = 17701;
    const OID: i32 = 3031;
    let (mut world, ..) = cast_test_world();
    world.data.skill_data = dist::skills_owned();
    let _rx = ingame_caster(&mut world, 1, OID, 0, 0);

    world
        .comp_mut::<SkillBook>(OID)
        .0
        .insert(MOMENTUM_MASTER, 1);
    passive_skills::refresh_conditioned_passives(&mut world, OID);
    assert!(
        !pumped(&world, OID, MOMENTUM_MASTER),
        "no listed attack: off"
    );

    world
        .comp_mut::<SkillBook>(OID)
        .0
        .insert(TRIPLE_SONIC_SLASH, 1);
    passive_skills::refresh_conditioned_passives(&mut world, OID);
    assert!(
        pumped(&world, OID, MOMENTUM_MASTER),
        "Triple Sonic Slash known: on"
    );

    crate::game_loop::skills::remove_player_skill(&mut world, OID, TRIPLE_SONIC_SLASH);
    assert!(
        !pumped(&world, OID, MOMENTUM_MASTER),
        "the attack removed: off"
    );

    world
        .comp_mut::<OptionSkills>(OID)
        .0
        .insert(TOPAZ_AUGMENT, 1);
    passive_skills::refresh_conditioned_passives(&mut world, OID);
    assert!(!pumped(&world, OID, TOPAZ_AUGMENT), "no Topaz jewel: off");
    world
        .comp_mut::<OptionSkills>(OID)
        .0
        .insert(TOPAZ_SPIRITSHOT, 1);
    passive_skills::refresh_conditioned_passives(&mut world, OID);
    assert!(
        pumped(&world, OID, TOPAZ_AUGMENT),
        "the jewel's skill is an option grant, and it counts"
    );
}
