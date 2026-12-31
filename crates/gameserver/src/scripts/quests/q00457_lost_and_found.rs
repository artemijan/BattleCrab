//! Lost and Found (457) — port of
//! `dist/game/data/scripts/quests/Q00457_LostAndFound/`: one Solina monk in
//! a hundred leaves the lost treasure hunter Gumiel behind, who follows a
//! player of 82 out of the Monastery of Silence within ten minutes, for a
//! Packaged Book, once a day. Falling a thousand behind three times, or
//! five thousand once, ends the escort.
//!
//! F176: the start button checked nothing; the port checks level, state and
//! that Gumiel follows nobody else. F206: Gumiel appeared only for a player
//! who had finished the quest before, so nobody could take it a first time;
//! his small talk was sent to himself and never heard; and a player who
//! logged out left him waiting for them. Here he appears for anyone who may
//! take the quest, talks aloud, and a logout ends the day's escort.
//! Round 9: the exit marker is looked for flat, as Java's
//! `isInsideRadius2D`; the height between Gumiel and it does not count.

use crate::game_loop::quests::tables::{Cond::MinLevel, StartRule};
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use data::model::quest::state;

pub const QUEST_NAME: &str = "Q00457_LostAndFound";

const GUMIEL: i32 = 32759;
/// Invisible markers at the monastery's two exits.
const ESCORT_CHECKER: i32 = 32764;
const SOLINA_CLAN: [i32; 4] = [22789, 22790, 22791, 22793];
const PACKAGED_BOOK: i32 = 15716;
const CHANCE_SPAWN: i32 = 1;
const MIN_LEVEL: i32 = 82;
/// The escorting player's object id, on Gumiel (Java: his target).
const ESCORT: &str = "escort";
const NPC_WHISPER: i32 = 24;

const HEY_DON_T_GO_SO_FAST: i32 = 60018;
const IT_S_HARD_TO_FOLLOW: i32 = 60019;
const AH_I_THINK_I_REMEMBER_THIS_PLACE: i32 = 60021;
const AH_FRESH_AIR: i32 = 60022;
const WHAT_WERE_YOU_DOING_HERE: i32 = 60023;
const I_GUESS_YOU_RE_THE_SILENT_TYPE: i32 = 60024;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "32759-03.html")];

pub struct Q00457LostAndFound;

/// The player Gumiel is following, while they are online and on the quest.
fn escort(ctx: &mut QuestCtx) -> Option<i32> {
    let player = ctx.npc_var_int(ESCORT);
    (player != 0
        && ctx.with_player_quest(player, QUEST_NAME, |q| q.has_qs() && q.is_started())
            == Some(true))
    .then_some(player)
}

/// The escort failed: Gumiel stops in two seconds, the quest is spent today.
fn fail(ctx: &mut QuestCtx) {
    ctx.start_quest_timer("STOP", 2000);
    ctx.exit_quest_type(QuestType::Daily, false);
}

fn check(ctx: &mut QuestCtx) {
    let player = ctx.player;
    if !ctx.in_range_of_npc(player, 1000, true) {
        let strikes = ctx.npc_script_value();
        if strikes >= 2 || !ctx.in_range_of_npc(player, 5000, true) {
            fail(ctx);
            return;
        }
        let line = if strikes == 0 {
            HEY_DON_T_GO_SO_FAST
        } else {
            IT_S_HARD_TO_FOLLOW
        };
        ctx.npc_say_typed_to_player(NPC_WHISPER, line);
        ctx.set_npc_script_value(strikes + 1);
    }
    let out = ctx
        .world
        .npcs_with_id(ESCORT_CHECKER)
        .iter()
        .any(|&marker| ctx.in_range_of_npc(marker, 1000, false));
    if !out {
        return;
    }
    ctx.start_quest_timer("STOP", 1000);
    ctx.start_quest_timer("BYE", 3000);
    ctx.cancel_quest_timer("CHECK");
    // `npc.broadcastPacket(new CreatureSay(npc, NPC_GENERAL, AH_FRESH_AIR))`;
    // the `broadcastNpcSay(npc, player, …, false)` after it is
    // `npc.sendPacket`, which reaches nobody.
    ctx.npc_creature_say(AH_FRESH_AIR, &[]);
    ctx.give_items(PACKAGED_BOOK, 1);
    ctx.exit_quest_type(QuestType::Daily, true);
}

impl QuestScript for Q00457LostAndFound {
    fn id(&self) -> i32 {
        457
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00457_LostAndFound"
    }
    fn start_npcs(&self) -> &[i32] {
        &[GUMIEL]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[GUMIEL]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[GUMIEL]
    }
    fn kill_npcs(&self) -> &[i32] {
        &SOLINA_CLAN
    }
    fn handles_global_events(&self) -> bool {
        true
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        match event {
            "32759-04.html" | "32759-05.html" | "32759-07.html" => {}
            "32759-06.html" => {
                if ctx.npc_id != GUMIEL
                    || !ctx.is_created()
                    || self.start_condition_html(ctx).is_some()
                    || escort(ctx).is_some()
                {
                    return None;
                }
                let (npc, player) = (ctx.npc, ctx.player);
                ctx.set_npc_script_value(0);
                ctx.start_quest();
                ctx.set_npc_var_int(ESCORT, player);
                ctx.npc_follow_intention(npc, player);
                // `startQuestTimer("CHECK", 1000, npc, player, true)`: repeating.
                ctx.start_quest_timer_full("CHECK", 1000, npc, player, true);
                ctx.start_quest_timer("TIME_LIMIT", 600_000);
                ctx.start_quest_timer("TALK_TIME", 120_000);
                ctx.start_quest_timer("TALK_TIME2", 30_000);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_timer(&self, ctx: &mut QuestCtx, name: &str) {
        match name {
            "STOP" => {
                let npc = ctx.npc;
                ctx.set_npc_var_int(ESCORT, 0);
                ctx.npc_stop_follow(npc);
                for timer in ["CHECK", "TIME_LIMIT", "TALK_TIME", "TALK_TIME2"] {
                    ctx.cancel_quest_timer(timer);
                }
            }
            "BYE" => ctx.delete_npc(),
            _ if !ctx.has_qs() || !ctx.is_started() => {}
            "CHECK" => check(ctx),
            "TIME_LIMIT" => fail(ctx),
            "TALK_TIME" => ctx.npc_say(AH_I_THINK_I_REMEMBER_THIS_PLACE),
            "TALK_TIME2" => {
                ctx.npc_say(WHAT_WERE_YOU_DOING_HERE);
                ctx.start_quest_timer("TALK_TIME3", 10_000);
            }
            "TALK_TIME3" => ctx.npc_say(I_GUESS_YOU_RE_THE_SILENT_TYPE),
            _ => {}
        }
    }

    /// The escort's timers do not outlive the session.
    fn on_login(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs() && ctx.is_started() {
            ctx.exit_quest_type(QuestType::Daily, false);
        }
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let page = match escort(ctx) {
            Some(player) if player == ctx.player => "32759-08.html",
            Some(_) => "32759-01a.html",
            None => "32759.html",
        };
        Some(page.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some("32759-02.html".to_string());
            }
            ctx.set_state(state::CREATED);
        }
        if ctx.is_created() {
            return self
                .start_condition_html(ctx)
                .or_else(|| Some("32759-01.htm".to_string()));
        }
        Some(ctx.no_quest_html())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let may_take =
            !ctx.has_qs() || ctx.is_created() || (ctx.is_completed() && ctx.is_now_available());
        if ctx.roll(100) >= CHANCE_SPAWN || !may_take || ctx.player_level() < MIN_LEVEL {
            return;
        }
        if let Some(at) = ctx.npc_location(ctx.npc) {
            ctx.add_spawn(GUMIEL, at, false, 0, 0);
        }
    }
}
