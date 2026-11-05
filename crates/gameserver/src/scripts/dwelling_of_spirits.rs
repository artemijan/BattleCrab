//! `instances/DwellingOfSpirits`: the four Spirit Kings' dwelling
//! (template 214).
//!
//! - Npc 34258's page sends a party or command channel in, a GM alone, or a
//!   lone player.
//! - The first talk to the Seal Stone sets the dwelling to 30 minutes, shows
//!   everyone the "Time left" window, takes the stone away and brings the
//!   spirits and the Ruips.
//! - Each Ruip or fairy killed has a 41% chance to open one of the four
//!   dimensional doors at random, if still shut: its king (Petram, Ignis,
//!   Nebula or Procella) comes and the door's event triggers light up. Only
//!   one door is open beyond the kings already killed.
//! - Walking into an open door's zone from the central hall takes a player
//!   to its king. A king's death opens its way back (a portal and the return
//!   zone).
//! - The fourth king's death brings Animael, who finishes the dungeon and
//!   sends a player out, and takes the spirits and Ruips away.
//!
//! # Java quirks kept
//!
//! - Players too far from the NPC are only warned ("go closer to Parme")
//!   and still go in.
//! - The kill roll is `Rnd.get(100) <= 40`, 41 in 100.
//! - "Inside the residence" is one flag for the whole dwelling: anyone
//!   stepping into the central hall sets it, and anyone taken through a door
//!   clears it. So a door takes a player only while the flag is set, and a
//!   return zone works only while it is clear.
//! - The door's line goes to the killer alone, and the stone's line to the
//!   talker alone. The window everyone gets carries the talker's object id.
//! - A Seal Stone talk shows no page (the handler returns nothing).
//! - `TELEPORT` finishes the dungeon for everyone, then sends the player to
//!   Java's `TOWN`, which for a player still inside is the dwelling's exit:
//!   back where they entered.
//! - The kings' attack, Nebula's spawn and Animael's sight are registered
//!   with nothing behind them.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const PORTAL_OPEN_CHANCE: i32 = 40;

const RUIP: i32 = 22273;
const FAIRY_C1: i32 = 22271;
const FAIRY_C2: i32 = 22272;
const SEALSTONE: i32 = 34178;
const ANIMAEL: i32 = 34176;
const PORTAL_EVENT_FIRE: i32 = 15969;
const PORTAL_EVENT_WATER: i32 = 15970;
const PORTAL_EVENT_EARTH: i32 = 15972;
const PORTAL_EVENT_WIND: i32 = 15971;
/// The NPC whose page offers the entry (`html/default/34258-1.htm`).
const ENTRANCE_NPC: i32 = 34258;

const KING_PROCELLA: i32 = 29107;
const KING_PETRAM: i32 = 29108;
const KING_IGNIS: i32 = 29105;
const KING_NEBULA: i32 = 29106;

/// Per door (0 earth, 1 fire, 2 water, 3 wind): its two event triggers,
/// its king, where the king comes, its line, the zones in and back, where
/// the zone in takes a player and where the way back does.
struct Door {
    triggers: (i32, i32),
    king: i32,
    king_at: (i32, i32, i32, i32),
    line: i32,
    enter_zone: i32,
    return_zone: i32,
    to_king: (i32, i32, i32),
    back: (i32, i32, i32),
    exit_portal: i32,
    exit_portal_at: (i32, i32, i32),
}

const DOORS: [Door; 4] = [
    Door {
        triggers: (16156660, 16156662),
        king: KING_PETRAM,
        king_at: (222063, 191514, -15486, 50142),
        line: 1804075,
        enter_zone: 202202,
        return_zone: 202206,
        to_king: (222081, 190538, -15485),
        back: (-114321, -77262, -11445),
        exit_portal: PORTAL_EVENT_EARTH,
        exit_portal_at: (222065, 192767, -15488),
    },
    Door {
        triggers: (16155550, 16155552),
        king: KING_IGNIS,
        king_at: (202350, 169121, -15484, 48103),
        line: 1804072,
        enter_zone: 202201,
        return_zone: 202205,
        to_king: (202374, 168153, -15485),
        back: (-114322, -77262, -11445),
        exit_portal: PORTAL_EVENT_FIRE,
        exit_portal_at: (202349, 170533, -15488),
    },
    Door {
        triggers: (16157770, 16157772),
        king: KING_NEBULA,
        king_at: (222127, 169057, -15486, 48730),
        line: 1804073,
        enter_zone: 202203,
        return_zone: 202207,
        to_king: (222149, 168087, -15485),
        back: (-114323, -77262, -11445),
        exit_portal: PORTAL_EVENT_WATER,
        exit_portal_at: (222127, 170488, -15488),
    },
    Door {
        triggers: (16158880, 16158882),
        king: KING_PROCELLA,
        king_at: (212862, 179828, -15489, 48103),
        line: 1804074,
        enter_zone: 202204,
        return_zone: 202208,
        to_king: (212884, 178847, -15485),
        back: (-114324, -77262, -11445),
        exit_portal: PORTAL_EVENT_WIND,
        exit_portal_at: (212863, 181090, -15487),
    },
];

/// `NpcStringId.SEAL_STONE_DISAPPEARS_AFTER_RESONATING_WITH_THE_STATUE`.
const SEAL_STONE_LINE: i32 = 1804077;
/// `NpcStringId.TIME_LEFT`.
const TIME_LEFT: i32 = 1811302;
/// `ExShowScreenMessage.TOP_CENTER`.
const TOP_CENTER: i32 = 2;

const DWELLING_CENTRAL: i32 = 21400000;
const ZONES: [i32; 9] = [
    DWELLING_CENTRAL,
    202201,
    202205,
    202202,
    202206,
    202203,
    202207,
    202204,
    202208,
];

const TEMPLATE_ID: i32 = 214;

fn door_of_king(king: i32) -> Option<usize> {
    DOORS.iter().position(|d| d.king == king)
}

fn door_of_zone(zone_id: i32) -> Option<usize> {
    DOORS
        .iter()
        .position(|d| d.enter_zone == zone_id || d.return_zone == zone_id)
}

fn trigger(ctx: &QuestCtx, instance: i32, id: i32) {
    crate::game_loop::space::instances::broadcast_to_instance(
        ctx.world,
        instance,
        &crate::network::enter_world::event_trigger(id, true),
    );
}

fn time_left(player: i32, seconds: i32) -> Vec<u8> {
    crate::network::server_packets::ex_send_ui_event(player, false, false, seconds, 0, TIME_LEFT)
}

fn remaining_seconds(ctx: &QuestCtx, instance: i32) -> i32 {
    (crate::game_loop::space::instances::remaining_ms(ctx.world, instance) / 1000) as i32
}

/// `ENTER`.
fn enter(ctx: &mut QuestCtx) {
    let (player, npc) = (ctx.player, ctx.npc);
    if let Some(party_members) = ctx.party_members() {
        let members = ctx.command_channel().map_or(party_members, |(_, cc)| cc);
        for member in members {
            if !crate::geo::distance::inside_radius_3d(ctx.world, member, npc, 1000.0) {
                let name =
                    crate::game_loop::helpers::player_name(ctx.world, member).unwrap_or_default();
                crate::game_loop::helpers::send_message_to_player(
                    ctx.world,
                    player,
                    &format!("Player {name} must go closer to Parme."),
                );
            }
            ctx.enter_instance_of(member, TEMPLATE_ID);
        }
    } else if crate::game_loop::helpers::is_gm(ctx.world, player) {
        ctx.enter_instance_of(player, TEMPLATE_ID);
        crate::game_loop::helpers::send_message_to_player(
            ctx.world,
            player,
            "SYS: You have entered as GM/Admin to Dwelling.",
        );
    } else {
        if !crate::geo::distance::inside_radius_3d(ctx.world, player, npc, 1000.0) {
            crate::game_loop::helpers::send_message_to_player(
                ctx.world,
                player,
                "You must go closer to Parme.",
            );
        }
        ctx.enter_instance_of(player, TEMPLATE_ID);
    }
}

/// `openPortal`.
fn open_portal(ctx: &mut QuestCtx, door: usize, instance: i32) {
    let d = &DOORS[door];
    ctx.send_screen_message_npc_string(d.line, TOP_CENTER, 8000);
    ctx.add_spawn(d.king, d.king_at, false, 0, instance);
    ctx.set_instance_param(instance, &format!("TRIGGER_1_{door}"), d.triggers.0 as i64);
    ctx.set_instance_param(instance, &format!("TRIGGER_2_{door}"), d.triggers.1 as i64);
    trigger(ctx, instance, d.triggers.0);
    trigger(ctx, instance, d.triggers.1);
}

/// `spawnExitPortal` and `checkGeneralResidenceStages`.
fn king_killed(ctx: &mut QuestCtx, door: usize, instance: i32) {
    let d = &DOORS[door];
    ctx.set_instance_param(instance, &format!("portalExit{door}"), 1);
    if let Some(portal) = ctx.add_spawn(
        d.exit_portal,
        (
            d.exit_portal_at.0,
            d.exit_portal_at.1,
            d.exit_portal_at.2,
            0,
        ),
        false,
        0,
        instance,
    ) {
        ctx.npc_set_display_effect(portal, 1);
    }
    let key = format!("bossOfPortal_{door}_defeat_count");
    let count = ctx.instance_param(instance, &key);
    ctx.set_instance_param(instance, &key, count + 1);
    let total: i64 = (0..DOORS.len())
        .map(|i| ctx.instance_param(instance, &format!("bossOfPortal_{i}_defeat_count")))
        .sum();
    ctx.set_instance_param(instance, "totalBossDefeatCount", total);
    if total >= 4 {
        ctx.spawn_instance_group(instance, "animael");
        ctx.despawn_instance_group(instance, "ruipwave_1");
        ctx.despawn_instance_group(instance, "NormalMobs");
    }
}

/// `instances/DwellingOfSpirits/DwellingOfSpirits`.
pub struct DwellingOfSpirits;

impl QuestScript for DwellingOfSpirits {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "DwellingOfSpirits"
    }
    fn html_dir(&self) -> &'static str {
        "instances/DwellingOfSpirits"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SEALSTONE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ANIMAEL]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[ANIMAEL, SEALSTONE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[
            KING_PETRAM,
            KING_NEBULA,
            KING_PROCELLA,
            KING_IGNIS,
            FAIRY_C1,
            FAIRY_C2,
            RUIP,
        ]
    }
    fn enter_zone_ids(&self) -> &[i32] {
        &ZONES
    }
    fn instance_template_ids(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "ENTER" if ctx.npc_id == ENTRANCE_NPC => enter(ctx),
            "TELEPORT" if ctx.npc_id == ANIMAEL => {
                let instance = ctx.player_instance();
                if instance != 0 {
                    let delay = ctx.world.cfg.general.instance_finish_time_min;
                    ctx.finish_instance(instance, delay);
                    crate::game_loop::space::instances::exit(ctx.world, ctx.player);
                }
            }
            _ => {}
        }
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.npc_id == ANIMAEL {
            return Some("34176.htm".to_string());
        }
        let instance = ctx.player_instance();
        if instance == 0 || ctx.instance_param(instance, "PlayerEnter") != 0 {
            return None;
        }
        ctx.set_instance_param(instance, "PlayerEnter", 1);
        crate::game_loop::space::instances::set_duration(ctx.world, instance, 30);
        // `startEvent`.
        ctx.set_instance_param(instance, "Running", 1);
        let player = ctx.player;
        let seconds = remaining_seconds(ctx, instance);
        crate::game_loop::space::instances::broadcast_to_instance(
            ctx.world,
            instance,
            &time_left(player, seconds),
        );
        ctx.send_screen_message_npc_string(SEAL_STONE_LINE, TOP_CENTER, 8000);
        ctx.spawn_instance_group(instance, "ruipwave_1");
        ctx.spawn_instance_group(instance, "NormalMobs");
        ctx.despawn_instance_group(instance, "sealstone");
        None
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let instance = ctx.npc_instance();
        if instance == 0 {
            return;
        }
        let total = ctx.instance_param(instance, "totalBossDefeatCount");
        match ctx.npc_id {
            RUIP | FAIRY_C1 | FAIRY_C2 => {
                if ctx.world.roll(100) <= PORTAL_OPEN_CHANCE {
                    let door = ctx.world.roll(4) as usize;
                    let opened = format!("portal{door}Opened");
                    if ctx.instance_param(instance, &opened) == 0 {
                        let status = ctx.instance_status(instance);
                        if status as i64 > total {
                            return;
                        }
                        ctx.set_instance_status(instance, status + 1);
                        // Java's `openPortal` throws without a killer, before
                        // the door is marked open.
                        if ctx.player == 0 {
                            return;
                        }
                        open_portal(ctx, door, instance);
                        ctx.set_instance_param(instance, &opened, 1);
                    }
                }
            }
            king => {
                if let Some(door) = door_of_king(king) {
                    king_killed(ctx, door, instance);
                }
            }
        }
    }

    fn on_enter_zone(&self, ctx: &mut QuestCtx, _creature: i32, zone_id: i32) {
        let player = ctx.player;
        if player == 0 {
            return;
        }
        let instance = ctx.player_instance();
        if instance == 0 {
            return;
        }
        if zone_id == DWELLING_CENTRAL {
            ctx.set_instance_param(instance, "InsideResidence", 1);
            // `handleCentralZone`: every opened door's triggers again.
            for door in 0..DOORS.len() {
                let t1 = ctx.instance_param(instance, &format!("TRIGGER_1_{door}"));
                let t2 = ctx.instance_param(instance, &format!("TRIGGER_2_{door}"));
                if t1 != 0 && t2 != 0 {
                    trigger(ctx, instance, t1 as i32);
                    trigger(ctx, instance, t2 as i32);
                }
            }
        }
        let Some(door) = door_of_zone(zone_id) else {
            return;
        };
        let opened = ctx.instance_param(instance, &format!("portal{door}Opened")) != 0;
        let exit_opened = ctx.instance_param(instance, &format!("portalExit{door}")) != 0;
        let inside = ctx.instance_param(instance, "InsideResidence") != 0;
        if opened && inside {
            let (x, y, z) = DOORS[door].to_king;
            crate::game_loop::combat::death::teleport_player(ctx.world, player, x, y, z);
            ctx.set_instance_param(instance, "InsideResidence", 0);
        }
        if exit_opened && !inside {
            let (x, y, z) = DOORS[door].back;
            crate::game_loop::combat::death::teleport_player(ctx.world, player, x, y, z);
        }
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32) {
        if crate::game_loop::space::instances::remaining_ms(ctx.world, instance_id) > 0
            && ctx.instance_param(instance_id, "Running") != 0
        {
            let player = ctx.player;
            let seconds = remaining_seconds(ctx, instance_id);
            crate::game_loop::helpers::send_to_player(
                ctx.world,
                player,
                time_left(player, seconds),
            );
        }
    }

    fn on_instance_leave(&self, ctx: &mut QuestCtx, _instance_id: i32) {
        ctx.send_ui_event(false, false, 0, 0, TIME_LEFT);
    }
}
