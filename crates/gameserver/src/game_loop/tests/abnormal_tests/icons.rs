//! `EffectList.updateEffectIcons` beyond the self bar: the party window row
//! (`PartySpelled`), the healing-potion slot (`ShortBuffStatusUpdate`), and the
//! infinite time toggles and auras show.

use super::*;

const POTION_ID: i32 = 9330;

const PUMP_ID: i32 = 9331;

/// A buff that only pumps a stat, so landing it changes nothing else.
fn pump(id: i32, abnormal: &str) -> Skill {
    Skill {
        is_debuff: false,
        effect_point: 100,
        ..cc_skill(
            id,
            SkillEffect::StatModifier(model::skill::effects::StatModifierEffect {
                stat: Stat::RunSpeed,
                mode: model::stats::StatModifierType::Diff,
                amount: 1.0,
                ..Default::default()
            }),
            abnormal,
        )
    }
}

fn icons_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = cc_world();
    world
        .data
        .skill_data
        .insert_for_test(pump(POTION_ID, "HP_RECOVER"));
    world
        .data
        .skill_data
        .insert_for_test(pump(PUMP_ID, "PUMP_9331"));
    (world, db, l)
}

/// `(kind, object id, rows)` of every `PartySpelled` waiting on `rx`.
fn party_spelled(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Vec<(i32, i32, i32)> {
    drain(rx)
        .iter()
        .filter(|p| p.first() == Some(&0xF4))
        .map(|p| {
            let int = |at: usize| i32::from_le_bytes(p[at..at + 4].try_into().unwrap());
            (int(1), int(5), int(9))
        })
        .collect()
}

/// A buff on a party member shows in everyone's party window — the member's
/// own included, as Java's `party.broadcastPacket` does. Outside a party no
/// `PartySpelled` is built for a player at all.
#[test]
fn a_party_member_s_buffs_reach_the_party_window() {
    let (mut world, _db, _l) = icons_world();
    let mut caster = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let mut victim = ingame_caster(&mut world, VICTIM_CID, VICTIM, 50, 0);

    land(&mut world, PUMP_ID, VICTIM);
    assert!(party_spelled(&mut victim).is_empty(), "no party, no row");

    make_party(&mut world, &[CASTER, VICTIM], LootRule::FindersKeepers);
    drain(&mut caster);
    drain(&mut victim);
    land(&mut world, PUMP_ID, VICTIM);
    advance_ticks(&mut world, 10); // the icon update goes out 300 ms later
    assert_eq!(party_spelled(&mut caster), vec![(0, VICTIM, 1)]);
    assert_eq!(party_spelled(&mut victim), vec![(0, VICTIM, 1)]);
}

/// A healing potion (`abnormalType HP_RECOVER`) fills the short-buff slot and
/// stays out of the buff bar; when it wears off the slot is reset to zeros.
#[test]
fn a_healing_potion_goes_to_the_short_buff_slot() {
    let (mut world, _db, _l) = icons_world();
    let _caster = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let mut victim = ingame_caster(&mut world, VICTIM_CID, VICTIM, 50, 0);
    drain(&mut victim);

    land(&mut world, POTION_ID, VICTIM);
    advance_ticks(&mut world, 10); // the icon update goes out 300 ms later
    let pkts = drain(&mut victim);
    let short: Vec<_> = pkts.iter().filter(|p| p[0] == 0xFA).collect();
    assert_eq!(short.len(), 1, "one ShortBuffStatusUpdate");
    let s = short[0];
    assert_eq!(i32::from_le_bytes(s[1..5].try_into().unwrap()), POTION_ID);
    assert_eq!(i16::from_le_bytes([s[5], s[6]]), 1, "level");
    assert_eq!(
        i32::from_le_bytes(s[9..13].try_into().unwrap()),
        8,
        "seconds left when the bar goes out 300 ms after the landing"
    );
    let asu = pkts.iter().find(|p| p[0] == 0x85).expect("buff bar");
    assert_eq!(
        i16::from_le_bytes([asu[1], asu[2]]),
        0,
        "not on the buff bar"
    );

    crate::game_loop::skills::effects::handle_buff_expire(&mut world, VICTIM, POTION_ID);
    advance_ticks(&mut world, 10); // the icon update goes out 300 ms later
    let pkts = drain(&mut victim);
    let reset: Vec<_> = pkts.iter().filter(|p| p[0] == 0xFA).collect();
    assert_eq!(reset.len(), 1, "the slot is cleared once");
    assert!(reset[0][1..].iter().all(|&b| b == 0), "RESET_SHORT_BUFF");

    // Nothing left to clear: the next refresh sends no second reset.
    land(&mut world, PUMP_ID, VICTIM);
    assert_eq!(drain_count(&mut victim, 0xFA), 0);
}

/// The self bar writes `-1` for a toggle and for an aura; a toggle never
/// reaches the party window.
#[test]
fn toggles_and_auras_show_no_time() {
    let row = |toggle: bool, aura: bool| {
        let b = model::skill::active_buff::ActiveBuff {
            expires_at_tick: 1000,
            toggle,
            aura,
            ..test_buff()
        };
        let pkt = crate::network::enter_world::abnormal_status_update(&Buffs(vec![b]), 0);
        // count(2) id(4) level(2) sub(2) type(4) → time at 15.
        i16::from_le_bytes([pkt[15], pkt[16]])
    };
    assert_eq!(row(false, false), 100);
    assert_eq!(row(true, false), -1);
    assert_eq!(row(false, true), -1);

    let (mut world, _db, _l) = icons_world();
    let mut caster = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let _victim = ingame_caster(&mut world, VICTIM_CID, VICTIM, 50, 0);
    make_party(&mut world, &[CASTER, VICTIM], LootRule::FindersKeepers);
    world
        .objects
        .get_component_mut::<Buffs>(&VICTIM)
        .unwrap()
        .0
        .push(model::skill::active_buff::ActiveBuff {
            toggle: true,
            ..test_buff()
        });
    drain(&mut caster);
    crate::game_loop::skills::effects::damage::send_effect_icons(&mut world, VICTIM);
    assert_eq!(party_spelled(&mut caster), vec![(0, VICTIM, 0)]);
}
