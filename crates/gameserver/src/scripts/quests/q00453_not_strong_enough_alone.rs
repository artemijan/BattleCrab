//! Not Strong Enough Alone (453) — port of
//! `dist/game/data/scripts/quests/Q00453_NotStrongEnoughAlone/`: one of three
//! hunts in the Seed of Annihilation for Klemis, with the party, daily, from
//! 85 after "To the Seed of Annihilation". F176 on the start button. F237: the
//! hunt could be changed under way.

use crate::game_loop::quests::tables::{
    Button,
    Cond::{Finished, MinLevel},
    Press::{Accept, Do, Show},
    StartRule,
    Step::SetCond,
};
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use network::server_packets::quest_sounds;

const KLEMIS: i32 = 32734;
const MIN_LV: i32 = 85;

/// The hunts of steps 2 to 4: the kinds to kill, with the elder of each, and how many of every kind.
const HUNTS: [(&[(i32, i32)], i32); 3] = [
    (
        &[
            (22746, 22750),
            (22747, 22751),
            (22748, 22752),
            (22749, 22753),
        ],
        15,
    ),
    (&[(22754, 22757), (22755, 22758), (22756, 22759)], 20),
    (&[(22760, 22763), (22761, 22764), (22762, 22765)], 20),
];
/// Below which number of a thousand which prize.
const REWARDS: [(i32, i32, i64); 18] = [
    (34, 34861, 1),
    (52, 34861, 2),
    (64, 34861, 3),
    (73, 34861, 4),
    (77, 17526, 1),
    (124, 17527, 1),
    (153, 9552, 1),
    (182, 9553, 1),
    (211, 9554, 1),
    (240, 9555, 1),
    (269, 9556, 1),
    (298, 9557, 1),
    (415, 9546, 1),
    (532, 9547, 1),
    (649, 9548, 1),
    (766, 9549, 1),
    (883, 9550, 1),
    (1000, 9551, 1),
];
fn hunt(ctx: &QuestCtx) -> Option<&'static (&'static [(i32, i32)], i32)> {
    HUNTS.get(usize::try_from(ctx.cond() - 2).ok()?)
}

/// Who may take the quest.
const START: &[StartRule] = &[
    (Finished("Q10282_ToTheSeedOfAnnihilation"), "32734-03.html"),
    (MinLevel(MIN_LV), "32734-03.html"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("32734-04.html", Show),
    ("32734-05.htm", Show),
    ("32734-06.htm", Accept),
    ("32734-07.html", Do(1, &[SetCond(2)])),
    ("32734-08.html", Do(1, &[SetCond(3)])),
    ("32734-09.html", Do(1, &[SetCond(4)])),
];

const KILL_NPCS: &[i32] = &[
    22746, 22747, 22748, 22749, 22750, 22751, 22752, 22753, 22754, 22755, 22756, 22757, 22758,
    22759, 22760, 22761, 22762, 22763, 22764, 22765,
];

pub struct Q00453NotStrongEnoughAlone;

impl QuestScript for Q00453NotStrongEnoughAlone {
    fn id(&self) -> i32 {
        453
    }

    fn name(&self) -> &'static str {
        "Q00453_NotStrongEnoughAlone"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00453_NotStrongEnoughAlone"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KLEMIS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KLEMIS]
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

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if let Some(answer) = ctx.done_today("32734-02.htm") {
            return Some(answer);
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "32734-01.htm",
            (_, 1) if ctx.is_started() => "32734-10.html",
            (_, 2) if ctx.is_started() => "32734-11.html",
            (_, 3) if ctx.is_started() => "32734-12.html",
            (_, 4) if ctx.is_started() => "32734-13.html",
            (_, _) if ctx.is_started() => {
                let luck = ctx.roll(1000);
                let &(_, item, count) = REWARDS
                    .iter()
                    .find(|(below, ..)| luck < *below)
                    .unwrap_or(&REWARDS[0]);
                ctx.give_items(item, count);
                ctx.exit_quest_type(QuestType::Daily, true);
                "32734-14.html"
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, false) {
            if !ctx.check_if_in_range(player, range, false) {
                continue;
            }
            ctx.retarget(player);
            let Some(&(kinds, needed)) = hunt(ctx) else {
                continue;
            };
            let id = ctx.npc_id;
            let Some(&(kind, _)) = kinds
                .iter()
                .find(|(young, elder)| *young == id || *elder == id)
            else {
                continue;
            };
            let counter = format!("count_{kind}");
            let killed = ctx.get_int(&counter);
            if killed < needed {
                ctx.set_var(&counter, (killed + 1).to_string());
                ctx.play_sound(quest_sounds::ITEMGET);
            }
            ctx.send_npc_log_list();
            if kinds
                .iter()
                .all(|(kind, _)| ctx.get_int(&format!("count_{kind}")) >= needed)
            {
                ctx.set_cond(5, true);
            }
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        hunt(ctx).map_or_else(Vec::new, |(kinds, _)| {
            kinds
                .iter()
                .map(|&(kind, _)| (kind, false, ctx.get_int(&format!("count_{kind}"))))
                .collect()
        })
    }
}
