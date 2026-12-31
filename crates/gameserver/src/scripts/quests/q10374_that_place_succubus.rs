//! That Place Succubus (10374) — port of
//! `dist/game/data/scripts/quests/Q10374_ThatPlaceSuccubus/`: the phantoms of
//! the succubi counted for Zenya, with the party, after a word with Agnes,
//! once, from 80 on the third class. F176 on the start button.

use crate::game_loop::quests::tables::{
    Button,
    Cond::MinLevel,
    Press::{Accept, Do, Show},
    StartRule,
    Step::SetCond,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use network::server_packets::quest_sounds;

const ANDREI: i32 = 31292;
const AGNES: i32 = 31588;
const ZENYA: i32 = 32140;
const ADENA: (i32, i64) = (57, 500_560);
const EXP_REWARD: i32 = 23_747_100;
const SP_REWARD: i32 = 5699;
const MIN_LEVEL: i32 = 80;
const PHANTOM_SOLIDER: i32 = 23186;
const PHANTOM_WARRIOR: i32 = 23187;
const PHANTOM_ARCHER: i32 = 23188;
const PHANTOM_SHAMAN: i32 = 23189;
const PHANTOM_MARTYR: i32 = 23190;
const THANK_YOU_WITH_YOUR_HELP_WE_WERE_ABLE_TO_SURVIVE_A_GREAT_CRISIS: i32 = 537_451;

const HUNT: [(i32, i32); 5] = [
    (PHANTOM_SOLIDER, 15),
    (PHANTOM_WARRIOR, 10),
    (PHANTOM_ARCHER, 5),
    (PHANTOM_SHAMAN, 5),
    (PHANTOM_MARTYR, 5),
];

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "noLevel.html")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("31292-02.htm", Show),
    ("31292-04.html", Show),
    ("31588-03.html", Show),
    ("31292-03.htm", Accept),
    ("31588-02.html", Do(1, &[SetCond(2)])),
    ("32140-02.html", Do(2, &[SetCond(3)])),
];

pub struct Q10374ThatPlaceSuccubus;

impl QuestScript for Q10374ThatPlaceSuccubus {
    fn id(&self) -> i32 {
        10374
    }

    fn name(&self) -> &'static str {
        "Q10374_ThatPlaceSuccubus"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10374_ThatPlaceSuccubus"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ANDREI]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ANDREI, AGNES, ZENYA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[
            PHANTOM_SOLIDER,
            PHANTOM_WARRIOR,
            PHANTOM_ARCHER,
            PHANTOM_SHAMAN,
            PHANTOM_MARTYR,
        ]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        // Java turns away all but the third class at Zenya before it looks at
        // the quest's state.
        if ctx.npc_id == ZENYA && !ctx.is_in_category("FOURTH_CLASS_GROUP") {
            return Some("noClass.html".to_string());
        }
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (ANDREI, _) if ctx.is_created() => "31292-01.htm",
            (ANDREI, 1) if ctx.is_started() => "31292-04.html",
            (ANDREI, 2) if ctx.is_started() => "31292-04.html",
            (AGNES, 1) if ctx.is_started() => "31588-01.html",
            (AGNES, 2) if ctx.is_started() => "31588-03.html",
            (ZENYA, 2) if ctx.is_started() => "32140-01.html",
            (ZENYA, 3) if ctx.is_started() => "32140-04.html",
            (ZENYA, 4) if ctx.is_started() => {
                ctx.give_items(ADENA.0, ADENA.1);
                ctx.add_exp_and_sp(EXP_REWARD.into(), SP_REWARD.into());
                let npc = ctx.npc;
                ctx.npc_say_known_of(
                    npc,
                    THANK_YOU_WITH_YOUR_HELP_WE_WERE_ABLE_TO_SURVIVE_A_GREAT_CRISIS,
                );
                ctx.exit_quest(false, true);
                "32140-03.html"
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.retarget_random_party_member(3, 3) {
            return;
        }
        let id = ctx.npc_id;
        let Some(&(_, needed)) = HUNT.iter().find(|(mob, _)| *mob == id) else {
            return;
        };
        let killed = ctx.get_int(&id.to_string());
        if killed < needed {
            ctx.set_var(&id.to_string(), (killed + 1).to_string());
            ctx.play_sound(quest_sounds::ITEMGET);
        }
        ctx.send_npc_log_list();
        if HUNT
            .iter()
            .all(|(mob, needed)| ctx.get_int(&mob.to_string()) >= *needed)
        {
            ctx.set_cond(4, true);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log_each(ctx, 3, &HUNT.map(|(mob, _)| mob))
    }
}
