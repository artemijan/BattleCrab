//! One-shot timer scheduler — the Rust replacement for the ~300
//! `ThreadPool.schedule(runnable, delay)` call sites (THREADING_MODEL §2).
//!
//! Entries are keyed by the tick they fire on and **capture object IDs, never
//! references**. When a timer fires and its target is already gone, the task is
//! a no-op — exactly the effect Java gets from the `isDead()`/null checks inside
//! each runnable.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// A millisecond duration, in whichever integer type it arrived as.
///
/// Java measures every delay in `long` ms; the port receives them as `i64`
/// (`now_millis` arithmetic), `u64` (constants and elapsed spans) or `i32`
/// (datapack attributes and config keys). A single concrete parameter type
/// makes callers cast to fit it, and the casts are where the bugs live —
/// `castle` carried a real `rate.min(i32::MAX as i64) as i32`.
///
/// `Into<u64>` cannot express this: `i32` and `i64` do not implement it, and
/// they are the two most common cases. Negative means "already due" rather
/// than a huge unsigned number, so the signed impls clamp at zero.
pub(crate) trait Millis: Copy {
    fn to_millis(self) -> u64;
}

macro_rules! impl_millis {
    (signed: $($t:ty),*) => { $(
        impl Millis for $t {
            fn to_millis(self) -> u64 {
                self.max(0) as u64
            }
        }
    )* };
    (unsigned: $($t:ty),*) => { $(
        impl Millis for $t {
            fn to_millis(self) -> u64 {
                self as u64
            }
        }
    )* };
}

impl_millis!(signed: i32, i64, isize);
impl_millis!(unsigned: u32, u64, usize);

/// Round a millisecond duration up to whole 100 ms ticks.
///
/// Rounding **up** is the rule everywhere: a delay landing mid-tick fires on
/// the following one, never early. `0` is therefore `0` — "this tick" — so a
/// caller that must not fire before the next tick says `.max(1)` itself.
pub(crate) fn ms_to_ticks<T: Millis>(ms: T) -> u64 {
    ms.to_millis().div_ceil(100)
}

/// A scheduled unit of work. Grows one variant per Java `schedule(...)` site as
/// milestones land; for now it only carries the id-capturing shape and a test
/// hook, so the loop and heap can be exercised before any real tasks exist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScheduledTask {
    /// Placeholder used by tests and as the template for real tasks.
    Noop {
        object_id: i32,
    },
    /// `Creature.moveToLocation`'s 2 s `notifyActionArrivedRevalidate` on a
    /// chase leg longer than 3 s.
    ArrivedRevalidate {
        object_id: i32,
    },
    /// One second of a `Shutdown` countdown thread.
    ServerShutdownTick {
        thread: u32,
    },
    /// `ServerRestartManager`'s `ServerRestartTask`.
    ServerRestartSchedule,
    /// `PrecautionaryRestartManager`'s fixed-rate check.
    PrecautionaryRestartCheck,
    /// `Player.dismount()`'s 1.5 s post-dismount `broadcastUserInfo()`, armed
    /// only when there is water below — the client needs the swim speeds once
    /// the rider has actually gone under.
    DismountWaterUserInfo {
        object_id: i32,
    },
    /// `VitalityPointUp.instant`'s 1 s follow-up: the InventoryUpdate of
    /// every item whose skill carries `VITALITY_POINT_UP`, so the client
    /// re-greys them against the new pool.
    VitalityItemsUpdate {
        player_oid: i32,
    },
    /// `//debug doors|geodata|movement` redraw beats (Java `AdminDebug`'s
    /// per-player fixed-rate tasks: 3000/1500/100 ms).
    DebugDoorTick {
        object_id: i32,
    },
    DebugGeoTick {
        object_id: i32,
    },
    DebugMoveTick {
        object_id: i32,
    },
    /// `AdminDebug`'s delayed erase after a switch-off (3.1 s doors, 1.6 s
    /// geodata and movement).
    DebugErase {
        object_id: i32,
        kind: crate::game_loop::admin::debug_draw::DebugErase,
    },
    /// Java `Servitor.run()` — the 5-second summon-upkeep tick: lifetime
    /// countdown, periodic item consumption, the remain-time packet and the
    /// far-from-owner leash. Reschedules itself while the servitor lives.
    ServitorLifeTick {
        servitor_oid: i32,
    },
    /// `ItemManaTaskManager`'s 60-second beat for one worn shadow item: burn a
    /// point of mana, warn at 10/5/1, and unequip+destroy at 0. Java keys the
    /// manager by `Item` object and re-adds from `decreaseMana`; here the
    /// entry is (owner, item object id) and re-arms the same way.
    /// See [`crate::game_loop::items::item_mana`].
    ItemManaTick {
        player_object_id: i32,
        item_object_id: i32,
    },
    /// `BuyListTaskManager`'s restock beat for one limited-stock buy-list line:
    /// back to `count`. Armed by the first sale after a restock, not by each.
    BuyListRestock {
        list_id: i32,
        item_id: i32,
    },
    /// `RequestPreviewItem`'s `RemoveWearItemsTask` — the try-on outfit wears
    /// off and the client is told to redraw the real one.
    RemoveWornPreview {
        player_oid: i32,
    },
    /// The weekly clan-hall auction close (`ClanHallAuctionManager.onEnd`):
    /// finalize every hall's auction, then re-arm for next week.
    ClanHallAuctionEnd,
    /// A clan hall's lease check (`ClanHall.CheckPaymentTask`): charge the weekly
    /// rent from the owner's warehouse, or revoke the hall if a week overdue.
    ClanHallLeaseCheck {
        hall_id: i32,
    },
    /// A hall function's rental expiry (`ResidenceFunction.onFunctionExpiration`):
    /// re-pay from the clan warehouse or drop the function.
    ClanHallFunctionExpire {
        hall_id: i32,
        func_id: i32,
    },
    /// A one-shot "delete this NPC after N ms" — Java's
    /// `startQuestTimer("DESPAWN…", delay, npc, null)` / `deleteMe` pattern for
    /// quest-spawned actors on a lifespan (quest 421's Soul of Tree Guardian
    /// ambush). A no-op if the NPC is already gone, like every dead-id task here.
    DespawnNpc {
        npc_oid: i32,
    },
    /// Shuttles: the next step of `ShuttleEngine`'s cycle
    /// (`game_loop::space::shuttles`). A no-op once the shuttle is gone.
    ShuttleEngine {
        object_id: i32,
    },
    /// Shuttles: the leg under way ends at its route point.
    ShuttleArrive {
        object_id: i32,
    },
    /// Boats (G24.5): the ferry reached its current waypoint — snap there,
    /// broadcast its position, and set sail for the next one.
    BoatArrive {
        boat_object_id: i32,
    },
    /// Boats: the dock anchor dwell elapsed — the ferry weighs anchor and sails
    /// on (players could board/disembark while it was anchored).
    BoatDepart {
        boat_object_id: i32,
    },
    /// Boats: run the next stage of a harbor dwell — broadcast its departure
    /// announcements and schedule the following stage (or depart after the last).
    BoatDwellStage {
        boat_object_id: i32,
        stage: usize,
    },
    /// Boats: an in-transit "the ferry will arrive in ~N minutes" shout, fired
    /// at a fixed offset after departure (only while the boat is still sailing).
    BoatVoyageShout {
        boat_object_id: i32,
        /// Index into the boat's route `schedules` of the departed harbor.
        schedule: u16,
        /// Index into that schedule's `voyage` shout list.
        shout: u16,
    },
    /// Olympiad (G25): the daily competition window opens (18:00 on a
    /// competition day) — registration/matches allowed until it closes.
    OlympiadCompStart,
    /// Olympiad: the competition window closes (6 h later); schedule the next.
    OlympiadCompEnd,
    /// Olympiad: ten minutes before the window closes, everyone online hears
    /// that registration is over (Java `_scheduledRegistrationEnd`).
    OlympiadRegistrationEnd,
    /// Olympiad: the weekly refresh — add weekly points + reset weekly matches.
    OlympiadWeeklyChange,
    /// Olympiad: the match-making sweep (Java `OlympiadGameManager`, every 30 s
    /// while the window is open) — pair waiting nobles into stadium matches.
    OlympiadGameManager,
    /// Olympiad: one run of a stadium's `OlympiadGameTask`.
    OlympiadGameTask {
        stadium: usize,
    },
    /// Olympiad: `endCompetition`'s minute-long wait for the games still
    /// running, after which the window is torn down.
    OlympiadCompEndWait,
    /// Olympiad: `OlympiadAnnouncer`, every 500 ms while the window is open
    /// (with `OlympiadAnnounceGames`).
    OlympiadAnnouncer,
    /// Olympiad: the monthly round ends (Java `OlympiadEndTask`) — enter the
    /// validation period and crown the new heroes.
    OlympiadEnd,
    /// Olympiad: the validation period ends (Java `ValidationEndTask`) — start a
    /// new cycle's competition period.
    OlympiadValidationEnd,
    /// Instances (G27): tear down an instance if it is still empty after its
    /// `<time empty>` grace period.
    /// `Instance.onDeath`'s eject task: expel a player still dead inside an
    /// instance `EjectDeadPlayerTime` minutes later. Never cancelled — it
    /// re-reads the death state when it fires, as Java's does.
    InstanceEjectDead {
        player_object_id: i32,
    },
    InstanceEmptyCheck {
        instance_id: i32,
    },
    /// `Instance.cleanUp`: the 5- and 1-minute termination warnings.
    InstanceCleanUp {
        instance_id: i32,
        seq: u64,
    },
    /// The destroy `cleanUp` arms one minute before the end.
    InstanceDestroy {
        instance_id: i32,
        seq: u64,
    },
    /// An instance spawn line's `respawnTime` respawn.
    InstanceNpcRespawn {
        instance_id: i32,
        template_id: i32,
        group_idx: usize,
        npc_idx: usize,
        spawn_id: u64,
    },
    /// Fishing (G32): the cast's line reels in — roll the bait's win chance,
    /// consume the bait, reward a fish, then schedule the next cast. `cast_seq`
    /// must match the player's `FishingSession` or the task is stale.
    FishingReel {
        player_object_id: i32,
        cast_seq: u64,
    },
    /// Fishing: the post-reel wait elapsed; cast the line again (auto-fish loop).
    FishingCast {
        player_object_id: i32,
        cast_seq: u64,
    },
    /// `EnterWorld`'s delayed HWID checks (`EnableHardwareInfo`).
    DelayedHwidCheck {
        client_id: u32,
        player_object_id: i32,
    },
    /// Java `FishingZone.onEnter`'s 1.5 s `ExAutoFishAvailable` poll.
    FishingZonePoll {
        player_object_id: i32,
    },
    /// Java `Cubic._skillUseTask` — one action attempt by a player's cubic.
    CubicAction {
        owner_oid: i32,
        cubic_id: i32,
    },
    /// Java `Pet.FeedTask` — a fixed 10 s period that burns food and
    /// auto-eats from the pet's own inventory when it gets hungry.
    PetFeedTick {
        pet_oid: i32,
    },
    /// `ai/areas/BeastFarm/BabyPets`' `HEAL` timer — a 5 s repeat that gives a
    /// Baby Buffalo/Kookaburra/Cougar its chance to heal its owner. Keyed by
    /// the pet and self-cancelling once it is no longer out.
    BabyPetHealTick {
        pet_oid: i32,
    },
    /// Java `PetFeedTask` — the *rider's* copy of the same 10 s clock: a mount
    /// burns feed while ridden and force-dismounts when the bar empties. Keyed
    /// by the rider, and self-cancelling once they are no longer mounted.
    MountFeedTick {
        player_oid: i32,
    },
    /// `SkillCaster.run` phase 1 (`launchSkill`), fires `_hitTime` ms after
    /// `startCasting`. The skill/target live in the player's `CastState`;
    /// `cast_seq` must match it or the task is stale (aborted/replaced cast)
    /// and no-ops — the heap-free abort mechanism, same dead-id contract as
    /// everything else here.
    SkillLaunch {
        player_object_id: i32,
        cast_seq: u64,
    },
    /// `SkillCaster.run` phase 2 (`finishSkill`), fires `_cancelTime` ms
    /// after the launch: consume MP/HP, apply effects.
    SkillFinish {
        player_object_id: i32,
        cast_seq: u64,
    },
    /// `SkillCaster.run` end (`stopCasting(false)`), fires `_coolTime` ms
    /// after the finish: the cast slot frees up.
    CastEnd {
        player_object_id: i32,
        cast_seq: u64,
    },
    /// One `SkillChannelizer.run()` tick of a `CA1` cast (G19,
    /// PLAN_G19_GROUND_CHANNELING.md): MP upkeep, re-sweep, apply the
    /// CHANNELING effect scope. Re-schedules itself while the cast (matched
    /// by `cast_seq`, same stale contract as the other cast phases) lives —
    /// `stop_casting` removing the `Casting` component is Java's
    /// `stopChanneling`.
    ChannelingTick {
        player_object_id: i32,
        cast_seq: u64,
    },
    /// An `EffectPoint` totem's fixed-rate `union_skill` cast (G19,
    /// PLAN_G19_SYMBOLS.md). Re-schedules itself while the totem lives; a
    /// dead/despawned totem ends the series (Java cancels the task in
    /// `deleteMe`).
    EffectPointCast {
        npc_oid: i32,
    },
    /// `Npc.scheduleDespawn` for an `EffectPoint` totem — the seal's 15 s
    /// lifetime running out.
    EffectPointDespawn {
        npc_oid: i32,
    },
    /// `Guardian`'s 1 s attack task (`thinkCombat`); ends with the guardian.
    GuardianThink {
        npc_oid: i32,
    },
    /// `Shadow`'s 2 s `skillRepeat`; ends with the shadow.
    ShadowCast {
        npc_oid: i32,
    },
    /// One of `AssistOwnerCast.castSkills`' delayed casts by a summon.
    AssistOwnerCast {
        summon_oid: i32,
        skill_id: i32,
        skill_level: i32,
    },
    /// `ThreadPool.schedule(() -> player.sendSkillList(), …)`.
    RefreshSkillList {
        object_id: i32,
    },
    /// `Transform.onTransform`'s 1 s task: `sendSkillList()` (itself 300 ms out) and
    /// `SkillCoolTime`.
    TransformSkillList {
        object_id: i32,
    },
    /// `SummonNpc`'s `skillTask`: the spawned NPC's buff pulse. Ends once
    /// the NPC or its `SummonSkillPulse` is gone.
    SummonSkillPulse {
        npc_oid: i32,
    },
    /// `SummonNpc`'s `Servitor`-branch despawn delay: clear the owner's
    /// recall creature and unsummon the Elemental Globe.
    RecallServitorUnsummon {
        owner_oid: i32,
        npc_oid: i32,
    },
    /// `SummonNpc`'s `EffectPoint`-branch despawn: `setRecallCreature(null)`.
    ClearRecallCreature {
        owner_oid: i32,
    },
    /// `FlyMoveStartTask` — re-light a Sayune zone's jump button while the
    /// player is still listed in zone `zone` (an index into
    /// `ZoneData::zones`) and has not started a flight.
    FlyMoveStart {
        object_id: i32,
        zone: usize,
    },
    /// `CreatureStat.recalculateStats`' 50 ms task, for its delayed pumps
    /// (`TriggerSkillByStat`, `TriggerSkillByMaxHp`). One at a time per
    /// creature: [`StatPumpPending`] marks one in flight.
    ///
    /// [`StatPumpPending`]: crate::model::components::stats::StatPumpPending
    StatPump {
        object_id: i32,
    },
    /// `Player.calculateStatIncreaseSkills`' 1 s task. One at a time per
    /// player: [`StatIncreaseSkillPending`] marks one in flight.
    ///
    /// [`StatIncreaseSkillPending`]: crate::model::components::stats::StatIncreaseSkillPending
    StatIncreaseSkills {
        object_id: i32,
    },
    /// `Player._onlineTimeUpdateTask`: a minute of clan online time. `seq`
    /// must match the player's `online_time_seq` or the firing is stale.
    ClanOnlineTime {
        object_id: i32,
        seq: u64,
    },
    /// The `ClanVariablesStoreInterval` flush of changed clan variables.
    StoreClanVariables,
    /// `ClanTable.updateClanRanks`, every 20 minutes.
    UpdateClanRanks,
    /// `PlayerInventory.addItem`'s delayed destroy of the clan exp items it
    /// just turned into clan exp.
    DestroyClanExpItem {
        object_id: i32,
        count: i64,
    },
    /// `Player._sendItemScoreTask` firing: the coalesced `ExItemScore`.
    SendItemScore {
        object_id: i32,
    },
    /// `RequestBlessOptionEnchant`'s answer for an item already blessed, 3 s
    /// on: a success with no scroll, and the window opened again.
    BlessOptionReopen {
        object_id: i32,
        scroll_item_id: i32,
    },
    /// A `CallSkill` whose called skill has a `hitTime`: the trigger cast that
    /// lands once it has played out (`ThreadPool.schedule(() ->
    /// SkillCaster.triggerCast(...), hitTime)`).
    CallSkillCast {
        caster: i32,
        target: i32,
        skill_id: i32,
        skill_level: i32,
        skill_sub_level: i32,
    },
    /// `BuffFinishTask`: an active buff's `abnormalTime` has elapsed.
    BuffExpire {
        player_object_id: i32,
        skill_id: i32,
    },
    /// Java `Player.updateAbnormalVisualEffects`'s `_abnormalVisualEffectTask`:
    /// resend the character's visual-effect list **50 ms later**, never inline.
    /// The delay is load-bearing — after a model swap (mount, dismount,
    /// transform) the client rebuilds the actor and drops its per-actor visual
    /// state, so a list arriving in the same batch as the swap is discarded
    /// along with the old actor. Java leans on the same delay: the call at the
    /// end of `Transform.onTransform` carries the comment "you need to
    /// broadcast this to trigger the transformation client-side".
    RefreshVisuals {
        object_id: i32,
    },
    /// A `DamOverTime` effect's periodic tick (Java `EffectTickTask`, armed by
    /// `BuffInfo` via `scheduleAtFixedRate` at `ticks * EFFECT_TICK_RATIO` ms).
    /// Deals the per-tick poison/bleed damage from `caster` to `target` and
    /// reschedules itself; a no-op that stops the chain once the buff has
    /// expired/been removed (its `BuffExpire` drops it at `abnormalTime`) or the
    /// target is dead — the same dead-id/`isDead` contract as everything here.
    DamOverTimeTick {
        caster: i32,
        target: i32,
        skill_id: i32,
        skill_level: i32,
    },
    /// `CreatureAttackTaskManager.onHitTimeNotDual` — one auto-attack swing
    /// landing. The hit was rolled at swing start (Java
    /// `generateAttackTargetData`) and rides along; attacker/target death or
    /// disappearance before it fires makes it a no-op (Java's `isDead` /
    /// dead-ref checks inside the task).
    AttackHit {
        attacker: i32,
        target: i32,
        damage: i32,
        miss: bool,
        crit: bool,
        /// The attacker's `AttackState::swing_seq` when this hit was queued.
        /// A mismatch at fire time means the swing was aborted (Java cancels
        /// the task outright; see the field's own doc comment).
        swing_seq: u64,
    },
    /// The Rust `EVT_READY_TO_ACT`: a player's swing period ended
    /// (`attack_end_tick`), releasing whatever action the swing held back
    /// (`run_queued_action`); a no-op when nothing is queued.
    AttackFinish {
        object_id: i32,
    },
    /// `Creature.onAttackFinish`'s recharge: a swing that landed a hit
    /// recharges the attacker's soulshots once its attack time is over.
    /// Scheduled only for such a swing; a `swing_seq` mismatch means it was
    /// aborted, which in Java drops the finish task.
    AttackShotRecharge {
        attacker: i32,
        swing_seq: u64,
    },
    /// `GetMomentum`'s own `onActionTime` period on `target`'s buff of
    /// `skill_id` (Momentum Charge 10280); ends with the buff.
    GetMomentumTick {
        target: i32,
        skill_id: i32,
        skill_level: i32,
    },
    /// `ResetChargesTask` — the ten-minute Force decay. `seq` is the
    /// `Player::charges_seq` current when it was armed; a mismatch means a
    /// later gain or spend replaced it (see that field).
    ResetCharges {
        player_oid: i32,
        seq: u64,
    },
    /// `ResetSoulsTask` — the ten-minute soul decay, staled by
    /// `Player::souls_seq` the same way `ResetCharges` is.
    ResetSouls {
        player_oid: i32,
        seq: u64,
    },
    /// A scripted `npc.doDie(null)` on a timer — Java's "suicide" event. Not
    /// `DespawnNpc`: dying plays the death animation and leaves a corpse that
    /// decays, where a despawn makes the NPC blink out.
    NpcSuicide {
        npc_oid: i32,
    },
    /// `Player._fameTask` — one payment of the siege-zone fame task, which
    /// re-arms itself while the player still qualifies (see
    /// `game_loop::siege::arm_fame_task`).
    SiegeFame {
        player_oid: i32,
    },
    /// `Player._timedHuntingZoneTask`'s minute beat. `seq` must match the
    /// player's `TimedHuntingTask` or the firing is stale.
    TimedHuntingMinute {
        player_oid: i32,
        seq: u64,
    },
    /// `FortSiege.ScheduleStartSiegeTask(time)`: the Orc Fortress countdown
    /// step for `time` seconds left. `handle` is non-zero for the one step
    /// `_siegeStartTask` holds, which a cancel drops; the chained steps each
    /// step schedules are 0 and cannot be cancelled, as in Java.
    OrcFortressCountdown {
        time: i32,
        handle: u64,
    },
    /// `ScheduleGregSentrySpawnTask`, 20 minutes into the battle.
    OrcFortressGregSpawn {
        seq: u64,
    },
    /// `ScheduleEndSiegeTask`, 30 minutes into the battle.
    OrcFortressSiegeEnd {
        seq: u64,
    },
    /// `FortUpdater` `PERIODIC_UPDATE`, at a fixed rate. `seq` must match the
    /// fortress's `updater_seq` or the timer is cancelled.
    FortPeriodicUpdate {
        clan_id: i32,
        seq: u64,
    },
    /// `FortUpdater` `MAX_OWN_TIME`: hourly when `repeat`, else once.
    FortMaxOwnTime {
        clan_id: i32,
        seq: u64,
        repeat: bool,
    },
    /// `Prisoner.sentenceTask`'s minute beat. `seq` must match the player's
    /// `PrisonSentenceTask` or the firing is stale.
    PrisonSentenceMinute {
        player_oid: i32,
        seq: u64,
    },
    /// `DecayTaskManager`'s clock for a player's corpse (`Creature.onDecay`:
    /// to town from a timed hunting zone, or disconnected with
    /// `DisconnectAfterDeath`). `seq` must match `PlayerCorpse`.
    PlayerDecay {
        player_oid: i32,
        seq: u64,
    },
    /// `AutoAnnouncement.run`; `generation` must match the entry's.
    AutoAnnouncement {
        id: i32,
        generation: u32,
    },
    /// `.lang`'s `NpcInfo` for an npc it deleted, a second later.
    LangNpcInfo {
        player_oid: i32,
        npc_oid: i32,
    },
    /// `RequestUpgradeSystemResult`'s `ExUpgradeSystemResult`, half a second
    /// after the upgrade.
    UpgradeSystemResult {
        player_oid: i32,
        object_id: i32,
    },
    /// `ExTimedHuntingZoneLeave`'s exit packet, 3 s after the teleport out.
    TimedHuntingExit {
        player_oid: i32,
        zone_id: i32,
    },
    /// An NPC's swing period ended (`CreatureAttackTaskManager` re-firing at the
    /// weapon's attack rate): re-run the AI think so it swings again without
    /// waiting for the coarse 1 s `AttackableAI` tick. A no-op if the NPC has
    /// died, lost the target, or left attack reach.
    NpcAttackReady {
        npc_oid: i32,
    },
    /// `DecayTaskManager` firing for a dead NPC: the corpse disappears.
    NpcDecay {
        npc_object_id: i32,
    },
    /// A `dbSave` raid boss whose persisted respawn time came due — see
    /// [`crate::game_loop::boss_respawn`]. Carries the spawn definition index
    /// rather than an object id: the boss isn't in the world yet.
    BossRespawn {
        spawn_ref: (usize, usize, usize),
    },
    /// A leader's killed minion is due back — see [`crate::game_loop::npc::minions`].
    MinionRespawn {
        master_object_id: i32,
        minion_npc_id: i32,
    },
    /// `ItemsOnGroundManager` cleanup: a dropped ground item auto-destroys after
    /// its lifetime elapses.
    GroundItemDecay {
        item_object_id: i32,
    },
    /// `RespawnTaskManager` → `Spawn.respawnNpc`: re-run the spawn line the
    /// dead NPC came from (indices into `GameData.spawn_data`).
    NpcRespawn {
        spawn_idx: usize,
        group_idx: usize,
        npc_idx: usize,
    },
    /// `RespawnTaskManager` → `Spawn.respawnNpc` for a runtime spawn
    /// (`world.spawn_table`).
    RuntimeSpawnRespawn {
        spawn_id: u32,
    },
    /// A leader-requested clan dissolution came due (`ClanTable.
    /// scheduleRemoveClan`): destroy the clan if `dissolving_expiry_time` is
    /// still set (a `recover_clan` zeroes it → no-op). Re-armed at boot from
    /// the persisted stamp.
    ClanDissolve {
        clan_id: i32,
    },
    /// A non-mutual clan war's 7-day answer window elapsed (`ClanWar.
    /// clanWarTimeout`): if still BLOOD_DECLARATION the war becomes TIE and is
    /// torn down. Re-armed at boot; a war gone MUTUAL makes this a no-op.
    ClanWarTimeout {
        attacker: i32,
        attacked: i32,
    },
    /// The post-end deletion of a finished war's row/memory (Java schedules it
    /// seconds after cancel/timeout — the 5/21-day retention in the constants
    /// is dead code in the live Java path, mirrored as-is).
    ClanWarDelete {
        clan1: i32,
        clan2: i32,
    },
    /// A party/friend invite went unanswered (Java `PartyRequest.
    /// scheduleTimeout` / `_requestExpireTime`): clear the player's
    /// `PendingRequest` if `seq` still matches.
    RequestTimeout {
        object_id: i32,
        seq: u64,
    },
    /// The 12 s `PartyMemberPosition` broadcast (Java's per-party
    /// `_positionBroadcastTask`); reschedules itself while the party lives
    /// and `seq` matches.
    PartyPositionBroadcast {
        party_id: u32,
        seq: u64,
    },
    /// One second of a duel's pre-fight countdown.
    DuelCountdown {
        duel_id: u32,
    },
    /// The per-second `checkEndDuelCondition` sweep of a running duel.
    DuelTick {
        duel_id: u32,
    },
    /// `ScheduleEndDuelTask`: a decided duel ends 5 s after the decision.
    DuelEnd {
        duel_id: u32,
        result: crate::game_loop::combat::duel::DuelResult,
    },
    /// The 15 s loot-rule-change window elapsed without unanimous approval
    /// (`Party.PARTY_DISTRIBUTION_TYPE_REQUEST_TIMEOUT`).
    PartyLootChangeTimeout {
        party_id: u32,
        seq: u64,
    },
    /// A `Quest.startQuestTimer` firing → `quest.notifyEvent(name, …)` →
    /// `on_timer`. `seq` is checked against the player's `QuestTimerSeqs`
    /// entry for `(quest, name)` — cancelling a timer is bumping that seq
    /// (the cast_seq pattern). `npc` is 0 when the timer has no NPC.
    QuestTimer {
        quest: &'static str,
        name: String,
        player: i32,
        npc: i32,
        seq: u64,
    },
    /// `Quest.sendAcceptDialog` / `sendEndDialog`: the `ExQuestDialog` sent
    /// 2 s later.
    QuestDialog {
        player: i32,
        quest_id: i32,
        dialog_type: i32,
    },
    /// One 1 s pass of `CreatureFollowTaskManager`'s normal follow for an
    /// NPC (`npc::ai::follow`); stale once `NpcFollow.seq` moved on.
    NpcFollow {
        npc_oid: i32,
        seq: u64,
    },
    /// A `TimerExecutor` holder firing (`quests::timers`). `seq` is checked
    /// against the holder still in `World::script_timers`; `period` is the
    /// repeat interval of a repeating timer, `None` for a one-shot.
    ScriptTimer {
        script: &'static str,
        event: String,
        npc: i32,
        player: i32,
        seq: u64,
        period: Option<u64>,
    },
    /// `ai/areas` Toma: the 30-minute beat that despawns Toma and respawns
    /// him at one of his three haunts (Java `RESPAWN_TOMA`); reschedules
    /// itself.
    TomaRelocate,
    /// A new connection's authentication deadline (`Security.ini`
    /// `UnauthenticatedTimeout`): drop it if it is still unauthenticated.
    AuthDeadline {
        client_id: u32,
    },
    /// `ai/others/CastleTeleporter`: the mass gatekeeper's armed
    /// `MASS_TELEPORT` — pull everyone in the castle's owner-restart territory
    /// back inside and re-arm the gatekeeper. One-shot per arming.
    CastleMassTeleport {
        npc_oid: i32,
    },
    /// `ai/others/RandomWalkingGuards`: a village guard's 15–45 s stroll
    /// beat. Reschedules itself for as long as the guard stands.
    GuardRandomWalk {
        npc_oid: i32,
    },
    /// `ai/others/Servitors/SinEater`: the pet's 60 s chatter beat.
    SinEaterTalk {
        pet_oid: i32,
    },
    /// The in-game day/night watch (Java `OnDayNightChange` listeners):
    /// fires the transition scripts when the flag flips. Reschedules itself,
    /// carrying the last-seen state.
    DayNightCheck {
        was_night: bool,
    },
    /// Eilhalder von Hellmann's daybreak despawn retry — he only vanishes
    /// once out of combat (Java's 30 s `"despawn"` timer).
    EilhalderDespawnRetry,
    /// Java `Player._broadcastCharInfoTask` firing: the 50 ms-coalesced
    /// `CharInfo` broadcast to onlookers.
    BroadcastCharInfo {
        object_id: i32,
    },
    /// `Player.sendUserBoostStat`'s 300 ms task: the three `ExUserBoostStat`
    /// rows and the vitality tooltip.
    UserBoostStat {
        object_id: i32,
    },
    /// `Player.sendSkillList`'s 300 ms task.
    SkillList {
        object_id: i32,
    },
    /// `EffectList.updateEffectIcons`'s 300 ms task.
    EffectIcons {
        object_id: i32,
    },
    /// `Player.sendStorageMaxCount`'s 300 ms task.
    StorageMaxCount {
        object_id: i32,
    },
    /// `useEquippableItem`'s `schedule(sendPacket(ExUserInfoEquipSlot), 100)`.
    EquipSlotResend {
        object_id: i32,
    },
    /// `SkillCaster.startCasting`'s delayed `ExMagicSkillUseGround` for a
    /// `GROUND`/`FAN_PB` cast: the aimed spot, as it stood at cast start.
    MagicSkillUseGround {
        object_id: i32,
        skill_id: i32,
        x: i32,
        y: i32,
        z: i32,
    },
    /// The community board teleport's 3 s `disableAllSkills` window ending —
    /// Java's `ThreadPool.schedule(enableAllSkills, 3000)`.
    SkillsReenable {
        object_id: i32,
    },
    /// `Door.AutoClose`: a script-opened door's `closeTime` elapsed. Stale
    /// (superseded by a newer open/close → `auto_close_seq` mismatch) = no-op.
    DoorAutoClose {
        door_object_id: i32,
        seq: u64,
    },
    /// `Door.TimerOpen`: a BY_TIME door's cycle toggle; reschedules itself.
    DoorTimerToggle {
        door_object_id: i32,
    },
    /// `RecoGiveTask` (Java's per-player `scheduleAtFixedRate`): hand out
    /// recommendations-to-give over time — 10 after the first 2 h online, then 1
    /// every hour. Reschedules itself while the player is online; `seq` must
    /// match the player's `reco_give_seq` or the firing is stale (logout /
    /// relogin) and no-ops.
    RecoGive {
        player_object_id: i32,
        seq: u64,
    },
    /// `PcCafePointsManager.run`'s fixed-rate award (Java's per-player
    /// `scheduleAtFixedRate`): pay the flat retail-like PA points every
    /// `PcCafeRewardTime`. Reschedules itself; `seq` must match the player's
    /// `pc_cafe_seq` or the firing is stale and no-ops.
    PcCafeReward {
        player_object_id: i32,
        seq: u64,
    },
    /// Java `DailyTaskManager.onReset`, fired daily at 06:30: the recommends
    /// reset + the vitality daily/weekly refill (G33). Reschedules itself 24 h
    /// out.
    DailyReset,
    /// `DailyResetManager.onSave`, every 30 minutes.
    DailySave,
    /// `RankManager.update`, every 30 minutes.
    CharRankingUpdate,
    /// `UniqueGachaManager.storeGachaHistory`, every 5 minutes once the
    /// manager has started.
    GachaHistoryStore,
    /// A `LongTimeEvent`'s `ScheduleStart`.
    LongTimeEventStart {
        idx: usize,
    },
    /// A `LongTimeEvent`'s `ScheduleEnd`.
    LongTimeEventEnd {
        idx: usize,
    },
    /// `LeonasDungeonManager.scheduleMondayReset`'s weekly reward and reset.
    LeonasMondayReset,
    /// `ClanDungeonRankingManager.scheduleMondayReset`'s weekly reward and
    /// reset.
    ClanDungeonMondayReset,
    /// `BattleWithKeber`'s `KEBER_EVENT_START`, on the hour.
    KeberStart,
    /// `KEBER_EVENT_BOSS_STAGE`, ten minutes in.
    KeberBossStage,
    /// `KEBER_EVENT_END`, five minutes after the bosses.
    KeberEnd,
    /// `HolidayOutOfSchedule`'s `BUFF_AROUND_PLAYERS`, every 7 s.
    HolidayTreeBuff,
    /// `SANTA_SPAWN`.
    HolidaySantaSpawn,
    /// `SANTA_DESPAWN`.
    HolidaySantaDespawn,
    /// `BalthusEventManager.init`, at the event's start. `seq` is the
    /// manager's single task slot: a newer one cancels it.
    BalthusInit {
        seq: u32,
    },
    /// `redeemReward`, a roll of the hour.
    BalthusRedeem {
        seq: u32,
    },
    /// `initNextRoll` after the hour's last roll.
    BalthusNextRoll {
        seq: u32,
    },
    /// `SecretShopEventManager.start`. `seq` 0 is a close's opening, which
    /// nothing cancels; any other is `_startTask`.
    SecretShopStart {
        seq: u32,
    },
    /// `SecretShopEventManager.stop`, never cancelled.
    SecretShopStop,
    /// `_updateTask`, every 5 s while open.
    SecretShopUpdate {
        seq: u32,
    },
    /// `processPlayerQueue`'s next ticket, 100 ms after a draw.
    SecretShopQueue {
        player: i32,
    },
    /// The Balok battle's daily `startEvent`.
    BalokStart,
    /// `inPreparation10`, 10 minutes into the preparation.
    BalokPreparation10,
    /// `inPreparationSoon`, a minute before the battle.
    BalokPreparationSoon,
    /// `startSpawnMobs`: the battle.
    BalokSpawnMobs,
    /// `_rewardTask`: the battle's 30-minute end, unless cancelled.
    BalokFinish {
        id: u64,
    },
    /// `topRankingRewardFinish`, 40 minutes after the end.
    BalokRankingReward,
    /// `RankingPowerManager.cloneTask`'s 10-second round: the leader's
    /// clone buffs the players beside it.
    RankingPowerTick {
        seq: u64,
    },
    /// The clone's random wave, 4.5 s into a round.
    RankingPowerSocial {
        seq: u64,
    },
    /// `DamageMeterManager.update`, every second: the open meters' push.
    DamageMeterPush,
    /// `ItemLifeTimeTaskManager.run`, every second: the time-limited items'
    /// end.
    ItemLifeTimeSweep,
    /// `TreasureManager.updateTreasure`.
    TreasureUpdate,
    /// `HuntPass.onSayhaEndTime`: the Season Pass sustention ran out; stale
    /// once `seq` moved on.
    HuntPassSayhaEnd {
        object_id: i32,
        seq: u64,
    },
    /// `RankingPowerManager.reset`, 12 hours after the power is used.
    RankingPowerReset {
        seq: u64,
    },
    /// Java `PurgeRankingManager.updateRankingFromDB`, every 5 minutes on the
    /// 5-minute mark: the Sunday purge rewards, then the ranking's reload.
    PurgeRankingUpdate,
    /// Java `BotReportTable.ResetPointTask` — every reporter's daily budget
    /// back to 7, at `BotReportPointsResetHour`. Separate from `DailyReset`:
    /// Java schedules it on its own clock (00:00 here, not 06:30).
    BotReportPointsReset,
    /// `Siege.ScheduleEndSiegeTask`: a castle siege's timed window elapsed —
    /// auto-end the siege.
    SiegeEnd {
        castle_id: i32,
    },
    /// A castle's scheduled weekly siege start (`SiegeSchedule.xml`) — begins
    /// the siege and re-arms next week (G24 slice 1).
    SiegeStart {
        castle_id: i32,
        /// The chain's generation: `startAutoTask` cancels the previous
        /// chain, so a hop of an older one fires as a no-op.
        seq: u64,
    },
    /// `Siege._scheduledSiegeInfoTask`: an hour before the siege, every
    /// player gets the castle's HUD info. `seq` is the arming generation.
    SiegeInfo {
        castle_id: i32,
        seq: u64,
    },
    /// `RequestRestartPoint.DeathTask`: a siege attacker's restart after
    /// Siege.ini's `AttackerRespawn`.
    AttackerRespawn {
        object_id: i32,
        point_type: i32,
        res_item_id: i32,
    },
    /// The castle-manor daily mode change (`CastleManorManager.changeMode`):
    /// advances APPROVED → MAINTENANCE → MODIFIABLE → APPROVED on the wall
    /// clock, rolls the production/procure period, and re-arms the next change.
    ManorModeChange,
    /// `CastleManorManager`'s autosave (`ThreadPool.scheduleAtFixedRate(this::
    /// storeMe, rate, rate)`), armed only when `AltManorSaveAllActions` is off
    /// — with it on, every action writes and the timer is never scheduled.
    ManorAutosave,
    /// `InventoryEnableTask` — 1500 ms after a shop/warehouse/wear window
    /// opened, inventory refreshes are answered again.
    InventoryEnable {
        object_id: i32,
    },
    /// `SitDownTask` — 2.5 s after sitting, the animation is over and actions
    /// unblock (Java `setBlockActions(false)`).
    SitDownFinish {
        object_id: i32,
    },
    /// `StandUpTask` — 2.5 s after the stand-up broadcast, the character is
    /// really on their feet (`setSitting(false)`).
    StandUpFinish {
        object_id: i32,
    },
    /// A cursed weapon's expiry — the wielder's duration ran out, or a
    /// monster-dropped weapon lay un-grabbed past its disappear deadline
    /// (G28). Keyed by item id; a stale timer no-ops via the `end_time`
    /// guard.
    CursedWeaponExpiry {
        item_id: i32,
    },
    /// A mail message reached its expiration (Java `MessageDeletionTaskManager`,
    /// G30): return any attachments to the sender's warehouse and drop the
    /// message. Keyed by message id; a stale timer no-ops because the message
    /// is gone or its expiration moved.
    MailExpire {
        message_id: i32,
    },
    /// A cron schedule slot fired (Java's `Schedule<n>` event timer): start the
    /// event and re-arm the slot for its next occurrence. The pattern rides the
    /// task so the re-arm needs no registry lookup.
    /// A `custom/events` script's own timer
    /// ([`crate::game_loop::events::schedule_timer`]); `seq` is the token the
    /// event keeps, so a stopped event's timer no-ops.
    EventTimer {
        event: &'static str,
        timer: &'static str,
        seq: u64,
    },
    /// An event timer bound to a player (`startQuestTimer(name, delay, null,
    /// player)`), dispatched like [`Self::EventTimer`].
    EventPlayerTimer {
        event: &'static str,
        timer: &'static str,
        player: i32,
        seq: u64,
    },
    EventSchedule {
        /// The event script's name.
        event: String,
        index: usize,
        pattern: String,
    },
    /// The Monster Race's 1-second cycle beat (Java `MonsterRace.Announcement`
    /// at fixed 1 s rate, G26.5): advance the countdown timeline. Re-arms itself.
    MonsterRaceTick,
    /// An item auction's next state transition (Java `ItemAuctionInstance
    /// .ScheduleAuctionTask`, G30.5): CREATED→STARTED at its start time, then
    /// STARTED→FINISHED at its (possibly extended) end time. Keyed by auction id.
    ItemAuctionState {
        auction_id: i32,
    },
    /// `WorldExchangeManager.checkBidStatus` at its `BidItemsIntervalStatusCheck`
    /// fixed rate: expire the listings past their end time. Re-arms itself.
    WorldExchangeCheck,
    /// A timed punishment's expiry (Java `PunishmentTask` scheduling itself at
    /// `expirationTime`, G31): drop the punishment and run its release effect
    /// (jail-out teleport). Keyed by the `punishments.id`; a stale timer (the
    /// row already removed by `//unjail`) no-ops.
    PunishmentExpire {
        punishment_id: i32,
    },
    /// One pass of the `AltGameCreation` staged craft (Java
    /// `RecipeItemMaker.run` re-scheduling itself): grab materials, animate,
    /// re-arm — or glide into `CraftFinish`.
    CraftPass {
        crafter_oid: i32,
    },
    /// The staged craft's settle after the last gauge (Java's post-sleep
    /// `finishCrafting`).
    CraftFinish {
        crafter_oid: i32,
    },
    /// A castle function's renewal moment (Java `CastleFunction.FunctionTask`):
    /// charge the owning clan's warehouse and extend, or drop the function.
    /// `charge_warehouse` is Java's `_cwh` — false only for the run scheduled
    /// right after a purchase (the buyer already paid from their inventory).
    CastleFunctionRenew {
        castle_id: i32,
        func_type: i32,
        charge_warehouse: bool,
    },
    /// Java `CreatureSeeTaskManager`'s 1-second beat (G22): every registered
    /// NPC scans for creatures entering its sight and fires `onCreatureSee`
    /// once per newcomer. Re-arms itself; armed once at boot.
    CreatureSeeSweep,
    /// `Util.handleIllegalPlayerAction`'s 5-second `IllegalPlayerActionTask`
    /// (G35): write the never-dropped audit record and apply the configured
    /// punishment (GM broadcast / kick / kick+ban / jail).
    IllegalActionPunish {
        object_id: i32,
        message: String,
        punishment: crate::model::punishment::IllegalActionPunishment,
    },
    /// `EnterWorld`'s attendance notice, `AttendanceRewardDelay` minutes
    /// after a login whose reward was available: the day's reward is ready.
    /// Fires only for the login that armed it (`login_tick`).
    AttendanceNotify {
        object_id: i32,
        login_tick: u64,
        day: i32,
    },
    /// `CaptchaRequest`'s timeout, `ValidationTime` minutes after it was
    /// made: the unanswered captcha's penalty. Fires only for the request
    /// that armed it (`token`).
    CaptchaTimeout {
        object_id: i32,
        token: u64,
    },
    /// `.gotolove`'s `EscapeFinalizer`, `WeddingTeleportDuration` seconds on:
    /// to where the partner stood. Fires only for the command that armed it
    /// (`token`).
    WeddingTeleport {
        object_id: i32,
        token: u64,
        to: (i32, i32, i32),
    },
    /// A fake player's `scheduleDeny`, 10 s after the request; clears the
    /// `blockRequest` armed with `seq`.
    FakePlayerDeny {
        object_id: i32,
        seq: u64,
        request: crate::model::components::social::FakePlayerRequest,
    },
    /// A `PvpFlaggingStopTask` quest timer on a fake player.
    FakePlayerFlag {
        npc_oid: i32,
        event: crate::model::components::combat::FakePlayerFlagEvent,
        seq: u64,
    },
    /// `FakePlayerChatManager.manageChat`'s delayed answer to a whisper.
    FakePlayerChat {
        player_oid: i32,
        fpc_name: String,
        message: String,
    },
    /// `CancelReturn`'s delayed give-back in the three dispel effects: what
    /// the cancel took, as `(skill_id, skill_level, abnormal_time,
    /// expires_at_tick)`, so the time left is read when it runs, as Java's
    /// `BuffInfo.getTime()` is.
    CancelReturn {
        object_id: i32,
        buffs: Vec<(i32, i32, i32, u64)>,
    },
}

struct Entry {
    fire_at: u64,
    seq: u64,
    task: ScheduledTask,
}

// Min-heap on `fire_at`, FIFO within the same tick via `seq`. `BinaryHeap` is a
// max-heap, so all comparisons are reversed.
impl PartialEq for Entry {
    fn eq(&self, other: &Self) -> bool {
        self.fire_at == other.fire_at && self.seq == other.seq
    }
}
impl Eq for Entry {}
impl Ord for Entry {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .fire_at
            .cmp(&self.fire_at)
            .then_with(|| other.seq.cmp(&self.seq))
    }
}
impl PartialOrd for Entry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Default)]
pub struct Scheduler {
    heap: BinaryHeap<Entry>,
    next_seq: u64,
}

impl Scheduler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Java: `ThreadPool.schedule(task, delayMs)`. `fire_at` is an absolute tick.
    pub fn schedule(&mut self, fire_at: u64, task: ScheduledTask) {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.heap.push(Entry { fire_at, seq, task });
    }

    /// Java `ScheduledFuture.cancel(false)`: drop every queued copy of `task`.
    pub fn cancel(&mut self, task: &ScheduledTask) {
        self.heap.retain(|e| e.task != *task);
    }

    /// Pop every task due at or before `now`, in (fire_at, insertion) order.
    /// The caller runs each against `&mut World`.
    pub fn drain_due(&mut self, now: u64) -> Vec<ScheduledTask> {
        let mut due = Vec::new();
        while let Some(entry) = self.heap.peek() {
            if entry.fire_at > now {
                break;
            }
            due.push(self.heap.pop().unwrap().task);
        }
        due
    }

    /// Ticks that currently have work queued — a test hook for asserting a
    /// scheduled sequence's *shape* rather than its individual entries.
    #[cfg(test)]
    pub fn pending_ticks_for_test(&self) -> Vec<u64> {
        self.heap.iter().map(|e| e.fire_at).collect()
    }

    /// The task variants currently queued — a test hook for asserting *which*
    /// tasks are pending (not just how many), e.g. counting `SiegeStart`s.
    #[cfg(test)]
    pub fn pending_tasks_for_test(&self) -> Vec<ScheduledTask> {
        self.heap.iter().map(|e| e.task.clone()).collect()
    }

    /// Both together, for a test that needs to find *when* a particular task
    /// is due (e.g. the raid respawn window a config multiplier scaled).
    #[cfg(test)]
    pub fn pending_for_test(&self) -> Vec<(u64, ScheduledTask)> {
        self.heap
            .iter()
            .map(|e| (e.fire_at, e.task.clone()))
            .collect()
    }

    pub fn len(&self) -> usize {
        self.heap.len()
    }

    pub fn is_empty(&self) -> bool {
        self.heap.is_empty()
    }
}

#[cfg(test)]
mod millis_tests {
    use super::ms_to_ticks;

    /// Rounding is **up**, so a delay never fires early.
    #[test]
    fn a_partial_tick_rounds_up() {
        assert_eq!(ms_to_ticks(0), 0);
        assert_eq!(ms_to_ticks(1), 1);
        assert_eq!(ms_to_ticks(100), 1);
        assert_eq!(ms_to_ticks(101), 2);
        assert_eq!(ms_to_ticks(3_000), 30);
    }

    /// Negative means "already due" — it must clamp, not wrap into a delay of
    /// 184 million years, which is what `as u64` on the raw value would give.
    #[test]
    fn a_negative_delay_is_due_now() {
        assert_eq!(ms_to_ticks(-1), 0);
        assert_eq!(ms_to_ticks(i32::MIN), 0);
        assert_eq!(ms_to_ticks(i64::MIN), 0);
    }

    /// Every width a caller holds a duration in, without a cast at the call
    /// site — the casts are what this replaced.
    #[test]
    fn it_takes_a_duration_in_any_integer_width() {
        assert_eq!(ms_to_ticks(250i32), 3);
        assert_eq!(ms_to_ticks(250i64), 3);
        assert_eq!(ms_to_ticks(250isize), 3);
        assert_eq!(ms_to_ticks(250u32), 3);
        assert_eq!(ms_to_ticks(250u64), 3);
        assert_eq!(ms_to_ticks(250usize), 3);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fires_in_tick_then_insertion_order() {
        let mut s = Scheduler::new();
        s.schedule(5, ScheduledTask::Noop { object_id: 2 });
        s.schedule(3, ScheduledTask::Noop { object_id: 1 });
        s.schedule(5, ScheduledTask::Noop { object_id: 3 });

        assert!(s.drain_due(2).is_empty());
        assert_eq!(s.drain_due(3), vec![ScheduledTask::Noop { object_id: 1 }]);
        assert_eq!(
            s.drain_due(10),
            vec![
                ScheduledTask::Noop { object_id: 2 },
                ScheduledTask::Noop { object_id: 3 }
            ]
        );
        assert!(s.is_empty());
    }
}
