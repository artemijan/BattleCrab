//! Small scenes — port of `ai/areas/KeucereusAllianceBase/GeneralDilios`,
//! `ai/areas/Rune/AltarOfSacrifice` and
//! `ai/areas/WharfGludioAirships/ZealotOfShilen`.

use crate::game_loop::npc::npc_template;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const NPC_SHOUT: i32 = 23;

const DILIOS: i32 = 32549;
const DILIOS_GUARD: i32 = 32619;
const STABBING_THREE_TIMES: i32 = 1_800_704;
const SPREAD_THE_WORD: [i32; 3] = [1_800_695, 1_800_698, 1_800_700];

const IMMARIEL: i32 = 19478;
const JENNAS_GUARD: i32 = 33887;
const GIGGLE: i32 = 33812;
/// What is said at the Altar of Sacrifice, by whom and when.
const AT_THE_ALTAR: [(i32, i32, u64); 13] = [
    (GIGGLE, 1_802_353, 10_000),
    (IMMARIEL, 1_802_354, 25_000),
    (JENNAS_GUARD, 1_802_379, 35_000),
    (GIGGLE, 1_802_355, 37_000),
    (GIGGLE, 1_802_356, 42_000),
    (IMMARIEL, 1_802_357, 52_000),
    (IMMARIEL, 1_802_358, 57_000),
    (GIGGLE, 1_802_348, 87_000),
    (JENNAS_GUARD, 1_802_379, 97_000),
    (IMMARIEL, 1_802_349, 99_000),
    (GIGGLE, 1_802_350, 109_000),
    (IMMARIEL, 1_802_351, 119_000),
    (IMMARIEL, 1_802_352, 126_000),
];

/// General Dilios has his guard stab the air every minute, and every seventh
/// speaks to the world; the three at the altar talk among themselves.
pub struct AreaScenes;

impl QuestScript for AreaScenes {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "AreaScenes"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn spawn_npcs(&self) -> &[i32] {
        &[DILIOS]
    }

    fn creature_see_npcs(&self) -> &[i32] {
        &[JENNAS_GUARD]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.add_timer("COMMAND 0", 60_000, ctx.npc, 0);
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        if ctx.player != 0 && !ctx.has_timer("TALK", ctx.npc, 0) {
            ctx.add_timer("TALK", 3000, ctx.npc, 0);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        let (event, n) = event.split_once(' ').unwrap_or((event, "0"));
        let n: usize = n.parse().unwrap_or(0);
        match event {
            "COMMAND" if n < 6 => {
                ctx.npc_say(STABBING_THREE_TIMES);
                ctx.add_timer("STAB 0", 3400, npc, 0);
                ctx.add_timer(&format!("COMMAND {}", n + 1), 60_000, npc, 0);
            }
            "COMMAND" => {
                let line = SPREAD_THE_WORD[ctx.roll(3) as usize];
                ctx.npc_say_typed(npc, NPC_SHOUT, line);
                ctx.add_timer("COMMAND 0", 60_000, npc, 0);
            }
            "STAB" => {
                for guard in ctx.world.npcs_with_id(DILIOS_GUARD).to_vec() {
                    ctx.npc_social_action(guard, 4);
                }
                if n < 2 {
                    ctx.add_timer(&format!("STAB {}", n + 1), 1500, npc, 0);
                }
            }
            "TALK" => {
                for (i, (_, _, when)) in AT_THE_ALTAR.iter().enumerate() {
                    ctx.add_timer(&format!("LINE {i}"), *when, npc, 0);
                }
                ctx.add_timer("TALK", 135_000, npc, 0);
            }
            _ => {
                let (who, line, _) = AT_THE_ALTAR[n];
                if let Some(&who) = ctx.world.npcs_with_id(who).first() {
                    ctx.npc_say_of(who, line);
                }
            }
        }
    }
}

const ZEALOT: i32 = 18782;
const WHARF_PATROL: [i32; 2] = [32628, 32629];

/// The patrol of the airship wharf looks for monsters every ten seconds.
pub struct ZealotOfShilen;

impl QuestScript for ZealotOfShilen {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "ZealotOfShilen"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/WharfGludioAirships/ZealotOfShilen"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &WHARF_PATROL
    }

    fn spawn_npcs(&self) -> &[i32] {
        &[ZEALOT, WHARF_PATROL[0], WHARF_PATROL[1]]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.npc_is_attacking(ctx.npc) {
            return Some("32628-01.html".to_string());
        }
        Some(format!("{}.html", ctx.npc_id))
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if ctx.npc_id == ZEALOT {
            ctx.npc_set_random_walking(npc, false);
            return;
        }
        ctx.npc_set_invul(npc, true);
        ctx.npc_stay_put(npc);
        ctx.add_repeating_timer("WATCH", 10_000, npc, 0);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, _event: &str) {
        let npc = ctx.npc;
        if ctx.npc_is_attacking(npc) || ctx.is_oid_dead(npc) {
            return;
        }
        let Some((x, y, ..)) = ctx.npc_location(npc) else {
            return;
        };
        let mut nearest: Option<(f64, i32)> = None;
        for other in ctx.visible_npcs(npc, None) {
            if ctx.is_oid_dead(other)
                || !npc_template(ctx.world, other).is_some_and(|t| t.is_monster())
            {
                continue;
            }
            let Some((ox, oy, ..)) = ctx.npc_location(other) else {
                continue;
            };
            let away = f64::from(ox - x).hypot(f64::from(oy - y));
            if nearest.is_none_or(|(d, _)| away < d) {
                nearest = Some((away, other));
            }
        }
        if let Some((_, prey)) = nearest {
            ctx.npc_set_running(npc);
            ctx.npc_add_damage_hate(npc, prey, 0.0, 999.0);
            ctx.seed_npc_attack(npc, prey);
        }
    }
}
