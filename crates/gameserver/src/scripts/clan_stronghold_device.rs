//! `ai/others/ClanStrongholdDevice`: the seven Cruma Tower devices (34156).
//!
//! A device spawns rooted, AI-less, invulnerable and not auto-attackable,
//! and announces that it can be captured. A clan member's `capture` takes
//! it for the clan: its title and crest become the clan's, its display
//! effect turns to 2, and it loses its invulnerability, so a forced attack
//! can destroy it. While a clan holds a device, a clan member's kill of a
//! Cruma monster (22200–22211) puts the Clan Stronghold Effect (48078,
//! XP/SP +50%) on the killer, and every clan mate the killer can see within
//! 900 of the device (and 200 in height) casts it too. A hit on a captured
//! device shouts "At-tack sig-nal de-tec-ted" with the attacker's name, at
//! most every 5 seconds. Its death frees the clan's claim.
//!
//! The capture table is keyed by clan (`CURRENT_CLAN_ID`) and checked
//! against the device's script value, which holds the capturing clan.
//!
//! Java quirks kept:
//! - A clan may capture a second device; the table then points at the
//!   newest, and both still read as captured. The first one's death drops
//!   the clan's entry, so the second then reads as free and can be taken
//!   again.
//! - The clan mates' `doCast` casts on whatever each one has targeted
//!   (`TARGET` skill), as Java's `castSkill(this, _target, …)` does; here
//!   through the player cast path.
//! - Only a player's hit is announced (`onAttack` gets the player).

use std::collections::HashMap;

use crate::game_loop::quests::{QuestCtx, QuestScript};

const CLAN_STRONGHOLD_DEVICE: i32 = 34156;
/// `addKillId(CLAN_STRONGHOLD_DEVICE)` and `addKillId(NEARBY_MONSTER_IDS)`.
const KILL_NPCS: &[i32] = &[
    CLAN_STRONGHOLD_DEVICE,
    22200, // Porta
    22201, // Excuro
    22202, // Mordeo
    22203, // Ricenseo
    22204, // Krator
    22205, // Catherok
    22206, // Premo
    22207, // Validus
    22208, // Dicor
    22209, // Perum
    22210, // Torfe
    22211, // Death Lord
];
const CLAN_STRONGHOLD_EFFECT: (i32, i32) = (48078, 1);
/// `NpcStringId.THE_CLAN_STRONGHOLD_DEVICE_CAN_BE_CAPTURED`.
const CAN_BE_CAPTURED: i32 = 1_804_034;
/// `NpcStringId.AT_TACK_SIG_NAL_DE_TEC_TED_S1`.
const ATTACK_SIGNAL_DETECTED: i32 = 1_804_035;
const ATTACK_SHOUT_INTERVAL_MS: i64 = 5000;

/// The script's static maps.
#[derive(Default)]
pub struct ClanStrongholdState {
    /// `CURRENT_CLAN_ID`: clan id → the device object id it captured.
    pub(crate) current_clan_id: HashMap<i32, i32>,
    /// `LAST_ATTACK`: device object id → last announced hit (millis).
    last_attack: HashMap<i32, i64>,
    /// `DEVICE_LOCATION`: device object id → its spawn spot.
    device_location: HashMap<i32, (i32, i32, i32)>,
}

pub struct ClanStrongholdDevice;

fn clan_id_of(ctx: &QuestCtx, player: i32) -> i32 {
    ctx.world
        .objects
        .get_component::<crate::model::Player>(&player)
        .map_or(0, |p| p.clan_id)
}

fn captured(ctx: &QuestCtx, npc: i32) -> bool {
    let clan = ctx.npc_script_value_of(npc);
    ctx.world
        .clan_stronghold
        .current_clan_id
        .contains_key(&clan)
}

/// `npc.setClanId(id)`: the clan `NpcInfo` shows.
fn set_npc_clan(ctx: &mut QuestCtx, npc: i32, clan_id: i32) {
    if let Some(n) = ctx
        .world
        .objects
        .get_component_mut::<crate::model::npc::Npc>(&npc)
    {
        n.crest_clan_id = clan_id;
    }
}

fn capture(ctx: &mut QuestCtx) -> Option<String> {
    let npc = ctx.npc;
    if captured(ctx, npc) {
        return Some("34156-02.htm".to_string());
    }
    let clan_id = clan_id_of(ctx, ctx.player);
    let Some(clan_name) = ctx.world.clans.get(&clan_id).map(|c| c.name.clone()) else {
        return Some("34156-03.htm".to_string());
    };
    ctx.world
        .clan_stronghold
        .current_clan_id
        .insert(clan_id, npc);
    ctx.set_npc_script_value_of(npc, clan_id);
    ctx.set_npc_title(npc, clan_name);
    set_npc_clan(ctx, npc, clan_id);
    ctx.npc_set_display_effect(npc, 2);
    crate::game_loop::helpers::update_admin_flags(ctx.world, npc, |f| f.invul = false);
    ctx.npc_broadcast_info(npc);
    Some("34156-01.htm".to_string())
}

/// A held device's kill reward: the effect on the killer, then the clan
/// mates near the device cast it.
fn reward_kill(ctx: &mut QuestCtx) {
    let killer = ctx.player;
    let clan_id = clan_id_of(ctx, killer);
    let Some(&device) = ctx.world.clan_stronghold.current_clan_id.get(&clan_id) else {
        return;
    };
    let (skill_id, level) = CLAN_STRONGHOLD_EFFECT;
    ctx.apply_skill_effects(skill_id, level, ctx.npc, killer);
    let Some(&(dx, dy, dz)) = ctx.world.clan_stronghold.device_location.get(&device) else {
        return;
    };
    let mates: Vec<i32> = ctx
        .visible_creatures(killer)
        .into_iter()
        .filter(|&oid| clan_id_of(ctx, oid) == clan_id)
        .collect();
    for mate in mates {
        let Some(pos) = crate::game_loop::space::position::maybe_position(ctx.world, mate) else {
            continue;
        };
        let (ex, ey) = (f64::from(pos.x - dx), f64::from(pos.y - dy));
        if (ex * ex + ey * ey).sqrt() >= 900.0 || (pos.z - dz).abs() >= 200 {
            continue;
        }
        let Some(client_id) = crate::game_loop::helpers::client_for_player(ctx.world, mate) else {
            continue;
        };
        let Some(skill) = crate::game_loop::skills::skill_by_id(ctx.world, skill_id, level) else {
            return;
        };
        crate::game_loop::skills::cast::use_magic_skill(
            ctx.world, client_id, mate, skill, false, false, None,
        );
    }
}

impl QuestScript for ClanStrongholdDevice {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ClanStrongholdDevice"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/ClanStrongholdDevice"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[CLAN_STRONGHOLD_DEVICE]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[CLAN_STRONGHOLD_DEVICE]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[CLAN_STRONGHOLD_DEVICE]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[CLAN_STRONGHOLD_DEVICE]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[CLAN_STRONGHOLD_DEVICE]
    }
    fn kill_npcs(&self) -> &[i32] {
        KILL_NPCS
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if ctx.npc_id != CLAN_STRONGHOLD_DEVICE || ctx.player == 0 {
            return None;
        }
        match event {
            "capture" if !ctx.is_oid_dead(ctx.npc) => capture(ctx),
            "back" if !ctx.is_oid_dead(ctx.npc) => Some(
                if captured(ctx, ctx.npc) {
                    "34156-02.htm"
                } else {
                    "34156.htm"
                }
                .to_string(),
            ),
            _ => None,
        }
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.is_oid_dead(ctx.npc) {
            return None;
        }
        Some(
            if captured(ctx, ctx.npc) {
                "34156-01.htm"
            } else {
                "34156.htm"
            }
            .to_string(),
        )
    }
    fn on_creature_see(&self, ctx: &mut QuestCtx, creature: i32) {
        let state = if captured(ctx, ctx.npc) { 1 } else { 2 };
        crate::game_loop::helpers::send_to_player(
            ctx.world,
            creature,
            crate::network::enter_world::ex_change_npc_state(ctx.npc, state),
        );
    }
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        use crate::model::components::combat::{CoreAiDisabled, Immobilized, NotAutoAttackable};
        let npc = ctx.npc;
        ctx.world
            .objects
            .add_components(&npc, (CoreAiDisabled, NotAutoAttackable, Immobilized));
        ctx.npc_set_display_effect(npc, 1);
        ctx.set_npc_script_value_of(npc, 0);
        crate::game_loop::helpers::update_admin_flags(ctx.world, npc, |f| {
            f.undying = false;
            f.invul = true;
        });
        set_npc_clan(ctx, npc, 0);
        ctx.set_npc_title(npc, String::new());
        ctx.npc_broadcast_info(npc);
        let pkt = crate::network::server_packets::ex_show_screen_message_npc_string_effect(
            CAN_BE_CAPTURED,
            2,
            5000,
            true,
            &[],
        );
        crate::game_loop::net::broadcast::broadcast_from(ctx.world, npc, &pkt);
        if let Some((x, y, z, _)) = ctx.npc_location(npc) {
            ctx.world
                .clan_stronghold
                .device_location
                .insert(npc, (x, y, z));
        }
    }
    fn on_attack(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        let now = ctx.world.now_millis();
        let last = ctx
            .world
            .clan_stronghold
            .last_attack
            .get(&npc)
            .copied()
            .unwrap_or(0);
        if !captured(ctx, npc) || last >= now - ATTACK_SHOUT_INTERVAL_MS {
            return;
        }
        let name = ctx
            .world
            .objects
            .get_component::<crate::model::Player>(&ctx.player)
            .map(|p| p.name.clone())
            .unwrap_or_default();
        crate::game_loop::npc::say::npc_say_param(
            ctx.world,
            npc,
            ATTACK_SIGNAL_DETECTED,
            Some(&name),
        );
        ctx.world.clan_stronghold.last_attack.insert(npc, now);
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.npc_id == CLAN_STRONGHOLD_DEVICE {
            let npc = ctx.npc;
            set_npc_clan(ctx, npc, 0);
            let clan = ctx.npc_script_value_of(npc);
            let state = &mut ctx.world.clan_stronghold;
            state.current_clan_id.remove(&clan);
            state.last_attack.remove(&npc);
            state.device_location.remove(&npc);
            return;
        }
        reward_kill(ctx);
    }
}
