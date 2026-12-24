//! Round 24 backlog, Network/packets second half
//! (`parity-audit-2026-12-24-round24-backlog-net-b`).

use super::*;

use crate::data::item_data::template::ItemTemplate;
use crate::model::components::social::RequestKind;
use crate::model::inventory::ItemInstance;
use crate::network::enter_world::OwnerRows;
use crate::network::server_packets::SmParam;

const CID: u32 = 1;
const PLAYER: i32 = 9401;
const SPOT: (i32, i32, i32) = (1000, 1000, 0);

fn npc_say_ids(out: &[Vec<u8>]) -> Vec<i32> {
    out.iter()
        .filter(|p| p[0] == server_packets::opcodes::NPC_SAY)
        .map(|p| i32::from_le_bytes(p[9..13].try_into().unwrap()))
        .collect()
}

fn i32_at(pkt: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(pkt[at..at + 4].try_into().unwrap())
}

/// `MagicSkillUse` writes the caller's reuse delay and reuse group (Java's
/// 6-arg constructor: group -1), where it used to write 0.
#[test]
fn magic_skill_use_writes_the_reuse_delay_and_group() {
    let pkt =
        server_packets::magic_skill_use_raw((1, 0, 0, 0), (2, 0, 0, 0), 1011, 3, 500, 4000, None);
    // opcode, bar, caster, target, id, level, hit time, then group and delay.
    assert_eq!(i32_at(&pkt, 25), -1, "reuse group");
    assert_eq!(i32_at(&pkt, 29), 4000, "reuse delay");

    let pkt = server_packets::magic_skill_use_with_action(
        (1, 0, 0, 0),
        (2, 0, 0, 0),
        1011,
        3,
        500,
        4000,
        12,
        -1,
        None,
    );
    assert_eq!(i32_at(&pkt, 25), 12);
    assert_eq!(i32_at(&pkt, 29), 4000);
}

/// `addSkillName(Skill)`: (id, level, subLevel) for a skill shown as itself,
/// the skill's name as text when its display id differs.
#[test]
fn skill_name_param_carries_the_sub_level_or_the_name() {
    let skill = Skill {
        id: 1011,
        level: 3,
        sub_level: 1001,
        name: "Heal".into(),
        ..Default::default()
    };
    assert_eq!(
        skill.name_param(),
        SmParam::SkillName {
            id: 1011,
            level: 3,
            sub_level: 1001,
        }
    );
    let pkt = server_packets::system_message(&commons::system_messages::SystemMessage::new(
        1,
        vec![skill.name_param()],
    ));
    let n = pkt.len();
    assert_eq!(i16::from_le_bytes([pkt[n - 4], pkt[n - 3]]), 3, "level");
    assert_eq!(
        i16::from_le_bytes([pkt[n - 2], pkt[n - 1]]),
        1001,
        "sub-level"
    );

    let shown_as_other = Skill {
        display_id: Some(1012),
        ..skill.clone()
    };
    assert_eq!(shown_as_other.name_param(), SmParam::Text("Heal".into()));
    let shown_as_self = Skill {
        display_id: Some(1011),
        ..skill
    };
    assert!(matches!(
        shown_as_self.name_param(),
        SmParam::SkillName { id: 1011, .. }
    ));
}

/// `broadcastPacket(new NpcSay(…))` reaches every known player, past the
/// 1250 of `broadcastSay`.
#[test]
fn npc_say_known_reaches_past_1250() {
    let (mut world, ..) = quest_test_world();
    register_npc_kind(&mut world, 30001, "Folk");
    let mut near = ingame_player(&mut world, CID, PLAYER, SPOT.0 + 1000, SPOT.1, SPOT.2);
    let mut far = ingame_player(&mut world, 2, PLAYER + 1, SPOT.0 + 1800, SPOT.1, SPOT.2);
    let npc = game_loop::npc::spawn_npc_at(&mut world, 30001, SPOT.0, SPOT.1, SPOT.2, 0)
        .expect("spawned");
    drain(&mut near);
    drain(&mut far);

    game_loop::npc::say::npc_say(&world, npc, 1_800_001);
    assert_eq!(npc_say_ids(&drain(&mut near)).len(), 1);
    assert!(npc_say_ids(&drain(&mut far)).is_empty());

    game_loop::npc::say::npc_say_known(&world, npc, 1_800_001);
    assert_eq!(npc_say_ids(&drain(&mut near)).len(), 1);
    assert_eq!(npc_say_ids(&drain(&mut far)).len(), 1, "past 1250");
}

/// `Creature.broadcastStatusUpdate` for an NPC: HP always, MP only when it
/// changed since the last broadcast.
#[test]
fn npc_status_update_sends_mp_only_when_changed() {
    use server_packets::status_update_type::{CUR_HP, CUR_MP, MAX_HP};
    let (mut world, ..) = quest_test_world();
    register_npc_kind(&mut world, 30001, "Folk");
    let npc = game_loop::npc::spawn_npc_at(&mut world, 30001, SPOT.0, SPOT.1, SPOT.2, 0)
        .expect("spawned");
    let kinds = |u: &[(u8, i32)]| u.iter().map(|(k, _)| *k).collect::<Vec<_>>();

    let first = game_loop::stats::regen::npc_status_updates(&mut world, npc);
    assert_eq!(kinds(&first), vec![MAX_HP, CUR_HP], "full MP is the cache");

    world
        .objects
        .get_component_mut::<Vitals>(&npc)
        .unwrap()
        .cur_mp -= 10.0;
    let spent = game_loop::stats::regen::npc_status_updates(&mut world, npc);
    assert_eq!(kinds(&spent), vec![MAX_HP, CUR_HP, CUR_MP]);

    let again = game_loop::stats::regen::npc_status_updates(&mut world, npc);
    assert_eq!(kinds(&again), vec![MAX_HP, CUR_HP], "unchanged MP left out");
}

/// `Item.getVisualId()` and `isAvailable()` come from the owner: a hidden
/// visual writes 0, an unavailable row writes the byte as 0.
#[test]
fn owner_rows_answer_the_visual_id_and_the_available_byte() {
    let mut item = ItemInstance::new(5001, 57, 1);
    item.appearance.visual_id = 7000;
    let template = ItemTemplate {
        item_id: 57,
        ..Default::default()
    };
    let all = OwnerRows::default();
    assert!(all.is_available(5001));
    assert_eq!(all.visual_id(&item), 7000);

    let hidden = OwnerRows {
        unavailable: vec![5001],
        hidden_visuals: vec![5001],
    };
    assert!(!hidden.is_available(5001));
    assert_eq!(hidden.visual_id(&item), 0);

    let rows = [(&item, &template)];
    let shown = server_packets::ex_reply_post_item_list(2, &rows, &all);
    let held = server_packets::ex_reply_post_item_list(2, &rows, &hidden);
    // A hidden visual drops the VISUAL_ID block (Java's mask sets it only for
    // a visual id above 0), so the held row is 4 bytes shorter.
    assert_eq!(shown.len(), held.len() + 4);
    assert_ne!(shown, held, "the available byte and visual id differ");
}

/// A party invite and a clan invite keep separate slots (Java
/// `PartyRequest` vs `RequestPartner`): one does not make the other busy.
#[test]
fn party_and_clan_invites_use_separate_slots() {
    let (mut world, ..) = test_world();
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3002, 0, 0, 0);

    game_loop::party::install_request(
        &mut world,
        3001,
        3002,
        RequestKind::PartyInvite { party_id: 77 },
        100,
    );
    assert!(game_loop::party::partner_request(&world, 3002).is_none());
    assert!(!game_loop::clans::refuse_if_busy(&world, 3001, 3002));

    game_loop::party::install_request(
        &mut world,
        3001,
        3002,
        RequestKind::ClanInvite {
            clan_id: 1,
            pledge_type: 0,
        },
        100,
    );
    assert!(game_loop::clans::refuse_if_busy(&world, 3001, 3002));
    assert!(world.objects.has_component::<PendingRequest>(&3002));

    game_loop::party::clear_linked_partner_request(&mut world, 3002);
    assert!(game_loop::party::partner_request(&world, 3001).is_none());
    assert!(
        world.objects.has_component::<PendingRequest>(&3001),
        "the party invite stays"
    );
}
