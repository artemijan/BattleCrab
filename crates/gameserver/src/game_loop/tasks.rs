//! The `ScheduledTask` dispatch table: route every timer due this tick to its
//! owning module — the timer face of `dispatch.rs`'s packet routing.

use super::activities::fishing;
use super::activities::monster_race;
use super::admin;
use super::character::pc_cafe;
use super::character::player_info;
use super::character::reco;
use super::character::sit_stand;
use super::clans;
use super::combat;
use super::commerce::crafting;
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
use crate::game_loop::npc::bosses::boss_respawn;
use crate::game_loop::npc::doors;
use crate::game_loop::npc::minions;
use crate::scheduler::ScheduledTask;
use crate::world::World;
use npc::ai;
use skills::abnormal;
use skills::cast::handle_cast_end;
use skills::cast::handle_skill_finish;
use skills::cast::handle_skill_launch;
/// Dispatch every `Scheduler`-due task for this tick. Split from
/// `World::drain_due_tasks` because task handlers need to send packets to
/// `world.clients` — the same reason packet dispatch lives here too.
pub(crate) fn apply_due_tasks(world: &mut World) {
    for task in world.drain_due_tasks() {
        match task {
            ScheduledTask::Noop { .. } => {}
            ScheduledTask::ArrivedRevalidate { object_id } => {
                crate::game_loop::combat::arrived_revalidate(world, object_id);
            }
            ScheduledTask::ServerShutdownTick { thread } => {
                super::upkeep::shutdown::step(world, thread);
            }
            ScheduledTask::PrecautionaryRestartCheck => {
                super::upkeep::shutdown::precautionary_check(world);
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
            ScheduledTask::DebugErase { object_id, kind } => {
                admin::debug_draw::erase_tick(world, object_id, kind);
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
            ScheduledTask::FlyMoveStart { object_id, zone } => {
                crate::game_loop::space::sayune::fly_move_start_task(world, object_id, zone);
            }
            ScheduledTask::StatPump { object_id } => {
                crate::game_loop::stats::stat_pump::run(world, object_id);
            }
            ScheduledTask::StatIncreaseSkills { object_id } => {
                crate::game_loop::character::status_bonus::run_stat_increase_skills(
                    world, object_id,
                );
            }
            ScheduledTask::ClanOnlineTime { object_id, seq } => {
                crate::game_loop::clans::reward::handle_online_time(world, object_id, seq);
            }
            ScheduledTask::StoreClanVariables => {
                crate::game_loop::clans::reward::handle_variable_store(world);
            }
            ScheduledTask::UpdateClanRanks => {
                crate::game_loop::clans::pledge_v3::update_clan_ranks(world);
            }
            ScheduledTask::DestroyClanExpItem { object_id, count } => {
                crate::game_loop::clans::pledge_v3::destroy_clan_exp_item(world, object_id, count);
            }
            ScheduledTask::SendItemScore { object_id } => {
                crate::game_loop::character::combat_power::send_now(world, object_id);
            }
            ScheduledTask::BlessOptionReopen {
                object_id,
                scroll_item_id,
            } => crate::game_loop::items::blessing::reopen(world, object_id, scroll_item_id),
            ScheduledTask::CallSkillCast {
                caster,
                target,
                skill_id,
                skill_level,
                skill_sub_level,
            } => {
                skills::effects::handle_call_skill_cast(
                    world,
                    caster,
                    target,
                    skill_id,
                    skill_level,
                    skill_sub_level,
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
            ScheduledTask::EffectPointDespawn { npc_oid } => {
                effect_point::handle_effect_point_despawn(world, npc_oid);
            }
            ScheduledTask::GuardianThink { npc_oid } => {
                skills::guardian::handle_guardian_think(world, npc_oid);
            }
            ScheduledTask::ShadowCast { npc_oid } => {
                skills::shadow::handle_shadow_cast(world, npc_oid);
            }
            ScheduledTask::AssistOwnerCast {
                summon_oid,
                skill_id,
                skill_level,
            } => {
                skills::guardian::handle_assist_cast(world, summon_oid, skill_id, skill_level);
            }
            ScheduledTask::RefreshSkillList { object_id } => {
                crate::game_loop::admin::refresh_skill_list(world, object_id);
            }
            ScheduledTask::TransformSkillList { object_id } => {
                crate::game_loop::admin::send_skill_list(world, object_id);
                if let Some(reuses) = world
                    .objects
                    .get_component::<crate::model::components::skills::Reuses>(&object_id)
                {
                    let packet =
                        crate::network::server_packets::skill_cool_time(reuses, world.tick);
                    crate::game_loop::helpers::send_to_player(world, object_id, packet);
                }
            }
            ScheduledTask::SummonSkillPulse { npc_oid } => {
                effect_point::handle_summon_skill_pulse(world, npc_oid);
            }
            ScheduledTask::RecallServitorUnsummon { owner_oid, npc_oid } => {
                effect_point::handle_recall_servitor_unsummon(world, owner_oid, npc_oid);
            }
            ScheduledTask::ClearRecallCreature { owner_oid } => {
                crate::game_loop::servitor::set_recall_creature(world, owner_oid, None);
            }
            ScheduledTask::RefreshVisuals { object_id } => {
                abnormal::refresh_visuals(world, object_id);
            }
            ScheduledTask::BuffExpire {
                player_object_id,
                skill_id,
            } => {
                // A re-cast/refresh pushes a fresh instance with a later expiry
                // and its own `BuffExpire`; only fire when the *current* buff has
                // actually elapsed, so a stale task can't drop the refreshed buff.
                let now = world.tick;
                // Two casters' copies of one subordinated skill coexist: this
                // timer ends only the first elapsed one.
                if crate::game_loop::skills::effects::expire_one_of_many(
                    world,
                    player_object_id,
                    skill_id,
                ) {
                    return;
                }
                let elapsed = world
                    .objects
                    .get_component::<crate::model::components::skills::Buffs>(&player_object_id)
                    .and_then(|b| b.0.iter().find(|b| b.skill_id == skill_id))
                    .is_some_and(|b| b.expires_at_tick <= now);
                if elapsed {
                    // `BuffFinishTask`: `remove(info, SkillFinishType.NORMAL, …)`.
                    crate::game_loop::skills::effects::finish_buff(
                        world,
                        player_object_id,
                        skill_id,
                        crate::game_loop::skills::effects::FinishType::Normal,
                    );
                }
            }
            ScheduledTask::ItemManaTick {
                player_object_id,
                item_object_id,
            } => {
                item_mana::on_mana_tick(world, player_object_id, item_object_id);
            }
            ScheduledTask::ServitorLifeTick { servitor_oid } => {
                servitor::handle_life_tick(world, servitor_oid);
            }
            ScheduledTask::VitalityItemsUpdate { player_oid } => {
                crate::game_loop::character::vitality::send_vitality_items_update(
                    world, player_oid,
                );
            }
            ScheduledTask::DismountWaterUserInfo { object_id } => {
                // `if (isInWater()) broadcastUserInfo()` — the drowning task is
                // Java's predicate here, so a rider who landed on the bank
                // (or `AllowWater = False`) gets nothing, as in Java.
                if water::is_drowning_task_active(world, object_id) {
                    player_info::broadcast_user_info(world, object_id);
                }
            }
            ScheduledTask::TomaRelocate => area::relocate_toma(world),
            ScheduledTask::AuthDeadline { client_id } => {
                crate::game_loop::net::auth_guard::on_deadline(world, client_id);
            }
            ScheduledTask::SinEaterTalk { pet_oid } => {
                crate::scripts::sin_eater::handle_talk_beat(world, pet_oid);
            }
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
            ScheduledTask::BroadcastCharInfo { object_id } => {
                player_info::broadcast_char_info_now(world, object_id);
            }
            ScheduledTask::UserBoostStat { object_id } => {
                crate::game_loop::character::vitality::run_user_boost_stat(world, object_id);
            }
            ScheduledTask::SkillList { object_id } => {
                crate::game_loop::admin::run_send_skill_list(world, object_id);
            }
            ScheduledTask::EffectIcons { object_id } => {
                crate::game_loop::skills::effects::damage::run_effect_icons(world, object_id);
            }
            ScheduledTask::StorageMaxCount { object_id } => {
                crate::game_loop::character::inventory::run_storage_max_count(world, object_id);
            }
            ScheduledTask::EquipSlotResend { object_id } => {
                crate::game_loop::items::send_equip_slot_now(world, object_id);
            }
            ScheduledTask::MagicSkillUseGround {
                object_id,
                skill_id,
                x,
                y,
                z,
            } => {
                if world
                    .objects
                    .has_component::<crate::model::Player>(&object_id)
                {
                    crate::game_loop::net::broadcast::broadcast_including_self(
                        world,
                        object_id,
                        &crate::network::server_packets::ex_magic_skill_use_ground(
                            object_id,
                            skill_id,
                            (x, y, z),
                        ),
                    );
                }
            }
            ScheduledTask::SkillsReenable { object_id } => {
                world
                    .objects
                    .remove_component::<crate::model::components::combat::SkillsDisabled>(
                        &object_id,
                    );
            }
            ScheduledTask::BuyListRestock { list_id, item_id } => {
                shop::handle_restock(world, list_id, item_id);
            }
            ScheduledTask::RemoveWornPreview { player_oid } => {
                shop::handle_remove_worn_preview(world, player_oid);
            }
            ScheduledTask::ClanHallAuctionEnd => {
                clans::hall_auction::handle_auction_end(world);
            }
            ScheduledTask::ClanHallLeaseCheck { hall_id } => {
                clans::hall_auction::handle_lease_check(world, hall_id);
            }
            ScheduledTask::ClanHallFunctionExpire { hall_id, func_id } => {
                clans::hall_function::handle_function_expiry(world, hall_id, func_id);
            }
            ScheduledTask::DespawnNpc { npc_oid } => {
                npc::despawn_npc_by_oid(world, npc_oid);
            }
            ScheduledTask::ShuttleEngine { object_id } => {
                super::space::shuttles::run_engine(world, object_id);
            }
            ScheduledTask::ShuttleArrive { object_id } => {
                super::space::shuttles::handle_arrive(world, object_id);
            }
            ScheduledTask::BoatArrive { boat_object_id } => {
                boats::handle_arrive(world, boat_object_id);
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
            ScheduledTask::OlympiadCompStart => olympiad::handle_comp_start(world),
            ScheduledTask::OlympiadCompEnd => olympiad::handle_comp_end(world),
            ScheduledTask::OlympiadRegistrationEnd => olympiad::handle_registration_end(world),
            ScheduledTask::OlympiadWeeklyChange => olympiad::handle_weekly_change(world),
            ScheduledTask::OlympiadGameManager => olympiad::handle_game_manager(world),
            ScheduledTask::OlympiadGameTask { stadium } => {
                olympiad::matches::handle_game_task(world, stadium)
            }
            ScheduledTask::OlympiadCompEndWait => olympiad::finish_comp_end(world),
            ScheduledTask::OlympiadAnnouncer => olympiad::matches::handle_announcer(world),
            ScheduledTask::OlympiadEnd => olympiad::handle_olympiad_end(world),
            ScheduledTask::OlympiadValidationEnd => olympiad::handle_validation_end(world),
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
                template_id,
                group_idx,
                npc_idx,
                spawn_id,
            } => instances::handle_respawn(
                world,
                instance_id,
                (template_id, group_idx, npc_idx),
                spawn_id,
            ),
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
            ScheduledTask::DelayedHwidCheck {
                client_id,
                player_object_id,
            } => crate::game_loop::moderation::punishment::delayed_hwid_check(
                world,
                client_id,
                player_object_id,
            ),
            ScheduledTask::FishingZonePoll { player_object_id } => {
                fishing::fishing_zone_poll(world, player_object_id);
            }
            ScheduledTask::CubicAction {
                owner_oid,
                cubic_id,
            } => {
                cubic::handle_cubic_action(world, owner_oid, cubic_id);
            }
            ScheduledTask::MountFeedTick { player_oid } => {
                admin::mounts::handle_mount_feed_tick(world, player_oid);
            }
            ScheduledTask::PetFeedTick { pet_oid } => {
                servitor::handle_feed_tick(world, pet_oid);
            }
            ScheduledTask::BabyPetHealTick { pet_oid } => {
                crate::scripts::baby_pets::handle_heal_tick(world, pet_oid);
            }
            ScheduledTask::DamOverTimeTick {
                caster,
                target,
                skill_id,
                skill_level,
            } => {
                skills::effects::handle_dam_over_time_tick(
                    world,
                    caster,
                    target,
                    skill_id,
                    skill_level,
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
            ScheduledTask::GetMomentumTick {
                target,
                skill_id,
                skill_level,
            } => {
                skills::effects::handle_get_momentum_tick(world, target, skill_id, skill_level);
            }
            ScheduledTask::ResetCharges { player_oid, seq } => {
                skills::effects::reset_charges(world, player_oid, seq);
            }
            ScheduledTask::ResetSouls { player_oid, seq } => {
                skills::effects::souls::reset_souls(world, player_oid, seq);
            }
            ScheduledTask::NpcSuicide { npc_oid } => {
                // Java `doDie(null)`. Killer 0 is inert on every reward and
                // aggro path (both gate on the killer being playable), so this
                // is the animation and the corpse and nothing else.
                npc::npc_do_die(world, npc_oid, 0);
            }
            ScheduledTask::SiegeFame { player_oid } => {
                siege::handle_siege_fame(world, player_oid);
            }
            ScheduledTask::TimedHuntingMinute { player_oid, seq } => {
                crate::game_loop::space::timed_hunting::handle_minute(world, player_oid, seq);
            }
            ScheduledTask::OrcFortressCountdown { time, handle } => {
                crate::game_loop::siege::orc_fortress::handle_countdown(world, time, handle);
            }
            ScheduledTask::OrcFortressGregSpawn { seq } => {
                crate::game_loop::siege::orc_fortress::handle_greg_spawn(world, seq);
            }
            ScheduledTask::OrcFortressSiegeEnd { seq } => {
                crate::game_loop::siege::orc_fortress::handle_siege_end(world, seq);
            }
            ScheduledTask::FortPeriodicUpdate { clan_id, seq } => {
                crate::game_loop::siege::fort_updater::handle_periodic(world, clan_id, seq);
            }
            ScheduledTask::FortMaxOwnTime {
                clan_id,
                seq,
                repeat,
            } => {
                crate::game_loop::siege::fort_updater::handle_max_own_time(
                    world, clan_id, seq, repeat,
                );
            }
            ScheduledTask::PrisonSentenceMinute { player_oid, seq } => {
                crate::game_loop::character::prison::handle_minute(world, player_oid, seq);
            }
            ScheduledTask::PlayerDecay { player_oid, seq } => {
                crate::game_loop::death::handle_player_decay(world, player_oid, seq);
            }
            ScheduledTask::AutoAnnouncement { id, generation } => {
                crate::game_loop::social::announcements::run_auto(world, id, generation);
            }
            ScheduledTask::LangNpcInfo {
                player_oid,
                npc_oid,
            } => {
                crate::game_loop::social::lang::resend_npc_info(world, player_oid, npc_oid);
            }
            ScheduledTask::UpgradeSystemResult {
                player_oid,
                object_id,
            } => {
                crate::game_loop::items::equipment_upgrade::send_upgrade_result(
                    world, player_oid, object_id,
                );
            }
            ScheduledTask::TimedHuntingExit {
                player_oid,
                zone_id,
            } => {
                crate::game_loop::space::timed_hunting::handle_exit(world, player_oid, zone_id);
            }
            ScheduledTask::AttackFinish { object_id } => {
                crate::game_loop::combat::run_queued_action(world, object_id);
            }
            ScheduledTask::AttackShotRecharge {
                attacker,
                swing_seq,
            } => {
                crate::game_loop::combat::recharge_after_swing(world, attacker, swing_seq);
            }
            ScheduledTask::NpcAttackReady { npc_oid } => {
                ai::on_npc_attack_ready(world, npc_oid);
            }
            ScheduledTask::GroundItemDecay { item_object_id } => {
                ground_items::handle_ground_item_decay(world, item_object_id);
            }
            ScheduledTask::BossRespawn { spawn_ref } => {
                boss_respawn::handle_boss_respawn(world, spawn_ref);
            }
            ScheduledTask::MinionRespawn {
                master_object_id,
                minion_npc_id,
            } => {
                minions::handle_minion_respawn(world, master_object_id, minion_npc_id);
            }
            ScheduledTask::NpcDecay { npc_object_id } => {
                npc::handle_npc_decay(world, npc_object_id);
            }
            ScheduledTask::NpcRespawn {
                spawn_idx,
                group_idx,
                npc_idx,
            } => {
                npc::handle_npc_respawn(world, spawn_idx, group_idx, npc_idx);
            }
            ScheduledTask::RuntimeSpawnRespawn { spawn_id } => {
                npc::spawn_table::handle_respawn(world, spawn_id);
            }
            ScheduledTask::RequestTimeout { object_id, seq } => {
                party::handle_request_timeout(world, object_id, seq);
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
            ScheduledTask::PartyPositionBroadcast { party_id, seq } => {
                party::handle_position_broadcast(world, party_id, seq);
            }
            ScheduledTask::DuelCountdown { duel_id } => duel::handle_countdown(world, duel_id),
            ScheduledTask::DuelTick { duel_id } => duel::handle_tick(world, duel_id),
            ScheduledTask::DuelEnd { duel_id, result } => duel::handle_end(world, duel_id, result),
            ScheduledTask::PartyLootChangeTimeout { party_id, seq } => {
                party::handle_loot_change_timeout(world, party_id, seq);
            }
            ScheduledTask::QuestTimer {
                quest,
                name,
                player,
                npc,
                seq,
            } => {
                quests::handle_quest_timer(world, quest, &name, player, npc, seq);
            }
            ScheduledTask::QuestDialog {
                player,
                quest_id,
                dialog_type,
            } => {
                quests::new_quest::send_quest_dialog(world, player, quest_id, dialog_type);
            }
            ScheduledTask::NpcFollow { npc_oid, seq } => {
                crate::game_loop::npc::ai::follow::handle_npc_follow(world, npc_oid, seq);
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
            ScheduledTask::DoorAutoClose {
                door_object_id,
                seq,
            } => {
                doors::handle_door_auto_close(world, door_object_id, seq);
            }
            ScheduledTask::DoorTimerToggle { door_object_id } => {
                doors::handle_door_timer_toggle(world, door_object_id);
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
            ScheduledTask::DailyReset => {
                daily_tasks::handle_daily_reset(world);
            }
            ScheduledTask::DailySave => {
                daily_tasks::handle_save(world);
            }
            ScheduledTask::LongTimeEventStart { idx } => {
                crate::game_loop::events::long_time_event::handle_start(world, idx)
            }
            ScheduledTask::LongTimeEventEnd { idx } => {
                crate::game_loop::events::long_time_event::stop_event(world, idx)
            }
            ScheduledTask::LeonasMondayReset => {
                crate::game_loop::events::leonas_dungeon::handle_monday_reset(world)
            }
            ScheduledTask::ClanDungeonMondayReset => {
                crate::game_loop::events::clan_dungeon::handle_monday_reset(world)
            }
            ScheduledTask::KeberStart => crate::game_loop::events::keber::handle_start(world),
            ScheduledTask::KeberBossStage => {
                crate::game_loop::events::keber::handle_boss_stage(world)
            }
            ScheduledTask::KeberEnd => crate::game_loop::events::keber::handle_end(world),
            ScheduledTask::HolidayTreeBuff => {
                crate::game_loop::events::holiday::handle_tree_buff(world)
            }
            ScheduledTask::HolidaySantaSpawn => {
                crate::game_loop::events::holiday::handle_santa_spawn(world)
            }
            ScheduledTask::HolidaySantaDespawn => {
                crate::game_loop::events::holiday::handle_santa_despawn(world)
            }
            task @ (ScheduledTask::BalthusInit { .. }
            | ScheduledTask::BalthusRedeem { .. }
            | ScheduledTask::BalthusNextRoll { .. }) => {
                crate::game_loop::events::balthus::handle_task(
                    world,
                    task,
                    commons::util::now_millis(),
                )
            }
            task @ (ScheduledTask::SecretShopStart { .. }
            | ScheduledTask::SecretShopStop
            | ScheduledTask::SecretShopUpdate { .. }
            | ScheduledTask::SecretShopQueue { .. }) => {
                crate::game_loop::events::secret_shop::handle_task(
                    world,
                    task,
                    commons::util::now_millis(),
                )
            }
            ScheduledTask::BalokStart => crate::game_loop::npc::bosses::balok::handle_start(world),
            ScheduledTask::BalokPreparation10 => {
                crate::game_loop::npc::bosses::balok::handle_preparation_10(world)
            }
            ScheduledTask::BalokPreparationSoon => {
                crate::game_loop::npc::bosses::balok::handle_preparation_soon(world)
            }
            ScheduledTask::BalokSpawnMobs => {
                crate::game_loop::npc::bosses::balok::handle_spawn_mobs(world)
            }
            ScheduledTask::BalokFinish { id } => {
                crate::game_loop::npc::bosses::balok::handle_finish(world, id)
            }
            ScheduledTask::BalokRankingReward => {
                crate::game_loop::npc::bosses::balok::handle_ranking_reward(world)
            }
            ScheduledTask::GachaHistoryStore => {
                crate::game_loop::events::unique_gacha::store_history(world);
            }
            ScheduledTask::CharRankingUpdate => {
                crate::game_loop::upkeep::ranking::handle_update(world);
            }
            ScheduledTask::RankingPowerTick { seq } => {
                crate::game_loop::upkeep::ranking_power::handle_tick(world, seq);
            }
            ScheduledTask::RankingPowerSocial { seq } => {
                crate::game_loop::upkeep::ranking_power::handle_social(world, seq);
            }
            ScheduledTask::HuntPassSayhaEnd { object_id, seq } => {
                crate::game_loop::character::hunt_pass::handle_sayha_end(world, object_id, seq);
            }
            ScheduledTask::TreasureUpdate => {
                crate::game_loop::siege::treasure::handle_update(world)
            }
            ScheduledTask::ItemLifeTimeSweep => {
                crate::game_loop::items::item_lifetime::handle_sweep(world);
            }
            ScheduledTask::DamageMeterPush => {
                crate::game_loop::upkeep::damage_meter::handle_push(world);
            }
            ScheduledTask::RankingPowerReset { seq } => {
                if seq == world.ranking_power.seq {
                    crate::game_loop::upkeep::ranking_power::reset(world);
                }
            }
            ScheduledTask::PurgeRankingUpdate => {
                crate::game_loop::upkeep::purge_ranking::handle_update(world);
            }
            ScheduledTask::BotReportPointsReset => {
                bot_report::handle_points_reset(world);
            }
            ScheduledTask::SiegeEnd { castle_id } => {
                siege::end_siege(world, castle_id);
            }
            ScheduledTask::SiegeStart { castle_id, seq } => {
                siege::handle_scheduled_siege_start(world, castle_id, seq);
            }
            ScheduledTask::SiegeInfo { castle_id, seq } => {
                siege::on_siege_info_task(world, castle_id, seq);
            }
            ScheduledTask::AttackerRespawn {
                object_id,
                point_type,
                res_item_id,
            } => {
                crate::game_loop::combat::death::on_attacker_respawn(
                    world,
                    object_id,
                    point_type,
                    res_item_id,
                );
            }
            ScheduledTask::ManorModeChange => {
                manor::advance_manor_mode(world);
            }
            ScheduledTask::ManorAutosave => {
                manor::handle_autosave(world);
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
            ScheduledTask::MailExpire { message_id } => {
                mail::handle_expiry(world, message_id);
            }
            ScheduledTask::EventTimer { event, timer, seq } => {
                events::on_event_timer(world, event, timer, seq);
            }
            ScheduledTask::EventPlayerTimer {
                event,
                timer,
                player,
                seq,
            } => {
                events::on_event_player_timer(world, event, timer, player, seq);
            }
            ScheduledTask::EventSchedule {
                event,
                index,
                pattern,
            } => {
                events::on_schedule_fired(world, event, index, pattern);
            }
            ScheduledTask::MonsterRaceTick => monster_race::tick(world),
            ScheduledTask::ItemAuctionState { auction_id } => {
                item_auction::run_state_task(world, auction_id)
            }
            ScheduledTask::WorldExchangeCheck => {
                crate::game_loop::commerce::world_exchange::check_bid_status(world)
            }
            ScheduledTask::PunishmentExpire { punishment_id } => {
                punishment::on_expire(world, punishment_id)
            }
            ScheduledTask::CraftPass { crafter_oid } => {
                crafting::handle_craft_pass(world, crafter_oid)
            }
            ScheduledTask::CraftFinish { crafter_oid } => {
                crafting::handle_craft_finish(world, crafter_oid)
            }
            ScheduledTask::CastleFunctionRenew {
                castle_id,
                func_type,
                charge_warehouse,
            } => treasury::handle_function_renew(world, castle_id, func_type, charge_warehouse),
            ScheduledTask::CreatureSeeSweep => quests::handle_creature_see_sweep(world),
            ScheduledTask::IllegalActionPunish {
                object_id,
                message,
                punishment,
            } => punishment::on_illegal_action_punish(world, object_id, &message, punishment),
            ScheduledTask::AttendanceNotify {
                object_id,
                login_tick,
                day,
            } => crate::game_loop::character::attendance::on_notify(
                world, object_id, login_tick, day,
            ),
            ScheduledTask::CaptchaTimeout { object_id, token } => {
                crate::game_loop::character::captcha::on_timeout(world, object_id, token)
            }
            ScheduledTask::WeddingTeleport {
                object_id,
                token,
                to,
            } => crate::game_loop::character::wedding::on_teleport(world, object_id, token, to),
            ScheduledTask::FakePlayerDeny {
                object_id,
                seq,
                request,
            } => crate::game_loop::npc::fake_player::on_deny(world, object_id, seq, request),
            ScheduledTask::FakePlayerFlag {
                npc_oid,
                event,
                seq,
            } => crate::game_loop::npc::fake_player::on_flag_timer(world, npc_oid, event, seq),
            ScheduledTask::FakePlayerChat {
                player_oid,
                fpc_name,
                message,
            } => crate::game_loop::npc::fake_player::on_chat_task(
                world, player_oid, &fpc_name, &message,
            ),
            ScheduledTask::CancelReturn { object_id, buffs } => {
                crate::game_loop::skills::effects::dispel::on_cancel_return(
                    world, object_id, &buffs,
                )
            }
        }
    }
}
