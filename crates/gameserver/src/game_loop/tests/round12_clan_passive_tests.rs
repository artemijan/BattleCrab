//! Parity round 12: clan and residence passives go through the passive pump
//! and its `<passiveConditions>` gate, and Shadow Sense (294) grants its
//! night accuracy as the passive it is. Real dist skills throughout.

use super::*;
use crate::data::pledge_skill_tree::PledgeSkillLearn;
use crate::game_loop::clans;
use crate::game_loop::helpers::stat_add;
use crate::game_loop::stats::{night_stats, passive_skills};

const RESIDENCE_GUARD: i32 = 32123;
const RESIDENCE_DOMINION: i32 = 32124;
const SHADOW_SENSE: i32 = 294;
const LEADER: i32 = 3121;
const MEMBER: i32 = 3122;
const CLAN_ID: i32 = 0x3000_0121;

/// Whether the pump has `skill_id`'s passive buff up on `oid`.
fn pumped(world: &World, oid: i32, skill_id: i32) -> bool {
    world
        .objects
        .get_component::<Buffs>(&oid)
        .is_some_and(|b| b.0.iter().any(|x| x.passive && x.skill_id == skill_id))
}

/// A two-member clan, both online, with the real skill catalogue loaded.
fn clan_world() -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, _db, _link) = quest_test_world();
    world.data.skill_data = dist::skills_owned();
    let a = ingame_player(&mut world, 1, LEADER, 0, 0, 0);
    let b = ingame_player(&mut world, 2, MEMBER, 40, 0, 0);
    let mut clan = test_clan(CLAN_ID, LEADER);
    clan.members = vec![clan_leader(LEADER), clan_member_p(MEMBER)];
    world.clans.insert(CLAN_ID, clan);
    for oid in [LEADER, MEMBER] {
        world
            .objects
            .get_component_mut::<Player>(&oid)
            .unwrap()
            .clan_id = CLAN_ID;
    }
    (world, a, b)
}

/// `OpSocialClass -1`: Residence Guard (32123) is the clan leader's alone.
/// Java adds a clan skill with `addSkill(skill, false)` into the same
/// `_skills` map, so `recalculateStats` gates it like any passive. The port
/// used to fold its effects straight into every member who received it.
/// The skill is known by both; only the leader's stats carry it, and it moves
/// with the crown and goes with the skill.
#[test]
fn a_leader_only_clan_passive_counts_for_the_leader_alone() {
    let (mut world, _a, _b) = clan_world();

    clans::add_clan_skill(&mut world, CLAN_ID, RESIDENCE_GUARD, 1);
    assert!(
        has_clan_skill(&world, LEADER, RESIDENCE_GUARD)
            && has_clan_skill(&world, MEMBER, RESIDENCE_GUARD),
        "both members hold the skill"
    );
    assert!(
        pumped(&world, LEADER, RESIDENCE_GUARD),
        "the leader's counts"
    );
    assert!(
        !pumped(&world, MEMBER, RESIDENCE_GUARD),
        "a plain member's does not"
    );

    clans::force_new_leader(&mut world, CLAN_ID, MEMBER);
    assert!(
        pumped(&world, MEMBER, RESIDENCE_GUARD),
        "the new leader's now counts"
    );
    assert!(
        !pumped(&world, LEADER, RESIDENCE_GUARD),
        "and the ex-leader's stops"
    );

    clans::remove_clan_skill(&mut world, CLAN_ID, RESIDENCE_GUARD);
    assert!(
        !pumped(&world, MEMBER, RESIDENCE_GUARD)
            && !has_clan_skill(&world, MEMBER, RESIDENCE_GUARD),
        "removing the skill takes it off"
    );
}

/// The residence route (`AbstractResidence.giveResidentialSkills`): Residence
/// Dominion (32124) granted through a fortress reaches every qualifying
/// member's skill list, but pumps for the leader only, and losing the
/// residence takes it off again.
#[test]
fn a_residence_passive_is_gated_and_goes_with_the_residence() {
    const FORT: i32 = 101; // Camp Fortress
    let (mut world, _a, _b) = clan_world();
    // The `<socialClass>` grant gate is left open here so the passive gate
    // is what decides.
    world.data.pledge_skill_trees.insert_for_test(
        PledgeSkillLearn {
            skill_id: RESIDENCE_DOMINION,
            skill_level: 1,
            get_level: 1,
            social_class: None,
            residencial: true,
            residence_ids: vec![FORT],
            level_up_sp: 0,
        },
        false,
    );

    clans::grant_residential_skills_to_clan(&mut world, CLAN_ID, FORT);
    assert!(has_clan_skill(&world, MEMBER, RESIDENCE_DOMINION));
    assert!(pumped(&world, LEADER, RESIDENCE_DOMINION), "leader: on");
    assert!(!pumped(&world, MEMBER, RESIDENCE_DOMINION), "member: off");

    clans::strip_residential_skills_from_clan(&mut world, CLAN_ID, FORT);
    assert!(
        !pumped(&world, LEADER, RESIDENCE_DOMINION)
            && !has_clan_skill(&world, LEADER, RESIDENCE_DOMINION),
        "losing the fortress takes it off"
    );
}

/// A member's login re-applies the clan skills as one batch through the
/// pump, with the same gate.
#[test]
fn clan_passives_reapplied_on_login_keep_the_gate() {
    let (mut world, _a, _b) = clan_world();
    world
        .clans
        .get_mut(&CLAN_ID)
        .unwrap()
        .skills
        .insert(RESIDENCE_GUARD, 1);
    for oid in [LEADER, MEMBER] {
        clans::apply_clan_skills_to_member(&mut world, CLAN_ID, oid);
    }
    assert!(pumped(&world, LEADER, RESIDENCE_GUARD));
    assert!(!pumped(&world, MEMBER, RESIDENCE_GUARD));
}

/// `NightStatModify` on a passive: Shadow Sense (294), "+3 Accuracy at
/// night". Java pumps it on every recalculation and returns early by day;
/// its `OnDayNightChange` listener re-pumps every bearer. The port's night
/// grant only rewrote landed buffs, so the passive never gave anything.
#[test]
fn shadow_sense_passive_grants_accuracy_at_night_only() {
    const OID: i32 = 3131;
    /// Game-minute 0 (night) and 06:00 (day), in real milliseconds.
    const NIGHT: i64 = 0;
    const DAY: i64 = 360 * 10_000;
    let (mut world, ..) = cast_test_world();
    world.data.skill_data = dist::skills_owned();
    let _rx = ingame_caster(&mut world, 1, OID, 0, 0);
    world
        .objects
        .get_component_mut::<SkillBook>(&OID)
        .unwrap()
        .0
        .insert(SHADOW_SENSE, 1);
    let accuracy = |world: &World| stat_add(world, OID, Stat::AccuracyCombat);

    world.forced_now_millis = Some(DAY);
    passive_skills::refresh_conditioned_passives(&mut world, OID);
    assert!(!pumped(&world, OID, SHADOW_SENSE), "by day: nothing");
    assert_eq!(accuracy(&world), 0.0);

    world.forced_now_millis = Some(NIGHT);
    night_stats::on_day_night_change(&mut world, true);
    assert!(pumped(&world, OID, SHADOW_SENSE), "dusk re-pumps it");
    assert_eq!(accuracy(&world), 3.0, "+3 accuracy at night");

    world.forced_now_millis = Some(DAY);
    night_stats::on_day_night_change(&mut world, false);
    assert!(!pumped(&world, OID, SHADOW_SENSE), "dawn takes it off");
    assert_eq!(accuracy(&world), 0.0);
}
