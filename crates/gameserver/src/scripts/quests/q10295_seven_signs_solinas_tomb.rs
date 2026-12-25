//! Seven Signs, Solina's Tomb (10295) — port of
//! `dist/game/data/scripts/quests/Q10295_SevenSignsSolinasTomb/`: after
//! 10294, from 81, Eris sends the player into the tomb of the monastery
//! ([`crate::scripts::instances::ssq_monastery_of_silence`]): four relics open the walls and
//! take the barriers off four guardians, then a trap full of the restless
//! guards Solina herself.
//!
//! F176 on the start button. F210: a guardian's barrier fell without its
//! relic; the trap could be sprung over and over, and once it was beaten the
//! tomb still said it was full; Eris never offered the way past the dead
//! guardians; and Solina's fourth page set the quest back to cond 2. A
//! player refused by Eris was shown nothing. The tomb's progress starts
//! over with a new monastery ([`enter_new_tomb`]). Round 9: an altar's relic
//! comes with Java's item sound, and its page only when the relic is given;
//! Solina's step buttons work only at Solina.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::instances::ssq_library_of_sages::both_to;
use crate::scripts::instances::ssq_monastery_of_silence::{
    ELCADIA, ERIS, monastery_of, set_barrier,
};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10295_SevenSignsSolinasTomb";

const TELEPORT_DEVICE: i32 = 32837;
const TELEPORT_DEVICE_2: i32 = 32842;
const TOMB: i32 = 32843;
const SOLINAS_EVIL_THOUGHTS: i32 = 32793;
const TRAINEE_OF_REST: i32 = 27403;
const SUPPLICANT_OF_REST: i32 = 27404;
const MIN_LEVEL: i32 = 81;

pub struct Relic {
    item: i32,
    altar: i32,
    /// Takes the relic and the barrier off the guardian.
    device: i32,
    pub guardian: i32,
    altar_event: &'static str,
    device_event: &'static str,
}

pub const RELICS: [Relic; 4] = [
    Relic {
        item: 17231,
        altar: 32857,
        device: 32841,
        guardian: 18952,
        altar_event: "32857-02.html",
        device_event: "enable_staff_guardian",
    },
    Relic {
        item: 17230,
        altar: 32858,
        device: 32840,
        guardian: 18953,
        altar_event: "32858-02.html",
        device_event: "enable_sword_guardian",
    },
    Relic {
        item: 17229,
        altar: 32860,
        device: 32839,
        guardian: 18954,
        altar_event: "32860-02.html",
        device_event: "enable_shield_guardian",
    },
    Relic {
        item: 17228,
        altar: 32859,
        device: 32838,
        guardian: 18955,
        altar_event: "32859-02.html",
        device_event: "enable_scroll_guardian",
    },
];

const START_LOC: (i32, i32, i32) = (45545, -249423, -6760);
const BACK_LOC: (i32, i32, i32) = (120727, -86868, -3392);
const ROOM_LOC: (i32, i32, i32) = (56078, -252944, -6768);
const ROOM_2_LOC: (i32, i32, i32) = (55955, -250394, -6760);

/// The glow of the teleport device and of the four altars.
const EMITTERS: [i32; 5] = [21100100, 21100200, 21100202, 21100204, 21100206];
const WALLS: [i32; 4] = [21100001, 21100006, 21100010, 21100014];
const TELEPORTER_WALL: i32 = 21100018;
const TRAP_DOORS: [i32; 4] = [21100101, 21100102, 21100103, 21100104];
const TRAP: &str = "solina_trap";

/// `Movie.SSQ2_SOLINA_TOMB_OPENING` and `SSQ2_SOLINA_TOMB_CLOSING`.
const TOMB_OPENING: i32 = 26;
const TOMB_CLOSING: i32 = 27;

/// 2 once the guardians are dead, 3 once the trap is beaten.
const PROGRESS: &str = "progress";
const GUARDIAN_KILLS: &str = "guardianKills";

pub struct Q10295SevenSignsSolinasTomb;

/// The player stands in a monastery made anew, its four guardians alive and
/// its walls shut: what they had of the old one's relics goes with it.
pub fn enter_new_tomb(ctx: &mut QuestCtx) {
    if !ctx.is_started() {
        return;
    }
    ctx.unset(GUARDIAN_KILLS);
    for relic in &RELICS {
        ctx.take_items(relic.item, -1);
    }
}

fn trap_alive(ctx: &QuestCtx, world: i32) -> usize {
    ctx.instance_alive_npcs(world, TRAINEE_OF_REST).len()
        + ctx.instance_alive_npcs(world, SUPPLICANT_OF_REST).len()
}

impl QuestScript for Q10295SevenSignsSolinasTomb {
    fn id(&self) -> i32 {
        10295
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10295_SevenSignsSolinasTomb"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ERIS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[
            ERIS,
            TOMB,
            TELEPORT_DEVICE,
            TELEPORT_DEVICE_2,
            32857,
            32858,
            32859,
            32860,
            32838,
            32839,
            32840,
            32841,
            SOLINAS_EVIL_THOUGHTS,
        ]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[
            TOMB,
            TELEPORT_DEVICE,
            TELEPORT_DEVICE_2,
            32857,
            32858,
            32859,
            32860,
            32838,
            32839,
            32840,
            32841,
        ]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[
            18952,
            18953,
            18954,
            18955,
            TRAINEE_OF_REST,
            SUPPLICANT_OF_REST,
        ]
    }
    fn quest_items(&self) -> &[i32] {
        &[17228, 17229, 17230, 17231]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed(
                crate::scripts::quests::q10294_seven_signs_to_the_monastery::QUEST_NAME,
            ))
        .then(|| ctx.no_quest_html())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32792-02.htm" | "32792-04.html" | "32792-05.html" | "32792-06.html"
            | "32837-03.html" | "32793-02.html" | "32793-03.html" | "32793-05.html"
            | "32793-06.html" | "32793-07.html" => return Some(event.to_string()),
            "32792-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                return Some(event.to_string());
            }
            _ => {}
        }
        let world = monastery_of(ctx)?;
        if !ctx.is_started() {
            return None;
        }
        let (player, progress) = (ctx.player, ctx.get_int(PROGRESS));
        match event {
            "intro_movie" => {
                both_to(ctx, world, ELCADIA, START_LOC);
                if ctx.is_cond(1) {
                    for emitter in EMITTERS {
                        ctx.instance_event_trigger(world, emitter, true);
                    }
                    ctx.play_movie(player, TOMB_OPENING);
                }
                return None;
            }
            "teleport_back" => {
                both_to(ctx, world, ELCADIA, BACK_LOC);
                return None;
            }
            "teleport_to_room" => {
                if progress == 2 {
                    ctx.despawn_instance_group(world, TRAP);
                    for door in TRAP_DOORS {
                        ctx.open_close_instance_door(world, door, false);
                    }
                    both_to(ctx, world, ELCADIA, ROOM_LOC);
                }
                return None;
            }
            "teleport_to_room_2" => {
                if progress == 3 {
                    both_to(ctx, world, ELCADIA, ROOM_2_LOC);
                }
                return None;
            }
            "activate_trap" if ctx.npc_id == TOMB && progress == 2 => {
                if trap_alive(ctx, world) == 0 {
                    ctx.spawn_instance_group(world, TRAP);
                    for door in TRAP_DOORS {
                        ctx.open_close_instance_door(world, door, true);
                    }
                }
                return Some("32843-02.html".to_string());
            }
            "32793-04.html" if progress == 3 && ctx.npc_id == SOLINAS_EVIL_THOUGHTS => {
                if ctx.is_cond(1) {
                    ctx.set_cond(2, true);
                }
                return Some(event.to_string());
            }
            "32793-08.html" if ctx.npc_id == SOLINAS_EVIL_THOUGHTS => {
                if ctx.is_cond(2) {
                    ctx.set_cond(3, false);
                }
                return Some(event.to_string());
            }
            _ => {}
        }
        for relic in &RELICS {
            if event == relic.altar_event && ctx.npc_id == relic.altar {
                if ctx.quest_items_count(relic.item) > 0 {
                    return None;
                }
                ctx.give_items(relic.item, 1);
                ctx.play_sound(quest_sounds::ITEMGET);
                if RELICS.iter().all(|r| ctx.quest_items_count(r.item) > 0) {
                    for wall in WALLS {
                        ctx.open_close_instance_door(world, wall, true);
                    }
                }
                return Some(event.to_string());
            }
            if event == relic.device_event
                && ctx.npc_id == relic.device
                && ctx.quest_items_count(relic.item) > 0
            {
                ctx.take_items(relic.item, -1);
                if let Some(guardian) = ctx.instance_npc(world, relic.guardian) {
                    set_barrier(ctx, guardian, false);
                }
            }
        }
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        let npc_id = ctx.npc_id;
        for relic in &RELICS {
            let held = ctx.quest_items_count(relic.item) > 0;
            let page = match (npc_id, held) {
                (id, true) if id == relic.altar => "03",
                (id, false) if id == relic.altar => "01",
                (id, true) if id == relic.device => "01",
                (id, false) if id == relic.device => "02",
                _ => continue,
            };
            return Some(format!("{npc_id}-{page}.html"));
        }
        let page = match (npc_id, ctx.get_int(PROGRESS)) {
            (TELEPORT_DEVICE, 2) => "32837-02.html",
            (TELEPORT_DEVICE, _) => "32837-01.html",
            (TOMB, 3) => "32843-03.html",
            (TOMB, _) if trap_alive(ctx, ctx.npc_instance()) > 0 => "32843-02.html",
            (TOMB, _) => "32843-01.html",
            (TELEPORT_DEVICE_2, 3) => "32842-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        if ctx.is_created() {
            return Some(if ctx.npc_id == ERIS {
                "32792-01.htm".to_string()
            } else {
                ctx.no_quest_html()
            });
        }
        let page = match (ctx.npc_id, ctx.cond(), ctx.get_int(PROGRESS)) {
            (ERIS, 3, _) => {
                ctx.unset(GUARDIAN_KILLS);
                ctx.unset(PROGRESS);
                ctx.add_exp_and_sp(44_000_000, 10_560);
                ctx.exit_quest(false, true);
                "32792-10.html"
            }
            (ERIS, _, 3) => "32792-09.html",
            (ERIS, _, 2) => "32792-08.html",
            (ERIS, 1, _) => "32792-07.html",
            (SOLINAS_EVIL_THOUGHTS, 3, _) => "32793-08.html",
            (SOLINAS_EVIL_THOUGHTS, 2, _) => "32793-04.html",
            (SOLINAS_EVIL_THOUGHTS, _, 3) => "32793-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.is_cond(1) {
            return;
        }
        let (player, world, progress) = (ctx.player, ctx.npc_instance(), ctx.get_int(PROGRESS));
        if matches!(ctx.npc_id, TRAINEE_OF_REST | SUPPLICANT_OF_REST) {
            if progress == 2 && trap_alive(ctx, world) <= 1 {
                ctx.set_var(PROGRESS, "3");
                ctx.open_close_instance_door(world, TELEPORTER_WALL, true);
            }
        } else if progress < 2 {
            let kills = ctx.get_int(GUARDIAN_KILLS) + 1;
            if kills >= RELICS.len() as i32 {
                ctx.set_var(PROGRESS, "2");
                ctx.play_movie(player, TOMB_CLOSING);
            } else {
                ctx.set_var(GUARDIAN_KILLS, kills.to_string());
            }
        }
    }
}
