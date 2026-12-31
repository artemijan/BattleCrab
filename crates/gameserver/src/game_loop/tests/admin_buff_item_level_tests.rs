//! The admin commands about effects, levels, items and buffs: `AdminHide`,
//! `AdminEffects`, `AdminInvul`, `AdminLevel`, `AdminCreateItem`, `AdminBuffs`.

use super::admin_player_commands_tests::{
    GM, PL, aim, gm_and_player, gm_answer, gm_cmd, gm_cmd_confirmed,
};
use super::*;

use data::model::components::player::AdminFlags;
use network::server_packets::sm_ids;

fn hidden(world: &World, oid: i32) -> bool {
    world.comp_is::<AdminFlags>(oid, |f| f.hidden)
}

/// `//line` is refused while the GM has nothing targeted.
#[track_caller]
fn assert_needs_a_target(world: &mut World, gm: &mut UnboundedReceiver<bytes::Bytes>, line: &str) {
    gm_cmd(world, line);
    let refusal = sm_ids::THAT_IS_AN_INCORRECT_TARGET;
    assert!(has_system_message(&drain(gm), refusal), "//{line}");
}

/// The GM and the player, whom the GM has targeted and given Might (1068).
fn gm_and_buffed_player() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    world.data.skill_data = dist::skills_owned();
    aim(&mut world, PL);
    gm_cmd(&mut world, "buff 1068 1");
    drain(&mut gm);
    (world, gm)
}

/// `//hide` takes `on`/`off` (backlog: it only toggled); the bare command is
/// the usage line, and asking for the state already held says so.
#[test]
fn hide_takes_on_or_off() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "hide");
    assert_eq!(texts(&drain(&mut gm)), vec!["//hide [on|off]"]);
    assert!(!hidden(&world, GM));

    gm_cmd(&mut world, "hide on");
    assert!(hidden(&world, GM), "//hide on hides");
    drain(&mut gm);
    gm_cmd(&mut world, "hide on");
    assert!(texts(&drain(&mut gm)).contains(&"Currently, you cannot be seen.".to_string()));

    gm_cmd(&mut world, "hide off");
    assert!(!hidden(&world, GM), "//hide off shows");
    drain(&mut gm);
    gm_cmd(&mut world, "hide off");
    assert!(texts(&drain(&mut gm)).contains(&"Currently, you can be seen.".to_string()));
}

/// `//setinvis` answers the GM with Java's line and tells the target nothing.
#[test]
fn setinvis_reports_to_the_gm_only() {
    let (mut world, _db, mut gm, mut pl) = gm_and_player();
    gm_cmd(&mut world, "setinvis");
    assert!(has_system_message(&drain(&mut gm), sm_ids::INVALID_TARGET));

    aim(&mut world, PL);
    drain(&mut gm);
    gm_cmd(&mut world, "setinvis");
    assert!(hidden(&world, PL));
    assert!(texts(&drain(&mut gm)).contains(&"You've made P7002 invisible.".to_string()));
    assert!(texts(&drain(&mut pl)).is_empty(), "the target is not told");
}

/// `//invul` says "You are now invulnerable." then "You are now mortal.".
#[test]
fn invul_uses_java_lines() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "invul");
    assert!(texts(&drain(&mut gm)).contains(&"You are now invulnerable.".to_string()));
    gm_cmd(&mut world, "invul");
    assert!(texts(&drain(&mut gm)).contains(&"You are now mortal.".to_string()));
}

/// `//kill <name> <radius>` with a radius that is not a number is Java's
/// "Invalid radius.".
#[test]
fn kill_name_with_a_bad_radius_is_refused() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "kill P7002 abc");
    assert!(texts(&drain(&mut gm)).contains(&"Invalid radius.".to_string()));
    assert!(!pvit(&world, PL).dead);
}

/// `//set_level` needs a player target (`THAT_IS_AN_INCORRECT_TARGET`) and
/// reports the exp moved.
#[test]
fn set_level_needs_a_target_and_reports_exp() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    world.data.experience = data::ExperienceData::load_from(data::DIST_GAME).into();
    assert_needs_a_target(&mut world, &mut gm, "set_level 20");

    aim(&mut world, PL);
    drain(&mut gm);
    gm_cmd(&mut world, "set_level 20");
    assert_eq!(world.player(PL).level, 20);
    assert!(
        texts(&drain(&mut gm))
            .iter()
            .any(|t| t.starts_with("Added ") && t.ends_with(" exp.")),
        "Java's exp line"
    );

    gm_cmd(&mut world, "set_level 999");
    assert!(
        texts(&drain(&mut gm))
            .iter()
            .any(|t| t.starts_with("You must specify level between 1 and ")),
        "out of range"
    );
}

/// `//create_item <id> <count> <enchant>` enchants the created item; on an
/// item that can't be enchanted Java's line is printed.
#[test]
fn create_item_takes_an_enchant() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0100;
    // Vesper Dual Sword: `enchant_enabled` is set (Java's default is false).
    gm_cmd_confirmed(&mut world, "create_item 52 1 5");
    let inv = world.bag(GM);
    let sword = inv
        .items()
        .iter()
        .find(|i| i.item_id == 52)
        .expect("created");
    assert_eq!(sword.enchant_level, 5);

    drain(&mut gm);
    gm_cmd_confirmed(&mut world, "create_item 57 1 3");
    assert!(
        texts(&drain(&mut gm))
            .contains(&"This item is not enchantable, no enchant applied.".to_string())
    );
}

/// `//give_item_to_all` skips the GM, tells each player, and reports the count.
#[test]
fn give_item_to_all_reports_java_lines() {
    let (mut world, _db, mut gm, mut pl) = gm_and_player();
    world.data.item_data = dist::items_owned();
    // `confirmDlg="true"` in AdminCommands.xml.
    gm_cmd_confirmed(&mut world, "give_item_to_all 57 10");
    assert!(
        texts(&drain(&mut pl)).contains(&"Admin spawned 10 Adena in your inventory.".to_string())
    );
    assert!(texts(&drain(&mut gm)).contains(&"1 players rewarded with Adena".to_string()));
    let gm_adena = world
        .objects
        .get_component::<Inventory>(&GM)
        .map_or(0, data::model::inventory::Inventory::adena);
    assert_eq!(gm_adena, 0, "the GM is not rewarded");
}

/// A command without what it needs answers with Java's usage line (for
/// `//setteam` that is the catch of the null target).
#[test]
fn a_command_without_its_arguments_answers_the_usage() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    for (command, usage) in [
        (
            "superhaste",
            "Usage: //superhaste <Effect level (0-4)> <Time in seconds>",
        ),
        ("setteam blue", "Usage: //setteam <none|blue|red>"),
        (
            "atmosphere sky day",
            "Usage: //atmosphere <signsky dawn|dusk>|<sky day|night|red> <duration>",
        ),
        ("premium_info", "Please enter a valid account name."),
    ] {
        gm_cmd(&mut world, command);
        assert_eq!(texts(&drain(&mut gm)), [usage], "//{command}");
    }
    assert_eq!(world.player(GM).team, 0);

    // An unknown sky state is silent.
    gm_cmd(&mut world, "atmosphere sky purple 0");
    commons::assert_empty!(texts(&drain(&mut gm)));
}

/// `//buff` needs a creature target, and its parse failures are Java's
/// "Failed buffing: …" lines.
#[test]
fn buff_needs_a_target_and_reports_like_java() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    world.data.skill_data = dist::skills_owned();
    assert_needs_a_target(&mut world, &mut gm, "buff 1068 1");

    aim(&mut world, PL);
    drain(&mut gm);
    gm_cmd(&mut world, "buff");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec![
            "Skill Id and level are not specified.",
            "Usage: //buff <skillId> <skillLevel>"
        ]
    );
    gm_cmd(&mut world, "buff abc");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec![
            "Failed buffing: For input string: \"abc\"",
            "Usage: //buff <skillId> <skillLevel>"
        ]
    );
    gm_cmd(&mut world, "buff 99999999 1");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Skill with id: 99999999, level: 1 not found."]
    );
    gm_cmd(&mut world, "buff 1068 1");
    assert!(
        texts(&drain(&mut gm))
            .iter()
            .any(|t| t.starts_with("Admin buffing ") && t.ends_with(" (1068,1)"))
    );
    assert!(crate::game_loop::skills::abnormal::has_buff(
        &world, PL, 1068
    ));
}

/// `//stopbuff <objectId> <skillId>` names the creature by object id, reports
/// the removal and reopens its buff window; a missing number is the usage.
#[test]
fn stopbuff_takes_an_object_id() {
    let (mut world, mut gm) = gm_and_buffed_player();

    gm_cmd(&mut world, "stopbuff");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec![
            "Failed removing effect: null",
            "Usage: //stopbuff <objectId> <skillId>"
        ]
    );

    gm_cmd(&mut world, "stopbuff 7002 1068");
    assert!(!crate::game_loop::skills::abnormal::has_buff(
        &world, PL, 1068
    ));
    let pkts = drain(&mut gm);
    assert!(
        texts(&pkts).contains(&"Removed skill ID: 1068 effects from P7002 (7002).".to_string())
    );
    assert!(
        pkts.iter().any(|p| decode_npc_html(p).is_some()),
        "the buff window reopens"
    );
}

/// `//stopallbuffs <objectId>` (confirmDlg) clears that creature's buffs.
#[test]
fn stopallbuffs_takes_an_object_id() {
    let (mut world, mut gm) = gm_and_buffed_player();

    gm_cmd_confirmed(&mut world, "stopallbuffs 7002");
    assert!(!crate::game_loop::skills::abnormal::has_buff(
        &world, PL, 1068
    ));
    assert!(texts(&drain(&mut gm)).contains(&"Removed all effects from P7002 (7002)".to_string()));
}

/// `//viewblockedeffects <objectId>` is Java's built page.
#[test]
fn viewblockedeffects_serves_the_page() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "viewblockedeffects 7002");
    let html = drain(&mut gm)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("page");
    assert!(html.contains("Blocked effects of P7002"));
    assert!(html.contains("bypass admin_getbuffs P7002"));

    gm_cmd(&mut world, "viewblockedeffects 123456");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Target with object id 123456 not found."]
    );
}

/// `//switch_gm_buffs` with both GM kit options equal has nothing to switch.
#[test]
fn switch_gm_buffs_with_equal_options() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    world.data.gm.give_special_skills = false;
    world.data.gm.give_special_aura_skills = false;
    gm_cmd(&mut world, "switch_gm_buffs");
    assert_eq!(texts(&drain(&mut gm)), vec!["There is nothing to switch."]);
}

/// `//bighead` and `//para` need a creature target and are silent; with
/// nothing selected nothing happens (Java's empty catch).
#[test]
fn bighead_and_para_need_a_target_and_are_silent() {
    use crate::game_loop::skills::abnormal::visual_effects;
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "para");
    commons::assert_empty!(texts(&drain(&mut gm)));
    assert!(
        !visual_effects(&world, GM).contains(&11),
        "no self fallback"
    );

    aim(&mut world, PL);
    drain(&mut gm);
    gm_cmd(&mut world, "para");
    assert!(visual_effects(&world, PL).contains(&11));
    gm_cmd(&mut world, "bighead");
    assert!(texts(&drain(&mut gm)).is_empty(), "both silent");
}

/// `//ave_abnormal NAME` on the GM answers with Java's line.
#[test]
fn ave_abnormal_reports_java_line() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    assert_eq!(
        gm_answer(&mut world, &mut gm, "ave_abnormal BIG_HEAD"),
        ["P7001 affected by BIG_HEAD abnormal visual effect."]
    );
    // `valueOf` is exact: a lower-case name is silently refused.
    gm_cmd(&mut world, "ave_abnormal big_head");
    commons::assert_empty!(texts(&drain(&mut gm)));
}

// --- AdminPremium ----------------------------------------------------------------
