//! Clan and residence passives go through the passive pump
//! and its `<passiveConditions>` gate, and Shadow Sense (294) grants its
//! night accuracy as the passive it is. Real dist skills throughout.

use super::*;
use crate::game_loop::clans;
use crate::game_loop::helpers::stat_add;
use crate::game_loop::stats::{night_stats, passive_skills};
use data::pledge_skill_tree::PledgeSkillLearn;

const RESIDENCE_GUARD: i32 = 32123;
const RESIDENCE_DOMINION: i32 = 32124;
const SHADOW_SENSE: i32 = 294;
const LEADER: i32 = 3121;
const MEMBER: i32 = 3122;
const CLAN_ID: i32 = 0x3000_0121;

/// A two-member clan, both online, with the real skill catalogue loaded.
fn clan_world() -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, _db, _link) = quest_test_world();
    world.data.skill_data = dist::skills_owned();
    let [a, b] = clan_in_game(&mut world, CLAN_ID, LEADER, MEMBER);
    (world, a, b)
}

/// The clan of `leader` on client 1 and `member` on client 2, 40 units apart.
pub(super) fn clan_in_game(
    world: &mut World,
    clan_id: i32,
    leader: i32,
    member: i32,
) -> [UnboundedReceiver<bytes::Bytes>; 2] {
    let a = ingame_player(world, 1, leader, 0, 0, 0);
    let b = ingame_player(world, 2, member, 40, 0, 0);
    let mut clan = test_clan(clan_id, leader);
    clan.members = vec![clan_leader(leader), clan_member_p(member)];
    world.clans.insert(clan_id, clan);
    for oid in [leader, member] {
        world.player_mut(oid).clan_id = clan_id;
    }
    [a, b]
}

/// Game-minute 0 (night) and 06:00 (day), in real milliseconds.
pub(super) const NIGHT: i64 = 0;
pub(super) const DAY: i64 = 360 * 10_000;

/// `oid` with Shadow Sense in the book, by day; its passive is not pumped yet.
pub(super) fn knowing_shadow_sense(oid: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = cast_test_world();
    world.data.skill_data = dist::skills_owned();
    let (mut world, rx) = with_caster(world, oid);
    world.comp_mut::<SkillBook>(oid).0.insert(SHADOW_SENSE, 1);
    world.forced_now_millis = Some(DAY);
    (world, rx)
}

/// `OpSocialClass -1`: Residence Guard (32123) is the clan leader's alone.
/// Java adds a clan skill with `addSkill(skill, false)` into the same
/// `_skills` map, so `recalculateStats` gates it like any passive. The port
/// used to fold its effects straight into every member who received it.
/// The skill is known by both; only the leader's stats carry it, and it moves
/// with the crown and goes with the skill. A member's login re-applies the
/// clan's skills as one batch, through the same gate.
#[test]
fn a_leader_only_clan_passive_counts_for_the_leader_alone() {
    let (mut world, _a, _b) = clan_world();
    let clan = world.clans.get_mut(&CLAN_ID).unwrap();
    clan.skills.insert(RESIDENCE_GUARD, 1);
    for oid in [LEADER, MEMBER] {
        clans::apply_clan_skills_to_member(&mut world, CLAN_ID, oid);
    }
    assert!(pumped(&world, LEADER, RESIDENCE_GUARD), "login: leader");
    assert!(!pumped(&world, MEMBER, RESIDENCE_GUARD), "login: member");

    // The rest from a clan that has just learnt it.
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

    clans::set_residential_skills_of_clan(&mut world, CLAN_ID, FORT, true);
    assert!(has_clan_skill(&world, MEMBER, RESIDENCE_DOMINION));
    assert!(pumped(&world, LEADER, RESIDENCE_DOMINION), "leader: on");
    assert!(!pumped(&world, MEMBER, RESIDENCE_DOMINION), "member: off");

    clans::set_residential_skills_of_clan(&mut world, CLAN_ID, FORT, false);
    assert!(
        !pumped(&world, LEADER, RESIDENCE_DOMINION)
            && !has_clan_skill(&world, LEADER, RESIDENCE_DOMINION),
        "losing the fortress takes it off"
    );
}

/// `NightStatModify` on a passive: Shadow Sense (294), "+3 Accuracy at
/// night". Java pumps it on every recalculation and returns early by day;
/// its `OnDayNightChange` listener re-pumps every bearer. The port's night
/// grant only rewrote landed buffs, so the passive never gave anything.
#[test]
fn shadow_sense_passive_grants_accuracy_at_night_only() {
    const OID: i32 = 3131;
    let (mut world, _rx) = knowing_shadow_sense(OID);
    let accuracy = |world: &World| stat_add(world, OID, Stat::AccuracyCombat);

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
