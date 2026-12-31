use super::rows::{
    BirthdayDay, FortRow, GroundItemRow, HeroRow, MailRow, ManorRow, OlympiadNobleRow,
};
use super::save::{NewCharacter, PlayerSaveData};
use data::model::char_data::ItemRow;
use data::model::manor::{CropProcure, SeedProduction};

pub enum DbCommand {
    LoadCharacters {
        client_id: u32,
        account: String,
    },
    /// Read when this command's turn comes, so after every save already queued.
    /// The answer repeats `request`.
    LoadSelectedCharacter {
        client_id: u32,
        request: u32,
        char_id: i32,
    },
    LoadSecondaryAuth {
        client_id: u32,
        account: String,
    },
    CreateCharacter {
        client_id: u32,
        data: NewCharacter,
    },
    /// Refused on race or class, but the account count and name checks answer
    /// first; only then `CREATION_FAILED`.
    RefuseCharacterCreate {
        client_id: u32,
        account: String,
        name: String,
    },
    MarkDelete {
        client_id: u32,
        account: String,
        char_id: i32,
        delete_time: i64,
    },
    RestoreCharacter {
        client_id: u32,
        account: String,
        char_id: i32,
    },
    DeleteCharacter {
        char_id: i32,
    },
    StorePet {
        owner_id: i32,
        row: data::model::rows::PetRow,
    },
    CheckPetName {
        client_id: u32,
        name: String,
        pet_item_id: i32,
    },
    DeletePetRow {
        collar_object_id: i32,
    },
    StoreGrandBoss {
        boss: data::model::grand_boss::GrandBoss,
    },
    CountCharacters {
        account: String,
    },
    CheckNameCreatable {
        client_id: u32,
        name: String,
    },
    /// The sender must filter out cursed weapons: they have their own rows and
    /// would be saved twice.
    StoreGroundItems {
        items: Vec<GroundItemRow>,
    },
    ClearGroundItems,
    DeleteGroundItem {
        object_id: i32,
    },
    DeleteQuestRows {
        char_id: i32,
        quest_names: Vec<String>,
    },
    /// The memory-first model's only full character write; it runs ahead of any
    /// later `LoadCharacters` on this channel.
    StorePlayer {
        /// Boxed: the largest variant sets the size of every queued command.
        save: Box<PlayerSaveData>,
    },
    /// [`StorePlayer`](Self::StorePlayer) for players who passed items between
    /// them: one transaction, so a crash cannot leave an item with both.
    StorePlayers {
        saves: Vec<PlayerSaveData>,
    },
    ReserveIds {
        count: i64,
    },
    InsertFriendPair {
        a: i32,
        b: i32,
    },
    DeleteFriendPair {
        a: i32,
        b: i32,
    },
    InsertBlock {
        owner: i32,
        target: i32,
    },
    InsertMentee {
        char_id: i32,
        mentor_id: i32,
    },
    InsertCommissionItem {
        row: crate::CommissionItemRow,
    },
    /// Also deletes the `COMMISSION` item row: the item is in an inventory or
    /// mail now, whose own store writes it.
    DeleteCommissionItem {
        commission_id: i64,
        object_id: i32,
    },
    DeleteMentee {
        mentor_id: i32,
        char_id: i32,
    },
    /// Relation-scoped, so it never removes a friendship row.
    DeleteBlock {
        owner: i32,
        target: i32,
    },
    InsertClan {
        clan_id: i32,
        name: String,
        leader_id: i32,
    },
    /// `StorePlayer` does not write these columns.
    UpdateCharClan {
        char_id: i32,
        clan_id: i32,
        clan_privs: i32,
    },
    StoreCursedWeapon {
        item_id: i32,
        char_id: i32,
        reputation: i32,
        pk_kills: i32,
        nb_kills: i32,
        end_time: i64,
    },
    StoreNpcRespawn {
        npc_id: i32,
        x: i32,
        y: i32,
        z: i32,
        heading: i32,
        respawn_time: i64,
        cur_hp: f64,
        cur_mp: f64,
    },
    SaveClanNotice {
        clan_id: i32,
        enabled: bool,
        notice: String,
    },
    WipeSubclassSlot {
        char_id: i32,
        class_index: i32,
        old_class_id: i32,
    },
    DeleteSkillSave {
        char_id: i32,
        class_index: i32,
    },
    StoreSubClass {
        char_id: i32,
        class_id: i32,
        class_index: i32,
        level: i32,
        exp: i64,
        sp: i64,
        vitality_points: i32,
        dual: bool,
    },
    /// A row already there is kept.
    InsertInstanceTime {
        char_id: i32,
        instance_id: i32,
        time: i64,
    },
    DeleteInstanceTime {
        char_id: i32,
        instance_id: i32,
    },
    DeleteNpcRespawn {
        npc_id: i32,
    },
    RemoveCursedWeapon {
        item_id: i32,
    },
    /// `skill_ids` are deleted too, because the curse's skills can be in the
    /// saved skill book.
    RestoreOfflineCursedOwner {
        char_id: i32,
        item_id: i32,
        reputation: i32,
        pk_kills: i32,
        skill_ids: Vec<i32>,
    },
    ControlCursedWeaponHolder {
        item_id: i32,
        reputation: i32,
        pk_kills: i32,
        skill_ids: Vec<i32>,
    },
    UpdateOnlineStatus {
        char_id: i32,
        online: i32,
    },
    UpdateCastleSide {
        castle_id: i32,
        side: String,
    },
    UpdateCastleShowNpcCrest {
        castle_id: i32,
        show: bool,
    },
    UpdateClanLeader {
        clan_id: i32,
        leader_id: i32,
    },
    UpdateClanCastle {
        clan_id: i32,
        castle_id: i32,
    },
    UpdateClanBloodAlliance {
        clan_id: i32,
        count: i32,
    },
    UpdateCastleTicketCount {
        castle_id: i32,
        count: i32,
    },
    SaveBuyListStock {
        list_id: i32,
        item_id: i32,
        count: i64,
        next_restock_time: i64,
    },
    AddHiredSiegeGuard {
        castle_id: i32,
        npc_id: i32,
        x: i32,
        y: i32,
        z: i32,
        heading: i32,
    },
    RemoveHiredSiegeGuard {
        npc_id: i32,
        x: i32,
        y: i32,
        z: i32,
    },
    ClearHiredSiegeGuards {
        castle_id: i32,
    },
    LoadFreightPreview {
        client_id: u32,
        char_id: i32,
    },
    AddFreightItems {
        owner_id: i32,
        items: Vec<ItemRow>,
        stackable: Vec<i32>,
        max_slots: i32,
        sender_id: i32,
        fee: i64,
    },
    StoreOfflineTrader {
        char_id: i32,
        time: i64,
        store_type: i32,
        title: String,
        /// `(item, count, price)`: `item` is the object id for a sell store,
        /// the item id for a buy store and the recipe id for a manufacture
        /// store.
        items: Vec<(i32, i64, i64)>,
    },
    ClearOfflineTrader {
        char_id: i32,
    },
    StoreManor {
        castle_id: i32,
        production: Vec<ManorRow<SeedProduction>>,
        procure: Vec<ManorRow<CropProcure>>,
    },
    UpdateCastleTreasury {
        castle_id: i32,
        treasury: i64,
    },
    UpdateCastleSiegeTime {
        castle_id: i32,
        siege_date: i64,
        time_registration_over: bool,
        /// `None` leaves the stored value alone.
        siege_time_registration_end: Option<i64>,
    },
    SaveAirShip {
        owner_id: i32,
        fuel: i32,
    },
    SaveGlobalVariable {
        var: String,
        value: String,
    },
    SaveAnnouncement {
        id: i32,
        kind: i32,
        initial: i64,
        delay: i64,
        repeat: i32,
        author: String,
        content: String,
    },
    DeleteAnnouncement {
        id: i32,
    },
    DeleteGlobalVariable {
        var: String,
    },
    SaveSiegeClan {
        castle_id: i32,
        clan_id: i32,
        kind: i32,
    },
    RemoveSiegeClan {
        castle_id: i32,
        clan_id: i32,
    },
    /// Every row of the castle, and for an owned castle every row of the owning
    /// clan at any castle.
    ClearSiegeClans {
        castle_id: i32,
        /// 0 for an NPC castle.
        owner_clan_id: i32,
    },
    SaveFort(FortRow),
    SaveFortFunction {
        fort_id: i32,
        func_type: i32,
        func: data::model::castle::CastleFunc,
    },
    DeleteFortFunction {
        fort_id: i32,
        func_type: i32,
    },
    SaveCastleFunction {
        castle_id: i32,
        func_type: i32,
        func: data::model::castle::CastleFunc,
    },
    DeleteCastleFunction {
        castle_id: i32,
        func_type: i32,
    },
    SaveFortSiegeClan {
        fort_id: i32,
        clan_id: i32,
    },
    RemoveFortSiegeClan {
        fort_id: i32,
        clan_id: i32,
    },
    UpdateClanBloodOath {
        clan_id: i32,
        count: i32,
    },
    SaveClanHallBid {
        hall_id: i32,
        clan_id: i32,
        bid: i64,
        bid_time: i64,
    },
    RemoveClanHallBid {
        hall_id: i32,
        clan_id: i32,
    },
    ClearClanHallBids {
        hall_id: i32,
    },
    SaveClanHall {
        id: i32,
        owner_id: i32,
        paid_until: i64,
    },
    SaveResidenceFunction {
        residence_id: i32,
        func_id: i32,
        level: i32,
        expiration: i64,
    },
    RemoveResidenceFunction {
        residence_id: i32,
        func_id: i32,
    },
    SaveOlympiad {
        current_cycle: i32,
        period: i32,
        olympiad_end: i64,
        validation_end: i64,
        next_weekly_change: i64,
        nobles: Vec<OlympiadNobleRow>,
    },
    /// Must be sent before the new round's first `SaveOlympiad`, or the old
    /// nobles come back at the next boot.
    DeleteOlympiadNobles,
    /// Characters with an access level above 0 keep theirs.
    DeleteHeroItems {
        item_ids: Vec<i32>,
    },
    SaveHeroes {
        heroes: Vec<HeroRow>,
    },
    ClaimHero {
        char_id: i32,
    },
    UpdateHeroMessage {
        char_id: i32,
        message: String,
    },
    /// Must stay behind `SaveOlympiad` on this channel: it copies the rows that
    /// save wrote.
    SnapshotOlympiadEom,
    SaveHeroDiary {
        char_id: i32,
        time: i64,
        action: i32,
        param: i32,
    },
    SaveUndergroundColiseum {
        arena_id: i32,
        leader: String,
        wins: i32,
    },
    /// `winner` is 1 or 2, or 0 for a draw; `start` and `time` are
    /// milliseconds.
    SaveOlympiadFight {
        char_ids: [i32; 2],
        classes: [i32; 2],
        winner: i32,
        start: i64,
        time: i64,
        classed: bool,
    },
    LoadHeroFights {
        char_ids: Vec<i32>,
    },
    UpdateClanLevel {
        clan_id: i32,
        level: i32,
    },
    SaveClanSkill {
        clan_id: i32,
        skill_id: i32,
        skill_level: i32,
        skill_name: String,
    },
    DeleteClanSkill {
        clan_id: i32,
        skill_id: i32,
    },
    SaveClanVariable {
        clan_id: i32,
        var: String,
        val: String,
    },
    DeleteClanVariable {
        clan_id: i32,
        var: String,
    },
    UpdateClanReputation {
        clan_id: i32,
        reputation: i32,
    },
    UpdateClanPenalties {
        clan_id: i32,
        char_penalty_expiry_time: i64,
        dissolving_expiry_time: i64,
    },
    RemoveClanMember {
        char_id: i32,
        clan_join_expiry: i64,
        clan_create_expiry: i64,
    },
    UpdateCharClanJoinExpiry {
        char_id: i32,
        expiry: i64,
    },
    UpdateCharClanCreateExpiry {
        char_id: i32,
        expiry: i64,
    },
    SaveClanRankPrivs {
        clan_id: i32,
        rank: i32,
        privs: i32,
    },
    UpdateCharPowerGrade {
        char_id: i32,
        power_grade: i32,
    },
    UpdateClanNewLeader {
        clan_id: i32,
        new_leader_id: i32,
    },
    UpsertPledgeApplicant {
        player_id: i32,
        clan_id: i32,
        karma: i32,
        message: String,
    },
    DeletePledgeApplicant {
        player_id: i32,
        clan_id: i32,
    },
    InsertPledgeWaiting {
        player_id: i32,
        karma: i32,
    },
    DeletePledgeWaiting {
        player_id: i32,
    },
    InsertPledgeRecruit {
        clan_id: i32,
        karma: i32,
        information: String,
        detailed_information: String,
        application_type: i32,
        recruit_type: i32,
    },
    UpdatePledgeRecruit {
        clan_id: i32,
        karma: i32,
        information: String,
        detailed_information: String,
        application_type: i32,
        recruit_type: i32,
    },
    DeletePledgeRecruit {
        clan_id: i32,
    },
    InsertCrest {
        id: i32,
        data: Vec<u8>,
        kind: i32,
    },
    /// Not sent for the most recently allocated id, so that id is never reused.
    DeleteCrest {
        id: i32,
    },
    UpdateClanCrest {
        clan_id: i32,
        crest_id: i32,
    },
    UpdateClanCrestLarge {
        clan_id: i32,
        crest_large_id: i32,
    },
    UpdateClanAllyCrestSelf {
        clan_id: i32,
        ally_crest_id: i32,
    },
    UpdateAllyCrestForAlliance {
        ally_id: i32,
        ally_crest_id: i32,
    },
    UpdateClanAlly {
        clan_id: i32,
        ally_id: i32,
        ally_name: String,
        penalty_expiry: i64,
        penalty_type: i32,
    },
    InsertSubPledge {
        clan_id: i32,
        pledge_type: i32,
        name: String,
        leader_id: i32,
    },
    UpdateSubPledge {
        clan_id: i32,
        pledge_type: i32,
        name: String,
        leader_id: i32,
    },
    UpdateCharPledgeType {
        char_id: i32,
        pledge_type: i32,
    },
    /// Written at once: academy membership depends on it, so it cannot wait for
    /// the periodic autosave.
    UpdateCharAcademyLevel {
        char_id: i32,
        lvl_joined_academy: i32,
    },
    /// Written even for an online member, since both columns must match.
    UpdateCharApprenticeSponsor {
        char_id: i32,
        apprentice: i32,
        sponsor: i32,
    },
    SaveClanWar {
        attacker: i32,
        attacked: i32,
        attacker_kills: i32,
        attacked_kills: i32,
        winner: i32,
        start_time: i64,
        end_time: i64,
        state: i32,
    },
    DeleteClanWar {
        clan1: i32,
        clan2: i32,
    },
    /// Resets online and offline members (the autosave never writes clan
    /// columns); `leader_id` also gets the recreate cooldown `leader_expiry`.
    DestroyClan {
        clan_id: i32,
        leader_id: i32,
        leader_expiry: i64,
    },
    StoreClanWarehouse {
        clan_id: i32,
        items: Vec<ItemRow>,
    },
    /// Written at once: the autosave does not carry the access level.
    SetAccessLevel {
        char_id: i32,
        level: i32,
    },
    DeleteItemsByItemId {
        item_id: i32,
    },
    DeleteOwnerItemsByItemId {
        owner_id: i32,
        item_id: i32,
    },
    StoreAccountVar {
        account_name: String,
        var: String,
        value: String,
    },
    StoreCharVar {
        char_id: i32,
        var: String,
        value: String,
    },
    StoreDailyMission {
        char_id: i32,
        reward_id: i32,
        status: i32,
        progress: i32,
        last_completed: i64,
    },
    DeleteCharVar {
        char_id: i32,
        var: String,
    },
    DeleteCharVarForAll {
        var: String,
    },
    DeleteAccountVar {
        account_name: String,
        var: String,
    },
    DeleteAccountVarForAll {
        var: String,
    },
    UpdateFriendMemo {
        char_id: i32,
        friend_id: i32,
        memo: String,
    },
    UpdatePremiumItem {
        char_id: i32,
        item_num: i32,
        count: i64,
    },
    DeletePremiumItem {
        char_id: i32,
        item_num: i32,
    },
    InsertPartyMatchingHistory {
        title: String,
        leader: String,
    },
    StoreContact {
        char_id: i32,
        contact_id: i32,
    },
    DeleteContact {
        char_id: i32,
        contact_id: i32,
    },
    LoadCharDetail {
        client_id: u32,
        name: String,
        char_id: i32,
    },
    StorePremium {
        account_name: String,
        enddate: i64,
    },
    DeletePremium {
        account_name: String,
    },
    StoreMail {
        message: MailRow,
    },
    UpdateMailFlags {
        message_id: i32,
        unread: bool,
        has_attachments: bool,
        deleted_by_sender: bool,
        deleted_by_receiver: bool,
    },
    DeleteMail {
        message_id: i32,
    },
    /// Additive: other rows are untouched. Send only through `items::delivery`,
    /// which covers a character being read or entering, whose next save would
    /// drop these rows.
    StoreOfflineItems {
        owner_id: i32,
        loc: &'static str,
        items: Vec<ItemRow>,
    },
    StoreMailItems {
        message_id: i32,
        owner_id: i32,
        items: Vec<ItemRow>,
    },
    LoadCustomMail,
    LoadBirthdays {
        days: Vec<BirthdayDay>,
    },
    DeleteCustomMail {
        date: String,
        receiver: i32,
    },
    SaveMdtHistory {
        race_id: i32,
        first: i32,
        second: i32,
        odd_rate: f64,
    },
    SaveMdtBet {
        lane: i32,
        bet: i64,
    },
    ClearMdtBets,
    StoreItemAuction {
        auction_id: i32,
        instance_id: i32,
        auction_item_id: i32,
        starting_time: i64,
        ending_time: i64,
        state_id: i8,
    },
    StoreItemAuctionBid {
        auction_id: i32,
        player_obj_id: i32,
        bid: i64,
    },
    DeleteItemAuctionBid {
        auction_id: i32,
        player_obj_id: i32,
    },
    DeleteItemAuction {
        auction_id: i32,
    },
    StoreBotReports {
        rows: Vec<(i32, i32, i64)>,
    },
    StorePunishment {
        id: i32,
        key: String,
        affect: String,
        ptype: String,
        expiration: i64,
        reason: String,
        punished_by: String,
    },
    ExpirePunishment {
        id: i32,
        at: i64,
    },
    /// `expires_at` is epoch ms, 0 = permanent.
    BanIp {
        ip: String,
        expires_at: i64,
        reason: String,
    },
    /// `rate` is 0 to 4.
    StorePetitionFeedback {
        char_name: String,
        gm_name: String,
        rate: i32,
        message: String,
        date: i64,
    },
    StoreBufferScheme {
        object_id: i32,
        scheme_name: String,
        skills: String,
    },
    DeleteBufferScheme {
        object_id: i32,
        scheme_name: String,
    },
    StoreFavorite {
        fav_id: i32,
        player_id: i32,
        title: String,
        bypass: String,
        add_date: String,
    },
    DeleteFavorite {
        player_id: i32,
        fav_id: i32,
    },
    ResetRecommends,
    ResetWorldChatPoints,
    DeleteCharacterVariableEverywhere {
        var: String,
    },
    ResetDailySkillReuse {
        skill_ids: Vec<i32>,
    },
    ResetDailyItemReuse {
        item_ids: Vec<i32>,
    },
    ResetVitality {
        weekly: bool,
    },
    RepairCharacter {
        char_name: String,
    },
    MoveOfflineCharacter {
        client_id: u32,
        char_name: String,
        x: i32,
        y: i32,
        z: i32,
    },
    Shutdown,
}
