//! The castle-staff NPCs from `ai/others` — everyone inside a castle who
//! answers only to its owning clan:
//!
//! - `CastleBlacksmith` — the owner's blacksmith console.
//! - `CastleWarehouse` — the warehouse keeper + the Blood Alliance exchange.
//! - `CastleMercenaryManager` — mercenary-ticket buy lists and the limit pages.
//! - `CastleDoorManager` — open/close the castle gates, jump between posts.
//! - `CastleSiegeManager` — the siege registration window.
//! - `CastleTeleporter` — the defenders' battlefield gatekeepers, plus the
//!   mass gatekeeper's `MASS_TELEPORT` (in [`crate::game_loop::npc::area`],
//!   since it fires with nobody in particular attached).
//!
//! All six resolve their castle the way Java does — `npc.getCastle()` =
//! `CastleManager.findNearestCastle` = [`super::super::data::zone_data::ZoneData
//! ::nearest_castle_at`] — rather than through a hand-written id table, and
//! share the rights helpers below (`isMyLord` / owning clan / clan privilege /
//! `isGM()`).
//!
//! Door ids and teleport destinations come from the NPC *template*
//! `<parameters>` (`DoorId1`, `pos_x01`, …), which is where this dist puts them
//! — the spawn entries carry none.
//!
//! `CastleSideEffect` is here too: it sends every castle's `ExCastleState` to
//! a player who walks into one of the nine castle towns.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::model::Player;
use crate::model::clan::{CS_MANOR_ADMIN, CS_MERCENARIES, CS_OPEN_DOOR};
use crate::model::siege::SiegeClanType;

// ---------------------------------------------------------------------------
// Shared rights helpers (Java's per-script `hasRights`/`isOwningClan`/`isOwner`)
// ---------------------------------------------------------------------------

/// `npc.getCastle().getResidenceId()`.
fn castle_id(ctx: &QuestCtx) -> Option<i32> {
    let pos = ctx
        .world
        .objects
        .get_component::<crate::model::components::space::Position>(&ctx.npc)?;
    let (x, y, z) = (pos.x, pos.y, pos.z);
    ctx.world.data.zone_data.nearest_castle_at(x, y, z)
}

/// `player.isGM()`, the first arm of every castle NPC's rights check.
fn is_gm(ctx: &QuestCtx) -> bool {
    ctx.world
        .objects
        .get_component::<Player>(&ctx.player)
        .is_some_and(|p| p.is_gm(&ctx.world.data))
}

/// `npc.getCastle().getOwnerId() == player.getClanId()` (with the clanless
/// player excluded, as every Java caller does).
fn is_owning_clan(ctx: &QuestCtx) -> bool {
    let clan_id = ctx.player_clan_id();
    if clan_id == 0 {
        return false;
    }
    castle_id(ctx).and_then(|id| crate::game_loop::siege::owner_clan_id_opt(ctx.world, id))
        == Some(clan_id)
}

/// Java's `isMyLord`: the clan **leader** of the clan that owns this castle.
fn is_my_lord(ctx: &QuestCtx) -> bool {
    ctx.is_clan_leader()
        && ctx
            .world
            .objects
            .get_component::<Player>(&ctx.player)
            .and_then(|p| ctx.world.clans.get(&p.clan_id))
            .map(|c| c.castle_id)
            == castle_id(ctx)
}

/// `npc.getCastle().getSiege().isInProgress()`.
fn siege_in_progress(ctx: &QuestCtx) -> bool {
    castle_id(ctx).is_some_and(|id| ctx.world.sieges.get(&id).is_some_and(|s| s.in_progress))
}

/// `inProgress && controlTowerCount == 0` — the castle's control towers have
/// all fallen mid-siege.
///
/// Two things read this and both matter to the defenders: the teleporter's
/// warning page, and the mass-teleport arming delay, which jumps from 30
/// seconds to 8 minutes once the towers are gone. Losing the towers is what
/// strands the defenders, so the two must agree on when that has happened.
fn towers_down(ctx: &QuestCtx) -> bool {
    castle_id(ctx).is_some_and(|id| {
        ctx.world
            .sieges
            .get(&id)
            .is_some_and(|s| s.in_progress && s.control_tower_count == 0)
    })
}

/// `player.getSiegeState() == 2` — a defender: the flag Java stamps on the
/// owner clan and the approved defender clans while their siege runs.
fn is_defender(ctx: &QuestCtx) -> bool {
    let clan_id = ctx.player_clan_id();
    if clan_id == 0 {
        return false;
    }
    let Some(id) = castle_id(ctx) else {
        return false;
    };
    ctx.world.sieges.get(&id).is_some_and(|s| {
        s.in_progress
            && s.clans.iter().any(|c| {
                c.clan_id == clan_id
                    && matches!(c.kind, SiegeClanType::Owner | SiegeClanType::Defender)
            })
    })
}

/// An NPC-template `<parameters><param>` int (Java `npc.getParameters()
/// .getInt(name, 0)`).
fn npc_param(ctx: &QuestCtx, name: &str) -> i32 {
    ctx.world
        .data
        .npc_data
        .get(ctx.npc_id)
        .map_or(0, |t| t.ai_param_i32(name, 0))
}

// ---------------------------------------------------------------------------
// CastleBlacksmith
// ---------------------------------------------------------------------------

pub struct CastleBlacksmith;

const BLACKSMITHS: &[i32] = &[
    35098, // Gludio
    35140, // Dion
    35182, // Giran
    35224, // Oren
    35272, // Aden
    35314, // Innadril
    35361, // Goddard
    35507, // Rune
    35553, // Schuttgart
];

impl QuestScript for CastleBlacksmith {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "CastleBlacksmith"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/CastleBlacksmith"
    }
    fn start_npcs(&self) -> &[i32] {
        BLACKSMITHS
    }
    fn talk_npcs(&self) -> &[i32] {
        BLACKSMITHS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        BLACKSMITHS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(if blacksmith_rights(ctx) {
            format!("{}-01.html", ctx.npc_id)
        } else {
            "no.html".to_string()
        })
    }

    /// Java: the single `<npcId>-02.html` page, and only with rights.
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let page = format!("{}-02.html", ctx.npc_id);
        (event.eq_ignore_ascii_case(&page) && blacksmith_rights(ctx)).then_some(page)
    }
}

/// Java `CastleBlacksmith.hasRights`: a GM, or the castle's lord, or a
/// clan member holding `CS_MANOR_ADMIN`.
fn blacksmith_rights(ctx: &QuestCtx) -> bool {
    is_gm(ctx) || is_my_lord(ctx) || (is_owning_clan(ctx) && ctx.has_clan_privilege(CS_MANOR_ADMIN))
}

// ---------------------------------------------------------------------------
// CastleWarehouse
// ---------------------------------------------------------------------------

pub struct CastleWarehouse;

const WAREHOUSE_KEEPERS: &[i32] = &[
    35099, 35141, 35183, 35225, 35273, 35315, 35362, 35508, 35554,
];

/// The siege reward currencies the keeper hands out (Java `BLOOD_OATH` /
/// `BLOOD_ALLIANCE`) — both ship in this dist's item data.
const BLOOD_OATH: i32 = 9910;
const BLOOD_ALLIANCE: i32 = 9911;

/// Java's pass-through pages.
const WAREHOUSE_PAGES: &[&str] = &[
    "warehouse-01.html",
    "warehouse-02.html",
    "warehouse-03.html",
];

impl QuestScript for CastleWarehouse {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "CastleWarehouse"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/CastleWarehouse"
    }
    fn start_npcs(&self) -> &[i32] {
        WAREHOUSE_KEEPERS
    }
    fn talk_npcs(&self) -> &[i32] {
        WAREHOUSE_KEEPERS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        WAREHOUSE_KEEPERS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("warehouse-01.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if WAREHOUSE_PAGES.contains(&event) {
            return Some(event.to_string());
        }
        let my_lord = is_my_lord(ctx);
        match event {
            // The Blood Alliance page shows the clan's unclaimed count.
            "warehouse-04.html" => Some(if my_lord {
                ctx.get_htm("warehouse-04.html")
                    .replace("%blood%", &blood_alliance_count(ctx).to_string())
            } else {
                "warehouse-no.html".to_string()
            }),
            // Claim the Blood Alliances the clan earned defending its castle.
            "Receive" => Some(if !my_lord {
                "warehouse-no.html".to_string()
            } else {
                let count = blood_alliance_count(ctx);
                if count == 0 {
                    "warehouse-05.html".to_string()
                } else {
                    ctx.give_items(BLOOD_ALLIANCE, count as i64);
                    set_blood_alliance_count(ctx, 0);
                    "warehouse-06.html".to_string()
                }
            }),
            // One Blood Alliance → 30 Blood Oaths.
            "Exchange" => Some(if !my_lord {
                "warehouse-no.html".to_string()
            } else if ctx.quest_items_count(BLOOD_ALLIANCE) == 0 {
                "warehouse-08.html".to_string()
            } else {
                ctx.take_items(BLOOD_ALLIANCE, 1);
                ctx.give_items(BLOOD_OATH, 30);
                "warehouse-07.html".to_string()
            }),
            _ => None,
        }
    }
}

/// `player.getClan().getBloodAllianceCount()`.
fn blood_alliance_count(ctx: &QuestCtx) -> i32 {
    let clan_id = ctx.player_clan_id();
    ctx.world
        .clans
        .get(&clan_id)
        .map_or(0, |c| c.blood_alliance_count)
}

/// `Clan.resetBloodAllianceCount()` — mirrors `siege::increase_blood_alliance`
/// on the way down: update the live clan and write the column through.
fn set_blood_alliance_count(ctx: &mut QuestCtx, value: i32) {
    let clan_id = ctx.player_clan_id();
    let Some(clan) = ctx.world.clans.get_mut(&clan_id) else {
        return;
    };
    clan.blood_alliance_count = value;
    let _ = ctx
        .world
        .db
        .send(crate::db::DbCommand::UpdateClanBloodAlliance {
            clan_id,
            count: value,
        });
}

// ---------------------------------------------------------------------------
// CastleMercenaryManager
// ---------------------------------------------------------------------------

pub struct CastleMercenaryManager;

const MERCENARY_MANAGERS: &[i32] = &[
    35102, 35144, 35186, 35228, 35276, 35318, 35365, 35511, 35557,
];

impl QuestScript for CastleMercenaryManager {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "CastleMercenaryManager"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/CastleMercenaryManager"
    }
    fn start_npcs(&self) -> &[i32] {
        MERCENARY_MANAGERS
    }
    fn talk_npcs(&self) -> &[i32] {
        MERCENARY_MANAGERS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        MERCENARY_MANAGERS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(mercenary_main(ctx))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let mut tokens = event.split(' ');
        match tokens.next().unwrap_or("") {
            // The ticket-limit page: Aden and Rune have their own, and every
            // page names the castle through the client string `1001000 + id`.
            "limit" => {
                let id = castle_id(ctx).unwrap_or(0);
                let file = match id {
                    5 => "mercmanager-aden-limit.html",
                    8 => "mercmanager-rune-limit.html",
                    _ => "mercmanager-limit.html",
                };
                Some(
                    ctx.get_htm(file)
                        .replace("%feud_name%", &(1_001_000 + id).to_string()),
                )
            }
            // `buy <n>` → the merchant buy list `<npcId><n>`, opened with
            // `applyCastleTax = false` ("Not affected by Castle Taxes, baseTax
            // is 20% (done in merchant buylists)"). Java only drops the tax from
            // the *window*; the purchase itself still pays the castle rate.
            "buy" => {
                if let Some(list_id) = tokens
                    .next()
                    .and_then(|n| format!("{}{}", ctx.npc_id, n.trim()).parse::<i32>().ok())
                {
                    crate::game_loop::commerce::shop::show_buy_window_taxed(
                        ctx.world,
                        ctx.client_id,
                        ctx.player,
                        ctx.npc,
                        list_id,
                        false,
                    );
                }
                None
            }
            "main" => Some(mercenary_main(ctx)),
            "mercmanager-01.html" => Some("mercmanager-01.html".to_string()),
            _ => None,
        }
    }
}

/// Java `onFirstTalk`: the console for an authorized owner (a siege-time
/// variant while the castle is under attack), otherwise the refusal page.
fn mercenary_main(ctx: &mut QuestCtx) -> String {
    if is_gm(ctx) || (is_owning_clan(ctx) && ctx.has_clan_privilege(CS_MERCENARIES)) {
        if siege_in_progress(ctx) {
            "mercmanager-siege.html"
        } else {
            "mercmanager.html"
        }
    } else {
        "mercmanager-no.html"
    }
    .to_string()
}

// ---------------------------------------------------------------------------
// CastleDoorManager
// ---------------------------------------------------------------------------

pub struct CastleDoorManager;

/// Java's `DOORMEN_OUTTER` — the outer-gate doormen.
const DOORMEN_OUTTER: &[i32] = &[
    35096, 35138, 35180, 35222, 35267, 35312, 35356, 35503, 35548,
];
/// Java's `DOORMEN_INNER`.
const DOORMEN_INNER: &[i32] = &[
    35097, 35139, 35181, 35223, 35268, 35269, 35270, 35271, 35313, 35357, 35358, 35359, 35360,
    35504, 35505, 35549, 35550, 35551, 35552,
];

const DOORMEN_ALL: &[i32] = &[
    35096, 35138, 35180, 35222, 35267, 35312, 35356, 35503, 35548, 35097, 35139, 35181, 35223,
    35268, 35269, 35270, 35271, 35313, 35357, 35358, 35359, 35360, 35504, 35505, 35549, 35550,
    35551, 35552,
];

impl QuestScript for CastleDoorManager {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "CastleDoorManager"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/CastleDoorManager"
    }
    fn start_npcs(&self) -> &[i32] {
        DOORMEN_ALL
    }
    fn talk_npcs(&self) -> &[i32] {
        DOORMEN_ALL
    }
    fn first_talk_npcs(&self) -> &[i32] {
        DOORMEN_ALL
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let base = doorman_html(ctx.npc_id);
        Some(
            if doorman_rights(ctx) && ctx.has_clan_privilege(CS_OPEN_DOOR) {
                format!("{base}.html")
            } else {
                format!("{base}-no.html")
            },
        )
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let mut tokens = event.split(' ');
        let action = tokens.next().unwrap_or("");
        let base = doorman_html(ctx.npc_id);
        match action {
            // `isOwningClan && hasMoreTokens`, else the refusal page.
            "manageDoors" => {
                let Some(arg) = tokens.next().filter(|_| doorman_rights(ctx)) else {
                    return Some(format!("{base}-no.html"));
                };
                // The gates are frozen while the castle is under siege.
                if siege_in_progress(ctx) {
                    return Some("CastleDoorManager-siege.html".to_string());
                }
                let open = arg == "1";
                // `castle.openCloseDoor(player, doorId, open)`: the castle's
                // own doors only.
                let castle = castle_id(ctx)?;
                for param in ["DoorId1", "DoorId2"] {
                    let door_id = npc_param(ctx, param);
                    crate::game_loop::siege::doors::open_close_door(
                        ctx.world, castle, door_id, open,
                    );
                }
                None
            }
            // The doorman's two posts (`pos_*01` / `pos_*02`).
            "teleport" => {
                let Some(arg) = tokens.next().filter(|_| doorman_rights(ctx)) else {
                    return Some(format!("{base}-no.html"));
                };
                let suffix = if arg == "1" { "01" } else { "02" };
                let (x, y, z) = (
                    npc_param(ctx, &format!("pos_x{suffix}")),
                    npc_param(ctx, &format!("pos_y{suffix}")),
                    npc_param(ctx, &format!("pos_z{suffix}")),
                );
                ctx.teleport_to(x, y, z);
                None
            }
            _ => None,
        }
    }
}

/// Java `getHtmlName`: the inner and outer doormen share two page sets.
fn doorman_html(npc_id: i32) -> &'static str {
    if DOORMEN_INNER.contains(&npc_id) {
        "CastleDoorManager-Inner"
    } else {
        debug_assert!(DOORMEN_OUTTER.contains(&npc_id), "unknown doorman {npc_id}");
        "CastleDoorManager-Outter"
    }
}

/// Java `CastleDoorManager.isOwningClan` — note it does **not** ask for
/// `CS_OPEN_DOOR` (only `onFirstTalk` does), so a clan member who reached the
/// page can still work the gates.
fn doorman_rights(ctx: &QuestCtx) -> bool {
    is_gm(ctx) || is_owning_clan(ctx)
}

// ---------------------------------------------------------------------------
// CastleSiegeManager
// ---------------------------------------------------------------------------

pub struct CastleSiegeManager;

const SIEGE_MANAGERS: &[i32] = &[
    35104, 35146, 35188, 35232, 35278, 35320, 35367, 35513, 35559,
];

impl QuestScript for CastleSiegeManager {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "CastleSiegeManager"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/CastleSiegeManager"
    }
    fn start_npcs(&self) -> &[i32] {
        SIEGE_MANAGERS
    }
    fn talk_npcs(&self) -> &[i32] {
        SIEGE_MANAGERS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        SIEGE_MANAGERS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let in_siege = siege_in_progress(ctx);
        // The owner's leader gets the console; everyone else gets the siege
        // notice, or — outside a siege — the registration window itself.
        if ctx.is_clan_leader() && is_owning_clan(ctx) {
            return Some(
                if in_siege {
                    "CastleSiegeManager.html"
                } else {
                    "CastleSiegeManager-01.html"
                }
                .to_string(),
            );
        }
        if in_siege {
            return Some("CastleSiegeManager-02.html".to_string());
        }
        if let Some(id) = castle_id(ctx) {
            crate::game_loop::siege::list_register_clan(ctx.world, ctx.client_id, ctx.player, id);
        }
        None
    }
}

// ---------------------------------------------------------------------------
// CastleTeleporter
// ---------------------------------------------------------------------------

pub struct CastleTeleporter;

/// Java's `MASS_TELEPORTERS` — the gatekeeper that pulls the whole castle back
/// inside when the walls fall.
pub(crate) const MASS_TELEPORTERS: &[i32] = &[
    35095, 35137, 35179, 35221, 35266, 35311, 35355, 35502, 35547,
];

/// Java's `SIEGE_TELEPORTERS` — the per-post battlefield gatekeepers.
const SIEGE_TELEPORTERS: &[i32] = &[
    35092, 35093, 35094, // Gludio
    35134, 35135, 35136, // Dion
    35176, 35177, 35178, // Giran
    35218, 35219, 35220, // Oren
    35261, 35262, 35263, 35264, 35265, // Aden
    35308, 35309, 35310, // Innadril
    35352, 35353, 35354, // Goddard
    35497, 35498, 35499, 35500, 35501, // Rune
    35544, 35545, 35546, // Schuttgart
];

const TELEPORTERS_ALL: &[i32] = &[
    35095, 35137, 35179, 35221, 35266, 35311, 35355, 35502, 35547, 35092, 35093, 35094, 35134,
    35135, 35136, 35176, 35177, 35178, 35218, 35219, 35220, 35261, 35262, 35263, 35264, 35265,
    35308, 35309, 35310, 35352, 35353, 35354, 35497, 35498, 35499, 35500, 35501, 35544, 35545,
    35546,
];

impl QuestScript for CastleTeleporter {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "CastleTeleporter"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/CastleTeleporter"
    }
    fn start_npcs(&self) -> &[i32] {
        TELEPORTERS_ALL
    }
    fn talk_npcs(&self) -> &[i32] {
        TELEPORTERS_ALL
    }
    fn first_talk_npcs(&self) -> &[i32] {
        TELEPORTERS_ALL
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if MASS_TELEPORTERS.contains(&ctx.npc_id) {
            // Already counting down → the "on its way" page; otherwise the
            // urgent page while the towers are down mid-siege.
            if ctx.npc_script_value() != 0 {
                return Some("CastleTeleporter-06.html".to_string());
            }
            return Some(
                if towers_down(ctx) {
                    "CastleTeleporter-05.html"
                } else {
                    "CastleTeleporter-04.html"
                }
                .to_string(),
            );
        }
        debug_assert!(
            SIEGE_TELEPORTERS.contains(&ctx.npc_id),
            "unknown castle teleporter {}",
            ctx.npc_id
        );
        let base = teleporter_html(ctx.npc_id);
        Some(if is_owning_clan(ctx) && is_defender(ctx) {
            format!("{base}.html")
        } else {
            format!("{base}-no.html")
        })
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let mut tokens = event.split(' ');
        match tokens.next().unwrap_or("") {
            // Arming the mass teleport: 30 seconds normally, but **8 minutes
            // once the control towers are gone** — losing the towers is what
            // delays the defenders' evacuation (Java's `MASS_TELEPORT` timer:
            // `(inProgress && controlTowerCount == 0) ? 480000 : 30000`).
            "CastleTeleporter-06.html" => {
                if ctx.npc_script_value() == 0 {
                    let delay_ms = if towers_down(ctx) { 480_000 } else { 30_000 };
                    crate::game_loop::npc::area::arm_castle_mass_teleport(
                        ctx.world, ctx.npc, delay_ms,
                    );
                    ctx.set_npc_script_value(1);
                }
                Some("CastleTeleporter-06.html".to_string())
            }
            // `teleportMe <n>`: post `n`'s three candidate spots, one picked at
            // random; post 5 is the lord's own and refuses everyone else.
            "teleportMe" => {
                let n = tokens.next().and_then(|s| s.trim().parse::<i32>().ok())?;
                if n == 5 {
                    if !is_teleporter_owner(ctx) {
                        return Some("CastleTeleporter-noAuthority.html".to_string());
                    }
                    let (x, y, z) = (
                        npc_param(ctx, "pos_x51"),
                        npc_param(ctx, "pos_y51"),
                        npc_param(ctx, "pos_z51"),
                    );
                    ctx.teleport_to(x, y, z);
                    return None;
                }
                if !(0..=4).contains(&n) {
                    return None;
                }
                // Java's `getTeleportLocation`: <33 → the first spot, else
                // <66 on a *second* roll → the second, else the third.
                let suffix = if ctx.roll(100) < 33 {
                    format!("{n}1")
                } else if ctx.roll(100) < 66 {
                    format!("{n}2")
                } else {
                    format!("{n}3")
                };
                let (x, y, z) = (
                    npc_param(ctx, &format!("pos_x{suffix}")),
                    npc_param(ctx, &format!("pos_y{suffix}")),
                    npc_param(ctx, &format!("pos_z{suffix}")),
                );
                ctx.teleport_to(x, y, z);
                None
            }
            _ => None,
        }
    }
}

/// Java `CastleTeleporter.isOwner`: the castle owner's **clan leader** (or a
/// GM).
fn is_teleporter_owner(ctx: &QuestCtx) -> bool {
    is_gm(ctx) || (is_owning_clan(ctx) && ctx.is_clan_leader())
}

/// Java `getHtmlName`: the first three posts of every castle share pages 01–03;
/// Aden's and Rune's extra posts use per-npc pages.
fn teleporter_html(npc_id: i32) -> String {
    match npc_id {
        35092 | 35134 | 35176 | 35218 | 35308 | 35352 | 35544 => "CastleTeleporter-01".to_string(),
        35093 | 35135 | 35177 | 35219 | 35309 | 35353 | 35545 => "CastleTeleporter-02".to_string(),
        35094 | 35136 | 35178 | 35220 | 35310 | 35354 | 35546 => "CastleTeleporter-03".to_string(),
        other => other.to_string(),
    }
}

/// Guard against the id lists drifting apart (`SIEGE_TELEPORTERS` +
/// `MASS_TELEPORTERS` must equal `TELEPORTERS_ALL`, same for the doormen).
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn npc_id_lists_agree() {
        let mut joined: Vec<i32> = MASS_TELEPORTERS
            .iter()
            .chain(SIEGE_TELEPORTERS)
            .copied()
            .collect();
        joined.sort_unstable();
        let mut all = TELEPORTERS_ALL.to_vec();
        all.sort_unstable();
        assert_eq!(joined, all, "teleporter id lists agree");

        let mut doormen: Vec<i32> = DOORMEN_OUTTER
            .iter()
            .chain(DOORMEN_INNER)
            .copied()
            .collect();
        doormen.sort_unstable();
        let mut all_doormen = DOORMEN_ALL.to_vec();
        all_doormen.sort_unstable();
        assert_eq!(doormen, all_doormen, "doorman id lists agree");
    }
}

// ---------------------------------------------------------------------------
// CastleCourtMagician
// ---------------------------------------------------------------------------

/// `CastleCourtMagician`: talismans for Knight's Epaulettes, the awakened
/// R-grade talisman multisells, the clan-gate jump to the lord, and the
/// castle's cloak.
///
/// - F143: Java opens the passive list (789) for an 85–89 asking for the
///   active talismans; the port opens 793, the R85 active list.
/// - `squadSkill`: Salvation ships no sub-pledge tree, so Java's
///   `showSubUnitSkillList` always ends in "no other skills to learn".
pub struct CastleCourtMagician;

const COURT_MAGICIANS: &[i32] = &[
    35648, // Gludio
    35649, // Dion
    35650, // Giran
    35651, // Oren
    35652, // Aden
    35653, // Innadril
    35654, // Goddard
    35655, // Rune
    35656, // Schuttgart
];

const CLAN_GATE: i32 = 3632;
const DISPLAY_CLAN_GATE: i32 = 5109;
const CLOAK_OF_LIGHT: i32 = 34925;
const CLOAK_OF_DARK: i32 = 34926;
const EPAULETTE: i32 = 9912;

/// `getRandom(100) <= 5` and its three siblings: each band and the rolls
/// within it, as Java's `chance <= n` ladders.
const TALISMAN_BANDS: [(i32, &[(i32, i32)]); 3] = [
    (5, &[(25, 9931), (50, 9932), (75, 10416), (i32::MAX, 10417)]),
    (
        15,
        &[
            (20, 9917),
            (40, 9918),
            (60, 9928),
            (80, 9929),
            (i32::MAX, 9920),
        ],
    ),
    (
        30,
        &[
            (12, 9916),
            (25, 9923),
            (37, 9924),
            (50, 9925),
            (62, 9926),
            (75, 9927),
            (87, 10518),
            (i32::MAX, 10424),
        ],
    ),
];
/// The common band, rolled `getRandom(46)`: past the list, White Talisman -
/// Fire.
const COMMON_TALISMANS: [i32; 43] = [
    9914, 9915, 9920, 9921, 9922, 9933, 9934, 9935, 9936, 9937, 9938, 9939, 9940, 9941, 9942, 9943,
    9944, 9945, 9946, 9947, 9948, 9949, 9950, 9952, 9953, 9954, 9955, 9956, 9957, 9958, 9959, 9960,
    9961, 9962, 9963, 9964, 9965, 10418, 10420, 10519, 10422, 10423, 10419,
];
const WHITE_FIRE: i32 = 10421;

/// Java's `AWAKENED_CT`, in its order: a class-specific list sits at the
/// band's first plus the group's place here.
const AWAKENED_GROUPS: [&str; 8] = [
    "SIXTH_SIGEL_GROUP",
    "SIXTH_TIR_GROUP",
    "SIXTH_OTHEL_GROUP",
    "SIXTH_YR_GROUP",
    "SIXTH_FEOH_GROUP",
    "SIXTH_IS_GROUP",
    "SIXTH_WYNN_GROUP",
    "SIXTH_EOLH_GROUP",
];

/// The talisman for Java's two rolls: `band_roll` of 100, then `item_roll`
/// of 100 (46 in the common band).
pub(super) fn court_talisman(band_roll: i32, item_roll: i32) -> i32 {
    for (top, items) in TALISMAN_BANDS {
        if band_roll <= top {
            return items
                .iter()
                .find(|(limit, _)| item_roll <= *limit)
                .map_or(WHITE_FIRE, |(_, id)| *id);
        }
    }
    usize::try_from(item_roll)
        .ok()
        .and_then(|i| COMMON_TALISMANS.get(i))
        .copied()
        .unwrap_or(WHITE_FIRE)
}

/// The R-grade list by level band: 85–89, 90–94, 95–98, 99+.
fn by_level(level: i32, lists: [i32; 4]) -> Option<i32> {
    match level {
        85..=89 => Some(lists[0]),
        90..=94 => Some(lists[1]),
        95..=98 => Some(lists[2]),
        99.. => Some(lists[3]),
        _ => None,
    }
}

impl QuestScript for CastleCourtMagician {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "CastleCourtMagician"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/CastleCourtMagician"
    }
    fn start_npcs(&self) -> &[i32] {
        COURT_MAGICIANS
    }
    fn talk_npcs(&self) -> &[i32] {
        COURT_MAGICIANS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        COURT_MAGICIANS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(
            if is_owning_clan(ctx) {
                "courtmagician.html"
            } else {
                "courtmagician-01.html"
            }
            .to_string(),
        )
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !is_owning_clan(ctx) {
            return Some("courtmagician-01.html".to_string());
        }
        let level = ctx.player_level();
        match event {
            "courtmagician.html"
            | "courtmagician-03.html"
            | "courtmagician-07.html"
            | "courtmagician-11.html" => Some(event.to_string()),
            "giveTalisman" => {
                if ctx.quest_items_count(EPAULETTE) < 10 {
                    return Some("courtmagician-06.html".to_string());
                }
                let size = ctx
                    .world
                    .objects
                    .get_component::<crate::model::inventory::Inventory>(&ctx.player)
                    .map_or(0, |inv| inv.items().len());
                let limit = crate::game_loop::stats::weight::inventory_limit(ctx.world, ctx.player);
                if size >= usize::try_from(limit).unwrap_or(0) {
                    ctx.send_sm(crate::network::server_packets::sm_ids::YOUR_INVENTORY_IS_FULL);
                    return None;
                }
                let band_roll = ctx.roll(100);
                let item_roll = ctx.roll(if band_roll <= 30 { 100 } else { 46 });
                ctx.take_items(EPAULETTE, 10);
                ctx.give_items(court_talisman(band_roll, item_roll), 1);
                Some("courtmagician-04.html".to_string())
            }
            "giveTalismanR" => Some(
                if ctx.is_in_category("SIXTH_CLASS_GROUP") {
                    "courtmagician-09.html"
                } else {
                    "courtmagician-10.html"
                }
                .to_string(),
            ),
            "giveTalismanR_classSpecific" => {
                let base = by_level(level, [797, 805, 813, 821])?;
                let place = AWAKENED_GROUPS.iter().position(|g| ctx.is_in_category(g))?;
                ctx.show_multisell(base + place as i32);
                None
            }
            "giveTalismanR_active" => {
                ctx.show_multisell(by_level(level, [793, 794, 795, 796])?);
                None
            }
            "giveTalismanR_passive" => {
                ctx.show_multisell(by_level(level, [789, 790, 791, 792])?);
                None
            }
            "squadSkill" => {
                if ctx.is_clan_leader()
                    || ctx.has_clan_privilege(crate::model::clan::CL_MEMBER_FAME)
                {
                    ctx.send_sm(
                        crate::network::server_packets::sm_ids::THERE_ARE_NO_OTHER_SKILLS_TO_LEARN,
                    );
                    None
                } else {
                    Some("courtmagician-05.html".to_string())
                }
            }
            "clanTeleport" => clan_teleport(ctx),
            "giveCloak" => {
                let dark = castle_id(ctx)
                    .and_then(|id| ctx.world.castles.iter().find(|c| c.id == id))
                    .is_some_and(|c| c.side == crate::model::castle::CastleSide::Dark);
                let cloak = if dark { CLOAK_OF_DARK } else { CLOAK_OF_LIGHT };
                if ctx.quest_items_count(cloak) > 0 {
                    return Some("courtmagician-08.html".to_string());
                }
                ctx.give_items(cloak, 1);
                None
            }
            _ => None,
        }
    }
}

/// `clanTeleport`: to the lord while the lord's Clan Gate holds, if the
/// summon gate (`CallPc.checkSummonTargetStatus`) lets the member go.
fn clan_teleport(ctx: &mut QuestCtx) -> Option<String> {
    let leader = ctx
        .world
        .clans
        .get(&ctx.player_clan_id())
        .map_or(0, |c| c.leader_id);
    let gate_up = ctx.world.objects.has_component::<Player>(&leader)
        && crate::game_loop::skills::abnormal::has_buff(ctx.world, leader, CLAN_GATE);
    if !gate_up {
        return Some("courtmagician-02.html".to_string());
    }
    // `checkSummonTargetStatus(player, clanLeader)`: the leader is the
    // effector, so the leader asking for themselves is refused silently, a
    // leader inside an instance refuses everyone, and every refusal line goes
    // to the leader, not to the member at the magician.
    if ctx.player == leader {
        return None;
    }
    {
        use crate::game_loop::skills::effects::summoning;
        if let Some((sm, params)) = summoning::check_summon_target_status(ctx.world, ctx.player)
            .or_else(|| summoning::summon_from_instance_refusal(ctx.world, leader))
        {
            crate::game_loop::helpers::send_to_player(
                ctx.world,
                leader,
                crate::network::server_packets::system_message_with(sm, &params),
            );
            return None;
        }
    }
    let &crate::model::components::space::Position { x, y, z, .. } =
        ctx.world
            .objects
            .get_component::<crate::model::components::space::Position>(&leader)?;
    let (npc, player) = (ctx.npc, ctx.player);
    ctx.npc_cast(npc, player, DISPLAY_CLAN_GATE, 1);
    // `teleToLocation(loc, true)`: the scattering teleport.
    let offset = ctx.world.cfg.character.teleport_offset();
    let (x, y) = if offset > 0 {
        let span = offset * 2 + 1;
        (x - offset + ctx.roll(span), y - offset + ctx.roll(span))
    } else {
        (x, y)
    };
    ctx.teleport_to(x, y, z);
    None
}

#[cfg(test)]
mod court_tests {
    use super::*;

    #[test]
    fn the_talisman_ladder_follows_javas_bands() {
        assert_eq!(court_talisman(0, 25), 9931);
        assert_eq!(court_talisman(5, 99), 10417);
        assert_eq!(court_talisman(6, 81), 9920);
        assert_eq!(court_talisman(30, 88), 10424);
        assert_eq!(court_talisman(31, 0), 9914);
        assert_eq!(court_talisman(99, 42), 10419);
        assert_eq!(court_talisman(99, 43), WHITE_FIRE);
    }

    #[test]
    fn the_level_bands_match_java() {
        assert_eq!(by_level(84, [1, 2, 3, 4]), None);
        assert_eq!(by_level(89, [1, 2, 3, 4]), Some(1));
        assert_eq!(by_level(98, [1, 2, 3, 4]), Some(3));
        assert_eq!(by_level(106, [1, 2, 3, 4]), Some(4));
    }
}

// ---------------------------------------------------------------------------
// CastleSideEffect — "Shows castle side effect in cities."
// ---------------------------------------------------------------------------

pub struct CastleSideEffect;

/// Giran, Gludio, Dion, Oren, Aden, Goddard, Rune, Heine, Schuttgart.
const SIDE_EFFECT_ZONES: &[i32] = &[
    11020, 11027, 11028, 11029, 11031, 11032, 11033, 11034, 11035,
];

impl QuestScript for CastleSideEffect {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "CastleSideEffect"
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
    fn enter_zone_ids(&self) -> &[i32] {
        SIDE_EFFECT_ZONES
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_enter_zone(&self, ctx: &mut QuestCtx, _creature: i32, _zone_id: i32) {
        if ctx.player != 0 {
            crate::game_loop::siege::side::send_castle_states(ctx.world, ctx.player);
        }
    }
}
