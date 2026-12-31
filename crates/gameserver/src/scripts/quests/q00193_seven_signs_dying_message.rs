//! Seven Signs, Dying Message (193) — port of
//! `dist/game/data/scripts/quests/Q00193_SevenSignsDyingMessage/`: after
//! 192, Hollint sends Jacob's necklace to Cain; Eric's herb, the movie, and
//! a fight with Shilen's Evil Thoughts, with Cain healing from the side,
//! for the Sculpture of Doubt Sir Gustav pays for. F176: the start button
//! checks nothing, and gave another necklace on every press; the port
//! checks level, 192 and state. F203: the fight button spawned another
//! Shilen's Evil Thoughts on every press, each with a heal loop of its own;
//! Cain's heal went on every 10–30 s for good after the monster left
//! without dying; and `heal` and `despawn` were plain events a hand-made
//! bypass could fire. The port runs one fight at a time, ends the heals with
//! the fight, and runs both only as timers. Java's script-wide busy flag is
//! Cain's fight: he is busy while the monster he called lives.

use crate::game_loop::npc::say::npc_say_param;
use crate::game_loop::quests::tables::{
    Cond::{Finished, MinLevel},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00193_SevenSignsDyingMessage";

const SHILENS_EVIL_THOUGHTS: i32 = 27343;
const HOLLINT: i32 = 30191;
const SIR_GUSTAV_ATHEBALDT: i32 = 30760;
const CAIN: i32 = 32569;
const ERIC: i32 = 32570;
const JACOBS_NECKLACE: i32 = 13814;
const DEADMANS_HERB: i32 = 13816;
const SCULPTURE_OF_DOUBT: i32 = 14353;
const MIN_LEVEL: i32 = 79;
const NPC_HEAL: (i32, i32) = (4065, 8);
const MONSTER_AT: (i32, i32, i32, i32) = (82425, 47232, -3216, 0);
const SSQ_DYING_MESSAGE: i32 = 9;
const NEXT_TIME_YOU_WILL_NOT_ESCAPE: i32 = 19305;
const THAT_STRANGER_MUST_BE_DEFEATED: i32 = 1800845;
const YOU_ARE_NOT_THE_OWNER_OF_THAT_ITEM: i32 = 19806;
const DONT_FALL_TOO_FAR_BEHIND: i32 = 1800846;
const NEXT_TIME_I_WILL_SURELY_CAPTURE_YOU: i32 = 19306;
/// Cain's var: the Shilen's Evil Thoughts he called up.
const FIGHT: &str = "fight";

/// Whether `monster` is still standing.
fn alive(ctx: &QuestCtx, monster: i32) -> bool {
    monster != 0 && ctx.npc_location(monster).is_some() && !ctx.is_oid_dead(monster)
}

/// Cain is busy while the monster he called lives.
fn busy(ctx: &QuestCtx, cain: i32) -> bool {
    alive(ctx, ctx.npc_var_int_of(cain, FIGHT))
}

/// Ten to thirty seconds to the next heal.
fn heal_delay(ctx: &QuestCtx) -> u64 {
    (30000 - ctx.roll(20000)) as u64
}

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "30191-03.html"),
    (
        Finished(super::q00192_seven_signs_series_of_doubt::QUEST_NAME),
        "30191-03.html",
    ),
];

pub struct Q00193SevenSignsDyingMessage;

impl QuestScript for Q00193SevenSignsDyingMessage {
    fn id(&self) -> i32 {
        193
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00193_SevenSignsDyingMessage"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HOLLINT]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HOLLINT, CAIN, ERIC, SIR_GUSTAV_ATHEBALDT]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[SHILENS_EVIL_THOUGHTS]
    }
    fn quest_items(&self) -> &[i32] {
        &[JACOBS_NECKLACE, DEADMANS_HERB, SCULPTURE_OF_DOUBT]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_timer(&self, ctx: &mut QuestCtx, name: &str) {
        match name {
            "despawn" => {
                let monster = ctx.npc;
                if alive(ctx, monster) {
                    ctx.npc_say_of(monster, NEXT_TIME_YOU_WILL_NOT_ESCAPE);
                    ctx.delete_npc_of(monster);
                }
            }
            "heal" => {
                let (cain, player) = (ctx.npc, ctx.player);
                if !busy(ctx, cain) {
                    return;
                }
                if !crate::game_loop::space::distance::within_3d(ctx.world, cain, player, 600.0) {
                    let name = ctx.player_name();
                    npc_say_param(ctx.world, cain, DONT_FALL_TOO_FAR_BEHIND, Some(&name));
                } else if !ctx.is_oid_dead(player) {
                    ctx.npc_cast(cain, player, NPC_HEAL.0, NPC_HEAL.1);
                }
                let delay = heal_delay(ctx);
                ctx.start_quest_timer_on("heal", delay, cain);
            }
            _ => {}
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let has = |ctx: &QuestCtx, item| ctx.quest_items_count(item) > 0;
        let shown = match event {
            "30191-02.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.give_items(JACOBS_NECKLACE, 1);
                    ctx.start_quest();
                }
                true
            }
            "32569-02.html" | "32569-03.html" | "32569-04.html" => {
                ctx.is_cond(1) && has(ctx, JACOBS_NECKLACE)
            }
            "32569-05.html" if ctx.is_cond(1) && has(ctx, JACOBS_NECKLACE) => {
                ctx.take_items(JACOBS_NECKLACE, -1);
                ctx.set_cond(2, true);
                true
            }
            "showmovie" => {
                if ctx.is_cond(3) && has(ctx, DEADMANS_HERB) {
                    ctx.take_items(DEADMANS_HERB, -1);
                    ctx.set_cond(4, true);
                    let player = ctx.player;
                    ctx.play_movie(player, SSQ_DYING_MESSAGE);
                }
                false
            }
            "32569-10.html" | "32569-11.html" => ctx.is_cond(5) && has(ctx, SCULPTURE_OF_DOUBT),
            "32569-12.html" if ctx.is_cond(5) && has(ctx, SCULPTURE_OF_DOUBT) => {
                ctx.take_items(SCULPTURE_OF_DOUBT, -1);
                ctx.set_cond(6, true);
                true
            }
            "32570-02.html" if ctx.is_cond(2) => {
                ctx.give_items(DEADMANS_HERB, 1);
                ctx.set_cond(3, true);
                true
            }
            "fight" => {
                let (cain, player) = (ctx.npc, ctx.player);
                if ctx.is_cond(4) && ctx.npc_id == CAIN && !busy(ctx, cain) {
                    let name = ctx.player_name();
                    npc_say_param(ctx.world, cain, THAT_STRANGER_MUST_BE_DEFEATED, Some(&name));
                    let delay = heal_delay(ctx);
                    ctx.start_quest_timer_on("heal", delay, cain);
                    if let Some(monster) =
                        ctx.add_spawn(SHILENS_EVIL_THOUGHTS, MONSTER_AT, false, 0, 0)
                    {
                        ctx.set_npc_var_int_of(cain, FIGHT, monster);
                        ctx.npc_say_of(monster, YOU_ARE_NOT_THE_OWNER_OF_THAT_ITEM);
                        // Java's `setRunning`, 999 hate and ATTACK: one
                        // `addAttackPlayerDesire`, not 999 on top of it.
                        ctx.npc_attack_player_desire(monster, player);
                        // `startQuestTimer("despawn", 300000, monster, null)`.
                        ctx.start_quest_timer_full("despawn", 300_000, monster, 0, false);
                    }
                }
                return Some("32569-14.html".to_string());
            }
            "reward" if ctx.is_cond(6) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some("level_check.html".to_string());
                }
                ctx.add_exp_and_sp(52518015, 5817677);
                ctx.exit_quest(false, true);
                return Some("30760-02.html".to_string());
            }
            _ => false,
        };
        shown.then(|| event.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let monster = ctx.npc;
        // `getRandomPartyMember(player, 4)`, then the range check.
        if !ctx.retarget_random_party_member_on_cond(4) {
            return;
        }
        ctx.give_items(SCULPTURE_OF_DOUBT, 1);
        ctx.play_sound(quest_sounds::FINISH);
        ctx.set_cond(5, false);
        ctx.cancel_quest_timers("despawn");
        ctx.cancel_quest_timers("heal");
        let name = ctx.player_name();
        npc_say_param(
            ctx.world,
            monster,
            NEXT_TIME_I_WILL_SURELY_CAPTURE_YOU,
            Some(&name),
        );
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let npc = ctx.npc_id;
        let has = |ctx: &QuestCtx, item| ctx.quest_items_count(item) > 0;
        let page = if ctx.is_created() {
            (npc == HOLLINT).then_some("30191-01.htm")
        } else {
            let cond = ctx.cond();
            match npc {
                HOLLINT => (cond == 1 && has(ctx, JACOBS_NECKLACE)).then_some("30191-04.html"),
                CAIN => match cond {
                    1 => has(ctx, JACOBS_NECKLACE).then_some("32569-01.html"),
                    2 => Some("32569-06.html"),
                    3 => has(ctx, DEADMANS_HERB).then_some("32569-07.html"),
                    4 if busy(ctx, ctx.npc) => Some("32569-13.html"),
                    4 => Some("32569-08.html"),
                    5 => has(ctx, SCULPTURE_OF_DOUBT).then_some("32569-09.html"),
                    _ => None,
                },
                ERIC => match cond {
                    2 => Some("32570-01.html"),
                    3 => Some("32570-03.html"),
                    _ => None,
                },
                SIR_GUSTAV_ATHEBALDT => (cond == 6).then_some("30760-01.html"),
                _ => None,
            }
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
