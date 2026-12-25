//! The `ScheduledTask` dispatch table: route every timer due this tick to its
//! owning module — the timer face of `dispatch.rs`'s packet routing.

use super::activities::fishing;
use super::activities::four_sepulchers;
use super::activities::monster_race;
use super::admin;
use super::character::pc_cafe;
use super::character::player_info;
use super::character::reco;
use super::character::sit_stand;
use super::clans;
use super::combat;
use super::commerce::shop;
use super::events;
use super::items::cursed_weapon;
use super::mail;
use super::manor;
use super::moderation::bot_report;
use super::moderation::punishment;
use super::npc;
use super::olympiad;
use super::party;
use super::quests;
use super::servitor;
use super::servitor::tamed_beast;
use super::siege;
use super::siege::treasury;
use super::skills;
use super::skills::cubic;
use super::skills::effect_point;
use super::space::boats;
use super::space::instances;
use super::space::water;
use super::upkeep::daily_tasks;
use super::upkeep::restart;
use crate::game_loop::combat::duel;
use crate::game_loop::items::ground_items;
use crate::game_loop::items::item_auction;
use crate::game_loop::items::item_mana;
use crate::game_loop::npc::area;
use crate::game_loop::npc::bosses::antharas;
use crate::game_loop::npc::bosses::baium;
use crate::game_loop::npc::bosses::boss_respawn;
use crate::game_loop::npc::bosses::core_boss;
use crate::game_loop::npc::bosses::frintezza;
use crate::game_loop::npc::bosses::grand_boss;
use crate::game_loop::npc::bosses::orfen;
use crate::game_loop::npc::bosses::queen_ant;
use crate::game_loop::npc::bosses::sailren;
use crate::game_loop::npc::bosses::valakas;
use crate::game_loop::npc::doors;
use crate::game_loop::npc::minions;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use npc::ai;
use skills::abnormal;
use skills::cast::handle_cast_end;
use skills::cast::handle_skill_finish;
use skills::cast::handle_skill_launch;
use skills::effects::handle_buff_finish_of;
/// Dispatch every `Scheduler`-due task for this tick. Split from
/// `World::drain_due_tasks` because task handlers need to send packets to
/// `world.clients` — the same reason packet dispatch lives here too.
///
/// Each task family goes whole to one `run_*_task` below, so this match is
/// the index of which area owns which timer.
pub(crate) fn apply_due_tasks(world: &mut World) {
    for task in world.drain_due_tasks() {
        match task {
            ScheduledTask::Noop { .. } => {}
            task @ (ScheduledTask::AbilityLearnDone { .. }
            | ScheduledTask::SkillLaunch { .. }
            | ScheduledTask::SkillFinish { .. }
            | ScheduledTask::CallSkillCast { .. }
            | ScheduledTask::CastTask { .. }
            | ScheduledTask::CastEnd { .. }
            | ScheduledTask::ChannelingTick { .. }
            | ScheduledTask::EffectPointCast { .. }
            | ScheduledTask::TrapTick { .. }
            | ScheduledTask::MaxVitalHeal { .. }
            | ScheduledTask::TrapTrigger { .. }
            | ScheduledTask::TrapUnsummon { .. }
            | ScheduledTask::EffectPointDespawn { .. }
            | ScheduledTask::RefreshVisuals { .. }
            | ScheduledTask::BuffExpire { .. }
            | ScheduledTask::AlterSkillReset { .. }
            | ScheduledTask::SkillsReenable { .. }
            | ScheduledTask::CubicAction { .. }
            | ScheduledTask::DamOverTimeTick { .. }
            | ScheduledTask::GetMomentumTick { .. }
            | ScheduledTask::ResetCharges { .. }
            | ScheduledTask::ResetSouls { .. }) => run_skill_task(world, task),
            task @ (ScheduledTask::ArrivedRevalidate { .. }
            | ScheduledTask::AttackerRespawn { .. }
            | ScheduledTask::AttackHit { .. }
            | ScheduledTask::AttackFinish { .. }
            | ScheduledTask::DuelCountdown { .. }
            | ScheduledTask::DuelTick { .. }
            | ScheduledTask::DuelEnd { .. }) => run_combat_task(world, task),
            task @ (ScheduledTask::GrandBossRespawn { .. }
            | ScheduledTask::QueenAntHeal { .. }
            | ScheduledTask::QueenAntDistanceCheck { .. }
            | ScheduledTask::QueenAntAction { .. }
            | ScheduledTask::OrfenDistanceCheck { .. }
            | ScheduledTask::BaiumSelectTarget
            | ScheduledTask::BaiumCinematic { .. }
            | ScheduledTask::BaiumCheckAttack { .. }
            | ScheduledTask::BaiumClearZone
            | ScheduledTask::BaiumManageSkills { .. }
            | ScheduledTask::SailrenBeginFight
            | ScheduledTask::SailrenSpawn
            | ScheduledTask::SailrenAttackEnable { .. }
            | ScheduledTask::SailrenTimeOut { .. }
            | ScheduledTask::SailrenCheckAttack { .. }
            | ScheduledTask::ValakasCinematic { .. }
            | ScheduledTask::ValakasBeginning
            | ScheduledTask::ValakasDeathCinematic { .. }
            | ScheduledTask::ValakasRemovePlayers
            | ScheduledTask::ValakasRegen { .. }
            | ScheduledTask::ValakasSkillTask { .. }
            | ScheduledTask::AntharasSpawn
            | ScheduledTask::AntharasMinionWave { .. }
            | ScheduledTask::AntharasCinematic { .. }
            | ScheduledTask::AntharasSocial { .. }
            | ScheduledTask::AntharasClearZone
            | ScheduledTask::AntharasSetRegen { .. }
            | ScheduledTask::AntharasCheckAttack { .. }
            | ScheduledTask::AntharasManageSkill { .. }
            | ScheduledTask::AntharasUsedFear { .. }
            | ScheduledTask::AntharasFearMoveTimeover { .. }
            | ScheduledTask::AntharasFearCooltime { .. }
            | ScheduledTask::CoreMinionRespawn { .. }
            | ScheduledTask::CoreDespawnMinions
            | ScheduledTask::GrandBossStore
            | ScheduledTask::OrfenCheck { .. }
            | ScheduledTask::OrfenGuardRespawn { .. }
            | ScheduledTask::OrfenDespawnGuards
            | ScheduledTask::FrintezzaIntro { .. }
            | ScheduledTask::FrintezzaFight { .. }
            | ScheduledTask::FrintezzaSong { .. }
            | ScheduledTask::FrintezzaDemons { .. }
            | ScheduledTask::FrintezzaFinish { .. }
            | ScheduledTask::ScarletSkill { .. }
            | ScheduledTask::BossRespawn { .. }) => run_boss_task(world, task),
            task @ (ScheduledTask::NpcMoveFinished { .. }
            | ScheduledTask::MpReward { .. }
            | ScheduledTask::DoppelgangerTick { .. }
            | ScheduledTask::DecoyTick { .. }
            | ScheduledTask::FakePlayerChat { .. }
            | ScheduledTask::FakePlayerDeny { .. }
            | ScheduledTask::MammonRespawn
            | ScheduledTask::GuardRandomWalk { .. }
            | ScheduledTask::CastleMassTeleport { .. }
            | ScheduledTask::DayNightCheck { .. }
            | ScheduledTask::EilhalderDespawnRetry
            | ScheduledTask::FogRefresh
            | ScheduledTask::SprigantTrap { .. }
            | ScheduledTask::TrexAttack { .. }
            | ScheduledTask::DespawnNpc { .. }
            | ScheduledTask::NpcSuicide { .. }
            | ScheduledTask::NpcAttackReady { .. }
            | ScheduledTask::MinionRespawn { .. }
            | ScheduledTask::NpcDecay { .. }
            | ScheduledTask::NpcRespawn { .. }
            | ScheduledTask::RuntimeSpawnRespawn { .. }
            | ScheduledTask::WalkerStart { .. }
            | ScheduledTask::NpcFollow { .. }
            | ScheduledTask::DoorAutoClose { .. }
            | ScheduledTask::DoorTimerToggle { .. }) => run_npc_task(world, task),
            task @ (ScheduledTask::PetEvolveFinalizer { .. }
            | ScheduledTask::ServitorLifeTick { .. }
            | ScheduledTask::NoLandingDismount { .. }
            | ScheduledTask::SinEaterTalk { .. }
            | ScheduledTask::TamedBeastDuration { .. }
            | ScheduledTask::TamedBeastFollow { .. }
            | ScheduledTask::MountFeedTick { .. }
            | ScheduledTask::PetFeedTick { .. }
            | ScheduledTask::BabyPetHealTick { .. }
            | ScheduledTask::SummonAvoid { .. }) => run_servitor_task(world, task),
            task @ (ScheduledTask::HennaExpire { .. }
            | ScheduledTask::FlyMoveStart { .. }
            | ScheduledTask::ClassChange { .. }
            | ScheduledTask::ItemManaTick { .. }
            | ScheduledTask::ItemLifeTimeCheck { .. }
            | ScheduledTask::WarnUserTakeBreak { .. }
            | ScheduledTask::DismountWaterUserInfo { .. }
            | ScheduledTask::EquipSlotResend { .. }
            | ScheduledTask::ClearBlink { .. }
            | ScheduledTask::AuthDeadline { .. }
            | ScheduledTask::ShortcutInit { .. }
            | ScheduledTask::BroadcastCharInfo { .. }
            | ScheduledTask::RecoGive { .. }
            | ScheduledTask::PcCafeReward { .. }
            | ScheduledTask::DisconnectedLogout { .. }
            | ScheduledTask::PremiumExpire { .. }
            | ScheduledTask::InventoryEnable { .. }
            | ScheduledTask::SitDownFinish { .. }
            | ScheduledTask::StandUpFinish { .. }
            | ScheduledTask::CursedWeaponExpiry { .. }) => run_player_task(world, task),
            task @ (ScheduledTask::CaptchaCountdown { .. }
            | ScheduledTask::CaptchaTimeout { .. }
            | ScheduledTask::CaptchaJailWarning { .. }
            | ScheduledTask::JailReturn { .. }
            | ScheduledTask::BotReportPointsReset
            | ScheduledTask::PunishmentExpire { .. }
            | ScheduledTask::ChatBanVisual { .. }
            | ScheduledTask::JailTeleport { .. }
            | ScheduledTask::IllegalActionPunish { .. }) => run_moderation_task(world, task),
            task @ (ScheduledTask::ServerShutdownTick { .. }
            | ScheduledTask::ServerRestartSchedule
            | ScheduledTask::DebugDoorTick { .. }
            | ScheduledTask::DebugGeoTick { .. }
            | ScheduledTask::DebugMoveTick { .. }
            | ScheduledTask::AutoAnnounce { .. }
            | ScheduledTask::GroundItemDecay { .. }
            | ScheduledTask::DailyReset
            | ScheduledTask::DailyResetSave
            | ScheduledTask::NpcTraceMarker { .. }) => run_server_task(world, task),
            task @ (ScheduledTask::BlockCheckerRound { .. }
            | ScheduledTask::BlockCheckerEnd { .. }
            | ScheduledTask::KrateisClock { .. }
            | ScheduledTask::KrateisMatch { .. }
            | ScheduledTask::ColiseumPeriod { .. }
            | ScheduledTask::ColiseumArena { .. }
            | ScheduledTask::Ceremony(..)
            | ScheduledTask::BlockCheckerGirlLeaves { .. }
            | ScheduledTask::BlockCheckerGirlRespawn { .. }
            | ScheduledTask::FsMysteriousChest { .. }
            | ScheduledTask::FsWaveCheck { .. }
            | ScheduledTask::FsOust { .. }
            | ScheduledTask::FsVictimFlee { .. }
            | ScheduledTask::FsRemovePetrify { .. }
            | ScheduledTask::LongTimeEventStart { .. }
            | ScheduledTask::LongTimeEventEnd { .. }
            | ScheduledTask::FishingReel { .. }
            | ScheduledTask::FishingCast { .. }
            | ScheduledTask::FishingZonePoll { .. }
            | ScheduledTask::TvtTeleportToArena
            | ScheduledTask::TvtStartFight
            | ScheduledTask::TvtEndFight
            | ScheduledTask::TvtResurrect { .. }
            | ScheduledTask::EventSchedule { .. }
            | ScheduledTask::TvtInactivity { .. }
            | ScheduledTask::TvtCountdown { .. }
            | ScheduledTask::TvtRegistrationWarn { .. }
            | ScheduledTask::TvtScoreBoard
            | ScheduledTask::TvtTeleportOut
            | ScheduledTask::MonsterRaceTick) => run_event_task(world, task),
            task @ (ScheduledTask::AirShipArrive { .. }
            | ScheduledTask::AirShipZoneEdge { .. }
            | ScheduledTask::AirShipDepart { .. }
            | ScheduledTask::AirShipDockDecay { .. }
            | ScheduledTask::AirShipCheck { .. }
            | ScheduledTask::AirShipConsumeFuel { .. }
            | ScheduledTask::AirShipEngine { .. }
            | ScheduledTask::ShuttleEngine { .. }
            | ScheduledTask::ShuttleStep { .. }
            | ScheduledTask::BoatArrive { .. }
            | ScheduledTask::BoatStep { .. }
            | ScheduledTask::BoatDepart { .. }
            | ScheduledTask::BoatDwellStage { .. }
            | ScheduledTask::BoatVoyageShout { .. }
            | ScheduledTask::InstanceEjectDead { .. }
            | ScheduledTask::InstanceEmptyCheck { .. }
            | ScheduledTask::InstanceCleanUp { .. }
            | ScheduledTask::InstanceDestroy { .. }
            | ScheduledTask::InstanceNpcRespawn { .. }) => run_space_task(world, task),
            task @ (ScheduledTask::UpdateClanRanks
            | ScheduledTask::ClanHallAuctionEnd
            | ScheduledTask::ClanHallAuctionStart
            | ScheduledTask::ClanHallLeaseCheck { .. }
            | ScheduledTask::ClanHallFunctionExpire { .. }
            | ScheduledTask::SiegeFame { .. }
            | ScheduledTask::ClanDissolve { .. }
            | ScheduledTask::ClanWarTimeout { .. }
            | ScheduledTask::ClanWarDelete { .. }
            | ScheduledTask::SiegeEnd { .. }
            | ScheduledTask::SiegeGuardRespawn { .. }
            | ScheduledTask::Fort { .. }
            | ScheduledTask::SiegeStart { .. }
            | ScheduledTask::ManorModeChange
            | ScheduledTask::ManorAutosave
            | ScheduledTask::CastleFunctionRenew { .. }) => run_clan_siege_task(world, task),
            task @ (ScheduledTask::BuyListRestock { .. }
            | ScheduledTask::RemoveWornPreview { .. }
            | ScheduledTask::CommissionExpire { .. }
            | ScheduledTask::MailExpire { .. }
            | ScheduledTask::ItemAuctionState { .. }) => run_commerce_task(world, task),
            task @ (ScheduledTask::RequestTimeout { .. }
            | ScheduledTask::PartyPositionBroadcast { .. }
            | ScheduledTask::PartyLootChangeTimeout { .. }
            | ScheduledTask::MentorBuffsRemoval { .. }) => run_social_task(world, task),
            task @ (ScheduledTask::OlympiadCompStart
            | ScheduledTask::OlympiadCompEnd
            | ScheduledTask::OlympiadWeeklyChange
            | ScheduledTask::OlympiadGameManager
            | ScheduledTask::OlympiadGameTask { .. }
            | ScheduledTask::OlympiadRegistrationEnd
            | ScheduledTask::OlympiadAnnounce
            | ScheduledTask::OlympiadEnd
            | ScheduledTask::OlympiadValidationEnd) => run_olympiad_task(world, task),
            task @ (ScheduledTask::QuestTimer { .. }
            | ScheduledTask::ScriptTimer { .. }
            | ScheduledTask::CreatureSeeSweep) => run_quest_task(world, task),
        }
    }
}

/// Casting, buffs and effects, traps, cubics and effect points.
fn run_skill_task(world: &mut World, task: ScheduledTask) {
    match task {
        ScheduledTask::AbilityLearnDone { object_id, reset } => {
            skills::ability::ability_learn_done(world, object_id, reset);
        }
        ScheduledTask::SkillLaunch {
            player_object_id,
            cast_seq,
        } => {
            handle_skill_launch(world, player_object_id, cast_seq);
        }
        ScheduledTask::SkillFinish {
            player_object_id,
            cast_seq,
        } => {
            handle_skill_finish(world, player_object_id, cast_seq);
        }
        ScheduledTask::CallSkillCast {
            caster,
            target,
            skill_id,
            skill_level,
        } => {
            skills::effects::handle_call_skill_cast(world, caster, target, skill_id, skill_level);
        }
        ScheduledTask::CastTask {
            object_id,
            skill_id,
            skill_level,
            skill_sub_level,
            target_object_id,
            ctrl,
            shift,
        } => {
            skills::cast::handle_cast_task(
                world,
                object_id,
                skill_id,
                skill_level,
                skill_sub_level,
                target_object_id,
                ctrl,
                shift,
            );
        }
        ScheduledTask::CastEnd {
            player_object_id,
            cast_seq,
        } => {
            handle_cast_end(world, player_object_id, cast_seq);
        }
        ScheduledTask::ChannelingTick {
            player_object_id,
            cast_seq,
        } => {
            skills::cast::handle_channeling_tick(world, player_object_id, cast_seq);
        }
        ScheduledTask::EffectPointCast { npc_oid } => {
            effect_point::handle_effect_point_cast(world, npc_oid);
        }
        ScheduledTask::TrapTick { npc_oid } => skills::trap::handle_tick(world, npc_oid),
        ScheduledTask::MaxVitalHeal {
            object_id,
            skill_id,
            skill_level,
            sub_level,
        } => skills::effects::vitals::run_max_vital_heal(
            world,
            object_id,
            skill_id,
            skill_level,
            sub_level,
        ),
        ScheduledTask::TrapTrigger { npc_oid } => skills::trap::handle_trigger(world, npc_oid),
        ScheduledTask::TrapUnsummon { npc_oid } => skills::trap::unsummon(world, npc_oid),
        ScheduledTask::EffectPointDespawn { npc_oid } => {
            effect_point::handle_effect_point_despawn(world, npc_oid);
        }
        ScheduledTask::RefreshVisuals { object_id } => {
            abnormal::refresh_visuals(world, object_id);
        }
        ScheduledTask::BuffExpire {
            player_object_id,
            skill_id,
            effector_oid,
        } => {
            // A re-cast/refresh pushes a fresh instance with a later expiry
            // and its own `BuffExpire`; only fire when the *current* buff has
            // actually elapsed, so a stale task can't drop the refreshed buff.
            // The task is this caster's `BuffInfo`'s: another caster's copy
            // of the same skill runs out on its own.
            let now = world.tick;
            let elapsed = world
                .objects
                .get_component::<data::model::components::skills::Buffs>(&player_object_id)
                .and_then(|b| {
                    b.0.iter()
                        .find(|b| b.skill_id == skill_id && b.effector_oid == effector_oid)
                })
                .is_some_and(|b| b.expires_at_tick <= now);
            if elapsed {
                handle_buff_finish_of(
                    world,
                    player_object_id,
                    skill_id,
                    Some(effector_oid),
                    skills::effects::FinishType::Normal,
                );
            }
        }
        ScheduledTask::AlterSkillReset { player } => {
            crate::game_loop::skills::alter::reset(world, player);
        }
        ScheduledTask::SkillsReenable { object_id } => {
            world
                .objects
                .remove_component::<data::model::components::combat::SkillsDisabled>(&object_id);
        }
        ScheduledTask::CubicAction {
            owner_oid,
            cubic_id,
        } => {
            cubic::handle_cubic_action(world, owner_oid, cubic_id);
        }
        ScheduledTask::DamOverTimeTick {
            caster,
            target,
            skill_id,
            skill_level,
            chain,
        } => {
            skills::effects::handle_dam_over_time_tick(
                world,
                caster,
                target,
                skill_id,
                skill_level,
                chain,
            );
        }
        ScheduledTask::GetMomentumTick {
            target,
            skill_id,
            skill_level,
            chain,
        } => {
            skills::effects::handle_get_momentum_tick(world, target, skill_id, skill_level, chain);
        }
        ScheduledTask::ResetCharges { player_oid, seq } => {
            skills::effects::charges::reset_charges(world, player_oid, seq);
        }
        ScheduledTask::ResetSouls { player_oid, seq } => {
            skills::effects::souls::reset_souls(world, player_oid, seq);
        }
        _ => unreachable!("`apply_due_tasks` routed another task to `run_skill_task`"),
    }
}

/// Attack swings, respawn after death and duels.
fn run_combat_task(world: &mut World, task: ScheduledTask) {
    match task {
        ScheduledTask::ArrivedRevalidate { object_id } => {
            crate::game_loop::combat::arrived_revalidate(world, object_id);
        }
        ScheduledTask::AttackerRespawn {
            client_id,
            player_oid,
            point_type,
        } => {
            super::combat::death::restart::handle_attacker_respawn(
                world, client_id, player_oid, point_type,
            );
        }
        ScheduledTask::AttackHit {
            attacker,
            target,
            damage,
            miss,
            crit,
            swing_seq,
        } => {
            combat::handle_attack_hit(world, attacker, target, damage, miss, crit, swing_seq);
        }
        ScheduledTask::AttackFinish {
            object_id,
            swing_seq,
        } => {
            // `abortAttack` (a stun, a paralysis, …) cancelled the finish:
            // nothing held back is replayed, a queued skill waits for the
            // next `thinkAttack`.
            if !world
                .objects
                .get_component::<data::model::components::combat::AttackState>(&object_id)
                .is_some_and(|st| st.swing_seq != swing_seq)
            {
                crate::game_loop::combat::run_queued_action(world, object_id, false);
            }
        }
        ScheduledTask::DuelCountdown { duel_id } => duel::handle_countdown(world, duel_id),
        ScheduledTask::DuelTick { duel_id } => duel::handle_tick(world, duel_id),
        ScheduledTask::DuelEnd { duel_id } => duel::handle_end(world, duel_id),
        _ => unreachable!("`apply_due_tasks` routed another task to `run_combat_task`"),
    }
}

/// Grand bosses, raid-boss respawns and the Frintezza instance.
fn run_boss_task(world: &mut World, task: ScheduledTask) {
    match task {
        ScheduledTask::GrandBossRespawn { boss_id } => {
            grand_boss::handle_grand_boss_respawn(world, boss_id);
        }
        ScheduledTask::QueenAntHeal { queen_oid } => {
            queen_ant::handle_heal_tick(world, queen_oid);
        }
        ScheduledTask::QueenAntDistanceCheck { queen_oid } => {
            queen_ant::handle_distance_check(world, queen_oid);
        }
        ScheduledTask::QueenAntAction { queen_oid } => {
            queen_ant::handle_action(world, queen_oid);
        }
        ScheduledTask::OrfenDistanceCheck { orfen_oid } => {
            orfen::handle_distance_check(world, orfen_oid);
        }
        ScheduledTask::BaiumSelectTarget => baium::handle_select_target(world),
        ScheduledTask::BaiumCinematic { step } => baium::handle_cinematic_step(world, step),
        ScheduledTask::BaiumCheckAttack { baium_oid } => {
            baium::handle_check_attack(world, baium_oid);
        }
        ScheduledTask::BaiumClearZone => baium::handle_clear_zone_timer(world),
        ScheduledTask::BaiumManageSkills { baium_oid } => {
            baium::manage_and_cast(world, baium_oid);
        }
        ScheduledTask::SailrenBeginFight => sailren::begin_fight(world),
        ScheduledTask::SailrenSpawn => sailren::handle_spawn_sailren(world),
        ScheduledTask::SailrenAttackEnable { sailren_oid } => {
            sailren::handle_attack_enable(world, sailren_oid)
        }
        ScheduledTask::SailrenTimeOut { seq } => sailren::handle_time_out(world, seq),
        ScheduledTask::SailrenCheckAttack { seq } => sailren::handle_check_attack(world, seq),
        ScheduledTask::ValakasCinematic { valakas_oid, step } => {
            valakas::handle_cinematic_step(world, valakas_oid, step);
        }
        ScheduledTask::ValakasBeginning => {
            valakas::handle_beginning_timer(world);
        }
        ScheduledTask::ValakasDeathCinematic { valakas_oid, step } => {
            valakas::handle_death_cinematic_step(world, valakas_oid, step);
        }
        ScheduledTask::ValakasRemovePlayers => {
            valakas::handle_remove_players(world);
        }
        ScheduledTask::ValakasRegen { valakas_oid } => {
            valakas::handle_regen(world, valakas_oid);
        }
        ScheduledTask::ValakasSkillTask { valakas_oid } => {
            valakas::handle_skill_task(world, valakas_oid);
        }
        ScheduledTask::AntharasSpawn => {
            antharas::handle_spawn_timer(world);
        }
        ScheduledTask::AntharasMinionWave {
            antharas_oid,
            armed,
        } => {
            antharas::handle_wave_beat(world, antharas_oid, armed);
        }
        ScheduledTask::AntharasCinematic { antharas_oid, step } => {
            antharas::handle_cinematic_step(world, antharas_oid, step);
        }
        ScheduledTask::AntharasSocial { antharas_oid } => {
            antharas::handle_social(world, antharas_oid);
        }
        ScheduledTask::AntharasClearZone => {
            antharas::handle_clear_zone(world);
        }
        ScheduledTask::AntharasSetRegen { antharas_oid } => {
            antharas::handle_set_regen(world, antharas_oid);
        }
        ScheduledTask::AntharasCheckAttack { antharas_oid } => {
            antharas::handle_check_attack(world, antharas_oid);
        }
        ScheduledTask::AntharasManageSkill { antharas_oid } => {
            antharas::manage_and_cast(world, antharas_oid);
        }
        ScheduledTask::AntharasUsedFear { antharas_oid } => {
            antharas::handle_used_fear(world, antharas_oid);
        }
        ScheduledTask::AntharasFearMoveTimeover { antharas_oid } => {
            antharas::handle_fear_move_timeover(world, antharas_oid);
        }
        ScheduledTask::AntharasFearCooltime { antharas_oid } => {
            antharas::handle_fear_cooltime(world, antharas_oid);
        }
        ScheduledTask::CoreMinionRespawn { npc_id, x, y, z } => {
            core_boss::handle_minion_respawn(world, npc_id, (x, y, z));
        }
        ScheduledTask::CoreDespawnMinions => {
            core_boss::handle_despawn_minions(world);
        }
        ScheduledTask::GrandBossStore => grand_boss::handle_store_tick(world),
        ScheduledTask::OrfenCheck { orfen_oid } => orfen::handle_check(world, orfen_oid),
        ScheduledTask::OrfenGuardRespawn { x, y, z } => {
            orfen::handle_guard_respawn(world, (x, y, z));
        }
        ScheduledTask::OrfenDespawnGuards => orfen::handle_despawn_guards(world),
        ScheduledTask::FrintezzaIntro { instance_id, step } => {
            frintezza::intro::handle_intro_step(world, instance_id, step)
        }
        ScheduledTask::FrintezzaFight { instance_id, step } => {
            frintezza::fight::handle_fight_step(world, instance_id, step)
        }
        ScheduledTask::FrintezzaSong { instance_id } => {
            frintezza::fight::handle_song(world, instance_id)
        }
        ScheduledTask::FrintezzaDemons { instance_id } => {
            frintezza::fight::handle_demon_spawn(world, instance_id)
        }
        ScheduledTask::FrintezzaFinish { instance_id, step } => {
            frintezza::fight::handle_finish_step(world, instance_id, step)
        }
        ScheduledTask::ScarletSkill { instance_id } => {
            frintezza::scarlet_ai::handle_scarlet_skill(world, instance_id)
        }
        ScheduledTask::BossRespawn { spawn_ref } => {
            boss_respawn::handle_boss_respawn(world, spawn_ref);
        }
        _ => unreachable!("`apply_due_tasks` routed another task to `run_boss_task`"),
    }
}

/// NPC life cycle, AI, area spawns, walkers and doors.
fn run_npc_task(world: &mut World, task: ScheduledTask) {
    match task {
        ScheduledTask::NpcMoveFinished { object_id } => {
            if let Some(npc_id) = crate::game_loop::npc::npc_id_of(world, object_id) {
                crate::game_loop::quests::dispatch::notify_move_finished(world, object_id, npc_id);
            }
        }
        ScheduledTask::MpReward {
            object_id,
            ticks_left,
            per_tick_bits,
        } => {
            crate::game_loop::npc::mp_reward::tick(world, object_id, ticks_left, per_tick_bits);
        }
        ScheduledTask::DoppelgangerTick { npc_oid } => {
            crate::game_loop::npc::doppelganger::handle_tick(world, npc_oid);
        }
        ScheduledTask::DecoyTick { npc_oid } => {
            crate::game_loop::npc::decoy::handle_tick(world, npc_oid);
        }
        ScheduledTask::FakePlayerChat {
            object_id,
            fpc_name,
            message,
        } => {
            npc::fake_player::manage_response(world, object_id, &fpc_name, &message);
        }
        ScheduledTask::FakePlayerDeny {
            object_id,
            kind,
            name,
        } => {
            npc::fake_player::deny(world, object_id, kind, &name);
        }
        ScheduledTask::MammonRespawn => area::respawn_mammons(world),
        ScheduledTask::GuardRandomWalk { npc_oid } => {
            area::handle_guard_random_walk(world, npc_oid);
        }
        ScheduledTask::CastleMassTeleport { npc_oid } => {
            area::handle_castle_mass_teleport(world, npc_oid);
        }
        ScheduledTask::DayNightCheck { was_night } => {
            area::handle_day_night_check(world, was_night);
        }
        ScheduledTask::EilhalderDespawnRetry => {
            area::handle_eilhalder_despawn_retry(world);
        }
        ScheduledTask::FogRefresh => area::handle_fog_refresh(world),
        ScheduledTask::SprigantTrap { npc_oid } => {
            (world.script_hooks.sprigant_trap)(world, npc_oid);
        }
        ScheduledTask::TrexAttack {
            trex_oid,
            player_oid,
        } => {
            (world.script_hooks.trex_attack)(world, trex_oid, player_oid);
        }
        ScheduledTask::DespawnNpc { npc_oid } => {
            npc::death::despawn_npc_by_oid(world, npc_oid);
        }
        ScheduledTask::NpcSuicide { npc_oid } => {
            // Java `doDie(null)`. Killer 0 is inert on every reward and
            // aggro path (both gate on the killer being playable), so this
            // is the animation and the corpse and nothing else.
            npc::death::npc_do_die(world, npc_oid, 0);
        }
        ScheduledTask::NpcAttackReady { npc_oid } => {
            ai::on_npc_attack_ready(world, npc_oid);
        }
        ScheduledTask::MinionRespawn {
            master_object_id,
            minion_object_id,
        } => {
            minions::handle_minion_respawn(world, master_object_id, minion_object_id);
        }
        ScheduledTask::NpcDecay { npc_object_id } => {
            npc::death::handle_npc_decay(world, npc_object_id);
        }
        ScheduledTask::NpcRespawn {
            spawn_idx,
            group_idx,
            npc_idx,
            epoch,
            object_id,
        } => {
            // Called off by a `despawn_group` since it was armed.
            let current = world
                .respawn_epochs
                .get(&(spawn_idx, group_idx))
                .copied()
                .unwrap_or(0);
            if epoch == current {
                npc::death::handle_npc_respawn(world, spawn_idx, group_idx, npc_idx, object_id);
            }
        }
        ScheduledTask::RuntimeSpawnRespawn { spawn, object_id } => {
            crate::game_loop::admin::spawn::respawn_runtime_spawn(world, spawn, object_id);
        }
        ScheduledTask::WalkerStart { npc_oid, route_idx } => {
            crate::game_loop::npc::walkers::handle_walker_start(world, npc_oid, route_idx);
        }
        ScheduledTask::NpcFollow { npc_oid, seq } => {
            crate::game_loop::npc::ai::follow::handle_npc_follow(world, npc_oid, seq);
        }
        ScheduledTask::DoorAutoClose {
            door_object_id,
            seq,
        } => {
            doors::handle_door_auto_close(world, door_object_id, seq);
        }
        ScheduledTask::DoorTimerToggle { door_object_id } => {
            doors::handle_door_timer_toggle(world, door_object_id);
        }
        _ => unreachable!("`apply_due_tasks` routed another task to `run_npc_task`"),
    }
}

/// Pets, summons, tamed beasts and mounts.
fn run_servitor_task(world: &mut World, task: ScheduledTask) {
    match task {
        ScheduledTask::PetEvolveFinalizer { player_oid } => {
            crate::game_loop::servitor::evolve::evolve_finalizer(world, player_oid);
        }
        ScheduledTask::ServitorLifeTick { servitor_oid } => {
            servitor::handle_life_tick(world, servitor_oid);
        }
        ScheduledTask::NoLandingDismount { player_oid, due } => {
            admin::mounts::handle_no_landing_dismount(world, player_oid, due);
        }
        ScheduledTask::SinEaterTalk { pet_oid } => {
            (world.script_hooks.sin_eater_talk_beat)(world, pet_oid);
        }
        ScheduledTask::TamedBeastDuration { beast_oid } => {
            tamed_beast::handle_duration(world, beast_oid);
        }
        ScheduledTask::TamedBeastFollow { beast_oid } => {
            tamed_beast::handle_follow(world, beast_oid);
        }
        ScheduledTask::MountFeedTick { player_oid, due } => {
            admin::mounts::handle_mount_feed_tick(world, player_oid, due);
        }
        ScheduledTask::PetFeedTick { pet_oid } => {
            servitor::handle_feed_tick(world, pet_oid);
        }
        ScheduledTask::BabyPetHealTick { pet_oid } => {
            (world.script_hooks.baby_pet_heal_tick)(world, pet_oid);
        }
        ScheduledTask::SummonAvoid { summon_oid } => {
            crate::game_loop::servitor::summon_avoid_run(world, summon_oid);
        }
        _ => unreachable!("`apply_due_tasks` routed another task to `run_servitor_task`"),
    }
}

/// A player's own timers: class, items, posture, session.
fn run_player_task(world: &mut World, task: ScheduledTask) {
    match task {
        ScheduledTask::HennaExpire {
            object_id,
            slot,
            dye_id,
            expiry_ms,
        } => {
            crate::game_loop::character::henna::henna_expired(
                world, object_id, slot, dye_id, expiry_ms,
            );
        }
        ScheduledTask::FlyMoveStart { object_id, zone } => {
            crate::game_loop::space::sayune::fly_move_start_task(world, object_id, zone);
        }
        ScheduledTask::ClassChange { object_id, index } => {
            crate::game_loop::character::subclass::class_change_skill(world, object_id, index);
        }
        ScheduledTask::ItemManaTick {
            player_object_id,
            item_object_id,
        } => {
            item_mana::on_mana_tick(world, player_object_id, item_object_id);
        }
        ScheduledTask::ItemLifeTimeCheck { player_object_id } => {
            crate::game_loop::items::life_time::on_check(world, player_object_id);
        }
        ScheduledTask::WarnUserTakeBreak { player_oid, since } => {
            super::character::take_break::handle(world, player_oid, since);
        }
        ScheduledTask::DismountWaterUserInfo { object_id } => {
            // `if (isInWater()) broadcastUserInfo()` — the drowning task is
            // Java's predicate here, so a rider who landed on the bank
            // (or `AllowWater = False`) gets nothing, as in Java.
            if water::is_drowning_task_active(world, object_id) {
                player_info::broadcast_user_info(world, object_id);
            }
        }
        ScheduledTask::EquipSlotResend { object_id } => {
            crate::game_loop::items::send_equip_slot_snapshot(world, object_id);
        }
        ScheduledTask::ClearBlink { object_id } => {
            if let Some(p) = world
                .objects
                .get_component_mut::<data::model::Player>(&object_id)
            {
                p.blink_active = false;
            }
        }
        ScheduledTask::AuthDeadline { client_id } => {
            crate::game_loop::net::auth_guard::on_deadline(world, client_id);
        }
        ScheduledTask::ShortcutInit { player } => {
            crate::game_loop::client::shortcuts::send_shortcut_init(world, player);
        }
        ScheduledTask::BroadcastCharInfo { object_id } => {
            player_info::broadcast_char_info_now(world, object_id);
        }
        ScheduledTask::RecoGive {
            player_object_id,
            seq,
        } => {
            reco::handle_reco_give(world, player_object_id, seq);
        }
        ScheduledTask::PcCafeReward {
            player_object_id,
            seq,
        } => {
            pc_cafe::handle_reward(world, player_object_id, seq);
        }
        ScheduledTask::DisconnectedLogout { player_object_id } => {
            crate::game_loop::net::finish_disconnected_logout(world, player_object_id);
        }
        ScheduledTask::PremiumExpire { object_id, end } => {
            crate::game_loop::admin::premium::handle_expire(world, object_id, end);
        }
        ScheduledTask::InventoryEnable { object_id } => {
            // Java's task sets the flag false unconditionally, so a second
            // window opened inside the window is unblocked by the *first*
            // task rather than extending the block. Removing here keeps
            // that, where an expiry timestamp would not.
            world.inventory_blocked.remove(&object_id);
        }
        ScheduledTask::SitDownFinish { object_id } => {
            sit_stand::handle_sit_down_finish(world, object_id);
        }
        ScheduledTask::StandUpFinish { object_id } => {
            sit_stand::handle_stand_up_finish(world, object_id);
        }
        ScheduledTask::CursedWeaponExpiry { item_id } => {
            cursed_weapon::handle_expiry(world, item_id);
        }
        _ => unreachable!("`apply_due_tasks` routed another task to `run_player_task`"),
    }
}

/// Captcha, jail, punishments and bot reports.
fn run_moderation_task(world: &mut World, task: ScheduledTask) {
    match task {
        ScheduledTask::CaptchaCountdown {
            player_object_id,
            time,
            seq,
        } => {
            crate::game_loop::moderation::captcha::on_countdown(world, player_object_id, time, seq);
        }
        ScheduledTask::CaptchaTimeout {
            player_object_id,
            seq,
        } => {
            crate::game_loop::moderation::captcha::on_timeout(world, player_object_id, seq);
        }
        ScheduledTask::CaptchaJailWarning { player_object_id } => {
            crate::game_loop::moderation::captcha::on_jail_warning(world, player_object_id);
        }
        ScheduledTask::JailReturn { player_oid } => {
            super::moderation::punishment::handle_jail_return(world, player_oid);
        }
        ScheduledTask::BotReportPointsReset => {
            bot_report::handle_points_reset(world);
        }
        ScheduledTask::PunishmentExpire { punishment_id } => {
            punishment::on_expire(world, punishment_id)
        }
        ScheduledTask::ChatBanVisual { object_id } => {
            punishment::show_chat_ban_visual(world, object_id)
        }
        ScheduledTask::JailTeleport {
            object_id,
            into_jail,
        } => punishment::run_jail_teleport(world, object_id, into_jail),
        ScheduledTask::IllegalActionPunish {
            object_id,
            message,
            punishment,
            offender,
        } => {
            punishment::on_illegal_action_punish(world, object_id, &message, punishment, &offender)
        }
        _ => unreachable!("`apply_due_tasks` routed another task to `run_moderation_task`"),
    }
}

/// Server upkeep: shutdown and restart, daily resets, announcements, ground
/// items and GM debug drawing.
fn run_server_task(world: &mut World, task: ScheduledTask) {
    match task {
        ScheduledTask::ServerShutdownTick { deadline } => {
            admin::server_shutdown_tick(world, deadline);
        }
        ScheduledTask::ServerRestartSchedule => {
            restart::handle_server_restart_schedule(world);
        }
        ScheduledTask::DebugDoorTick { object_id } => {
            admin::debug_draw::door_tick(world, object_id);
        }
        ScheduledTask::DebugGeoTick { object_id } => {
            admin::debug_draw::geo_tick(world, object_id);
        }
        ScheduledTask::DebugMoveTick { object_id } => {
            admin::debug_draw::move_tick(world, object_id);
        }
        ScheduledTask::AutoAnnounce { id, run } => {
            crate::game_loop::upkeep::announcements::handle_auto(world, id, run);
        }
        ScheduledTask::GroundItemDecay { item_object_id } => {
            ground_items::handle_ground_item_decay(world, item_object_id);
        }
        ScheduledTask::DailyReset => {
            daily_tasks::handle_daily_reset(world);
        }
        ScheduledTask::DailyResetSave => {
            daily_tasks::handle_save(world);
        }
        // `DropSearchBoard`'s delayed half of `_bbs_npc_trace`
        // (`community_board/drop_search.rs`): `Radar.addMarker` — the
        // pair (showRadar=2, type=2) then (0, 1) — and Java's closing
        // `RadarControl(0, 2, …)`. A player gone meanwhile gets nothing.
        ScheduledTask::NpcTraceMarker { object_id, x, y, z } => {
            use network::server_packets::radar_control;
            if let Some(client_id) = crate::game_loop::helpers::client_for_player(world, object_id)
            {
                for (show_radar, radar_type) in [(2, 2), (0, 1), (0, 2)] {
                    crate::game_loop::helpers::send_to_client(
                        world,
                        client_id,
                        radar_control(show_radar, radar_type, x, y, z),
                    );
                }
            }
        }
        _ => unreachable!("`apply_due_tasks` routed another task to `run_server_task`"),
    }
}

/// Events and mini-games: Block Checker, Krateis Cube, the coliseum, Ceremony
/// of Chaos, long-time events, TvT, the monster race, fishing and the Four
/// Sepulchers.
fn run_event_task(world: &mut World, task: ScheduledTask) {
    match task {
        ScheduledTask::BlockCheckerRound { arena, game, round } => {
            crate::game_loop::events::block_checker::spawn_round(world, arena, game, round);
        }
        ScheduledTask::BlockCheckerEnd { arena, game } => {
            crate::game_loop::events::block_checker::end_match(world, arena, game);
        }
        ScheduledTask::KrateisClock { seq, what } => {
            crate::game_loop::events::krateis_cube::on_clock(world, seq, what);
        }
        ScheduledTask::KrateisMatch { arena, game, step } => {
            crate::game_loop::events::krateis_cube::on_step(world, arena, game, step);
        }
        ScheduledTask::ColiseumPeriod { open } => {
            crate::game_loop::events::underground_coliseum::switch(world, open);
        }
        ScheduledTask::ColiseumArena { arena, seq, step } => {
            crate::game_loop::events::underground_coliseum::on_step(world, arena, seq, step);
        }
        ScheduledTask::Ceremony(step) => {
            crate::game_loop::events::ceremony_of_chaos::on_step(world, step);
        }
        ScheduledTask::BlockCheckerGirlLeaves { npc_oid } => {
            crate::game_loop::events::block_checker::girl_leaves(world, npc_oid);
        }
        ScheduledTask::BlockCheckerGirlRespawn { x, y, leaves_tick } => {
            crate::game_loop::events::block_checker::spawn_girl(world, x, y, leaves_tick);
        }
        ScheduledTask::FsMysteriousChest { sepulcher } => {
            four_sepulchers::handle_mysterious_chest(world, sepulcher);
        }
        ScheduledTask::FsWaveCheck { sepulcher } => {
            four_sepulchers::handle_wave_check(world, sepulcher);
        }
        ScheduledTask::FsOust { sepulcher } => four_sepulchers::handle_oust(world, sepulcher),
        ScheduledTask::FsVictimFlee { npc_oid } => {
            (world.script_hooks.four_sepulchers_victim_flee)(world, npc_oid);
        }
        ScheduledTask::FsRemovePetrify { npc_oid } => {
            (world.script_hooks.four_sepulchers_remove_petrify)(world, npc_oid);
        }
        ScheduledTask::LongTimeEventStart { idx } => {
            let now = commons::util::now_millis();
            crate::game_loop::events::long_time_event::start_event(world, idx, now);
        }
        ScheduledTask::LongTimeEventEnd { idx } => {
            crate::game_loop::events::long_time_event::stop_event(world, idx);
        }
        ScheduledTask::FishingReel {
            player_object_id,
            cast_seq,
        } => {
            fishing::handle_reel(world, player_object_id, cast_seq);
        }
        ScheduledTask::FishingCast {
            player_object_id,
            cast_seq,
        } => {
            fishing::handle_cast(world, player_object_id, cast_seq);
        }
        ScheduledTask::FishingZonePoll {
            player_object_id,
            poll_seq,
        } => {
            fishing::handle_zone_poll(world, player_object_id, poll_seq);
        }
        ScheduledTask::TvtTeleportToArena => {
            events::tvt::teleport_to_arena(world);
        }
        ScheduledTask::TvtStartFight => {
            events::tvt::start_fight(world);
        }
        ScheduledTask::TvtEndFight => {
            events::tvt::end_fight(world);
        }
        ScheduledTask::TvtResurrect { player } => {
            events::tvt::resurrect_player(world, player);
        }
        ScheduledTask::EventSchedule { index, pattern } => {
            events::on_schedule_fired(world, index, pattern);
        }
        ScheduledTask::TvtInactivity {
            player,
            warning,
            seq,
        } => {
            events::tvt::inactivity_tick(world, player, warning, seq);
        }
        ScheduledTask::TvtCountdown { seconds, seq } => {
            events::tvt::countdown(world, seconds, seq);
        }
        ScheduledTask::TvtRegistrationWarn { minutes, seq } => {
            events::tvt::registration_warn(world, minutes, seq);
        }
        ScheduledTask::TvtScoreBoard => {
            events::tvt::score_board(world);
        }
        ScheduledTask::TvtTeleportOut => {
            events::tvt::teleport_out(world);
        }
        ScheduledTask::MonsterRaceTick => monster_race::tick(world),
        _ => unreachable!("`apply_due_tasks` routed another task to `run_event_task`"),
    }
}

/// Vehicles (airships, shuttles, boats) and instance life cycle.
fn run_space_task(world: &mut World, task: ScheduledTask) {
    match task {
        ScheduledTask::AirShipArrive { ship, seq } => {
            crate::game_loop::space::airships::handle_arrive(world, ship, seq);
        }
        ScheduledTask::AirShipZoneEdge { ship, seq } => {
            crate::game_loop::space::airships::handle_zone_edge(world, ship, seq);
        }
        ScheduledTask::AirShipDepart { dock, seq } => {
            crate::game_loop::space::clan_airships::handle_depart(world, dock, seq);
        }
        ScheduledTask::AirShipDockDecay { dock } => {
            crate::game_loop::space::clan_airships::handle_dock_decay(world, dock);
        }
        ScheduledTask::AirShipCheck { ship } => {
            crate::game_loop::space::clan_airships::handle_check(world, ship);
        }
        ScheduledTask::AirShipConsumeFuel { ship } => {
            crate::game_loop::space::clan_airships::handle_consume_fuel(world, ship);
        }
        ScheduledTask::AirShipEngine { ship } => {
            crate::game_loop::space::airships::run_schedule(world, ship);
        }
        ScheduledTask::ShuttleEngine { shuttle } => {
            crate::game_loop::space::shuttles::run_schedule(world, shuttle);
        }
        ScheduledTask::ShuttleStep { shuttle } => {
            crate::game_loop::space::shuttles::handle_step(world, shuttle);
        }
        ScheduledTask::BoatArrive { boat_object_id } => {
            boats::handle_arrive(world, boat_object_id);
        }
        ScheduledTask::BoatStep {
            boat_object_id,
            leg,
        } => {
            boats::handle_step(world, boat_object_id, leg);
        }
        ScheduledTask::BoatDepart { boat_object_id } => {
            boats::depart(world, boat_object_id);
        }
        ScheduledTask::BoatDwellStage {
            boat_object_id,
            stage,
        } => {
            boats::run_dwell_stage(world, boat_object_id, stage);
        }
        ScheduledTask::BoatVoyageShout {
            boat_object_id,
            schedule,
            shout,
        } => {
            boats::handle_voyage_shout(world, boat_object_id, schedule, shout);
        }
        ScheduledTask::InstanceEjectDead { player_object_id } => {
            instances::handle_eject_dead(world, player_object_id);
        }
        ScheduledTask::InstanceEmptyCheck { instance_id } => {
            instances::handle_empty_check(world, instance_id)
        }
        ScheduledTask::InstanceCleanUp { instance_id, seq } => {
            instances::handle_clean_up(world, instance_id, seq)
        }
        ScheduledTask::InstanceDestroy { instance_id, seq } => {
            instances::handle_timed_destroy(world, instance_id, seq)
        }
        ScheduledTask::InstanceNpcRespawn {
            instance_id,
            group_idx,
            npc_idx,
            object_id,
        } => {
            instances::spawn_template_npc(world, instance_id, group_idx, npc_idx, Some(object_id));
        }
        _ => unreachable!("`apply_due_tasks` routed another task to `run_space_task`"),
    }
}

/// Clans, clan halls, sieges, forts, castle functions and the manor.
fn run_clan_siege_task(world: &mut World, task: ScheduledTask) {
    match task {
        ScheduledTask::UpdateClanRanks => {
            crate::game_loop::clans::update_clan_ranks(world);
            world.scheduler.schedule(
                world.tick + crate::game_loop::clans::CLAN_RANK_PERIOD_TICKS,
                ScheduledTask::UpdateClanRanks,
            );
        }
        ScheduledTask::ClanHallAuctionEnd => {
            clans::hall_auction::handle_auction_end(world);
        }
        ScheduledTask::ClanHallAuctionStart => {
            clans::hall_auction::handle_auction_start(world);
        }
        ScheduledTask::ClanHallLeaseCheck { hall_id } => {
            clans::hall_auction::handle_lease_check(world, hall_id);
        }
        ScheduledTask::ClanHallFunctionExpire { hall_id, func_id } => {
            clans::hall_function::handle_function_expiry(world, hall_id, func_id);
        }
        ScheduledTask::SiegeFame { player_oid, seq } => {
            siege::handle_siege_fame(world, player_oid, seq);
        }
        ScheduledTask::ClanDissolve { clan_id } => {
            clans::handle_clan_dissolve_task(world, clan_id);
        }
        ScheduledTask::ClanWarTimeout { attacker, attacked } => {
            clans::handle_clan_war_timeout(world, attacker, attacked);
        }
        ScheduledTask::ClanWarDelete { clan1, clan2 } => {
            clans::delete_clan_wars(world, clan1, clan2);
        }
        ScheduledTask::SiegeEnd {
            castle_id,
            end_tick,
        } => {
            siege::handle_siege_end_task(world, castle_id, end_tick);
        }
        ScheduledTask::SiegeGuardRespawn {
            castle_id,
            epoch,
            slot,
            object_id,
        } => {
            siege::respawn_guard(world, castle_id, epoch, slot, object_id);
        }
        ScheduledTask::Fort { fort_id, timer } => {
            crate::game_loop::fort::handle_timer(world, fort_id, timer);
        }
        ScheduledTask::SiegeStart { castle_id, chain } => {
            siege::handle_scheduled_siege_start(world, castle_id, chain);
        }
        ScheduledTask::ManorModeChange => {
            manor::advance_manor_mode(world);
        }
        ScheduledTask::ManorAutosave => {
            manor::handle_autosave(world);
        }
        ScheduledTask::CastleFunctionRenew {
            castle_id,
            func_type,
            charge_warehouse,
            due,
        } => treasury::handle_function_renew(world, castle_id, func_type, charge_warehouse, due),
        _ => unreachable!("`apply_due_tasks` routed another task to `run_clan_siege_task`"),
    }
}

/// Shops, commission, item auctions and mail.
fn run_commerce_task(world: &mut World, task: ScheduledTask) {
    match task {
        ScheduledTask::BuyListRestock { list_id, item_id } => {
            shop::handle_restock(world, list_id, item_id);
        }
        ScheduledTask::RemoveWornPreview { player_oid } => {
            shop::handle_remove_worn_preview(world, player_oid);
        }
        ScheduledTask::CommissionExpire { commission_id } => {
            crate::game_loop::commerce::commission::handle_expiry(world, commission_id);
        }
        ScheduledTask::MailExpire { message_id } => {
            mail::handle_expiry(world, message_id);
        }
        ScheduledTask::ItemAuctionState { auction_id } => {
            item_auction::run_state_task(world, auction_id)
        }
        _ => unreachable!("`apply_due_tasks` routed another task to `run_commerce_task`"),
    }
}

/// Party requests and broadcasts, and mentoring.
fn run_social_task(world: &mut World, task: ScheduledTask) {
    match task {
        ScheduledTask::RequestTimeout { object_id, seq } => {
            party::handle_request_timeout(world, object_id, seq);
        }
        ScheduledTask::PartyPositionBroadcast { party_id, seq } => {
            party::handle_position_broadcast(world, party_id, seq);
        }
        ScheduledTask::PartyLootChangeTimeout { party_id, seq } => {
            party::handle_loot_change_timeout(world, party_id, seq);
        }
        ScheduledTask::MentorBuffsRemoval { mentor, seq } => {
            crate::game_loop::social::mentoring::handle_remove_buffs(world, mentor, seq);
        }
        _ => unreachable!("`apply_due_tasks` routed another task to `run_social_task`"),
    }
}

/// The Olympiad cycle and its games.
fn run_olympiad_task(world: &mut World, task: ScheduledTask) {
    match task {
        ScheduledTask::OlympiadCompStart => olympiad::handle_comp_start(world),
        ScheduledTask::OlympiadCompEnd => olympiad::handle_comp_end(world),
        ScheduledTask::OlympiadWeeklyChange => olympiad::handle_weekly_change(world),
        ScheduledTask::OlympiadGameManager => olympiad::handle_game_manager(world),
        ScheduledTask::OlympiadGameTask { arena } => olympiad::handle_game_task(world, arena),
        ScheduledTask::OlympiadRegistrationEnd => olympiad::handle_registration_end(world),
        ScheduledTask::OlympiadAnnounce => olympiad::announce_next(world),
        ScheduledTask::OlympiadEnd => olympiad::handle_olympiad_end(world),
        ScheduledTask::OlympiadValidationEnd => olympiad::handle_validation_end(world),
        _ => unreachable!("`apply_due_tasks` routed another task to `run_olympiad_task`"),
    }
}

/// Quest and script timers, and the creature-see sweep.
fn run_quest_task(world: &mut World, task: ScheduledTask) {
    match task {
        ScheduledTask::QuestTimer {
            quest,
            name,
            player,
            npc,
            seq,
            period,
        } => {
            quests::handle_quest_timer(world, quest, &name, player, npc, seq, period);
        }
        ScheduledTask::ScriptTimer {
            script,
            event,
            npc,
            player,
            seq,
            period,
        } => {
            quests::timers::handle_script_timer(world, script, event, npc, player, seq, period);
        }
        ScheduledTask::CreatureSeeSweep => quests::handle_creature_see_sweep(world),
        _ => unreachable!("`apply_due_tasks` routed another task to `run_quest_task`"),
    }
}
