//! Seven Signs, Embryo (198) — port of
//! `dist/game/data/scripts/quests/Q00198_SevenSignsEmbryo/`: after 197, Wood
//! sends the player to Franz in the hideout
//! ([`crate::scripts::instances::ssq_hideout_of_the_dawn`]), where Shilen's Evil Thoughts
//! attack; Franz reads the Sculpture of Doubt it drops.
//!
//! F176 on the start button. F209: the fight marked Franz busy in every
//! player's hideout at once, and for good when a hideout closed on it; he
//! is busy while the monster in his own lives, and no second one can be
//! called. His healing went on for ever once the monster had left.
//! Round 9: Franz's buttons work only at Franz.

use crate::game_loop::npc::say::npc_say_param;
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q00198_SevenSignsEmbryo";

const SHILENS_EVIL_THOUGHTS: i32 = 27346;
const WOOD: i32 = 32593;
const FRANZ: i32 = 32597;
const JEINA: i32 = 32617;
const SCULPTURE_OF_DOUBT: i32 = 14355;
const DAWNS_BRACELET: i32 = 15312;
const ANCIENT_ADENA: i32 = 5575;
const MIN_LEVEL: i32 = 79;
const NPC_HEAL: (i32, i32) = (4065, 8);
const MONSTER_AT: (i32, i32, i32, i32) = (-23734, -9184, -5384, 0);
/// `Movie.SSQ_EMBRYO`.
const SSQ_EMBRYO: i32 = 14;

const NEXT_TIME_YOU_WILL_NOT_ESCAPE: i32 = 19305;
const NEXT_TIME_I_WILL_SURELY_CAPTURE_YOU: i32 = 19306;
const WE_WILL_BE_WITH_YOU_ALWAYS: i32 = 19805;
const YOU_ARE_NOT_THE_OWNER_OF_THAT_ITEM: i32 = 19806;
const THAT_STRANGER_MUST_BE_DEFEATED: i32 = 1800845;
const LOOK_HERE_DON_T_FALL_TOO_FAR_BEHIND: i32 = 1800846;

pub struct Q00198SevenSignsEmbryo;

/// The monster loose in the player's hideout.
fn monster(ctx: &QuestCtx) -> Option<i32> {
    ctx.instance_alive_npcs(ctx.player_instance(), SHILENS_EVIL_THOUGHTS)
        .first()
        .copied()
}

fn say_to_name(ctx: &mut QuestCtx, npc: i32, line: i32) {
    let name = ctx.player_name();
    npc_say_param(ctx.world, npc, line, Some(&name));
}

fn heal_later(ctx: &mut QuestCtx) {
    let (npc, player) = (ctx.npc, ctx.player);
    let delay = 30_000 - ctx.roll(20_000) as u64;
    ctx.add_timer("heal", delay, npc, player);
}

impl QuestScript for Q00198SevenSignsEmbryo {
    fn id(&self) -> i32 {
        198
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00198_SevenSignsEmbryo"
    }
    fn start_npcs(&self) -> &[i32] {
        &[WOOD]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[WOOD, FRANZ]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[JEINA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[SHILENS_EVIL_THOUGHTS]
    }
    fn quest_items(&self) -> &[i32] {
        &[SCULPTURE_OF_DOUBT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed(
                crate::scripts::quests::q00197_seven_signs_the_sacred_book_of_seal::QUEST_NAME,
            ))
        .then(|| "32593-03.html".to_string())
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        match event {
            "despawn" if !ctx.is_oid_dead(npc) => {
                ctx.npc_say(NEXT_TIME_YOU_WILL_NOT_ESCAPE);
                ctx.delete_npc();
            }
            "heal" if monster(ctx).is_some() => {
                let player = ctx.player;
                if !ctx.in_range_of_npc(player, 600, true) {
                    say_to_name(ctx, npc, LOOK_HERE_DON_T_FALL_TOO_FAR_BEHIND);
                } else if !ctx.is_oid_dead(player) {
                    ctx.npc_cast(npc, player, NPC_HEAL.0, NPC_HEAL.1);
                }
                heal_later(ctx);
            }
            _ => {}
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        // Franz's buttons: `32597-11.html` has `npc` say his farewell, so
        // sent by hand elsewhere Java had another NPC say it. Java means
        // Franz.
        if event.starts_with("32597-") && ctx.npc_id != FRANZ {
            return None;
        }
        let sculpture = ctx.is_cond(2) && ctx.quest_items_count(SCULPTURE_OF_DOUBT) > 0;
        match event {
            "32593-02.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "32597-02.html" | "32597-03.html" | "32597-04.html" if ctx.is_cond(1) => {}
            "fight" => {
                let (npc, player) = (ctx.npc, ctx.player);
                if ctx.is_cond(1) && ctx.npc_id == FRANZ && monster(ctx).is_none() {
                    say_to_name(ctx, npc, THAT_STRANGER_MUST_BE_DEFEATED);
                    heal_later(ctx);
                    let world = ctx.npc_instance();
                    if let Some(monster) =
                        ctx.add_spawn(SHILENS_EVIL_THOUGHTS, MONSTER_AT, false, 0, world)
                    {
                        ctx.npc_say_of(monster, YOU_ARE_NOT_THE_OWNER_OF_THAT_ITEM);
                        ctx.npc_attack_player_desire(monster, player);
                        ctx.add_timer("despawn", 300_000, monster, 0);
                    }
                }
                return Some("32597-05.html".to_string());
            }
            "32597-08.html" | "32597-09.html" | "32597-10.html" if sculpture => {}
            "32597-11.html" if sculpture => {
                ctx.take_items(SCULPTURE_OF_DOUBT, -1);
                ctx.set_cond(3, true);
                ctx.npc_say(WE_WILL_BE_WITH_YOU_ALWAYS);
            }
            "32617-02.html" => {}
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("32617-01.html".to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        // `getRandomPartyMember(player, 1)`, then the range check.
        if !ctx.retarget_random_party_member_on_cond(1) {
            return;
        }
        let (npc, player) = (ctx.npc, ctx.player);
        ctx.give_items(SCULPTURE_OF_DOUBT, 1);
        ctx.set_cond(2, true);
        say_to_name(ctx, npc, NEXT_TIME_I_WILL_SURELY_CAPTURE_YOU);
        ctx.delete_npc();
        ctx.play_movie(player, SSQ_EMBRYO);
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        if ctx.is_created() {
            return Some(if ctx.npc_id == WOOD {
                "32593-01.htm".to_string()
            } else {
                ctx.no_quest_html()
            });
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (WOOD, 1 | 2) => "32593-04.html",
            (WOOD, 3) if ctx.player_level() < MIN_LEVEL => "level_check.html",
            (WOOD, 3) => {
                ctx.add_exp_and_sp(315_108_090, 34_906_059);
                ctx.give_items(DAWNS_BRACELET, 1);
                ctx.give_items(ANCIENT_ADENA, 1_500_000);
                ctx.exit_quest(false, true);
                "32593-05.html"
            }
            (FRANZ, 1) if monster(ctx).is_some() => "32597-06.html",
            (FRANZ, 1) => "32597-01.html",
            (FRANZ, 2) if ctx.quest_items_count(SCULPTURE_OF_DOUBT) > 0 => "32597-07.html",
            (FRANZ, 3) => "32597-12.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
