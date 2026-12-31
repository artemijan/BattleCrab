//! Disparaging The Phantoms (930) — port of
//! `dist/game/data/scripts/quests/Q00930_DisparagingThePhantoms/`: Three or
//! six of the mutated vipers, which the phantoms of the desert call when they
//! fall, for Sporcha, daily, from 99 after "Kefensis' Illusion", with the
//! Blackbird Clan's trust. F237: the larger mission was offered to those the
//! clan trusts least. F176 on the start button. F237: the larger missions
//! could be taken by a forged button, or changed for another once under way.

use crate::game_loop::quests::tables::{
    Cond::{FactionLevel, Finished, MinLevel},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::faction_daily::{Missions, NO_BONUS};
use data::enums::Faction;
use network::server_packets::quest_sounds;

const SPORCHA: i32 = 34230;
const VIPER: i32 = 23389;
const VIPER_CHERKIA: i32 = 23796;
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
const VIPE: [i32; 2] = [23389, 23796];
const BASIC_SUPPLY_BOX: i32 = 47356;
const INTERMEDIATE_SUPPLY_BOX: i32 = 47357;
const ADVANCED_SUPPLY_BOX: i32 = 47358;
const MIN_LEVEL: i32 = 99;

const KILLED: &str = "killed_23389";

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34230-00.htm"),
    (Finished("Q10457_KefensisIllusion"), "34230-00.htm"),
    (FactionLevel(Faction::BlackbirdClan, 4), "34230-00.htm"),
];

/// The missions, and what they pay.
const MISSIONS: Missions = Missions {
    faction: Faction::BlackbirdClan,
    npc: SPORCHA,
    payer: SPORCHA,
    larger_from: &[5],
    min_level: MIN_LEVEL,
    boxes: [
        BASIC_SUPPLY_BOX,
        INTERMEDIATE_SUPPLY_BOX,
        ADVANCED_SUPPLY_BOX,
    ],
    exp: 12_113_489_880,
    sp: 12_113_460,
    bonus: NO_BONUS,
};

pub struct Q00930DisparagingThePhantoms;

impl QuestScript for Q00930DisparagingThePhantoms {
    fn id(&self) -> i32 {
        930
    }

    fn name(&self) -> &'static str {
        "Q00930_DisparagingThePhantoms"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00930_DisparagingThePhantoms"
    }

    fn start_npcs(&self) -> &[i32] {
        &[SPORCHA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[SPORCHA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[
            23389,
            23796,
            VIPER,
            VIPER_CHERKIA,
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
        ]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        MISSIONS.on_event(ctx, event)
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        MISSIONS.on_talk(ctx)
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if ctx.cond() < 2
            || !ctx.in_range_of_npc(ctx.player, ctx.world.cfg.character.alt_party_range, true)
        {
            return;
        }
        if !VIPE.contains(&ctx.npc_id) {
            let called = if ctx.roll(100) < 25 {
                VIPER
            } else if ctx.roll(100) < 25 {
                VIPER_CHERKIA
            } else {
                return;
            };
            let Some((x, y, z, _)) = ctx.npc_location(ctx.npc) else {
                return;
            };
            if let Some(mob) = ctx.add_spawn(called, (x, y, z, 0), true, 120_000, 0) {
                let player = ctx.player;
                ctx.npc_attack_player_desire(mob, player);
            }
            return;
        }
        let cond = ctx.cond();
        if cond > 3 || ctx.roll(100) >= 25 {
            return;
        }
        let killed = ctx.get_int(KILLED) + 1;
        ctx.set_var(KILLED, killed.to_string());
        // Java plays the item sound for every one, and the step's on top
        // at the last.
        ctx.play_sound(quest_sounds::ITEMGET);
        if killed >= (cond - 1) * 3 {
            ctx.set_cond(cond + 2, true);
        }
        ctx.send_npc_log_list();
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if ctx.cond() < 2 {
            return Vec::new();
        }
        vec![(VIPER, false, ctx.get_int(KILLED))]
    }
}
