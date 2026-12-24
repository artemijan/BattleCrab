//! Gainak at war — port of `ai/areas/GainakUnderground/GainakSiege.java`:
//! every two to three hours Gainak goes to war for thirty minutes. Its town
//! stops being a peace zone, the siege zone beside it becomes a combat zone,
//! three Mysterious Assassins come (and come back a minute after each one
//! falls there), and a player who kills another on that ground scores a PvP
//! kill.
//!
//! Gainak's `SiegeZone` belongs to no castle, so no siege ever switches it on:
//! what its `onEnter`/`onExit`/`updateZoneStatusForCharactersInside` do while
//! it is active is here, beside the war that activates it — the PvP and siege
//! flags through [`apply_war`], the combat-zone messages, the mount rules and
//! the flag on the way out from the zone hooks. Java's `NO_SUMMON_FRIEND`
//! flag ("FIXME: Custom ?") is asked through `zones::in_no_summon_friend`,
//! which reads [`on_battlefield_at_war`].
//!
//! Java's `PeaceZone.setEnabled(false)` takes everyone out of the town zone,
//! and a disabled zone takes nobody back (`ZoneType.isAffected`), so the town
//! has no peace for the whole war. Here [`apply_war`] takes the town's peace
//! bit off for players' cached flags, and `zones::in_zone` for summons and
//! NPCs.
//!
//! Java's own `onEnterZone` on the town never fires during the war, the
//! disabled zone adding nobody, so whoever walks into the town after the war
//! has begun would never see its light (J, fixed: they do). A player who logs
//! out on the battlefield at war is stored in town (`SiegeZone.
//! onPlayerLogoutInside`, in `zones::on_player_logout_inside`).
//!
//! `AnnounceGainakSiege` (PVP.ini) is off, so its announcements are not
//! ported.

use crate::data::zone_data::ZoneKind;
use crate::game_loop::character::player_info::send_user_info;
use crate::game_loop::combat::pvp::start_pvp_flag_on_siege_exit;
use crate::game_loop::helpers::send_sm_bare_to_player;
use crate::game_loop::net::broadcast::broadcast_including_self;
use crate::game_loop::quests::{QuestCtx, QuestScript, timers};
use crate::game_loop::space::position::pos_of;
use crate::game_loop::space::zones::{
    broadcast_to_zone, dismount_for_siege, players_in_zone, revalidate_zone,
};
use crate::model::Player;
use crate::network::enter_world::event_trigger;
use crate::network::server_packets::ex_show_screen_message_npc_string_effect;
use crate::network::server_packets::sm_ids;
use crate::world::World;

const NAME: &str = "GainakSiege";
const WAR: &str = "GAINAK_WAR";
/// `ASSASSIN x y z heading`: one comes back where one fell.
const ASSASSIN: &str = "ASSASSIN";

const SIEGE_EFFECT: i32 = 20_140_700;
const SIEGE_MINUTES: u64 = 30;
const SIEGE_ZONE: i32 = 60019;
const TOWN_ZONE: i32 = 60020;
const ASSASSIN_IDS: [i32; 3] = [19471, 19472, 19473];
const ASSASSIN_SPAWNS: [(i32, i32, i32, i32); 3] = [
    (17_085, -115_385, -249, 41_366),
    (15_452, -114_531, -243, 5464),
    (15_862, -113_121, -250, 53_269),
];
/// An assassin stays half an hour.
const ASSASSIN_STAYS_MS: u64 = 1_800_000;
const ASSASSIN_RETURNS_MS: u64 = 60_000;
const GAINAK_IN_WAR: i32 = 1_600_063;
const GAINAK_IN_PEACE: i32 = 1_600_066;
const TOP_CENTER: i32 = 2;

/// `getRandom(120, 180)` minutes.
fn time_between_sieges_ms(world: &World) -> u64 {
    (120 + world.roll(61)) as u64 * 60_000
}

/// The constructor's first timer.
pub(crate) fn start(world: &mut World) {
    let wait = time_between_sieges_ms(world);
    timers::add(world, NAME, WAR, wait, 0, 0, false);
}

fn inside(world: &World, zone_id: i32, (x, y, z): (i32, i32, i32)) -> bool {
    world
        .data
        .zone_data
        .zones_at(x, y, z)
        .any(|zone| zone.id == zone_id)
}

/// The war's part in the zone flags at `pos`: the siege zone's `PVP` and
/// `SIEGE` while it is active, and no `PEACE` in the disabled town.
pub(crate) fn apply_war(world: &World, pos: (i32, i32, i32), mask: u8) -> u8 {
    if !world.gainak_at_war {
        return mask;
    }
    let mut mask = mask;
    if inside(world, SIEGE_ZONE, pos) {
        mask |= ZoneKind::Pvp.bit() | ZoneKind::Siege.bit();
    }
    if inside(world, TOWN_ZONE, pos) {
        mask &= !ZoneKind::Peace.bit();
    }
    mask
}

/// Whether `oid` stands on the battlefield while Gainak is at war.
pub(crate) fn on_battlefield_at_war(world: &World, oid: i32) -> bool {
    world.gainak_at_war && pos_of(world, oid).is_some_and(|pos| inside(world, SIEGE_ZONE, pos))
}

/// `onPlayerDeath`: a player killed by a player on the battlefield at war
/// scores the killer a PvP kill.
pub(crate) fn on_player_death(world: &mut World, killer: i32, victim: i32) {
    if !world.objects.has_component::<Player>(&victim) || !on_battlefield_at_war(world, victim) {
        return;
    }
    let Some(p) = world.objects.get_component_mut::<Player>(&killer) else {
        return;
    };
    p.pvp_kills += 1;
    send_user_info(world, killer);
}

/// `SiegeZone.onEnter` while active: the combat-zone message and the mount
/// rules.
fn enter_battlefield(world: &mut World, player: i32) {
    send_sm_bare_to_player(world, player, sm_ids::YOU_HAVE_ENTERED_A_COMBAT_ZONE);
    dismount_for_siege(world, player, 0);
}

fn spawn_assassin(ctx: &mut QuestCtx, loc: (i32, i32, i32, i32)) {
    let id = ASSASSIN_IDS[ctx.roll(ASSASSIN_IDS.len() as i32) as usize];
    ctx.add_spawn(id, loc, true, ASSASSIN_STAYS_MS, 0);
}

/// The town's banner, and the war's light for everyone in it.
fn tell_the_town(world: &World, war: bool) {
    broadcast_to_zone(world, TOWN_ZONE, &event_trigger(SIEGE_EFFECT, war));
    let banner = if war { GAINAK_IN_WAR } else { GAINAK_IN_PEACE };
    let pkt = ex_show_screen_message_npc_string_effect(banner, TOP_CENTER, 5000, true, &[]);
    broadcast_to_zone(world, TOWN_ZONE, &pkt);
}

/// `GAINAK_WAR`: war, or peace again.
fn turn(ctx: &mut QuestCtx) {
    let war = !ctx.world.gainak_at_war;
    if war {
        for loc in ASSASSIN_SPAWNS {
            spawn_assassin(ctx, loc);
        }
    }
    let world = &mut *ctx.world;
    world.gainak_at_war = war;
    tell_the_town(world, war);
    // The town's peace goes (`setEnabled(false)`) or comes back.
    for player in players_in_zone(world, TOWN_ZONE) {
        revalidate_zone(world, player, true);
    }
    // `GAINAK_SIEGE_ZONE.setActive(war).updateZoneStatusForCharactersInside()`.
    for player in players_in_zone(world, SIEGE_ZONE) {
        revalidate_zone(world, player, true);
        if war {
            enter_battlefield(world, player);
        } else {
            send_sm_bare_to_player(world, player, sm_ids::YOU_HAVE_LEFT_A_COMBAT_ZONE);
        }
    }
    let wait = if war {
        SIEGE_MINUTES * 60_000
    } else {
        time_between_sieges_ms(world)
    };
    timers::add(world, NAME, WAR, wait, 0, 0, false);
}

pub struct GainakSiege;

impl QuestScript for GainakSiege {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        NAME
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/GainakUnderground"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn kill_npcs(&self) -> &[i32] {
        &ASSASSIN_IDS
    }

    fn enter_zone_ids(&self) -> &[i32] {
        &[SIEGE_ZONE, TOWN_ZONE]
    }

    fn exit_zone_ids(&self) -> &[i32] {
        &[SIEGE_ZONE]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_enter_zone(&self, ctx: &mut QuestCtx, _creature: i32, zone_id: i32) {
        let player = ctx.player;
        if player == 0 || !ctx.world.gainak_at_war {
            return;
        }
        broadcast_including_self(ctx.world, player, &event_trigger(SIEGE_EFFECT, true));
        if zone_id == SIEGE_ZONE {
            enter_battlefield(ctx.world, player);
        }
    }

    /// `SiegeZone.onExit` while active.
    fn on_exit_zone(&self, ctx: &mut QuestCtx, _creature: i32, _zone_id: i32) {
        let player = ctx.player;
        if player == 0 || !ctx.world.gainak_at_war {
            return;
        }
        send_sm_bare_to_player(ctx.world, player, sm_ids::YOU_HAVE_LEFT_A_COMBAT_ZONE);
        start_pvp_flag_on_siege_exit(ctx.world, player);
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let Some((x, y, z, heading)) = ctx.npc_location(ctx.npc) else {
            return;
        };
        if ctx.world.gainak_at_war && inside(ctx.world, SIEGE_ZONE, (x, y, z)) {
            let event = format!("{ASSASSIN} {x} {y} {z} {heading}");
            ctx.add_timer(&event, ASSASSIN_RETURNS_MS, 0, 0);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event == WAR {
            turn(ctx);
            return;
        }
        let Some(loc) = event.strip_prefix(ASSASSIN) else {
            return;
        };
        let at: Vec<i32> = loc
            .split_whitespace()
            .filter_map(|n| n.parse().ok())
            .collect();
        if let &[x, y, z, heading] = at.as_slice() {
            spawn_assassin(ctx, (x, y, z, heading));
        }
    }
}
