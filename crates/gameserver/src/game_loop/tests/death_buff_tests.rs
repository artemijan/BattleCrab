//! Buffs and death (`Playable.doDie`): dying strips the buff list, unless
//! Noblesse Blessing is up — then the blessing is the only thing lost.

use super::*;
use crate::game_loop::combat::death;
use crate::game_loop::skills::abnormal;
use data::model::skill::effects::SkillEffect;
use data::model::skill::target::TargetType;
use data::model::skill::{Skill, effect_flag};
use data::model::stats::{Stat, StatModifierType};

const VICTIM: i32 = 2001;
const KILLER: i32 = 2002;
const VICTIM_CID: u32 = 1;
const KILLER_CID: u32 = 2;

/// Might-like buff (a real stat pump, so its removal is observable in the
/// modifier maps too).
const MIGHT_ID: i32 = 1068;
/// Noblesse-Blessing-like: no stat modifier, the mechanic is the flag.
const BLESS_ID: i32 = 9401;
/// A `<stayAfterDeath>` buff — survives an ordinary death.
const LASTING_ID: i32 = 9402;

fn buff_skill(id: i32, effect: SkillEffect) -> Skill {
    Skill {
        id,
        is_continuous: true,
        target_type: TargetType::Target,
        magic_type: 1,
        abnormal_time: 3600,
        abnormal_level: 1,
        abnormal_type: format!("TYPE_{id}"),
        can_be_dispelled: true,
        effects: vec![effect],
        ..Default::default()
    }
}

/// The three buffs registered, and the victim beside its killer.
fn death_buff_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = cast_test_world();
    let pump = || {
        SkillEffect::StatModifier(stat_modifier(
            Stat::PhysicalAttack,
            StatModifierType::Per,
            8.0,
        ))
    };
    for skill in [
        buff_skill(MIGHT_ID, pump()),
        buff_skill(BLESS_ID, SkillEffect::NoblesseBless),
        Skill {
            stay_after_death: true,
            ..buff_skill(LASTING_ID, pump())
        },
    ] {
        world.data.skill_data.insert_for_test(skill);
    }
    let victim = ingame_caster(&mut world, VICTIM_CID, VICTIM, 0, 0);
    let _k = ingame_caster(&mut world, KILLER_CID, KILLER, 50, 0);
    (world, victim)
}

// ---------------------------------------------------------------------------

/// The plain case: death takes every buff with it.
#[test]
fn death_without_noblesse_strips_all_buffs() {
    let (mut world, _victim) = death_buff_world();

    land_skill_on_target(&mut world, MIGHT_ID, VICTIM);
    assert_eq!(
        live_buffs(&world, VICTIM),
        vec![MIGHT_ID],
        "the buff landed"
    );

    death::player_do_die(&mut world, VICTIM, KILLER);

    assert!(world.vitals(VICTIM).dead, "the player died");
    assert!(
        live_buffs(&world, VICTIM).is_empty(),
        "death stripped the buff list"
    );
}

/// Noblesse Blessing up: every other buff rides through death, and the
/// blessing itself is the one casualty (`Playable.doDie`). It is single-use, not
/// a standing exemption: the next death clears the survivors.
#[test]
fn noblesse_blessing_keeps_buffs_and_consumes_itself() {
    let (mut world, _victim) = death_buff_world();

    land_skill_on_target(&mut world, MIGHT_ID, VICTIM);
    land_skill_on_target(&mut world, BLESS_ID, VICTIM);
    assert!(
        abnormal::flags_of(&world, VICTIM) & effect_flag::NOBLESS_BLESSING != 0,
        "the blessing landed as a real buff and carries its flag"
    );

    death::player_do_die(&mut world, VICTIM, KILLER);

    assert_eq!(
        live_buffs(&world, VICTIM),
        vec![MIGHT_ID],
        "only the blessing was removed"
    );
    assert_eq!(
        abnormal::flags_of(&world, VICTIM),
        0,
        "and its flag went with it"
    );

    // Revive so the second `doDie` isn't the already-dead no-op.
    let v = world.vitals_mut(VICTIM);
    v.dead = false;
    v.cur_hp = 1.0;
    death::player_do_die(&mut world, VICTIM, KILLER);
    assert!(live_buffs(&world, VICTIM).is_empty(), "the second death");
}

/// `<stayAfterDeath>` buffs are the other exemption, and they don't need the
/// blessing (`stopAllEffectsExceptThoseThatLastThroughDeath`).
#[test]
fn stay_after_death_buffs_survive_an_unblessed_death() {
    let (mut world, _victim) = death_buff_world();

    land_skill_on_target(&mut world, MIGHT_ID, VICTIM);
    land_skill_on_target(&mut world, LASTING_ID, VICTIM);

    death::player_do_die(&mut world, VICTIM, KILLER);

    assert_eq!(
        live_buffs(&world, VICTIM),
        vec![LASTING_ID],
        "only the ordinary buff was stripped"
    );
}

/// `Creature.doDie`'s `setTarget(null)` tells the dead player's client, or it
/// keeps showing a target the server no longer has (`//kill` after a death:
/// "Invalid target").
#[test]
fn death_clears_the_target_on_the_client_too() {
    let (mut world, mut victim) = death_buff_world();
    let current = crate::game_loop::combat::target::current;
    crate::game_loop::combat::target::set_target(&mut world, VICTIM_CID, VICTIM, Some(KILLER));
    assert_eq!(current(&world, VICTIM), Some(KILLER));
    drain(&mut victim);

    death::player_do_die(&mut world, VICTIM, KILLER);

    assert_eq!(current(&world, VICTIM), None);
    let cleared = drain(&mut victim)
        .iter()
        .filter(|p| p[0] == server_packets::opcodes::TARGET_UNSELECTED)
        .count();
    assert_eq!(cleared, 1, "the client is told once");
}
