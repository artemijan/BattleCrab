//! `skillTargetReconsider` (G21 slice 8): a support mob heals/buffs its pack
//! instead of only itself.

use super::*;

use data::model::skill::effects::SkillEffect;
use data::npc_data::{AiType, MinionHolder};

const PLAYER: i32 = 2001;
const CID: u32 = 1;
const HEALER_ID: i32 = 45000;
const ALLY_ID: i32 = 45001;
const STRANGER_ID: i32 = 45002;
const HEAL_SKILL: i32 = 8600;
const BUFF_SKILL: i32 = 8601;

const HEALER: i32 = NPC_OID;
const ALLY: i32 = NPC_OID + 1;
const STRANGER: i32 = NPC_OID + 2;

fn support_skill(id: i32, effects: Vec<SkillEffect>, continuous: bool) -> Skill {
    Skill {
        id,
        name: format!("Support {id}"),
        is_continuous: continuous,
        target_type: TargetType::Target,
        magic_type: 1,
        magic_level: 1,
        // Positive effect points: a *good* skill, which is what routes it down
        // the faction branch rather than the aggro-list branch.
        effect_point: 100,
        cast_range: 600,
        effect_range: 900,
        abnormal_time: if continuous { 100 } else { 0 },
        abnormal_level: 1,
        abnormal_type: if continuous { "MIGHT" } else { "NONE" }.into(),
        effects,
        ..Default::default()
    }
}

fn template(id: i32, clans: &[&str], skills: &[(i32, i32)]) -> data::npc_data::NpcTemplate {
    let mut t = data::npc_data::default_template(id);
    t.type_name = "Monster".into();
    t.name = format!("Mob {id}");
    t.level = 20;
    t.base_hp_max = 1000.0;
    t.base_mp_max = 500.0;
    t.collision_radius = 10.0;
    // MAGE casts every think, so the tests aren't probabilistic.
    t.ai_type = AiType::Mage;
    t.clan_help_range = 500;
    t.clans = clans.iter().map(|s| s.to_string()).collect();
    t.skill_list = skills.to_vec();
    t.minions = Vec::<MinionHolder>::new();
    t
}

fn support_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    world.data.skill_data.insert_for_test(support_skill(
        HEAL_SKILL,
        vec![SkillEffect::Heal { power: 300.0 }],
        false,
    ));
    world.data.skill_data.insert_for_test(support_skill(
        BUFF_SKILL,
        vec![SkillEffect::StatModifier(test_stat_modifier_effect())],
        true,
    ));
    world.data.npc_data.insert_for_test(template(
        HEALER_ID,
        &["ORC"],
        &[(HEAL_SKILL, 1), (BUFF_SKILL, 1)],
    ));
    world
        .data
        .npc_data
        .insert_for_test(template(ALLY_ID, &["ORC"], &[]));
    world
        .data
        .npc_data
        .insert_for_test(template(STRANGER_ID, &["LIZARDMAN"], &[]));
    world.data.npc_ai_skills =
        data::npc_ai_skills::NpcAiSkillIndex::build(&world.data.npc_data, &world.data.skill_data)
            .into();
    world.next_npc_object_id = STRANGER + 1;
    (world, db, l)
}

/// Place the healer plus an optional companion, and engage the healer so
/// `try_cast` runs with a live target.
fn scene(world: &mut World, companion_id: Option<i32>, companion_oid: i32, companion_x: i32) {
    add_test_npc(world, HEALER, HEALER_ID, "Monster", 20, 0, 0, 0);
    if let Some(cid) = companion_id {
        add_test_npc(world, companion_oid, cid, "Monster", 20, companion_x, 0, 0);
        let v = world.vitals_mut(companion_oid);
        v.max_hp = 1000;
        v.cur_hp = 1000.0;
    }
    {
        let v = world.vitals_mut(HEALER);
        v.max_hp = 1000;
        v.max_mp = 500;
        v.cur_hp = 1000.0;
        v.cur_mp = 500.0;
    }
    add_hate(world, HEALER, PLAYER, 100.0, 50.0);
    ai_intention_test(world, HEALER, NpcIntention::Attack);
}

fn wound(world: &mut World, oid: i32, cur_hp: f64) {
    let v = world.vitals_mut(oid);
    v.max_hp = 1000;
    v.cur_hp = cur_hp;
}

/// Who is the healer currently casting at?
fn cast_target(world: &World) -> Option<i32> {
    world
        .objects
        .get_component::<Casting>(&HEALER)
        .map(|c| c.0.target_object_id)
}

// ---------------------------------------------------------------------------

/// Whom a hurt pack's healer heals: whoever of its faction within Java's 2000
/// reconsider range is worst off, itself included. Its own faction only: Java's
/// candidate set is *every* visible creature, and its auto-attackable filter
/// sits inside the `isContinuous()` branch, so as written a mob would heal the
/// player fighting it. Here that player is the worst off in every row.
#[test]
fn a_healer_heals_the_worst_off_of_its_faction() {
    /// A clan member of the healer's, or a LIZARDMAN.
    struct Mate {
        npc_id: i32,
        x: i32,
        hp: f64,
    }
    let mate = |npc_id, x, hp| Mate { npc_id, x, hp };
    const ORC: &[&str] = &["ORC"];
    const NO_CLAN: &[&str] = &[];
    // Out of 1000 HP: at 5 % the heal chance is 142 %, certain.
    for (what, clans, healer_hp, mates, want) in [
        (
            "a wounded ally, not itself",
            ORC,
            1000.0,
            vec![mate(ALLY_ID, 200, 50.0)],
            ALLY,
        ),
        (
            "the lowest HP percentage of several",
            ORC,
            1000.0,
            vec![mate(ALLY_ID, 200, 400.0), mate(ALLY_ID, 250, 60.0)],
            STRANGER,
        ),
        (
            "itself when it is worst off",
            ORC,
            40.0,
            vec![mate(ALLY_ID, 200, 900.0)],
            HEALER,
        ),
        (
            "no other faction",
            ORC,
            500.0,
            vec![mate(STRANGER_ID, 200, 50.0)],
            HEALER,
        ),
        ("never the player", ORC, 500.0, vec![], HEALER),
        (
            "no one out of range",
            ORC,
            500.0,
            vec![mate(ALLY_ID, 5000, 50.0)],
            HEALER,
        ),
        // Most mobs declare no faction at all.
        (
            "a clanless one only itself",
            NO_CLAN,
            500.0,
            vec![mate(ALLY_ID, 200, 50.0)],
            HEALER,
        ),
    ] {
        let (mut world, _db, _l) = support_world();
        let mut healer = world.data.npc_data.get(HEALER_ID).unwrap().clone();
        healer.clans = clans.iter().map(|s| s.to_string()).collect();
        world.data.npc_data.insert_for_test(healer);
        let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
        scene(&mut world, None, ALLY, 0);
        wound(&mut world, HEALER, healer_hp);
        for (oid, m) in [ALLY, STRANGER].into_iter().zip(mates) {
            add_test_npc(&mut world, oid, m.npc_id, "Monster", 20, m.x, 0, 0);
            wound(&mut world, oid, m.hp);
        }
        world.vitals_mut(PLAYER).cur_hp = 1.0;

        assert!(
            crate::game_loop::npc::cast::try_cast(&mut world, HEALER, PLAYER),
            "{what}: a cast starts"
        );
        assert_eq!(cast_target(&world), Some(want), "{what}");
    }
}

#[test]
fn a_healthy_pack_casts_no_heal() {
    let (mut world, _db, _l) = support_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    scene(&mut world, Some(ALLY_ID), ALLY, 200);
    // Everyone at full HP: `checkSkillTarget` rejects a heal on an undamaged
    // target, so the ladder should fall through to the buff step instead.
    assert!(
        crate::game_loop::npc::cast::try_cast(&mut world, HEALER, PLAYER),
        "the buff step casts"
    );

    let casting = &world.comp::<Casting>(HEALER).0;
    assert_eq!(
        casting.skill_id, BUFF_SKILL,
        "a full-HP pack gets the buff, never the heal"
    );
    assert!(
        [HEALER, ALLY].contains(&casting.target_object_id),
        "the buff lands on the pack"
    );
}

#[test]
fn a_buff_goes_to_a_faction_mate_that_lacks_it() {
    let (mut world, _db, _l) = support_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    scene(&mut world, Some(ALLY_ID), ALLY, 200);
    // Give the healer the buff already, so the only valid target is the ally
    // (`checkSkillTarget` refuses a re-cast of a held abnormal).
    world.objects.add_components(
        &HEALER,
        Buffs(vec![model::skill::active_buff::ActiveBuff {
            skill_id: BUFF_SKILL,
            abnormal_type: "MIGHT".into(),
            abnormal_level: 1,
            ..test_buff()
        }]),
    );

    assert!(crate::game_loop::npc::cast::try_cast(
        &mut world, HEALER, PLAYER
    ));

    assert_eq!(
        cast_target(&world),
        Some(ALLY),
        "the buff goes to the mate who lacks it"
    );
}
