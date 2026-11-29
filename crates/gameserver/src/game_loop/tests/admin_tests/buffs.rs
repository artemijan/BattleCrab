//! `AdminBuffs` against Java.

use super::*;
use model::components::combat::TargetRef;
use model::components::skills::Buffs;
use server_packets::sm_ids;

fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| system_message_text(p)).collect()
}

fn gm(world: &mut World, cmd: &str) {
    crate::game_loop::admin::use_admin_command(world, 1, cmd, false);
}

fn setup(oid: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    world.data.skill_data = dist::skills_owned();
    let mut gm_rx = ingame_player_access(&mut world, 1, oid, 100);
    drain(&mut gm_rx);
    (world, gm_rx)
}

fn html(pkts: &[Vec<u8>]) -> Option<String> {
    pkts.iter().find_map(|p| decode_npc_html(p))
}

fn name(world: &World, oid: i32) -> String {
    world
        .objects
        .get_component::<Player>(&oid)
        .unwrap()
        .name
        .clone()
}

/// With nothing selected `//buff`, `//getbuffs` and `//removereuse` answer
/// `THAT_IS_AN_INCORRECT_TARGET`.
#[test]
fn no_target_is_an_incorrect_target() {
    let (mut world, mut gm_rx) = setup(9101);
    for cmd in ["admin_buff 1204 1", "admin_getbuffs", "admin_removereuse"] {
        gm(&mut world, cmd);
        assert_eq!(
            ids_after_opcode(&drain(&mut gm_rx), server_packets::opcodes::SYSTEM_MESSAGE),
            vec![sm_ids::THAT_IS_AN_INCORRECT_TARGET],
            "{cmd}"
        );
    }
}

/// The caught arms report the exception text, then the usage.
#[test]
fn caught_arms_report_the_exception() {
    let (mut world, mut gm_rx) = setup(9102);
    let cases: [(&str, &[&str]); 9] = [
        (
            "admin_stopbuff",
            &[
                "Failed removing effect: null",
                "Usage: //stopbuff <objectId> <skillId>",
            ],
        ),
        (
            "admin_stopbuff 9102 x",
            &[
                "Failed removing effect: For input string: \"x\"",
                "Usage: //stopbuff <objectId> <skillId>",
            ],
        ),
        (
            "admin_stopallbuffs",
            &[
                "Failed removing all effects: null",
                "Usage: //stopallbuffs <objectId>",
            ],
        ),
        (
            "admin_viewblockedeffects y",
            &[
                "Failed viewing blocked effects: For input string: \"y\"",
                "Usage: //viewblockedeffects <objectId>",
            ],
        ),
        (
            "admin_viewskilleffects 9102 1204",
            &[
                "Failed viewing skill effects: null",
                "Usage: //viewskilleffects <objectId skillId skillLevel>",
            ],
        ),
        ("admin_areacancel", &["Usage: //areacancel <radius>"]),
        ("admin_areacancel far", &["Invalid radius value."]),
        (
            "admin_getbuffs Nobody",
            &["No online player or creature matches Nobody."],
        ),
        (
            "admin_getbuffs 9102 z",
            &[
                "Exception during execution of  'admin_getbuffs 9102 z': java.lang.NumberFormatException: For input string: \"z\"",
            ],
        ),
    ];
    for (cmd, want) in cases {
        gm(&mut world, cmd);
        assert_eq!(texts(&drain(&mut gm_rx)), want, "{cmd}");
    }
}

/// `//buff` names the skill, `//stopbuff <oid> <id>` says what it removed and
/// reopens the window, and the window lists the buff with its links.
#[test]
fn buff_window_and_stopbuff() {
    let (mut world, mut gm_rx) = setup(9103);
    world.objects.add_components(&9103, TargetRef(Some(9103)));
    gm(&mut world, "admin_buff 1204 1");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        ["Admin buffing Wind Walk (1204,1)"]
    );

    gm(&mut world, "admin_getbuffs");
    let page = html(&drain(&mut gm_rx)).expect("window");
    assert!(page.contains("<title>Effects of "), "{page}");
    assert!(
        page.contains("<table width=\"295\" bgcolor=\"000000\">"),
        "{page}"
    );
    assert!(
        page.contains("bypass admin_viewskilleffects 9103 1204 1\">Wind Walk Lv. 1 (1204)</a>"),
        "{page}"
    );
    assert!(page.contains("bypass admin_stopbuff 9103 1204\""), "{page}");
    assert!(page.contains("bypass admin_getbuffs_ps 9103"), "{page}");
    assert!(page.contains("Total skill count: 1"), "{page}");

    gm(&mut world, "admin_stopbuff 9103 1204");
    let pkts = drain(&mut gm_rx);
    let who = name(&world, 9103);
    assert_eq!(
        texts(&pkts),
        [format!("Removed skill ID: 1204 effects from {who} (9103).")]
    );
    assert!(html(&pkts).unwrap().contains("Total skill count: 0"));

    // Gone already: no line, the window again.
    gm(&mut world, "admin_stopbuff 9103 1204");
    let pkts = drain(&mut gm_rx);
    assert!(texts(&pkts).is_empty());
    assert!(html(&pkts).is_some());

    // An unknown object answers nothing at all.
    gm(&mut world, "admin_stopbuff 999999 1204");
    gm(&mut world, "admin_stopallbuffs 999999");
    assert!(drain(&mut gm_rx).is_empty());
}

/// `//stopallbuffs <oid>` and the effect and blocked-slot views.
#[test]
fn stopallbuffs_and_effect_views() {
    let (mut world, mut gm_rx) = setup(9104);
    let tick = world.tick;
    world.objects.add_components(
        &9104,
        Buffs(vec![model::skill::active_buff::ActiveBuff {
            skill_id: 1204,
            abnormal_type: "SPEED_UP".into(),
            abnormal_level: 1,
            abnormal_time: 1200,
            expires_at_tick: tick + 12000,
            blocked_abnormals: vec!["BUFF_SLOT".into()],
            ..test_buff()
        }]),
    );
    let effects = world.data.skill_data.get(1204, 1).unwrap().effects.len();

    gm(&mut world, "admin_viewskilleffects 9104 1204 1");
    let page = html(&drain(&mut gm_rx)).expect("effects window");
    assert!(page.contains("Wind Walk Lv. 1 (StatModifier)"), "{page}");
    assert!(page.contains("1200s"), "{page}");
    assert!(
        page.contains(&format!("Total effect count: {effects}")),
        "{page}"
    );

    gm(&mut world, "admin_viewskilleffects 999999 1204 1");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        ["Target with object id 999999 not found."]
    );

    gm(&mut world, "admin_viewblockedeffects 9104");
    let page = html(&drain(&mut gm_rx)).expect("blocked window");
    assert!(
        page.contains("<br>Blocked buff slots: <br>BUFF_SLOT</html>"),
        "{page}"
    );
    assert!(page.contains("bypass admin_getbuffs 9104\""), "{page}");

    gm(&mut world, "admin_stopallbuffs 9104");
    let pkts = drain(&mut gm_rx);
    let who = name(&world, 9104);
    assert_eq!(
        texts(&pkts),
        [format!("Removed all effects from {who} (9104)")]
    );
    assert!(html(&pkts).unwrap().contains("Total skill count: 0"));
}

/// `//areacancel` counts players, `//removereuse <name>` names the player,
/// and `//switch_gm_buffs` with both GM kits off has nothing to switch.
#[test]
fn areacancel_removereuse_and_switch() {
    let (mut world, mut gm_rx) = setup(9105);
    gm(&mut world, "admin_areacancel 100");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        ["Effects canceled for 0 player(s) within radius 100"]
    );

    let who = name(&world, 9105);
    gm(&mut world, &format!("admin_removereuse {who}"));
    let pkts = drain(&mut gm_rx);
    assert!(texts(&pkts).contains(&format!("Skill reuse was removed from {who}.")));
    gm(&mut world, "admin_removereuse Nobody");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        ["The player Nobody is not online."]
    );

    gm(&mut world, "admin_switch_gm_buffs");
    assert_eq!(texts(&drain(&mut gm_rx)), ["There is nothing to switch."]);
}
