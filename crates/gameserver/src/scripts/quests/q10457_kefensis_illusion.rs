//! Kefensis Illusion (10457) — port of
//! `dist/game/data/scripts/quests/Q10457_KefensisIllusion/`: the three signs
//! of Kefensis in the desert of Hellbound for Devianne: a thirst, a viper's
//! shape, and the viper itself, once, from 99 with the Blackbird Clan's trust
//! after "Elikia's Letter". F176 on the start button. F237: the pay was there
//! for the button alone.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{FactionLevel, Finished, MinLevel},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{Adena, ExpSp, Finish},
    TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use data::enums::Faction;

const DEVIANNE: i32 = 31590;
const VIPER: i32 = 23389;
const SMAUG: i32 = 23384;
const LUNATIKAN: i32 = 23385;
const JABBERWOK: i32 = 23386;
const KANZAROTH: i32 = 23387;
const KANDILOTH: i32 = 23388;
const GARION: i32 = 23395;
const GARION_NETI: i32 = 23396;
const DESERT_WENDIGO: i32 = 23397;
const KORAZA: i32 = 23398;
const BEND_BEETLE: i32 = 23399;
const DESERT_THIRST: (i32, i32) = (16697, 1);
const MIN_LEVEL: i32 = 99;

const VIPER_MS: u64 = 120_000;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "31590-00.htm"),
    (Finished("Q10455_ElikiasLetter"), "31590-00.htm"),
    (FactionLevel(Faction::BlackbirdClan, 4), "31590-00.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("31590-02.htm", Show),
    ("31590-03.htm", Show),
    ("31590-04.htm", Accept),
    (
        "31590-07.html",
        Do(
            4,
            &[Adena(2_373_300), ExpSp(3_876_316_782, 9_303_137), Finish],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "31590-01.htm"),
    (ANY, At(4), "31590-06.html"),
    (ANY, Started, "31590-05.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

const KILL_NPCS: &[i32] = &[
    VIPER,
    SMAUG,
    LUNATIKAN,
    JABBERWOK,
    KANZAROTH,
    KANDILOTH,
    GARION,
    GARION_NETI,
    DESERT_WENDIGO,
    KORAZA,
    BEND_BEETLE,
];

pub struct Q10457KefensisIllusion;

impl QuestScript for Q10457KefensisIllusion {
    fn id(&self) -> i32 {
        10457
    }

    fn name(&self) -> &'static str {
        "Q10457_KefensisIllusion"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10457_KefensisIllusion"
    }

    fn start_npcs(&self) -> &[i32] {
        &[DEVIANNE]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[DEVIANNE]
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
        if !ctx.has_qs() {
            return;
        }
        if !ctx.is_started()
            || !ctx.in_range_of_npc(ctx.player, ctx.world.cfg.character.alt_party_range, true)
            || ctx.roll(100) >= 25
        {
            return;
        }
        let (npc, player) = (ctx.npc, ctx.player);
        let viper = ctx.npc_id == VIPER;
        match ctx.cond() {
            1 if !viper => {
                ctx.npc_cast(npc, player, DESERT_THIRST.0, DESERT_THIRST.1);
                ctx.set_cond(2, true);
            }
            step @ (2 | 3) if !viper => {
                let Some((x, y, z, _)) = ctx.npc_location(npc) else {
                    return;
                };
                if let Some(mob) = ctx.add_spawn(VIPER, (x, y, z, 0), true, VIPER_MS, 0) {
                    ctx.npc_add_damage_hate(mob, player, 0.0, 5.0);
                    ctx.npc_attack_desire(mob, player);
                }
                if step == 2 {
                    ctx.set_cond(3, true);
                }
            }
            3 => ctx.set_cond(4, true),
            _ => {}
        }
    }
}
