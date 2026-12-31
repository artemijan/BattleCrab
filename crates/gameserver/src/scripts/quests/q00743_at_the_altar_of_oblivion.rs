use crate::game_loop::quests::tables::{
    ANY, Button,
    Cond::{FactionLevel, Finished, MinLevel},
    DONE_FOR_TODAY,
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, FactionPoints, FinishDaily, Give},
    TalkPage,
    When::{At, Created, DoneToday, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use data::enums::Faction;

const FERIN: i32 = 34054;
pub(in crate::scripts) const HARPE: i32 = 23561;
pub(in crate::scripts) const HARPE1: i32 = 23562;
pub(in crate::scripts) const KERBEROS_LAGER_N: i32 = 23550;
pub(in crate::scripts) const KERBEROS_LAGER: i32 = 23541;
pub(in crate::scripts) const KERBEROS_FORT_N: i32 = 23551;
pub(in crate::scripts) const KERBEROS_FORT: i32 = 23542;
pub(in crate::scripts) const KERBEROS_NERO_N: i32 = 23552;
pub(in crate::scripts) const KERBEROS_NERO: i32 = 23543;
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
pub(in crate::scripts) const MONSTERS: [i32; 18] = [
    HARPE,
    HARPE1,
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
const ESSENCE_OF_EVIL_THOUGHTS: i32 = 48006;
const WIND_CRYSTAL: i32 = 47259;
const MIN_LEVEL: i32 = 102;

const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34054-00.htm"),
    (Finished("Q10832_EnergyOfSadnessAndAnger"), "34054-00.htm"),
    (FactionLevel(Faction::UnworldlyVisitors, 4), "34054-00.htm"),
];

const BUTTONS: &[Button] = &[
    ("34054-02.htm", Show),
    ("34054-03.htm", Show),
    ("34054-04.htm", Accept),
    (
        "34054-07.html",
        Do(
            2,
            &[
                Give(WIND_CRYSTAL, 3),
                ExpSp(5_555_356_987, 5_555_340),
                FactionPoints(Faction::UnworldlyVisitors, 100),
                FinishDaily,
            ],
        ),
    ),
];

const TALK: &[TalkPage] = &[
    (ANY, DoneToday, DONE_FOR_TODAY),
    (ANY, Created, "34054-01.htm"),
    (ANY, At(1), "34054-05.html"),
    (ANY, Started, "34054-06.html"),
];

pub struct Q00743AtTheAltarOfOblivion;

impl QuestScript for Q00743AtTheAltarOfOblivion {
    fn id(&self) -> i32 {
        743
    }

    fn name(&self) -> &'static str {
        "Q00743_AtTheAltarOfOblivion"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00743_AtTheAltarOfOblivion"
    }

    fn start_npcs(&self) -> &[i32] {
        &[FERIN]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[FERIN]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[ESSENCE_OF_EVIL_THOUGHTS]
    }

    fn item_add_items(&self) -> &[i32] {
        &[ESSENCE_OF_EVIL_THOUGHTS]
    }

    /// The kill moves the step itself; this covers the essence got any other
    /// way.
    fn on_item_add(&self, ctx: &mut QuestCtx, _item_id: i32) {
        kills::advance_holding(ctx, 1, ESSENCE_OF_EVIL_THOUGHTS, 1);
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
        if !ctx.is_cond(1) {
            return;
        }
        let harpe = match ctx.npc_id {
            HARPE | HARPE1 => {
                if ctx.roll(100) < 15 {
                    ctx.give_items(ESSENCE_OF_EVIL_THOUGHTS, 1);
                    ctx.set_cond(2, true);
                }
                return;
            }
            KERBEROS_LAGER_N..=FURY_KERBEROS_NERO_N => HARPE,
            _ => HARPE1,
        };
        if ctx.roll(100) >= 2 {
            return;
        }
        let Some((x, y, z, _)) = ctx.npc_location(ctx.npc) else {
            return;
        };
        if let Some(mob) = ctx.add_spawn(harpe, (x, y, z, 0), true, 120_000, 0) {
            let player = ctx.player;
            ctx.npc_attack_player_desire(mob, player);
        }
    }
}
