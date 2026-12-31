use super::*;
use network::server_packets::CharInfoState;

#[track_caller]
fn npc_info_sent_to_newcomer(world: &mut World, observer: i32) -> Vec<u8> {
    let mut rx = ingame_caster(world, 9, observer, 0, 0);
    drain(&mut rx);
    visibility::on_enter_world(world, 9, observer);
    packet_of(&drain(&mut rx), server_packets::opcodes::NPC_INFO).to_vec()
}

fn stun_with_swirl(id: i32) -> Skill {
    let block = SkillEffect::BlockActions {
        allowed_skills: vec![],
    };
    let mut stun = cc_skill(id, block, "STUN_VIS");
    stun.abnormal_visuals = vec![7];
    stun
}

#[test]
fn visual_effects_fold_over_buffs_and_clear() {
    use crate::game_loop::skills::abnormal::visual_effects;

    let (mut world, _db, _l) = cc_world();
    let stun_vis = stun_with_swirl(9320);
    let mut poison_a = cc_skill(9321, SkillEffect::Root, "POISON_A");
    poison_a.abnormal_visuals = vec![2];
    let mut poison_b = cc_skill(9322, SkillEffect::Root, "POISON_B");
    poison_b.abnormal_visuals = vec![2];
    for sk in [stun_vis, poison_a, poison_b] {
        world.data.skill_data.insert_for_test(sk);
    }
    let _rx = caster_and_victim(&mut world);

    assert!(
        visual_effects(&world, VICTIM).is_empty(),
        "nothing showing to begin with"
    );

    land(&mut world, CASTER, VICTIM, 9320);
    assert_eq!(
        visual_effects(&world, VICTIM),
        vec![7],
        "the stun swirl shows"
    );

    land(&mut world, CASTER, VICTIM, 9321);
    land(&mut world, CASTER, VICTIM, 9322);
    let vis = visual_effects(&world, VICTIM);
    assert!(
        vis.contains(&7) && vis.contains(&2),
        "both visuals show: {vis:?}"
    );
    assert_eq!(
        vis.iter().filter(|&&v| v == 2).count(),
        1,
        "de-duplicated: {vis:?}"
    );

    effects::handle_buff_expire(&mut world, VICTIM, 9320);
    let vis = visual_effects(&world, VICTIM);
    assert!(
        !vis.contains(&7) && vis.contains(&2),
        "only the stun's visual went: {vis:?}"
    );
}

#[test]
fn char_info_carries_the_visual_list() {
    let (mut world, _db, _l) = cc_world();
    world.data.skill_data.insert_for_test(stun_with_swirl(9323));
    let _rx = caster_and_victim(&mut world);

    let visuals_of = |world: &World| {
        let v = model::PlayerView::of(&world.objects, VICTIM).expect("view");
        server_packets::char_info(
            &v,
            &abnormal::visual_effects(world, VICTIM),
            &[],
            &CharInfoState::default(),
        )
    };

    let before = visuals_of(&world);
    let tail = &before[before.len() - 7..];
    assert_eq!(tail[..4], 0i32.to_le_bytes(), "nothing showing yet");

    land(&mut world, CASTER, VICTIM, 9323);
    let after = visuals_of(&world);
    assert_eq!(after.len(), before.len() + 2, "longer by one id");
    let tail = &after[after.len() - 9..];
    assert_eq!(tail[..4], 1i32.to_le_bytes(), "one visual");
    assert_eq!(tail[4..6], 7i16.to_le_bytes(), "the stun swirl");
}

#[test]
fn buffs_without_a_visual_send_no_visual_packet() {
    let (mut world, _db, _l) = cc_world();
    let (_out, mut vout) = caster_and_victim(&mut world);
    drain(&mut vout);

    let buff = skill_by_id(&world, 1068, 1).expect("might");
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &buff);

    let pkts = drain(&mut vout);
    assert!(
        !got(
            &pkts,
            server_packets::opcodes::EX_USER_INFO_ABNORMAL_VISUAL_EFFECT
        ),
        "a visual-less buff pushes no ExUserInfoAbnormalVisualEffect"
    );
}

fn mob_info(world: &World, visuals: &[i16]) -> Vec<u8> {
    let v = model::npc::NpcView::of(&world.objects, NPC_OID).expect("a live mob");
    let t = v.npc.template(&world.data).expect("its template");
    server_packets::npc_info(&v, t, &world.cfg.npc, &world.cfg.champion, visuals, None)
}

#[test]
fn npc_info_carries_the_mobs_abnormal_visuals() {
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 60, 0, 0);

    let build = |world: &World| mob_info(world, &abnormal::visual_effects(world, NPC_OID));

    let clean = build(&world);

    world.data.skill_data.insert_for_test({
        let mut s = cc_skill(9330, SkillEffect::Root, "STUN");
        s.abnormal_visuals = vec![1];
        s
    });
    land(&mut world, CASTER, NPC_OID, 9330);
    assert_eq!(
        abnormal::visual_effects(&world, NPC_OID),
        vec![1],
        "the mob really is carrying a visual"
    );

    let stunned = build(&world);
    assert!(
        stunned.len() > clean.len(),
        "the ABNORMALS block adds a count plus one short: {} vs {}",
        stunned.len(),
        clean.len()
    );
    assert_eq!(
        stunned.len() - clean.len(),
        4,
        "an i16 count and one i16 id"
    );
    let tail = &stunned[stunned.len() - 4..];
    assert_eq!(i16::from_le_bytes([tail[0], tail[1]]), 1, "one effect");
    assert_eq!(i16::from_le_bytes([tail[2], tail[3]]), 1, "its client id");

    let sent = npc_info_sent_to_newcomer(&mut world, 3099);
    assert_eq!(
        sent.len(),
        stunned.len(),
        "the observer's NpcInfo carries the abnormal block too"
    );
}

#[test]
fn npc_info_carries_the_team_and_display_effect() {
    use data::model::npc::Npc;

    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 60, 0, 0);

    let build = |world: &World| mob_info(world, &[]);
    let clean = build(&world);

    world.comp_mut::<Npc>(NPC_OID).team = 1;
    let teamed = build(&world);
    assert_eq!(teamed.len() - clean.len(), 1, "the TEAM block is one byte");

    world.comp_mut::<Npc>(NPC_OID).display_effect = 3;
    let both = build(&world);
    assert_eq!(
        both.len() - teamed.len(),
        4,
        "the DISPLAY_EFFECT block is four"
    );

    {
        let n = world.comp_mut::<Npc>(NPC_OID);
        n.team = 0;
        n.display_effect = 0;
    }
    assert_eq!(build(&world).len(), clean.len(), "defaults emit nothing");

    {
        let n = world.comp_mut::<Npc>(NPC_OID);
        n.team = 2;
        n.display_effect = 7;
    }
    let sent = npc_info_sent_to_newcomer(&mut world, 3098);
    assert_eq!(
        sent.len(),
        clean.len() + 5,
        "a late observer gets both blocks"
    );
}

#[test]
fn a_self_continuous_skills_debuff_shows_no_icon_to_its_victim() {
    const BOTH_HALVES: i32 = 9336;
    const NO_SELF_EFFECTS: i32 = 9337;
    const ORDINARY: i32 = 9338;
    let (mut world, _db, _l) = cc_world();
    for (id, abnormal, self_continuous, self_effects) in [
        (BOTH_HALVES, "BOTH", true, vec![SkillEffect::Root]),
        (NO_SELF_EFFECTS, "NO_SELF", true, vec![]),
        (ORDINARY, "ORDINARY", false, vec![SkillEffect::Root]),
    ] {
        let mut s = cc_skill(id, SkillEffect::Root, abnormal);
        s.self_continuous = self_continuous;
        s.self_effects = self_effects;
        world.data.skill_data.insert_for_test(s);
    }
    let _rx = caster_and_victim(&mut world);

    let mut displayed = |skill: i32, on: i32| {
        land(&mut world, CASTER, on, skill);
        buff_of(&world, on, skill).map(|b| b.displayed)
    };
    assert_eq!(
        displayed(BOTH_HALVES, VICTIM),
        Some(false),
        "the victim bears it without an icon"
    );
    assert_eq!(
        displayed(BOTH_HALVES, CASTER),
        Some(true),
        "the caster sees their own half"
    );
    assert_eq!(
        displayed(NO_SELF_EFFECTS, VICTIM),
        Some(true),
        "without self effects the victim sees it"
    );
    assert_eq!(
        displayed(ORDINARY, VICTIM),
        Some(true),
        "and any other buff"
    );
}

#[test]
fn a_hidden_buff_is_absent_from_the_icon_row_and_the_visuals() {
    use data::model::components::skills::Buffs;
    use data::model::skill::BuffSlot;
    use data::model::skill::active_buff::ActiveBuff;

    let buff = |displayed: bool| ActiveBuff {
        skill_id: 321,
        abnormal_type_client_id: 7,
        slot: BuffSlot::Uncapped,
        expires_at_tick: 1000,
        displayed,
        abnormal_visuals: vec![13],
        ..test_buff()
    };

    let row = |displayed: bool| {
        let pkt =
            network::enter_world::abnormal_status_update(&Buffs(vec![buff(displayed)]), &[], 0);
        i16::from_le_bytes([pkt[1], pkt[2]])
    };
    assert_eq!(row(true), 1, "a displayed buff occupies a row");
    assert_eq!(row(false), 0, "a hidden one occupies none");

    let (mut world, _db, _l) = cc_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    world
        .objects
        .add_components(&CASTER, Buffs(vec![buff(true)]));
    assert_eq!(abnormal::visual_effects(&world, CASTER), vec![13]);
    world
        .objects
        .add_components(&CASTER, Buffs(vec![buff(false)]));
    assert!(
        abnormal::visual_effects(&world, CASTER).is_empty(),
        "a hidden buff shows the effected no visual either"
    );
}

#[test]
fn a_slowed_mob_is_shown_again() {
    let (mut world, _db, _l) = cc_world();
    let mut rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 60, 0, 0);
    world.data.skill_data.insert_for_test(cc_skill(
        9331,
        SkillEffect::StatModifier(data::model::skill::effects::StatModifierEffect {
            stat: data::model::stats::Stat::RunSpeed,
            amount: -50.0,
            mode: data::model::stats::StatModifierType::Diff,
            ..Default::default()
        }),
        "SPEED_DOWN",
    ));
    drain(&mut rx);
    land(&mut world, CASTER, NPC_OID, 9331);
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::NPC_INFO),
        "the viewer is told about the new speed"
    );
}
