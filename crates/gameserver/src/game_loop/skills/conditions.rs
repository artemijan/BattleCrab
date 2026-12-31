//! Checked after target resolution. A condition name with no `SkillCondition`
//! variant is dropped at parse time, so it passes (fail-open).

use crate::game_loop::skills::abnormal::has_abnormal_at_least;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::{clans, helpers};
use data::model::components;
use data::model::components::summons::{PetOf, SummonerRef};
use data::model::equip_conditions::{holds_sigil, wears_armor_of};
use data::model::npc::Npc;
use data::model::skill;
use data::zone_data::ZoneKind;

use data::model::Player;

use data::model::inventory::{Inventory, PaperdollSlot};

use crate::game_loop::world::World;
use network::server_packets::{self, sm_ids};

mod handlers;
pub(crate) mod state;
use handlers::{
    build_camp, call_pc, can_blink, can_summon, can_summon_pet, can_summon_siege_golem,
    can_transform, can_untransform, check_flag, check_residence, far_enough_and_visible,
    in_active_siege_zone, in_observer_mode, not_on_air_ship, op_sweeper, possess_holything,
    resurrection, wears_any,
};
use state::{
    charges, free_percent, has_shield, is_chest, is_clan_leader, is_consumable_corpse, is_door,
    is_player, knows_skill, race_of, target_in_my_party, vital_percent, weapon_mask,
};

const MOUNT_STRIDER: u8 = 1;
const MOUNT_WYVERN: u8 = 2;

pub(crate) struct Refusal(pub Option<RefusalLine>);

pub(crate) enum RefusalLine {
    Sm(i16),
    SmPc(i16, String),
    Text(&'static str),
    Lines(Vec<RefusalLine>),
}

fn send_refusal_line(world: &World, client_id: u32, line: &RefusalLine) {
    match line {
        RefusalLine::Sm(sm) => helpers::send_sm_bare_to_client(world, client_id, *sm),
        RefusalLine::SmPc(sm, name) => helpers::send_sm_to_client(
            world,
            client_id,
            *sm,
            &[server_packets::SmParam::PlayerName(name.clone())],
        ),
        RefusalLine::Text(text) => helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_2,
            &[server_packets::SmParam::Text((*text).into())],
        ),
        RefusalLine::Lines(lines) => {
            for l in lines {
                send_refusal_line(world, client_id, l);
            }
        }
    }
}

pub(crate) fn check_cast(
    world: &World,
    caster_oid: i32,
    skill: &skill::Skill,
    target_oid: i32,
) -> Result<(), Refusal> {
    // A fake player is bound by no condition; a GM only when
    // `GM_SKILL_RESTRICTION` is off.
    if crate::game_loop::npc::fake_player::is_fake(world, caster_oid) {
        return Ok(());
    }
    if world
        .objects
        .get_component::<Player>(&caster_oid)
        .is_some_and(|p| p.is_gm(&world.data))
        && !world.cfg.general.gm_skill_restriction
    {
        return Ok(());
    }
    if skill.is_bad()
        && world
            .objects
            .get_component::<Player>(&caster_oid)
            .is_some_and(Player::is_mounted)
    {
        return Err(Refusal(None));
    }
    for cond in skill
        .conditions
        .iter()
        .chain(skill.target_conditions.iter())
    {
        eval(world, caster_oid, skill, target_oid, cond)?;
    }
    Ok(())
}

pub(crate) fn general_conditions_pass(
    world: &World,
    caster_oid: i32,
    skill: &skill::Skill,
    target_oid: i32,
) -> bool {
    skill
        .conditions
        .iter()
        .all(|cond| eval(world, caster_oid, skill, target_oid, cond).is_ok())
}

/// `target` is the current selection for the stat pump and the creature itself
/// for item grants. `TargetMyParty` passes here on purpose, or Inner Rhythm's
/// discount would flicker with the selection.
pub(crate) fn passive_stat_gate(
    world: &World,
    creature: i32,
    target: i32,
    skill: &skill::Skill,
) -> bool {
    skill.passive_conditions.iter().all(|c| {
        matches!(c, skill::condition::SkillCondition::TargetMyParty { .. })
            || eval(world, creature, skill, target, c).is_ok()
    })
}

pub(crate) fn passive_target(world: &World, creature: i32) -> i32 {
    crate::game_loop::combat::target::current(world, creature).unwrap_or(0)
}

pub(crate) fn send_refusal(
    world: &World,
    client_id: u32,
    caster_oid: i32,
    skill: &skill::Skill,
    target_oid: i32,
    refusal: &Refusal,
) {
    send_refusal_lines(world, client_id, caster_oid, skill, target_oid, refusal);
    helpers::send_action_failed(world, client_id);
}

/// The generic line is suppressed when a bad skill was aimed at oneself. It is
/// sent once, without `ActionFailed`.
pub(crate) fn send_refusal_lines(
    world: &World,
    client_id: u32,
    caster_oid: i32,
    skill: &skill::Skill,
    target_oid: i32,
    refusal: &Refusal,
) {
    if let Some(line) = &refusal.0 {
        send_refusal_line(world, client_id, line);
    }
    if !(caster_oid == target_oid && skill.is_bad()) {
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS,
            &[server_packets::SmParam::SkillName {
                id: skill.id,
                level: 1,
                sub_level: 0,
            }],
        );
    }
}

#[cfg(test)]
pub(crate) fn check_for_test(
    world: &World,
    caster: i32,
    target: i32,
    conds: &[skill::condition::SkillCondition],
) -> bool {
    let skill = skill::Skill::default();
    conds
        .iter()
        .all(|c| eval(world, caster, &skill, target, c).is_ok())
}

fn eval(
    world: &World,
    caster: i32,
    skill: &skill::Skill,
    target: i32,
    cond: &skill::condition::SkillCondition,
) -> Result<(), Refusal> {
    let ok = |b: bool| if b { Ok(()) } else { Err(Refusal(None)) };
    match cond {
        skill::condition::SkillCondition::EquipWeapon { mask } => {
            ok(weapon_mask(world, caster).is_some_and(|(equipped, _)| equipped & mask != 0))
        }
        skill::condition::SkillCondition::EquipShield => ok(has_shield(world, caster)),
        skill::condition::SkillCondition::HandedWeapon { mask, two_handed } => {
            ok(weapon_mask(world, caster)
                .is_some_and(|(equipped, lr_hand)| equipped & mask != 0 && lr_hand == *two_handed))
        }
        skill::condition::SkillCondition::Encumbered {
            weight_percent,
            slots_percent,
        } => ok(free_percent(world, caster)
            .is_some_and(|(slots, weight)| slots >= *slots_percent && weight >= *weight_percent)),
        skill::condition::SkillCondition::RemainVital {
            vital,
            amount,
            percent,
            affect,
        } => ok(remain_vital(
            world, caster, target, *vital, *amount, *percent, *affect,
        )),
        skill::condition::SkillCondition::EnergySaved { amount } => {
            ok(charges(world, caster) >= *amount)
        }
        skill::condition::SkillCondition::CanBookmarkAddSlot { slots } => {
            can_bookmark_add_slot(world, caster, *slots)
        }
        skill::condition::SkillCondition::SoulSaved { amount } => {
            ok(helpers::player(world, caster).is_some_and(|p| p.souls >= *amount))
        }
        skill::condition::SkillCondition::SoulMax => ok(helpers::player(world, caster)
            .is_some_and(|p| {
                p.souls < crate::game_loop::skills::effects::souls::max_souls(world, caster)
            })),
        skill::condition::SkillCondition::EnergyMax { amount } => {
            if charges(world, caster) >= *amount {
                Err(Refusal(Some(RefusalLine::Sm(
                    sm_ids::YOUR_FORCE_HAS_REACHED_MAXIMUM_CAPACITY,
                ))))
            } else {
                Ok(())
            }
        }
        skill::condition::SkillCondition::CanEscape => {
            ok(!super::abnormal::cannot_escape(world, caster))
        }
        skill::condition::SkillCondition::InsideSiegeZone => {
            ok(in_active_siege_zone(world, caster))
        }
        skill::condition::SkillCondition::NotInUnderwater => ok(
            !crate::game_loop::space::zones::has_zone_flag(world, caster, ZoneKind::Water),
        ),
        skill::condition::SkillCondition::Mounted { kind } => {
            let want = match kind {
                skill::MountKind::Strider => MOUNT_STRIDER,
                skill::MountKind::Wyvern => MOUNT_WYVERN,
            };
            ok(helpers::player(world, caster).is_some_and(|p| p.mount_type == want))
        }
        skill::condition::SkillCondition::CheckSex { is_female } => {
            ok(helpers::player(world, caster).is_some_and(|p| p.is_female == *is_female))
        }
        skill::condition::SkillCondition::SocialClass { social_class } => {
            ok(social_class_passes(world, caster, *social_class))
        }
        skill::condition::SkillCondition::CheckLevel { min, max, affect } => {
            ok(check_level(world, caster, target, *min, *max, *affect))
        }
        skill::condition::SkillCondition::CanTransform { transform_id } => {
            can_transform(world, caster, *transform_id)
        }
        skill::condition::SkillCondition::CanSummon => {
            ok(can_summon(world, caster)).and_then(|()| not_on_air_ship(world, caster))
        }
        skill::condition::SkillCondition::CanSummonPet => can_summon_pet(world, caster),
        skill::condition::SkillCondition::OpMainjob => {
            ok(helpers::player(world, caster).is_some_and(|p| p.class_index == 0))
        }
        skill::condition::SkillCondition::CannotUseInTransform { transform_id } => {
            ok(not_in_transform(world, caster, *transform_id))
        }
        skill::condition::SkillCondition::OpPledge { level } => ok(helpers::player(world, caster)
            .and_then(|p| world.clans.get(&p.clan_id))
            .is_some_and(|c| c.level >= *level)),
        skill::condition::SkillCondition::OpCheckResidence {
            residence_ids,
            is_within,
        } => ok(check_residence(world, caster, residence_ids, *is_within)),
        skill::condition::SkillCondition::OpNeedAgathion => ok(world
            .objects
            .get_component::<data::model::Player>(&caster)
            .is_some_and(|p| p.agathion_id != 0)),
        skill::condition::SkillCondition::CanSummonCubic => ok(helpers::player(world, caster)
            .is_some_and(|p| !p.is_mounted())
            && !helpers::is_alike_dead(world, caster)
            && !in_observer_mode(world, caster)
            && !crate::game_loop::combat::spawn_protection::is_protected(world, caster)),
        skill::condition::SkillCondition::OpSweeper => op_sweeper(world, caster, target),
        skill::condition::SkillCondition::TargetMyMentee => {
            ok(world.objects.has_component::<data::model::Player>(&target)
                && world.mentoring.is_pair(caster, target))
        }
        skill::condition::SkillCondition::CanSummonSiegeGolem => {
            can_summon_siege_golem(world, caster)
        }
        skill::condition::SkillCondition::BuildCamp => build_camp(world, caster),
        skill::condition::SkillCondition::Constant { passes } => ok(*passes),
        skill::condition::SkillCondition::Instantzone { instance_id } => ok(world
            .instances
            .get(helpers::instance_of(world, caster))
            .is_some_and(|i| i.template_id == *instance_id)),
        skill::condition::SkillCondition::NotInstantzone => {
            ok(helpers::instance_of(world, caster) == 0)
        }
        skill::condition::SkillCondition::NotOnAirShip => ok(is_player(world, caster)
            && !crate::game_loop::space::airships::in_air_ship(world, caster)),
        skill::condition::SkillCondition::CheckAbnormal {
            abnormal_type,
            level,
            has_abnormal,
            affect,
        } => ok(check_abnormal(
            world,
            caster,
            target,
            abnormal_type,
            *level,
            *has_abnormal,
            *affect,
        )),
        skill::condition::SkillCondition::CheckClass {
            class_id,
            affect,
            is_within,
        } => ok(check_class(
            world, caster, target, *class_id, *affect, *is_within,
        )),
        skill::condition::SkillCondition::CheckClassList {
            class_ids,
            affect,
            is_within,
        } => ok(check_class_list(
            world, caster, target, class_ids, *affect, *is_within,
        )),
        skill::condition::SkillCondition::CheckSkillList { skill_ids, affect } => {
            ok(check_skill_list(world, caster, target, skill_ids, *affect))
        }
        skill::condition::SkillCondition::CheckCastRange { distance } => {
            ok(far_enough_and_visible(world, caster, target, *distance))
        }
        skill::condition::SkillCondition::Blink { angle, range } => {
            ok(can_blink(world, caster, *angle, *range))
        }
        skill::condition::SkillCondition::NotOlympiad => {
            ok(is_player(world, caster) && !world.olympiad.is_in_mode(caster))
        }
        skill::condition::SkillCondition::NotCursed => {
            ok(helpers::player(world, caster).is_some_and(|p| p.cursed_weapon_equipped_id == 0))
        }
        skill::condition::SkillCondition::PkCount { affect } => {
            ok(has_pk_count(world, caster, target, *affect))
        }
        skill::condition::SkillCondition::TargetMyPledge => {
            let clan = clans::clan_of_or_zero(world, caster);
            ok(is_player(world, target)
                && clan != 0
                && clan == clans::clan_of_or_zero(world, target))
        }
        skill::condition::SkillCondition::PeaceZone { inside } => {
            ok(crate::game_loop::space::zones::in_zone(world, caster, ZoneKind::Peace) == *inside)
        }
        skill::condition::SkillCondition::EquipItem { item_ids, affect } => {
            ok(equips_item(world, caster, target, item_ids, *affect))
        }
        skill::condition::SkillCondition::TargetNoPrivateStore => {
            ok(helpers::player(world, target).is_none_or(|p| p.store_type == 0))
        }
        skill::condition::SkillCondition::HaveSummon => {
            ok(crate::game_loop::servitor::first_servitor(world, caster).is_some())
        }
        skill::condition::SkillCondition::NeedSummonOrPet { npc_ids } => {
            ok(crate::game_loop::servitor::pet_of(world, caster)
                .into_iter()
                .chain(crate::game_loop::servitor::servitors_of(world, caster))
                .any(|oid| npc_ids.contains(&template_id_of(world, oid))))
        }
        skill::condition::SkillCondition::HaveSummonedNpc { npc_id } => {
            ok(has_summoned_npc(world, caster, *npc_id))
        }
        skill::condition::SkillCondition::Subjob => {
            ok(helpers::player(world, caster).is_some_and(|p| p.class_index != 0))
        }
        skill::condition::SkillCondition::AffectedBySkill {
            skill_id,
            skill_level,
        } => ok(affected_by_skill(world, caster, *skill_id, *skill_level)),
        skill::condition::SkillCondition::NotAffectedBySkill {
            skill_id,
            skill_level,
        } => ok(not_affected_by_skill(
            world,
            caster,
            *skill_id,
            *skill_level,
        )),
        skill::condition::SkillCondition::CheckCrtEffect => {
            ok(crate::game_loop::npc::npc_template(world, target).is_some_and(|t| t.ex_crt_effect))
        }
        // Any listed residence counts, not only the first running siege found
        // at the spot.
        skill::condition::SkillCondition::InSiege { residence_ids } => {
            ok(in_siege(world, caster, residence_ids))
        }
        skill::condition::SkillCondition::EquipArmor { mask } => ok(world
            .objects
            .get_component::<Inventory>(&caster)
            .is_some_and(|inv| wears_armor_of(inv, &world.data.item_data, *mask))),
        skill::condition::SkillCondition::EquipSigil => ok(world
            .objects
            .get_component::<Inventory>(&caster)
            .is_some_and(|inv| holds_sigil(inv, &world.data.item_data))),
        skill::condition::SkillCondition::EquippedCloakEnchant { amount } => ok(world
            .objects
            .get_component::<Inventory>(&caster)
            .and_then(|inv| inv.paperdoll_item(PaperdollSlot::Cloak))
            .is_some_and(|cloak| cloak.enchant_level >= *amount)),
        skill::condition::SkillCondition::ChangeWeapon => {
            ok(crate::game_loop::items::weapon_template(world, caster)
                .is_some_and(|t| t.change_weapon_id != 0)
                && !helpers::has_item_request(world, caster))
        }
        skill::condition::SkillCondition::CanSummonMulti { summon_points } => {
            can_summon_multi(world, caster, *summon_points)
        }
        skill::condition::SkillCondition::VitalityRoom { amount } => ok(is_player(world, caster)
            && crate::game_loop::character::vitality::vitality_points(world, caster) + *amount
                <= data::model::MAX_VITALITY_POINTS),
        skill::condition::SkillCondition::CanRefuelAirship { amount } => ok(
            crate::game_loop::space::clan_airships::can_refuel(world, caster, *amount),
        ),
        skill::condition::SkillCondition::PossessHolything => {
            possess_holything(world, caster, skill, target)
        }
        skill::condition::SkillCondition::CheckFlag => check_flag(world, caster, target),
        skill::condition::SkillCondition::CallPc => call_pc(world, caster, target),
        skill::condition::SkillCondition::CanUntransform => can_untransform(world, caster),
        skill::condition::SkillCondition::TargetPc => ok(is_player(world, target)),
        skill::condition::SkillCondition::TargetRace { race } => {
            ok(race_of(world, target) == Some(*race))
        }
        skill::condition::SkillCondition::TargetMyParty { include_me } => {
            ok(target_in_my_party(world, caster, target, *include_me))
        }
        skill::condition::SkillCondition::ConsumeBody => {
            if is_consumable_corpse(world, target) {
                Ok(())
            } else {
                Err(Refusal(Some(RefusalLine::Sm(sm_ids::INVALID_TARGET))))
            }
        }
        skill::condition::SkillCondition::Unlock => {
            ok(is_door(world, target) || is_chest(world, target))
        }
        skill::condition::SkillCondition::Resurrection => resurrection(world, caster, target),
        skill::condition::SkillCondition::SkillAcquire {
            skill_id,
            has_learned,
        } => ok(target != 0 && knows_skill(world, target, *skill_id) == *has_learned),
        // The level must match exactly; the negative form means "not at that
        // level", not "absent".
        skill::condition::SkillCondition::SkillKnown {
            skill_id,
            skill_level,
            has_learned,
        } => ok(knows_skill_at_level(world, caster, *skill_id, *skill_level) == *has_learned),
        skill::condition::SkillCondition::Home { residence } => {
            ok(owns_residence(world, caster, *residence))
        }
        skill::condition::SkillCondition::TargetDoor { door_ids } => {
            ok(is_door(world, target) && door_ids.contains(&template_id_of(world, target)))
        }
        // Reads the caster's selection, not the resolved target: they differ
        // for `SELF` skills.
        skill::condition::SkillCondition::TargetNpc { npc_ids } => {
            ok(target_npc(world, caster, target, npc_ids))
        }
        skill::condition::SkillCondition::Companion { kind } => ok(match kind {
            skill::condition::CompanionKind::Pet => is_pet(world, target),
            skill::condition::CompanionKind::MySummon => {
                super::super::servitor::servitors_of(world, caster).contains(&target)
            }
        }),
        skill::condition::SkillCondition::Alignment { affect, chaotic } => {
            ok(alignment_matches(world, caster, target, *affect, *chaotic))
        }
        skill::condition::SkillCondition::ExistNpc(c) => {
            let found = super::cast::op_exist_npc_around(world, caster, c);
            ok(if found { c.is_around } else { !c.is_around })
        }
    }
}

fn subject_of(affect: skill::AffectType, caster: i32, target: i32) -> Option<i32> {
    match affect {
        skill::AffectType::Caster => Some(caster),
        skill::AffectType::Target => Some(target).filter(|t| *t != 0),
        skill::AffectType::Both => None,
    }
}

fn remain_vital(
    world: &World,
    caster: i32,
    target: i32,
    vital: skill::Vital,
    amount: i32,
    percent: skill::PercentType,
    affect: skill::AffectType,
) -> bool {
    subject_of(affect, caster, target).is_some_and(|oid| {
        vital_percent(world, oid, vital).is_some_and(|cur| percent.test(cur, amount))
    })
}

fn can_bookmark_add_slot(world: &World, caster: i32, slots: i32) -> Result<(), Refusal> {
    if helpers::player(world, caster).is_none() {
        Err(Refusal(None))
    } else if crate::game_loop::character::bookmarks::slots(world, caster) + slots
        > crate::game_loop::character::bookmarks::MAX_SLOTS
    {
        Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::YOUR_NUMBER_OF_MY_TELEPORTS_SLOTS_HAS_REACHED_ITS_MAXIMUM_LIMIT,
        ))))
    } else {
        Ok(())
    }
}

fn social_class_passes(world: &World, caster: i32, social_class: i32) -> bool {
    helpers::player(world, caster).is_some_and(|p| {
        if p.clan_id == 0 {
            return false;
        }
        let leader = is_clan_leader(world, p);
        // -1 means leader only; a leader passes in any case.
        leader || (social_class != -1 && p.pledge_type >= social_class)
    })
}

fn check_abnormal(
    world: &World,
    caster: i32,
    target: i32,
    abnormal_type: &str,
    level: i32,
    has_abnormal: bool,
    affect: skill::AffectType,
) -> bool {
    subject_of(affect, caster, target)
        .is_some_and(|oid| has_abnormal_at_least(world, oid, abnormal_type, level) == has_abnormal)
}

fn check_class(
    world: &World,
    caster: i32,
    target: i32,
    class_id: Option<i32>,
    affect: skill::AffectType,
    is_within: bool,
) -> bool {
    let is_class =
        |oid: i32| helpers::player(world, oid).map(|p| is_within == (Some(p.class_id) == class_id));
    match affect {
        skill::AffectType::Caster => is_class(caster) == Some(true),
        skill::AffectType::Target => {
            crate::game_loop::servitor::owner_of(world, target).and_then(is_class) == Some(true)
        }
        skill::AffectType::Both => false,
    }
}

fn check_class_list(
    world: &World,
    caster: i32,
    target: i32,
    class_ids: &[i32],
    affect: skill::AffectType,
    is_within: bool,
) -> bool {
    subject_of(affect, caster, target)
        .and_then(|oid| helpers::player(world, oid))
        .is_some_and(|p| class_ids.contains(&p.class_id) == is_within)
}

fn has_pk_count(world: &World, caster: i32, target: i32, affect: skill::AffectType) -> bool {
    subject_of(affect, caster, target)
        .and_then(|oid| helpers::player(world, oid))
        .is_some_and(|p| p.pk_kills > 0)
}

fn in_siege(world: &World, caster: i32, residence_ids: &[i32]) -> bool {
    maybe_position(world, caster).is_some_and(|pos| {
        world
            .data
            .zone_data
            .siege_residences_at(pos.x, pos.y, pos.z)
            .any(|id| {
                residence_ids.contains(&id) && world.sieges.get(&id).is_some_and(|s| s.in_progress)
            })
    })
}

/// Refused by a servitor that costs no points, by a fifth servitor, by the
/// usual summon gate, on an airship (the one refusal with a line) and by the
/// points cap.
fn can_summon_multi(world: &World, caster: i32, summon_points: i32) -> Result<(), Refusal> {
    let ok = |b: bool| if b { Ok(()) } else { Err(Refusal(None)) };
    let servitors = crate::game_loop::servitor::servitors_of(world, caster).len();
    let used = crate::game_loop::servitor::summon_points_used(world, caster);
    ok(can_summon(world, caster) && !(servitors == 1 && used == 0) && servitors <= 4)
        .and_then(|()| not_on_air_ship(world, caster))
        .and_then(|()| {
            ok(
                used + summon_points
                    <= crate::game_loop::servitor::max_summon_points(world, caster),
            )
        })
}

fn target_npc(world: &World, caster: i32, target: i32, npc_ids: &[i32]) -> bool {
    let actual = if is_player(world, caster) {
        crate::game_loop::combat::target::current(world, caster)
    } else {
        Some(target)
    };
    actual.is_some_and(|t| {
        (is_npc(world, t) || is_door(world, t)) && npc_ids.contains(&template_id_of(world, t))
    })
}

fn alignment_matches(
    world: &World,
    caster: i32,
    target: i32,
    affect: skill::AffectType,
    chaotic: bool,
) -> bool {
    let test = |oid: i32| {
        world
            .objects
            .get_component::<Player>(&oid)
            .is_some_and(|p| (p.reputation < 0) == chaotic)
    };
    match affect {
        skill::AffectType::Caster => test(caster),
        skill::AffectType::Target => is_player(world, target) && test(target),
        skill::AffectType::Both => false,
    }
}

fn check_level(
    world: &World,
    caster: i32,
    target: i32,
    min: i32,
    max: i32,
    affect: skill::AffectType,
) -> bool {
    let subject = match affect {
        skill::AffectType::Caster => Some(caster),
        skill::AffectType::Target => Some(target).filter(|t| is_player(world, *t)),
        skill::AffectType::Both => None,
    };
    subject
        .and_then(|oid| helpers::level_of(world, oid))
        .is_some_and(|lvl| lvl >= min && lvl <= max)
}

fn not_in_transform(world: &World, caster: i32, transform_id: i32) -> bool {
    helpers::player(world, caster).is_none_or(|p| {
        if transform_id > 0 {
            p.transform_id != transform_id
        } else {
            p.transform_id == 0
        }
    })
}

fn check_skill_list(
    world: &World,
    caster: i32,
    target: i32,
    skill_ids: &[i32],
    affect: skill::AffectType,
) -> bool {
    let knows_any = |oid: i32| skill_ids.iter().any(|id| knows_skill(world, oid, *id));
    match affect {
        skill::AffectType::Caster => knows_any(caster),
        skill::AffectType::Target => {
            crate::game_loop::servitor::owner_of(world, target).is_some_and(knows_any)
        }
        skill::AffectType::Both => false,
    }
}

fn equips_item(
    world: &World,
    caster: i32,
    target: i32,
    item_ids: &[i32],
    affect: skill::AffectType,
) -> bool {
    let wears = |oid: i32| wears_any(world, oid, item_ids);
    let target_player = is_player(world, target);
    match affect {
        skill::AffectType::Caster => wears(caster),
        skill::AffectType::Target => target_player && wears(target),
        skill::AffectType::Both => target_player && wears(target) && wears(caster),
    }
}

fn has_summoned_npc(world: &World, caster: i32, npc_id: i32) -> bool {
    world
        .npcs_with_id(npc_id)
        .iter()
        .any(|oid| world.comp_is::<SummonerRef>(*oid, |s| s.0 == caster))
}

fn affected_by_skill(world: &World, caster: i32, skill_id: i32, skill_level: i32) -> bool {
    world
        .objects
        .get_component::<components::skills::Buffs>(&caster)
        .is_some_and(|b| {
            b.0.iter().any(|e| {
                e.skill_id == skill_id && (skill_level <= 0 || e.skill_level >= skill_level)
            })
        })
}

fn not_affected_by_skill(world: &World, caster: i32, skill_id: i32, skill_level: i32) -> bool {
    world
        .objects
        .get_component::<components::skills::Buffs>(&caster)
        .and_then(|b| b.0.iter().find(|e| e.skill_id == skill_id))
        .is_none_or(|e| skill_level > 0 && e.skill_level < skill_level)
}

fn knows_skill_at_level(world: &World, caster: i32, skill_id: i32, skill_level: i32) -> bool {
    world
        .objects
        .get_component::<components::skills::SkillBook>(&caster)
        .and_then(|b| b.0.get(&skill_id).copied())
        == Some(skill_level)
}

/// Ownership only: a siege defender who owns no residence is refused.
fn owns_residence(world: &World, caster: i32, residence: skill::condition::ResidenceType) -> bool {
    use data::model::skill::condition::ResidenceType;
    let Some(clan_id) = clans::clan_of(world, caster) else {
        return false;
    };
    match residence {
        ResidenceType::Castle => world.clans.get(&clan_id).is_some_and(|c| c.castle_id > 0),
        ResidenceType::ClanHall => world.clan_halls.values().any(|h| h.owner_id == clan_id),
        ResidenceType::Fortress => crate::game_loop::fort::fort_of(world, clan_id) != 0,
    }
}

/// The template id (door id or npc id), not the runtime object id.
fn template_id_of(world: &World, object_id: i32) -> i32 {
    if let Some(d) = world
        .objects
        .get_component::<data::model::door::Door>(&object_id)
    {
        return d.door_id;
    }
    world
        .objects
        .get_component::<data::model::npc::Npc>(&object_id)
        .map_or(0, |n| n.npc_id)
}

fn is_npc(world: &World, object_id: i32) -> bool {
    world.has::<Npc>(object_id)
}

fn is_pet(world: &World, object_id: i32) -> bool {
    world.has::<PetOf>(object_id)
}
