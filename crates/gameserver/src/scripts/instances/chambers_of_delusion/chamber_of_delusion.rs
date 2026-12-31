//! The Chambers of Delusion (instance templates 127–132) — port of
//! `dist/game/data/scripts/instances/ChambersOfDelusion/ChamberOfDelusion.java`:
//! a party is thrown from room to room every eight to ten minutes until it
//! comes to Aenkinel's. Four small chambers, where he returns, and two big
//! ones, the Square and the Tower, where he is the end.
//!
//! F247: no button of any page worked: each names its own chamber's script
//! (`ChamberOfDelusionEast` and so on) and Java has the one `ChamberOfDelusion`,
//! so there are six here. Behind the buttons, "another room" and "outside"
//! turned away whoever *was* in a party and led it, and failed for the rest.
//! The chest that went wrong called the others to blow up and did nothing
//! itself. Every death of Aenkinel put four more chests on top of those left
//! from the last.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::instances;
use commons::number::ToNumber;
use network::server_packets::earthquake;

/// One of the six.
pub struct ChamberOfDelusion {
    name: &'static str,
    /// The Guardian of the Seal who lets in.
    guardian: [i32; 1],
    template: [i32; 1],
    aenkinel: [i32; 1],
    chest: [i32; 1],
    /// The Delusion Managers of its rooms.
    managers: &'static [i32],
}

pub const EAST: ChamberOfDelusion = ChamberOfDelusion {
    name: "ChamberOfDelusionEast",
    guardian: [32658],
    template: [127],
    aenkinel: [25690],
    chest: [18838],
    managers: &[32664, 32665, 32666, 32667, 32668],
};
pub const WEST: ChamberOfDelusion = ChamberOfDelusion {
    name: "ChamberOfDelusionWest",
    guardian: [32659],
    template: [128],
    aenkinel: [25691],
    chest: [18838],
    managers: &[32669, 32670, 32671, 32672, 32673],
};
pub const SOUTH: ChamberOfDelusion = ChamberOfDelusion {
    name: "ChamberOfDelusionSouth",
    guardian: [32660],
    template: [129],
    aenkinel: [25692],
    chest: [18838],
    managers: &[32674, 32675, 32676, 32677, 32678],
};
pub const NORTH: ChamberOfDelusion = ChamberOfDelusion {
    name: "ChamberOfDelusionNorth",
    guardian: [32661],
    template: [130],
    aenkinel: [25693],
    chest: [18838],
    managers: &[32679, 32680, 32681, 32682, 32683],
};
pub const SQUARE: ChamberOfDelusion = ChamberOfDelusion {
    name: "ChamberOfDelusionSquare",
    guardian: [32662],
    template: [131],
    aenkinel: [25694],
    chest: [18820],
    managers: &[
        32684, 32685, 32686, 32687, 32688, 32689, 32690, 32691, 32692,
    ],
};
pub const TOWER: ChamberOfDelusion = ChamberOfDelusion {
    name: "ChamberOfDelusionTower",
    guardian: [32663],
    template: [132],
    aenkinel: [25695],
    chest: [18823],
    managers: &[
        32693, 32694, 32695, 32696, 32697, 32698, 32699, 32700, 32701,
    ],
};

/// What a good chest may hold: item, count, chance in a hundred.
const CHEST: [(i32, i64, i32); 4] = [
    (4042, 3, 33), // Enria
    (4044, 4, 50), // Thons
    (4043, 4, 50), // Asofe
    (9628, 2, 16), // Leonard
];
/// The leader's one free change of room.
const DELUSION_MARK: i32 = 15311;

const SUCCESS_SKILL: (i32, i32) = (5758, 1);
const FAIL_SKILL: (i32, i32) = (5376, 4);

const ROOM_CHANGE_INTERVAL: i32 = 480;
const ROOM_CHANGE_RANDOM_TIME: i32 = 120;
/// The ground shakes so long before the change.
const QUAKE_MS: i64 = 5000;

const TWENTY_MINUTES_ARE_ADDED: i32 = 1_800_881;

/// The room, counted from 1 so that 0 is none yet.
const ROOM: &str = "currentRoom";

impl ChamberOfDelusion {
    fn rooms(&self, ctx: &QuestCtx) -> Vec<(i32, i32, i32, i32)> {
        let template = ctx.world.data.instance_templates.get(self.template[0]);
        template.map_or(Vec::new(), |t| t.enter_locations.clone())
    }

    fn is_big(ctx: &QuestCtx, world: i32) -> bool {
        ctx.instance_template_str(world, "isBigRoom").as_deref() == Some("true")
    }

    /// The manager of the raid room: the chamber's clock hangs on them.
    fn keeper(ctx: &QuestCtx, world: i32) -> Option<i32> {
        let id = ctx.instance_template_int(world, "raidGatekeeper");
        ctx.instance_npc(world, id)
    }

    /// `teleportPlayerIn`: to the party's room.
    fn bring(&self, ctx: &mut QuestCtx, world: i32, player: i32) {
        let room = ctx.instance_param(world, ROOM) - 1;
        let rooms = self.rooms(ctx);
        if let Some(&(x, y, z, heading)) = usize::try_from(room).ok().and_then(|r| rooms.get(r)) {
            crate::game_loop::combat::death::teleport_player_headed(
                ctx.world, player, x, y, z, heading,
            );
        }
    }

    /// `changeRoom`, without the players' move: whether there is one.
    fn pick_room(&self, ctx: &mut QuestCtx, world: i32) -> bool {
        let last = self.rooms(ctx).len().to_i32() - 1;
        // Java's start, too, is "another than the first".
        let now = (ctx.instance_param(world, ROOM) - 1).max(0).to_i32();
        let big = Self::is_big(ctx, world);
        let next = if big && now == last {
            return false;
        } else if if big {
            ctx.instance_remaining_ms(world) < 600_000
        } else {
            now != last && ctx.roll(100) < 10
        } {
            last
        } else {
            loop {
                let room = ctx.roll(last);
                if room != now {
                    break room;
                }
            }
        };
        ctx.set_instance_param(world, ROOM, i64::from(next) + 1);
        if big && next == last {
            let minutes = (ctx.instance_remaining_ms(world) + 1_200_000) / 60_000;
            instances::set_duration(ctx.world, world, minutes.to_i32());
            if let Some(keeper) = Self::keeper(ctx, world) {
                ctx.npc_say_of(keeper, TWENTY_MINUTES_ARE_ADDED);
            }
        } else {
            let seconds = ROOM_CHANGE_INTERVAL + ctx.roll(ROOM_CHANGE_RANDOM_TIME);
            Self::schedule_change(ctx, world, i64::from(seconds) * 1000);
        }
        true
    }

    fn change_room(&self, ctx: &mut QuestCtx, world: i32) {
        if self.pick_room(ctx, world) {
            for player in ctx.instance_players(world) {
                self.bring(ctx, world, player);
            }
        }
    }

    /// `scheduleRoomChange`, in place of one that is under way.
    fn schedule_change(ctx: &mut QuestCtx, world: i32, ms: i64) {
        let Some(keeper) = Self::keeper(ctx, world) else {
            return;
        };
        ctx.cancel_timer("QUAKE", keeper, 0);
        ctx.cancel_timer("CHANGE_ROOM", keeper, 0);
        if ctx.instance_remaining_ms(world) > ms {
            ctx.add_timer("QUAKE", (ms - QUAKE_MS).to_u64(), keeper, 0);
        }
    }

    /// `banishTask`: whoever has left their party ends it for all.
    fn banish(ctx: &mut QuestCtx, world: i32) {
        if ctx.instance_remaining_ms(world) < 60_000 {
            return;
        }
        let allowed = ctx.world.instances.get(world).map(|i| i.allowed.clone());
        let alone = allowed.into_iter().flatten().any(|p| {
            crate::game_loop::helpers::client_for_player(ctx.world, p).is_some()
                && crate::game_loop::party::command_channel::party_id_of(ctx.world, p).is_none()
        });
        if alone {
            ctx.finish_instance(world, 0);
        } else {
            let keeper = ctx.npc;
            ctx.add_timer("BANISH", 60_000, keeper, 0);
        }
    }
}

impl QuestScript for ChamberOfDelusion {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        self.name
    }
    fn html_dir(&self) -> &'static str {
        "instances/ChambersOfDelusion"
    }
    fn start_npcs(&self) -> &[i32] {
        &self.guardian
    }
    fn talk_npcs(&self) -> &[i32] {
        &self.guardian
    }
    fn kill_npcs(&self) -> &[i32] {
        &self.aenkinel
    }
    fn attack_npcs(&self) -> &[i32] {
        &self.chest
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &self.chest
    }
    fn instance_templates(&self) -> &[i32] {
        &self.template
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.enter_instance(self.template[0]);
        None
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32, first_enter: bool) {
        if ctx.instance_param(instance_id, ROOM) == 0 {
            // `onInstanceCreated`.
            self.pick_room(ctx, instance_id);
            if let Some(keeper) = Self::keeper(ctx, instance_id) {
                ctx.add_timer("BANISH", 60_000, keeper, 0);
            }
        }
        let player = ctx.player;
        self.bring(ctx, instance_id, player);
        if first_enter {
            ctx.take_items(DELUSION_MARK, -1);
            if ctx.leads_party() {
                ctx.give_items(DELUSION_MARK, 1);
            }
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let world = ctx.npc_instance();
        if !self.managers.contains(&ctx.npc_id) || ctx.instance_template(world) != self.template[0]
        {
            return None;
        }
        let page = match event {
            "next_room" | "go_out" if !ctx.is_in_party() => "no_party.html",
            "next_room" | "go_out" if !ctx.leads_party() => "no_leader.html",
            "next_room" if ctx.quest_items_count(DELUSION_MARK) == 0 => "no_item.html",
            "next_room" => {
                ctx.take_items(DELUSION_MARK, 1);
                self.change_room(ctx, world);
                return None;
            }
            "go_out" => {
                ctx.finish_instance(world, 0);
                return None;
            }
            "look_party" => {
                let player = ctx.player;
                let allowed = ctx.world.instances.allowed_instance_of(player) == Some(world);
                if ctx.is_in_party() && allowed {
                    self.bring(ctx, world, player);
                }
                return None;
            }
            _ => return None,
        };
        Some(page.to_string())
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let (keeper, world) = (ctx.npc, ctx.npc_instance());
        match event {
            "BANISH" => Self::banish(ctx, world),
            "QUAKE" => {
                for player in ctx.instance_players(world) {
                    if let Some((x, y, z)) =
                        crate::game_loop::space::position::pos_of(ctx.world, player)
                    {
                        let quake = earthquake(x, y, z, 20, 10);
                        crate::game_loop::helpers::send_to_player(ctx.world, player, quake);
                    }
                }
                ctx.add_timer("CHANGE_ROOM", QUAKE_MS as u64, keeper, 0);
            }
            "CHANGE_ROOM" => self.change_room(ctx, world),
            _ => {}
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let (chest, world) = (ctx.npc, ctx.npc_instance());
        if ctx.instance_template(world) != self.template[0]
            || ctx.npc_script_value() != 0
            || ctx.npc_hp_ratio() >= 0.1
        {
            return;
        }
        let lucky = ctx.roll(100) < 25;
        if lucky {
            for (item, count, chance) in CHEST {
                if ctx.roll(100) < chance {
                    ctx.drop_item_from_npc(item, count);
                }
            }
        }
        // `SCE_LUCKY` or `SCE_DREAM_FIRE_IN_THE_HOLE`: `broadcastEvent(…,
        // 2000, null)` to the chests within 2000, and this one.
        let skill = if lucky { SUCCESS_SKILL } else { FAIL_SKILL };
        ctx.set_npc_script_value(1);
        let near = ctx.visible_npcs(chest, Some(2000));
        let called: Vec<i32> = ctx
            .instance_alive_npcs(world, self.chest[0])
            .into_iter()
            .filter(|&other| other == chest || near.contains(&other))
            .collect();
        for other in called {
            ctx.set_npc_script_value_of(other, 1);
            ctx.npc_do_cast(other, chest, skill);
        }
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, skill_id: i32) {
        let chest = ctx.npc;
        if ctx.instance_template(ctx.npc_instance()) == self.template[0]
            && !ctx.is_oid_dead(chest)
            && (skill_id == SUCCESS_SKILL.0 || skill_id == FAIL_SKILL.0)
        {
            ctx.npc_do_die(chest, 0);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != self.template[0] {
            return;
        }
        if Self::is_big(ctx, world) {
            ctx.instance_set_reenter_time(world);
            let minutes = ctx.world.cfg.general.instance_finish_time_min;
            if ctx.instance_remaining_ms(world) > i64::from(minutes) * 60_000 {
                ctx.finish_instance(world, minutes);
            }
        } else {
            Self::schedule_change(ctx, world, 60_000);
        }
        ctx.despawn_instance_group(world, "boxes");
        ctx.spawn_instance_group(world, "boxes");
    }
}
