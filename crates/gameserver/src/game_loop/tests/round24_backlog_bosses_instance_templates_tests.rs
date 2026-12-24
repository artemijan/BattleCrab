//! Round 24 (bosses): the Seven Signs and Freya instance templates as the
//! parser reads them — every `<doorlist>` door with its `<openStatus>`
//! override, and every `<spawnlist>` group with its `spawnByDefault` and NPC
//! lines (counts summed), pinned against the datapack files.

use crate::data::door_data::DoorData;
use crate::data::instance_data::{InstanceData, InstanceTemplate};

const ROOT: &str = crate::data::DIST_GAME;

/// (name, spawn_by_default, lines, NPCs counting `count`) of each group.
fn groups(t: &InstanceTemplate) -> Vec<(String, bool, usize, i32)> {
    t.groups
        .iter()
        .map(|g| {
            (
                g.name.clone(),
                g.spawn_by_default,
                g.npcs.len(),
                g.npcs.iter().map(|n| n.count).sum(),
            )
        })
        .collect()
}

fn default_group(lines: usize) -> (String, bool, usize, i32) {
    (String::new(), true, lines, lines as i32)
}

fn named(name: &str, lines: usize, npcs: i32) -> (String, bool, usize, i32) {
    (name.to_string(), false, lines, npcs)
}

#[test]
fn seven_signs_templates_keep_their_doors_and_groups() {
    let data = InstanceData::load_from(ROOT);

    // Disciples' Necropolis Past (112): eleven doors, all as their template.
    let necropolis = data.get(112).expect("necropolis past");
    assert_eq!(
        necropolis.doors.iter().map(|d| d.id).collect::<Vec<_>>(),
        (17240101..=17240111).collect::<Vec<_>>()
    );
    assert!(necropolis.doors.iter().all(|d| d.open_by_default.is_none()));
    assert_eq!(groups(necropolis), [default_group(56)]);

    // Sanctum of the Lords of Dawn (111): six doors and the four save points.
    let sanctum = data.get(111).expect("sanctum");
    assert_eq!(
        sanctum.doors.iter().map(|d| d.id).collect::<Vec<_>>(),
        (17240001..=17240006).collect::<Vec<_>>()
    );
    assert_eq!(
        groups(sanctum),
        [
            default_group(5),
            named("high_priest_of_dawn", 6, 6),
            named("save_point1", 11, 11),
            named("save_point2", 17, 17),
            named("save_point3", 29, 29),
            named("save_point4", 3, 3),
        ]
    );
    let priest = &sanctum.groups[1].npcs[0];
    assert_eq!(
        (priest.npc_id, priest.heading, priest.respawn_secs),
        (18828, 28672, 60)
    );

    // Monastery of Silence (151): 21 doors, twelve forced open; the trap.
    let monastery = data.get(151).expect("monastery");
    assert_eq!(monastery.doors.len(), 21);
    let open: Vec<i32> = monastery
        .doors
        .iter()
        .filter(|d| d.open_by_default == Some(true))
        .map(|d| d.id)
        .collect();
    assert_eq!(
        open,
        [
            21100002, 21100003, 21100004, 21100005, 21100007, 21100008, 21100009, 21100011,
            21100012, 21100013, 21100015, 21100016
        ]
    );
    assert!(
        monastery
            .doors
            .iter()
            .all(|d| d.open_by_default != Some(false))
    );
    assert_eq!(
        groups(monastery),
        [default_group(109), named("solina_trap", 8, 28)]
    );

    // Hideout of the Dawn (113), Library of Sages (156), Elcadia's Tent (158):
    // no doors, one default group each.
    for (id, lines) in [(113, 2), (156, 7), (158, 1)] {
        let t = data.get(id).expect("template");
        assert!(t.doors.is_empty(), "{id}");
        assert_eq!(groups(t), [default_group(lines)], "{id}");
    }
    let franz = &data.get(113).unwrap().groups[0].npcs[0];
    assert_eq!((franz.npc_id, franz.respawn_secs), (32597, 60));
}

#[test]
fn freya_templates_keep_their_doors_and_groups() {
    let data = InstanceData::load_from(ROOT);
    let doors = DoorData::load_from(ROOT);
    let template_default = doors.get(23140101).expect("Freya's door").open_by_default;
    assert!(!template_default, "DoorData closes it");

    // Ice Queen's Castle (137): the door stands open; one default group.
    let castle = data.get(137).expect("ice queen's castle");
    assert_eq!(castle.doors.len(), 1);
    assert_eq!(castle.doors[0].id, 23140101);
    assert_eq!(castle.doors[0].open_by_default, Some(true));
    assert_eq!(groups(castle), [default_group(12)]);
    let knight = &castle.groups[0].npcs[1];
    assert_eq!((knight.npc_id, knight.respawn_secs), (22767, 30));

    // The battle (139, 144): the same door at its DoorData default, closed
    // until Sirra opens it; only Sirra in the hall.
    for id in [139, 144] {
        let battle = data.get(id).expect("battle");
        assert_eq!(battle.doors.len(), 1, "{id}");
        assert_eq!(battle.doors[0].id, 23140101);
        assert_eq!(battle.doors[0].open_by_default, None, "{id}");
        assert_eq!(groups(battle), [default_group(1)], "{id}");
        assert_eq!(battle.groups[0].npcs[0].npc_id, 32762);
    }

    // The Story of Freya (263): the 1st door, three default and six named
    // groups.
    let story = data.get(263).expect("story of freya");
    assert_eq!(
        story.doors.iter().map(|d| d.id).collect::<Vec<_>>(),
        [26160602]
    );
    let on = |name: &str, lines: usize| (name.to_string(), true, lines, lines as i32);
    assert_eq!(
        groups(story),
        [
            on("general", 2),
            on("helper", 2),
            on("monsters", 82),
            named("knight", 4, 4),
            named("knightSolo", 4, 4),
            named("buffalo", 13, 13),
            named("panthera", 10, 10),
            named("ursus", 5, 5),
            named("freya", 1, 1),
        ]
    );
}
