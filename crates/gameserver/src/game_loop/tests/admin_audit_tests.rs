//! The GM audit file: what a GM did and to whom, and every ban placed or lifted.

use super::*;

use crate::game_loop::admin::use_admin_command;
use crate::game_loop::moderation::punishment;
use commons::audit::Category;
use commons::audit::testing::Recording;
use data::model::punishment::{IllegalActionPunishment, PunishmentAffect, PunishmentType};

const GM: i32 = 7401;
const PLAYER: i32 = 7402;

/// `field` of every record, as text.
fn column<'a>(records: &'a [serde_json::Value], field: &str) -> Vec<&'a str> {
    records
        .iter()
        .map(|record| record[field].as_str().unwrap_or_default())
        .collect()
}

#[test]
fn a_gm_command_is_recorded_with_its_target_while_gm_audit_is_on() {
    let audit = Recording::start("gm-command");
    let (mut world, ..) = admin_world();
    world.cfg.general.gm_audit = true;
    let _gm = ingame_player_access(&mut world, 1, GM, 100);
    let _player = ingame_player_access(&mut world, 2, PLAYER, 0);
    crate::game_loop::combat::target::set_target(&mut world, 1, GM, Some(PLAYER));

    on_packet(&mut world, 1, build_admin("heal 100"));
    // Somebody who is no GM does nothing, so nothing is recorded.
    on_packet(&mut world, 2, build_admin("heal 100"));
    // Nor is a GM's command with `GMAudit` off.
    world.cfg.general.gm_audit = false;
    on_packet(&mut world, 1, build_admin("heal 200"));

    let records = audit.finish(Category::GmAudit);
    assert_eq!(records.len(), 1, "{records:?}");
    let record = &records[0];
    assert_eq!(record["gm"], "P7401");
    assert_eq!(record["gm_oid"], GM);
    assert_eq!(record["account"], "bob");
    assert_eq!(record["access_level"], 100);
    assert_eq!(record["command"], "admin_heal 100");
    assert_eq!(record["target"], "P7402");
    assert_eq!(record["target_oid"], PLAYER);
}

/// Bans are recorded even with `GMAudit` off.
#[test]
fn a_gms_bans_and_unbans_are_recorded() {
    let audit = Recording::start("gm-bans");
    let (mut world, ..) = admin_world();
    world.cfg.general.gm_audit = false;
    let _gm = ingame_player_access(&mut world, 1, GM, 100);
    let _player = ingame_player_access(&mut world, 2, PLAYER, 0);

    for command in [
        "admin_ban_acc someone",
        "admin_unban_acc someone",
        "admin_login_ban other",
        "admin_login_unban other",
        "admin_changelvl P7402 -1",
    ] {
        use_admin_command(&mut world, 1, command, false);
    }

    let records = audit.finish(Category::GmAudit);
    assert_eq!(
        column(&records, "event"),
        [
            "punishment_add",
            "punishment_remove",
            "access_level",
            "access_level",
            "access_level"
        ]
    );
    assert_eq!(
        column(&records, "target"),
        ["someone", "someone", "other", "other", "P7402"]
    );
    assert_eq!(column(&records, "by"), ["P7401"; 5]);
    assert_eq!(records[0]["punishment"], "BAN");
    assert_eq!(records[0]["affect"], "ACCOUNT");
    assert_eq!(records[2]["level"], -1);
    assert_eq!(records[3]["level"], 0);
    assert_eq!(records[4]["affect"], "CHARACTER");
}

#[test]
fn an_automatic_ban_and_its_end_are_recorded() {
    let audit = Recording::start("automatic-ban");
    let (mut world, _tx, _db_rx, _link) = test_world();
    let _rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    world.cfg.general.default_punish_param = 3600;

    punishment::handle_illegal_player_action(
        &mut world,
        3001,
        "test kickban",
        IllegalActionPunishment::KickBan,
    );
    advance_ticks(&mut world, 51);
    let ban = world
        .punishments
        .get("3001", PunishmentAffect::Character, PunishmentType::Ban)
        .expect("banned")
        .id;
    punishment::on_expire(&mut world, ban);

    let records = audit.finish(Category::GmAudit);
    assert_eq!(
        column(&records, "event"),
        [
            "access_level",
            "access_level",
            "punishment_add",
            "punishment_expire"
        ]
    );
    assert_eq!(
        column(&records, "affect"),
        ["CHARACTER", "ACCOUNT", "CHARACTER", "CHARACTER"]
    );
    assert_eq!(records[2]["by"], "IllegalPlayerActionTask");
    assert_eq!(records[2]["target"], "P3001");
    assert_eq!(records[2]["reason"], "test kickban");
    assert!(records[2]["expires_at"].is_i64());
}
