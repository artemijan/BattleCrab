use super::super::NpcRespawnRow;
use super::super::OfflineTraderRow;
use super::CreateResult;
use super::rows::{
    AnnouncementRow, BirthdayMatch, ClanHallBidRow, ClanHallRow, CursedWeaponRow, CustomMailRow,
    GroundItemRow, HeroRow, ManorRow, OlympiadNobleRow, ResidenceFunctionRow, SiegeClanRow,
};
use data::model::char_data::CharData;
use data::model::char_data::ItemRow;
use data::model::manor::{CropProcure, SeedProduction};
use data::model::rows::OlympiadEomRow;

pub enum DbEvent {
    GlobalVariablesLoaded {
        entries: Vec<(String, String)>,
    },
    AnnouncementsLoaded {
        rows: Vec<AnnouncementRow>,
    },
    /// `(owner, fuel)`
    AirShipLicensesLoaded {
        entries: Vec<(i32, i32)>,
    },
    /// `(arena, leader, wins)`
    UndergroundColiseumLoaded {
        best_teams: Vec<(i32, String, i32)>,
    },
    GroundItemsLoaded {
        items: Vec<GroundItemRow>,
    },
    /// `send_list` pushes a fresh `CharSelectionInfo`; false after character
    /// creation, when the list is only cached.
    CharactersLoaded {
        client_id: u32,
        account: String,
        chars: Vec<CharData>,
        send_list: bool,
    },
    SelectedCharacterLoaded {
        client_id: u32,
        request: u32,
        chr: Option<Box<CharData>>,
    },
    CharacterCreated {
        client_id: u32,
        result: CreateResult,
    },
    CharCount {
        account: String,
        count: u8,
        del_times: Vec<i64>,
    },
    /// -1 = creatable, else a failure code.
    NameCreatable {
        client_id: u32,
        result: i32,
    },
    SecondaryAuthLoaded {
        client_id: u32,
        password: Option<String>,
        wrong_attempts: Option<String>,
    },
    PetNameChecked {
        client_id: u32,
        name: String,
        exists: bool,
    },
    FreightPreviewLoaded {
        client_id: u32,
        char_id: i32,
        item_ids: Vec<i32>,
    },
    FreightRefused {
        sender_id: i32,
        items: Vec<ItemRow>,
        fee: i64,
    },
    CharDetailLoaded {
        client_id: u32,
        name: String,
        detail: Option<crate::CharDetailRow>,
    },
    OfflineCharacterMoved {
        client_id: u32,
        char_name: String,
        x: i32,
        y: i32,
        z: i32,
        moved: bool,
    },
    /// `[start, end)`
    IdBlock {
        start: i64,
        end: i64,
    },
    ClansLoaded {
        clans: Vec<data::model::clan::Clan>,
        wars: Vec<data::model::clan::ClanWar>,
        crests: Vec<data::model::clan::Crest>,
        recruit_clans: Vec<data::model::clan_entry::PledgeRecruitInfo>,
        recruit_waiting: Vec<data::model::clan_entry::PledgeWaitingInfo>,
        recruit_applicants: Vec<data::model::clan_entry::PledgeApplicantInfo>,
        notices: Vec<(i32, bool, String)>,
    },
    NpcRespawnsLoaded {
        rows: Vec<NpcRespawnRow>,
    },
    /// `(charId, instanceId, time)`
    InstanceTimesLoaded {
        rows: Vec<(i32, i32, i64)>,
    },
    OfflineTradersLoaded {
        traders: Vec<OfflineTraderRow>,
    },
    /// `(account_name lowercase, enddate millis)`
    PremiumLoaded {
        entries: Vec<(String, i64)>,
    },
    CustomMailLoaded {
        rows: Vec<CustomMailRow>,
    },
    BirthdaysLoaded {
        rows: Vec<BirthdayMatch>,
    },
    MdtLoaded {
        history: Vec<data::model::monster_race::HistoryInfo>,
        bets: Vec<(i32, i64)>,
    },
    ItemAuctionsLoaded {
        next_auction_id: i32,
        auctions: Vec<data::model::item_auction::ItemAuction>,
    },
    MailLoaded {
        messages: Vec<data::model::mail::Message>,
        attachments: Vec<(i32, Vec<ItemRow>)>,
        /// `(lowercased name, char id, stored access level)`
        char_ids_by_name: Vec<(String, i32, i32)>,
        block_lists: Vec<(i32, rustc_hash::FxHashSet<i32>)>,
    },
    PunishmentsLoaded {
        next_id: i32,
        punishments: Vec<data::model::punishment::Punishment>,
    },
    /// `(bot_id, reporter_id, report_date)`
    BotReportsLoaded {
        rows: Vec<(i32, i32, i64)>,
    },
    /// Oldest first.
    PartyMatchingHistoryLoaded {
        rows: Vec<(String, String)>,
    },
    CommissionItemsLoaded {
        rows: Vec<crate::CommissionItemRow>,
    },
    /// `(mentor, mentee)` pairs, and `(charId, name, base_class, level)` for
    /// both sides.
    MenteesLoaded {
        pairs: Vec<(i32, i32)>,
        infos: Vec<(i32, String, i32, i32)>,
    },
    /// `(object_id, scheme_name, skill_ids)`
    BufferSchemesLoaded {
        entries: Vec<(i32, String, Vec<i32>)>,
    },
    /// `(player_id, fav_id, title, bypass, add_date)`, newest first.
    FavoritesLoaded {
        entries: Vec<(i32, i32, String, String, String)>,
    },
    GrandBossesLoaded {
        bosses: Vec<data::model::grand_boss::GrandBoss>,
    },
    CursedWeaponsLoaded {
        rows: Vec<CursedWeaponRow>,
    },
    CastlesLoaded {
        castles: Vec<data::model::castle::Castle>,
        /// `(castle, type, function)`
        functions: Vec<(i32, i32, data::model::castle::CastleFunc)>,
    },
    /// Sent after `CastlesLoaded`.
    SiegesLoaded {
        rows: Vec<SiegeClanRow>,
    },
    /// Sent after `ClansLoaded`, so a fortress answers to its owner from the
    /// start.
    FortsLoaded {
        forts: Vec<data::model::fort::Fort>,
        clans: Vec<(i32, i32)>,
    },
    ClanHallsLoaded {
        rows: Vec<ClanHallRow>,
    },
    ClanHallBiddersLoaded {
        rows: Vec<ClanHallBidRow>,
    },
    ResidenceFunctionsLoaded {
        rows: Vec<ResidenceFunctionRow>,
    },
    OlympiadLoaded {
        current_cycle: i32,
        period: i32,
        olympiad_end: i64,
        validation_end: i64,
        next_weekly_change: i64,
        nobles: Vec<OlympiadNobleRow>,
        eom: Vec<OlympiadEomRow>,
    },
    /// Diary entries are `(charId, time, action, param)`.
    HeroesLoaded {
        heroes: Vec<HeroRow>,
        /// `(charId, count)` of every `heroes` row, past heroes included.
        counts: Vec<(i32, i32)>,
        diary: Vec<(i32, i64, i8, i32)>,
        fights: Vec<(i32, data::model::olympiad::FightRecord)>,
    },
    HeroFightsLoaded {
        fights: Vec<(i32, data::model::olympiad::FightRecord)>,
    },
    SiegeGuardsLoaded {
        guards: Vec<(i32, data::model::siege::StationedGuard)>,
    },
    MercenariesLoaded {
        guards: Vec<(i32, data::model::siege::SiegeSpawn)>,
    },
    /// `(list_id, item_id, count, next_restock_time)`
    BuyListStockLoaded {
        rows: Vec<(i32, i32, i64, i64)>,
    },
    ManorLoaded {
        production: Vec<ManorRow<SeedProduction>>,
        procure: Vec<ManorRow<CropProcure>>,
    },
}
