//! Clans, castles and halls.

use super::*;
use data::model::clan::ClanVariables;
use data::model::clan::MemberContribution;
use data::model::inventory::Warehouse;
use data::model::skill::NextAction;
use std::collections::BTreeMap;
use std::collections::HashMap;

/// A hall owned by `owner_id`, restarting at `owner_restart`.
pub(crate) fn hall(
    id: i32,
    owner_id: i32,
    owner_restart: (i32, i32, i32),
) -> model::clan_hall::ClanHall {
    model::clan_hall::ClanHall {
        id,
        name: format!("Hall {id}"),
        grade: model::clan_hall::ClanHallGrade::None,
        hall_type: model::clan_hall::ClanHallType::Auctionable,
        min_bid: 0,
        lease: 0,
        deposit: 0,
        npcs: Vec::new(),
        doors: Vec::new(),
        owner_restart,
        banish: (0, 0, 0),
        owner_id,
        paid_until: 0,
    }
}

/// A minimal clan the conditions can read: id, leader and level are all they
/// look at, plus the castle id one test moves.
pub(crate) fn test_clan(id: i32, leader_id: i32) -> Clan {
    Clan {
        id,
        name: format!("Clan{id}"),
        leader_id,
        level: 5,
        reputation_score: 0,
        castle_id: 0,
        members: Vec::new(),
        skills: HashMap::default(),
        sub_pledge_skills: BTreeMap::default(),
        warehouse: Warehouse::default(),
        char_penalty_expiry_time: 0,
        dissolving_expiry_time: 0,
        rank_privs: HashMap::default(),
        new_leader_id: 0,
        sub_pledges: HashMap::default(),
        ally_id: 0,
        ally_name: String::new(),
        ally_penalty_expiry_time: 0,
        ally_penalty_type: 0,
        blood_oath_count: 0,
        crest_id: 0,
        crest_large_id: 0,
        ally_crest_id: 0,
        variables: ClanVariables::default(),
        mastery_skill_tasks: Vec::new(),
        blood_alliance_count: 0,
    }
}

/// Whether `oid` currently holds clan skill `id` (the transient [`ClanSkills`]
/// component, not the clan's own learned list).
///
/// [`ClanSkills`]: model::components::skills::ClanSkills
pub(crate) fn has_clan_skill(world: &World, oid: i32, id: i32) -> bool {
    world.comp_is::<model::components::skills::ClanSkills>(oid, |c| c.0.contains_key(&id))
}

/// Give the hall to `clan_id` (0: to nobody), its lease paid until then.
pub(crate) fn own_hall(world: &mut World, hall_id: i32, clan_id: i32, paid_until: i64) {
    let h = world.clan_halls.get_mut(&hall_id).unwrap();
    h.owner_id = clan_id;
    h.paid_until = paid_until;
}

/// Make player 100 the leader of clan 500 owning `castle_id` (Java
/// `isOwnerClan`: leader of the residence's owner clan).
pub(crate) fn own_castle(world: &mut World, castle_id: i32) {
    let clan_id = 500;
    world.clans.insert(
        clan_id,
        Clan {
            id: clan_id,
            name: "Owners".into(),
            leader_id: 100,
            level: 5,
            reputation_score: 0,
            castle_id,
            members: Vec::new(),
            skills: HashMap::default(),
            sub_pledge_skills: BTreeMap::default(),
            warehouse: Warehouse::default(),
            char_penalty_expiry_time: 0,
            dissolving_expiry_time: 0,
            rank_privs: HashMap::default(),
            new_leader_id: 0,
            sub_pledges: HashMap::default(),
            ally_id: 0,
            ally_name: String::new(),
            ally_penalty_expiry_time: 0,
            ally_penalty_type: 0,
            blood_oath_count: 0,
            crest_id: 0,
            crest_large_id: 0,
            ally_crest_id: 0,
            variables: ClanVariables::default(),
            mastery_skill_tasks: Vec::new(),
            blood_alliance_count: 0,
        },
    );
    if let Some(p) = world.objects.get_component_mut::<Player>(&100) {
        p.clan_id = clan_id;
    }
}

/// A stand-in passive clan skill (e.g. Clan Body 370) for the clan-skill tests:
/// a passive with one flat +`PAtk` stat effect, so applying it both lands a
/// passive buff and (via the shared pipeline) moves a supported stat.
pub(crate) fn passive_clan_test_skill(id: i32) -> Skill {
    use data::model::skill::effects::SkillEffect;
    use data::model::stats::{Stat, StatModifierType};
    Skill {
        effect_names: Vec::new(),
        self_continuous: false,
        synergy: false,
        not_broadcastable: false,
        necessary_toggle: false,
        attach_toggle_group_id: -1,
        attach_skills: Vec::new(),
        fly: None,
        basic_property: model::skill::BasicProperty::None,
        conditions: Vec::new(),
        target_conditions: Vec::new(),
        passive_conditions: Vec::new(),
        without_action: false,
        is_suicide_attack: false,
        is_mentoring: false,
        is_recovery_herb: false,
        icon: String::from("icon.skill0000"),
        trait_type: model::skill::traits::TraitType::None,
        static_reuse: false,
        item_consume_id: 0,
        item_consume_count: 0,
        id,
        level: 1,
        name: format!("Clan Skill {id}"),
        display_id: None,
        operate_type: OperateType::Passive,
        is_continuous: false,
        target_type: TargetType::Self_,
        magic_type: 2,
        magic_level: 0,
        effect_point: 0,
        blocked_in_olympiad: false,
        cast_range: 0,
        effect_range: 0,
        hit_time: 0,
        next_action: NextAction::default(),
        abnormal_resists: Vec::new(),
        hit_cancel_time: 0.0,
        cool_time: 0,
        reuse_delay: 0,
        reuse_delay_group: -1,
        mp_consume: 0,
        mp_initial_consume: 0,
        hp_consume: 0,
        abnormal_time: 0,
        abnormal_level: 0,
        abnormal_type: "NONE".into(),
        activate_rate: -1,
        lvl_bonus_rate: 0,
        magic_critical_rate: 0.0,
        over_hit: false,
        soul_max_consume_count: 0,
        is_triggered_skill: false,
        charge_consume_count: 0,
        abnormal_visuals: Vec::new(),
        toggle_group_id: 0,
        affect_scope: AffectScope::Single,
        affect_object: AffectObject::All,
        affect_range: 0,
        affect_limit: (0, 0),
        fan_range: [0; 4],
        attribute_type: None,
        sub_level: 0,
        attribute_value: 0,
        end_effects: Vec::new(),
        start_effects: Vec::new(),
        channeling_effects: Vec::new(),
        mp_per_channeling: 0,
        channeling_skill_id: 0,
        channeling_tick_ms: 0,
        channeling_start_ms: 0,
        can_be_dispelled: true,
        is_debuff: false,
        excluded_from_check: false,
        shared_with_summon: true,
        stay_after_death: false,
        delete_abnormal_on_leave: false,
        can_cast_while_disabled: false,
        removed_on_damage: false,
        removed_on_any_action_except_move: false,
        abnormal_instant: false,
        irreplaceable_buff: false,
        subordination_abnormal_type: "NONE".into(),
        fame_point_consume: 0,
        clan_rep_consume: 0,
        block_action_use_skill: false,
        display_in_list: true,
        hiding_messages: false,
        operate_code: String::new(),
        self_effects: Vec::new(),
        pve_effects: Vec::new(),
        pvp_effects: Vec::new(),
        effects: vec![SkillEffect::StatModifier(stat_modifier(
            Stat::PhysicalAttack,
            StatModifierType::Diff,
            10.0,
        ))],
    }
}

/// A stand-in for `CommonSkill.CLAN_ADVENT` (skill 19009 lv.1). The real skill
/// lives in the dist `stats/skills` set, which the synthetic test `SkillData`
/// doesn't load — register this so the clan login/logout path has something to
/// apply. Permanent (`abnormal_time = -1`), one +5% `PAtk` stat modifier standing
/// in for the full six-effect aura.
pub(crate) fn clan_advent_test_skill() -> Skill {
    use data::model::skill::effects::SkillEffect;
    use data::model::stats::{Stat, StatModifierType};
    Skill {
        effect_names: Vec::new(),
        self_continuous: false,
        synergy: false,
        not_broadcastable: false,
        necessary_toggle: false,
        attach_toggle_group_id: -1,
        attach_skills: Vec::new(),
        fly: None,
        basic_property: model::skill::BasicProperty::None,
        conditions: Vec::new(),
        target_conditions: Vec::new(),
        passive_conditions: Vec::new(),
        without_action: false,
        is_suicide_attack: false,
        is_mentoring: false,
        is_recovery_herb: false,
        icon: String::from("icon.skill0000"),
        trait_type: model::skill::traits::TraitType::None,
        static_reuse: false,
        item_consume_id: 0,
        item_consume_count: 0,
        id: 19009,
        level: 1,
        name: "Clan Advent".into(),
        display_id: None,
        operate_type: OperateType::Other,
        is_continuous: false,
        target_type: TargetType::Self_,
        magic_type: 2,
        magic_level: 0,
        effect_point: 100,
        blocked_in_olympiad: false,
        cast_range: 0,
        effect_range: 0,
        hit_time: 0,
        next_action: NextAction::default(),
        abnormal_resists: Vec::new(),
        hit_cancel_time: 0.0,
        cool_time: 0,
        reuse_delay: 0,
        reuse_delay_group: -1,
        mp_consume: 0,
        mp_initial_consume: 0,
        hp_consume: 0,
        abnormal_time: -1,
        abnormal_level: 1,
        abnormal_type: "CLAN_ADVENT".into(),
        activate_rate: -1,
        lvl_bonus_rate: 0,
        magic_critical_rate: 0.0,
        over_hit: false,
        soul_max_consume_count: 0,
        is_triggered_skill: false,
        charge_consume_count: 0,
        abnormal_visuals: Vec::new(),
        toggle_group_id: 0,
        affect_scope: AffectScope::Single,
        affect_object: AffectObject::All,
        affect_range: 0,
        affect_limit: (0, 0),
        fan_range: [0; 4],
        attribute_type: None,
        sub_level: 0,
        attribute_value: 0,
        end_effects: Vec::new(),
        start_effects: Vec::new(),
        channeling_effects: Vec::new(),
        mp_per_channeling: 0,
        channeling_skill_id: 0,
        channeling_tick_ms: 0,
        channeling_start_ms: 0,
        can_be_dispelled: true,
        is_debuff: false,
        excluded_from_check: false,
        shared_with_summon: true,
        stay_after_death: false,
        delete_abnormal_on_leave: false,
        can_cast_while_disabled: false,
        removed_on_damage: false,
        removed_on_any_action_except_move: false,
        abnormal_instant: false,
        irreplaceable_buff: false,
        subordination_abnormal_type: "NONE".into(),
        fame_point_consume: 0,
        clan_rep_consume: 0,
        block_action_use_skill: false,
        display_in_list: true,
        hiding_messages: false,
        operate_code: String::new(),
        self_effects: Vec::new(),
        pve_effects: Vec::new(),
        pvp_effects: Vec::new(),
        effects: vec![SkillEffect::StatModifier(stat_modifier(
            Stat::PhysicalAttack,
            StatModifierType::Per,
            5.0,
        ))],
    }
}

/// A `clan_members` roster row: level 1, no title, main pledge, power grade 5
/// (Java's "new member"). A test that cares about rank or level overrides it —
/// `ClanMember { level: 40, ..clan_member(id, "Lordy") }`.
pub(crate) fn clan_member(char_id: i32, name: &str) -> model::clan::ClanMember {
    model::clan::ClanMember {
        char_id,
        name: name.into(),
        level: 1,
        class_id: 0,
        sex: 0,
        race: 0,
        power_grade: 5,
        title: String::new(),
        pledge_type: 0,
        apprentice: 0,
        sponsor: 0,
        contribution: MemberContribution::default(),
    }
}

/// The same row under the conventional `P<id>` test name.
pub(crate) fn clan_member_p(char_id: i32) -> model::clan::ClanMember {
    clan_member(char_id, &format!("P{char_id}"))
}

/// A clan leader's roster row — Java's power grade 1, and level 40 so the
/// clan-level and siege gates every caller of this is testing are satisfied.
pub(crate) fn clan_leader(char_id: i32) -> model::clan::ClanMember {
    model::clan::ClanMember {
        level: 40,
        power_grade: 1,
        ..clan_member_p(char_id)
    }
}

/// A `castle` row as the DB hands one back for an unclaimed castle: no crest,
/// no tickets placed, no siege hour booked, empty treasury. A test that cares
/// about one of those overrides it — `Castle { side: …, ..castle_row(1, "X") }`.
pub(crate) fn castle_row(id: i32, name: &str) -> model::castle::Castle {
    model::castle::Castle {
        id,
        name: name.into(),
        side: model::castle::CastleSide::Neutral,
        show_npc_crest: false,
        ticket_buy_count: 0,
        first_mid_victory: false,
        time_registration_over: true,
        siege_time_registration_end: 0,
        siege_date: 0,
        treasury: 0,
    }
}

/// A fresh siege for `castle_id` with one attacker registered — `startSiege`
/// calls off a siege nobody signed up to attack, so a fixture that wants one
/// running needs a challenger. The clan has no row: it is only a name on the
/// roster.
pub(crate) fn siege_with_attacker(castle_id: i32) -> data::model::siege::Siege {
    let mut siege = data::model::siege::Siege::new(castle_id);
    siege.add_clan(
        SIEGE_FIXTURE_ATTACKER,
        data::model::siege::SiegeClanType::Attacker,
    );
    siege
}

/// `attacker` besieges the castle, which `owner` defends.
pub(crate) fn siege_under_way(world: &mut World, castle_id: i32, owner: i32, attacker: i32) {
    let mut siege = data::model::siege::Siege::new(castle_id);
    siege.in_progress = true;
    siege.add_clan(owner, data::model::siege::SiegeClanType::Owner);
    siege.add_clan(attacker, data::model::siege::SiegeClanType::Attacker);
    world.sieges.insert(castle_id, siege);
}

/// The roster-only attacker clan of [`siege_with_attacker`].
pub(crate) const SIEGE_FIXTURE_ATTACKER: i32 = 999_001;

/// The side `clan_id` takes in the castle's siege, if it is registered.
pub(crate) fn siege_role(
    world: &World,
    castle_id: i32,
    clan_id: i32,
) -> Option<model::siege::SiegeClanType> {
    let clans = &world.sieges[&castle_id].clans;
    clans.iter().find(|c| c.clan_id == clan_id).map(|c| c.kind)
}
