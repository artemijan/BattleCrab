//! The fortress NPCs with a script of their own — ports of `ai/others/
//! {FortressSiegeManager, FortressArcherCaptain, SupportUnitCaptain,
//! CastleAmbassador, Ballista}`. The foreman, the logistics officer and the
//! doormen are in [`crate::game_loop::fort::console`].

use crate::game_loop::clans;
use crate::game_loop::fort::{self, Registration};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::ai::others::castle_services::court_talisman;
use crate::scripts::ai::others::page_by;
use data::model::clan::{CL_MEMBER_FAME, CS_MANAGE_SIEGE};
use data::model::fort::{Fort, STATE_CONTRACTED, STATE_INDEPENDENT, STATE_UNDECIDED};
use network::server_packets::{SmParam, sm_ids};

/// `npc.getFort().getResidenceId()`.
pub(in crate::scripts) fn fort_id(ctx: &QuestCtx) -> Option<i32> {
    fort::console::fort_of_npc(ctx.world, ctx.npc)
}

fn npc_fort<'a>(ctx: &'a QuestCtx) -> Option<&'a Fort> {
    ctx.world.forts.get(&fort_id(ctx)?)
}

/// The player's clan holds this NPC's fortress.
pub(in crate::scripts) fn owns_fort_of_npc(ctx: &QuestCtx) -> bool {
    npc_fort(ctx).is_some_and(|f| f.owner_id != 0 && ctx.is_owning_clan(f.owner_id))
}

// ---------------------------------------------------------------------------
// FortressSiegeManager
// ---------------------------------------------------------------------------

/// The suspicious merchant, who takes the attackers' names.
pub struct FortressSiegeManager;

const MERCHANTS: [i32; 21] = [
    35659, 35690, 35728, 35759, 35797, 35828, 35859, 35897, 35928, 35966, 36004, 36035, 36073,
    36111, 36142, 36173, 36211, 36249, 36287, 36318, 36356,
];
/// The last two hours before the rebels come take no more names.
const REBELS_NEAR_SECS: i32 = 7200;

fn siege_page(n: i32) -> String {
    format!("FortressSiegeManager-{n:02}.html")
}

fn with_owner(ctx: &QuestCtx, n: i32) -> Option<String> {
    let owner = npc_fort(ctx)?.owner_id;
    let name = clans::clan_name_or_empty(ctx.world, owner);
    Some(ctx.get_htm(&siege_page(n)).replace("%clanName%", &name))
}

fn register(ctx: &mut QuestCtx) -> Option<String> {
    let player = ctx.player;
    let clan_id = clans::clan_of_or_zero(ctx.world, player);
    let Some(clan) = ctx.world.clans.get(&clan_id) else {
        return Some(siege_page(2));
    };
    if owns_fort_of_npc(ctx) {
        return with_owner(ctx, 12);
    }
    if !ctx.has_clan_privilege(CS_MANAGE_SIEGE) {
        return Some(siege_page(10));
    }
    let rules = &ctx.world.data.fort_siege;
    if clan.level < rules.siege_clan_min_level {
        return Some(siege_page(4));
    }
    let fort = npc_fort(ctx)?;
    let (fort_id, state) = (fort.id, fort.state);
    if clan.castle_id != 0 {
        let here = crate::game_loop::space::position::maybe_position(ctx.world, ctx.npc)
            .and_then(|p| ctx.world.data.zone_data.nearest_castle_at(p.x, p.y, p.z));
        if here == Some(clan.castle_id) {
            if state == STATE_CONTRACTED {
                return Some(siege_page(18));
            }
        } else if rules.just_to_territory {
            return Some(siege_page(17));
        }
    }
    let left = fort::seconds_till_rebels(ctx.world, fort_id);
    if left > 0 && left <= REBELS_NEAR_SECS {
        return Some(siege_page(19));
    }
    let answer = match fort::register(ctx.world, player, fort_id, true) {
        Registration::NoClan => 2,
        Registration::NotEnoughAdena => 3,
        Registration::Full => 7,
        Registration::Already => 6,
        Registration::Done => {
            crate::game_loop::helpers::send_sm_to_player(
                ctx.world,
                player,
                sm_ids::YOUR_CLAN_HAS_BEEN_REGISTERED_TO_S1_S_FORTRESS_BATTLE,
                &[SmParam::CastleName(fort_id)],
            );
            5
        }
    };
    Some(siege_page(answer))
}

fn cancel(ctx: &mut QuestCtx) -> Option<String> {
    let clan_id = clans::clan_of_or_zero(ctx.world, ctx.player);
    if clan_id == 0 {
        return Some(siege_page(2));
    }
    if owns_fort_of_npc(ctx) {
        return with_owner(ctx, 12);
    }
    if !ctx.has_clan_privilege(CS_MANAGE_SIEGE) {
        return Some(siege_page(10));
    }
    let fort_id = fort_id(ctx)?;
    let registered = ctx
        .world
        .sieges
        .get(&fort_id)
        .is_some_and(|s| s.is_attacker(clan_id));
    if !registered {
        return Some(siege_page(9));
    }
    fort::remove_attacker(ctx.world, fort_id, clan_id);
    Some(siege_page(8))
}

impl QuestScript for FortressSiegeManager {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "FortressSiegeManager"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/FortressSiegeManager"
    }
    fn start_npcs(&self) -> &[i32] {
        &MERCHANTS
    }
    fn talk_npcs(&self) -> &[i32] {
        &MERCHANTS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &MERCHANTS
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if npc_fort(ctx)?.owner_id == 0 {
            Some("FortressSiegeManager.html".to_string())
        } else {
            with_owner(ctx, 1)
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "FortressSiegeManager-11.html"
            | "FortressSiegeManager-13.html"
            | "FortressSiegeManager-14.html"
            | "FortressSiegeManager-15.html"
            | "FortressSiegeManager-16.html" => Some(event.to_string()),
            "register" => register(ctx),
            "cancel" => cancel(ctx),
            "warInfo" => {
                let attacked = ctx
                    .world
                    .sieges
                    .get(&fort_id(ctx)?)
                    .is_some_and(data::model::siege::Siege::has_attackers);
                Some(siege_page(if attacked { 21 } else { 20 }))
            }
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// FortressArcherCaptain
// ---------------------------------------------------------------------------

/// The npc's first page, and the one for a player it does not serve.
const ARCHER_CAPTAIN_PAGES: [&str; 2] = [
    "FortressArcherCaptain.html",
    "FortressArcherCaptain-01.html",
];

pub struct FortressArcherCaptain;

const ARCHER_CAPTAINS: [i32; 21] = [
    35661, 35692, 35730, 35761, 35799, 35830, 35861, 35899, 35930, 35968, 36006, 36037, 36075,
    36113, 36144, 36175, 36213, 36251, 36289, 36320, 36358,
];

impl QuestScript for FortressArcherCaptain {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "FortressArcherCaptain"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/FortressArcherCaptain"
    }
    fn start_npcs(&self) -> &[i32] {
        &ARCHER_CAPTAINS
    }
    fn talk_npcs(&self) -> &[i32] {
        &ARCHER_CAPTAINS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &ARCHER_CAPTAINS
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(page_by(owns_fort_of_npc(ctx), ARCHER_CAPTAIN_PAGES))
    }
}

// ---------------------------------------------------------------------------
// SupportUnitCaptain
// ---------------------------------------------------------------------------

/// The npc's first page, and the one for a player it does not serve.
const UNIT_CAPTAIN_PAGES: [&str; 2] = ["unitcaptain.html", "unitcaptain-04.html"];

/// Talismans for Knight's Epaulettes, from the court magicians' table. Squad
/// skills end as there: Salvation ships no sub-pledge tree.
pub struct SupportUnitCaptain;

const UNIT_CAPTAINS: [i32; 21] = [
    35662, 35694, 35731, 35763, 35800, 35831, 35863, 35900, 35932, 35970, 36007, 36039, 36077,
    36114, 36145, 36177, 36215, 36253, 36290, 36322, 36360,
];
const EPAULETTE: i32 = 9912;

impl QuestScript for SupportUnitCaptain {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "SupportUnitCaptain"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/SupportUnitCaptain"
    }
    fn start_npcs(&self) -> &[i32] {
        &UNIT_CAPTAINS
    }
    fn talk_npcs(&self) -> &[i32] {
        &UNIT_CAPTAINS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &UNIT_CAPTAINS
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(page_by(owns_fort_of_npc(ctx), UNIT_CAPTAIN_PAGES))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !owns_fort_of_npc(ctx) {
            return Some("unitcaptain-04.html".to_string());
        }
        match event {
            "unitcaptain.html" | "unitcaptain-01.html" => Some(event.to_string()),
            "giveTalisman" => {
                if ctx.quest_items_count(EPAULETTE) < 10 {
                    return Some("unitcaptain-05.html".to_string());
                }
                let band = ctx.roll(100);
                let roll = ctx.roll(if band <= 30 { 100 } else { 46 });
                // The last of the court magicians' common talismans is not here.
                let roll = if band > 30 && roll > 41 { 45 } else { roll };
                ctx.take_items(EPAULETTE, 10);
                ctx.give_items(court_talisman(band, roll), 1);
                Some("unitcaptain-02.html".to_string())
            }
            "squadSkill" => {
                if ctx.is_clan_leader() || ctx.has_clan_privilege(CL_MEMBER_FAME) {
                    ctx.send_sm(sm_ids::THERE_ARE_NO_OTHER_SKILLS_TO_LEARN);
                    None
                } else {
                    Some("unitcaptain-03.html".to_string())
                }
            }
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// CastleAmbassador
// ---------------------------------------------------------------------------

/// The castles' envoys. Who comes and when they leave is the fortress'
/// ([`crate::game_loop::fort`]). F260: the two answers were taken from anybody
/// who sent them; only the leader has them now.
pub struct CastleAmbassador;

const ENVOYS: [i32; 32] = [
    36393, 36394, 36437, 36435, 36395, 36436, 36439, 36441, 36396, 36440, 36444, 36449, 36451,
    36397, 36438, 36442, 36443, 36446, 36398, 36399, 36445, 36448, 36400, 36450, 36401, 36447,
    36453, 36433, 36452, 36454, 36434, 36455,
];

/// `getCastleIdByAmbassador`.
fn castle_of_envoy(ctx: &QuestCtx) -> i32 {
    npc_fort(ctx)
        .and_then(|f| f.spawns.envoys.iter().find(|(s, _)| s.npc_id == ctx.npc_id))
        .map_or(0, |&(_, castle)| castle)
}

impl QuestScript for CastleAmbassador {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "CastleAmbassador"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/CastleAmbassador"
    }
    fn start_npcs(&self) -> &[i32] {
        &ENVOYS
    }
    fn talk_npcs(&self) -> &[i32] {
        &ENVOYS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &ENVOYS
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let page = if !(ctx.is_clan_leader() && owns_fort_of_npc(ctx)) {
            "ambassador-03.html"
        } else if npc_fort(ctx).is_some_and(Fort::is_border) {
            "ambassador-01.html"
        } else {
            "ambassador.html"
        };
        let castle = ctx
            .world
            .castle(castle_of_envoy(ctx))
            .map_or_default(|c| c.name.clone());
        Some(ctx.get_htm(page).replace("%castleName%", &castle))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !(ctx.is_clan_leader() && owns_fort_of_npc(ctx)) {
            return None;
        }
        let (fort_id, state) = npc_fort(ctx).map(|f| (f.id, f.state))?;
        let castle = castle_of_envoy(ctx);
        let page = match (event, state) {
            ("signed", STATE_UNDECIDED) => {
                fort::decide_contract(ctx.world, fort_id, STATE_CONTRACTED, castle);
                "ambassador-05.html"
            }
            ("signed", STATE_INDEPENDENT) => "ambassador-04.html",
            ("rejected", STATE_UNDECIDED) => {
                fort::decide_contract(ctx.world, fort_id, STATE_INDEPENDENT, castle);
                "ambassador-02.html"
            }
            ("rejected", STATE_CONTRACTED) => "ambassador-02.html",
            _ => return None,
        };
        Some(page.to_string())
    }
}

// ---------------------------------------------------------------------------
// Ballista
// ---------------------------------------------------------------------------

/// The fortress' ballistas: only a bomb breaks them.
pub struct Ballista;

const BALLISTAS: [i32; 21] = [
    35685, 35723, 35754, 35792, 35823, 35854, 35892, 35923, 35961, 35999, 36030, 36068, 36106,
    36137, 36168, 36206, 36244, 36282, 36313, 36351, 36389,
];
const BOMB: i32 = 2342;
const BREAKS_PCT: i32 = 40;
const MIN_CLAN_LEVEL: i32 = 5;

impl QuestScript for Ballista {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Ballista"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/Ballista"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &BALLISTAS
    }
    fn skill_see_npcs(&self) -> &[i32] {
        &BALLISTAS
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.npc_disable_core_ai(ctx.npc);
        ctx.npc_set_undying(ctx.npc, true);
    }

    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, _level: i32, _targets: &[i32]) {
        let (npc, player) = (ctx.npc, ctx.player);
        if skill_id != BOMB
            || ctx.is_oid_dead(npc)
            || ctx.player_target() != Some(npc)
            || ctx.roll(100) >= BREAKS_PCT
        {
            return;
        }
        let under_siege =
            fort_id(ctx).is_some_and(|id| crate::game_loop::fort::is_under_siege(ctx.world, id));
        let clan_id = clans::clan_of_or_zero(ctx.world, player);
        let grown = ctx
            .world
            .clans
            .get(&clan_id)
            .is_some_and(|c| c.level >= MIN_CLAN_LEVEL);
        if under_siege && grown {
            let points = ctx.world.cfg.feature.kill_ballista_points;
            clans::add_clan_reputation(ctx.world, clan_id, points);
            ctx.send_sm(
                sm_ids::THE_BALLISTA_HAS_BEEN_SUCCESSFULLY_DESTROYED_THE_CLAN_REPUTATION_WILL_BE_INCREASED,
            );
        }
        ctx.npc_set_undying(npc, false);
        ctx.npc_do_die(npc, player);
    }
}
