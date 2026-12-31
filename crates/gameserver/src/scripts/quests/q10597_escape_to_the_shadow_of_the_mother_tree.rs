//! Escape To The Shadow Of The Mother Tree (10597) — port of
//! `dist/game/data/scripts/quests/Q10597_EscapeToTheShadowOfTheMotherTree/`:
//! two hundred of the giants under the Mother Tree for Nerupa, then ten of
//! each of her and Lithra's false likenesses, with the party near the kill,
//! once, from 103. F176 on the start button. F237: the last likeness had to be
//! killed once more than asked.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::MinLevel,
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, Give, SetCond},
    TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

const ASTERIOS: i32 = 34411;
const NERUPA: i32 = 34412;
const LITHRA_APRIAS: i32 = 24127;
const NERUPA_APRIAS: i32 = 24128;
const MONSTERS: [i32; 14] = [
    24117, 24118, 24119, 24120, 24121, 24122, 24123, 24124, 24125, 24126, 24139, 24140, 24141,
    24142,
];
const SUPPLY_BOX: i32 = 48399;
const MIN_LEVEL: i32 = 103;
const ELIMINATE_THE_GIANT: i32 = 92411;

const KILLED: &str = "AncientGhosts";
const GIANTS: i32 = 200;
const LIKENESSES: i32 = 10;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "34411-00.htm")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("34411-02.htm", Show),
    ("34411-03.htm", Show),
    ("34412-02.html", Show),
    ("34412-03.html", Show),
    ("34412-07.html", Show),
    ("34411-04.htm", Accept),
    ("34412-04.html", Do(1, &[SetCond(2)])),
    ("34412-08.html", Do(3, &[SetCond(4)])),
    (
        "34412-10.html",
        Do(
            5,
            &[
                ExpSp(81_574_874_280, 81_574_830),
                Give(SUPPLY_BOX, 1),
                Finish,
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ASTERIOS, Created, "34411-01.htm"),
    (ASTERIOS, At(1), "34411-04.htm"),
    (ASTERIOS, Started, "34411-05.html"),
    (NERUPA, At(1), "34412-01.html"),
    (NERUPA, At(2), "34412-05.html"),
    (NERUPA, At(3), "34412-06.html"),
    (NERUPA, At(4), "34412-08.html"),
    (NERUPA, At(5), "34412-09.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

const KILL_NPCS: &[i32] = &[
    24117,
    24118,
    24119,
    24120,
    24121,
    24122,
    24123,
    24124,
    24125,
    24126,
    24139,
    24140,
    24141,
    24142,
    LITHRA_APRIAS,
    NERUPA_APRIAS,
];

pub struct Q10597EscapeToTheShadowOfTheMotherTree;

impl QuestScript for Q10597EscapeToTheShadowOfTheMotherTree {
    fn id(&self) -> i32 {
        10597
    }

    fn name(&self) -> &'static str {
        "Q10597_EscapeToTheShadowOfTheMotherTree"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10597_EscapeToTheShadowOfTheMotherTree"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ASTERIOS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ASTERIOS, NERUPA]
    }

    fn kill_npcs(&self) -> &[i32] {
        KILL_NPCS
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, false) {
            if !ctx.check_if_in_range(player, range, false) {
                continue;
            }
            ctx.retarget(player);
            let id = ctx.npc_id;
            let likeness = id == LITHRA_APRIAS || id == NERUPA_APRIAS;
            if ctx.is_cond(2) && MONSTERS.contains(&id) {
                let killed = ctx.get_int(KILLED) + 1;
                ctx.set_var(KILLED, killed.to_string());
                if killed >= GIANTS {
                    ctx.set_cond(3, true);
                } else {
                    ctx.play_sound(quest_sounds::ITEMGET);
                    ctx.send_npc_log_list();
                }
            } else if ctx.is_cond(4) && likeness {
                let key = id.to_string();
                let killed = ctx.get_int(&key);
                if killed < LIKENESSES {
                    ctx.set_var(&key, (killed + 1).to_string());
                }
                if [LITHRA_APRIAS, NERUPA_APRIAS]
                    .iter()
                    .all(|id| ctx.get_int(&id.to_string()) >= LIKENESSES)
                {
                    ctx.set_cond(5, true);
                } else {
                    ctx.send_npc_log_list();
                }
            }
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if ctx.cond() < 2 {
            return Vec::new();
        }
        vec![
            (ELIMINATE_THE_GIANT, true, ctx.get_int(KILLED)),
            (
                LITHRA_APRIAS,
                false,
                ctx.get_int(&LITHRA_APRIAS.to_string()),
            ),
            (
                NERUPA_APRIAS,
                false,
                ctx.get_int(&NERUPA_APRIAS.to_string()),
            ),
        ]
    }
}
