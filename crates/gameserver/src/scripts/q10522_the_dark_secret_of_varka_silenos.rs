//! The Dark Secret of Varka Silenos (10522) — port of
//! `dist/game/data/scripts/quests/Q10522_TheDarkSecretOfVarkaSilenos/`: after
//! Navari's letter, Hansen has an Ertheia fighter of 76–80 kill a hundred
//! each of Embryo's backup shooters and wizards at the Varka Silenos
//! Barracks. Every Varka killed calls one up to avenge it, a wizard for the
//! casters and a shooter for the rest, and they keep coming after the count
//! is full. F176: the start button checks nothing; the port checks race,
//! class group and level.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10522_TheDarkSecretOfVarkaSilenos";

const HANSEN: i32 = 33853;
const BACKUP_SHOOTER: i32 = 27514;
const BACKUP_WIZARD: i32 = 27515;
/// The ones that call up a backup shooter.
const SOLDIERS: [i32; 7] = [
    21350, // Varka Silenos Recruit
    21351, // Varka Silenos Footman
    21353, // Varka Silenos Scout
    21354, // Varka Silenos Hunter
    21369, // Varka's Commander
    21370, // Varka's Elite Escort
    21358, // Varka Silenos Warrior
];
/// The ones that call up a backup wizard.
const CASTERS: [i32; 2] = [
    21357, // Varka Silenos Shaman
    21355, // Varka Silenos Priest
];
const KILL_NPCS: [i32; 11] = [
    BACKUP_SHOOTER,
    BACKUP_WIZARD,
    21350,
    21351,
    21353,
    21354,
    21369,
    21370,
    21358,
    21357,
    21355,
];
const MIN_LEVEL: i32 = 76;
const MAX_LEVEL: i32 = 80;
const ERTHEIA: i32 = 6;
const NEEDED: i32 = 100;
const YOU_DARE_INTERFERE_WITH_EMBRYO: i32 = 1802372;

fn killed(embryo: i32) -> String {
    format!("killed_{embryo}")
}

pub struct Q10522TheDarkSecretOfVarkaSilenos;

impl QuestScript for Q10522TheDarkSecretOfVarkaSilenos {
    fn id(&self) -> i32 {
        10522
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10522_TheDarkSecretOfVarkaSilenos"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HANSEN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HANSEN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &KILL_NPCS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() != ERTHEIA || !ctx.is_in_category("FIGHTER_GROUP") {
            return Some("33853-00a.html".to_string());
        }
        ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33853-00.html")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33853-02.htm" | "33853-03.htm" => {}
            "33853-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33853-07.html" if ctx.is_started() && ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.add_exp_and_sp(492760460, 5519);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            Some("33853-01.htm")
        } else if ctx.is_started() {
            match ctx.cond() {
                1 => Some("33853-05.html"),
                2 => Some("33853-06.html"),
                _ => None,
            }
        } else {
            return Some(ctx.already_completed_html());
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return;
        }
        let npc_id = ctx.npc_id;
        if npc_id == BACKUP_SHOOTER || npc_id == BACKUP_WIZARD {
            let key = killed(npc_id);
            let count = ctx.get_int(&key);
            if count < NEEDED {
                ctx.set_var(&key, (count + 1).to_string());
                ctx.play_sound(quest_sounds::ITEMGET);
            }
        } else {
            let embryo = if SOLDIERS.contains(&npc_id) {
                BACKUP_SHOOTER
            } else if CASTERS.contains(&npc_id) {
                BACKUP_WIZARD
            } else {
                return;
            };
            if let Some(at) = ctx.npc_location(ctx.npc) {
                let player = ctx.player;
                if let Some(spawned) = ctx.add_spawn(embryo, at, false, 60_000, 0) {
                    ctx.npc_say_of(spawned, YOU_DARE_INTERFERE_WITH_EMBRYO);
                    ctx.npc_attack_player_desire(spawned, player);
                }
            }
        }
        if ctx.get_int(&killed(BACKUP_SHOOTER)) >= NEEDED
            && ctx.get_int(&killed(BACKUP_WIZARD)) >= NEEDED
        {
            ctx.set_cond(2, true);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return Vec::new();
        }
        [BACKUP_SHOOTER, BACKUP_WIZARD]
            .iter()
            .map(|&e| (e, false, ctx.get_int(&killed(e))))
            .collect()
    }
}
