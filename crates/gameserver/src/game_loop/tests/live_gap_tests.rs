use super::*;
use crate::game_loop;
use data::model::components::skills::{Buffs, SkillBook};
use data::model::components::space::Position;
use data::model::skill::Skill;
use data::model::skill::condition::{CompanionKind, ResidenceType, SkillCondition};
use data::model::skill::effects::StatModifierEffect;
use data::model::skill::effects::{EscapeDest, SkillEffect};
use data::model::skill::target::{AffectObject, AffectScope, OperateType, TargetType};

const CASTER: i32 = 4101;
const CID: u32 = 1;

fn instant(id: i32, effect: SkillEffect) -> Skill {
    Skill {
        id,
        level: 1,
        name: format!("S{id}"),
        operate_type: OperateType::Active,
        target_type: TargetType::Self_,
        affect_scope: AffectScope::Single,
        affect_object: AffectObject::All,
        effects: vec![effect],
        ..Default::default()
    }
}

fn apply(world: &mut World, skill: &Skill, caster: i32, target: i32) {
    effects::apply_skill_effects(world, caster, target, skill);
}

/// Owning no residence makes a residence escape a town escape, not a refusal.
#[test]
fn a_residence_escape_lands_at_the_owned_one_or_in_town() {
    const CLAN: i32 = 77;
    use EscapeDest::{Castle, ClanHall};
    for (label, dest, owner, reputation, landing) in [
        ("hall owner", ClanHall, true, 0, (-100, -200)),
        ("no hall", ClanHall, false, 0, (5000, 6000)),
        ("castle owner", Castle, true, 0, (700, 800)),
        ("chaotic castle owner", Castle, true, -5, (900, 1000)),
        ("no castle", Castle, false, 0, (5000, 6000)),
    ] {
        let (mut world, ..) = cast_test_world();
        world.cfg.character.offset_on_teleport_enabled = false;
        world.cfg.character.max_offset_on_teleport = 0;
        with_town(&mut world);
        let _rx = ingame_player(&mut world, CID, CASTER, 0, 0, 0);
        world.player_mut(CASTER).reputation = reputation;
        if owner {
            world.player_mut(CASTER).clan_id = CLAN;
            if dest == ClanHall {
                let hall = hall(21, CLAN, (-100, -200, -300));
                world.clan_halls.insert(21, hall);
            } else {
                let clan = Clan {
                    castle_id: 3,
                    ..test_clan(CLAN, 0)
                };
                world.clans.insert(CLAN, clan);
            }
        }
        world.data.residence_restart_points.insert(
            3,
            data::castle_zone_data::CastleRespawnPoints {
                spawn: vec![(700, 800, 10)],
                chaotic: vec![(900, 1000, 10)],
                ..Default::default()
            },
        );

        let skill = instant(2040, SkillEffect::Escape { dest });
        apply(&mut world, &skill, CASTER, CASTER);
        assert_eq!(pos(&world, CASTER), landing, "{label}");
    }
}

#[test]
fn dispel_all_strips_every_buff_but_spares_the_irreplacable_ones() {
    let (mut world, ..) = cast_test_world();
    let _rx = ingame_player(&mut world, CID, CASTER, 0, 0, 0);

    // `<irreplaceableBuff>` is folded into `stay_after_death`.
    for (id, stays) in [(9401, false), (9402, true)] {
        let mut s = instant(id, SkillEffect::StatModifier(StatModifierEffect::default()));
        s.abnormal_type = format!("T{id}");
        s.abnormal_time = 600;
        s.is_continuous = true;
        s.stay_after_death = stays;
        s.target_type = TargetType::Target;
        world.data.skill_data.insert_for_test(s.clone());
        apply(&mut world, &s, CASTER, CASTER);
    }
    let before = world
        .objects
        .get_component::<Buffs>(&CASTER)
        .map_or(0, |b| b.0.iter().filter(|x| !x.passive).count());
    assert_eq!(before, 2, "both buffs landed");

    let cancel = instant(4177, SkillEffect::DispelAll);
    apply(&mut world, &cancel, CASTER, CASTER);

    let left: Vec<i32> = live_buffs(&world, CASTER);
    assert_eq!(left, vec![9402], "only the irreplacable buff survives");
}

#[test]
fn give_sp_credits_the_living_only() {
    let (mut world, ..) = cast_test_world();
    let _rx = ingame_player(&mut world, CID, CASTER, 0, 0, 0);
    let skill = instant(2167, SkillEffect::GiveSp { sp: 5_000 });
    for (dead, gain) in [(false, 5_000), (true, 0)] {
        world.vitals_mut(CASTER).dead = dead;
        let before = world.player(CASTER).sp;
        apply(&mut world, &skill, CASTER, CASTER);
        assert_eq!(world.player(CASTER).sp - before, gain, "dead: {dead}");
    }
}

#[test]
fn set_skill_grants_the_skill_and_never_downgrades_it() {
    let (mut world, ..) = cast_test_world();
    let _rx = ingame_player(&mut world, CID, CASTER, 0, 0, 0);
    for level in [1, 3] {
        world
            .data
            .skill_data
            .insert_for_test(dist::skills().get(1405, level).unwrap().clone());
    }

    for (book, skill_level, what) in [
        (9216, 3, "Divine Inspiration granted at the book's level"),
        (9214, 1, "the higher level is kept"),
    ] {
        let effect = SkillEffect::SetSkill {
            skill_id: 1405,
            skill_level,
        };
        apply(&mut world, &instant(book, effect), CASTER, CASTER);
        assert_eq!(
            world
                .objects
                .get_component::<SkillBook>(&CASTER)
                .and_then(|b| b.0.get(&1405).copied()),
            Some(3),
            "{what}"
        );
    }
}

fn refuses(world: &World, caster: i32, skill: &Skill, target: i32) -> bool {
    conditions::check_cast(world, caster, skill, target).is_err()
}

#[test]
fn op_home_gates_on_actually_owning_the_residence() {
    let (mut world, ..) = cast_test_world();
    let _rx = ingame_player(&mut world, CID, CASTER, 0, 0, 0);
    let mut skill = instant(
        2177,
        SkillEffect::Escape {
            dest: EscapeDest::ClanHall,
        },
    );
    skill.conditions = vec![SkillCondition::Home {
        residence: ResidenceType::ClanHall,
    }];

    assert!(refuses(&world, CASTER, &skill, CASTER), "no clan, no hall");

    world.player_mut(CASTER).clan_id = 77;
    assert!(
        refuses(&world, CASTER, &skill, CASTER),
        "a clan without a hall is still refused"
    );

    world
        .clan_halls
        .insert(21, hall(21, 77, (-100, -200, -300)));
    assert!(
        !refuses(&world, CASTER, &skill, CASTER),
        "hall owner passes"
    );
}

#[test]
fn op_alignment_reads_the_casters_reputation() {
    let (mut world, ..) = cast_test_world();
    let _rx = ingame_player(&mut world, CID, CASTER, 0, 0, 0);
    let mut lawful = instant(
        2213,
        SkillEffect::Escape {
            dest: EscapeDest::Town,
        },
    );
    lawful.conditions = vec![SkillCondition::Alignment {
        affect: model::skill::AffectType::Caster,
        chaotic: false,
    }];

    assert!(!refuses(&world, CASTER, &lawful, CASTER), "clean player");
    world.player_mut(CASTER).reputation = -1;
    assert!(refuses(&world, CASTER, &lawful, CASTER), "a PK is refused");
}

#[test]
fn op_skill_matches_an_exact_level_on_the_casters_own_book() {
    let (mut world, ..) = cast_test_world();
    let _rx = ingame_player(&mut world, CID, CASTER, 0, 0, 0);
    let mut book = instant(
        9217,
        SkillEffect::SetSkill {
            skill_id: 1405,
            skill_level: 4,
        },
    );
    book.conditions = vec![SkillCondition::SkillKnown {
        skill_id: 1405,
        skill_level: 4,
        has_learned: false,
    }];

    assert!(!refuses(&world, CASTER, &book, CASTER));
    world.comp_mut::<SkillBook>(CASTER).0.insert(1405, 3);
    assert!(!refuses(&world, CASTER, &book, CASTER));
    world.comp_mut::<SkillBook>(CASTER).0.insert(1405, 4);
    assert!(refuses(&world, CASTER, &book, CASTER));
}

#[test]
fn op_companion_pet_requires_a_pet_target() {
    use super::servitor_tests::{OWNER, PANTHER, servitor_world, summoned_pet};
    let (mut world, ..) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let mut scroll = instant(2179, SkillEffect::DispelAll);
    scroll.target_type = TargetType::Target;
    scroll.conditions = vec![SkillCondition::Companion {
        kind: CompanionKind::Pet,
    }];
    assert!(
        refuses(&world, OWNER, &scroll, OWNER),
        "a player is not a pet"
    );
    let pet = summoned_pet(&mut world);
    assert!(!refuses(&world, OWNER, &scroll, pet), "the wolf is one");

    let (mut world, ..) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let servitor = game_loop::servitor::summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0)
        .expect("summoned");
    assert!(
        refuses(&world, OWNER, &scroll, servitor),
        "a servitor is not a pet"
    );
}

#[test]
fn grow_swaps_the_npc_collision_cylinder_and_restores_it() {
    use crate::game_loop;
    use data::model::components::space::Collision;
    // Registered before `add_test_npc`, so that the default template does not
    // overwrite it.
    const NPC: i32 = 20588;
    // NPC object ids start at `FIRST_NPC_OBJECT_ID`; with a player-range id the
    // NPC is treated as a player and the buff never lands.
    const MOB: i32 = game_loop::npc::FIRST_NPC_OBJECT_ID + 501;

    let (mut world, ..) = cast_test_world();
    {
        let mut tpl = data::npc_data::default_template(NPC);
        tpl.type_name = "Monster".into();
        tpl.level = 40;
        tpl.base_hp_max = 100.0;
        tpl.base_mp_max = 50.0;
        tpl.collision_radius = 12.0;
        tpl.collision_height = 24.0;
        tpl.collision_radius_grown = 14.5;
        tpl.collision_height_grown = 28.8;
        world.data.npc_data.insert_for_test(tpl);
    }
    add_test_npc(&mut world, MOB, NPC, "Monster", 40, 0, 0, 0);
    // `Npc::for_test` hard-codes its collision cylinder; a real spawn takes the
    // template's.
    {
        let c = world.comp_mut::<Collision>(MOB);
        c.radius = 12.0;
        c.height = 24.0;
    }

    let mut might = instant(4028, SkillEffect::Grow);
    might.abnormal_type = "PA_UP".into();
    might.abnormal_time = 300;
    might.is_continuous = true;
    might.target_type = TargetType::Target;
    world.data.skill_data.insert_for_test(might.clone());

    apply(&mut world, &might, MOB, MOB);
    let c = *world.comp::<Collision>(MOB);
    assert_eq!((c.radius, c.height), (14.5, 28.8), "grown while buffed");

    effects::handle_buff_expire(&mut world, MOB, 4028);
    let c = *world.comp::<Collision>(MOB);
    assert_eq!((c.radius, c.height), (12.0, 24.0), "restored on exit");
}

#[test]
fn teleport_to_target_puts_the_caster_behind_its_target() {
    const MOB: i32 = game_loop::npc::FIRST_NPC_OBJECT_ID + 601;
    let (mut world, ..) = cast_test_world();
    add_test_npc(&mut world, MOB, 21524, "Monster", 60, 3000, 0, 0);
    let _rx = ingame_player(&mut world, CID, CASTER, 0, 0, 0);
    world
        .objects
        .get_component_mut::<Position>(&CASTER)
        .unwrap()
        .heading = 0;

    let skill = instant(4671, SkillEffect::TeleportToTarget);
    apply(&mut world, &skill, MOB, CASTER);

    let (x, y) = pos(&world, MOB);
    assert_eq!((x, y), (-25, 0), "25 units behind a target facing +x");
    assert_eq!(pos(&world, CASTER), (0, 0));
}

#[test]
fn the_appearance_potions_change_the_head_and_say_so() {
    use data::model::skill::effects::AppearancePart;

    let (mut world, ..) = cast_test_world();
    let mut rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
    drain(&mut rx);

    for (part, value, read) in [
        (AppearancePart::Face, 2, 0usize),
        (AppearancePart::HairStyle, 3, 1),
        (AppearancePart::HairColor, 1, 2),
    ] {
        let skill = instant(2122, SkillEffect::ChangeAppearance { part, value });
        apply(&mut world, &skill, CASTER, CASTER);
        let p = world.player(CASTER);
        let got = [p.face, p.hair_style, p.hair_color][read];
        assert_eq!(got, value, "{part:?} written");
    }
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == network::user_info::OPCODE_USER_INFO),
        "the change is broadcast"
    );
}

#[test]
fn a_clan_message_effect_reaches_every_online_member() {
    let (mut world, ..) = cast_test_world();
    let mut a_rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let mut b_rx = ingame_caster(&mut world, CID + 1, CASTER + 1, 20, 0);
    let mut clan = test_clan(90, 0);
    // The message walks the clan roster, so both must be on it, not just carry
    // the clan id.
    clan.members = [CASTER, CASTER + 1]
        .iter()
        .map(|&oid| clan_member_p(oid))
        .collect();
    world.clans.insert(90, clan);
    for oid in [CASTER, CASTER + 1] {
        world.player_mut(oid).clan_id = 90;
    }
    drain(&mut a_rx);
    drain(&mut b_rx);

    let skill = instant(
        3632,
        SkillEffect::SendSystemMessageToClan { message_id: 1524 },
    );
    apply(&mut world, &skill, CASTER, CASTER);

    assert!(has_system_message(&drain(&mut a_rx), 1524), "the caster");
    assert!(has_system_message(&drain(&mut b_rx), 1524), "and the clan");
}

#[test]
fn the_vitality_consume_rate_scales_only_the_loss() {
    use data::model::stats::Stat;

    let (mut world, ..) = cast_test_world();
    let _rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
    world.cfg.character.enable_vitality = true;
    world.cfg.rates.rate_vitality_lost = 1.0;
    world.cfg.rates.rate_vitality_gain = 1.0;

    for (rate, change, left, what) in [
        (None, -1000, 9_000, "no buff: the loss lands in full"),
        (Some(0.5), -1000, 9_500, "-50 %: half of it"),
        (Some(0.5), 1000, 11_000, "the rate is loss-only"),
        (Some(0.0), -1000, 10_000, "no consumption at all"),
    ] {
        if let Some(rate) = rate {
            set_mul_modifier(&mut world, CASTER, Stat::VitalityConsumeRate, rate);
        }
        world.player_mut(CASTER).vitality_points = 10_000;
        crate::game_loop::character::vitality::update_vitality_points(
            &mut world, CASTER, change, true, true,
        );
        assert_eq!(vitality_of(&world, CASTER), left, "{what}");
    }
}
