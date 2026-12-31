use crate::game_loop::quests::tables::{Cond::MinLevel, StartRule};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use commons::util::keys_of;
use network::server_packets::quest_sounds;

const MYSTERIOUS_NECROMANCER: i32 = 31518;
const ENFEUX: i32 = 31519;
const SEAL_OF_LIGHT: i32 = 7170;
const BEAD_OF_OBEDIENCE: i32 = 7171;
const GEM_OF_SAINTS: i32 = 7172;
const COKES: i32 = 36561;
const LOW_GRADE_ARMOR: i32 = 36551;
/// (monster, bead chance out of 1000).
const MONSTERS: [(i32, i32); 14] = [
    (21520, 661),
    (21523, 668),
    (21524, 714),
    (21525, 714),
    (21526, 796),
    (21529, 659),
    (21530, 704),
    (21531, 791),
    (21532, 820),
    (21535, 827),
    (21536, 798),
    (21539, 875),
    (21540, 875),
    (21658, 791),
];
const MONSTER_IDS: [i32; 14] = keys_of(&MONSTERS);
const MIN_LEVEL: i32 = 60;
const BEADS_REQUIRED: i64 = 300;

const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "31518-00.htm")];

pub struct Q00627HeartInSearchOfPower;

impl QuestScript for Q00627HeartInSearchOfPower {
    fn id(&self) -> i32 {
        627
    }
    fn name(&self) -> &'static str {
        "Q00627_HeartInSearchOfPower"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00627_HeartInSearchOfPower"
    }
    fn start_npcs(&self) -> &[i32] {
        &[MYSTERIOUS_NECROMANCER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[MYSTERIOUS_NECROMANCER, ENFEUX]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTER_IDS
    }
    fn quest_items(&self) -> &[i32] {
        &[SEAL_OF_LIGHT, BEAD_OF_OBEDIENCE, GEM_OF_SAINTS]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let cond = if ctx.is_started() { ctx.cond() } else { 0 };
        match event {
            "31518-02.htm" => {
                ctx.accept_quest()?;
            }
            "31518-06.html" if cond == 2 => {
                if ctx.quest_items_count(BEAD_OF_OBEDIENCE) < BEADS_REQUIRED {
                    return Some("31518-05.html".to_string());
                }
                ctx.give_items(SEAL_OF_LIGHT, 1);
                ctx.take_items(BEAD_OF_OBEDIENCE, -1);
                ctx.set_cond(3, false);
            }
            "cokes" | "lowGradeArmor" => {
                if cond != 4 || ctx.quest_items_count(GEM_OF_SAINTS) == 0 {
                    return None;
                }
                let (item, count) = if event == "cokes" {
                    (COKES, 28)
                } else {
                    (LOW_GRADE_ARMOR, 1)
                };
                ctx.give_adena(6400, true);
                ctx.give_items(item, count);
                ctx.exit_quest(true, true);
                return Some("31518-10.html".to_string());
            }
            "31519-02.html" => {
                if cond != 3 || ctx.quest_items_count(SEAL_OF_LIGHT) == 0 {
                    return Some(ctx.no_quest_html());
                }
                ctx.give_items(GEM_OF_SAINTS, 1);
                ctx.take_items(SEAL_OF_LIGHT, -1);
                ctx.set_cond(4, false);
            }
            "31518-09.html" => {}
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let Some(&(_, chance)) = MONSTERS.iter().find(|m| m.0 == ctx.npc_id) else {
            return;
        };
        if !ctx.retarget_random_party_member_on_cond(1) || ctx.roll(1000) >= chance {
            return;
        }
        ctx.give_items(BEAD_OF_OBEDIENCE, 1);
        if ctx.quest_items_count(BEAD_OF_OBEDIENCE) < BEADS_REQUIRED {
            ctx.play_sound(quest_sounds::ITEMGET);
        } else {
            ctx.set_cond(2, true);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let necromancer = ctx.npc_id == MYSTERIOUS_NECROMANCER;
        let page = if ctx.is_created() {
            necromancer.then_some("31518-01.htm")
        } else if !ctx.is_started() {
            None
        } else if necromancer {
            match ctx.cond() {
                1 => Some("31518-03.html"),
                2 => Some("31518-04.html"),
                3 => Some("31518-07.html"),
                4 => Some("31518-08.html"),
                _ => None,
            }
        } else {
            match ctx.cond() {
                3 => Some("31519-01.html"),
                4 => Some("31519-03.html"),
                _ => None,
            }
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
