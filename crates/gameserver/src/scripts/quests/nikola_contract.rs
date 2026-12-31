use crate::game_loop::quests::QuestCtx;
use network::server_packets::quest_sounds;

pub(in crate::scripts) const MAESTRO_NIKOLA: i32 = 30621;
pub(in crate::scripts) const RESEARCHER_LORAIN: i32 = 30673;
pub(in crate::scripts) const DESTROYED_DEVICE: i32 = 32366;
pub(in crate::scripts) const ALARM_OF_GIANT: i32 = 32367;
pub(in crate::scripts) const LORAINES_CERTIFICATE: i32 = 10362;
const MIN_LEVEL: i32 = 40;
const MAX_LEVEL_FOR_EXP_SP: i32 = 46;

/// The device's claim on its alarm is in its NPC variables (`SPAWNED`,
/// `PLAYER_ID`); Q10776 keeps its own claim in the script value.
pub(in crate::scripts) const SPAWNED: &str = "SPAWNED";
const PLAYER_ID: &str = "PLAYER_ID";

pub(in crate::scripts) struct Contract {
    pub name: &'static str,
    pub other: &'static str,
    pub metallograph: i32,
    pub broken_metal_pieces: i32,
    pub nikolas_map: i32,
}

impl Contract {
    pub(in crate::scripts) fn offered(&self, ctx: &mut QuestCtx) -> bool {
        ctx.other_quest_completed(crate::scripts::quests::q00183_relic_exploration::QUEST_NAME)
            && !ctx
                .with_other_quest(self.other, |c| c.has_qs() && !c.is_created())
                .unwrap_or(false)
    }

    pub(in crate::scripts) fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() || !event.starts_with(&ctx.npc_id.to_string()) {
            return None;
        }
        let memo = ctx.memo_state();
        let page = match event {
            "30621-06.htm" => {
                if !ctx.is_created() || !self.offered(ctx) || ctx.player_level() < MIN_LEVEL {
                    return None;
                }
                ctx.start_quest();
                ctx.set_memo_state(1);
                ctx.give_items(self.nikolas_map, 1);
                event
            }
            "30621-03.htm" if ctx.player_level() < MIN_LEVEL => "30621-03a.htm",
            "30621-03.htm" | "30621-04.htm" | "30621-05.htm" => event,
            "30673-02.html" if memo == 1 => event,
            "30673-03.html" if memo == 1 => {
                ctx.take_items(self.nikolas_map, -1);
                ctx.set_memo_state(2);
                ctx.set_cond(2, true);
                event
            }
            "30673-05.html" if memo == 2 => {
                ctx.set_memo_state(3);
                ctx.set_cond(3, true);
                event
            }
            "30673-08.html" if memo == 6 => event,
            "30673-09.html" if memo == 6 => {
                let page = if ctx.quest_items_count(self.metallograph) > 0 {
                    ctx.give_items(LORAINES_CERTIFICATE, 1);
                    event
                } else {
                    "30673-10.html"
                };
                ctx.exit_quest(false, true);
                ctx.give_adena(72527, true);
                if ctx.player_level() < MAX_LEVEL_FOR_EXP_SP {
                    ctx.add_exp_and_sp(203_717, 14032);
                }
                page
            }
            "32366-03.html" if memo == 3 => {
                let device = ctx.npc;
                if ctx.npc_var_int_of(device, SPAWNED) != 0 {
                    return None;
                }
                ctx.set_npc_var_int_of(device, SPAWNED, 1);
                ctx.set_npc_var_int_of(device, PLAYER_ID, ctx.player);
                let (x, y, z) = crate::game_loop::space::position::pos_of(ctx.world, ctx.player)?;
                if let Some(alarm) =
                    ctx.add_spawn(ALARM_OF_GIANT, (x + 80, y + 60, z, 16384), false, 0, 0)
                {
                    ctx.set_npc_script_value_of(alarm, ctx.player);
                    ctx.set_npc_summoner(alarm, device);
                }
                ctx.play_sound(quest_sounds::SIREN);
                event
            }
            "32366-06.html" if memo == 4 => {
                ctx.give_items(self.metallograph, 1);
                ctx.set_memo_state(6);
                ctx.set_cond(4, true);
                event
            }
            "32366-08.html" if memo == 5 => {
                ctx.give_items(self.broken_metal_pieces, 1);
                ctx.set_memo_state(6);
                ctx.set_cond(5, true);
                event
            }
            _ => return None,
        };
        Some(page.to_string())
    }

    pub(in crate::scripts) fn on_talk(&self, ctx: &mut QuestCtx) -> String {
        ctx.ensure_qs();
        let memo = ctx.memo_state();
        let npc = ctx.npc_id;
        let page = if ctx.is_created() {
            if npc == MAESTRO_NIKOLA && self.offered(ctx) {
                Some(if ctx.player_level() >= MIN_LEVEL {
                    "30621-01.htm"
                } else {
                    "30621-02.htm"
                })
            } else {
                None
            }
        } else if ctx.is_started() {
            match npc {
                MAESTRO_NIKOLA => (memo == 1).then_some("30621-07.html"),
                RESEARCHER_LORAIN => match memo {
                    1 => Some("30673-01.html"),
                    2 => Some("30673-04.html"),
                    3..=5 => Some("30673-06.html"),
                    6 => Some("30673-07.html"),
                    _ => None,
                },
                DESTROYED_DEVICE => match memo {
                    3 => Some(if ctx.npc_var_int_of(ctx.npc, SPAWNED) == 0 {
                        "32366-01.html"
                    } else if ctx.npc_var_int_of(ctx.npc, PLAYER_ID) == ctx.player {
                        "32366-03.html"
                    } else {
                        "32366-04.html"
                    }),
                    4 => Some("32366-05.html"),
                    5 => Some("32366-07.html"),
                    _ => None,
                },
                _ => None,
            }
        } else if npc == MAESTRO_NIKOLA {
            return ctx.already_completed_html();
        } else {
            None
        };
        page.map_or_else(|| ctx.no_quest_html(), str::to_string)
    }
}
