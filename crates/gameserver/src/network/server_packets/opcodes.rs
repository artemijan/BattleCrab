//! `ServerPackets` opcodes (the single-byte `_id1`).

pub const DELETE_OBJECT: u8 = 0x08;
pub const NPC_INFO: u8 = 0x0C;
/// `SummonInfo` — a summon as seen by players **other than** its owner (the
/// owner gets `PET_INFO`).
pub const SUMMON_INFO: u8 = 0x8B;
/// `SetSummonRemainTime` — drives the summon's remaining-lifetime bar.
pub const SET_SUMMON_REMAIN_TIME: u8 = 0xD1;
pub const NPC_HTML_MESSAGE: u8 = 0x19;
pub const CHARACTER_SELECTION_INFO: u8 = 0x09;
pub const LOGIN_FAIL: u8 = 0x0A;
pub const CHAR_SELECTED: u8 = 0x0B;
pub const NEW_CHARACTER_SUCCESS: u8 = 0x0D;
pub const CHAR_CREATE_SUCCESS: u8 = 0x0F;
pub const CHAR_CREATE_FAIL: u8 = 0x10;
pub const CHAR_DELETE_SUCCESS: u8 = 0x1D;
pub const CHAR_DELETE_FAIL: u8 = 0x1E;
pub const VERSION_CHECK: u8 = 0x2E;
pub const ACTION_FAIL: u8 = 0x1F;
pub const TARGET_SELECTED: u8 = 0x23;
pub const TARGET_UNSELECTED: u8 = 0x24;
pub const MOVE_TO_LOCATION: u8 = 0x2F;
pub const CHAR_INFO: u8 = 0x31;
pub const STOP_MOVE: u8 = 0x47;
pub const VALIDATE_LOCATION: u8 = 0x79;
/// `ServerPackets.FINISH_ROTATING` — the settle half of the `Bluff` spin.
pub const FINISH_ROTATING: u8 = 0x61;
/// `ServerPackets.START_ROTATING` — the first half of the `Bluff` spin.
pub const START_ROTATING: u8 = 0x7A;
pub const STATUS_UPDATE: u8 = 0x18;
pub const MAGIC_SKILL_USE: u8 = 0x48;
pub const MAGIC_SKILL_CANCELED: u8 = 0x49;
pub const MAGIC_SKILL_LAUNCHED: u8 = 0x54;
pub const SYSTEM_MESSAGE: u8 = 0x62;
pub const CONFIRM_DLG: u8 = 0xF3;
pub const RESTART_RESPONSE: u8 = 0x71;
pub const LOG_OUT_OK: u8 = 0x84;
/// `ServerClose` — Java's name keeps the enum's `SEVER_CLOSE` spelling.
pub const SEVER_CLOSE: u8 = 0x20;
pub const SETUP_GAUGE: u8 = 0x6B;
pub const SKILL_COOL_TIME: u8 = 0xC7;
/// `ServerPackets.AGIT_DECO_INFO` — a clan hall's decoration stages.
pub const AGIT_DECO_INFO: u8 = 0xFD;
pub const HENNA_ITEM_INFO: u8 = 0xE4;
pub const HENNA_INFO: u8 = 0xE5;
pub const HENNA_UNEQUIP_LIST: u8 = 0xE6;
pub const HENNA_UNEQUIP_INFO: u8 = 0xE7;
pub const HENNA_EQUIP_LIST: u8 = 0xEE;
pub const RECIPE_BOOK_ITEM_LIST: u8 = 0xDC;
pub const RECIPE_ITEM_MAKE_INFO: u8 = 0xDD;
pub const RECIPE_SHOP_MANAGE_LIST: u8 = 0xDE;
pub const RECIPE_SHOP_SELL_LIST: u8 = 0xDF;
pub const RECIPE_SHOP_ITEM_INFO: u8 = 0xE0;
pub const RECIPE_SHOP_MSG: u8 = 0xE1;
pub const ACQUIRE_SKILL_DONE: u8 = 0x94;
pub const ACQUIRE_SKILL_INFO: u8 = 0x91;
pub const MY_TARGET_SELECTED: u8 = 0xB9;
pub const DIE: u8 = 0x00;
pub const REVIVE: u8 = 0x01;
pub const TELEPORT_TO_LOCATION: u8 = 0x22;
/// `FlyToLocation` — the short-range yank used by charge/knockback and by the
/// `CallPc` effect when a **monster** drags a player to itself. Unlike
/// `TeleportToLocation` it does not fade the screen: the client slides the
/// character from the origin to the destination in place.
pub const FLY_TO_LOCATION: u8 = 0xD4;
pub const RIDE: u8 = 0x8C;
/// Ground items: an item already lying in view (`SpawnItem`), a fresh drop with
/// the toss animation (`DropItem`), and the pickup animation (`GetItem`).
pub const SPAWN_ITEM: u8 = 0x05;
pub const DROP_ITEM: u8 = 0x16;
pub const GET_ITEM: u8 = 0x17;
/// Personal/clan warehouse deposit + withdraw list windows.
pub const WAREHOUSE_DEPOSIT_LIST: u8 = 0x41;
pub const WAREHOUSE_WITHDRAW_LIST: u8 = 0x42;
/// `PackageToList` — the account's other characters, the freight "send to" list.
pub const PACKAGE_TO_LIST: u8 = 0xC8;
/// `PackageSendableList` — the items that may be freighted to that character.
pub const PACKAGE_SENDABLE_LIST: u8 = 0xD2;
/// Private store: the owner's manage window, a buyer's view, and the title
/// message shown above a store owner.
pub const PRIVATE_STORE_MANAGE_LIST: u8 = 0xA0;
pub const PRIVATE_STORE_LIST: u8 = 0xA1;
pub const PRIVATE_STORE_MSG: u8 = 0xA2;
pub const PRIVATE_STORE_BUY_MANAGE_LIST: u8 = 0xBD;
pub const PRIVATE_STORE_BUY_LIST: u8 = 0xBE;
pub const PRIVATE_STORE_BUY_MSG: u8 = 0xBF;
/// Player-to-player trade window.
pub const TRADE_START: u8 = 0x14;
pub const TRADE_OWN_ADD: u8 = 0x1A;
pub const TRADE_OTHER_ADD: u8 = 0x1B;
pub const TRADE_DONE: u8 = 0x1C;
pub const TRADE_UPDATE: u8 = 0x81;
pub const SEND_TRADE_REQUEST: u8 = 0x70;
pub const TRADE_PRESS_OTHER_OK: u8 = 0x82;
pub const AUTO_ATTACK_START: u8 = 0x25;
pub const AUTO_ATTACK_STOP: u8 = 0x26;
pub const RELATION_CHANGED: u8 = 0xCE;
pub const SOCIAL_ACTION: u8 = 0x27;
pub const ACQUIRE_SKILL_LIST: u8 = 0x90;
pub const CHANGE_MOVE_TYPE: u8 = 0x28;
pub const CHANGE_WAIT_TYPE: u8 = 0x29;
/// `ServerPackets.CHAIR_SIT` — sitting down on a throne or bench.
pub const CHAIR_SIT: u8 = 0xED;
/// `PetSummonInfo` — what a summon's **owner** sees (others get `SummonInfo`).
pub const PET_INFO: u8 = 0xB2;
/// `PetStatusUpdate` — the owner's pet/servitor status window refresh.
pub const PET_STATUS_UPDATE: u8 = 0xB6;
/// `PetDelete` — closes the owner's pet/servitor status window.
pub const PET_DELETE: u8 = 0xB7;
pub const ATTACK: u8 = 0x33;
pub const MOVE_TO_PAWN: u8 = 0x72;
pub const SHORT_CUT_REGISTER: u8 = 0x44;
pub const SHORT_CUT_INIT: u8 = 0x45;
pub const MACRO_LIST: u8 = 0xE8;
pub const SAY2: u8 = 0x4A;
/// `PetitionVotePacket` (G31) — the feedback prompt after a consultation ends.
pub const PETITION_VOTE: u8 = 0xFC;
/// `Snoop` (G31) — a mirrored chat line to a GM eavesdropping via `//snoop`.
/// `ServerPackets.NICK_NAME_CHANGED` — one creature's title changed; sent
/// to everyone who can see them so the name plate redraws.
/// `ServerPackets.SHOP_PREVIEW_INFO` — the try-on outfit, one item id per
/// paperdoll slot.
/// The `RequestGMCommand` answer packets (`ServerPackets.GM_VIEW_*`).
pub const GM_VIEW_CHARACTER_INFO: u8 = 0x95;
pub const GM_VIEW_SKILL_INFO: u8 = 0x97;
pub const GM_VIEW_QUEST_INFO: u8 = 0x99;
pub const GM_VIEW_WAREHOUSE_WITHDRAW_LIST: u8 = 0x9B;
pub const GM_HENNA_INFO: u8 = 0xF0;
pub const SHOP_PREVIEW_INFO: u8 = 0xF6;
pub const NICK_NAME_CHANGED: u8 = 0xCC;
pub const SNOOP: u8 = 0xDB;
/// `Dice` — the party dice landing animation (`handlers/itemhandlers/RollingDice`).
pub const DICE: u8 = 0xDA;
/// `ObservationMode` — the client enters free-camera spectator mode at a point.
pub const OBSERVER_START: u8 = 0xEB;
/// `ObservationReturn` — and comes back out of it.
pub const OBSERVER_END: u8 = 0xEC;
/// `BlockListPacket` — the ignore list, answering `RequestBlock`'s BLOCKLIST.
pub const BLOCK_LIST: u8 = 0xD5;
pub const ASK_JOIN_PARTY: u8 = 0x39;
pub const JOIN_PARTY: u8 = 0x3A;
pub const PARTY_SMALL_WINDOW_ALL: u8 = 0x4E;
pub const PARTY_SMALL_WINDOW_ADD: u8 = 0x4F;
pub const PARTY_SMALL_WINDOW_DELETE_ALL: u8 = 0x50;
pub const PARTY_SMALL_WINDOW_DELETE: u8 = 0x51;
pub const PARTY_SMALL_WINDOW_UPDATE: u8 = 0x52;
pub const PARTY_MEMBER_POSITION: u8 = 0xBA;
pub const FRIEND_ADD_REQUEST_RESULT: u8 = 0x55;
pub const FRIEND_REMOVE: u8 = 0x57;
pub const FRIEND_STATUS: u8 = 0x59;
pub const L2_FRIEND_LIST: u8 = 0x75;
pub const FRIEND_LIST: u8 = 0x58;
pub const L2_FRIEND_SAY: u8 = 0x78;
pub const FRIEND_ADD_REQUEST: u8 = 0x83;
pub const PLAY_SOUND: u8 = 0x9E;
pub const QUEST_LIST: u8 = 0x86;
// Tutorial windows.
pub const TUTORIAL_SHOW_HTML: u8 = 0xA6;
pub const TUTORIAL_SHOW_QUESTION_MARK: u8 = 0xA7;
pub const TUTORIAL_CLOSE_HTML: u8 = 0xA9;
pub const ASK_JOIN_PLEDGE: u8 = 0x2C;
pub const MANAGE_PLEDGE_POWER: u8 = 0x2A;
pub const SET_PLEDGE_CREST: u8 = 0x69;
pub const PLEDGE_CREST: u8 = 0x6A;
pub const SET_ALLIANCE_CREST: u8 = 0xAE;
pub const ALLIANCE_CREST: u8 = 0xAF;
pub const SURRENDER_PLEDGE_WAR: u8 = 0x67;
pub const ALLIANCE_INFO: u8 = 0xB5;
pub const ASK_JOIN_ALLIANCE: u8 = 0xBB;
pub const JOIN_PLEDGE: u8 = 0x2D;
pub const PLEDGE_SHOW_MEMBER_LIST_ADD: u8 = 0x5C;
pub const PLEDGE_SHOW_MEMBER_LIST_DELETE: u8 = 0x5D;
pub const PLEDGE_SHOW_MEMBER_LIST_ALL: u8 = 0x5A;
pub const PLEDGE_SHOW_MEMBER_LIST_UPDATE: u8 = 0x5B;
pub const PLEDGE_SHOW_INFO_UPDATE: u8 = 0x8E;
pub const PLEDGE_INFO: u8 = 0x89;
pub const PLEDGE_SHOW_MEMBER_LIST_DELETE_ALL: u8 = 0x88;
pub const GM_VIEW_PLEDGE_INFO: u8 = 0x96;
pub const DOOR_STATUS_UPDATE: u8 = 0x4D;
pub const STATIC_OBJECT: u8 = 0x9F;
pub const NPC_SAY: u8 = 0x30;
pub const CHOOSE_INVENTORY_ITEM: u8 = 0x7C;
pub const ENCHANT_RESULT: u8 = 0x87;
pub const SHOW_MINI_MAP: u8 = 0xA3;
pub const SHOW_CALC: u8 = 0xE2;
pub const SHOW_XMAS_SEAL: u8 = 0xF8;
pub const SUN_RISE: u8 = 0x12;
pub const SUN_SET: u8 = 0x13;
pub const EARTHQUAKE: u8 = 0xD3;
pub const SHOW_BOARD: u8 = 0x7B;
pub const RADAR_CONTROL: u8 = 0xF1;
/// `MultiSellList` — the multisell exchange window (one packet per 40-entry page).
pub const MULTI_SELL_LIST: u8 = 0xD0;
/// Vehicles / boats (G24.5).
pub const VEHICLE_INFO: u8 = 0x60;
pub const VEHICLE_DEPARTURE: u8 = 0x6C;
pub const GET_ON_VEHICLE: u8 = 0x6E;
pub const GET_OFF_VEHICLE: u8 = 0x6F;
pub const MOVE_TO_LOCATION_IN_VEHICLE: u8 = 0x7E;
pub const STOP_MOVE_IN_VEHICLE: u8 = 0x7F;
/// `MonRaceInfo` — the Monster Race Track board/animation (G26.5).
pub const MON_RACE_INFO: u8 = 0xE3;

/// `ListPartyWaiting` — the party-matching room browser (G30).
pub const LIST_PARTY_WAITING: u8 = 0x9C;
/// `PartyRoomInfo` — a matching room's settings panel (G30).
pub const PARTY_ROOM_INFO: u8 = 0x9D;

/// Extended packets: opcode 0xFE + a 2-byte little-endian sub-opcode.
pub const EX: u8 = 0xFE;
/// `ExWorldChatCnt` — the speaker's remaining world-chat quota for the day.
///
/// Java's `ChatWorld` and `DailyTaskManager` both send it. See
/// [`crate::enums::ChatType::World`].
pub const EX_WORLD_CHAT_CNT: i16 = 0x175;
/// The Beauty Shop.
pub const EX_SHOW_BEAUTY_MENU: i16 = 0x134;
pub const EX_RESPONSE_BEAUTY_LIST: i16 = 0x135;
pub const EX_RESPONSE_BEAUTY_REGIST_RESET: i16 = 0x136;
pub const EX_RESPONSE_RESET_LIST: i16 = 0x137;
pub const EX_BEAUTY_ITEM_LIST: i16 = 0x179;
/// The factions window.
pub const EX_FACTION_INFO: i16 = 0x199;
/// Mail / post (G30). `EX_REPLY_WRITE_POST` is what Java's `ExNoticePostSent`
/// writes — the id name is Java's, the packet is the sent-confirmation.
pub const EX_NOTICE_POST_ARRIVED: i16 = 0xAA;
pub const EX_SHOW_RECEIVED_POST_LIST: i16 = 0xAB;
pub const EX_SHOW_RECEIVED_POST: i16 = 0xAC;
pub const EX_SHOW_SENT_POST_LIST: i16 = 0xAD;
pub const EX_SHOW_SENT_POST: i16 = 0xAE;
pub const EX_REPLY_POST_ITEM_LIST: i16 = 0xB3;
pub const EX_CHANGE_POST_STATE: i16 = 0xB4;
pub const EX_REPLY_WRITE_POST: i16 = 0xB5;
pub const EX_UN_READ_MAIL_COUNT: i16 = 0x13C;
/// `ExPartyRoomMember` — the matching room's member list (G30).
pub const EX_PARTY_ROOM_MEMBER: i16 = 0x08;
/// `ExPartyPetWindowAdd` / `Update` / `Delete` — a party member's summon in
/// the other members' party window.
pub const EX_PARTY_PET_WINDOW_ADD: i16 = 0x18;
pub const EX_PARTY_PET_WINDOW_UPDATE: i16 = 0x19;
pub const EX_PARTY_PET_WINDOW_DELETE: i16 = 0x6B;
/// `ExClosePartyRoom` — close the matching-room window (G30).
pub const EX_CLOSE_PARTY_ROOM: i16 = 0x09;
/// `ExAskJoinPartyRoom` — matching-room invitation dialog (G30).
pub const EX_ASK_JOIN_PARTY_ROOM: i16 = 0x35;
/// `ExListPartyMatchingWaitingRoom` — the looking-for-party list (G30).
pub const EX_LIST_PARTY_MATCHING_WAITING_ROOM: i16 = 0x36;
// Command channels / MPCC.
/// `ExManageMpccRoomMember` (shares Java's `EX_MANAGE_PARTY_ROOM_MEMBER` id).
pub const EX_MANAGE_PARTY_ROOM_MEMBER: i16 = 0x0A;
pub const EX_OPEN_MPCC: i16 = 0x12;
pub const EX_CLOSE_MPCC: i16 = 0x13;
pub const EX_ASK_JOIN_MPCC: i16 = 0x1A;
pub const EX_MPCC_SHOW_PARTY_MEMBER_INFO: i16 = 0x4C;
pub const EX_MPCC_PARTY_INFO_UPDATE: i16 = 0x5C;
pub const EX_MULTI_PARTY_COMMAND_CHANNEL_INFO: i16 = 0x31;
/// `ExInzoneWaiting` — the instance re-enter window (`/instancezone`).
pub const EX_INZONE_WAITING_INFO: i16 = 0x11E;
/// `ExPrivateStoreSetWholeMsg` — the package-sell store title.
pub const EX_PRIVATE_STORE_WHOLE_MSG: i16 = 0x81;
pub const EX_PRIVATE_STORE_BUYING_RESULT: i16 = 0x1C5;
pub const EX_PRIVATE_STORE_SELLING_RESULT: i16 = 0x1C6;
/// `ExCursedWeaponList` — the ids of every cursed weapon this server knows.
pub const EX_CURSED_WEAPON_LIST: i16 = 0x47;
/// `ExCursedWeaponLocation` — where the live ones currently are.
pub const EX_CURSED_WEAPON_LOCATION: i16 = 0x48;
pub const EX_MPCC_ROOM_INFO: i16 = 0x9C;
pub const EX_LIST_MPCC_WAITING: i16 = 0x9D;
pub const EX_DISSMISS_MPCC_ROOM: i16 = 0x9E;
pub const EX_MPCC_ROOM_MEMBER: i16 = 0xA0;
pub const EX_MPCC_PARTYMASTER_LIST: i16 = 0xA3;
pub const EX_IS_CHAR_NAME_CREATABLE: i16 = 0x10B;
/// `Ex2ndPasswordCheck` / `Ex2ndPasswordVerify` / `Ex2ndPasswordAck` — the
/// character-select PIN windows (`SecondaryAuth.xml`).
pub const EX_2ND_PASSWORD_CHECK: i16 = 0x105;
pub const EX_2ND_PASSWORD_VERIFY: i16 = 0x106;
pub const EX_2ND_PASSWORD_ACK: i16 = 0x107;
pub const EX_SEND_MANOR_LIST: i16 = 0x22;
pub const EX_SHOW_CASTLE_INFO: i16 = 0x14;
pub const EX_SHOW_FORTRESS_INFO: i16 = 0x15;
pub const EX_SHOW_FORTRESS_SIEGE_INFO: i16 = 0x17;
pub const EX_SHOW_FORTRESS_MAP_INFO: i16 = 0x7E;
pub const SHOW_TOWN_MAP: u8 = 0xEA;
pub const EX_SHOW_QUEST_INFO: i16 = 0x20;
pub const EX_SHOW_SEED_INFO: i16 = 0x23;
pub const EX_SHOW_CROP_INFO: i16 = 0x24;
pub const EX_SHOW_SELL_CROP_LIST: i16 = 0x2C;
pub const EX_SHOW_PROCURE_CROP_DETAIL: i16 = 0x79;
pub const BUY_LIST_SEED: u8 = 0xE9;
pub const EX_SHOW_MANOR_DEFAULT_INFO: i16 = 0x25;
pub const EX_SHOW_SEED_SETTING: i16 = 0x26;
pub const EX_SHOW_CROP_SETTING: i16 = 0x2B;
pub const EX_UI_SETTING: i16 = 0x71;
/// `ExTacticalSign` — the numbered token a party sticks over a creature's head.
pub const EX_TACTICAL_SIGN: i16 = 0x100;
pub const EX_ASK_MODIFY_PARTY_LOOTING: i16 = 0xC0;
pub const EX_SET_PARTY_LOOTING: i16 = 0xC1;
pub const EX_SHOW_QUEST_MARK: i16 = 0x21;
pub const EX_SHOW_SCREEN_MESSAGE: i16 = 0x39;
/// `ExPVPMatchCCRecord` — the TvT/CC scoreboard (G28).
pub const EX_PVP_MATCH_RECORD: i16 = 0x7F;
pub const EX_PVP_MATCH_USER_DIE: i16 = 0x80;
pub const EX_PVP_MATCH_CCRECORD: i16 = 0x8A;
pub const EX_PVP_MATCH_CCMY_RECORD: i16 = 0x8B;
pub const EX_PVP_MATCH_CCRETIRE: i16 = 0x8C;
pub const EX_CURIOUS_HOUSE_STATE: i16 = 0x11F;
pub const EX_CURIOUS_HOUSE_ENTER: i16 = 0x120;
pub const EX_CURIOUS_HOUSE_LEAVE: i16 = 0x121;
pub const EX_CURIOUS_HOUSE_MEMBER_LIST: i16 = 0x122;
pub const EX_CURIOUS_HOUSE_MEMBER_UPDATE: i16 = 0x123;
pub const EX_CURIOUS_HOUSE_REMAIN_TIME: i16 = 0x124;
pub const EX_CURIOUS_HOUSE_RESULT: i16 = 0x125;
pub const EX_CURIOUS_HOUSE_OBSERVE_MODE: i16 = 0x127;
/// `ExItemAuctionInfoPacket` — the auctioneer's current/next auction window (G30.5).
pub const EX_ITEM_AUCTION_INFO: i16 = 0x69;
pub const EX_NPC_QUEST_HTML_MESSAGE: i16 = 0x8E;
pub const EX_QUEST_ITEM_LIST: i16 = 0xC7;
pub const EX_SERVER_PRIMITIVE: i16 = 0x11;
pub const EX_SET_COMPASS_ZONE_CODE: i16 = 0x33;
pub const EX_PCCAFE_POINT_INFO: i16 = 0x32;
pub const EX_VOTE_SYSTEM_INFO: i16 = 0xCA;
/// `ExNewSkillToLearnByLevelUp` — the "new skill to learn" notice.
pub const EX_NEW_SKILL_TO_LEARN_BY_LEVEL_UP: i16 = 0xFD;
/// `ExSpawnEmitter` — the soul-absorb trail from a dying NPC to the player.
pub const EX_SPAWN_EMITTER: i16 = 0x5E;
pub const EX_FISHING_START: i16 = 0x1E;
pub const EX_FISHING_END: i16 = 0x1F;
pub const EX_USER_INFO_FISHING: i16 = 0x159;
pub const EX_AUTO_FISH_AVAILABLE: i16 = 0x17B;
/// `PledgeSkillList` — the clan window's skill tab (`(id, level)` list).
pub const EX_PLEDGE_COUNT: i16 = 0x13D;
pub const EX_PLEDGE_POWER_GRADE_LIST: i16 = 0x3D;
pub const EX_PLEDGE_RECEIVE_POWER_INFO: i16 = 0x3E;
pub const EX_PLEDGE_RECEIVE_MEMBER_INFO: i16 = 0x3F;
pub const EX_PLEDGE_RECEIVE_WAR_LIST: i16 = 0x40;
pub const EX_PLEDGE_RECEIVE_SUB_PLEDGE_CREATED: i16 = 0x41;
pub const EX_PLEDGE_EMBLEM: i16 = 0x1B;
pub const EX_PLEDGE_RECRUIT_BOARD_DETAIL: i16 = 0x142;
pub const EX_PLEDGE_WAITING_LIST_APPLIED: i16 = 0x143;
pub const EX_PLEDGE_WAITING_LIST: i16 = 0x144;
pub const EX_PLEDGE_WAITING_USER: i16 = 0x145;
pub const EX_PLEDGE_DRAFT_LIST_SEARCH: i16 = 0x146;
pub const EX_PLEDGE_WAITING_LIST_ALARM: i16 = 0x147;
pub const EX_ACQUIRABLE_SKILL_LIST_BY_CLASS: i16 = 0xFA;
pub const EX_ACQUIRE_SKILL_INFO: i16 = 0xFC;
pub const EX_ALCHEMY_SKILL_LIST: i16 = 0x176;
pub const EX_ACQUIRE_AP_SKILL_LIST: i16 = 0x15F;
pub const EX_TRAINING_ZONE_ADMISSION: i16 = 0x162;
pub const EX_TRAINING_ZONE_LEAVING: i16 = 0x163;
/// `EX_CONFIRM_ADDING_POST_FRIEND` — `ExConfirmAddingContact`. Java writes
/// `EX_AGIT_AUCTION_CMD` (0xD2), the High Five number kept when the opcodes
/// moved up by one (J, fixed; round 17).
pub const EX_CONFIRM_ADDING_POST_FRIEND: i16 = 0xD3;
pub const EX_RECEIVE_SHOW_POST_FRIEND: i16 = 0xD4;
pub const EX_FRIEND_DETAIL_INFO: i16 = 0xEC;
pub const EX_SHOW_AGIT_INFO: i16 = 0x16;
pub const EX_CHANGE_NICKNAME_NCOLOR: i16 = 0x84;
pub const EX_GET_PREMIUM_ITEM_LIST: i16 = 0x87;
pub const EX_SHOW_SEED_MAP_INFO: i16 = 0xA2;
pub const EX_ASK_COUPLE_ACTION: i16 = 0xBC;
pub const EX_ROTATION: i16 = 0xC2;
pub const EX_GET_CRYSTALIZING_ESTIMATION: i16 = 0xE1;
pub const EX_GET_CRYSTALIZING_FAIL: i16 = 0xE2;
pub const EX_DIVIDE_ADENA_START: i16 = 0x15B;
pub const EX_DIVIDE_ADENA_CANCEL: i16 = 0x15C;
pub const EX_DIVIDE_ADENA_DONE: i16 = 0x15D;
pub const EX_PARTY_MATCHING_ROOM_HISTORY: i16 = 0x1A5;
pub const EX_RAID_BOSS_SPAWN_INFO: i16 = 0x1B9;
pub const EX_ITEM_AUCTION_STATUS: i16 = 0x1BC;
pub const EX_SHOW_AP_LIST_WND: i16 = 0x165;
pub const EX_CLOSE_AP_LIST_WND: i16 = 0x167;
pub const EX_PLEDGE_SKILL_LIST: i16 = 0x3A;
/// `PledgeSkillListAdd` — one newly-learned clan skill `(id, level)`.
pub const EX_PLEDGE_SKILL_LIST_ADD: i16 = 0x3B;
/// `ExTeleportToLocationActivate` — the "teleport finished" packet; the
/// client stays on the loading screen until it arrives.
pub const EX_TELEPORT_TO_LOCATION_ACTIVATE: i16 = 0x14A;
/// `ExFlyMove` — the Sayune jump, sent to the jumper.
pub const EX_FLY_MOVE: i16 = 0xE8;
/// `ExFlyMoveBroadcast` — the Sayune jump as the onlookers see it.
pub const EX_FLY_MOVE_BROADCAST: i16 = 0x108;
/// `ExChangeClientEffectInfo` — a zone's look, fog or post effects.
pub const EX_CHANGE_CLIENT_EFFECT_INFO: i16 = 0xC3;
/// `ExShowUsm` — plays a client USM video.
pub const EX_SHOW_USM: i16 = 0x109;
pub const EX_SHOW_CHANNELING_EFFECT: i16 = 0xE0;
pub const EX_TUTORIAL_SHOW_ID: i16 = 0x1E5;
/// `ExAlterSkillRequest` — offers a chain skill on the shortcut bar for
/// `alter_time` seconds; `(-1, -1, -1)` withdraws it.
pub const EX_ALTER_SKILL_REQUEST: i16 = 0x10F;
/// `ExChangeToAwakenedClass` — the awakening confirmation dialog for one
/// class id; the client answers with `RequestChangeToAwakenedClass`.
pub const EX_CALL_TO_CHANGE_CLASS: i16 = 0xFE;
pub const EX_CHANGE_TO_AWAKENED_CLASS: i16 = 0xFF;
/// `ExSendUIEvent` — the on-screen countdown / counter widget.
pub const EX_SEND_UI_EVENT: i16 = 0x8F;
/// `ExQuestNpcLogList` — a quest's kill counters in the quest window.
pub const EX_QUEST_NPC_LOG_LIST: i16 = 0xC6;
/// `ExNotifyFlyMoveStart` — lights the client's Sayune jump button.
pub const EX_NOTIFY_FLY_MOVE_START: i16 = 0x110;
/// `ExUserInfoCubic` — the owner's cubics and summoned agathion.
pub const EX_USER_INFO_CUBIC: i16 = 0x157;
/// `ExUserInfoAbnormalVisualEffect` — the abnormal-visual list (incl. GM
/// invisibility's STEALTH glow).
pub const EX_USER_INFO_ABNORMAL_VISUAL_EFFECT: i16 = 0x158;
pub const EX_AUTO_SOUL_SHOT: i16 = 0x0C;
pub const EX_RED_SKY: i16 = 0x42;
/// `ServerPackets.EX_REGEN_MAX` — the potion regeneration bar.
pub const EX_REGEN_MAX: i16 = 0x01;
pub const EX_PUT_ENCHANT_TARGET_ITEM_RESULT: i16 = 0x82;
/// `ExMultiSellResult` — the post-exchange "you got N of X" acknowledgement.
pub const EX_MULTISELL_RESULT: i16 = 0x182;
pub const EX_PUT_ENCHANT_SCROLL_ITEM_RESULT: i16 = 0x152;
pub const EX_PUT_ENCHANT_SUPPORT_ITEM_RESULT: i16 = 0x83;
pub const EX_REMOVE_ENCHANT_SUPPORT_ITEM_RESULT: i16 = 0x153;
pub const EX_SHOW_VARIATION_MAKE_WINDOW: i16 = 0x52;
pub const EX_SHOW_ENSOUL_WINDOW: i16 = 0x180;
pub const EX_ENSOUL_RESULT: i16 = 0x181;
pub const EX_CHOOSE_SHAPE_SHIFTING_ITEM: i16 = 0x129;
pub const EX_PUT_SHAPE_SHIFTING_TARGET_ITEM_RESULT: i16 = 0x12A;
pub const EX_PUT_SHAPE_SHIFTING_EXTRACTION_ITEM_RESULT: i16 = 0x12B;
pub const EX_SHAPE_SHIFTING_RESULT: i16 = 0x12C;
pub const EX_CASTLE_STATE: i16 = 0x12D;
pub const EX_ENSOUL_EXTRACTION_SHOW: i16 = 0x1B4;
/// `ExPledgeContributionRank` — every member's contribution.
pub const EX_PLEDGE_CONTRIBUTION_RANK: i16 = 0x1D9;
/// `ExPledgeContributionInfo` — the player's own contribution.
pub const EX_PLEDGE_CONTRIBUTION_INFO: i16 = 0x1DA;
/// `ExPledgeMissionInfo` — the clan mission rows.
pub const EX_PLEDGE_MISSION_INFO: i16 = 0x1E0;
/// `ExPledgeMissionRewardCount` — claims made against claims available.
pub const EX_PLEDGE_MISSION_REWARD_COUNT: i16 = 0x1E1;
/// `ExPledgeShowInfoUpdate` — the clan level panel (`ClanLevelData`).
pub const EX_PLEDGE_SHOW_INFO_UPDATE: i16 = 0x1DF;
/// `ExPledgeMasteryInfo` — the clan mastery tree.
pub const EX_PLEDGE_MASTERY_INFO: i16 = 0x1E2;
/// `ExPledgeSkillInfo` — one timed mastery skill.
pub const EX_PLEDGE_SKILL_INFO: i16 = 0x1E6;
/// `ExPledgeItemList` — the clan shop.
pub const EX_PLEDGE_ITEM_LIST: i16 = 0x1E8;
/// `ExPledgeAnnounce` — the clan notice.
pub const EX_PLEDGE_ANNOUNCE: i16 = 0x1EA;
/// `ExPledgeItemBuy` — a clan shop purchase's result.
pub const EX_PLEDGE_ITEM_BUY: i16 = 0x1EF;
pub const EX_ENSOUL_EXTRACTION_RESULT: i16 = 0x1B5;
pub const EX_SHOW_VARIATION_CANCEL_WINDOW: i16 = 0x53;
/// `ExPutItemResultForVariationMake` — the augment window's target-item echo.
pub const EX_PUT_ITEM_RESULT_FOR_VARIATION_MAKE: i16 = 0x54;
pub const EX_PUT_INTENSIVE_RESULT_FOR_VARIATION_MAKE: i16 = 0x55;
/// `ExPutCommissionResultForVariationMake` — the gemstone-fee echo.
pub const EX_PUT_COMMISSION_RESULT_FOR_VARIATION_MAKE: i16 = 0x56;
/// `ExPutItemResultForVariationCancel` — the cancel window's item echo.
pub const EX_PUT_ITEM_RESULT_FOR_VARIATION_CANCEL: i16 = 0x58;
pub const EX_VARIATION_RESULT: i16 = 0x57;
pub const EX_VARIATION_CANCEL_RESULT: i16 = 0x59;

/// Duel packets (G20) — `ExDuelAskStart`/`Ready`/`Start`/`End`/`UpdateUserInfo`.
pub const EX_DUEL_ASK_START: i16 = 0x4D;
pub const EX_DUEL_READY: i16 = 0x4E;
pub const EX_DUEL_START: i16 = 0x4F;
pub const EX_DUEL_END: i16 = 0x50;
pub const EX_DUEL_UPDATE_USER_INFO: i16 = 0x51;

/// `ExMagicAttackInfo` — the critical/evaded/blocked/resisted popup over a
/// target (`ServerPackets.EX_MAGIC_ATTACK_INFO(0xFE, 0xFB)`).
pub const EX_MAGIC_ATTACK_INFO: i16 = 0xFB;

/// Siege registration (`CASTLE_SIEGE_INFO`) — the register/roster window.
pub const CASTLE_SIEGE_INFO: u8 = 0xC9;

/// Siege attacker roster (`CASTLE_SIEGE_ATTACKER_LIST`).
pub const CASTLE_SIEGE_ATTACKER_LIST: u8 = 0xCA;

/// Siege defender roster (`CASTLE_SIEGE_DEFENDER_LIST`).
pub const CASTLE_SIEGE_DEFENDER_LIST: u8 = 0xCB;

// Elemental attributes: the stone window, its result, the removal window and
// the attribute-change crystal (Ex sub-opcodes).
pub const EX_ATTRIBUTE_ENCHANT_RESULT: i16 = 0x62;
pub const EX_CHOOSE_INVENTORY_ATTRIBUTE_ITEM: i16 = 0x63;
pub const EX_SHOW_BASE_ATTRIBUTE_CANCEL_WINDOW: i16 = 0x75;
pub const EX_BASE_ATTRIBUTE_CANCEL_RESULT: i16 = 0x76;
pub const EX_CHANGE_ATTRIBUTE_ITEM_LIST: i16 = 0x113;
pub const EX_CHANGE_ATTRIBUTE_INFO: i16 = 0x114;
pub const EX_CHANGE_ATTRIBUTE_OK: i16 = 0x115;
pub const EX_CHANGE_ATTRIBUTE_FAIL: i16 = 0x116;

// Mentoring (Ex sub-opcodes).
pub const EX_MENTOR_LIST: i16 = 0x11B;
pub const EX_MENTOR_ADD: i16 = 0x11C;
pub const LIST_MENTEE_WAITING: i16 = 0x11D;

// Compound (Ex sub-opcodes).
pub const EX_ENCHANT_ONE_OK: i16 = 0x168;
pub const EX_ENCHANT_ONE_FAIL: i16 = 0x169;
pub const EX_ENCHANT_ONE_REMOVE_OK: i16 = 0x16A;
pub const EX_ENCHANT_ONE_REMOVE_FAIL: i16 = 0x16B;
pub const EX_ENCHANT_TWO_OK: i16 = 0x16C;
pub const EX_ENCHANT_TWO_FAIL: i16 = 0x16D;
pub const EX_ENCHANT_TWO_REMOVE_OK: i16 = 0x16E;
pub const EX_ENCHANT_TWO_REMOVE_FAIL: i16 = 0x16F;
pub const EX_ENCHANT_SUCESS: i16 = 0x170;
pub const EX_BR_BROADCAST_EVENT_STATE: i16 = 0xBD;
pub const EX_TRY_MIX_CUBE: i16 = 0x177;
pub const EX_ALCHEMY_CONVERSION: i16 = 0x178;
pub const EX_MONSTER_BOOK: i16 = 0x1BD;
pub const EX_MONSTER_BOOK_REWARD_ICON: i16 = 0x1BE;
pub const EX_MONSTER_BOOK_OPEN_RESULT: i16 = 0x1C0;
pub const EX_MONSTER_BOOK_CLOSE_FORCE: i16 = 0x1C1;
pub const EX_ENCHANT_FAIL: i16 = 0x171;
pub const EX_ENCHANT_RETRY_TO_PUT_ITEM_OK: i16 = 0x172;
pub const EX_ENCHANT_RETRY_TO_PUT_ITEM_FAIL: i16 = 0x173;

// Commission / auction house (Ex sub-opcodes).
pub const EX_SHOW_COMMISSION: i16 = 0xF2;
pub const EX_RESPONSE_COMMISSION_ITEM_LIST: i16 = 0xF3;
pub const EX_RESPONSE_COMMISSION_INFO: i16 = 0xF4;
pub const EX_RESPONSE_COMMISSION_REGISTER: i16 = 0xF5;
pub const EX_RESPONSE_COMMISSION_DELETE: i16 = 0xF6;
pub const EX_RESPONSE_COMMISSION_LIST: i16 = 0xF7;
pub const EX_RESPONSE_COMMISSION_BUY_INFO: i16 = 0xF8;
pub const EX_RESPONSE_COMMISSION_BUY_ITEM: i16 = 0xF9;
pub const EX_CLOSE_COMMISSION: i16 = 0x112;
pub const EX_USE_SHARED_GROUP_ITEM: i16 = 0x4B;
/// `NetPing` — the game-time answer to the base `RequestNetPing` (0xB1).
pub const NET_PING: u8 = 0xD9;
/// `NpcInfoAbnormalVisualEffect` — an NPC's abnormal visual effects alone.
pub const NPC_INFO_ABNORMAL_VISUAL_EFFECT: u8 = 0x4B;
/// `PartySpelled` — the buff icons of a party member, pet or servitor.
pub const PARTY_SPELLED: u8 = 0xF4;
/// `PetInventoryUpdate` — changed items of the owner's pet inventory.
pub const PET_INVENTORY_UPDATE: u8 = 0xB4;
/// `PetStatusShow` — opens the summon's status window for its owner.
pub const PET_STATUS_SHOW: u8 = 0xB1;
/// `ServerObjectInfo` — an NPC of the static-object kind as players see it.
pub const SERVER_OBJECT_INFO: u8 = 0x92;
/// `ShopPreviewList` — the try-on (wear) shop list.
pub const SHOP_PREVIEW_LIST: u8 = 0xF5;
/// `ShortBuffStatusUpdate` — the short-buff (potion) icon slot.
pub const SHORT_BUFF_STATUS_UPDATE: u8 = 0xFA;
/// `VehicleStarted` — a boat starting (1) or stopping (0).
pub const VEHICLE_START: u8 = 0xC0;
/// `ExBirthdayPopup` — the character's birthday notice at login.
pub const EX_NOTIFY_BIRTH_DAY: i16 = 0x90;
/// `ExBrLoadEventTopRankers` — the event ranking answer.
pub const EX_BR_LOAD_EVENT_TOP_RANKERS: i16 = 0xBE;
/// `ExBrPremiumState` — the premium-account flag of a player.
pub const EX_BR_PREMIUM_STATE: i16 = 0xDA;
/// `ExNeedToChangeName` — the rename dialog (0 = character, 1 = clan).
pub const EX_NEED_TO_CHANGE_NAME: i16 = 0x6A;
/// `ExNotifyPremiumItem` — premium items wait to be collected.
pub const EX_NOTIFY_PREMIUM_ITEM: i16 = 0x86;
/// `ExPetInfo` — a pet as seen by players other than its owner.
pub const EX_PET_INFO: i16 = 0x15E;
/// `ExSubPledgeSkillAdd` — a clan squad skill learned or changed.
pub const EX_SUB_PLEDGET_SKILL_ADD: i16 = 0x77;
