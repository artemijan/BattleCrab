//! Blacksmith's Soul - 1 (10355) — port of
//! `dist/game/data/scripts/quests/Q10355_BlacksmithsSoul1/`: the round of the
//! blacksmiths, then five Dark Riders, five Burnsteins, five shadow ingots and
//! 3,000 of the Enchanted Valley's monsters for Mammon, with the party, once,
//! from 99. F176 on the start button. F237: the Burnstein of the Command Post,
//! the one Mammon sends the player to, did not count, only his likeness in the
//! field; both do now. Round 22: step 7 counts every monster the Enchanted
//! Valley spawns (J, fixed: Java's list leaves half of them out), and the two
//! leaders' kills too, as in Java.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const NETI: i32 = 34095;
const TAPOY: i32 = 30499;
const SHADAI: i32 = 32347;
const ISHUMA: i32 = 32615;
const MERCHANT_OF_MAMMON: i32 = 31126;
const SHADOW_INGOT: i32 = 46395;
const BURNSTEIN: i32 = 23587;
const DARK_RIDER: i32 = 26102;
const MIN_LEVEL: i32 = 99;
const KILL_COUNT_VAR: &str = "KillCount";
const DEFEAT_COMMANDER_BURNSTEIN_2: i32 = 535509;
const DEFEAT_MONSTERS_IN_THE_ENCHANTED_VALLEY_2: i32 = 535510;

const BURNSTEIN_IN_POST: i32 = 26136;
/// The leaders, then every monster of the Enchanted Valley (step 7).
/// J, fixed: Java's `NYMPH_MONSTERS` names one level of some Nymph pairs and
/// the other of the rest (the 103 Lily and Cosmos, the 100 Rose and Tulip)
/// and leaves out the seeds, so half the valley's spawns never counted. The
/// port counts every monster `spawns/Hunters/EnchantedValley.xml` places,
/// plus Java's big Nymph Lily 23583.
const KILL_NPCS: [i32; 18] = [
    DARK_RIDER,
    BURNSTEIN,
    BURNSTEIN_IN_POST,
    19600, // Flower Bud
    23566, // Nymph Rose
    23567, // Nymph Rose
    23582, // Nymph Rose
    23568, // Nymph Lily
    23569, // Nymph Lily
    23583, // Nymph Lily big
    23570, // Nymph Tulip
    23571, // Nymph Tulip
    23572, // Nymph Cosmos
    23573, // Nymph Cosmos
    23578, // Nymph Guardian
    23579, // Buoyant Seed
    23580, // Fluttering Seed
    23581, // Apherus
];
const LEADERS: i32 = 5;
const MONSTERS: i32 = 3000;
pub struct Q10355BlacksmithsSoul1;

impl QuestScript for Q10355BlacksmithsSoul1 {
    fn id(&self) -> i32 {
        10355
    }

    fn name(&self) -> &'static str {
        "Q10355_BlacksmithsSoul1"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10355_BlacksmithsSoul1"
    }

    fn start_npcs(&self) -> &[i32] {
        &[NETI]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[NETI, TAPOY, SHADAI, ISHUMA, MERCHANT_OF_MAMMON]
    }

    fn kill_npcs(&self) -> &[i32] {
        &KILL_NPCS
    }

    fn quest_items(&self) -> &[i32] {
        &[SHADOW_INGOT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| ctx.no_quest_html())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34095-01.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (NETI, _) if ctx.is_created() => "34095-00.htm",
            (NETI, _) if ctx.is_started() => "34095-01.htm",
            (TAPOY, _) if ctx.is_started() => {
                if ctx.is_cond(1) {
                    ctx.set_cond(2, true);
                }
                "30499-00.htm"
            }
            (SHADAI, _) if ctx.is_started() => {
                if ctx.is_cond(2) {
                    ctx.set_cond(3, true);
                }
                "32347-00.htm"
            }
            (ISHUMA, _) if ctx.is_started() => {
                if ctx.is_cond(3) {
                    ctx.set_cond(4, true);
                }
                "32615-00.htm"
            }
            (MERCHANT_OF_MAMMON, 4) if ctx.is_started() => {
                ctx.set_cond(5, true);
                "31126-00.htm"
            }
            (MERCHANT_OF_MAMMON, 5) if ctx.is_started() => "31126-00.htm",
            (MERCHANT_OF_MAMMON, 6)
                if ctx.is_started() && ctx.quest_items_count(SHADOW_INGOT) >= 5 =>
            {
                ctx.take_items(SHADOW_INGOT, 5);
                ctx.set_cond(7, true);
                "31126-01.htm"
            }
            (MERCHANT_OF_MAMMON, 8) if ctx.is_started() => {
                ctx.add_exp_and_sp(26_918_866_543, 24_226_979);
                ctx.exit_quest(false, true);
                "31126-03.htm"
            }
            (MERCHANT_OF_MAMMON, _) if ctx.is_started() => "31126-02.htm",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        for player in ctx.players_for_each(true, false) {
            ctx.retarget(player);
            let id = ctx.npc_id;
            let leader = match id {
                DARK_RIDER => Some(DARK_RIDER),
                BURNSTEIN | BURNSTEIN_IN_POST => Some(BURNSTEIN),
                _ => None,
            };
            if ctx.is_cond(5) {
                let Some(leader) = leader else {
                    continue;
                };
                let key = leader.to_string();
                let killed = ctx.get_int(&key);
                if killed < LEADERS {
                    ctx.set_var(&key, (killed + 1).to_string());
                }
                if [DARK_RIDER, BURNSTEIN]
                    .iter()
                    .all(|id| ctx.get_int(&id.to_string()) >= LEADERS)
                {
                    ctx.set_cond(6, true);
                }
            } else if ctx.is_cond(7) {
                let killed = ctx.get_int(KILL_COUNT_VAR) + 1;
                ctx.set_var(KILL_COUNT_VAR, killed.to_string());
                if killed >= MONSTERS {
                    ctx.set_cond(8, true);
                } else {
                    ctx.play_sound(quest_sounds::ITEMGET);
                }
            }
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        match ctx.cond() {
            5 => vec![
                (DARK_RIDER, false, ctx.get_int(&DARK_RIDER.to_string())),
                (
                    DEFEAT_COMMANDER_BURNSTEIN_2,
                    true,
                    ctx.get_int(&BURNSTEIN.to_string()),
                ),
            ],
            7 if ctx.get_int(KILL_COUNT_VAR) > 0 => vec![(
                DEFEAT_MONSTERS_IN_THE_ENCHANTED_VALLEY_2,
                true,
                ctx.get_int(KILL_COUNT_VAR),
            )],
            _ => Vec::new(),
        }
    }
}
