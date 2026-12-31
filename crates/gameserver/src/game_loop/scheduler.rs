//! One-shot timers keyed by the tick they fire on. Tasks capture object ids,
//! never references: one whose target is gone does nothing.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// The first beat of a fixed-rate sweep (ticks from boot) strictly after `due`:
/// a manager that checks its deadline at each beat acts then, not on the
/// deadline itself.
pub(crate) fn next_sweep_tick(due: u64, first: u64, period: u64) -> u64 {
    if due < first {
        return first;
    }
    first + ((due - first) / period + 1) * period
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScheduledTask {
    Noop {
        object_id: i32,
    },
    ArrivedRevalidate {
        object_id: i32,
    },
    NpcMoveFinished {
        object_id: i32,
    },
    AbilityLearnDone {
        object_id: i32,
        reset: bool,
    },
    ClassChange {
        object_id: i32,
        index: i32,
    },
    MaxVitalHeal {
        object_id: i32,
        skill_id: i32,
        skill_level: i32,
        sub_level: i32,
    },
    /// `deadline` is the countdown's own, so a beat of a replaced countdown
    /// does nothing.
    ServerShutdownTick {
        deadline: u64,
    },
    /// `per_tick_bits` is an `f64`'s bits.
    MpReward {
        object_id: i32,
        ticks_left: i32,
        per_tick_bits: u64,
    },
    /// `slot` is 1-4; the dye comes off only if its `HennaDuration<slot>` is
    /// still `expiry_ms`.
    HennaExpire {
        object_id: i32,
        slot: usize,
        dye_id: i32,
        expiry_ms: i64,
    },
    ServerRestartSchedule,
    DismountWaterUserInfo {
        object_id: i32,
    },
    EquipSlotResend {
        object_id: i32,
    },
    FakePlayerChat {
        object_id: i32,
        fpc_name: String,
        message: String,
    },
    FakePlayerDeny {
        object_id: i32,
        kind: crate::game_loop::npc::fake_player::DenyKind,
        name: String,
    },
    ClearBlink {
        object_id: i32,
    },
    /// Stale unless `due` is still the player's `no_landing_dismount_due`
    /// (leaving the zone clears it).
    NoLandingDismount {
        player_oid: i32,
        due: u64,
    },
    AttackerRespawn {
        client_id: u32,
        player_oid: i32,
        point_type: i32,
    },
    JailReturn {
        player_oid: i32,
    },
    WarnUserTakeBreak {
        player_oid: i32,
        since: u64,
    },
    DebugDoorTick {
        object_id: i32,
    },
    DebugGeoTick {
        object_id: i32,
    },
    DebugMoveTick {
        object_id: i32,
    },
    ServitorLifeTick {
        servitor_oid: i32,
    },
    ItemManaTick {
        player_object_id: i32,
        item_object_id: i32,
    },
    ItemLifeTimeCheck {
        player_object_id: i32,
    },
    CaptchaCountdown {
        player_object_id: i32,
        time: i32,
        seq: u64,
    },
    CaptchaTimeout {
        player_object_id: i32,
        seq: u64,
    },
    CaptchaJailWarning {
        player_object_id: i32,
    },
    GrandBossRespawn {
        boss_id: i32,
    },
    QueenAntHeal {
        queen_oid: i32,
    },
    QueenAntAction {
        queen_oid: i32,
    },
    QueenAntDistanceCheck {
        queen_oid: i32,
    },
    OrfenDistanceCheck {
        orfen_oid: i32,
    },
    BaiumSelectTarget,
    ValakasSkillTask {
        valakas_oid: i32,
    },
    BaiumCinematic {
        step: u8,
    },
    BaiumCheckAttack {
        baium_oid: i32,
    },
    BaiumClearZone,
    BaiumManageSkills {
        baium_oid: i32,
    },
    SailrenBeginFight,
    SailrenSpawn,
    SailrenAttackEnable {
        sailren_oid: i32,
    },
    SailrenTimeOut {
        seq: u32,
    },
    SailrenCheckAttack {
        seq: u32,
    },
    ValakasCinematic {
        valakas_oid: i32,
        step: u8,
    },
    ValakasBeginning,
    ValakasDeathCinematic {
        valakas_oid: i32,
        step: u8,
    },
    ValakasRegen {
        valakas_oid: i32,
    },
    ValakasRemovePlayers,
    AntharasMinionWave {
        antharas_oid: i32,
        armed: u64,
    },
    AntharasSpawn,
    AntharasCinematic {
        antharas_oid: i32,
        step: u8,
    },
    AntharasSocial {
        antharas_oid: i32,
    },
    AntharasClearZone,
    /// Armed by the first sale after a restock, not by each one.
    BuyListRestock {
        list_id: i32,
        item_id: i32,
    },
    RemoveWornPreview {
        player_oid: i32,
    },
    ClanHallAuctionEnd,
    ClanHallAuctionStart,
    ClanHallLeaseCheck {
        hall_id: i32,
    },
    ClanHallFunctionExpire {
        hall_id: i32,
        func_id: i32,
    },
    AntharasSetRegen {
        antharas_oid: i32,
    },
    AntharasCheckAttack {
        antharas_oid: i32,
    },
    AntharasManageSkill {
        antharas_oid: i32,
    },
    AntharasUsedFear {
        antharas_oid: i32,
    },
    AntharasFearMoveTimeover {
        antharas_oid: i32,
    },
    AntharasFearCooltime {
        antharas_oid: i32,
    },
    CoreMinionRespawn {
        npc_id: i32,
        x: i32,
        y: i32,
        z: i32,
    },
    CoreDespawnMinions,
    OrfenCheck {
        orfen_oid: i32,
    },
    OrfenGuardRespawn {
        x: i32,
        y: i32,
        z: i32,
    },
    OrfenDespawnGuards,
    GrandBossStore,
    LongTimeEventStart {
        idx: usize,
    },
    LongTimeEventEnd {
        idx: usize,
    },
    DespawnNpc {
        npc_oid: i32,
    },
    AirShipArrive {
        ship: i32,
        seq: u32,
    },
    AirShipZoneEdge {
        ship: i32,
        seq: u32,
    },
    AirShipDepart {
        dock: usize,
        seq: u32,
    },
    AirShipDockDecay {
        dock: usize,
    },
    AirShipCheck {
        ship: i32,
    },
    AirShipConsumeFuel {
        ship: i32,
    },
    AirShipEngine {
        ship: i32,
    },
    ShuttleEngine {
        shuttle: i32,
    },
    ShuttleStep {
        shuttle: i32,
    },
    BoatArrive {
        boat_object_id: i32,
    },
    BoatStep {
        boat_object_id: i32,
        leg: u16,
    },
    BoatDepart {
        boat_object_id: i32,
    },
    BoatDwellStage {
        boat_object_id: i32,
        stage: usize,
    },
    BoatVoyageShout {
        boat_object_id: i32,
        schedule: u16,
        shout: u16,
    },
    OlympiadCompStart,
    OlympiadCompEnd,
    OlympiadWeeklyChange,
    OlympiadGameManager,
    OlympiadGameTask {
        arena: usize,
    },
    OlympiadRegistrationEnd,
    OlympiadAnnounce,
    AutoAnnounce {
        id: i32,
        run: u32,
    },
    OlympiadEnd,
    OlympiadValidationEnd,
    /// Never cancelled: it re-reads the death state when it fires.
    InstanceEjectDead {
        player_object_id: i32,
    },
    InstanceEmptyCheck {
        instance_id: i32,
    },
    InstanceCleanUp {
        instance_id: i32,
        seq: u64,
    },
    InstanceDestroy {
        instance_id: i32,
        seq: u64,
    },
    InstanceNpcRespawn {
        instance_id: i32,
        group_idx: usize,
        npc_idx: usize,
        object_id: i32,
    },
    FrintezzaIntro {
        instance_id: i32,
        step: u8,
    },
    FrintezzaFight {
        instance_id: i32,
        step: u8,
    },
    FrintezzaSong {
        instance_id: i32,
    },
    FrintezzaDemons {
        instance_id: i32,
    },
    FrintezzaFinish {
        instance_id: i32,
        step: u8,
    },
    ScarletSkill {
        instance_id: i32,
    },
    FishingReel {
        player_object_id: i32,
        cast_seq: u64,
    },
    FishingCast {
        player_object_id: i32,
        cast_seq: u64,
    },
    FishingZonePoll {
        player_object_id: i32,
        poll_seq: u64,
    },
    CubicAction {
        owner_oid: i32,
        cubic_id: i32,
    },
    PetFeedTick {
        pet_oid: i32,
    },
    BabyPetHealTick {
        pet_oid: i32,
    },
    MountFeedTick {
        player_oid: i32,
        due: u64,
    },
    /// `cast_seq` must match the player's `CastState`, else the task is stale:
    /// this is how a cast is aborted.
    SkillLaunch {
        player_object_id: i32,
        cast_seq: u64,
    },
    SkillFinish {
        player_object_id: i32,
        cast_seq: u64,
    },
    CastTask {
        object_id: i32,
        skill_id: i32,
        skill_level: i32,
        skill_sub_level: i32,
        target_object_id: i32,
        ctrl: bool,
        shift: bool,
    },
    CastEnd {
        player_object_id: i32,
        cast_seq: u64,
    },
    ChannelingTick {
        player_object_id: i32,
        cast_seq: u64,
    },
    EffectPointCast {
        npc_oid: i32,
    },
    DoppelgangerTick {
        npc_oid: i32,
    },
    DecoyTick {
        npc_oid: i32,
    },
    BlockCheckerRound {
        arena: usize,
        game: u32,
        round: u8,
    },
    BlockCheckerEnd {
        arena: usize,
        game: u32,
    },
    KrateisClock {
        seq: u32,
        what: data::model::event::KrateisClock,
    },
    KrateisMatch {
        arena: usize,
        game: u32,
        step: data::model::event::KrateisStep,
    },
    ColiseumPeriod {
        open: bool,
    },
    ColiseumArena {
        arena: usize,
        seq: u32,
        step: data::model::event::ColiseumStep,
    },
    Ceremony(data::model::event::CeremonyStep),
    BlockCheckerGirlLeaves {
        npc_oid: i32,
    },
    BlockCheckerGirlRespawn {
        x: i32,
        y: i32,
        leaves_tick: u64,
    },
    TrapTick {
        npc_oid: i32,
    },
    TrapTrigger {
        npc_oid: i32,
    },
    TrapUnsummon {
        npc_oid: i32,
    },
    UpdateClanRanks,
    PetEvolveFinalizer {
        player_oid: i32,
    },
    EffectPointDespawn {
        npc_oid: i32,
    },
    FlyMoveStart {
        object_id: i32,
        zone: usize,
    },
    CallSkillCast {
        caster: i32,
        target: i32,
        skill_id: i32,
        skill_level: i32,
    },
    /// Keyed by skill and effector: two casters' copies of one skill run out
    /// separately.
    BuffExpire {
        player_object_id: i32,
        skill_id: i32,
        effector_oid: i32,
    },
    /// The 50 ms delay is required: after a model swap the client rebuilds the
    /// actor and drops a visual list that arrives in the same batch.
    RefreshVisuals {
        object_id: i32,
    },
    DamOverTimeTick {
        caster: i32,
        target: i32,
        skill_id: i32,
        skill_level: i32,
        chain: u64,
    },
    /// The hit was rolled at swing start and rides along.
    AttackHit {
        attacker: i32,
        target: i32,
        damage: i32,
        miss: bool,
        crit: bool,
        swing_seq: u64,
    },
    AttackFinish {
        object_id: i32,
        swing_seq: u64,
    },
    GetMomentumTick {
        target: i32,
        skill_id: i32,
        skill_level: i32,
        chain: u64,
    },
    ResetCharges {
        player_oid: i32,
        seq: u64,
    },
    ResetSouls {
        player_oid: i32,
        seq: u64,
    },
    NpcSuicide {
        npc_oid: i32,
    },
    SiegeFame {
        player_oid: i32,
        seq: u64,
    },
    NpcAttackReady {
        npc_oid: i32,
    },
    NpcDecay {
        npc_object_id: i32,
    },
    BossRespawn {
        spawn_ref: (usize, usize, usize),
    },
    MinionRespawn {
        master_object_id: i32,
        minion_object_id: i32,
    },
    GroundItemDecay {
        item_object_id: i32,
    },
    NpcRespawn {
        spawn_idx: usize,
        group_idx: usize,
        npc_idx: usize,
        epoch: u32,
        object_id: Option<i32>,
    },
    RuntimeSpawnRespawn {
        spawn: data::model::npc::RuntimeSpawn,
        object_id: i32,
    },
    ClanDissolve {
        clan_id: i32,
    },
    ClanWarTimeout {
        attacker: i32,
        attacked: i32,
    },
    ClanWarDelete {
        clan1: i32,
        clan2: i32,
    },
    RequestTimeout {
        object_id: i32,
        seq: u64,
    },
    PartyPositionBroadcast {
        party_id: u32,
        seq: u64,
    },
    DuelCountdown {
        duel_id: u32,
    },
    DuelTick {
        duel_id: u32,
    },
    DuelEnd {
        duel_id: u32,
    },
    PartyLootChangeTimeout {
        party_id: u32,
        seq: u64,
    },
    /// `npc`/`player` are 0 when the timer has none; `period` is a repeating
    /// timer's interval.
    QuestTimer {
        quest: &'static str,
        name: String,
        player: i32,
        npc: i32,
        seq: u64,
        period: Option<u64>,
    },
    WalkerStart {
        npc_oid: i32,
        route_idx: usize,
    },
    SummonAvoid {
        summon_oid: i32,
    },
    NpcFollow {
        npc_oid: i32,
        seq: u64,
    },
    ScriptTimer {
        script: &'static str,
        event: String,
        npc: i32,
        player: i32,
        seq: u64,
        period: Option<u64>,
    },
    AuthDeadline {
        client_id: u32,
    },
    MammonRespawn,
    ShortcutInit {
        player: i32,
    },
    SuppressedBuffsReturn {
        object_id: i32,
    },
    AlterSkillReset {
        player: i32,
    },
    CastleMassTeleport {
        npc_oid: i32,
    },
    GuardRandomWalk {
        npc_oid: i32,
    },
    SinEaterTalk {
        pet_oid: i32,
    },
    DayNightCheck {
        was_night: bool,
    },
    EilhalderDespawnRetry,
    FogRefresh,
    TamedBeastDuration {
        beast_oid: i32,
    },
    TamedBeastFollow {
        beast_oid: i32,
    },
    BroadcastCharInfo {
        object_id: i32,
    },
    SkillsReenable {
        object_id: i32,
    },
    SprigantTrap {
        npc_oid: i32,
    },
    TrexAttack {
        trex_oid: i32,
        player_oid: i32,
    },
    FsMysteriousChest {
        sepulcher: i32,
    },
    FsWaveCheck {
        sepulcher: i32,
    },
    FsOust {
        sepulcher: i32,
    },
    FsVictimFlee {
        npc_oid: i32,
    },
    FsRemovePetrify {
        npc_oid: i32,
    },
    DoorAutoClose {
        door_object_id: i32,
        seq: u64,
    },
    DoorTimerToggle {
        door_object_id: i32,
    },
    RecoGive {
        player_object_id: i32,
        seq: u64,
    },
    PcCafeReward {
        player_object_id: i32,
        seq: u64,
    },
    DisconnectedLogout {
        player_object_id: i32,
    },
    CommissionExpire {
        commission_id: i64,
    },
    MentorBuffsRemoval {
        mentor: i32,
        seq: u64,
    },
    DailyReset,
    DailyResetSave,
    BotReportPointsReset,
    PremiumExpire {
        object_id: i32,
        end: i64,
    },
    SiegeEnd {
        castle_id: i32,
        end_tick: u64,
    },
    SiegeGuardRespawn {
        castle_id: i32,
        epoch: u32,
        slot: usize,
        object_id: i32,
    },
    Fort {
        fort_id: i32,
        timer: crate::game_loop::fort::FortTimer,
    },
    SiegeStart {
        castle_id: i32,
        chain: u32,
    },
    ManorModeChange,
    ManorAutosave,
    InventoryEnable {
        object_id: i32,
    },
    SitDownFinish {
        object_id: i32,
    },
    StandUpFinish {
        object_id: i32,
    },
    CursedWeaponExpiry {
        item_id: i32,
    },
    MailExpire {
        message_id: i32,
    },
    TvtTeleportToArena,
    TvtStartFight,
    TvtEndFight,
    TvtResurrect {
        player: i32,
    },
    EventSchedule {
        index: usize,
        pattern: String,
    },
    TvtInactivity {
        player: i32,
        warning: bool,
        seq: u64,
    },
    TvtCountdown {
        seconds: i32,
        seq: u64,
    },
    TvtRegistrationWarn {
        minutes: i32,
        seq: u64,
    },
    TvtScoreBoard,
    TvtTeleportOut,
    MonsterRaceTick,
    ItemAuctionState {
        auction_id: i32,
    },
    PunishmentExpire {
        punishment_id: i32,
    },
    ChatBanVisual {
        object_id: i32,
    },
    JailTeleport {
        object_id: i32,
        into_jail: bool,
    },
    /// `charge_warehouse` is false only for the run armed right after a
    /// purchase (the buyer already paid). `due` is the end time when armed: a
    /// run left over from a replaced level finds another and does nothing, or
    /// the warehouse would be charged twice.
    CastleFunctionRenew {
        castle_id: i32,
        func_type: i32,
        charge_warehouse: bool,
        due: i64,
    },
    CreatureSeeSweep,
    IllegalActionPunish {
        object_id: i32,
        message: String,
        punishment: data::model::punishment::IllegalActionPunishment,
        /// Taken when the action was caught, as the offender may log out before
        /// this fires: name, account, whether a GM.
        offender: Box<(String, String, bool)>,
    },
    NpcTraceMarker {
        object_id: i32,
        x: i32,
        y: i32,
        z: i32,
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
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn schedule(&mut self, fire_at: u64, task: ScheduledTask) {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.heap.push(Entry { fire_at, seq, task });
    }

    /// A heap rebuild, O(n): for rare calls only.
    pub fn cancel_where(&mut self, pred: impl Fn(&ScheduledTask) -> bool) {
        self.heap.retain(|e| !pred(&e.task));
    }

    /// Returns the due tasks in (`fire_at`, insertion) order.
    pub fn drain_due(&mut self, now: u64) -> Vec<ScheduledTask> {
        let mut due = Vec::new();
        while self.heap.peek().is_some_and(|next| next.fire_at <= now)
            && let Some(entry) = self.heap.pop()
        {
            due.push(entry.task);
        }
        due
    }

    #[cfg(test)]
    #[must_use]
    pub fn pending_ticks_for_test(&self) -> Vec<u64> {
        self.heap.iter().map(|e| e.fire_at).collect()
    }

    #[cfg(test)]
    #[must_use]
    pub fn pending_tasks_for_test(&self) -> Vec<ScheduledTask> {
        self.heap.iter().map(|e| e.task.clone()).collect()
    }

    #[cfg(test)]
    #[must_use]
    pub fn pending_for_test(&self) -> Vec<(u64, ScheduledTask)> {
        self.heap
            .iter()
            .map(|e| (e.fire_at, e.task.clone()))
            .collect()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.heap.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.heap.is_empty()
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

        commons::assert_empty!(s.drain_due(2));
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
