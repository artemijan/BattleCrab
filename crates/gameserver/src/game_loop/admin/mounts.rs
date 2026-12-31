use crate::game_loop::combat::target;
use crate::game_loop::helpers::{send_message, send_sm_bare_to_client};
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::time::TICKS_PER_SECOND;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::Player;
use data::model::components::space::Collision;
use data::model::inventory::{Inventory, PaperdollSlot};
use data::model::skill::target::OperateType;
use network::server_packets::{self, sm_ids};

const MOUNT_STRIDER: u8 = 1;

const STRIDER_SIEGE_ASSAULT: i32 = 325;

#[derive(Clone, Copy)]
pub(super) enum Mount {
    Strider,
    Wolf,
    Wyvern,
}

impl Mount {
    fn ids(self) -> (i32, u8) {
        match self {
            Mount::Strider => (12526, MOUNT_STRIDER),
            Mount::Wyvern => (12621, 2),
            Mount::Wolf => (16041, 3),
        }
    }
}

pub(super) fn ride_target(world: &World, object_id: i32) -> i32 {
    target::current(world, object_id)
        .filter(|&oid| oid != object_id && world.objects.has_component::<Player>(&oid))
        .unwrap_or(object_id)
}

pub(super) fn admin_ride(world: &mut World, client_id: u32, object_id: i32, ride: Mount) {
    let target = ride_target(world, object_id);
    if has_mount_or_summon(world, target) {
        send_message(world, client_id, "Target already have a summon.");
        return;
    }
    let (npc_id, mount_type) = ride.ids();
    mount(world, target, npc_id, mount_type, false);
}

pub(super) fn has_mount_or_summon(world: &World, target: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(Player::is_mounted)
        || crate::game_loop::servitor::first_servitor(world, target).is_some()
        || crate::game_loop::servitor::pet_of(world, target).is_some()
}

pub(crate) fn mount_player(world: &mut World, target: i32, npc_id: i32, mount_type: u8) -> bool {
    // During a siege only the castle's lord may mount there, and only a
    // Strider.
    if !world.cfg.feature.allow_ride_mounts_during_siege && in_active_siege(world, target) {
        const MOUNT_STRIDER: u8 = 1;
        let lord_of_this_castle =
            crate::game_loop::combat::pvp::active_siege_residence(world, target)
                .and_then(|castle_id| crate::game_loop::siege::owner_clan_id_opt(world, castle_id))
                .is_some_and(|owner_clan| {
                    crate::game_loop::clans::is_clan_leader(world, target)
                        && world
                            .objects
                            .get_component::<Player>(&target)
                            .is_some_and(|p| p.clan_id == owner_clan)
                });
        if !(mount_type == MOUNT_STRIDER && lord_of_this_castle) {
            if let Some(client_id) = super::helpers::client_for_player(world, target) {
                send_message(world, client_id, "You cannot mount during a siege.");
            }
            return false;
        }
    }
    // The mount takes the pet's level, not the rider's.
    let pet_level = live_pet(world, target).map(|p| p.level);
    mount_at_level(world, target, npc_id, mount_type, true, pet_level)
}

/// `use_food` starts the feed clock; mounts without it never get hungry.
pub(crate) fn mount(
    world: &mut World,
    target: i32,
    npc_id: i32,
    mount_type: u8,
    use_food: bool,
) -> bool {
    mount_at_level(world, target, npc_id, mount_type, use_food, None)
}

fn mount_at_level(
    world: &mut World,
    target: i32,
    npc_id: i32,
    mount_type: u8,
    use_food: bool,
    mount_level: Option<i32>,
) -> bool {
    // A mounted paperdoll that still carries a weapon renders as a ghostly,
    // non-animated mount.
    if world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.transform_id != 0)
    {
        return false;
    }
    if !disarm_hands(world, target) {
        return false;
    }
    stop_all_toggles(world, target);
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.mount_type = mount_type;
        p.mount_npc_id = npc_id;
        p.mount_level = mount_level.unwrap_or(p.level);
    }
    // Kept off the stored skill book; no skill list is sent.
    if mount_type == MOUNT_STRIDER
        && world
            .objects
            .get_component::<Player>(&target)
            .is_some_and(|p| p.is_noble)
        && let Some(o) = world
            .objects
            .get_component_mut::<data::model::components::skills::OptionSkills>(&target)
    {
        o.0.insert(STRIDER_SIEGE_ASSAULT, 1);
    }
    if let Some(t) = world.data.npc_data.get(npc_id) {
        let (radius, height) = (t.collision_radius, t.collision_height);
        world
            .objects
            .add_components(&target, Collision { radius, height });
    }
    // Read the live pet's food before the pet is unsummoned.
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.mount_uses_food = use_food;
    }
    if use_food {
        start_feed(world, target, live_pet_feed(world, target));
    }
    crate::game_loop::helpers::recalculate_player_stats_and_vitals(world, target);
    broadcast_ride(world, target, true);
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
    // The visuals must follow after the client has rebuilt the actor around the
    // mount, or they are dropped with the old one.
    crate::game_loop::skills::abnormal::schedule_visual_refresh(world, target);
    true
}

fn disarm_hands(world: &mut World, target: i32) -> bool {
    if world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.cursed_weapon_equipped_id != 0)
    {
        return false;
    }
    let force_equip =
        crate::game_loop::items::weapon_template(world, target).is_some_and(|t| t.is_force_equip);
    if force_equip {
        return false;
    }
    let client_id = super::helpers::client_for_player(world, target).unwrap_or(0);
    for slot in [PaperdollSlot::RHand, PaperdollSlot::LHand] {
        let Some((item_object_id, item_id, enchant)) = world
            .objects
            .get_component::<Inventory>(&target)
            .and_then(|inv| {
                let oid = inv.paperdoll_object_id(slot);
                (oid != 0).then(|| {
                    (
                        oid,
                        inv.paperdoll_item_id(slot),
                        inv.paperdoll_enchant_level(slot),
                    )
                })
            })
        else {
            continue;
        };
        crate::game_loop::items::unequip_if_worn(world, client_id, target, item_object_id);
        crate::game_loop::items::send_equip_line(world, client_id, item_id, enchant, false);
    }
    true
}

pub(super) fn stop_all_toggles(world: &mut World, target: i32) {
    crate::game_loop::skills::effects::expire_buffs_where(world, target, |world, buff| {
        world
            .data
            .skill_data
            .get(buff.skill_id, 1)
            .is_some_and(|s| s.operate_type == OperateType::Toggle)
    });
}

/// Refused mid-air or over water. The leftover feed is written back to the
/// ridden pet's collar row.
pub(crate) fn dismount(world: &mut World, target: i32) {
    if !world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(Player::is_mounted)
    {
        return;
    }
    let Some(pos) = maybe_position(world, target) else {
        return;
    };
    let water_below = world
        .data
        .zone_data
        .zones_at(pos.x, pos.y, pos.z - 300)
        .any(|z| z.kind == data::zone_data::ZoneKind::Water);
    if water_below {
        // The fall into water finishes after the broadcast, so `UserInfo` is
        // resent later or the client keeps running speed while submerged.
        world.scheduler.schedule(
            world.tick + 15,
            crate::game_loop::scheduler::ScheduledTask::DismountWaterUserInfo { object_id: target },
        );
    } else {
        // The test is the drowning task, not the water zone flag.
        let swimming = crate::game_loop::space::water::is_drowning_task_active(world, target);
        let client = super::helpers::client_for_player(world, target);
        if !swimming && pos.z > 10000 {
            if let Some(cid) = client {
                send_sm_bare_to_client(
                    world,
                    cid,
                    sm_ids::YOU_ARE_NOT_ALLOWED_TO_DISMOUNT_IN_THIS_LOCATION,
                );
            }
            return;
        }
        let no_landing = world
            .objects
            .get_component::<data::model::components::space::ZoneFlags>(&target)
            .is_some_and(|f| f.in_no_landing);
        if !no_landing && world.geo.get_height(pos.x, pos.y, pos.z) + 300 < pos.z {
            if let Some(cid) = client {
                send_sm_bare_to_client(world, cid, sm_ids::YOU_CANNOT_DISMOUNT_FROM_THIS_ELEVATION);
            }
            return;
        }
    }
    store_pet_food(world, target);
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.mount_type = 0;
        p.mount_npc_id = 0;
        p.mount_level = 0;
        p.mount_feed = 0;
        p.mount_collar_object_id = 0;
        p.mount_feed_due = 0;
        p.mount_uses_food = false;
    }
    if let Some(o) = world
        .objects
        .get_component_mut::<data::model::components::skills::OptionSkills>(&target)
    {
        o.0.remove(&STRIDER_SIEGE_ASSAULT);
    }
    // Sent by hand: `set_current_feed` needs the mount that is now cleared.
    super::helpers::send_to_player(
        world,
        target,
        server_packets::setup_gauge_range(target, GAUGE_GREEN, 0, 0),
    );
    super::transforms::restore_class_collision(world, target);
    crate::game_loop::helpers::recalculate_player_stats_and_vitals(world, target);
    broadcast_ride(world, target, false);
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
    crate::game_loop::skills::abnormal::schedule_visual_refresh(world, target);
}

/// `dismount` must run this before the mount fields are cleared.
pub(crate) fn store_pet_food(world: &mut World, target: i32) {
    let (collar, feed) = world
        .objects
        .get_component::<Player>(&target)
        .map_or((0, 0), |p| (p.mount_collar_object_id, p.mount_feed));
    if collar != 0
        && let Some(pets) = world
            .objects
            .get_component_mut::<data::model::components::summons::PlayerPets>(&target)
        && let Some(row) = pets.0.get_mut(&collar)
    {
        row.fed = feed;
    }
}

const NO_LANDING_DISMOUNT_DELAY_TICKS: u64 = 5 * TICKS_PER_SECOND;

pub(crate) fn on_no_landing_change(world: &mut World, object_id: i32, inside: bool) {
    use data::model::components::space::ZoneFlags;
    const MOUNT_WYVERN: u8 = 2;
    let wyvern = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.mount_type == MOUNT_WYVERN);
    let gm = super::helpers::is_gm(world, object_id);
    let Some(f) = world.objects.get_component_mut::<ZoneFlags>(&object_id) else {
        return;
    };
    f.in_no_landing = inside;
    if !inside {
        if wyvern {
            exited_no_landing(world, object_id);
        }
        return;
    }
    if gm {
        if let Some(cid) = super::helpers::client_for_player(world, object_id) {
            send_message(
                world,
                cid,
                "You have entered a no-landing zone. Dismount restrictions are ignored for GMs.",
            );
        }
        return;
    }
    if !wyvern {
        return;
    }
    entered_no_landing(world, object_id);
}

pub(crate) fn entered_no_landing(world: &mut World, object_id: i32) {
    let due = world.tick + NO_LANDING_DISMOUNT_DELAY_TICKS;
    let Some(f) = world
        .objects
        .get_component_mut::<data::model::components::space::ZoneFlags>(&object_id)
    else {
        return;
    };
    f.no_landing_dismount_due = due;
    super::helpers::send_sm_bare_to_player(
        world,
        object_id,
        sm_ids::THIS_AREA_CANNOT_BE_ENTERED_WHILE_MOUNTED_ATOP_OF_A_WYVERN_YOU_WILL_BE_DISMOUNTED_FROM_YOUR_WYVERN_IF_YOU_DO_NOT_LEAVE,
    );
    world.scheduler.schedule(
        due,
        crate::game_loop::scheduler::ScheduledTask::NoLandingDismount {
            player_oid: object_id,
            due,
        },
    );
}

pub(crate) fn exited_no_landing(world: &mut World, object_id: i32) {
    world.comp_edit(
        object_id,
        |f: &mut data::model::components::space::ZoneFlags| f.no_landing_dismount_due = 0,
    );
}

pub(crate) fn handle_no_landing_dismount(world: &mut World, player_oid: i32, due: u64) {
    let Some(f) = world
        .objects
        .get_component_mut::<data::model::components::space::ZoneFlags>(&player_oid)
    else {
        return;
    };
    if f.no_landing_dismount_due != due {
        return;
    }
    f.no_landing_dismount_due = 0;
    dismount(world, player_oid);
}

fn broadcast_ride(world: &World, target: i32, mounted: bool) {
    let (Some(p), Some(pos)) = (
        world.objects.get_component::<Player>(&target),
        maybe_position(world, target),
    ) else {
        return;
    };
    let packet = server_packets::ride(
        target,
        mounted,
        p.mount_type,
        p.mount_npc_id,
        pos.x,
        pos.y,
        pos.z,
    );
    broadcast::broadcast_including_self(world, target, &packet);
}

pub(crate) fn in_active_siege(world: &World, object_id: i32) -> bool {
    world.comp_is::<data::model::components::space::ZoneFlags>(object_id, |f| f.in_active_siege)
}

const FEED_TICK_SECS: u64 = 10;
const GAUGE_GREEN: i32 = 3;

pub(crate) fn start_feed(world: &mut World, target: i32, inherited: Option<i32>) {
    let Some(max) = max_feed(world, target) else {
        return;
    };
    let feed = inherited.unwrap_or(max).clamp(0, max);
    set_current_feed(world, target, feed);
    if !crate::game_loop::helpers::is_dead(world, target) {
        arm_feed_tick(world, target);
    }
}

fn live_pet(world: &World, target: i32) -> Option<&data::model::components::summons::PetOf> {
    let pet = crate::game_loop::servitor::pet_of(world, target)?;
    world.objects.get_component(&pet)
}

fn live_pet_feed(world: &World, target: i32) -> Option<i32> {
    live_pet(world, target).map(|p| p.fed)
}

/// Arming replaces any chain still running, or the bar would drain twice as
/// fast.
fn arm_feed_tick(world: &mut World, target: i32) {
    let due = world.tick + FEED_TICK_SECS * TICKS_PER_SECOND;
    let Some(p) = world.objects.get_component_mut::<Player>(&target) else {
        return;
    };
    p.mount_feed_due = due;
    world.scheduler.schedule(
        due,
        crate::game_loop::scheduler::ScheduledTask::MountFeedTick {
            player_oid: target,
            due,
        },
    );
}

pub(crate) fn stop_feed(world: &mut World, target: i32) {
    world.comp_edit(target, |p: &mut Player| p.mount_feed_due = 0);
}

pub(crate) fn on_revive(world: &mut World, target: i32) {
    if !world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.is_mounted() && p.mount_uses_food)
    {
        return;
    }
    // The revive keeps the rider's food, or dying would refill the bar.
    let kept = world
        .objects
        .get_component::<Player>(&target)
        .map(|p| p.mount_feed);
    start_feed(world, target, live_pet_feed(world, target).or(kept));
}

pub(crate) fn set_current_feed(world: &mut World, target: i32, feed: i32) {
    let Some(max) = max_feed(world, target) else {
        return;
    };
    let feed = feed.min(max);
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.mount_feed = feed;
    }
    send_feed_gauge(world, target, feed, max);
}

/// Each unit of feed buys one 10 s tick.
fn send_feed_gauge(world: &World, target: i32, feed: i32, max: i32) {
    let consume = feed_consume(world, target).max(1);
    // `SetupGauge` takes the object id first.
    super::helpers::send_to_player(
        world,
        target,
        server_packets::setup_gauge_range(
            target,
            GAUGE_GREEN,
            feed * 10000 / consume,
            max * 10000 / consume,
        ),
    );
}

pub(crate) fn handle_mount_feed_tick(world: &mut World, target: i32, due: u64) {
    if !world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.is_mounted() && p.mount_feed_due == due)
    {
        return;
    }
    if max_feed(world, target).is_none() {
        return;
    }
    let consume = feed_consume(world, target);
    let feed = world
        .objects
        .get_component::<Player>(&target)
        .map_or(0, |p| p.mount_feed);
    if feed > consume {
        set_current_feed(world, target, feed - consume);
    } else {
        set_current_feed(world, target, 0);
        let flying_wyvern = world
            .objects
            .get_component::<Player>(&target)
            .is_some_and(|p| p.is_flying() && p.mount_type == 2);
        dismount(world, target);
        if flying_wyvern {
            let pick = world.roll(i32::MAX).to_usize();
            crate::game_loop::death::teleport_to_town(world, target, pick);
        }
        send_sm_bare_to_client(
            world,
            super::helpers::client_for_player(world, target).unwrap_or(0),
            sm_ids::YOU_ARE_OUT_OF_FEED_MOUNT_STATUS_CANCELED,
        );
        return;
    }
    arm_feed_tick(world, target);
}

fn feed_consume(world: &World, target: i32) -> i32 {
    let attacking = world
        .objects
        .get_component::<data::model::components::combat::AttackState>(&target)
        .is_some_and(|a| a.attack_end_tick > world.tick);
    mount_level_row(world, target).map_or(1, |row| {
        if attacking {
            row.consume_meal_in_battle
        } else {
            row.consume_meal_in_normal
        }
    })
}

fn max_feed(world: &World, target: i32) -> Option<i32> {
    mount_level_row(world, target).map(|row| row.max_meal)
}

fn mount_level_row(world: &World, target: i32) -> Option<&data::pet_data::PetLevel> {
    let p = world.objects.get_component::<Player>(&target)?;
    world
        .data
        .pet_data
        .get(p.mount_npc_id)
        .and_then(|pet| pet.level_row(p.mount_level))
}

/// Has no effect in practice: the pet is unsummoned on mounting, so a rider is
/// never hungry.
pub(crate) fn is_hungry(world: &World, target: i32) -> bool {
    if crate::game_loop::servitor::pet_of(world, target).is_none() {
        return false;
    }
    let Some(limit) = world
        .objects
        .get_component::<Player>(&target)
        .and_then(|p| world.data.pet_data.get(p.mount_npc_id))
        .map(|t| t.hungry_limit)
    else {
        return false;
    };
    let (Some(feed), Some(max)) = (
        world
            .objects
            .get_component::<Player>(&target)
            .map(|p| p.mount_feed),
        max_feed(world, target),
    ) else {
        return false;
    };
    f64::from(feed) < (f64::from(limit) / 100.0) * f64::from(max)
}

pub(crate) fn mount_type_of(world: &World, npc_id: i32) -> Option<u8> {
    let c = &world.data.categories;
    if c.contains("STRIDER", npc_id) {
        Some(1)
    } else if c.contains("WYVERN_GROUP", npc_id) {
        Some(2)
    } else if c.contains("WOLF_GROUP", npc_id) {
        Some(3)
    } else {
        None
    }
}
