//! Round 15, core-model batch 15: `script/Quest`, the API every script calls —
//! `takeItems`' messages, `rewardItems`' per-type rates, `giveItemRandomly`'s
//! bag check and message, `startQuestTimer`'s duplicate refusal, the
//! `"cond"` form of `getRandomPartyMember` and `Npc.dropItem`.

use super::*;

use crate::game_loop::{npc, quests};
use data::item_data::ADENA_ID;
use data::item_data::kinds::{EtcItemType, ItemKind};
use data::model::components::social::PartyRef;
use network::server_packets::sm_ids;

const TOKEN: i32 = 9601;
const POTION: i32 = 9602;
const SWORD: i32 = 9603;
const MOB: i32 = 20361;
const TALKER: i32 = 30029;
const PLAYER: i32 = 3001;

struct ApiScript;

impl quests::QuestScript for ApiScript {
    fn id(&self) -> i32 {
        -15
    }
    fn name(&self) -> &'static str {
        "R15Api"
    }
    fn html_dir(&self) -> &'static str {
        ""
    }
    fn start_npcs(&self) -> &[i32] {
        &[TALKER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[TALKER]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[MOB]
    }
    fn on_talk(&self, _ctx: &mut quests::QuestCtx) -> Option<String> {
        None
    }
    fn on_event(&self, ctx: &mut quests::QuestCtx, event: &str) -> Option<String> {
        let parts: Vec<&str> = event.split('_').collect();
        let arg = |i: usize| {
            parts
                .get(i)
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(0)
        };
        match parts[0] {
            "start" => {
                ctx.ensure_qs();
                ctx.start_quest();
            }
            "take" => {
                ctx.take_items(arg(1) as i32, arg(2));
            }
            "reward" => ctx.reward_items(arg(1) as i32, arg(2)),
            "rand" => {
                ctx.give_item_randomly(arg(1) as i32, arg(2), 0, 1.0, false);
            }
            "drop" => ctx.drop_item_from_npc(arg(1) as i32, arg(2)),
            "timer" => ctx.start_quest_timer("tick", 500),
            "cancel" => ctx.cancel_quest_timer("tick"),
            _ => {}
        }
        None
    }
    fn on_timer(&self, ctx: &mut quests::QuestCtx, name: &str) {
        if name == "tick" {
            ctx.play_sound("r15_fired");
        }
    }
    fn on_kill(&self, ctx: &mut quests::QuestCtx) {
        if ctx.retarget_random_party_member_on_cond(1) {
            ctx.give_items(TOKEN, 1);
        }
    }
}

fn api_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db_rx, _link_rx) = quest_test_world();
    world.quests = Arc::new(quests::QuestRegistry::new(vec![Arc::new(ApiScript)]));
    add_quest_items(&mut world, &[(TOKEN, "Token", true)]);
    if world.data.item_data.get(ADENA_ID).is_none() {
        add_quest_items(&mut world, &[(ADENA_ID, "Adena", false)]);
    }
    let templates = [
        (POTION, ItemKind::Etc, EtcItemType::Potion, true),
        (SWORD, ItemKind::Weapon, EtcItemType::Other, false),
    ];
    for (item_id, kind, etc_item_type, is_stackable) in templates {
        world
            .data
            .item_data
            .insert_for_test(data::item_data::template::ItemTemplate {
                item_id,
                name: format!("Item{item_id}"),
                kind,
                etc_item_type,
                is_stackable,
                ..data::item_data::template::ItemTemplate::for_test()
            });
    }
    register_npc(&mut world, MOB, "Monster", 11);
    add_test_npc(&mut world, NPC_OID, TALKER, "Folk", 5, 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    drain(&mut rx);
    (world, rx)
}

fn event(world: &mut World, client: u32, ev: &str) {
    handle_request_bypass_to_server(
        world,
        client,
        &bypass_body(&format!("npc_{NPC_OID}_Script R15Api {ev}")),
    );
}

fn move_to(world: &mut World, oid: i32, x: i32) {
    world
        .objects
        .get_component_mut::<Position>(&oid)
        .expect("placed")
        .x = x;
}

fn sm_ids_of(pkts: &[Vec<u8>]) -> Vec<i16> {
    ids_after_opcode(pkts, server_packets::opcodes::SYSTEM_MESSAGE)
}

/// `Quest.takeItems` destroys with `sendMessage = true`: "S2 S1(s)
/// disappeared" for a count, "S1 disappeared" for one, "S1 adena
/// disappeared" for adena; nothing when the item is not held.
#[test]
fn take_items_says_what_disappeared() {
    let (mut world, mut rx) = api_world();
    give_item(&mut world, PLAYER, 7_000_001, TOKEN, 5);
    give_item(&mut world, PLAYER, 7_000_002, ADENA_ID, 100);

    event(&mut world, 1, &format!("take_{TOKEN}_3"));
    let out = drain(&mut rx);
    assert_eq!(item_count(&world, PLAYER, TOKEN), 2);
    assert!(sm_ids_of(&out).contains(&sm_ids::S2_S1_S_DISAPPEARED));

    event(&mut world, 1, &format!("take_{TOKEN}_1"));
    assert!(sm_ids_of(&drain(&mut rx)).contains(&sm_ids::S1_DISAPPEARED));

    // "-1 = all": the one left, reported as one.
    event(&mut world, 1, &format!("take_{TOKEN}_-1"));
    assert_eq!(item_count(&world, PLAYER, TOKEN), 0);
    assert!(sm_ids_of(&drain(&mut rx)).contains(&sm_ids::S1_DISAPPEARED));

    event(&mut world, 1, &format!("take_{ADENA_ID}_40"));
    assert_eq!(item_count(&world, PLAYER, ADENA_ID), 60);
    assert!(sm_ids_of(&drain(&mut rx)).contains(&sm_ids::S1_ADENA_DISAPPEARED));

    event(&mut world, 1, &format!("take_{TOKEN}_1"));
    assert!(
        sm_ids_of(&drain(&mut rx)).is_empty(),
        "nothing held, nothing said"
    );
}

/// `Quest.rewardItems` with `UseQuestRewardMultipliers` on: an EtcItem takes
/// its type's rate (potion here, else `RateQuestReward`), a weapon none; with
/// it off, everything but adena takes the flat `RateQuestReward`.
#[test]
fn reward_items_applies_the_per_type_rates() {
    let (mut world, _rx) = api_world();
    world.cfg.rates.use_quest_reward_multipliers = true;
    world.cfg.rates.rate_quest_reward_potion = 2.0;
    world.cfg.rates.rate_quest_reward = 3.0;

    event(&mut world, 1, &format!("reward_{POTION}_4"));
    assert_eq!(item_count(&world, PLAYER, POTION), 8, "potion rate");
    event(&mut world, 1, &format!("reward_{TOKEN}_2"));
    assert_eq!(
        item_count(&world, PLAYER, TOKEN),
        6,
        "other EtcItem: the flat rate"
    );
    event(&mut world, 1, &format!("reward_{SWORD}_1"));
    assert_eq!(
        item_count(&world, PLAYER, SWORD),
        1,
        "a weapon takes no rate"
    );

    world.cfg.rates.use_quest_reward_multipliers = false;
    event(&mut world, 1, &format!("reward_{POTION}_1"));
    assert_eq!(
        item_count(&world, PLAYER, POTION),
        11,
        "flag off: the flat rate"
    );

    // No template, no reward.
    event(&mut world, 1, "reward_9699_1");
    assert_eq!(item_count(&world, PLAYER, 9699), 0);
}

/// `giveItemRandomly`: a quest bag with no room takes nothing
/// (`validateCapacityByItemId`); a stack already held needs no slot; the
/// message is `Player.addItem`'s QUEST "You have earned".
#[test]
fn give_item_randomly_checks_the_bag() {
    let (mut world, mut rx) = api_world();
    world.cfg.character.inventory_max_quest_items = 0;
    world.force_rolls([0]);
    event(&mut world, 1, &format!("rand_{TOKEN}_2"));
    assert_eq!(
        item_count(&world, PLAYER, TOKEN),
        0,
        "no room in the quest bag"
    );

    world.cfg.character.inventory_max_quest_items = 1;
    drain(&mut rx);
    world.force_rolls([0]);
    event(&mut world, 1, &format!("rand_{TOKEN}_2"));
    assert_eq!(item_count(&world, PLAYER, TOKEN), 2);
    assert!(sm_ids_of(&drain(&mut rx)).contains(&sm_ids::YOU_HAVE_EARNED_S2_S1_S));

    // The bag is now full, but the stack is held: no slot needed.
    world.force_rolls([0]);
    event(&mut world, 1, &format!("rand_{TOKEN}_1"));
    assert_eq!(item_count(&world, PLAYER, TOKEN), 3);
}

/// `startQuestTimer` refuses a second timer of the same name while the
/// first is pending: it fires on the first call's schedule, once. A fired
/// or cancelled timer frees the name.
#[test]
fn start_quest_timer_keeps_the_pending_timer() {
    let (mut world, mut rx) = api_world();
    event(&mut world, 1, "timer");
    advance_ticks(&mut world, 3);
    event(&mut world, 1, "timer");
    drain(&mut rx);
    advance_ticks(&mut world, 2);
    let fired = sound_names(&drain(&mut rx));
    assert_eq!(
        fired.iter().filter(|s| *s == "r15_fired").count(),
        1,
        "fired 500 ms after the first call"
    );
    advance_ticks(&mut world, 10);
    assert!(
        !sound_names(&drain(&mut rx)).contains(&"r15_fired".to_string()),
        "the refused call armed nothing"
    );

    // Cancel, then start again: only the new one runs, on its own schedule.
    event(&mut world, 1, "timer");
    advance_ticks(&mut world, 3);
    event(&mut world, 1, "cancel");
    event(&mut world, 1, "timer");
    advance_ticks(&mut world, 2);
    assert!(
        !sound_names(&drain(&mut rx)).contains(&"r15_fired".to_string()),
        "the cancelled one is silent"
    );
    advance_ticks(&mut world, 3);
    let fired = sound_names(&drain(&mut rx));
    assert_eq!(fired.iter().filter(|s| *s == "r15_fired").count(), 1);
}

/// `getRandomPartyMember(player, cond)` drops the members out of range
/// before it picks: a far cond-1 member never costs the near one the item.
/// Solo, the player qualifies on the cond alone, with no range check.
#[test]
fn random_party_member_on_cond_filters_before_picking() {
    let (mut world, _rx) = api_world();
    let _rx_far = ingame_player(&mut world, 2, 3002, 60, 0, 0);
    let _rx_near = ingame_player(&mut world, 3, 3003, 40, 0, 0);
    event(&mut world, 2, "start");
    event(&mut world, 3, "start");
    assert_eq!(quest_cond(&world, 3002, "R15Api"), Some(1));
    assert_eq!(quest_cond(&world, 3003, "R15Api"), Some(1));
    move_to(&mut world, 3002, 99_999);

    // The questless killer leads; the far member joins first.
    let party_id = world.next_party_id;
    world.next_party_id += 1;
    let seq = world.next_request_seq();
    world.parties.insert(
        party_id,
        model::party::Party::new(PLAYER, LootRule::FindersKeepers, seq),
    );
    world.objects.add_components(&PLAYER, PartyRef(party_id));
    crate::game_loop::party::add_party_member(&mut world, party_id, 3002);
    crate::game_loop::party::add_party_member(&mut world, party_id, 3003);

    let mob = NPC_OID + 40;
    add_test_npc(&mut world, mob, MOB, "Monster", 11, 30, 0, 0);
    // Index 0 of the candidates: the near member, the only one left.
    world.force_rolls([0]);
    npc::death::npc_do_die(&mut world, mob, PLAYER);
    assert_eq!(item_count(&world, 3003, TOKEN), 1, "the near cond-1 member");
    assert_eq!(item_count(&world, 3002, TOKEN), 0);

    // Solo and far from the kill: still credited.
    let _rx_solo = ingame_player(&mut world, 4, 3004, 80, 0, 0);
    event(&mut world, 4, "start");
    assert_eq!(quest_cond(&world, 3004, "R15Api"), Some(1));
    move_to(&mut world, 3004, 50_000);
    let mob2 = mob + 1;
    add_test_npc(&mut world, mob2, MOB, "Monster", 11, 30, 0, 0);
    npc::death::npc_do_die(&mut world, mob2, 3004);
    assert_eq!(item_count(&world, 3004, TOKEN), 1, "solo: no range check");
}

/// `Npc.dropItem(player, …)`: the script's drop lands like a monster's —
/// scattered within 70, protected for the player for 15 s.
#[test]
fn script_drop_is_protected_for_the_player() {
    let (mut world, _rx) = api_world();
    world.cfg.character.auto_loot = false;
    // Scatter offsets: `roll(141) - 70` on x then y.
    world.force_rolls([100, 10]);
    event(&mut world, 1, &format!("drop_{TOKEN}_1"));
    let mut ground = None;
    world
        .objects
        .for_each_mut::<&model::components::commerce::GroundItem>(|g| {
            if g.item_id == TOKEN {
                ground = Some((g.object_id, g.owner_id, g.owner_until_tick));
            }
        });
    let (oid, owner, until) = ground.expect("dropped");
    assert_eq!((owner, until), (PLAYER, world.tick + 150));
    // The talker stands at (100, 0).
    let at = world.objects.get_component::<Position>(&oid).unwrap();
    assert_eq!((at.x, at.y), (100 + 30, -60));
}
