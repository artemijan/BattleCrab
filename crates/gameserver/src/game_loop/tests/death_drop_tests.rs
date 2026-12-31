//! Death item drops (G20): the karma penalty for dying as a PK, and the
//! gentler drop a monster kill can cause.

use super::*;
use commons::number::ToNumber;

use crate::game_loop::character::inventory::get_inventory_items_oids;
use data::item_data::template::ItemTemplate;

const VICTIM: i32 = 2001;
const KILLER: i32 = 2002;
const LOOT_ITEM: i32 = 8400;

/// The victim and the killer, side by side, and certain drops: every rate at
/// 100 so the rolls can't hide a wiring bug.
fn drop_world() -> World {
    let (mut world, ..) = cast_test_world();
    {
        let r = &mut world.cfg.rates;
        r.karma_rate_drop = 100;
        r.karma_rate_drop_item = 100;
        r.karma_rate_drop_equip = 100;
        r.karma_rate_drop_equip_weapon = 100;
        r.karma_drop_limit = 10;
        r.karma_pk_limit = 4;
        r.player_rate_drop = 100;
        r.player_rate_drop_item = 100;
        r.player_rate_drop_equip = 100;
        r.player_rate_drop_equip_weapon = 100;
        r.player_drop_limit = 3;
    }
    let _v = ingame_caster(&mut world, 1, VICTIM, 0, 0);
    let _k = ingame_caster(&mut world, 2, KILLER, 50, 0);
    world
}

/// A PK with `pk_kills` past the limit, holding `stacks` distinct items.
fn pk_victim(world: &mut World, stacks: i32) {
    {
        let p = world.player_mut(VICTIM);
        p.reputation = -1000;
        p.pk_kills = 10;
    }
    for i in 0..stacks {
        world.data.item_data.insert_for_test(loot(LOOT_ITEM + i));
        give_item(world, VICTIM, 0x6000_0000 + i, LOOT_ITEM + i, 1);
    }
}

/// How many items (stacks) `oid` carries.
fn item_rows(world: &World, oid: i32) -> usize {
    world.bag(oid).items().len()
}

/// A stackable etc item that may drop.
fn loot(item_id: i32) -> ItemTemplate {
    ItemTemplate {
        item_id,
        name: format!("Loot {item_id}"),
        kind: data::item_data::kinds::ItemKind::Etc,
        type2: 5, // not a weapon, not a quest item
        is_stackable: true,
        ..ItemTemplate::for_test()
    }
}

fn kill_by_player(world: &mut World) {
    crate::game_loop::death::player_do_die(world, VICTIM, KILLER);
}

/// A repeat **PK** killed by another player scatters their inventory. A clean
/// player does not (a karma penalty, not general looting), nor a PK below
/// `MinimumPKRequiredToDrop`, nor one who dies in an arena.
#[test]
fn only_a_repeat_pk_outside_an_arena_drops_to_a_player() {
    for (label, reputation, pk_kills, arena, drops) in [
        ("a repeat PK", -1000, 10, false, true),
        ("a clean player", 0, 0, false, false),
        ("a PK below the limit", -1000, 1, false, false),
        ("a PK in an arena", -1000, 10, true, false),
    ] {
        let mut world = drop_world();
        pk_victim(&mut world, 2);
        let p = world.player_mut(VICTIM);
        (p.reputation, p.pk_kills) = (reputation, pk_kills);
        if arena {
            world
                .comp_mut::<model::components::space::ZoneFlags>(VICTIM)
                .mask = data::zone_data::ZoneKind::Pvp.bit();
        }
        assert_eq!(item_rows(&world, VICTIM), 2, "{label}");

        kill_by_player(&mut world);

        let (kept, fallen) = if drops { (0, 2) } else { (2, 0) };
        assert_eq!(item_rows(&world, VICTIM), kept, "{label}");
        assert_eq!(ground_item_count(&world), fallen, "{label}");
    }
}

/// Dying to a **monster** uses the player rates — a clean player can still
/// lose something.
#[test]
fn monster_kill_uses_the_player_rates() {
    let mut world = drop_world();
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 40, 0, 0);
    world.data.item_data.insert_for_test(loot(LOOT_ITEM));
    give_item(&mut world, VICTIM, 0x6000_0000, LOOT_ITEM, 1);

    crate::game_loop::death::player_do_die(&mut world, VICTIM, NPC_OID);

    assert_eq!(
        item_rows(&world, VICTIM),
        0,
        "a monster kill can cost items"
    );
    assert_eq!(ground_item_count(&world), 1);
}

/// `onDieDropItem`'s first gate: a clean victim whose clan is at war with the
/// killer's drops nothing. It shows on a symbol totem's kill: the totem is an
/// NPC, which rolls the player rates, and `asPlayer()` is its summoner.
#[test]
fn war_deaths_never_drop_items() {
    use data::model::clan::{ClanWar, ClanWarState};
    use data::model::components::summons::SummonerRef;

    for at_war in [false, true] {
        let mut world = drop_world();
        for (clan, leader) in [(10, VICTIM), (20, KILLER)] {
            world.clans.insert(clan, test_clan(clan, leader));
            world.player_mut(leader).clan_id = clan;
        }
        if at_war {
            world
                .clan_wars
                .push(ClanWar::new(20, 10, ClanWarState::Mutual, 0));
        }
        add_test_npc(&mut world, NPC_OID, 20001, "EffectPoint", 5, 40, 0, 0);
        world.objects.add_components(&NPC_OID, SummonerRef(KILLER));
        world.data.item_data.insert_for_test(loot(LOOT_ITEM));
        give_item(&mut world, VICTIM, 0x6000_0000, LOOT_ITEM, 1);

        crate::game_loop::death::player_do_die(&mut world, VICTIM, NPC_OID);

        assert_eq!(
            ground_item_count(&world),
            usize::from(!at_war),
            "at war: {at_war}"
        );
    }
}

/// The drop count is capped by the configured limit.
#[test]
fn drop_count_is_capped_by_the_limit() {
    let mut world = drop_world();
    world.cfg.rates.karma_drop_limit = 2;
    pk_victim(&mut world, 5);

    kill_by_player(&mut world);

    assert_eq!(ground_item_count(&world), 2, "capped at the drop limit");
    assert_eq!(item_rows(&world, VICTIM), 3, "the rest is kept");
}

/// What stays with a PK however deep the karma. `Player.onDieDropItem` skips
/// `isShadowItem() || isTimeLimitedItem() || !isDropable() || ADENA ||
/// TYPE2_QUEST`, and `Item.isDropable()` is the instance's rule: an augmented
/// item (`AltAllowAugmentTrade = False`) and one with a visual id stay too.
/// `isShadowItem()` is `_mana >= 0` on the **instance**: of two copies of one
/// item id only the one without mana falls.
#[test]
fn undroppable_items_stay_with_a_dying_pk() {
    let mut world = drop_world();
    pk_victim(&mut world, 0);
    let templates = [
        ItemTemplate {
            is_quest_item: true,
            ..loot(LOOT_ITEM)
        },
        // A bound reward box, such as Mage Class Equipment Set (10-day), 15195.
        ItemTemplate {
            trade_flags: data::item_data::template::TradeFlags {
                dropable: false,
                ..Default::default()
            },
            ..loot(LOOT_ITEM + 1)
        },
        ItemTemplate {
            time: 14400,
            ..loot(LOOT_ITEM + 2)
        },
        // Not stackable, or its two copies would be one instance.
        ItemTemplate {
            is_stackable: false,
            ..loot(LOOT_ITEM + 3)
        },
        loot(LOOT_ITEM + 4),
        loot(LOOT_ITEM + 5),
        loot(LOOT_ITEM + 6),
        loot(data::item_data::ADENA_ID),
    ];
    for t in templates {
        world.data.item_data.insert_for_test(t);
    }
    let items = [
        ("adena", data::item_data::ADENA_ID, true),
        ("a quest item", LOOT_ITEM, true),
        ("a bound item", LOOT_ITEM + 1, true),
        ("a time-limited item", LOOT_ITEM + 2, true),
        ("a shadow item", LOOT_ITEM + 3, true),
        ("its ordinary copy", LOOT_ITEM + 3, false),
        ("an augmented item", LOOT_ITEM + 4, true),
        ("a reskinned item", LOOT_ITEM + 5, true),
        ("a plain item", LOOT_ITEM + 6, false),
    ];
    let oid_of = |i: usize| 0x6200_0000 + i.to_i32();
    for (i, (_, item_id, _)) in items.into_iter().enumerate() {
        give_item(&mut world, VICTIM, oid_of(i), item_id, 1);
    }
    let inv = world.bag_mut(VICTIM);
    inv.set_mana_left(oid_of(4), 20);
    inv.set_augmentation(oid_of(6), 0, 111, 222);
    inv.set_item_appearance(
        oid_of(7),
        data::model::inventory::ItemAppearance {
            visual_id: LOOT_ITEM + 6,
            stone_id: 0,
            life_time: 0,
        },
    );
    assert_eq!(item_rows(&world, VICTIM), items.len());

    kill_by_player(&mut world);

    let held = get_inventory_items_oids(&world, VICTIM);
    for (i, (label, _, stays)) in items.into_iter().enumerate() {
        assert_eq!(held.contains(&oid_of(i)), stays, "{label}");
    }
    assert_eq!(ground_item_count(&world), 2);
}

/// `PVP.ini`'s two lists: 30 item ids a dying PK never scatters (adena, the
/// hero weapons and circlet, the newbie gear), and 12 pet ids. Without them a
/// PK's corpse handed a hero weapon to whoever killed them.
#[test]
fn the_non_droppable_lists_survive_a_pk_death() {
    /// One PK death with the two lists either populated or empty; returns
    /// `(items kept, items on the ground)`.
    fn kill_with_lists(listed: bool) -> (usize, usize) {
        // Two listed ids — one from each list — and one ordinary item beside
        // them.
        const HERO_WEAPON: i32 = 6611; // `ListOfNonDroppableItems`
        const WOLF_COLLAR: i32 = 2375; // `ListOfPetItems`

        let mut world = drop_world();
        for id in [HERO_WEAPON, WOLF_COLLAR] {
            world.data.item_data.insert_for_test(loot(id));
        }
        if listed {
            world.cfg.rates.karma_nondroppable_items = vec![HERO_WEAPON];
            world.cfg.rates.karma_nondroppable_pet_items = vec![WOLF_COLLAR];
        }
        pk_victim(&mut world, 1);
        give_item(&mut world, VICTIM, 0x6100_0000, HERO_WEAPON, 1);
        give_item(&mut world, VICTIM, 0x6100_0001, WOLF_COLLAR, 1);
        assert_eq!(item_rows(&world, VICTIM), 3);

        kill_by_player(&mut world);
        (item_rows(&world, VICTIM), ground_item_count(&world))
    }

    assert_eq!(
        kill_with_lists(true),
        (2, 1),
        "the two listed items stay; only the ordinary loot falls"
    );
    // Emptying the lists is what an operator editing `PVP.ini` does, and it
    // has to reach the filter.
    assert_eq!(kill_with_lists(false), (0, 3), "unlisted, everything drops");
}
