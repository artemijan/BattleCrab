//! Round 19 parity: admin batch A2 — stats, items, skills
//! (`docs/salvation/parity-audit-2026-12-24-round19-admin-stats-items-skills.md`).

use super::*;

use crate::game_loop::combat::target;
use crate::model::components::player::AdminFlags;
use crate::network::server_packets::sm_ids;

/// A level-100 GM (client 1, oid 7901, "P7901") and a plain player (client 2,
/// oid 7902, "P7902"), both drained.
fn gm_and_player() -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, ..) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    let mut gm = ingame_player_access(&mut world, 1, 7901, 100);
    let mut pl = ingame_player_access(&mut world, 2, 7902, 0);
    drain(&mut gm);
    drain(&mut pl);
    (world, gm, pl)
}

fn gm_cmd(world: &mut World, line: &str) {
    on_packet(world, 1, build_admin(line));
}

/// A `confirmDlg="true"` command: issue it, then answer the dialog "yes".
fn gm_cmd_confirmed(world: &mut World, line: &str) {
    gm_cmd(world, line);
    on_packet(
        world,
        1,
        [
            vec![cop::DLG_ANSWER],
            dlg_answer_body(server_packets::S1_3_MESSAGE_ID, 1, 0),
        ]
        .concat(),
    );
}

fn aim(world: &mut World, at: i32) {
    target::set_target(world, 1, 7901, Some(at));
}

fn hidden(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<AdminFlags>(&oid)
        .is_some_and(|f| f.hidden)
}

// --- AdminHide / AdminEffects invisibility -------------------------------------

/// `//hide` takes `on`/`off` (backlog: it only toggled); the bare command is
/// the usage line, and asking for the state already held says so.
#[test]
fn hide_takes_on_or_off() {
    let (mut world, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "hide");
    assert_eq!(texts(&drain(&mut gm)), vec!["//hide [on|off]"]);
    assert!(!hidden(&world, 7901));

    gm_cmd(&mut world, "hide on");
    assert!(hidden(&world, 7901), "//hide on hides");
    drain(&mut gm);
    gm_cmd(&mut world, "hide on");
    assert!(texts(&drain(&mut gm)).contains(&"Currently, you cannot be seen.".to_string()));

    gm_cmd(&mut world, "hide off");
    assert!(!hidden(&world, 7901), "//hide off shows");
    drain(&mut gm);
    gm_cmd(&mut world, "hide off");
    assert!(texts(&drain(&mut gm)).contains(&"Currently, you can be seen.".to_string()));
}

/// `//setinvis` answers the GM with Java's line and tells the target nothing.
#[test]
fn setinvis_reports_to_the_gm_only() {
    let (mut world, mut gm, mut pl) = gm_and_player();
    gm_cmd(&mut world, "setinvis");
    assert!(has_system_message(&drain(&mut gm), sm_ids::INVALID_TARGET));

    aim(&mut world, 7902);
    drain(&mut gm);
    gm_cmd(&mut world, "setinvis");
    assert!(hidden(&world, 7902));
    assert!(texts(&drain(&mut gm)).contains(&"You've made P7902 invisible.".to_string()));
    assert!(texts(&drain(&mut pl)).is_empty(), "the target is not told");
}

// --- AdminInvul ------------------------------------------------------------------

/// `//invul` says "You are now invulnerable." then "You are now mortal.".
#[test]
fn invul_uses_java_lines() {
    let (mut world, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "invul");
    assert!(texts(&drain(&mut gm)).contains(&"You are now invulnerable.".to_string()));
    gm_cmd(&mut world, "invul");
    assert!(texts(&drain(&mut gm)).contains(&"You are now mortal.".to_string()));
}

// --- AdminKill -------------------------------------------------------------------

/// `//kill <name> <radius>` with a radius that is not a number is Java's
/// "Invalid radius.".
#[test]
fn kill_name_with_a_bad_radius_is_refused() {
    let (mut world, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "kill P7902 abc");
    assert!(texts(&drain(&mut gm)).contains(&"Invalid radius.".to_string()));
    assert!(!pvit(&world, 7902).dead);
}

// --- AdminLevel ------------------------------------------------------------------

/// `//set_level` needs a player target (THAT_IS_AN_INCORRECT_TARGET) and
/// reports the exp moved.
#[test]
fn set_level_needs_a_target_and_reports_exp() {
    let (mut world, mut gm, _pl) = gm_and_player();
    world.data.experience = crate::data::ExperienceData::load_from(crate::data::DIST_GAME).into();
    gm_cmd(&mut world, "set_level 20");
    assert!(has_system_message(
        &drain(&mut gm),
        sm_ids::THAT_IS_AN_INCORRECT_TARGET
    ));

    aim(&mut world, 7902);
    drain(&mut gm);
    gm_cmd(&mut world, "set_level 20");
    assert_eq!(
        world.objects.get_component::<Player>(&7902).unwrap().level,
        20
    );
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

// --- AdminCreateItem -------------------------------------------------------------

/// `//create_item <id> <count> <enchant>` enchants the created item; on an
/// item that can't be enchanted Java's line is printed.
#[test]
fn create_item_takes_an_enchant() {
    let (mut world, mut gm, _pl) = gm_and_player();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0100;
    // Vesper Dual Sword: `enchant_enabled` is set (Java's default is false).
    gm_cmd(&mut world, "create_item 52 1 5");
    let inv = world.objects.get_component::<Inventory>(&7901).unwrap();
    let sword = inv
        .items()
        .iter()
        .find(|i| i.item_id == 52)
        .expect("created");
    assert_eq!(sword.enchant_level, 5);

    drain(&mut gm);
    gm_cmd(&mut world, "create_item 57 1 3");
    assert!(
        texts(&drain(&mut gm))
            .contains(&"This item is not enchantable, no enchant applied.".to_string())
    );
}

/// `//give_item_to_all` skips the GM, tells each player, and reports the count.
#[test]
fn give_item_to_all_reports_java_lines() {
    let (mut world, mut gm, mut pl) = gm_and_player();
    world.data.item_data = dist::items_owned();
    // `confirmDlg="true"` in AdminCommands.xml.
    gm_cmd_confirmed(&mut world, "give_item_to_all 57 10");
    assert!(
        texts(&drain(&mut pl)).contains(&"Admin spawned 10 Adena in your inventory.".to_string())
    );
    assert!(texts(&drain(&mut gm)).contains(&"1 players rewarded with Adena".to_string()));
    let gm_adena = world
        .objects
        .get_component::<Inventory>(&7901)
        .map_or(0, |i| i.adena());
    assert_eq!(gm_adena, 0, "the GM is not rewarded");
}

// --- AdminSuperHaste -------------------------------------------------------------

/// `//superhaste` without a level is Java's usage line.
#[test]
fn superhaste_usage() {
    let (mut world, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "superhaste");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Usage: //superhaste <Effect level (0-4)> <Time in seconds>"]
    );
}

// --- AdminBuffs ------------------------------------------------------------------

/// `//buff` needs a creature target, and its parse failures are Java's
/// "Failed buffing: …" lines.
#[test]
fn buff_needs_a_target_and_reports_like_java() {
    let (mut world, mut gm, _pl) = gm_and_player();
    world.data.skill_data = dist::skills_owned();
    gm_cmd(&mut world, "buff 1068 1");
    assert!(has_system_message(
        &drain(&mut gm),
        sm_ids::THAT_IS_AN_INCORRECT_TARGET
    ));

    aim(&mut world, 7902);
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
        &world, 7902, 1068
    ));
}

/// `//stopbuff <objectId> <skillId>` names the creature by object id, reports
/// the removal and reopens its buff window; a missing number is the usage.
#[test]
fn stopbuff_takes_an_object_id() {
    let (mut world, mut gm, _pl) = gm_and_player();
    world.data.skill_data = dist::skills_owned();
    aim(&mut world, 7902);
    gm_cmd(&mut world, "buff 1068 1");
    drain(&mut gm);

    gm_cmd(&mut world, "stopbuff");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec![
            "Failed removing effect: null",
            "Usage: //stopbuff <objectId> <skillId>"
        ]
    );

    gm_cmd(&mut world, "stopbuff 7902 1068");
    assert!(!crate::game_loop::skills::abnormal::has_buff(
        &world, 7902, 1068
    ));
    let pkts = drain(&mut gm);
    assert!(
        texts(&pkts).contains(&"Removed skill ID: 1068 effects from P7902 (7902).".to_string())
    );
    assert!(
        pkts.iter().any(|p| decode_npc_html(p).is_some()),
        "the buff window reopens"
    );
}

/// `//stopallbuffs <objectId>` (confirmDlg) clears that creature's buffs.
#[test]
fn stopallbuffs_takes_an_object_id() {
    let (mut world, mut gm, _pl) = gm_and_player();
    world.data.skill_data = dist::skills_owned();
    aim(&mut world, 7902);
    gm_cmd(&mut world, "buff 1068 1");
    drain(&mut gm);

    gm_cmd_confirmed(&mut world, "stopallbuffs 7902");
    assert!(!crate::game_loop::skills::abnormal::has_buff(
        &world, 7902, 1068
    ));
    assert!(texts(&drain(&mut gm)).contains(&"Removed all effects from P7902 (7902)".to_string()));
}

/// `//viewblockedeffects <objectId>` is Java's built page.
#[test]
fn viewblockedeffects_serves_the_page() {
    let (mut world, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "viewblockedeffects 7902");
    let html = drain(&mut gm)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("page");
    assert!(html.contains("Blocked effects of P7902"));
    assert!(html.contains("bypass admin_getbuffs P7902"));

    gm_cmd(&mut world, "viewblockedeffects 123456");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Target with object id 123456 not found."]
    );
}

/// `//switch_gm_buffs` with both GM kit options equal has nothing to switch.
#[test]
fn switch_gm_buffs_with_equal_options() {
    let (mut world, mut gm, _pl) = gm_and_player();
    world.data.gm.give_special_skills = false;
    world.data.gm.give_special_aura_skills = false;
    gm_cmd(&mut world, "switch_gm_buffs");
    assert_eq!(texts(&drain(&mut gm)), vec!["There is nothing to switch."]);
}

// --- AdminEffects ----------------------------------------------------------------

/// `//bighead` and `//para` need a creature target and are silent; with
/// nothing selected nothing happens (Java's empty catch).
#[test]
fn bighead_and_para_need_a_target_and_are_silent() {
    use crate::game_loop::skills::abnormal::visual_effects;
    let (mut world, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "para");
    assert!(texts(&drain(&mut gm)).is_empty());
    assert!(
        !visual_effects(&world, 7901).contains(&11),
        "no self fallback"
    );

    aim(&mut world, 7902);
    drain(&mut gm);
    gm_cmd(&mut world, "para");
    assert!(visual_effects(&world, 7902).contains(&11));
    gm_cmd(&mut world, "bighead");
    assert!(texts(&drain(&mut gm)).is_empty(), "both silent");
}

/// `//setteam` with nothing selected is Java's usage line (the NPE catch).
#[test]
fn setteam_without_a_target_is_the_usage() {
    let (mut world, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "setteam blue");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Usage: //setteam <none|blue|red>"]
    );
    assert_eq!(
        world.objects.get_component::<Player>(&7901).unwrap().team,
        0
    );
}

/// `//atmosphere` needs a numeric duration; an unknown sky state is silent.
#[test]
fn atmosphere_needs_a_duration() {
    let (mut world, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "atmosphere sky day");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Usage: //atmosphere <signsky dawn|dusk>|<sky day|night|red> <duration>"]
    );
    gm_cmd(&mut world, "atmosphere sky purple 0");
    assert!(texts(&drain(&mut gm)).is_empty());
}

/// `//ave_abnormal NAME` on the GM answers with Java's line.
#[test]
fn ave_abnormal_reports_java_line() {
    let (mut world, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "ave_abnormal BIG_HEAD");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["P7901 affected by BIG_HEAD abnormal visual effect."]
    );
    // `valueOf` is exact: a lower-case name is silently refused.
    gm_cmd(&mut world, "ave_abnormal big_head");
    assert!(texts(&drain(&mut gm)).is_empty());
}

// --- AdminPremium ----------------------------------------------------------------

/// `//premium_info` with no account and nothing selected is Java's line.
#[test]
fn premium_info_without_account_or_target() {
    let (mut world, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "premium_info");
    assert!(texts(&drain(&mut gm)).contains(&"Please enter a valid account name.".to_string()));
}
