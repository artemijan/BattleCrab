//! `ItemTemplate.checkCondition` — the `<cond>` gate on equipping and using an
//! item, and the `checkItemRestriction` sweep that takes off what stopped
//! qualifying (`game_loop::items::conditions`).

use super::*;
use data::enums::Race;
use data::item_cond::{Cond, CondMessage, ItemCondition};
use data::item_data::kinds::ItemKind;
use data::item_data::template::ItemTemplate;
use data::item_data::{SLOT_BACK, SLOT_HEAD, SLOT_R_HAND};
use network::server_packets::sm_ids;

const CID: u32 = 1;
const PLAYER: i32 = 3001;
/// The gated item's template id and the object id it is given as.
const ITEM: i32 = 8100;
const ITEM_OID: i32 = 9500;

/// A one-block gated item. `msg_id` is the block's own refusal line, exactly as
/// the datapack spells it.
fn gated_item(world: &mut World, item_id: i32, body_part: i64, node: Cond, msg_id: i16) {
    world.data.item_data.insert_for_test(ItemTemplate {
        item_id,
        name: format!("Gated {item_id}"),
        kind: ItemKind::Armor,
        body_part,
        pre_conditions: vec![ItemCondition {
            node,
            message: CondMessage::Sm {
                id: msg_id,
                add_name: false,
            },
        }],
        ..ItemTemplate::for_test()
    });
}

/// A world with one in-game player holding `ITEM_OID`, plus that player's
/// packet queue drained of the login burst.
fn world_with_gated_item(
    node: Cond,
    msg_id: i16,
) -> (World, UnboundedReceiver<bytes::Bytes>, db::CmdRx) {
    let (mut world, db, _l) = cast_test_world();
    let mut rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    gated_item(&mut world, ITEM, SLOT_HEAD, node, msg_id);
    give_item(&mut world, PLAYER, ITEM_OID, ITEM, 1);
    drain(&mut rx);
    (world, rx, db)
}

fn is_equipped(world: &World, item_object_id: i32) -> bool {
    world
        .bag(PLAYER)
        .paperdoll_slot_of(item_object_id)
        .is_some()
}

fn set_player(world: &mut World, f: impl FnOnce(&mut Player)) {
    f(world.player_mut(PLAYER));
}

/// The gate itself: a race-locked item is not worn, and the refusal is the
/// **block's own** message id rather than a generic one.
#[test]
fn a_race_gated_item_is_refused_with_the_blocks_own_message() {
    let (mut world, mut rx, _db) = world_with_gated_item(Cond::Race(vec![Race::Kamael]), 1518);
    // `dummy_char` is a Human, and no Kamael can exist on this chronicle —
    // which is what makes the 698 Kamael-gated items unwearable here.
    use_item(&mut world, ITEM_OID);

    assert!(!is_equipped(&world, ITEM_OID), "the race gate held");
    assert!(
        has_system_message(&drain(&mut rx), 1518),
        "`<cond msgId=1518>` is what the player is told"
    );

    // The same item on a matching race goes on.
    set_player(&mut world, |p| p.race = Race::Kamael.ordinal());
    use_item(&mut world, ITEM_OID);
    assert!(is_equipped(&world, ITEM_OID));
}

/// Java gates on `!item.isEquipped()`: the check stops an item going **on**,
/// never coming off. Without that leg a player whose state changed while
/// wearing something would be locked into it.
#[test]
fn taking_a_gated_item_off_is_never_refused() {
    let (mut world, mut rx, _db) = world_with_gated_item(Cond::Level(80), 1518);
    set_player(&mut world, |p| p.level = 80);
    use_item(&mut world, ITEM_OID);
    assert!(is_equipped(&world, ITEM_OID), "qualified, so it went on");

    set_player(&mut world, |p| p.level = 1);
    drain(&mut rx);
    use_item(&mut world, ITEM_OID);
    assert!(
        !is_equipped(&world, ITEM_OID),
        "no longer qualified, but still allowed to take it off"
    );
    assert!(
        !has_system_message(&drain(&mut rx), 1518),
        "and told nothing"
    );
}

/// `ConditionPlayerPkCount` is an inclusive **maximum** (`getPkKills() <=
/// value`) — read as a minimum it would gate the 16 items that use it exactly
/// backwards.
#[test]
fn pk_count_is_a_maximum_not_a_minimum() {
    let (mut world, mut rx, _db) = world_with_gated_item(Cond::PkCount(0), 1685);
    use_item(&mut world, ITEM_OID);
    assert!(is_equipped(&world, ITEM_OID), "0 kills passes `<= 0`");

    use_item(&mut world, ITEM_OID); // take off
    set_player(&mut world, |p| p.pk_kills = 1);
    use_item(&mut world, ITEM_OID);
    assert!(!is_equipped(&world, ITEM_OID), "one kill is one too many");
    assert!(
        has_system_message(&drain(&mut rx), 1685),
        "refused with this block's message id"
    );
}

/// A clan leader satisfies **any** `pledgeClass`, and `-1` means leaders only —
/// the two special cases in `ConditionPlayerPledgeClass`, either of which a
/// plain `>=` would get wrong.
#[test]
fn a_clan_leader_passes_any_pledge_class_and_minus_one_means_leaders_only() {
    let (mut world, _rx, _db) = world_with_gated_item(Cond::PledgeClass(8), 1518);
    // Someone else leads, so the rank has to stand on its own.
    world.clans.insert(77, test_clan(77, PLAYER + 1));
    set_player(&mut world, |p| {
        p.clan_id = 77;
        p.pledge_class = 4;
    });
    use_item(&mut world, ITEM_OID);
    assert!(!is_equipped(&world, ITEM_OID), "rank 4 is below 8");

    world.clans.get_mut(&77).unwrap().leader_id = PLAYER;
    use_item(&mut world, ITEM_OID);
    assert!(
        is_equipped(&world, ITEM_OID),
        "the leader passes regardless"
    );

    // `-1`: a rank the leader has and nobody else can reach.
    gated_item(
        &mut world,
        ITEM + 1,
        SLOT_R_HAND,
        Cond::PledgeClass(-1),
        1518,
    );
    give_item(&mut world, PLAYER, ITEM_OID + 1, ITEM + 1, 1);
    use_item(&mut world, ITEM_OID + 1);
    assert!(is_equipped(&world, ITEM_OID + 1));

    world.clans.get_mut(&77).unwrap().leader_id = PLAYER + 1;
    use_item(&mut world, ITEM_OID + 1); // off
    use_item(&mut world, ITEM_OID + 1);
    assert!(
        !is_equipped(&world, ITEM_OID + 1),
        "-1 with no crown fails even at the highest rank"
    );
}

/// `GMItemRestriction` is **True** on this dist, which is what makes the
/// GM exemption inert here — the whole reason the key had nothing to gate
/// before the conditions landed.
#[test]
fn the_gm_exemption_is_switched_off_by_gm_item_restriction() {
    let (mut world, _rx, _db) = world_with_gated_item(Cond::Race(vec![Race::Kamael]), 1518);
    world.data.admin = data::AdminData::load_from(data::DIST_GAME).into();
    set_player(&mut world, |p| p.access_level = 100);
    // The shipped `General.ini` sets `GMItemRestriction = True`; the test
    // world builds a default config, so the dist value is set here rather
    // than assumed.
    world.cfg.general.gm_item_restriction = true;
    use_item(&mut world, ITEM_OID);
    assert!(
        !is_equipped(&world, ITEM_OID),
        "GMItemRestriction=True puts the GM back under the rules"
    );

    world.cfg.general.gm_item_restriction = false;
    use_item(&mut world, ITEM_OID);
    assert!(is_equipped(&world, ITEM_OID), "…and off, they bypass it");
}

/// The Olympiad arm sits *before* the `<cond>` loop and picks its message by
/// whether the item is equippable. It takes the restricted items and the hero
/// ones, whose range is computed from the id (`_heroItem`), not read from a
/// flag, so a hero item with no `<cond>` at all is still refused.
#[test]
fn olympiad_restricted_and_hero_items_are_refused_inside_a_match() {
    // The hero circlet, the one id outside the two ranges.
    const HERO_CIRCLET: i32 = 6842;
    let (mut world, mut rx, _db) = world_with_gated_item(Cond::Level(1), 1518);
    for (item_id, is_oly_restricted) in [(ITEM, true), (HERO_CIRCLET, false)] {
        world.data.item_data.insert_for_test(ItemTemplate {
            item_id,
            name: "Restricted".into(),
            kind: ItemKind::Armor,
            body_part: SLOT_HEAD,
            is_oly_restricted,
            ..ItemTemplate::for_test()
        });
    }
    give_item(&mut world, PLAYER, ITEM_OID + 5, HERO_CIRCLET, 1);
    // Outside a match only a hero wears the circlet.
    set_player(&mut world, |p| p.is_hero = true);
    for item in [ITEM_OID, ITEM_OID + 5] {
        world.olympiad.in_mode.insert(PLAYER);
        drain(&mut rx);
        use_item(&mut world, item);
        assert!(!is_equipped(&world, item), "{item} in a match");
        assert!(
            has_system_message(
                &drain(&mut rx),
                sm_ids::YOU_CANNOT_EQUIP_THAT_ITEM_IN_A_OLYMPIAD_MATCH
            ),
            "{item}: the equip wording, not the use one"
        );

        world.olympiad.in_mode.remove(&PLAYER);
        use_item(&mut world, item);
        assert!(is_equipped(&world, item), "{item} outside a match is gear");
    }
}

/// `_isEventRestricted` answers with a plain `sendMessage`, which is `S1_2`
/// on the wire — not a `SystemMessageId` of its own.
#[test]
fn an_event_restricted_item_is_refused_while_on_an_event() {
    let (mut world, mut rx, _db) = world_with_gated_item(Cond::Level(1), 1518);
    world.data.item_data.insert_for_test(ItemTemplate {
        item_id: ITEM,
        name: "Event-locked".into(),
        kind: ItemKind::Armor,
        body_part: SLOT_HEAD,
        is_event_restricted: true,
        ..ItemTemplate::for_test()
    });
    set_player(&mut world, |p| p.on_event = true);
    use_item(&mut world, ITEM_OID);
    assert!(!is_equipped(&world, ITEM_OID));
    assert!(has_system_message(&drain(&mut rx), sm_ids::S1_2));
}

/// The other half of the gate: what is already worn is re-judged when the
/// state behind the condition moves, and comes off with Java's per-item line.
/// An enchanted item's line carries the enchant level as well as the name.
#[test]
fn check_item_restriction_strips_what_stopped_qualifying() {
    let (plain, enchanted) = (
        sm_ids::S1_HAS_BEEN_UNEQUIPPED,
        sm_ids::S1_S2_HAS_BEEN_UNEQUIPPED,
    );
    for (enchant, said, not_said) in [(0, plain, enchanted), (5, enchanted, plain)] {
        let (mut world, mut rx, _db) = world_with_gated_item(Cond::PkCount(0), 1685);
        use_item(&mut world, ITEM_OID);
        assert!(is_equipped(&world, ITEM_OID));
        world.bag_mut(PLAYER).set_item_enchant(ITEM_OID, enchant);
        drain(&mut rx);

        // A PK pushes the wearer past `pkCount="0"`.
        set_player(&mut world, |p| p.pk_kills = 1);
        items::check_item_restriction(&mut world, PLAYER);
        assert!(!is_equipped(&world, ITEM_OID), "+{enchant} stripped");
        let pkts = drain(&mut rx);
        assert!(has_system_message(&pkts, said), "+{enchant}");
        assert!(!has_system_message(&pkts, not_said), "+{enchant}");
    }
}

/// Java `return`s out of the whole sweep when a **cloak** comes off, and says
/// so with the armour-set line. Reproduced deliberately: the message is the
/// one `cloakStatus` exists for.
#[test]
fn a_failing_cloak_ends_the_sweep_with_its_own_message() {
    let (mut world, mut rx, _db) = world_with_gated_item(Cond::PkCount(0), 1685);
    gated_item(&mut world, ITEM + 2, SLOT_BACK, Cond::PkCount(0), 1685);
    give_item(&mut world, PLAYER, ITEM_OID + 2, ITEM + 2, 1);
    use_item(&mut world, ITEM_OID + 2);
    assert!(is_equipped(&world, ITEM_OID + 2), "cloak on");
    drain(&mut rx);

    set_player(&mut world, |p| p.pk_kills = 1);
    items::check_item_restriction(&mut world, PLAYER);
    let pkts = drain(&mut rx);
    assert!(!is_equipped(&world, ITEM_OID + 2));
    assert!(has_system_message(
        &pkts,
        sm_ids::YOUR_CLOAK_HAS_BEEN_UNEQUIPPED_BECAUSE_YOUR_ARMOR_SET_IS_NO_LONGER_COMPLETE
    ));
    assert!(
        !has_system_message(&pkts, sm_ids::S1_HAS_BEEN_UNEQUIPPED),
        "the cloak arm returns instead of falling through to the generic line"
    );
}

/// `cloakStatus` is `PlayerStat._cloakSlot`, whose setter has no caller in the
/// Java tree — so the 49 items gated on it are unwearable on both sides.
#[test]
fn the_cloak_status_gate_is_closed_for_everyone() {
    let (mut world, _rx, _db) = world_with_gated_item(Cond::CloakStatus(true), 2453);
    use_item(&mut world, ITEM_OID);
    assert!(
        !is_equipped(&world, ITEM_OID),
        "nothing sets the cloak slot, in Java either"
    );
}

/// Each condition with a wearer who misses it by the least there is, and the
/// same wearer once they meet it.
#[test]
fn each_condition_opens_for_the_wearer_who_meets_it() {
    use data::model::components::space::InstanceId;
    type Setup = fn(&mut World);
    let cases: [(&str, Cond, Setup, Setup); 6] = [
        // The "Pledge Shield" shape: a per-leaf evaluation could pass on
        // either of the two `<player>` elements.
        (
            "<and> needs every leaf",
            Cond::And(vec![Cond::Level(40), Cond::Sex(1)]),
            |w| {
                w.player_mut(PLAYER).level = 40;
                w.player_mut(PLAYER).is_female = false;
            },
            |w| w.player_mut(PLAYER).is_female = true,
        ),
        // It reads the clan's castle, and `-1` means "any".
        (
            "a castle",
            Cond::HasCastle(-1),
            |w| {
                w.clans.insert(77, test_clan(77, PLAYER));
                w.player_mut(PLAYER).clan_id = 77;
            },
            |w| w.clans.get_mut(&77).unwrap().castle_id = 3,
        ),
        // `instanceId` is the template id, not the runtime one the player's
        // component carries.
        (
            "an instance of the template",
            Cond::InstanceId(vec![43, 44]),
            |_| {},
            |w| {
                let id = w.instances.create(44);
                w.objects.add_components(&PLAYER, InstanceId(id));
            },
        ),
        (
            "MinimumVitalityPoints is a floor",
            Cond::MinimumVitalityPoints(35_000),
            |w| w.player_mut(PLAYER).vitality_points = 34_999,
            |w| w.player_mut(PLAYER).vitality_points = 35_000,
        ),
        // Salvation's; Java tests `getVitalityPoints() < count`.
        (
            "MaximumVitalityPoints is a strict ceiling",
            Cond::MaximumVitalityPoints(140_000),
            |w| w.player_mut(PLAYER).vitality_points = 140_000,
            |w| w.player_mut(PLAYER).vitality_points = 139_999,
        ),
        // `CategoryData.xml` is asked with a player's class id.
        (
            "a category of classes",
            Cond::CategoryType(vec!["TEST_GROUP".into()]),
            |w| {
                w.data.categories.insert_for_test("TEST_GROUP", &[0, 1, 4]);
                w.player_mut(PLAYER).class_id = 7;
            },
            |w| w.player_mut(PLAYER).class_id = 4,
        ),
    ];
    for (label, cond, miss, meet) in cases {
        let (mut world, _rx, _db) = world_with_gated_item(cond, 1518);
        miss(&mut world);
        use_item(&mut world, ITEM_OID);
        assert!(!is_equipped(&world, ITEM_OID), "{label}: missed");
        meet(&mut world);
        use_item(&mut world, ITEM_OID);
        assert!(is_equipped(&world, ITEM_OID), "{label}: met");
    }
}
