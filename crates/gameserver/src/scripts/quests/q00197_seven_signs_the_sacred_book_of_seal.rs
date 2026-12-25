//! Seven Signs, the Sacred Book of Seal (197) — port of
//! `dist/game/data/scripts/quests/Q00197_SevenSignsTheSacredBookOfSeal/`:
//! after 196, Wood sends the player through Orven and Leopard to Lawrence,
//! who calls up Shilen's Evil Thoughts; its Sculpture of Doubt gets
//! Sophia's handwritten text for Wood. F176: the start button checks
//! nothing; the port checks level, 196 and state. F203: Lawrence's fight
//! button spawned another monster on every press (only his talk asked
//! whether he was busy), and `despawn` was a plain event; the port runs one
//! fight at a time and `despawn` only as the monster's timer. Java's
//! script-wide busy flag is Lawrence's: he is busy while the monster he
//! called lives. Round 9: his fight button shows his page (Java forgot
//! it).

use crate::game_loop::npc::say::npc_say_param;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00197_SevenSignsTheSacredBookOfSeal";

const SHILENS_EVIL_THOUGHTS: i32 = 27396;
const ORVEN: i32 = 30857;
const WOOD: i32 = 32593;
const LEOPARD: i32 = 32594;
const LAWRENCE: i32 = 32595;
const SOPHIA: i32 = 32596;
const MYSTERIOUS_HAND_WRITTEN_TEXT: i32 = 13829;
const SCULPTURE_OF_DOUBT: i32 = 14354;
const MIN_LEVEL: i32 = 79;
const MONSTER_AT: (i32, i32, i32, i32) = (152520, -57502, -3408, 0);
const NEXT_TIME_YOU_WILL_NOT_ESCAPE: i32 = 19305;
const THAT_STRANGER_MUST_BE_DEFEATED: i32 = 1800845;
const YOU_ARE_NOT_THE_OWNER_OF_THAT_ITEM: i32 = 19806;
const NEXT_TIME_I_WILL_SURELY_CAPTURE_YOU: i32 = 19306;
/// Lawrence's var: the Shilen's Evil Thoughts he called up.
const FIGHT: &str = "fight";

/// Whether `monster` is still standing.
fn alive(ctx: &QuestCtx, monster: i32) -> bool {
    monster != 0 && ctx.npc_location(monster).is_some() && !ctx.is_oid_dead(monster)
}

pub struct Q00197SevenSignsTheSacredBookOfSeal;

impl QuestScript for Q00197SevenSignsTheSacredBookOfSeal {
    fn id(&self) -> i32 {
        197
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00197_SevenSignsTheSacredBookOfSeal"
    }
    fn start_npcs(&self) -> &[i32] {
        &[WOOD]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[WOOD, ORVEN, LEOPARD, LAWRENCE, SOPHIA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[SHILENS_EVIL_THOUGHTS]
    }
    fn quest_items(&self) -> &[i32] {
        &[MYSTERIOUS_HAND_WRITTEN_TEXT, SCULPTURE_OF_DOUBT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let refused = ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed(
                crate::scripts::quests::q00196_seven_signs_seal_of_the_emperor::QUEST_NAME,
            );
        refused.then(|| "32593-05.html".to_string())
    }

    fn on_timer(&self, ctx: &mut QuestCtx, name: &str) {
        if name == "despawn" {
            let monster = ctx.npc;
            if alive(ctx, monster) {
                ctx.npc_say_of(monster, NEXT_TIME_YOU_WILL_NOT_ESCAPE);
                ctx.delete_npc_of(monster);
            }
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let cond = ctx.cond();
        let has = |ctx: &QuestCtx, item| ctx.quest_items_count(item) > 0;
        let sculpture = has(ctx, SCULPTURE_OF_DOUBT);
        let shown = match event {
            "32593-02.htm" | "32593-03.htm" => true,
            "32593-04.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                true
            }
            "32593-08.html" => cond == 6 && sculpture && has(ctx, MYSTERIOUS_HAND_WRITTEN_TEXT),
            "32593-09.html" if cond == 6 => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some("level_check.html".to_string());
                }
                ctx.add_exp_and_sp(52518015, 5817677);
                ctx.exit_quest(false, true);
                true
            }
            "30857-02.html" | "30857-03.html" => cond == 1,
            "30857-04.html" if cond == 1 => {
                ctx.set_cond(2, true);
                true
            }
            "32594-02.html" => cond == 2,
            "32594-03.html" if cond == 2 => {
                ctx.set_cond(3, true);
                true
            }
            "32595-02.html" | "32595-03.html" => cond == 3,
            "32595-04.html" if cond == 3 && ctx.npc_id == LAWRENCE => {
                let (lawrence, player) = (ctx.npc, ctx.player);
                // F203: one fight at a time; a busy Lawrence answers his
                // busy page, as his talk does.
                if alive(ctx, ctx.npc_var_int_of(lawrence, FIGHT)) {
                    return Some("32595-05.html".to_string());
                }
                let name = ctx.player_name();
                npc_say_param(
                    ctx.world,
                    lawrence,
                    THAT_STRANGER_MUST_BE_DEFEATED,
                    Some(&name),
                );
                if let Some(monster) = ctx.add_spawn(SHILENS_EVIL_THOUGHTS, MONSTER_AT, false, 0, 0)
                {
                    ctx.set_npc_var_int_of(lawrence, FIGHT, monster);
                    ctx.npc_say_of(monster, YOU_ARE_NOT_THE_OWNER_OF_THAT_ITEM);
                    // Java's `setRunning`, 999 hate and ATTACK: one
                    // `addAttackPlayerDesire`, not 999 on top of it.
                    ctx.npc_attack_player_desire(monster, player);
                    // `startQuestTimer("despawn", 300000, monster, null)`.
                    ctx.start_quest_timer_full("despawn", 300_000, monster, 0, false);
                }
                // Round 9 (J): Java's branch forgets `htmltext = event`, so
                // Lawrence's cry at the monster never showed.
                true
            }
            "32595-06.html" | "32595-07.html" | "32595-08.html" => cond == 4 && sculpture,
            "32595-09.html" if cond == 4 && sculpture => {
                ctx.set_cond(5, true);
                true
            }
            "32596-02.html" | "32596-03.html" => cond == 5 && sculpture,
            "32596-04.html" if cond == 5 && sculpture => {
                ctx.give_items(MYSTERIOUS_HAND_WRITTEN_TEXT, 1);
                ctx.set_cond(6, true);
                true
            }
            _ => false,
        };
        shown.then(|| event.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let monster = ctx.npc;
        // `getRandomPartyMember(player, 3)`, then the range check.
        if !ctx.retarget_random_party_member_on_cond(3) {
            return;
        }
        ctx.give_items(SCULPTURE_OF_DOUBT, 1);
        ctx.play_sound(quest_sounds::FINISH);
        ctx.set_cond(4, false);
        ctx.cancel_quest_timers("despawn");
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
        if ctx.is_created() {
            let page = (npc == WOOD).then_some("32593-01.htm");
            return Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string));
        }
        let cond = ctx.cond();
        let has = |ctx: &QuestCtx, item| ctx.quest_items_count(item) > 0;
        let sculpture = has(ctx, SCULPTURE_OF_DOUBT);
        let text = has(ctx, MYSTERIOUS_HAND_WRITTEN_TEXT);
        let page = match npc {
            WOOD => match cond {
                1..=5 => Some("32593-06.html"),
                6 => (sculpture && text).then_some("32593-07.html"),
                _ => None,
            },
            ORVEN => match cond {
                1 => Some("30857-01.html"),
                2.. => Some("30857-05.html"),
                _ => None,
            },
            LEOPARD => match cond {
                2 => Some("32594-01.html"),
                3.. => Some("32594-04.html"),
                _ => None,
            },
            LAWRENCE => match cond {
                3 if alive(ctx, ctx.npc_var_int_of(ctx.npc, FIGHT)) => Some("32595-05.html"),
                3 => Some("32595-01.html"),
                4 => sculpture.then_some("32595-06.html"),
                5.. => sculpture.then_some("32595-10.html"),
                _ => None,
            },
            SOPHIA => match cond {
                5 => sculpture.then_some("32596-01.html"),
                6.. => (sculpture && text).then_some("32596-05.html"),
                _ => None,
            },
            _ => None,
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
