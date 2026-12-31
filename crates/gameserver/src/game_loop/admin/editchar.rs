//! `AdminEditChar` — the character info/search windows, rename, party info,
//! pvp flag, clan penalty, fixed stats and the pet/summon subcommands. The
//! IP/dualbox tools (`//find_ip`, `//find_dualbox`, `//tracert`) live in
//! [`super::moderation`]; the field setters (`//setreputation`, `//setpk`,
//! `//setclass`, `//settitle`, …) in [`super::character`].
//!
//! Round 18 compared each command against Java: parsing (`command.substring`
//! where Java uses it, so names keep their spaces), the target gates and the
//! replies are Java's.

use crate::game_loop::admin::lookup::find_online_player;
use crate::game_loop::helpers;
use crate::game_loop::helpers::{send_message, send_sm_bare_to_client};
use crate::game_loop::space::position::maybe_position;
use data::model::components;

use data::model::Player;

use crate::game_loop::combat::target;
use crate::game_loop::world::World;
use network::server_packets::sm_ids;

pub(super) mod find;
pub(super) mod quests;
pub(super) mod summons;

use find::class_name;

/// The weight of everything in the creature's inventory.
fn carried_load(world: &World, oid: i32) -> i64 {
    world
        .objects
        .get_component::<data::model::inventory::Inventory>(&oid)
        .map_or(0, |inv| {
            data::model::inventory::total_load(inv, &world.data)
        })
}

/// HP/MP and CP for an admin read-out, zeroed when the object carries neither
/// component. A panel renders what it can rather than bailing, so both
/// fallbacks are display defaults — never write them back onto a character.
fn panel_vitals(
    world: &World,
    target: i32,
) -> (components::stats::Vitals, components::stats::PlayerVitals) {
    let vit = world
        .objects
        .get_component::<components::stats::Vitals>(&target)
        .copied()
        .unwrap_or(components::stats::Vitals {
            max_hp: 0,
            cur_hp: 0.0,
            max_mp: 0,
            cur_mp: 0.0,
            dead: false,
        });
    let cp = world
        .objects
        .get_component::<components::stats::PlayerVitals>(&target)
        .copied()
        .unwrap_or(components::stats::PlayerVitals {
            max_cp: 0,
            cur_cp: 0.0,
        });
    (vit, cp)
}

/// `AdminEditChar`'s `//fullfood` — fill the targeted **pet**'s food bar.
///
/// Java's gate is `target.isPet()`, which is narrower than "an owned summon": a
/// skill-summoned servitor has no food bar at all (its `PetInfo` fed slot
/// carries its remaining lifetime instead), so targeting one is `INVALID_TARGET`
/// exactly like targeting a player.
pub(super) fn admin_fullfood(world: &mut World, client_id: u32, gm_object_id: i32) {
    let pet = target::current(world, gm_object_id).filter(|oid| {
        world
            .objects
            .has_component::<components::summons::PetOf>(oid)
    });
    let Some(pet_oid) = pet else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };

    // Java `setCurrentFed(getMaxFed())`.
    let owner = {
        let Some(p) = world
            .objects
            .get_component_mut::<components::summons::PetOf>(&pet_oid)
        else {
            send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
            return;
        };
        p.fed = p.max_fed;
        crate::game_loop::servitor::owner_of(world, pet_oid)
    };

    // Java `broadcastStatusUpdate()`. The food bar rides in `PetInfo`, not in a
    // `StatusUpdate`, and only the owner has a pet window to refresh — so this
    // is the packet that actually moves the bar the GM just filled.
    if let Some(owner_oid) = owner {
        crate::game_loop::servitor::send_pet_info(
            world,
            owner_oid,
            pet_oid,
            crate::game_loop::servitor::PetInfoKind::Default,
        );
    }
}

/// `//current_player` (the GM himself) and `//character_info [name]`.
///
/// Java `showCharacterInfo`: a name (`split(" ")[1]`) or `//current_player`
/// names the player explicitly and also runs `activeChar.setTarget(player)`,
/// so the buttons of `charinfo.htm` act on him; a bare `//character_info`
/// describes the selected player and leaves the target alone, or answers
/// `INVALID_TARGET`. A name that is not online falls back to the GM's player
/// target (`showCharacterInfo(activeChar, null)`) and is silent without one.
pub(super) fn admin_character_info(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
    self_only: bool,
) {
    let (target, retarget) = if self_only {
        (object_id, true)
    } else if let Some(name) = args.first() {
        match find_online_player(world, name) {
            Some(t) => (t, true),
            None => match target::current_player(world, object_id) {
                Some(t) => (t, false),
                None => return,
            },
        }
    } else {
        match target::current_player(world, object_id) {
            Some(t) => (t, false),
            None => {
                send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
                return;
            }
        }
    };
    if retarget {
        crate::game_loop::combat::target::set_target(world, client_id, object_id, Some(target));
    }
    gather_character_info(world, client_id, target, "charinfo.htm");
}

/// Java `gatherCharacterInfo(activeChar, player, filename)` — fills
/// `charinfo.htm` or `charedit.htm` (each uses the tokens it has).
fn gather_character_info(world: &mut World, client_id: u32, target: i32, file: &str) {
    let Some(p) = world.objects.get_component::<Player>(&target).cloned() else {
        return;
    };
    // The IP/HWID come off the target's `GameClient`, "N/A"/"Unknown" when
    // there is none, and the GM is told which case it was. An offline trader
    // is the port's detached client — its session is gone but the `Player`
    // stays.
    let (ip, hwid, protocol) = match helpers::client_for_player(world, target) {
        Some(cid) => (
            world
                .clients
                .get(&cid)
                .map(|cs| cs.addr().ip().to_string())
                .unwrap_or_else(|| "N/A".into()),
            world
                .hwids
                .get(&cid)
                .map(|h| h.mac_address.clone())
                .unwrap_or_else(|| "Unknown".into()),
            world
                .protocol_versions
                .get(&cid)
                .copied()
                .unwrap_or(0)
                .to_string(),
        ),
        None => {
            let detached = super::super::commerce::offline_trade::is_offline_trader(world, target);
            send_message(
                world,
                client_id,
                if detached {
                    "Client is detached."
                } else {
                    "Client is null."
                },
            );
            ("N/A".to_string(), "Unknown".to_string(), "NULL".to_string())
        }
    };
    let pos = maybe_position(world, target).unwrap_or(components::space::Position {
        x: 0,
        y: 0,
        z: 0,
        heading: 0,
    });
    let (vit, cp) = panel_vitals(world, target);
    let cs = world
        .objects
        .get_component::<components::stats::CombatStats>(&target)
        .copied()
        .unwrap_or_default();
    let (mp_regen, cp_regen) = crate::game_loop::stats::regen::mp_cp_regen_rates(world, target);
    let spd = world
        .objects
        .get_component::<components::stats::Speeds>(&target)
        .map(|s| s.run_spd)
        .unwrap_or(0.0);
    let pvp_flag = world
        .objects
        .get_component::<components::combat::PvpState>(&target)
        .map(|s| s.flag)
        .unwrap_or(0);
    // `"<a action=\"bypass -h admin_clan_info " + objectId + "\">" + name +
    // "</a>"`, or Java's `String.valueOf(null)`.
    let clan = world
        .clans
        .get(&p.clan_id)
        .filter(|_| p.clan_id != 0)
        .map_or_else(
            || "null".to_string(),
            |c| {
                format!(
                    "<a action=\"bypass -h admin_clan_info {target}\">{}</a>",
                    c.name
                )
            },
        );
    let (load, max_load) = (
        carried_load(world, target),
        crate::game_loop::stats::weight::max_load(world, target),
    );
    let percent = if max_load > 0 {
        format!("{:.2}", load as f32 / max_load as f32 * 100.0)
    } else {
        "0.00".to_string()
    };
    let al = world.data.admin.access_level(p.access_level);
    let access = format!("{} ({})", al.level, al.name);
    let instance_id = helpers::instance_of(world, target);
    let inst = if instance_id > 0 {
        let name = world
            .instances
            .get(instance_id)
            .and_then(|i| world.data.instance_templates.get(i.template_id))
            .and_then(|t| t.name.clone())
            .unwrap_or_else(|| "UnknownInstance".to_string());
        format!(
            " {name}</td><td><button value=\"Go\" action=\"bypass -h admin_instanceteleport {instance_id}\"width=60 height=20 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\">"
        )
    } else {
        "NONE".to_string()
    };
    let noblesse = if p.is_exalted {
        "Exalted"
    } else if p.is_noble {
        "Noble"
    } else {
        "No"
    };
    let r: Vec<(&str, String)> = vec![
        ("name", p.name.clone()),
        ("level", p.level.to_string()),
        ("clan", clan),
        ("xp", p.exp.to_string()),
        ("sp", p.sp.to_string()),
        ("class", class_name(world, p.class_id)),
        ("ordinal", p.class_id.to_string()),
        ("baseclass", class_name(world, p.base_class_id)),
        ("x", pos.x.to_string()),
        ("y", pos.y.to_string()),
        ("z", pos.z.to_string()),
        ("heading", pos.heading.to_string()),
        ("currenthp", (vit.cur_hp as i64).to_string()),
        ("maxhp", vit.max_hp.to_string()),
        ("reputation", p.reputation.to_string()),
        ("currentmp", (vit.cur_mp as i64).to_string()),
        ("maxmp", vit.max_mp.to_string()),
        ("pvpflag", pvp_flag.to_string()),
        ("currentcp", (cp.cur_cp as i64).to_string()),
        ("maxcp", cp.max_cp.to_string()),
        ("pvpkills", p.pvp_kills.to_string()),
        ("pkkills", p.pk_kills.to_string()),
        ("currentload", load.to_string()),
        ("maxload", max_load.to_string()),
        ("percent", percent),
        ("patk", (cs.p_atk as i64).to_string()),
        ("matk", (cs.m_atk as i64).to_string()),
        ("pdef", (cs.p_def as i64).to_string()),
        ("mdef", (cs.m_def as i64).to_string()),
        ("accuracy", cs.accuracy.to_string()),
        ("evasion", cs.evasion.to_string()),
        ("critical", (cs.crit_hit as i64).to_string()),
        // `getRunSpeed()` is a double: "180.0".
        ("runspeed", format!("{spd:?}")),
        ("patkspd", cs.p_atk_spd.to_string()),
        ("matkspd", cs.m_atk_spd.to_string()),
        // `String.valueOf(double)`: "3.0", not "3".
        (
            "hpregen",
            format!(
                "{:?}",
                crate::game_loop::stats::regen::hp_regen_rate(world, target)
            ),
        ),
        ("mpregen", format!("{mp_regen:?}")),
        ("cpregen", format!("{cp_regen:?}")),
        ("access", access),
        ("account", helpers::html_text(&p.account)),
        ("ip", ip),
        ("protocol", protocol),
        ("hwid", helpers::html_text(&hwid)),
        ("ai", player_intention_name(world, target).into()),
        (
            "autoplay",
            if !world.cfg.auto_play.enabled {
                String::new()
            } else if crate::game_loop::automation::play::is_auto_playing(world, target) {
                "<br1>AutoPlay: Enabled".into()
            } else {
                "<br1>AutoPlay: Disabled".into()
            },
        ),
        ("inst", inst),
        ("noblesse", noblesse.to_string()),
    ];
    super::menu::show_admin_html_replace(world, client_id, file, &r);
}

/// `//edit_character [name]` — `charedit.htm` for the named online player or
/// the targeted one (Java `editCharacter`); a name not online is silent, no
/// name and no player target is `INVALID_TARGET`.
pub(super) fn admin_edit_character(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) {
    let target = match args.first() {
        Some(name) => find_online_player(world, name),
        None => match target::current_player(world, object_id) {
            Some(t) => Some(t),
            None => {
                send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
                return;
            }
        },
    };
    if let Some(target) = target {
        gather_character_info(world, client_id, target, "charedit.htm");
    }
}

/// `//changename <newname>` (`substring(17)`, spaces kept) — rename the
/// targeted player. No player target is silent; a taken name (online or
/// not) is refused.
pub(super) fn admin_changename(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let Some(new_name) = full.get(17..).map(str::to_string) else {
        send_message(world, client_id, "Usage: //setname new_name_for_target");
        return;
    };
    let Some(target) = target::current_player(world, object_id) else {
        return;
    };
    if crate::game_loop::character::rename::name_exists(world, &new_name) {
        send_message(
            world,
            client_id,
            &format!("Warning, player {new_name} already exists"),
        );
        return;
    }
    crate::game_loop::character::rename::rename(world, target, &new_name);
    send_message(world, client_id, &format!("Changed name to {new_name}"));
    if let Some(target_client) = crate::game_loop::helpers::client_for_player(world, target) {
        send_message(world, target_client, "Your name has been changed by a GM.");
    }
    // CharInfo to nearby so the new name shows on other clients too.
    super::visibility::update_region(world, target);
}

/// `//set_pvp_flag` — toggle the target **playable**'s PvP flag (Java
/// `updatePvPFlag(abs(flag - 1))`; a summon flags its owner).
pub(super) fn admin_set_pvp_flag(world: &mut World, client_id: u32, object_id: i32) {
    let Some(target) =
        target::current(world, object_id).filter(|&t| helpers::is_playable(world, t))
    else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    // A summon's flag is its owner's (`Summon.getPvpFlag`/`updatePvPFlag`).
    let flagged = crate::game_loop::servitor::owner_of(world, target).unwrap_or(target);
    let cur = world
        .objects
        .get_component::<components::combat::PvpState>(&flagged)
        .map_or(0, |s| s.flag);
    let next = (cur as i32 - 1).unsigned_abs() as u8;
    crate::game_loop::combat::pvp::update_pvp_flag(world, flagged, next);
}

/// `//partyinfo [name]` (`substring(16)`) — the named or targeted player's
/// party on `partyinfo.htm` (Java `gatherPartyInfo`).
pub(super) fn admin_partyinfo(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let target = full
        .get(16..)
        .and_then(|name| find_online_player(world, name))
        .or_else(|| target::current(world, object_id));
    let Some(target) = target.filter(|t| world.objects.has_component::<Player>(t)) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let target_name = helpers::player_name_or_empty(world, target);
    let Some(components::social::PartyRef(pid)) = world
        .objects
        .get_component::<components::social::PartyRef>(&target)
        .copied()
    else {
        send_message(
            world,
            client_id,
            &format!("{target_name} is not in a party."),
        );
        return;
    };
    let Some(party) = world.parties.get(&pid) else {
        return;
    };
    let members = party.members.clone();
    let leader = members.first().copied();
    // `PartyDistributionType.name().replace('_', ' ')`.
    let loot = {
        use data::model::party::LootRule;
        match party.distribution {
            LootRule::FindersKeepers => "FINDERS KEEPERS",
            LootRule::Random => "RANDOM",
            LootRule::RandomIncludingSpoil => "RANDOM INCLUDING SPOIL",
            LootRule::ByTurn => "BY TURN",
            LootRule::ByTurnIncludingSpoil => "BY TURN INCLUDING SPOIL",
        }
    };
    let mut text = String::from(
        "<tr><td><table width=290 border=0 cellpadding=2 bgcolor=333333><tr>\
         <td width=30 align=center><font color=\"LEVEL\">Lvl</font></td><td width=20></td>\
         <td width=110><font color=\"LEVEL\">Name</font></td>\
         <td width=110 align=center><font color=\"LEVEL\">Class</font></td>\
         </tr></table></td></tr>",
    );
    let mut color = true;
    for oid in members {
        let Some(p) = world.objects.get_component::<Player>(&oid) else {
            continue;
        };
        text.push_str(&format!(
            "<tr><td><table width=290 border=0 {}cellpadding=2><tr><td width=30 align=center>{}</td>",
            if color { "bgcolor=000000 " } else { "" },
            p.level
        ));
        if Some(oid) == leader {
            text.push_str("<td width=20 align=center><img src=\"L2UI_CH3.party_leadericon\" width=12 height=12></td>");
        } else {
            text.push_str("<td width=20></td>");
        }
        text.push_str(&format!(
            "<td width=110><a action=\"bypass -h admin_character_info {0}\">{0}</a></td><td width=110 align=center>{1}</td></tr></table></td></tr>",
            p.name,
            class_name(world, p.class_id)
        ));
        color = !color;
    }
    let loot_info = format!(
        "<tr><td><table width=290 border=0 cellpadding=0 bgcolor=000000><tr><td align=center><font color=\"LEVEL\">Loot:</font> {loot}</td></tr></table></td></tr>"
    );
    let recall = format!(
        "<button value=\"Recall Party\" action=\"bypass -h admin_recall_party_menu {target_name}\" width=\"80\" height=\"27\" back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\">"
    );
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "partyinfo.htm",
        &[
            ("party_loot", loot_info),
            ("player", target_name),
            ("party", text),
            ("recall_party", recall),
        ],
    );
}

/// `AdminEditChar`'s `//setparam <stat> <value>` / `//unsetparam <stat>` — set
/// or clear a fixed-value override on one of the target creature's stats
/// (Java `CreatureStat.addFixedValue`/`removeFixedValue`), then recompute.
/// `maxHp`/`maxMp` compute on a separate path and aren't overridable here.
pub(super) fn admin_setparam(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
    set: bool,
) {
    let syntax = if set {
        "Syntax: //setparam <stat> <value>"
    } else {
        "Syntax: //unsetparam <stat>"
    };
    // Java: no creature target → INVALID_TARGET, before any parsing.
    let Some(target) = target::current(world, object_id).filter(|oid| {
        world
            .objects
            .has_component::<components::stats::StatModifiers>(oid)
    }) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let Some(&name) = args.first() else {
        send_message(world, client_id, syntax);
        return;
    };
    if set && args.len() < 2 {
        send_message(world, client_id, syntax);
        return;
    }
    let Some(stat) = stat_from_name(name) else {
        send_message(world, client_id, "Couldn't find such stat!");
        return;
    };
    if set {
        let Some(value) = helpers::nth_arg::<f64>(args, 1) else {
            send_message(world, client_id, syntax);
            return;
        };
        if value < 0.0 {
            send_message(world, client_id, "Non negative values are only allowed!");
            return;
        }
        if let Some(m) = world
            .objects
            .get_component_mut::<components::stats::StatModifiers>(&target)
        {
            m.fixed.insert(stat, value);
        }
        send_message(
            world,
            client_id,
            &format!("Fixed stat: {} has been set to {value:?}", stat_label(stat)),
        );
    } else {
        if let Some(m) = world
            .objects
            .get_component_mut::<components::stats::StatModifiers>(&target)
        {
            m.fixed.remove(&stat);
        }
        send_message(
            world,
            client_id,
            &format!("Fixed stat: {} has been removed.", stat_label(stat)),
        );
    }
    helpers::recalculate_player_stats_and_vitals(world, target);
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
}

/// The settable stats: `(Stat, enum name, xml value)`. Java matches either
/// spelling case-insensitively and prints the enum name.
const SETTABLE_STATS: [(data::model::stats::Stat, &str, &str); 14] = {
    use data::model::stats::Stat;
    [
        (Stat::PhysicalAttack, "PHYSICAL_ATTACK", "pAtk"),
        (Stat::PhysicalDefence, "PHYSICAL_DEFENCE", "pDef"),
        (Stat::MagicalAttack, "MAGIC_ATTACK", "mAtk"),
        (Stat::MagicalDefence, "MAGICAL_DEFENCE", "mDef"),
        (
            Stat::PhysicalAttackSpeed,
            "PHYSICAL_ATTACK_SPEED",
            "pAtkSpd",
        ),
        (Stat::MagicAttackSpeed, "MAGIC_ATTACK_SPEED", "mAtkSpd"),
        (Stat::CriticalRate, "CRITICAL_RATE", "critRate"),
        (Stat::MagicCriticalRate, "MAGIC_CRITICAL_RATE", "mCritRate"),
        (Stat::AccuracyCombat, "ACCURACY_COMBAT", "accCombat"),
        (Stat::AccuracyMagic, "ACCURACY_MAGIC", "accMagic"),
        (Stat::EvasionRate, "EVASION_RATE", "rEvas"),
        (Stat::MagicEvasionRate, "MAGIC_EVASION_RATE", "mEvas"),
        (Stat::RunSpeed, "RUN_SPEED", "runSpd"),
        (Stat::WalkSpeed, "WALK_SPEED", "walkSpd"),
    ]
};

/// `player.getAI().getIntention().name()` read off the port's player state:
/// a cast in flight (`CAST`, `useMagic`'s intention; the port keeps the one
/// the cast resumes as the `Intent`), else the standing intent (attack /
/// cast / interact / pick-up / follow), else the ordered walk (`MOVE_TO`,
/// [`crate::game_loop::space::position::move_to::is_move_to_intention`]), sitting
/// (`REST`), else `IDLE`. A follow or a walk no intention ordered is not an
/// intention of its own: a walk-to-cast's follow left running and a move the
/// AI made show the intention as it is. A player's AI is never `ACTIVE`: it
/// starts `IDLE` (`AbstractAI._intention`), and `PlayerAI.onIntentionActive`
/// is `setIntention(IDLE)`, so every `setIntention(ACTIVE)` that ends a move
/// (`onActionArrived`), a teleport or a lost target lands on `IDLE` too.
pub(crate) fn player_intention_name(world: &World, oid: i32) -> &'static str {
    use data::model::PlayerIntent;
    if world
        .objects
        .has_component::<components::combat::Casting>(&oid)
    {
        return "CAST";
    }
    if let Some(intent) = world
        .objects
        .get_component::<components::combat::Intent>(&oid)
    {
        return match intent.0 {
            PlayerIntent::Attack { .. } => "ATTACK",
            PlayerIntent::Cast { .. } => "CAST",
            PlayerIntent::Interact { .. } => "INTERACT",
            PlayerIntent::PickUp { .. } => "PICK_UP",
            PlayerIntent::Follow { .. } => "FOLLOW",
        };
    }
    if crate::game_loop::space::position::move_to::is_move_to_intention(world, oid) {
        return "MOVE_TO";
    }
    if world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.sitting)
    {
        return "REST";
    }
    "IDLE"
}

/// `target.getAI().getIntention().name()` for a summon, read off the port's
/// summon state: an owner-ordered cast still walking in (`CAST`), a pick-up
/// order (`PICK_UP`), the AI's attack, the follow, a move under way
/// (`MOVE_TO`), Hold (`setFollowStatus(false)` is `setIntention(IDLE)`), else
/// `ACTIVE`.
fn summon_intention_name(world: &World, oid: i32) -> &'static str {
    use data::model::npc::{NpcAi, NpcIntention};
    if world
        .objects
        .has_component::<components::summons::SummonCastOrder>(&oid)
    {
        return "CAST";
    }
    if world
        .objects
        .has_component::<components::summons::SummonPickup>(&oid)
    {
        return "PICK_UP";
    }
    if world
        .objects
        .get_component::<NpcAi>(&oid)
        .is_some_and(|ai| ai.intention == NpcIntention::Attack)
    {
        return "ATTACK";
    }
    if world
        .objects
        .get_component::<components::summons::ServitorOf>(&oid)
        .is_some_and(|s| s.following)
    {
        return "FOLLOW";
    }
    if world
        .objects
        .has_component::<components::space::Movement>(&oid)
    {
        return "MOVE_TO";
    }
    if world
        .objects
        .has_component::<components::summons::SummonHold>(&oid)
    {
        return "IDLE";
    }
    "ACTIVE"
}

/// Map a `//setparam` stat token to the engine [`Stat`](data::model::stats::Stat).
fn stat_from_name(name: &str) -> Option<data::model::stats::Stat> {
    SETTABLE_STATS
        .iter()
        .find(|(_, e, v)| name.eq_ignore_ascii_case(e) || name.eq_ignore_ascii_case(v))
        .map(|(s, ..)| *s)
}

fn stat_label(stat: data::model::stats::Stat) -> &'static str {
    SETTABLE_STATS
        .iter()
        .find(|(s, ..)| *s == stat)
        .map_or("", |(_, e, _)| e)
}

/// `//remove_clan_penalty join|create <name>` — clear a clan cooldown on the
/// named character: in memory when online, else on the `characters` row.
/// Exactly three tokens, else the usage line.
///
/// **J, fixed:** Java's offline `UPDATE characters SET clan_create_expiry_time
/// WHERE …` has no `= 0`, so it is an SQL error and the penalty stays, while
/// the GM is still told it was removed. The port writes the `0`.
pub(super) fn admin_remove_clan_penalty(world: &mut World, client_id: u32, args: &[&str]) {
    let [kind, name] = args else {
        send_message(
            world,
            client_id,
            "Usage: //remove_clan_penalty join|create charname",
        );
        return;
    };
    let create = kind.eq_ignore_ascii_case("create");
    if let Some(target) = find_online_player(world, name) {
        if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
            if create {
                p.clan_create_expiry_time = 0;
            } else {
                p.clan_join_expiry_time = 0;
            }
        }
    } else if let Some(char_id) = crate::game_loop::mail::char_id_by_name(world, name) {
        let cmd = if create {
            db::DbCommand::UpdateCharClanCreateExpiry { char_id, expiry: 0 }
        } else {
            db::DbCommand::UpdateCharClanJoinExpiry { char_id, expiry: 0 }
        };
        let _ = world.db.send(cmd);
    }
    send_message(
        world,
        client_id,
        &format!("Clan penalty successfully removed to character: {name}"),
    );
}

// ---------------------------------------------------------------------------
// Pet / summon subcommands + `//rec`
// ---------------------------------------------------------------------------

/// `//rec <n>` (`substring(10)`) — set the targeted player's Recommend count
/// (Java `setRecomHave` + `broadcastUserInfo` + both messages). Java's
/// try/catch prints the usage line for a bad number *and* for no target at
/// all (the null target throws); a non-player target is `INVALID_TARGET`.
pub(super) fn admin_rec(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let usage = "Usage: //rec number";
    let Some(val) = args.first().and_then(|a| a.parse::<i32>().ok()) else {
        send_message(world, client_id, usage);
        return;
    };
    let Some(target) = target::current(world, object_id) else {
        send_message(world, client_id, usage);
        return;
    };
    if !world.objects.has_component::<Player>(&target) {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    }
    // Java clamps inside the setter — `setRecomHave` is
    // `Math.min(Math.max(value, 0), 255)` — so `//rec 99999` lands on 255 and
    // `//rec -5` on 0 rather than storing the number typed (GitHub #7).
    let val = crate::game_loop::character::reco::clamp_reco(val);
    let name = world
        .objects
        .get_component_mut::<Player>(&target)
        .map(|p| {
            p.rec_have = val;
            p.name.clone()
        })
        .unwrap_or_default();
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
    if let Some(cid) = helpers::client_for_player(world, target) {
        send_message(
            world,
            cid,
            &format!("A GM changed your Recommend points to {val}"),
        );
    }
    send_message(
        world,
        client_id,
        &format!("{name}'s Recommend changed to {val}"),
    );
}
