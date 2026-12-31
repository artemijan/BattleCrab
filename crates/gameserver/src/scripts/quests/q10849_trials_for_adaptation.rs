//! Trials For Adaptation (10849) — port of
//! `dist/game/data/scripts/quests/Q10849_TrialsForAdaptation/`: 1,500 ladles
//! of the day's energy and 500 of the night's from the Garden of Spirits, then
//! a word with its four masters, for Ferin's spellbook, once, from 102 for
//! those the Unworldly Visitors trust. F176 on the start button. F237: the
//! garden's buttons worked at any step.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{FactionLevel, MinLevel},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, Give, SetCond},
    TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use data::enums::Faction;
use network::server_packets::quest_sounds;

const FERIN: i32 = 34054;
const EUBINA: i32 = 34238;
const ROTOEH: i32 = 34239;
const CYPHONA: i32 = 34055;
const BELAS: i32 = 34056;
const KERBEROS_LAGER_N: i32 = 23550;
const KERBEROS_LAGER: i32 = 23541;
const KERBEROS_FORT_N: i32 = 23551;
const KERBEROS_FORT: i32 = 23542;
const KERBEROS_NERO_N: i32 = 23552;
const KERBEROS_NERO: i32 = 23543;
const FURY_SYLPH_BARRENA_N: i32 = 23553;
const FURY_SYLPH_BARRENA: i32 = 23544;
const FURY_SYLPH_TEMPTRESS_N: i32 = 23555;
const FURY_SYLPH_TEMPTRESS: i32 = 23546;
const FURY_SYLPH_PURKA_N: i32 = 23556;
const FURY_SYLPH_PURKA: i32 = 23547;
const FURY_KERBEROS_LEGER_N: i32 = 23557;
const FURY_KERBEROS_LEGER: i32 = 23545;
const FURY_KERBEROS_NERO_N: i32 = 23558;
const FURY_KERBEROS_NERO: i32 = 23549;
const ENERGY_LADEL_WITH_THE_DAYS: i32 = 47189;
const ENERGY_LADEL_WITH_THE_NIGHTS: i32 = 47190;
const RUNE_STONE: i32 = 39738;
const SPELLBOOK_WING_HOUND: i32 = 47152;
const MIN_LEVEL: i32 = 102;

const DAYS: i64 = 1500;
const NIGHTS: i64 = 500;
const BY_NIGHT: [i32; 8] = [
    KERBEROS_LAGER_N,
    KERBEROS_FORT_N,
    KERBEROS_NERO_N,
    FURY_SYLPH_BARRENA_N,
    FURY_SYLPH_TEMPTRESS_N,
    FURY_SYLPH_PURKA_N,
    FURY_KERBEROS_LEGER_N,
    FURY_KERBEROS_NERO_N,
];

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34054-00.htm"),
    (FactionLevel(Faction::UnworldlyVisitors, 6), "34054-00.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("34054-02.htm", Show),
    ("34054-03.htm", Show),
    ("34238-03.html", Show),
    ("34239-03.html", Show),
    ("34055-03.html", Show),
    ("34056-03.html", Show),
    ("34054-04.htm", Accept),
    ("34054-07.html", Do(2, &[SetCond(3)])),
    ("34238-02.html", Do(3, &[SetCond(4)])),
    ("34239-02.html", Do(4, &[SetCond(5)])),
    ("34055-02.html", Do(5, &[SetCond(6)])),
    ("34056-02.html", Do(6, &[SetCond(7)])),
    (
        "34054-10.html",
        Do(
            7,
            &[
                Give(RUNE_STONE, 1),
                Give(SPELLBOOK_WING_HOUND, 1),
                ExpSp(444_428_559_000, 444_427_200),
                Finish,
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (FERIN, Created, "34054-01.htm"),
    (FERIN, At(1), "34054-05.html"),
    (FERIN, At(2), "34054-06.html"),
    (FERIN, At(3), "34054-07.html"),
    (FERIN, At(7), "34054-09.html"),
    (EUBINA, At(3), "34238-01.html"),
    (EUBINA, At(4), "34238-03.html"),
    (ROTOEH, At(4), "34239-01.html"),
    (ROTOEH, At(5), "34239-03.html"),
    (CYPHONA, At(5), "34055-01.html"),
    (CYPHONA, At(6), "34055-03.html"),
    (BELAS, At(6), "34056-01.html"),
    (BELAS, At(7), "34056-03.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

const KILL_NPCS: &[i32] = &[
    KERBEROS_LAGER,
    KERBEROS_LAGER_N,
    KERBEROS_FORT,
    KERBEROS_FORT_N,
    KERBEROS_NERO,
    KERBEROS_NERO_N,
    FURY_SYLPH_BARRENA,
    FURY_SYLPH_BARRENA_N,
    FURY_SYLPH_TEMPTRESS,
    FURY_SYLPH_TEMPTRESS_N,
    FURY_SYLPH_PURKA,
    FURY_SYLPH_PURKA_N,
    FURY_KERBEROS_LEGER,
    FURY_KERBEROS_LEGER_N,
    FURY_KERBEROS_NERO,
    FURY_KERBEROS_NERO_N,
];

pub struct Q10849TrialsForAdaptation;

impl QuestScript for Q10849TrialsForAdaptation {
    fn id(&self) -> i32 {
        10849
    }

    fn name(&self) -> &'static str {
        "Q10849_TrialsForAdaptation"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10849_TrialsForAdaptation"
    }

    fn start_npcs(&self) -> &[i32] {
        &[FERIN]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[FERIN, EUBINA, ROTOEH, CYPHONA, BELAS]
    }

    fn kill_npcs(&self) -> &[i32] {
        KILL_NPCS
    }

    fn quest_items(&self) -> &[i32] {
        &[ENERGY_LADEL_WITH_THE_DAYS, ENERGY_LADEL_WITH_THE_NIGHTS]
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
        let range = ctx.world.cfg.character.alt_party_range;
        if !ctx.is_cond(1) || !ctx.in_range_of_npc(ctx.player, range, true) {
            return;
        }
        if ctx.roll(100) < 99 {
            let ladle = if BY_NIGHT.contains(&ctx.npc_id) {
                ENERGY_LADEL_WITH_THE_NIGHTS
            } else {
                ENERGY_LADEL_WITH_THE_DAYS
            };
            ctx.give_items(ladle, 1);
            ctx.play_sound(quest_sounds::ITEMGET);
        }
        if ctx.quest_items_count(ENERGY_LADEL_WITH_THE_DAYS) >= DAYS
            && ctx.quest_items_count(ENERGY_LADEL_WITH_THE_NIGHTS) >= NIGHTS
        {
            ctx.set_cond(2, true);
        }
    }
}
