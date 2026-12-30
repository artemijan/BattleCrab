//! Clan skills: granting and purging them, siege skills, reapplying on
//! login, the reputation a pledge skill costs, and what each does to the
//! member's max HP/MP/CP.

use super::*;
use data::model::components::skills::Buffs;
use data::pledge_skill_tree::PledgeSkillLearn;

/// Clan `id` of level 8, led by the first of `members`, who are all online,
/// knowing `skills` at level 1.
fn level_8_clan(world: &mut World, id: i32, members: &[i32], skills: &[i32]) {
    world.clans.insert(
        id,
        data::model::clan::Clan {
            level: 8,
            members: members.iter().map(|&oid| clan_member_p(oid)).collect(),
            skills: skills.iter().map(|&skill| (skill, 1)).collect(),
            ..test_clan(id, members[0])
        },
    );
    for &oid in members {
        world.player_mut(oid).clan_id = id;
    }
}

/// Registers clan skill `id` (level 1, no other cost or gate) for a clan of
/// level 3 and members of `social_class` and up.
fn register_pledge_skill(world: &mut World, id: i32, social_class: Option<u8>) {
    let skill = passive_clan_test_skill(id);
    world.data.skill_data.insert_for_test(skill);
    let learn = PledgeSkillLearn {
        skill_id: id,
        skill_level: 1,
        get_level: 3,
        social_class,
        residencial: false,
        residence_ids: Vec::new(),
        level_up_sp: 0,
    };
    world.data.pledge_skill_trees.insert_for_test(learn, false);
}

/// Whether clan skill `id` is held and landed as an icon-less passive buff.
fn has_passive_buff(world: &World, oid: i32, id: i32) -> bool {
    let buffs = world.objects.get_component::<Buffs>(&oid);
    buffs.is_some_and(|b| b.0.iter().any(|x| x.skill_id == id && x.passive))
}

/// Skill 370 gated at HEIR (ordinal 3) and 371 at COUNT (8), given to a
/// level-8 clan of leader 3001 (pledge class 8 → social 9) and member 3002
/// (pledge class 5 → social 6), both online.
fn clan_given_two_skills() -> (World, db::CmdRx, i32, usize) {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    register_pledge_skill(&mut world, 370, Some(3));
    register_pledge_skill(&mut world, 371, Some(8));
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    drain_db(&mut db_rx);
    let clan_id = 0x3000_0055;
    level_8_clan(&mut world, clan_id, &[3001, 3002], &[]);
    let given = clans::give_clan_skills(&mut world, clan_id, false);
    (world, db_rx, clan_id, given)
}

/// `//give_clan_skills` (Java `adminGiveClanSkills`): the clan learns every
/// pledge skill it qualifies for at its level, and they persist.
#[test]
fn give_clan_skills_teaches_and_stores_what_the_clan_qualifies_for() {
    let (world, mut db_rx, clan_id, given) = clan_given_two_skills();
    assert_eq!(given, 2, "both level-3 pledge skills at clan level 8");
    let stored: Vec<_> = drain_db(&mut db_rx)
        .into_iter()
        .filter_map(|c| match c {
            db::DbCommand::SaveClanSkill {
                clan_id,
                skill_id,
                skill_level,
                ..
            } => Some((clan_id, skill_id, skill_level)),
            _ => None,
        })
        .collect();
    for id in [370, 371] {
        assert_eq!(world.clans[&clan_id].skills.get(&id), Some(&1), "{id}");
        assert!(stored.contains(&(clan_id, id, 1)), "{id}: {stored:?}");
    }
}

/// A clan skill applies to the online members its social class lets in, lands
/// as a passive buff and shows in the merged SkillList. Dispersing the clan
/// strips it again.
#[test]
fn clan_skills_reach_the_members_of_the_social_class_until_the_clan_goes() {
    let (mut world, _db_rx, clan_id, _) = clan_given_two_skills();
    for (who, oid, id, gets) in [
        ("leader", 3001, 370, true),
        ("leader", 3001, 371, true),
        ("member", 3002, 370, true),
        ("member", 3002, 371, false),
    ] {
        assert_eq!(has_clan_skill(&world, oid, id), gets, "{who}, {id}");
        assert_eq!(has_passive_buff(&world, oid, id), gets, "{who}, {id}: buff");
    }

    // The leader's merged SkillList (opcode 0x5F).
    let pkt = helpers::skill_list_packet(&world, 3001).expect("skill list");
    assert_eq!(pkt[0], 0x5F);
    let count_in_list = i32::from_le_bytes(pkt[1..5].try_into().unwrap());
    assert!(count_in_list >= 2, "it carries the 2 clan skills");

    clans::destroy_clan(&mut world, clan_id);
    for (oid, id) in [(3001, 370), (3001, 371), (3002, 370)] {
        assert!(!has_clan_skill(&world, oid, id), "{oid}, {id}: dispersed");
        assert!(!has_passive_buff(&world, oid, id), "{oid}, {id}: buff");
    }
}

/// `//give_clan_skills` self-heal: a clan carrying a residence skill (stored by
/// a pre-fix grant that read the wrong attribute) has it purged — removed from
/// the clan, reverted on online members, DB row deleted — while the grant
/// (re-)applies the real clan skills immediately and reports the clan's actual
/// skill count (not 0) even when it already owned them.
#[test]
fn give_clan_skills_purges_residence_and_reapplies() {
    use data::model::components::skills::ClanSkills;

    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    register_pledge_skill(&mut world, 370, Some(3));
    let residence_skill = passive_clan_test_skill(590);
    world.data.skill_data.insert_for_test(residence_skill);
    world.data.pledge_skill_trees.insert_for_test(
        PledgeSkillLearn {
            skill_id: 590,
            skill_level: 1,
            get_level: 4,
            social_class: None,
            residencial: true,
            residence_ids: Vec::new(),
            level_up_sp: 0,
        },
        false,
    );

    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain_db(&mut db_rx);
    let clan_id = 0x3000_0056;
    // The clan already "owns" 370 and a residence 590 (as a pre-fix grant left it),
    // and the residence skill is applied to the online leader.
    level_8_clan(&mut world, clan_id, &[3001], &[370, 590]);
    world.objects.add_components(
        &3001,
        ClanSkills(rustc_hash::FxHashMap::from_iter([(590, 1)])),
    );

    let count = clans::give_clan_skills(&mut world, clan_id, false);

    // Residence skill purged from the clan and the member; real skill re-applied.
    assert!(
        !world.clans[&clan_id].skills.contains_key(&590),
        "residence skill purged from clan"
    );
    assert!(
        world.clans[&clan_id].skills.contains_key(&370),
        "clan skill kept"
    );
    let leader_skills = world.comp::<ClanSkills>(3001);
    assert!(
        !leader_skills.0.contains_key(&590),
        "residence skill reverted on the member"
    );
    assert!(
        leader_skills.0.contains_key(&370),
        "real clan skill applied immediately (no relog)"
    );
    // DB row deleted so a relog can't re-apply it.
    let cmds = drain_db(&mut db_rx);
    assert!(cmds.iter().any(|c| matches!(c, db::DbCommand::DeleteClanSkill { clan_id: c, skill_id: 590 } if *c == clan_id)), "residence DB row deleted");
    // Saturated clan still reports its real (non-residence) skill count, not 0.
    assert_eq!(count, 1, "reports the clan's applied skill count");
}

/// `Max{Hp,Mp,Cp}Finalizer`: the buff `mul`/`add` modifiers apply as
/// `mul·(base·statBonus) + add`, with equipped-item bonuses added *after* the
/// mul (Java doesn't scale item bonuses by the buff). Regression for the G7 gap
/// where these finalizers ignored buff modifiers entirely.
#[test]
fn max_vitals_finalizers_apply_buff_modifiers() {
    use data::model::components::stats::StatModifiers;
    use data::model::stats::Stat;

    let (world, _db_rx, _link_rx) = quest_test_world();
    let t = world.data.player_templates.get(0).cloned().unwrap();
    let mut mods = StatModifiers::default();
    mods.mul.insert(Stat::MaxHp, 1.5);
    mods.add.insert(Stat::MaxHp, 100.0);
    mods.mul.insert(Stat::MaxMp, 2.0);
    mods.mul.insert(Stat::MaxCp, 1.2);

    let hp_base = t.base_hp_max(80) * world.data.stat_bonus.con_bonus(t.base_con);
    let mp_base = t.base_mp_max(80) * world.data.stat_bonus.men_bonus(t.base_men);
    let cp_base = t.base_cp_max(80) * world.data.stat_bonus.con_bonus(t.base_con);

    let base = data::model::components::stats::BaseStats::from_template(&t);
    let max_hp = |mods: &StatModifiers| {
        model::max_vitals::calc_max_hp(&world.data, &t, &base, 80, None, mods)
    };
    let hp = max_hp(&mods);
    let mp = model::max_vitals::calc_max_mp(&world.data, &t, &base, 80, None, &mods);
    let cp = model::max_vitals::calc_max_cp(&world.data, &t, &base, 80, &mods);
    assert!(
        (hp - (1.5 * hp_base + 100.0)).abs() < 1e-6,
        "MaxHp = mul*base + add"
    );
    assert!((mp - (2.0 * mp_base)).abs() < 1e-6, "MaxMp = mul*base");
    assert!((cp - (1.2 * cp_base)).abs() < 1e-6, "MaxCp = mul*base");
    // Empty mods leave the base untouched (mul=1, add=0).
    assert!((max_hp(&StatModifiers::default()) - hp_base).abs() < 1e-6);
}

/// The admin `//superhaste 4` case: a buff with a percent `MaxMp` effect must
/// raise the MP bar through the active-buff path (`apply_skill_effects` →
/// `recompute_max_vitals`). This is the modifier that was missing from the
/// Archmage's MP (Java applied it, Rust didn't recompute the vitals for it).
#[test]
fn superhaste_maxmp_doubles_mp() {
    use data::model::skill::effects::{SkillEffect, StatModifierEffect};
    use data::model::stats::{Stat, StatModifierType};

    let (mut world, _db_rx, _link_rx) = quest_test_world();
    let haste = Skill {
        id: 92_702,
        level: 1,
        operate_type: OperateType::Toggle,
        abnormal_type: "TEST_HASTE".into(),
        effects: vec![SkillEffect::StatModifier(StatModifierEffect {
            stat: Stat::MaxMp,
            mode: StatModifierType::Per,
            amount: 100.0,
            ..Default::default()
        })],
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(haste.clone());

    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let max_mp = |world: &World| world.vitals(3001).max_mp;
    let base_mp = max_mp(&world);
    assert!(base_mp > 0);

    effects::apply_skill_effects(&mut world, 3001, 3001, &haste);
    assert_eq!(max_mp(&world), base_mp * 2, "+100 % doubles the bar");

    effects::handle_buff_expire(&mut world, 3001, haste.id);
    assert_eq!(max_mp(&world), base_mp, "and it shrinks back");
}

/// Login path: a passive skill in the character's book that carries a `MaxMp`
/// modifier (a mystic's MP passives — most of an Archmage's MP pool) is folded
/// into the vitals at load. Regression: `from_char` computed the vitals before
/// applying the passive skills, so the boosted MP never reached the first
/// `UserInfo` (the character showed only its base MP).
#[test]
fn passive_max_mp_skill_boosts_mp_at_login() {
    use data::model::components::stats::StatModifiers;
    use data::model::skill::effects::SkillEffect;
    use data::model::skill::target::OperateType;
    use data::model::stats::{Stat, StatModifierType};

    let (mut world, _db_rx, _link_rx) = quest_test_world();
    // A passive skill that doubles MaxMp (+100%), like a stacked mage MP passive.
    let mut s = passive_clan_test_skill(9001);
    s.operate_type = OperateType::Passive;
    s.effects = vec![SkillEffect::StatModifier(stat_modifier(
        Stat::MaxMp,
        StatModifierType::Per,
        100.0,
    ))];
    world.data.skill_data.insert_for_test(s);

    let t = world.data.player_templates.get(0).cloned().unwrap();
    let base_mp = model::max_vitals::calc_max_mp(
        &world.data,
        &t,
        &data::model::components::stats::BaseStats::from_template(&t),
        1,
        None,
        &StatModifiers::default(),
    );

    let mut chr = dummy_char(7001, "Mage");
    chr.skills = vec![(9001, 1, 0)];
    let bundle = Player::from_char(&world.data, &chr);
    assert_eq!(
        bundle.vitals.max_mp,
        (base_mp * 2.0) as i32,
        "passive MaxMp folded into max_mp at login"
    );
}

/// End-to-end: clan skills carrying `MaxHp`/`MaxMp`/`MaxCp` modifiers (Clan
/// Health / Clan Mind, the Archmage clan-leader case) now move the HP/MP/CP bar
/// immediately — `%` modifiers stack multiplicatively, flat ones add. Regression
/// for the bug where these clan skills applied as buffs but never changed the
/// vitals (the finalizers ignored the modifier maps).
#[test]
fn clan_skills_move_max_hp_mp_cp() {
    use data::model::components::stats::{PlayerVitals, StatModifiers};
    use data::model::skill::effects::SkillEffect;
    use data::model::stats::{Stat, StatModifierType};

    let (mut world, mut db_rx, _link_rx) = quest_test_world();

    // Skill 370: +100% MaxMp and +300 flat MaxHp. Skill 371: +50% MaxMp, +20% MaxCp.
    for (id, effs) in [
        (
            370,
            vec![
                (Stat::MaxMp, StatModifierType::Per, 100.0),
                (Stat::MaxHp, StatModifierType::Diff, 300.0),
            ],
        ),
        (
            371,
            vec![
                (Stat::MaxMp, StatModifierType::Per, 50.0),
                (Stat::MaxCp, StatModifierType::Per, 20.0),
            ],
        ),
    ] {
        register_pledge_skill(&mut world, id, None);
        let mut s = passive_clan_test_skill(id);
        s.effects = effs
            .into_iter()
            .map(|(stat, mode, amount)| {
                SkillEffect::StatModifier(stat_modifier(stat, mode, amount))
            })
            .collect();
        world.data.skill_data.insert_for_test(s);
    }

    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain_db(&mut db_rx);

    // Exact pre-buff maxima (empty modifier maps).
    let (base_hp, base_mp, base_cp) = {
        let p = world.player(3001);
        let t = world
            .data
            .player_templates
            .get(p.class_id)
            .cloned()
            .unwrap();
        let inv = Some(world.bag(3001));
        let none = StatModifiers::default();
        let base = data::model::components::stats::BaseStats::from_template(&t);
        (
            model::max_vitals::calc_max_hp(&world.data, &t, &base, p.level, inv, &none),
            model::max_vitals::calc_max_mp(&world.data, &t, &base, p.level, inv, &none),
            model::max_vitals::calc_max_cp(&world.data, &t, &base, p.level, &none),
        )
    };

    let clan_id = 0x3000_00AA;
    level_8_clan(&mut world, clan_id, &[3001], &[]);
    clans::give_clan_skills(&mut world, clan_id, false);

    let v = *world.vitals(3001);
    let pv = *world.comp::<PlayerVitals>(3001);
    // MaxMp: two % buffs stack multiplicatively (2.0 * 1.5 = 3.0).
    assert_eq!(
        v.max_mp,
        (base_mp * 3.0) as i32,
        "MaxMp % buffs stacked onto the bar"
    );
    // MaxHp: flat +300.
    assert_eq!(
        v.max_hp,
        (base_hp + 300.0) as i32,
        "flat MaxHp buff applied"
    );
    // MaxCp: +20%.
    assert_eq!(pv.max_cp, (base_cp * 1.2) as i32, "MaxCp % buff applied");
}

/// Siege/leader skills (Java `SiegeManager.addSiegeSkills`): a clan leader gains
/// Build Headquarters (247) + Imprint of Light/Darkness (19034/19035) once the
/// clan reaches level 5, the two Outpost skills (844/845) only with a castle;
/// regular members get none. Delivered through the transient [`ClanSkills`]
/// channel so they show in the merged SkillList without persisting.
#[test]
fn siege_skills_granted_to_level5_clan_leader_only() {
    let (mut world, _db_rx, _link_rx) = quest_test_world();
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    let clan_id = 0x3000_0077;
    level_8_clan(&mut world, clan_id, &[3001, 3002], &[]);
    world.clans.get_mut(&clan_id).unwrap().level = 4;

    // Level 4: below the siege min level — the leader gets no siege skills.
    clans::on_enter_world(&mut world, 1, 3001);
    assert!(
        !has_clan_skill(&world, 3001, 247),
        "no siege skills below clan level 5"
    );

    // Reaching level 5 grants the three core siege skills to the online leader.
    clans::set_clan_level(&mut world, clan_id, 5);
    for id in [247, 19034, 19035] {
        assert!(
            has_clan_skill(&world, 3001, id),
            "leader gains siege skill {id} at clan level 5"
        );
    }
    // A regular member never gets siege skills.
    clans::on_enter_world(&mut world, 2, 3002);
    assert!(
        !has_clan_skill(&world, 3002, 247),
        "non-leader member gets no siege skills"
    );

    // A castle adds nothing: Salvation's siege set has no Outpost skills.
    world.clans.get_mut(&clan_id).unwrap().castle_id = 3;
    clans::on_enter_world(&mut world, 1, 3001);
    assert!(!has_clan_skill(&world, 3001, 844) && !has_clan_skill(&world, 3001, 845));

    // Back below level 5: the online leader loses them (`removeSiegeSkills`).
    clans::set_clan_level(&mut world, clan_id, 4);
    for id in [247, 19034, 19035] {
        assert!(
            !has_clan_skill(&world, 3001, id),
            "siege skill {id} removed"
        );
    }

    // A leader change at level 5 moves them to the new leader.
    clans::set_clan_level(&mut world, clan_id, 5);
    assert!(clans::force_new_leader(&mut world, clan_id, 3002));
    assert!(!has_clan_skill(&world, 3001, 247), "ex-leader loses them");
    assert!(has_clan_skill(&world, 3002, 247), "new leader gains them");
}

/// A member logging in re-derives the clan's skills (Java `addSkillEffects` on
/// enter-world), gated by social class — nothing is persisted on the player.
#[test]
fn clan_skills_reapply_on_member_login() {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    register_pledge_skill(&mut world, 370, Some(3));
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain_db(&mut db_rx);
    let clan_id = 0x3000_0066;
    // The clan already knows skill 370 (as if loaded from clan_skills).
    level_8_clan(&mut world, clan_id, &[3001], &[370]);

    // Simulate the leader's login → clan skills re-applied from the clan.
    clans::on_enter_world(&mut world, 1, 3001);
    assert!(
        has_clan_skill(&world, 3001, 370),
        "clan skills re-derived on login"
    );
    // Nothing was written to the player's own persisted skill book.
    assert!(
        world
            .objects
            .get_component::<SkillBook>(&3001)
            .is_some_and(|b| !b.0.contains_key(&370)),
        "clan skill is transient — never in the persisted SkillBook"
    );
}

/// Java has no PLEDGE learn: `RequestAcquireSkill`'s switch has no PLEDGE arm
/// (warning default) and nothing serves a `learn_clan_skills` bypass; clan
/// skills come from `RequestExPledgeMasterySet`. `RequestAcquireSkillInfo`
/// does answer PLEDGE, leader-only and behind the trainer gate.
#[test]
fn pledge_skill_has_info_but_no_learn() {
    use crate::game_loop::skills::acquire::handle_request_acquire_skill_info;
    use data::model::components::player::LastFolkNpc;

    const PLEDGE: i32 = 2;
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    add_test_npc(&mut world, NPC_OID, 30026, "VillageMaster", 5, 100, 0, 0);
    world
        .data
        .skill_data
        .insert_for_test(passive_clan_test_skill(370));
    world.data.pledge_skill_trees.insert_for_test(
        PledgeSkillLearn {
            skill_id: 370,
            skill_level: 1,
            get_level: 3,
            social_class: None,
            residencial: false,
            residence_ids: Vec::new(),
            level_up_sp: 1_500,
        },
        false,
    );
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b_rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001, 3002]);
    world.clans.get_mut(&5000).unwrap().level = 3;
    world.clans.get_mut(&5000).unwrap().reputation_score = 10_000;
    drain_db(&mut db_rx);

    // No `learn_clan_skills` bypass.
    bypass(&mut world, 1, &format!("npc_{NPC_OID}_learn_clan_skills"));
    assert!(
        !drain(&mut a_rx).iter().any(|p| is_ex(p, 0xFA)),
        "no pledge list"
    );

    // The info: nothing without a trainer, then the cost for the leader only.
    // (The bypass above made the NPC the last one talked to; forget it.)
    world.objects.remove_component::<LastFolkNpc>(&3001);
    world.objects.remove_component::<LastFolkNpc>(&3002);
    handle_request_acquire_skill_info(&world, 1, 370, 1, PLEDGE);
    assert!(drain(&mut a_rx).is_empty());
    world.objects.add_components(&3001, LastFolkNpc(NPC_OID));
    world.objects.add_components(&3002, LastFolkNpc(NPC_OID));
    handle_request_acquire_skill_info(&world, 1, 370, 1, PLEDGE);
    assert!(
        drain(&mut a_rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::ACQUIRE_SKILL_INFO)
    );
    handle_request_acquire_skill_info(&world, 2, 370, 1, PLEDGE);
    assert!(drain(&mut b_rx).is_empty());

    // The learn request does nothing.
    handle_request_acquire_skill(&mut world, 1, &acquire_skill_body(370, 1, PLEDGE));
    assert!(world.clans[&5000].skills.is_empty());
    assert_eq!(world.clans[&5000].reputation_score, 10_000);
}
