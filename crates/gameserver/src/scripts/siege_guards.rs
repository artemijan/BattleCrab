//! The guards of the castles and their mercenaries — the castle half of
//! `ai/others/SiegeGuards.java`; that of the fortresses goes with them.
//! Whom they go for is in `npc/ai/think.rs`, and that they leave when the
//! siege is over in `siege/mod.rs`; here is how they stand, and that they
//! bear no grudge against the defenders of another castle.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::siege::{active_siege_guard_castle, is_siege_defender};
use crate::model::npc::AggroList;

const GUARDS: [i32; 197] = [
    35010, 35011, 35012, 35013, 35014, 35015, 35016, 35017, 35018, 35019, 35020, 35021, 35022,
    35023, 35024, 35025, 35026, 35027, 35028, 35029, 35030, 35031, 35032, 35033, 35034, 35035,
    35036, 35037, 35038, 35039, 35040, 35041, 35042, 35043, 35044, 35045, 35046, 35047, 35048,
    35049, 35050, 35051, 35052, 35053, 35054, 35055, 35056, 35057, 35058, 35059, 35060, 35061,
    35064, 35065, 35066, 35067, 35068, 35069, 35071, 35072, 35079, 35080, 35081, 35082, 35083,
    35084, 35085, 35092, 35093, 35094, 35106, 35107, 35108, 35109, 35110, 35111, 35113, 35114,
    35121, 35122, 35123, 35124, 35125, 35126, 35127, 35134, 35135, 35136, 35150, 35151, 35152,
    35153, 35155, 35156, 35163, 35164, 35165, 35166, 35167, 35168, 35169, 35176, 35177, 35178,
    35192, 35193, 35194, 35195, 35197, 35198, 35205, 35206, 35207, 35208, 35209, 35210, 35211,
    35218, 35219, 35220, 35234, 35239, 35240, 35248, 35249, 35250, 35251, 35252, 35253, 35254,
    35261, 35262, 35263, 35264, 35265, 35280, 35281, 35282, 35283, 35284, 35285, 35287, 35288,
    35295, 35296, 35297, 35298, 35299, 35300, 35301, 35308, 35309, 35310, 35324, 35325, 35326,
    35327, 35328, 35330, 35339, 35340, 35341, 35343, 35350, 35351, 35352, 35353, 35354, 35475,
    35477, 35480, 35484, 35486, 35487, 35488, 35489, 35490, 35497, 35498, 35499, 35500, 35501,
    35516, 35517, 35518, 35519, 35520, 35522, 35531, 35532, 35533, 35535, 35542, 35543, 35544,
    35545, 35546,
];
/// `Player.getSiegeState()` of a defender.
const DEFENDER_SIDE: u8 = 2;

pub struct SiegeGuards;

impl QuestScript for SiegeGuards {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "SiegeGuards"
    }

    fn html_dir(&self) -> &'static str {
        "ai/others"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn spawn_npcs(&self) -> &[i32] {
        &GUARDS
    }

    fn attack_npcs(&self) -> &[i32] {
        &GUARDS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    /// None walks about; only swordsmen and pikemen leave their place.
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.npc_stay_put(ctx.npc);
        let template = ctx.world.data.npc_data.get(ctx.npc_id);
        if template.is_some_and(|t| !matches!(t.base_attack_type.as_str(), "SWORD" | "POLE")) {
            ctx.npc_set_immobilized(ctx.npc, true);
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let (npc, player) = (ctx.npc, ctx.player);
        let side = ctx
            .world
            .objects
            .get_component::<crate::model::Player>(&player)
            .map_or(0, |p| p.siege_state);
        let ours = active_siege_guard_castle(ctx.world, npc)
            .is_some_and(|castle| is_siege_defender(ctx.world, castle, player));
        if side == DEFENDER_SIDE && !ours {
            let hates = ctx.world.objects.get_component_mut::<AggroList>(&npc);
            if let Some(info) = hates.and_then(|a| a.0.get_mut(&player)) {
                info.hate = 0.0;
            }
        }
    }
}
