//! Completely Lost (454) — port of
//! `dist/game/data/scripts/quests/Q00454_CompletelyLost/`: an Injured
//! Soldier in the Seed of Annihilation asks a player of 84, and their party,
//! to lead him to General Ermian within eleven minutes, for a Vesper recipe
//! or three pieces, once a day. Falling a thousand behind for three checks
//! ends the escort.
//!
//! Java's soldier "rushes" at the players he sees until he is struck: on a
//! Folk that is only the switch to running (his `CreatureAI` never acts on
//! the ATTACK intention), which the port does. A blow (`ON_CREATURE_ATTACKED`,
//! a forced attack under `AltAttackableNpcs`) calms him and he gasps.
//!
//! His script value is Java's: 0 rushing, 1 struck, 2 on the way, 3 at
//! Ermian's side (a blow on the way no longer stops him: J, fixed).
//!
//! F176 on the start button. F209, against Java:
//! - a soldier promised to someone who then logged out or gave the quest up
//!   was nobody else's until the server restarted, and his former companions
//!   kept a quest they could not finish. He is free again, whoever still has
//!   the quest may take up any free soldier, and an escort that ended
//!   without its member counts as failed for them;
//! - a party made after the quest was taken, which is what the soldier asks
//!   a lone player for, was left behind when it set out;
//! - each party member who agreed restarted his clock;
//! - the second prize of each list dropped in 1% of cases, not 11%.

use crate::game_loop::quests::tables::{Cond::MinLevel, StartRule};
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use commons::unsigned::ToUnsigned;
use data::model::quest::state;

pub const QUEST_NAME: &str = "Q00454_CompletelyLost";

const INJURED_SOLDIER: i32 = 32738;
const ERMIAN: i32 = 32736;
const MIN_LEVEL: i32 = 84;
const BY_ERMIAN: (i32, i32, i32) = (-180_219, 186_341, -10600);

/// On the soldier: who leads him, how often he has been left behind, and
/// 1 while he is on his way.
const LEADER: &str = "leader";
const LEFT_BEHIND: &str = "whisper";
const ON_THE_WAY: &str = "quest_escort";
/// On the player: the soldier they promised to help.
const SOLDIER: &str = "soldier";

// Memo states.
const PROMISED: i32 = 1;
const ESCORTING: i32 = 2;
const FAILED: i32 = 3;
const SAVED: i32 = 4;

/// `ChatType.NPC_GENERAL`.
const NPC_GENERAL: i32 = 22;
const SOB_TO_SEE_ERMIAN_AGAIN: i32 = 1_801_177;
const GASP: i32 = 1_620_046;
/// What he whispers each time he is left behind, the last time for good.
const LEFT_BEHIND_LINES: [i32; 3] = [1_801_174, 1_801_175, 1_801_176];
/// What he whispers as time runs out: a minute in, then every 150 seconds.
const TIME_LINES: [i32; 5] = [1_801_169, 1_801_170, 1_801_171, 1_801_172, 1_801_173];
const TIMERS: [&str; 6] = [
    "CHECK_TIMER",
    "TIME_LIMIT1",
    "TIME_LIMIT2",
    "TIME_LIMIT3",
    "TIME_LIMIT4",
    "TIME_LIMIT5",
];

/// Heavy, light and robe: the recipes, the pieces, and each prize's chance
/// but the last's, which has the rest.
const PRIZES: [(&[i32], &[i32], i32); 3] = [
    (
        &[
            15792, 15798, 15795, 15801, 15808, 15804, 15809, 15810, 15811,
        ],
        &[
            15660, 15666, 15663, 15667, 15669, 15668, 15769, 15770, 15771,
        ],
        11,
    ),
    (
        &[15805, 15796, 15793, 15799, 15802, 15809, 15810, 15811],
        &[15672, 15664, 15661, 15670, 15671, 15769, 15770, 15771],
        12,
    ),
    (
        &[
            15800, 15803, 15806, 15807, 15797, 15794, 15809, 15810, 15811,
        ],
        &[
            15673, 15674, 15675, 15691, 15665, 15662, 15769, 15770, 15771,
        ],
        11,
    ),
];

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "32738-03.htm")];

pub struct Q00454CompletelyLost;

/// Whether the player promised to help `soldier` and has not turned in yet.
fn helps(ctx: &QuestCtx, soldier: i32) -> bool {
    ctx.has_qs()
        && ctx.is_started()
        && matches!(ctx.memo_state(), PROMISED | ESCORTING)
        && ctx.get_int(SOLDIER) == soldier
}

/// Who leads the soldier, while they are online and on the quest.
fn leader(ctx: &mut QuestCtx) -> Option<i32> {
    let (soldier, player) = (ctx.npc, ctx.npc_var_int(LEADER));
    (player != 0 && ctx.with_player_quest(player, QUEST_NAME, |q| helps(q, soldier)) == Some(true))
        .then_some(player)
}

/// The leader and their party.
fn group_of(ctx: &mut QuestCtx, leader: i32) -> Vec<i32> {
    ctx.with_player_quest(leader, QUEST_NAME, |q| q.party_members())
        .filter(|party| !party.is_empty())
        .unwrap_or_else(|| vec![leader])
}

fn on_the_way(ctx: &QuestCtx, soldier: i32) -> bool {
    ctx.npc_var_int_of(soldier, ON_THE_WAY) == 1
}

/// A page that names the leader.
fn page_of(ctx: &QuestCtx, page: &str, leader: i32) -> String {
    let name = crate::game_loop::helpers::player_name(ctx.world, leader).unwrap_or_default();
    ctx.get_htm(page)
        .replace("%leader%", &name)
        .replace("%name%", &ctx.player_name())
}

/// The player becomes this free soldier's leader.
fn claim(ctx: &mut QuestCtx) {
    let (soldier, player) = (ctx.npc, ctx.player);
    ctx.set_npc_var_int(LEADER, player);
    ctx.set_var(SOLDIER, soldier.to_string());
}

/// `SCE_A_SEED_ESCORT_QUEST_START`.
fn depart(ctx: &mut QuestCtx, leader: i32) {
    let soldier = ctx.npc;
    if on_the_way(ctx, soldier) {
        return;
    }
    ctx.set_npc_var_int(ON_THE_WAY, 1);
    ctx.npc_follow_intention(soldier, leader);
    ctx.set_npc_script_value(2);
    ctx.add_timer("CHECK_TIMER", 1000, soldier, 0);
    ctx.add_timer("TIME_LIMIT1", 60_000, soldier, 0);
}

/// Everyone escorting the soldier comes to memo state `memo`, and he stops
/// following.
fn finish(ctx: &mut QuestCtx, memo: i32) {
    let soldier = ctx.npc;
    for member in leader(ctx).map_or_default(|l| group_of(ctx, l)) {
        ctx.with_player_quest(member, QUEST_NAME, |q| {
            if helps(q, soldier) && q.is_memo_state(ESCORTING) {
                q.set_memo_state(memo);
            }
        });
    }
    for timer in TIMERS {
        ctx.cancel_timer(timer, soldier, 0);
    }
    ctx.npc_stop_follow(soldier);
}

/// `SCE_A_SEED_ESCORT_QUEST_FAILURE`: he is gone, and another comes later.
fn lose(ctx: &mut QuestCtx) {
    finish(ctx, FAILED);
    ctx.delete_npc();
}

fn whisper(ctx: &mut QuestCtx, leader: i32, line: i32) {
    ctx.retarget(leader);
    ctx.npc_say_typed_to_player(NPC_GENERAL, line);
}

/// `SCE_A_SEED_ESCORT_QUEST_SUCCESS` once Ermian is near (`isScriptValue(2)`;
/// a blow on the way leaves value 2, see `on_damage_received`).
fn arrive(ctx: &mut QuestCtx) -> bool {
    let soldier = ctx.npc;
    if ctx.npc_script_value() != 2 || ctx.npcs_near(ERMIAN, 300).is_empty() {
        return false;
    }
    ctx.set_npc_script_value(3);
    finish(ctx, SAVED);
    ctx.npc_move_to(soldier, BY_ERMIAN);
    ctx.add_timer("SAY_TIMER2", 2000, soldier, 0);
    true
}

fn check(ctx: &mut QuestCtx) {
    let Some(leader) = leader(ctx) else {
        lose(ctx);
        return;
    };
    if arrive(ctx) {
        return;
    }
    if !ctx.in_range_of_npc(leader, 1000, false) {
        let between = |min: i32, max: i32| {
            !ctx.in_range_of_npc(leader, min, false) && ctx.in_range_of_npc(leader, max - 1, false)
        };
        // The seed's own teleports: he comes through after the leader.
        if between(5000, 6900) || between(31_000, 32_000) {
            if let Some((x, y, z)) = crate::game_loop::space::position::pos_of(ctx.world, leader) {
                let soldier = ctx.npc;
                ctx.npc_teleport(soldier, (x, y, z));
                ctx.npc_start_follow(soldier, leader);
            }
        } else {
            let strikes = ctx.npc_var_int(LEFT_BEHIND);
            whisper(
                ctx,
                leader,
                LEFT_BEHIND_LINES[strikes.clamp(0, 2).to_usize()],
            );
            if strikes >= 2 {
                lose(ctx);
                return;
            }
            ctx.set_npc_var_int(LEFT_BEHIND, strikes + 1);
        }
    }
    ctx.add_timer("CHECK_TIMER", 2000, ctx.npc, 0);
}

fn reward(ctx: &mut QuestCtx) {
    let (recipes, pieces, step) = *ctx.pick(&PRIZES);
    let pick = (ctx.roll(100) / step).to_usize();
    let (list, count) = if ctx.roll(2) == 0 {
        (recipes, 1)
    } else {
        (pieces, 3)
    };
    ctx.give_items(list[pick.min(list.len() - 1)], count);
}

impl QuestScript for Q00454CompletelyLost {
    fn id(&self) -> i32 {
        454
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00454_CompletelyLost"
    }
    fn start_npcs(&self) -> &[i32] {
        &[INJURED_SOLDIER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[INJURED_SOLDIER, ERMIAN]
    }
    fn move_finished_npcs(&self) -> &[i32] {
        &[INJURED_SOLDIER]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[INJURED_SOLDIER]
    }
    fn damage_received_npcs(&self) -> &[i32] {
        &[INJURED_SOLDIER]
    }

    /// `onAttacked` (`ON_CREATURE_ATTACKED`, fired by an auto-attack hit only,
    /// `onHitTarget`): script value 1, `setIntention(IDLE)` then `ACTIVE`
    /// (he stops where he is), and the gasp two seconds later. Its
    /// `TerminateReturn` goes to `notifyEvent`, which drops it: the blow
    /// lands (and a Folk keeps his HP).
    ///
    /// J, fixed: Java does the same on the way (script value 2), which drops
    /// the follow and fails `onMoveFinished`'s `isScriptValue(2)`, so a
    /// soldier struck mid-escort never arrives and the escort runs out of
    /// time. The blow is meant to calm the rushing soldier (value 0); on the
    /// way he only gasps, keeps value 2 and keeps following.
    fn on_damage_received(
        &self,
        ctx: &mut QuestCtx,
        attacker: i32,
        _damage: f64,
        skill: bool,
    ) -> Option<crate::game_loop::quests::DamageReturn> {
        if skill || attacker == 0 {
            return None;
        }
        let soldier = ctx.npc;
        if ctx.npc_script_value() == 2 {
            ctx.add_timer("SAY_TIMER1", 2000, soldier, 0);
            return None;
        }
        ctx.set_npc_script_value(1);
        ctx.npc_stop_follow(soldier);
        ctx.npc_stop_move(soldier);
        ctx.add_timer("SAY_TIMER1", 2000, soldier, 0);
        None
    }

    /// `onCreatureSee`: `addAttackPlayerDesire(npc, player, 10)` while the
    /// soldier is unclaimed. On a Folk that is `setRunning()` and an ATTACK
    /// intention his plain `CreatureAI` never acts on (`onActionThink` does
    /// nothing), so only the run shows.
    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        if ctx.player != 0 && ctx.npc_script_value() == 0 {
            let npc = ctx.npc;
            ctx.npc_set_running(npc);
        }
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() || ctx.npc_id != INJURED_SOLDIER {
            return None;
        }
        let (soldier, player) = (ctx.npc, ctx.player);
        let leader = leader(ctx);
        let group = leader.map_or_default(|l| group_of(ctx, l));
        match event {
            "32738-04.htm" => {
                if !ctx.is_created()
                    || self.start_condition_html(ctx).is_some()
                    || on_the_way(ctx, soldier)
                {
                    return None;
                }
                if let Some(leader) = leader
                    && !group.contains(&player)
                {
                    return Some(page_of(ctx, "32738-01b.htm", leader));
                }
                ctx.start_quest();
                ctx.set_memo_state(PROMISED);
                let Some(leader) = leader else {
                    claim(ctx);
                    return Some(event.to_string());
                };
                ctx.set_var(SOLDIER, soldier.to_string());
                Some(page_of(ctx, "32738-04a.htm", leader))
            }
            "agree1" | "agree2" if helps(ctx, soldier) && ctx.is_memo_state(PROMISED) => {
                let leader = leader.filter(|_| group.contains(&player))?;
                if event == "agree1" {
                    if group.len() < 2 {
                        return Some("32738-05a.html".to_string());
                    }
                } else {
                    for member in group {
                        ctx.with_player_quest(member, QUEST_NAME, |q| {
                            if helps(q, soldier) && q.is_memo_state(PROMISED) {
                                q.set_memo_state(ESCORTING);
                            }
                        });
                    }
                }
                ctx.set_memo_state(ESCORTING);
                depart(ctx, leader);
                Some("32738-06.html".to_string())
            }
            "32738-07.html" if ctx.is_started() && ctx.is_memo_state(PROMISED) => {
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let soldier = ctx.npc;
        match event {
            "CHECK_TIMER" => check(ctx),
            "SAY_TIMER1" => ctx.npc_say_known_of(soldier, GASP),
            "SAY_TIMER2" => {
                ctx.npc_say_known_of(soldier, SOB_TO_SEE_ERMIAN_AGAIN);
                ctx.add_timer("EXPIRED_TIMER", 2000, soldier, 0);
            }
            "EXPIRED_TIMER" => ctx.delete_npc(),
            _ => {
                let Some(step) = event
                    .strip_prefix("TIME_LIMIT")
                    .and_then(|n| n.parse::<usize>().ok())
                else {
                    return;
                };
                if let Some(leader) = leader(ctx) {
                    whisper(ctx, leader, TIME_LINES[step - 1]);
                }
                if step == TIME_LINES.len() {
                    lose(ctx);
                } else {
                    ctx.add_timer(&format!("TIME_LIMIT{}", step + 1), 150_000, soldier, 0);
                }
            }
        }
    }

    fn on_move_finished(&self, ctx: &mut QuestCtx) {
        if on_the_way(ctx, ctx.npc) {
            arrive(ctx);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some("32738-02.htm".to_string());
            }
            ctx.set_state(state::CREATED);
        }
        let at_soldier = ctx.npc_id == INJURED_SOLDIER;
        let player = ctx.player;
        if ctx.is_created() {
            if !at_soldier {
                return Some(ctx.no_quest_html());
            }
            if let Some(page) = self.start_condition_html(ctx) {
                return Some(page);
            }
            if on_the_way(ctx, ctx.npc) {
                return Some("32738-01c.htm".to_string());
            }
            let Some(leader) = leader(ctx) else {
                return Some("32738-01.htm".to_string());
            };
            let page = if group_of(ctx, leader).contains(&player) {
                "32738-01a.htm"
            } else {
                "32738-01b.htm"
            };
            return Some(page_of(ctx, page, leader));
        }
        if ctx.is_memo_state(ESCORTING) && !on_the_way(ctx, ctx.get_int(SOLDIER)) {
            ctx.set_memo_state(FAILED);
        }
        let page = match ctx.memo_state() {
            PROMISED if at_soldier => {
                match leader(ctx) {
                    Some(leader) if !group_of(ctx, leader).contains(&player) => {
                        return Some(page_of(ctx, "32738-01b.htm", leader));
                    }
                    Some(_) => ctx.set_var(SOLDIER, ctx.npc.to_string()),
                    None if on_the_way(ctx, ctx.npc) => return Some("32738-01c.htm".to_string()),
                    None => claim(ctx),
                }
                "32738-05.html"
            }
            ESCORTING if at_soldier => "32738-08.html",
            PROMISED | ESCORTING => "32736-01.html",
            FAILED if !at_soldier => {
                ctx.exit_quest_type(QuestType::Daily, true);
                "32736-02.html"
            }
            SAVED if !at_soldier => {
                reward(ctx);
                ctx.exit_quest_type(QuestType::Daily, true);
                "32736-03.html"
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
