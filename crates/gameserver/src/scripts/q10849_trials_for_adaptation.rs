//! Trials For Adaptation (10849) — port of
//! `dist/game/data/scripts/quests/Q10849_TrialsForAdaptation/`: 1,500 ladles
//! of the day's energy and 500 of the night's from the Garden of Spirits, then
//! a word with its four masters, for Ferin's spellbook, once, from 102 for
//! those the Unworldly Visitors trust. F176 on the start button. F237: the
//! garden's buttons worked at any step.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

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
        &[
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
        ]
    }

    fn quest_items(&self) -> &[i32] {
        &[ENERGY_LADEL_WITH_THE_DAYS, ENERGY_LADEL_WITH_THE_NIGHTS]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || ctx.faction_level(Faction::UnworldlyVisitors) < 6)
            .then(|| "34054-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34054-02.htm" | "34054-03.htm" | "34238-03.html" | "34239-03.html"
            | "34055-03.html" | "34056-03.html" => {}
            "34054-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34054-07.html" if ctx.is_cond(2) => {
                ctx.set_cond(3, true);
            }
            "34238-02.html" if ctx.is_cond(3) => {
                ctx.set_cond(4, true);
            }
            "34239-02.html" if ctx.is_cond(4) => {
                ctx.set_cond(5, true);
            }
            "34055-02.html" if ctx.is_cond(5) => {
                ctx.set_cond(6, true);
            }
            "34056-02.html" if ctx.is_cond(6) => {
                ctx.set_cond(7, true);
            }
            "34054-10.html" if ctx.is_cond(7) => {
                ctx.give_items(RUNE_STONE, 1);
                ctx.give_items(SPELLBOOK_WING_HOUND, 1);
                ctx.add_exp_and_sp(444_428_559_000, 444_427_200);
                ctx.exit_quest(false, true);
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
            (FERIN, _) if ctx.is_created() => "34054-01.htm",
            (FERIN, 1) if ctx.is_started() => "34054-05.html",
            (FERIN, 2) if ctx.is_started() => "34054-06.html",
            (FERIN, 3) if ctx.is_started() => "34054-07.html",
            (FERIN, 7) if ctx.is_started() => "34054-09.html",
            (EUBINA, 3) if ctx.is_started() => "34238-01.html",
            (EUBINA, 4) if ctx.is_started() => "34238-03.html",
            (ROTOEH, 4) if ctx.is_started() => "34239-01.html",
            (ROTOEH, 5) if ctx.is_started() => "34239-03.html",
            (CYPHONA, 5) if ctx.is_started() => "34055-01.html",
            (CYPHONA, 6) if ctx.is_started() => "34055-03.html",
            (BELAS, 6) if ctx.is_started() => "34056-01.html",
            (BELAS, 7) if ctx.is_started() => "34056-03.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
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
