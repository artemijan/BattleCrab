//! Fake players (Mobius `Custom/FakePlayers.ini`, `EnableFakePlayers` — False
//! on this dist): NPCs whose template carries a `<fakePlayer>` holder.
//!
//! Ported here: their look (`FakePlayerInfo`, a `CharInfo` in place of
//! `NpcInfo`, and `Npc.sendInfo`'s private-store title),
//! `FakePlayerChatManager` (a whisper answered from `FakePlayerChatData.xml`,
//! `//fakechat`), and the shared pieces of the name lookups that consult
//! `FakePlayerData` (whisper, block, party, trade, duel, post, vote, clan and
//! friend invites, couple actions): each such request is played out against the fake player
//! and refused ten seconds later.
//!
//! Round 43 adds the combat side: `Monster.isAutoAttackable`'s fake arm, the
//! PvP flag a fake player raises when it strikes a playable (its script value,
//! dropped again by `custom/FakePlayers/PvpFlaggingStopTask`) and the one a
//! player raises striking it, the kill rewards both ways (`Npc.doDie`'s karma
//! / PvP, `Player.doDie`'s 150 reputation off the fake player), its shots,
//! and the aggro picks of `AttackableAI.thinkActive`. Round 44 adds its loot:
//! `Attackable.doItemDrop`'s fake-killer drops (`FakePlayerCanDropItems`) and
//! `AttackableAI.thinkActive`'s pickup of them (`FakePlayerCanPickup`).
//!
//! With the system off no template keeps a holder and `FakePlayerData` is
//! empty, so none of this is reached: [`is_fake`] answers false for every
//! object before it reads a template.

use crate::data::fake_player_data::{ChatSearch, FakePlayerInfo};
use crate::enums::ChatType;
use crate::game_loop::character::requests;
use crate::game_loop::helpers;
use crate::model::components::space::{Collision, Position};
use crate::model::ticks::ms_to_ticks;
use crate::network::server_packets::{self as sp, SmParam, sm_ids};
use crate::scheduler::ScheduledTask;
use crate::world::World;

/// `FakePlayerChatManager.MIN_DELAY` / `MAX_DELAY`.
const MIN_DELAY_MS: i32 = 5000;
const MAX_DELAY_MS: i32 = 15000;
/// The fake-player branches' `ThreadPool.schedule(() -> scheduleDeny(..), 10000)`.
const DENY_DELAY_MS: u64 = 10_000;

/// Which request a scheduled refusal answers (each Java packet's own
/// `scheduleDeny`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DenyKind {
    /// `RequestJoinParty`.
    Party,
    /// `TradeRequest`.
    Trade,
    /// `RequestDuelStart`.
    Duel,
    /// `RequestJoinPledge`.
    Pledge,
    /// `RequestFriendInvite`.
    Friend,
    /// `SocialAction.useCoupleSocial`.
    Couple,
}

/// The `<fakePlayer>` holder of the NPC `npc_oid` (`getTemplate().
/// getFakePlayerInfo()`), `None` for any other object (`isFakePlayer()`).
pub(crate) fn info(world: &World, npc_oid: i32) -> Option<&FakePlayerInfo> {
    // No template registered (the system off): skip the template lookup on
    // every NPC info.
    if world.data.npc_data.fake_players().is_empty() {
        return None;
    }
    super::npc_template(world, npc_oid)?.fake_player.as_deref()
}

/// `isFakePlayer()`.
pub(crate) fn is_fake(world: &World, oid: i32) -> bool {
    info(world, oid).is_some()
}

/// `Creature.getFakePlayerDrops()`: the ground items a fake player's kills
/// dropped for it to pick up (`FakePlayerCanPickup`), oldest first. Java
/// clears the list at `onSpawn`; a respawned NPC is a new entity here, so it
/// starts without one.
#[derive(bevy_ecs::component::Component, Debug, Default)]
pub(crate) struct FakePlayerDrops(pub Vec<i32>);

/// `Attackable.doItemDrop`'s fake-player arm (`mainDamageDealer.isFakePlayer()
/// && FAKE_PLAYER_CAN_DROP_ITEMS`), for the `drops` already rolled against
/// the fake player: what the auto-loot test would loot goes nowhere (a fake
/// player has no bag); a herb under `AutoLootHerbs` is trigger-cast on the
/// fake player; anything else lands around the corpse, protected for the fake
/// player, and with `FakePlayerCanPickup` joins its drop list.
pub(crate) fn drop_loot(world: &mut World, victim: i32, fake: i32, drops: Vec<(i32, i64)>) {
    let flying = super::npc_template(world, victim).is_some_and(|t| t.flying);
    let is_raid = super::bosses::raid_curse::gives_raid_curse(world, victim);
    for (item_id, count) in drops {
        let herb = world
            .data
            .item_data
            .get(item_id)
            .is_some_and(|t| t.ex_immediate_effect);
        let cfg = &world.cfg.character;
        let auto_looted = cfg.auto_loot_item_ids.contains(&item_id)
            || flying
            || (!herb && ((!is_raid && cfg.auto_loot) || (is_raid && cfg.auto_loot_raids)));
        if auto_looted {
            // "do nothing"
        } else if cfg.auto_loot_herbs && herb {
            cast_item_skills(world, fake, item_id);
        } else if let Some(dropped) = crate::game_loop::items::ground_items::drop_item_from_npc(
            world, victim, item_id, count, fake,
        ) && world.cfg.custom_misc.fake_player_can_pickup
        {
            match world.objects.get_component_mut::<FakePlayerDrops>(&fake) {
                Some(list) => list.0.push(dropped),
                None => world
                    .objects
                    .add_components(&fake, FakePlayerDrops(vec![dropped])),
            }
        }
    }
}

/// `for (SkillHolder h : item.getAllSkills()) SkillCaster.triggerCast(fake,
/// null, h.getSkill(), null, false)` then `broadcastInfo()` — a herb a fake
/// player takes works on it at once.
fn cast_item_skills(world: &mut World, fake: i32, item_id: i32) {
    let skills: Vec<(i32, i32)> = world
        .data
        .item_data
        .get(item_id)
        .map(|t| {
            t.item_skills
                .iter()
                .copied()
                .chain(
                    t.typed_skills
                        .iter()
                        .filter(|s| {
                            s.kind != crate::data::item_data::template::ItemSkillType::Normal
                        })
                        .map(|s| (s.skill_id, s.level)),
                )
                .collect()
        })
        .unwrap_or_default();
    for (id, level) in skills {
        if let Some(skill) = crate::game_loop::skills::skill_by_id(world, id, level) {
            crate::game_loop::skills::cast::trigger_cast_at_own_target(world, fake, fake, skill);
        }
    }
    super::introduce_npc(world, fake);
}

/// `AttackableAI.thinkActive`'s fake-player branch with a drop list: out of
/// combat, the last item dropped is walked to (past 50 in 2D) or picked up —
/// `Item.pickupMe` (the `GetItem` broadcast, off the ground) and a herb's
/// skills cast on the picker — an item gone from the ground is struck off,
/// and the fake player runs. False with no drop list, where the aggro pick
/// runs instead.
pub(crate) fn think_pickup(world: &mut World, npc: i32) -> bool {
    let Some(&dropped) = world
        .objects
        .get_component::<FakePlayerDrops>(&npc)
        .and_then(|d| d.0.last())
    else {
        return false;
    };
    if crate::game_loop::combat::has_attack_stance(world, npc) {
        return true;
    }
    let pop = |world: &mut World| {
        if let Some(list) = world.objects.get_component_mut::<FakePlayerDrops>(&npc) {
            list.0.pop();
        }
    };
    let spot = world
        .objects
        .get_component::<crate::model::components::commerce::GroundItem>(&dropped)
        .map(|g| g.item_id)
        .zip(crate::game_loop::space::position::maybe_position(
            world, dropped,
        ));
    match (
        spot,
        crate::game_loop::space::position::maybe_position(world, npc),
    ) {
        (Some((item_id, at)), Some(me)) => {
            if me.distance_2d(&at) > 50.0 {
                super::ai::move_npc_to(world, npc, at.x, at.y, at.z);
            } else {
                pop(world);
                if let Some(region) =
                    crate::game_loop::space::position::region_cell_of(world, dropped)
                {
                    crate::game_loop::net::broadcast::broadcast_near_region_in(
                        world,
                        region,
                        helpers::instance_of(world, dropped),
                        &sp::get_item(npc, dropped, at.x, at.y, at.z),
                    );
                    crate::game_loop::items::ground_items::despawn_ground_item(
                        world, dropped, region,
                    );
                }
                let herb = world
                    .data
                    .item_data
                    .get(item_id)
                    .is_some_and(|t| t.ex_immediate_effect);
                if herb {
                    cast_item_skills(world, npc, item_id);
                }
            }
        }
        _ => pop(world),
    }
    super::ai::set_running(world, npc);
    true
}

/// `Monster.isAutoAttackable`'s first arm, for a fake player of a monster
/// type: `FAKE_PLAYER_AUTO_ATTACKABLE || isInCombat() || attacker.isMonster()
/// || (getScriptValue() > 0)`. `None` for any other target.
pub(crate) fn monster_auto_attackable(world: &World, attacker: i32, target: i32) -> Option<bool> {
    info(world, target)?;
    if !super::npc_template(world, target)?.is_monster() {
        return None;
    }
    let attacker_is_monster = super::npc_template(world, attacker).is_some_and(|t| t.is_monster())
        && crate::game_loop::servitor::owner_of(world, attacker).is_none();
    Some(
        world.cfg.custom_misc.fake_player_auto_attackable
            || crate::game_loop::combat::has_attack_stance(world, target)
            || attacker_is_monster
            || script_value(world, target) > 0,
    )
}

/// "Check if fake players should aggro each other": `isFakePlayer() &&
/// !FAKE_PLAYER_AGGRO_FPC && other.isFakePlayer()` — `Creature.doAttack`,
/// `Attackable.addDamageHate` and `RealDamage` then do nothing.
pub(crate) fn spares(world: &World, a: i32, b: i32) -> bool {
    !world.cfg.custom_misc.fake_player_aggro_fpc && is_fake(world, a) && is_fake(world, b)
}

/// The fake player's `getScriptValue()` — 0 unflagged, 1 in combat, 2
/// blinking (`PvpFlaggingStopTask`), drawn as its pvp flag.
fn script_value(world: &World, npc: i32) -> i32 {
    world
        .objects
        .get_component::<crate::model::npc::Npc>(&npc)
        .map_or(0, |n| n.script_value)
}

/// `Player.doAutoAttack`, `Summon.doAttack` and `SkillCaster.callSkill`:
/// `if (target.isFakePlayer() && !FAKE_PLAYER_AUTO_ATTACKABLE)
/// player.updatePvPStatus()` — striking a fake player flags the player as
/// striking a player would. `striker` may be a summon, whose acting player
/// (`caster.asPlayer()`) is flagged.
pub(crate) fn flag_striker(world: &mut World, striker: i32, target: i32) {
    if world.cfg.custom_misc.fake_player_auto_attackable || !is_fake(world, target) {
        return;
    }
    let player = crate::game_loop::combat::pvp::acting_player(world, striker);
    if world.objects.has_component::<crate::model::Player>(&player) {
        crate::game_loop::combat::pvp::update_pvp_status(world, player);
    }
}

/// `Creature.doAutoAttack`'s and `SkillCaster.callSkill`'s fake-player arm: a
/// fake player striking a playable or another fake player (without
/// `FakePlayerAutoAttackable`) goes "in combat" — script value 1, a fresh
/// `FakePlayerInfo` to show the flag, and `PvpFlaggingStopTask`'s
/// `FLAG_CHECK`.
pub(crate) fn flag_on_strike(world: &mut World, npc: i32, target: i32) {
    if world.cfg.custom_misc.fake_player_auto_attackable || !is_fake(world, npc) {
        return;
    }
    if !(helpers::is_playable(world, target) || is_fake(world, target)) {
        return;
    }
    if script_value(world, npc) == 1 {
        return;
    }
    if let Some(n) = world
        .objects
        .get_component_mut::<crate::model::npc::Npc>(&npc)
    {
        n.script_value = 1;
    }
    super::introduce_npc(world, npc);
    notify_flag_check(world, npc);
}

/// The fake player's `getTarget()`: its own selection when a script set one,
/// else, while it fights, the most hated creature it is attacking (the port's
/// NPC AI keeps its target as the aggro list).
pub(crate) fn npc_target(world: &World, npc: i32) -> Option<i32> {
    crate::game_loop::combat::target::current(world, npc).or_else(|| {
        let attacking = world
            .objects
            .get_component::<crate::model::npc::NpcAi>(&npc)
            .is_some_and(|ai| ai.intention == crate::model::npc::NpcIntention::Attack);
        if !attacking {
            return None;
        }
        world
            .objects
            .get_component::<crate::model::npc::AggroList>(&npc)
            .and_then(crate::model::npc::AggroList::most_hated)
    })
}

/// `PvpFlaggingStopTask`'s script name, which the engine notifies
/// (`ScriptManager.getScript("PvpFlaggingStopTask")`).
pub(crate) const PVP_FLAGGING_STOP_TASK: &str = "PvpFlaggingStopTask";

/// `ScriptManager.getScript("PvpFlaggingStopTask").notifyEvent("FLAG_CHECK",
/// npc, null)`.
fn notify_flag_check(world: &mut World, npc: i32) {
    crate::game_loop::quests::dispatch::process_quest_event(
        world,
        0,
        0,
        npc,
        PVP_FLAGGING_STOP_TASK,
        "FLAG_CHECK",
    );
}

/// `Npc.doDie`'s fake-player arm: a playable's kill of an unflagged fake
/// player with no karma (`isScriptValue(0) && getReputation() >= 0`) costs
/// the killer's player karma and counts a PK (`FakePlayerUnflaggedKillsKarma`),
/// with the PK reward item; any other counts a PvP kill
/// (`FakePlayerKillsRewardPvP`) with the PvP reward item. The announcement
/// lines (`AnnouncePkPvP`, off on this dist) are not ported for any kill.
pub(crate) fn on_killed(world: &mut World, npc: i32, killer: i32) {
    use crate::enums::UserInfoType;
    use crate::game_loop::combat::pvp;
    if killer == 0 || !is_fake(world, npc) || !helpers::is_playable(world, killer) {
        return;
    }
    let player = pvp::acting_player(world, killer);
    let Some((reputation, pk_kills)) = world
        .objects
        .get_component::<crate::model::Player>(&player)
        .map(|p| (p.reputation, p.pk_kills))
    else {
        return;
    };
    let (value, npc_reputation) = world
        .objects
        .get_component::<crate::model::npc::Npc>(&npc)
        .map_or((0, 0), |n| (n.script_value, n.reputation));
    let cfg = &world.cfg.custom_misc;
    let (kill_karma, kill_pvp) = (cfg.fake_player_kill_karma, cfg.fake_player_kill_pvp);
    if value == 0 && npc_reputation >= 0 {
        if !kill_karma {
            return;
        }
        // `Formulas.calculateKarmaGain(getPkKills(), killer.isSummon())`.
        let gain = if crate::game_loop::servitor::owner_of(world, killer).is_some() {
            pvp::calculate_summon_karma_gain(pk_kills)
        } else {
            pvp::calculate_karma_gain(pk_kills)
        };
        pvp::set_reputation(world, player, reputation - gain);
        if let Some(p) = world
            .objects
            .get_component_mut::<crate::model::Player>(&player)
        {
            p.pk_kills += 1;
        }
        crate::game_loop::character::player_info::broadcast_user_info_of(
            world,
            player,
            &[UserInfoType::Social],
        );
        crate::game_loop::items::check_item_restriction(world, player);
        if world.cfg.pvp_reward.reward_pk {
            pvp::pay_kill_reward_item(world, player, npc, false);
        }
        announce_kill(world, player, npc, true);
    } else if kill_pvp {
        if let Some(p) = world
            .objects
            .get_component_mut::<crate::model::Player>(&player)
        {
            p.pvp_kills += 1;
        }
        crate::game_loop::character::player_info::broadcast_user_info_of(
            world,
            player,
            &[UserInfoType::Social],
        );
        if world.cfg.pvp_reward.reward_pvp {
            pvp::pay_kill_reward_item(world, player, npc, true);
        }
        announce_kill(world, player, npc, false);
    }
}

/// `Npc.doDie`'s "announce pk" / "announce pvp" (`AnnouncePkPvP`): the
/// player who killed the fake player, unless a GM, is named with it.
fn announce_kill(world: &World, player: i32, npc: i32, pk: bool) {
    if helpers::is_gm(world, player) {
        return;
    }
    let killer = helpers::player_name_or_empty(world, player);
    let target = object_name(world, npc).unwrap_or_default();
    crate::game_loop::combat::pvp::announce_pk_pvp(world, &killer, &target, pk);
}

/// `Player.doDie`'s fake-player line: `if (fpcKill && FAKE_PLAYER_KILL_KARMA
/// && (_pvpFlag == 0) && (getReputation() >= 0)) killer.setReputation(
/// killer.getReputation() - 150)` — a fake player that kills an unflagged
/// player with no karma turns red, and is then a free kill ([`on_killed`]).
pub(crate) fn on_player_killed(world: &mut World, player: i32, killer: i32) {
    if !world.cfg.custom_misc.fake_player_kill_karma || !is_fake(world, killer) {
        return;
    }
    let flagged = crate::game_loop::combat::pvp::flag_of(world, player) != 0;
    let lawful = world
        .objects
        .get_component::<crate::model::Player>(&player)
        .is_some_and(|p| p.reputation >= 0);
    if flagged || !lawful {
        return;
    }
    if let Some(n) = world
        .objects
        .get_component_mut::<crate::model::npc::Npc>(&killer)
    {
        n.reputation -= 150;
    }
}

/// `World.getVisibleObjectsInRange(npc, Creature.class, range)` less the dead:
/// the players and NPCs of the surrounding regions, in its instance, within
/// `range` in 3D.
fn live_creatures_in_range(world: &World, npc: i32, range: f64) -> Vec<i32> {
    let (Some(region), Some(me)) = (
        crate::game_loop::space::position::region_cell_of(world, npc),
        crate::game_loop::space::position::maybe_position(world, npc),
    ) else {
        return Vec::new();
    };
    let instance = helpers::instance_of(world, npc);
    let near = |oid: i32| {
        oid != npc
            && helpers::instance_of(world, oid) == instance
            && !helpers::is_dead(world, oid)
            && crate::game_loop::space::position::maybe_position(world, oid).is_some_and(|p| {
                let (dx, dy, dz) = (
                    f64::from(p.x - me.x),
                    f64::from(p.y - me.y),
                    f64::from(p.z - me.z),
                );
                dx * dx + dy * dy + dz * dz <= range * range
            })
    };
    let mut out: Vec<i32> = world
        .players_visible_from(region)
        .filter(|&p| near(p))
        .collect();
    out.extend(
        world
            .npcs_visible_from(region)
            .into_iter()
            .filter(|&n| near(n)),
    );
    out
}

/// `AttackableAI.thinkActive`'s fake-player branch (`npc.isFakePlayer() &&
/// npc.isAggressive()`, its drop list empty): of the creatures in aggro range
/// it may pick — a fake player with `FakePlayerAggroFPC`, a monster that is no
/// fake player with `FakePlayerAggroMonsters`, a player with
/// `FakePlayerAggroPlayers` — the nearest in 2D it does not hate yet takes 1
/// hate (`addDamageHate(nearestTarget, 0, 1)`). No line of sight, no
/// `isAggressiveTowards`: Java asks neither.
pub(crate) fn pick_target(world: &mut World, npc: i32, aggro_range: i32) {
    let cfg = &world.cfg.custom_misc;
    let (fpc, monsters, players) = (
        cfg.fake_player_aggro_fpc,
        cfg.fake_player_aggro_monsters,
        cfg.fake_player_aggro_players,
    );
    let candidates: Vec<i32> = live_creatures_in_range(world, npc, f64::from(aggro_range))
        .into_iter()
        .filter(|&t| {
            let fake = is_fake(world, t);
            (fpc && fake)
                || (monsters
                    && !fake
                    && super::npc_template(world, t).is_some_and(|t| t.is_monster()))
                || (players && world.objects.has_component::<crate::model::Player>(&t))
        })
        .collect();
    let Some(me) = crate::game_loop::space::position::maybe_position(world, npc) else {
        return;
    };
    let mut nearest = None;
    let mut closest = f64::MAX;
    for t in candidates {
        let hating = super::ai::hate::get_hating(world, npc, t);
        let Some(at) = crate::game_loop::space::position::maybe_position(world, t) else {
            continue;
        };
        let distance = me.distance_2d(&at);
        if hating == 0.0 && closest > distance {
            nearest = Some(t);
            closest = distance;
        }
    }
    if let Some(t) = nearest
        && let Some(aggro) = world
            .objects
            .get_component_mut::<crate::model::npc::AggroList>(&npc)
    {
        aggro.0.entry(t).or_default().hate += 1.0;
    }
}

/// The fake-player leg of `AttackableAI.thinkActive`'s aggro scan, for an
/// aggressive monster or a guard (`range` 500): each fake player in range that
/// `isAggressiveTowards` passes — alive, not invulnerable, open to this NPC
/// (`isAutoAttackable`) and in sight — is noticed with `addDamageHate(t, 0,
/// 0)` while it is not hated; a fake player scanning only with
/// `FakePlayerAggroFPC`. Nothing without fake player templates.
pub(crate) fn notice_fake_players(world: &mut World, npc: i32, range: f64) {
    if world.data.npc_data.fake_players().is_empty() {
        return;
    }
    if is_fake(world, npc) && !world.cfg.custom_misc.fake_player_aggro_fpc {
        return;
    }
    let Some(from) = crate::game_loop::space::position::maybe_position(world, npc) else {
        return;
    };
    // `isAggressiveTowards`' `me.isMonster()` arm, for a target with no player
    // behind it: without `AltMobAgroInPeaceZone` (True on the dist) a monster
    // leaves alone a fake player standing in a peace zone that is also a
    // `NO_PVP` one.
    let peace_spared = !world.cfg.npc.alt_mob_agro_in_peace_zone
        && super::npc_template(world, npc).is_some_and(|t| t.is_monster());
    let seen: Vec<i32> = live_creatures_in_range(world, npc, range)
        .into_iter()
        .filter(|&t| {
            is_fake(world, t)
                && !(peace_spared
                    && crate::game_loop::space::zones::in_zone(
                        world,
                        t,
                        crate::data::zone_data::ZoneKind::Peace,
                    )
                    && crate::game_loop::space::zones::in_no_pvp(world, t))
                && !helpers::is_alike_dead(world, t)
                && !crate::game_loop::combat::damage_message::is_invul(world, t)
                && crate::game_loop::combat::target::is_auto_attackable(world, npc, t)
                && crate::game_loop::space::position::maybe_position(world, t).is_some_and(|to| {
                    crate::game_loop::space::position::can_see_object(world, npc, &from, t, &to)
                })
        })
        .collect();
    for t in seen {
        if super::ai::hate::get_hating(world, npc, t) == 0.0
            && let Some(aggro) = world
                .objects
                .get_component_mut::<crate::model::npc::AggroList>(&npc)
        {
            // `addDamageHate(t, 0, 0)`: a zero aggro adds 1.
            aggro.0.entry(t).or_default().hate += 1.0;
        }
    }
}

/// `FakePlayerData.isTalkable(name)` and, when it is, `getProperName(name)`:
/// the fake player's name as written.
pub(crate) fn talkable_name(world: &World, name: &str) -> Option<String> {
    let data = world.data.npc_data.fake_players();
    if !data.is_talkable(name) {
        return None;
    }
    data.proper_name(name).map(str::to_string)
}

/// `object.getName()` of any world object — a player's name or an NPC's —
/// for the lookups that start from an object id (`TradeRequest`,
/// `RequestVoteNew`, `RequestJoinPledge`).
pub(crate) fn object_name(world: &World, oid: i32) -> Option<String> {
    if let Some(p) = world.objects.get_component::<crate::model::Player>(&oid) {
        return Some(p.name.clone());
    }
    super::npc_template(world, oid).map(|t| t.name.clone())
}

/// `World.getVisibleObjectsInRange(player, Npc.class, range)` holding one
/// whose `getName()` is `name`.
pub(crate) fn npc_named_in_range(world: &World, viewer: i32, name: &str, range: f64) -> bool {
    let Some(region) = crate::game_loop::space::position::region_cell_of(world, viewer) else {
        return false;
    };
    let instance = helpers::instance_of(world, viewer);
    world.npcs_visible_from(region).into_iter().any(|npc| {
        npc != viewer
            && helpers::instance_of(world, npc) == instance
            && super::npc_template(world, npc).is_some_and(|t| t.name == name)
            && crate::game_loop::space::distance::within_3d(world, viewer, npc, range)
    })
}

/// `player.blockRequest()` and the 10 s `scheduleDeny`.
pub(crate) fn schedule_deny(world: &mut World, oid: i32, kind: DenyKind, name: &str) {
    requests::block_request(world, oid);
    let at = world.tick + ms_to_ticks(DENY_DELAY_MS);
    world.scheduler.schedule(
        at,
        ScheduledTask::FakePlayerDeny {
            object_id: oid,
            kind,
            name: name.to_string(),
        },
    );
}

/// The `scheduleDeny` bodies: the refusal, then `onTransactionResponse()`.
pub(crate) fn deny(world: &mut World, oid: i32, kind: DenyKind, name: &str) {
    if world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .is_none()
    {
        return;
    }
    let text = || [SmParam::Text(name.to_string())];
    match kind {
        DenyKind::Party => {
            let id = if world
                .objects
                .has_component::<crate::model::components::social::PartyRef>(&oid)
            {
                sm_ids::THE_PLAYER_DECLINED_TO_JOIN_YOUR_PARTY
            } else {
                sm_ids::THE_PARTY_HAS_DISPERSED
            };
            helpers::send_sm_to_player(world, oid, id, &[]);
        }
        DenyKind::Trade => helpers::send_sm_to_player(
            world,
            oid,
            sm_ids::C1_HAS_DENIED_YOUR_REQUEST_TO_TRADE,
            &text(),
        ),
        DenyKind::Duel => helpers::send_sm_to_player(
            world,
            oid,
            sm_ids::C1_HAS_DECLINED_YOUR_CHALLENGE_TO_A_DUEL,
            &text(),
        ),
        DenyKind::Pledge => helpers::send_sm_to_player(
            world,
            oid,
            sm_ids::S1_DID_NOT_RESPOND_INVITATION_TO_THE_CLAN_HAS_BEEN_CANCELLED,
            &text(),
        ),
        DenyKind::Friend => helpers::send_sm_to_player(
            world,
            oid,
            sm_ids::YOU_HAVE_FAILED_TO_ADD_A_FRIEND_TO_YOUR_FRIENDS_LIST,
            &[],
        ),
        DenyKind::Couple => {
            helpers::send_sm_to_player(world, oid, sm_ids::THE_COUPLE_ACTION_WAS_DENIED, &[]);
        }
    }
    requests::on_transaction_response(world, oid);
}

/// The live NPC of the fake player `fpc_name` (`SpawnTable.getAnySpawn(
/// getNpcIdByName(name)).getLastSpawn()`).
fn spawned_npc(world: &World, fpc_name: &str) -> Option<i32> {
    let npc_id = world
        .data
        .npc_data
        .fake_players()
        .npc_id_by_name(fpc_name)?;
    world.npcs_with_id(npc_id).first().copied()
}

/// `FakePlayerChatManager.sendChat`: the fake player whispers `message` to
/// `player` — `CreatureSay(npc, WHISPER, fpcName, message)`, whose whisper
/// tail is a 0 mask and the NPC's level. Nothing without a spawned NPC.
pub(crate) fn send_chat(world: &World, player: i32, fpc_name: &str, message: &str) {
    let Some(npc) = spawned_npc(world, fpc_name) else {
        return;
    };
    let level = super::npc_template(world, npc).map_or(0, |t| t.level);
    let say = sp::creature_say(npc, ChatType::Whisper, fpc_name, message, Some((0, level)));
    helpers::send_to_player(world, player, say.clone());
    // `CreatureSay.runImpl`: the receiver's snoopers see it too.
    crate::game_loop::social::chat::mirror_say(world, player, &say);
}

/// `FakePlayerChatManager.manageChat(player, fpcName, message)`: the answer
/// comes 5 to 15 seconds later.
pub(crate) fn manage_chat(world: &mut World, player: i32, fpc_name: &str, message: &str) {
    let delay = world.draw_range(MIN_DELAY_MS, MAX_DELAY_MS);
    let at = world.tick + ms_to_ticks(delay);
    world.scheduler.schedule(
        at,
        ScheduledTask::FakePlayerChat {
            object_id: player,
            fpc_name: fpc_name.to_string(),
            message: message.to_string(),
        },
    );
}

/// `Rnd.nextBoolean() ? a : Rnd.nextBoolean() ? b : c`.
fn pick3<'a>(world: &World, a: &'a str, b: &'a str, c: &'a str) -> &'a str {
    if world.draw(2) == 0 {
        a
    } else if world.draw(2) == 0 {
        b
    } else {
        c
    }
}

/// `FakePlayerChatManager.manageResponce`: the "can you see me" question,
/// then every matching row of the table (this fake player's or `ALL`'s)
/// answers with one of its answers — each match sends its own line.
pub(crate) fn manage_response(world: &mut World, player: i32, fpc_name: &str, message: &str) {
    if world
        .objects
        .get_component::<crate::model::Player>(&player)
        .is_none()
    {
        return;
    }
    let text = message.to_lowercase();
    if text.contains("can you see me")
        && let Some(npc) = spawned_npc(world, fpc_name)
    {
        let line = if crate::game_loop::space::distance::distance_2d(world, npc, player)
            .is_some_and(|d| d < 3000.0)
        {
            let pos = |oid| world.objects.get_component::<Position>(&oid).copied();
            let sees = matches!((pos(npc), pos(player)), (Some(from), Some(to))
                if crate::game_loop::space::position::can_see_object(world, npc, &from, player, &to));
            let invisible = world
                .objects
                .get_component::<crate::model::components::player::AdminFlags>(&player)
                .is_some_and(|f| f.hidden);
            if sees && !invisible {
                pick3(world, "i am not blind", "of course i can", "yes")
            } else {
                pick3(
                    world,
                    "i know you are around",
                    "not at the moment :P",
                    "no, where are you?",
                )
            }
        } else {
            pick3(world, "nope, can't see you", "nope", "no")
        };
        send_chat(world, player, fpc_name, line);
        return;
    }
    let rows: Vec<_> = world
        .data
        .npc_data
        .fake_players()
        .chat()
        .iter()
        .filter(|row| row.fpc_name == fpc_name || row.fpc_name == "ALL")
        .filter(|row| {
            let first = row.search_text.first().map_or("", String::as_str);
            match row.search {
                ChatSearch::Equals => text == first,
                ChatSearch::StartsWith => text.starts_with(first),
                ChatSearch::Contains => row.search_text.iter().all(|w| text.contains(w.as_str())),
                ChatSearch::Other => false,
            }
        })
        .map(|row| row.answers.clone())
        .collect();
    for answers in rows {
        let pick = world.draw(answers.len() as i32) as usize;
        if let Some(answer) = answers.get(pick) {
            send_chat(world, player, fpc_name, answer);
        }
    }
}

/// `ChatWhisper`'s fake-player branch (`FAKE_PLAYERS_ENABLED &&
/// getProperName(target) != null`): `None` when `target` names no fake
/// player, else handled — a talkable one with `FakePlayerChat` on gets the
/// echo (`CreatureSay(activeChar, null, "->" + name, …)`: the GM bit and the
/// level as the mask) and an answer later; with the chat off it is message
/// refusal; a mute one is not online.
pub(crate) fn whisper(
    world: &mut World,
    client_id: u32,
    sender: i32,
    target: &str,
    text: &str,
) -> Option<()> {
    if !world.cfg.custom_misc.fake_players_enabled {
        return None;
    }
    let name = world
        .data
        .npc_data
        .fake_player_proper_name(target)?
        .to_string();
    if !world.data.npc_data.fake_players().is_talkable(target) {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::THAT_PLAYER_IS_NOT_ONLINE);
        return Some(());
    }
    if !world.cfg.custom_misc.fake_player_chat {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THAT_PERSON_IS_IN_MESSAGE_REFUSAL_MODE,
        );
        return Some(());
    }
    let level = world
        .objects
        .get_component::<crate::model::Player>(&sender)
        .map(|p| p.level)?;
    let mask = if helpers::is_gm(world, sender) {
        0x10
    } else {
        0
    };
    let echo_name = format!("->{name}");
    let echo = sp::creature_say(
        sender,
        ChatType::Whisper,
        &echo_name,
        text,
        Some((mask, level)),
    );
    helpers::send_to_client(world, client_id, echo.clone());
    crate::game_loop::social::chat::ChatLine {
        packet: &echo,
        chat_type: ChatType::Whisper,
        name: &echo_name,
        text,
    }
    .mirror(world, sender);
    manage_chat(world, sender, &name, text);
    Some(())
}

/// `new FakePlayerInfo(npc)`: the fake player drawn as a player.
pub(crate) fn info_bytes(world: &World, npc_oid: i32) -> Option<bytes::Bytes> {
    let fpc = info(world, npc_oid)?;
    let mut v = crate::model::npc::NpcView::of(&world.objects, npc_oid)?;
    v.in_water = crate::game_loop::space::visibility::in_water_zone(world, npc_oid);
    let t = v.npc.template(&world.data)?;
    let clan = world.clans.get(&fpc.clan_id);
    let collision = world
        .objects
        .get_component::<Collision>(&npc_oid)
        .map_or((t.collision_radius, t.collision_height), |c| {
            (c.radius, c.height)
        });
    let visuals = crate::game_loop::skills::abnormal::visual_effects(world, npc_oid);
    Some(bytes::Bytes::from(sp::fake_player_info(
        &v, t, fpc, clan, collision, &visuals,
    )))
}

/// `Npc.sendInfo`'s private-store support: the store title a fake player
/// with a `privateStoreType` and a message shows (1 sell, 3 buy, 5
/// manufacture, 8 package sell).
pub(crate) fn store_message(world: &World, npc_oid: i32) -> Option<Vec<u8>> {
    let fpc = info(world, npc_oid)?;
    let message = fpc.private_store_message.as_str();
    if fpc.private_store_type <= 0 || message.is_empty() {
        return None;
    }
    match fpc.private_store_type {
        1 => Some(sp::msg_sell(npc_oid, message)),
        3 => Some(sp::msg_buy(npc_oid, message)),
        5 => Some(sp::recipe_shop_msg(npc_oid, message)),
        8 => Some(sp::ex_private_store_whole_msg(npc_oid, message)),
        _ => None,
    }
}
