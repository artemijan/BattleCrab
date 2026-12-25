//! Round 29 backlog (UserInfo masks): the `recalculateStats(true)` paths other
//! than a buff landing and leaving — the passive pump, the day/night flip,
//! augment options and clan skills — end in `broadcastModifiedStats`' masked
//! `UserInfo`, not the full one.

use super::*;
use crate::game_loop::stats::{night_stats, options, passive_skills};
use data::enums::UserInfoType;
use data::model::skill::effects::{SkillEffect, StatModifierEffect};
use data::option_data::OptionEntry;

/// The mask bytes `broadcastModifiedStats` builds: SLOTS + ENCHANTLEVEL and
/// `blocks`.
pub(crate) fn mask_of(blocks: &[UserInfoType]) -> [u8; 3] {
    let mut mask = [0u8; 3];
    for t in [UserInfoType::Slots, UserInfoType::EnchantLevel]
        .iter()
        .chain(blocks)
    {
        let i = t.mask();
        mask[i / 8] |= 0x80 >> (i % 8);
    }
    mask
}

/// The mask of the last `UserInfo` among `pkts`.
fn last_user_info(pkts: &[Vec<u8>]) -> Option<[u8; 3]> {
    pkts.iter()
        .rev()
        .find(|p| p[0] == network::user_info::OPCODE_USER_INFO)
        .map(|p| p[11..14].try_into().unwrap())
}

pub(crate) fn char_info_pending(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.char_info_pending)
}

/// A passive skill pumping `stat` by 20 %.
fn passive(id: i32, stat: Stat) -> data::model::skill::Skill {
    let mut pump = test_stat_modifier_effect();
    pump.stat = stat;
    data::model::skill::Skill {
        id,
        level: 1,
        operate_type: data::model::skill::target::OperateType::Passive,
        effects: vec![SkillEffect::StatModifier(pump)],
        ..Default::default()
    }
}

/// The passive pump (`refresh_conditioned_passives`, the port's
/// `recalculateStats(true)` on equip, skill and henna changes): a passive
/// moving pAtk sends the STATS block, not the full `UserInfo`, and a re-pump
/// that moves nothing sends none.
#[test]
fn a_passive_pump_sends_only_the_changed_blocks() {
    const OID: i32 = 2901;
    let (mut world, ..) = cast_test_world();
    let mut rx = ingame_caster(&mut world, 1, OID, 0, 0);
    world
        .data
        .skill_data
        .insert_for_test(passive(29_001, Stat::PhysicalAttack));
    world
        .objects
        .get_component_mut::<SkillBook>(&OID)
        .unwrap()
        .0
        .insert(29_001, 1);
    drain(&mut rx);

    passive_skills::refresh_conditioned_passives(&mut world, OID);
    assert_eq!(
        last_user_info(&drain(&mut rx)),
        Some(mask_of(&[UserInfoType::Stats]))
    );
    assert!(char_info_pending(&world, OID), "onlookers get CharInfo");

    passive_skills::refresh_conditioned_passives(&mut world, OID);
    assert_eq!(last_user_info(&drain(&mut rx)), None, "nothing moved");
}

/// `NightStatModify.onDayNightChange` → `recalculateStats(true)`: Shadow
/// Sense's accuracy coming and going is the STATS block.
#[test]
fn the_night_flip_sends_the_stats_block() {
    const OID: i32 = 2902;
    const SHADOW_SENSE: i32 = 294;
    /// Game-minute 0 (night) and 06:00 (day), in real milliseconds.
    const NIGHT: i64 = 0;
    const DAY: i64 = 360 * 10_000;
    let (mut world, ..) = cast_test_world();
    world.data.skill_data = dist::skills_owned();
    let mut rx = ingame_caster(&mut world, 1, OID, 0, 0);
    world
        .objects
        .get_component_mut::<SkillBook>(&OID)
        .unwrap()
        .0
        .insert(SHADOW_SENSE, 1);
    world.forced_now_millis = Some(DAY);
    passive_skills::refresh_conditioned_passives(&mut world, OID);
    drain(&mut rx);

    world.forced_now_millis = Some(NIGHT);
    night_stats::on_day_night_change(&mut world, true);
    assert_eq!(
        last_user_info(&drain(&mut rx)),
        Some(mask_of(&[UserInfoType::Stats]))
    );

    world.forced_now_millis = Some(DAY);
    night_stats::on_day_night_change(&mut world, false);
    assert_eq!(
        last_user_info(&drain(&mut rx)),
        Some(mask_of(&[UserInfoType::Stats]))
    );
}

/// `Options.apply` / `Options.remove` end in `recalculateStats(true)`: an
/// option moving max HP sends MAX_HPCPMP when it goes on and when it comes
/// off. The port sent nothing for an option without passive skills.
#[test]
fn an_option_sends_the_blocks_it_moves() {
    const OID: i32 = 2903;
    let (mut world, ..) = test_world();
    world.data.options.insert_for_test(OptionEntry {
        id: 92_901,
        effects: vec![StatModifierEffect {
            stat: Stat::MaxHp,
            mode: data::model::stats::StatModifierType::Diff,
            amount: 100.0,
            armor_condition: 0,
            weapon_condition: 0,
            qualifier: None,
            two_handed: false,
            hp_percent: 0,
        }],
        ..Default::default()
    });
    let mut rx = ingame_player(&mut world, 1, OID, 0, 0, 0);
    drain(&mut rx);

    options::apply_option_id(&mut world, OID, 92_901);
    assert_eq!(
        last_user_info(&drain(&mut rx)),
        Some(mask_of(&[UserInfoType::MaxHpCpMp]))
    );

    options::remove_option_ids(&mut world, OID, &[92_901]);
    assert_eq!(
        last_user_info(&drain(&mut rx)),
        Some(mask_of(&[UserInfoType::MaxHpCpMp]))
    );
}

/// `Clan.addNewSkill` → `addSkill(skill, false)` → `recalculateStats(true)`:
/// each online member gets the blocks of the stats the clan passive moved,
/// not the full `UserInfo` the port used to send.
#[test]
fn a_clan_passive_sends_only_the_changed_blocks() {
    const LEADER: i32 = 2904;
    const MEMBER: i32 = 2905;
    const CLAN_ID: i32 = 0x3000_0129;
    let (mut world, _db, _link) = quest_test_world();
    world
        .data
        .skill_data
        .insert_for_test(passive(29_002, Stat::PhysicalAttack));
    let mut a = ingame_player(&mut world, 1, LEADER, 0, 0, 0);
    let mut b = ingame_player(&mut world, 2, MEMBER, 40, 0, 0);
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
    drain(&mut a);
    drain(&mut b);

    crate::game_loop::clans::add_clan_skill(&mut world, CLAN_ID, 29_002, 1);
    for rx in [&mut a, &mut b] {
        assert_eq!(
            last_user_info(&drain(rx)),
            Some(mask_of(&[UserInfoType::Stats]))
        );
    }
}
