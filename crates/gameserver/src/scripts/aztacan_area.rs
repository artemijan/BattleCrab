//! `ai/areas/AztacanTemple/AztacanArea`: Aztacan's ritual in the Aztacan
//! Temple, and Siben's passages and shop.
//!
//! - At 00:00, 06:00, 12:00 and 18:00 the `Before_Mobs` spawn goes and
//!   Aztacan (29228) appears at the altar for an hour: invulnerable, rooted
//!   and unselectable, with four Defensive Totems (18966) around him, each
//!   locked the same way and titled after a gate keeper.
//! - The four gate keepers (`boss_guardianmobs`, no respawn) come with him.
//!   Killing a keeper unlocks the totem with its name; the fourth totem down
//!   unlocks Aztacan.
//! - Aztacan's death or the end of the hour ends the ritual: the totems and
//!   keepers go, Aztacan goes, and 20 seconds later `Before_Mobs` comes back.
//! - Players in the temple (`aztacan_temple_no_bookmark`, 2922800) see the
//!   ritual's countdown; leaving hides it.
//! - Siben (34414) sends players to three gates for 100 000 adena each and
//!   opens buy list 3441401.
//!
//! Times are UTC here (the server's zone in Java). Java keeps four daily
//! fixed-rate tasks; here one timer is aimed at the next of the four times
//! and re-aimed each time it fires.
//!
//! Java quirks kept:
//! - The totem count is not reset when the ritual ends, only when it reaches
//!   four. Totems killed in a ritual that timed out count towards the next
//!   one, so Aztacan can be opened with fewer than four totems down.
//! - `Before_Mobs` does not spawn by default, so the temple has none of them
//!   until the first ritual has ended.
//! - The countdown is sent to the zone once per player inside, each copy
//!   naming one of them. At the end, every player also gets the "ritual is
//!   over" banner once per player inside.
//! - Any Aztacan spawn (a GM's included) brings out four more totems, and
//!   any Defensive Totem's death counts.
//! - Siben is a Folk, not a Merchant: the window opens, but the purchase is
//!   refused to everyone but a GM (`RequestBuyItem` wants a Merchant).
//!
//! Not kept:
//! - `addSpawn(..., isSummonSpawn = true)`: the port has no summon-spawn
//!   animation for NPCs.
//! - `setTargetable` is the runtime flag the target checks read; NpcInfo
//!   still writes the template's targetable bit, so the client shows the
//!   locked NPCs as selectable and the server refuses the click.
//! - `addAttackId(AZTACAN_BOSS)` has no `onAttack`, so nothing listens.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::model::components::combat::Immobilized;
use crate::network::server_packets as sp;
use crate::world::World;

const AZTACAN_BOSS: i32 = 29228;
const TRAZENTA: i32 = 18970;
const INIS: i32 = 18968;
const KAZTAR: i32 = 18971;
const ARCHEON: i32 = 18969;
const DEFENSIVE_TOTEM: i32 = 18966;
const SIBEN: i32 = 34414;

const MIDWAY_GATE: (i32, i32, i32) = (16794, 218468, -14808);
const EASTERN_GATE: (i32, i32, i32) = (20077, 214846, -14888);
const WESTERN_GATE: (i32, i32, i32) = (13858, 215575, -14897);
const TELEPORT_FEE: i64 = 100_000;
const MINERAL_SHOP: i32 = 3441401;

const AZTACAN_ZONE: i32 = 2922800;
const BEFORE_MOBS: &str = "Before_Mobs";
const GUARDIAN_MOBS: &str = "boss_guardianmobs";
const BOSS_SPAWN: (i32, i32, i32, i32) = (16793, 215571, -15150, 50874);
/// `spawnAndConfigureTotem` calls: where, and the keeper whose name it wears.
const TOTEMS: [((i32, i32, i32, i32), i32); 4] = [
    ((15906, 216533, -15153, 56337), NS_TRAZENTA),
    ((17736, 216477, -15150, 41088), NS_INIS),
    ((17717, 214547, -15149, 23561), NS_KAZTAR),
    ((15835, 214668, -15153, 8696), NS_ARCHEON),
];

const COMBAT_DURATION_MS: u64 = 3_600_000;
const RESTORE_DELAY_MS: u64 = 20_000;
const SHOW_UI_DELAY_MS: u64 = 6_000;
const RAID_HOURS: [i64; 4] = [6, 12, 18, 0];
const HOUR_MS: i64 = 3_600_000;
const DAY_MS: i64 = 86_400_000;

/// `ExShowScreenMessage.TOP_CENTER`.
const TOP_CENTER: i32 = 2;

const NS_INIS: i32 = 1_805_133;
const NS_ARCHEON: i32 = 1_805_134;
const NS_TRAZENTA: i32 = 1_805_135;
const NS_KAZTAR: i32 = 1_805_136;
/// `WHO_DARES_TO_DISTURB_MY_RITUAL`.
const NS_WHO_DARES: i32 = 1_805_137;
/// `AZTACAN_S_RITUAL_IS_OVER`.
const NS_RITUAL_OVER: i32 = 1_805_139;
/// `TIME_TILL_THE_RITUAL_END`.
const NS_TIME_TILL_END: i32 = 1_805_140;
/// `INIS_SPIRIT_INIS_GUARDIAN_TOTEM_CAN_BE_DESTROYED`.
const NS_INIS_SPIRIT: i32 = 1_805_141;
/// `ARCHEON_S_SPIRIT_ARCHEON_S_GUARDIAN_TOTEM_CAN_BE_DESTROYED`.
const NS_ARCHEON_SPIRIT: i32 = 1_805_142;
/// `TRAZENTA_S_SPIRIT_TRAZENTA_S_GUARDIAN_TOTEM_CAN_BE_DESTROYED`.
const NS_TRAZENTA_SPIRIT: i32 = 1_805_143;
/// `KAZTAR_S_SPIRIT_KAZTAR_S_GUARDIAN_TOTEM_CAN_BE_DESTROYED`.
const NS_KAZTAR_SPIRIT: i32 = 1_805_144;
/// `AZTACAN_BEGINS_HIS_RITUAL`.
const NS_RITUAL_BEGINS: i32 = 1_805_146;

/// The script's statics and fields.
#[derive(Default)]
pub struct AztacanState {
    /// `_inProgress`.
    pub in_progress: bool,
    /// `_bossInstance`.
    pub boss: i32,
    /// `_totems`.
    pub totems: Vec<i32>,
    /// `_totemDefeatCount`.
    pub totem_defeat_count: i32,
    /// `_eventEndTime`.
    pub event_end_time: i64,
}

/// The next of the four ritual times, with the milliseconds of `now` (as
/// Java's `Calendar` keeps them); a time not after `now` is tomorrow's.
fn next_raid_at(now: i64) -> i64 {
    let day_start = now - now.rem_euclid(DAY_MS);
    RAID_HOURS
        .iter()
        .map(|hour| {
            let at = day_start + hour * HOUR_MS + now.rem_euclid(1000);
            if at <= now { at + DAY_MS } else { at }
        })
        .min()
        .unwrap_or(now + DAY_MS)
}

fn schedule_next(ctx: &mut QuestCtx) {
    let now = ctx.world.now_millis();
    ctx.add_timer("RAID", (next_raid_at(now) - now).max(0) as u64, 0, 0);
}

/// The keeper's name a totem wears and the banner its death sends.
fn keeper_strings(npc_id: i32) -> Option<(i32, i32)> {
    match npc_id {
        TRAZENTA => Some((NS_TRAZENTA, NS_TRAZENTA_SPIRIT)),
        INIS => Some((NS_INIS, NS_INIS_SPIRIT)),
        KAZTAR => Some((NS_KAZTAR, NS_KAZTAR_SPIRIT)),
        ARCHEON => Some((NS_ARCHEON, NS_ARCHEON_SPIRIT)),
        _ => None,
    }
}

fn players_inside(world: &World) -> Vec<i32> {
    crate::game_loop::space::zones::players_in_zone(world, AZTACAN_ZONE)
}

/// `broadcastScreenMessageToPlayers`: type 2 adds a longer, plain copy.
fn screen_message_to_zone(world: &mut World, message: i32, twice: bool) {
    for oid in players_inside(world) {
        let pkt =
            sp::ex_show_screen_message_npc_string_effect(message, TOP_CENTER, 6000, true, &[]);
        crate::game_loop::helpers::send_to_player(world, oid, pkt);
        if twice {
            let pkt =
                sp::ex_show_screen_message_npc_string_effect(message, TOP_CENTER, 8000, false, &[]);
            crate::game_loop::helpers::send_to_player(world, oid, pkt);
        }
    }
}

/// `AZTACAN_ZONE.broadcastPacket`.
fn to_zone(world: &mut World, pkt: &[u8]) {
    for oid in players_inside(world) {
        crate::game_loop::helpers::send_to_player(world, oid, pkt.to_vec());
    }
}

/// `setInvul(locked)`, `setImmobilized(locked)`, `setTargetable(!locked)`.
fn set_locked(world: &mut World, npc: i32, locked: bool) {
    crate::game_loop::helpers::update_admin_flags(world, npc, |f| {
        f.invul = locked;
        f.untargetable = locked;
    });
    if locked {
        world.objects.add_components(&npc, Immobilized);
    } else {
        world.objects.remove_component::<Immobilized>(&npc);
    }
}

/// `slowShowUI`.
fn show_ui(world: &mut World) {
    let inside = players_inside(world);
    if world.aztacan.in_progress {
        let remaining = world.aztacan.event_end_time - world.now_millis();
        let seconds = (remaining / 1000) as i32;
        for oid in inside {
            to_zone(
                world,
                &sp::ex_send_ui_event(oid, false, false, seconds, 0, NS_TIME_TILL_END),
            );
        }
    } else {
        for oid in inside {
            to_zone(
                world,
                &sp::ex_send_ui_event(oid, true, false, 0, 0, NS_TIME_TILL_END),
            );
            screen_message_to_zone(world, NS_RITUAL_OVER, false);
        }
    }
}

/// `startSpawnRelicGuards`: the keepers out, their respawn stopped.
fn spawn_guardians(world: &mut World) {
    use crate::game_loop::npc::spawn_scripts::{spawn_template_named, template_groups_named};
    spawn_template_named(world, GUARDIAN_MOBS);
    for key in template_groups_named(world, GUARDIAN_MOBS) {
        world.spawn_respawn_overrides.insert(key, (0, 0));
    }
}

/// `spawnMonsters` → `startBossSpawn`.
fn start_ritual(ctx: &mut QuestCtx) {
    use crate::game_loop::npc::spawn_scripts::despawn_template_named;
    ctx.world.aztacan.in_progress = true;
    despawn_template_named(ctx.world, BEFORE_MOBS);
    let Some(boss) = ctx.add_spawn(AZTACAN_BOSS, BOSS_SPAWN, false, 0, 0) else {
        return;
    };
    ctx.world.aztacan.boss = boss;
    set_locked(ctx.world, boss, true);
    spawn_guardians(ctx.world);
    ctx.world.aztacan.event_end_time = ctx.world.now_millis() + COMBAT_DURATION_MS as i64;
    ctx.add_timer("DESPAWN", COMBAT_DURATION_MS, 0, 0);
}

/// `despawnBoss`.
fn end_ritual(ctx: &mut QuestCtx) {
    ctx.world.aztacan.in_progress = false;
    for totem in std::mem::take(&mut ctx.world.aztacan.totems) {
        if !ctx.is_oid_dead(totem) {
            ctx.delete_npc_of(totem);
        }
    }
    show_ui(ctx.world);
    crate::game_loop::npc::spawn_scripts::despawn_template_named(ctx.world, GUARDIAN_MOBS);
    ctx.world.aztacan.event_end_time = 0;
    // `deleteBoss`.
    let boss = ctx.world.aztacan.boss;
    if boss != 0 {
        ctx.delete_npc_of(boss);
    }
    ctx.cancel_timer("DESPAWN", 0, 0);
    ctx.add_timer("RESTORE", RESTORE_DELAY_MS, 0, 0);
}

/// `spawnAndConfigureTotem`.
fn spawn_totem(ctx: &mut QuestCtx, at: (i32, i32, i32, i32), title_string: i32) {
    let Some(totem) = ctx.add_spawn(DEFENSIVE_TOTEM, at, false, 0, 0) else {
        return;
    };
    ctx.npc_set_display_effect(totem, 1);
    set_locked(ctx.world, totem, true);
    // `setRandomWalking(false)`.
    let random_animation =
        crate::game_loop::npc::npc_template(ctx.world, totem).is_some_and(|t| t.random_animation);
    ctx.world.objects.add_components(
        &totem,
        crate::game_loop::npc::spawn_scripts::SpawnActivity {
            random_walk: false,
            random_animation,
        },
    );
    if let Some(n) = ctx
        .world
        .objects
        .get_component_mut::<crate::model::npc::Npc>(&totem)
    {
        n.title_string = Some(title_string);
    }
    let name = crate::game_loop::npc::npc_name_or_empty(ctx.world, totem);
    ctx.set_npc_title(totem, name);
    ctx.npc_broadcast_info(totem);
    ctx.world.aztacan.totems.push(totem);
}

/// `updateTotemByStringId`: the first totem wearing the keeper's name.
fn unlock_totem(world: &mut World, title_string: i32) {
    let totem = world.aztacan.totems.iter().copied().find(|oid| {
        world
            .objects
            .get_component::<crate::model::npc::Npc>(oid)
            .is_some_and(|n| n.title_string == Some(title_string))
    });
    if let Some(totem) = totem {
        set_locked(world, totem, false);
    }
}

/// `teleportCheck`.
fn teleport_check(ctx: &mut QuestCtx, to: (i32, i32, i32)) {
    let (client_id, player) = (ctx.client_id, ctx.player);
    if !crate::game_loop::character::inventory::destroy_item_by_item_id(
        ctx.world,
        client_id,
        player,
        57,
        TELEPORT_FEE,
        true,
    ) {
        crate::game_loop::helpers::send_sm_bare_to_client(
            ctx.world,
            client_id,
            sp::sm_ids::NOT_ENOUGH_MONEY_TO_USE_THE_FUNCTION,
        );
        return;
    }
    crate::game_loop::combat::death::teleport_player(ctx.world, player, to.0, to.1, to.2);
}

pub struct AztacanArea;

impl QuestScript for AztacanArea {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "AztacanArea"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/AztacanTemple"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn kill_npcs(&self) -> &[i32] {
        &[
            TRAZENTA,
            INIS,
            KAZTAR,
            ARCHEON,
            AZTACAN_BOSS,
            DEFENSIVE_TOTEM,
        ]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[AZTACAN_BOSS]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[SIBEN]
    }
    fn enter_zone_ids(&self) -> &[i32] {
        &[AZTACAN_ZONE]
    }
    fn exit_zone_ids(&self) -> &[i32] {
        &[AZTACAN_ZONE]
    }
    fn handles_global_events(&self) -> bool {
        true
    }
    fn on_load(&self, ctx: &mut QuestCtx) {
        schedule_next(ctx);
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        match event {
            "RAID" => {
                start_ritual(ctx);
                schedule_next(ctx);
            }
            "DESPAWN" => end_ritual(ctx),
            // `restoreArea`.
            "RESTORE" => {
                crate::game_loop::npc::spawn_scripts::spawn_template_named(ctx.world, BEFORE_MOBS);
            }
            "SHOW_UI" => show_ui(ctx.world),
            _ => {}
        }
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if crate::game_loop::npc::npc_id_of(ctx.world, ctx.npc) != Some(SIBEN) {
            return None;
        }
        match event {
            "The_Midway_Gate" => teleport_check(ctx, MIDWAY_GATE),
            "The_Eastern_Gate" => teleport_check(ctx, EASTERN_GATE),
            "The_Western_Gate" => teleport_check(ctx, WESTERN_GATE),
            "Mineral_shop" => {
                let (client_id, player, npc) = (ctx.client_id, ctx.player, ctx.npc);
                crate::game_loop::commerce::shop::show_buy_window(
                    ctx.world,
                    client_id,
                    player,
                    npc,
                    MINERAL_SHOP,
                );
            }
            _ => {}
        }
        None
    }
    fn on_enter_zone(&self, ctx: &mut QuestCtx, _creature: i32, _zone_id: i32) {
        if ctx.player != 0 && ctx.world.aztacan.in_progress {
            show_ui(ctx.world);
        }
    }
    fn on_exit_zone(&self, ctx: &mut QuestCtx, _creature: i32, _zone_id: i32) {
        if ctx.player == 0 {
            return;
        }
        let player = ctx.player;
        let pkt = sp::ex_send_ui_event(player, true, false, 0, 0, NS_TIME_TILL_END);
        crate::game_loop::helpers::send_to_player(ctx.world, player, pkt);
    }
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        screen_message_to_zone(ctx.world, NS_RITUAL_BEGINS, false);
        for (at, title_string) in TOTEMS {
            spawn_totem(ctx, at, title_string);
        }
        ctx.add_timer("SHOW_UI", SHOW_UI_DELAY_MS, 0, 0);
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        match ctx.npc_id {
            TRAZENTA | INIS | KAZTAR | ARCHEON => {
                // `handleTotemKill`; the keeper's respawn is already stopped.
                let Some((title_string, banner)) = keeper_strings(ctx.npc_id) else {
                    return;
                };
                screen_message_to_zone(ctx.world, banner, false);
                unlock_totem(ctx.world, title_string);
            }
            DEFENSIVE_TOTEM => {
                ctx.world.aztacan.totem_defeat_count += 1;
                if ctx.world.aztacan.totem_defeat_count == 4 {
                    ctx.world.aztacan.totem_defeat_count = 0;
                    let boss = ctx.world.aztacan.boss;
                    set_locked(ctx.world, boss, false);
                    screen_message_to_zone(ctx.world, NS_WHO_DARES, true);
                }
            }
            AZTACAN_BOSS => end_ritual(ctx),
            _ => {}
        }
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(ctx.get_htm("34414.htm"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_ritual_is_the_next_quarter_day() {
        let day = 20 * DAY_MS;
        assert_eq!(next_raid_at(day + 5 * HOUR_MS), day + 6 * HOUR_MS);
        // Exactly on a slot: that slot is taken as passed.
        assert_eq!(next_raid_at(day + 6 * HOUR_MS), day + 12 * HOUR_MS);
        assert_eq!(next_raid_at(day + 19 * HOUR_MS + 7), day + DAY_MS + 7);
    }
}
