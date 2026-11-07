//! Taking the Orc Fortress: the Combat Flag's display skills (Flag Display
//! 52001, Remote Flag Display 52017) on the flagpole, Java's
//! `CanTakeFortSkillCondition`, `TakeFortStart` and `TakeFort`, and the change
//! of owner they end in (`Fort.setOwner`, `removeOwner`, `updateOwnerInDB`).
//! The captor's clan takes the fortress and its residential skill, Orc
//! Fortress Owner (52016); the captor drops the flag and is mailed
//! 30,000,000 adena; the battle ends.
//!
//! Java quirks kept:
//! - The condition's "requirements are not met" line is the same message
//!   the refused cast sends after it, so the player gets it twice.
//! - A clan that holds a castle takes nothing: "The rebel army recaptured
//!   the fortress" and the battle ends, but the old owner has already lost
//!   the fortress and its reputation.
//! - The owner taking its own fortress again loses and regains it: the
//!   residential skill is taken and given back, and the victory is
//!   announced.
//! - The capture pays the flag-holder the mail even when the clan's owner
//!   change fails.
//!
//! Not kept:
//! - `endOfSiege` hands the change of owner to another thread, so in Java it
//!   lands just after the effect's flag drop and mail; here it follows them
//!   at once.
//! - A clanless caster: Java's condition throws on the clan's level, which
//!   refuses the cast with no message; here the refusal sends the generic
//!   line.
//! - The supply level, the fortress functions and the special envoys:
//!   fortress 122 has none.

use crate::game_loop::clans;
use crate::game_loop::helpers;
use crate::game_loop::siege::{combat_flag, orc_fortress};
use crate::game_loop::skills::conditions::{Refusal, RefusalLine};
use crate::model::Player;
use crate::model::components::space::Position;
use crate::network::server_packets::{self as sp, SmParam, sm_ids};
use crate::world::World;

/// `FortManager.ORC_FORTRESS_FLAGPOLE_ID`.
const FLAGPOLE: i32 = 23170500;
/// `FortSiege.ini` `SiegeClanMinLevel`.
const SIEGE_CLAN_MIN_LEVEL: i32 = 4;
/// The capture's mail: subject and adena.
const REWARD_SUBJECT: &str = "Orc Fortress";
const REWARD_ADENA: i64 = 30_000_000;
/// Java's `MountType.WYVERN` as the port stores it.
const MOUNT_WYVERN: u8 = 2;

/// `FortManager.getFort(effector)`: in the fortress's battlefield.
fn in_fort(world: &World, oid: i32) -> bool {
    world.orc_fortress.is_some()
        && world
            .objects
            .get_component::<Position>(&oid)
            .is_some_and(|p| {
                world
                    .data
                    .zone_data
                    .in_fort_siege_zone(orc_fortress::ORC_FORTRESS, p.x, p.y, p.z)
            })
}

fn name_of(world: &World, oid: i32) -> String {
    world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| p.name.clone())
        .unwrap_or_default()
}

/// `CanTakeFortSkillCondition`: alive and uncursed, the battle running, a
/// clan of level 4 or more, aimed at the flagpole. Every failing line is
/// sent, in Java's order.
pub(crate) fn can_take_fort(world: &World, caster: i32, target: i32) -> Result<(), Refusal> {
    let Some(p) = helpers::player(world, caster) else {
        return Err(Refusal(None));
    };
    let mut ok = !helpers::is_dead(world, caster) && p.cursed_weapon_equipped_id == 0;
    let mut lines = Vec::new();
    if orc_fortress::in_progress(world) {
        // `caster.getClan().getLevel()` throws for a clanless caster.
        let Some(clan) = world.clans.get(&p.clan_id) else {
            return Err(Refusal(None));
        };
        if clan.level < SIEGE_CLAN_MIN_LEVEL {
            lines.push(RefusalLine::SmSkillName(
                sm_ids::S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS,
            ));
            ok = false;
        }
    } else {
        lines.push(RefusalLine::SmSkillName(
            sm_ids::S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS,
        ));
        ok = false;
    }
    let on_flagpole = world
        .objects
        .get_component::<crate::model::static_object::StaticObj>(&target)
        .is_some_and(|s| s.static_id == FLAGPOLE);
    if !on_flagpole {
        lines.push(RefusalLine::Sm(sm_ids::INVALID_TARGET));
        ok = false;
    }
    if ok {
        return Ok(());
    }
    Err(Refusal(
        (!lines.is_empty()).then_some(RefusalLine::Lines(lines)),
    ))
}

/// `TakeFortStart`: a clanned caster in the battlefield names themselves to
/// the fortress's clans.
pub(crate) fn take_fort_start(world: &mut World, caster: i32) {
    if !world.objects.has_component::<Player>(&caster)
        || !in_fort(world, caster)
        || clans::clan_of(world, caster).is_none()
    {
        return;
    }
    orc_fortress::announce_to_player(
        world,
        &sp::system_message_with(
            sm_ids::S1_IS_TRYING_TO_DISPLAY_THE_FLAG,
            &[SmParam::Text(name_of(world, caster))],
        ),
    );
}

/// `TakeFort`: the flag is up. In the battlefield while the battle runs,
/// the caster drops the flag, is mailed the reward, and the clan takes the
/// fortress.
pub(crate) fn take_fort(world: &mut World, caster: i32) {
    if !world.objects.has_component::<Player>(&caster)
        || !in_fort(world, caster)
        || !orc_fortress::in_progress(world)
    {
        return;
    }
    let clan_id = clans::clan_of_or_zero(world, caster);
    combat_flag::drop_combat_flag(world, caster);
    crate::game_loop::mail::send_system_mail_with_item(
        world,
        caster,
        REWARD_SUBJECT.to_string(),
        String::new(),
        crate::model::mail::MailType::Npc,
        (crate::data::item_data::ADENA_ID, REWARD_ADENA),
    );
    // `endOfSiege(clan)` → `setOwner(clan, true)`.
    if clan_id == 0 {
        tracing::warn!("Fort: Updating Fort owner with null clan!!!");
        return;
    }
    set_owner(world, clan_id, true, commons::util::now_millis());
}

/// `Fort.setOwner(clan, updateClansReputation)`. `false` when the clan holds
/// a castle and the fortress goes to nobody.
pub(crate) fn set_owner(
    world: &mut World,
    clan_id: i32,
    update_reputation: bool,
    now: i64,
) -> bool {
    if world.orc_fortress.is_none() {
        return false;
    }
    orc_fortress::announce_to_player(
        world,
        &sp::system_message_with(
            sm_ids::THE_FORTRESS_BATTLE_OF_S1_HAS_FINISHED,
            &[SmParam::CastleName(orc_fortress::ORC_FORTRESS)],
        ),
    );
    let old = orc_fortress::owner_clan_id(world);
    if old != 0 && old != clan_id {
        let loose = world.cfg.feature.loose_fort_points;
        clans::add_clan_reputation(world, old, -loose);
        // The old leader's wyvern lands.
        let leader = world.clans.get(&old).map_or(0, |c| c.leader_id);
        if world
            .objects
            .get_component::<Player>(&leader)
            .is_some_and(|p| p.mount_type == MOUNT_WYVERN)
        {
            crate::game_loop::admin::mounts::dismount(world, leader);
        }
        if orc_fortress::in_progress(world) {
            orc_fortress::update_player_siege_state_flags(world, true);
        }
        remove_owner(world);
    }
    if world.clans.get(&clan_id).is_some_and(|c| c.castle_id > 0) {
        orc_fortress::announce_to_player(
            world,
            &sp::system_message_with(sm_ids::THE_REBEL_ARMY_RECAPTURED_THE_FORTRESS, &[]),
        );
        orc_fortress::end_siege(world, now);
        return false;
    }
    if update_reputation {
        let take = world.cfg.feature.take_fort_points;
        clans::add_clan_reputation(world, clan_id, take);
    }
    // A clan already holding a fortress gives it up first: here only the
    // owner taking it again.
    if orc_fortress::fort_id_of_clan(world, clan_id) > 0 {
        remove_owner(world);
    }
    if let Some(f) = world.orc_fortress.as_mut() {
        f.owner_clan_id = clan_id;
    }
    update_owner_in_db(world, now);
    orc_fortress::end_siege(world, now);
    clans::grant_residential_skills_to_clan(world, clan_id, orc_fortress::ORC_FORTRESS);
    true
}

/// `Fort.removeOwner(true)`: the owner's members lose the residential skill,
/// the clan's info shows no fortress, and the row is cleared.
pub(crate) fn remove_owner(world: &mut World) {
    let clan_id = orc_fortress::owner_clan_id(world);
    if clan_id == 0 {
        return;
    }
    clans::strip_residential_skills_from_clan(world, clan_id, orc_fortress::ORC_FORTRESS);
    if let Some(f) = world.orc_fortress.as_mut() {
        f.owner_clan_id = 0;
    }
    broadcast_pledge_info(world, clan_id);
    update_owner_in_db(world, 0);
}

fn broadcast_pledge_info(world: &World, clan_id: i32) {
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    let pkt = sp::pledge_show_info_update(clan, clans::pledge_standing(world, clan_id));
    clans::broadcast_to_clan(world, clan_id, &pkt);
}

/// `Fort.updateOwnerInDB`: the owner and when it took the fortress; a new
/// owner is announced to everyone and cheered by its own clan.
fn update_owner_in_db(world: &mut World, now: i64) {
    let owner = orc_fortress::owner_clan_id(world);
    let last_owned_time = if owner != 0 { now } else { 0 };
    if let Some(f) = world.orc_fortress.as_mut() {
        f.last_owned_time = last_owned_time;
    }
    let _ = world.db.send(crate::db::DbCommand::UpdateFortOwner {
        fort_id: orc_fortress::ORC_FORTRESS,
        owner,
        last_owned_time,
    });
    if owner == 0 {
        super::fort_updater::cancel(world);
        return;
    }
    let clan_name = world
        .clans
        .get(&owner)
        .map(|c| c.name.clone())
        .unwrap_or_default();
    // `World.getPlayers().forEach(sendPacket)`: each in its own language.
    world.send_to_all_online(&sp::system_message_with(
        sm_ids::S1_IS_VICTORIOUS_IN_THE_FORTRESS_BATTLE_OF_S2,
        &[
            SmParam::Text(clan_name),
            SmParam::CastleName(orc_fortress::ORC_FORTRESS),
        ],
    ));
    broadcast_pledge_info(world, owner);
    // `new PlaySound(1, "Siege_Victory", 0, 0, 0, 0, 0)`.
    clans::broadcast_to_clan(world, owner, &sp::play_music("Siege_Victory"));
    super::fort_updater::schedule_for_new_owner(world, owner);
}
