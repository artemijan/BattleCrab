//! `ServerPackets` opcodes (the single-byte `_id1`).

pub const DELETE_OBJECT: u8 = 0x08;
pub const NPC_INFO: u8 = 0x0C;
pub const NPC_INFO_ABNORMAL_VISUAL_EFFECT: u8 = 0x4B;
pub const CHAIR_SIT: u8 = 0xED;
/// `SummonInfo` — a summon as seen by players **other than** its owner (the
/// owner gets `PET_INFO`).
pub const SUMMON_INFO: u8 = 0x8B;
/// `SetSummonRemainTime` — drives the summon's remaining-lifetime bar.
pub const SET_SUMMON_REMAIN_TIME: u8 = 0xD1;
pub const NPC_HTML_MESSAGE: u8 = 0x19;
pub const CHARACTER_SELECTION_INFO: u8 = 0x09;
pub const LOGIN_FAIL: u8 = 0x0A;
/// `NetPing` — the answer to `RequestNetPing`.
pub const NET_PING: u8 = 0xD9;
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
/// Java `AgitDecoInfo` (`AGIT_DECO_INFO`).
pub const AGIT_DECO_INFO: u8 = 0xFD;
/// Java `ServerClose` (`SERVER_CLOSE`).
pub const SERVER_CLOSE: u8 = 0x20;
pub const SETUP_GAUGE: u8 = 0x6B;
pub const SKILL_COOL_TIME: u8 = 0xC7;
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
/// `ShowCalculator` — opens the client's calculator.
pub const SHOW_CALC: u8 = 0xE2;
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
pub const TRADE_PRESS_OWN_OK: u8 = 0x53;
pub const SEND_TRADE_REQUEST: u8 = 0x70;
pub const TRADE_PRESS_OTHER_OK: u8 = 0x82;
pub const AUTO_ATTACK_START: u8 = 0x25;
pub const AUTO_ATTACK_STOP: u8 = 0x26;
pub const RELATION_CHANGED: u8 = 0xCE;
pub const SOCIAL_ACTION: u8 = 0x27;
pub const CHANGE_MOVE_TYPE: u8 = 0x28;
pub const CHANGE_WAIT_TYPE: u8 = 0x29;
/// `PetSummonInfo` — what a summon's **owner** sees (others get `SummonInfo`).
pub const PET_INFO: u8 = 0xB2;
pub const PET_STATUS_SHOW: u8 = 0xB1;
pub const PET_STATUS_UPDATE: u8 = 0xB6;
pub const PET_ITEM_LIST: u8 = 0xB3;
pub const PET_INVENTORY_UPDATE: u8 = 0xB4;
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
pub const PARTY_SPELLED_INFO: u8 = 0xF4;
pub const FRIEND_ADD_REQUEST_RESULT: u8 = 0x55;
pub const FRIEND_REMOVE: u8 = 0x57;
pub const FRIEND_STATUS: u8 = 0x59;
pub const L2_FRIEND_LIST: u8 = 0x75;
/// `FriendList` — the mail window's friend roster (class before level).
pub const FRIEND_LIST: u8 = 0x58;
pub const L2_FRIEND_SAY: u8 = 0x78;
pub const FRIEND_ADD_REQUEST: u8 = 0x83;
pub const PLAY_SOUND: u8 = 0x9E;
pub const QUEST_LIST: u8 = 0x86;
// Tutorial windows (Q255 newbie tutorial).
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
pub const SHOW_TOWN_MAP: u8 = 0xEA;
pub const NPC_SAY: u8 = 0x30;
pub const CHOOSE_INVENTORY_ITEM: u8 = 0x7C;
pub const ENCHANT_RESULT: u8 = 0x87;
pub const SHOW_MINI_MAP: u8 = 0xA3;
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
/// `ExColosseumFenceInfo` (`ServerPackets.EX_COLOSSEUM_FENCE_INFO(0xFE, 0x03)`).
pub const EX_COLOSSEUM_FENCE_INFO: i16 = 0x03;
/// `ExWorldChatCnt` — the speaker's remaining world-chat quota for the day.
///
/// The highest sub-opcode the port sends, and a Grand-Crusade-era one: a stock
/// Interlude client is not expected to decode it. Sent anyway because Java's
/// `ChatWorld` and `DailyTaskManager` both do, and dropping a Java side effect
/// silently is how parity gaps hide. See [`crate::enums::ChatType::World`].
pub const EX_WORLD_CHAT_CNT: i16 = 0x178;
/// `ExCharInfo` — how a player appears to others; Essence has no `CharInfo`.
pub const EX_CHAR_INFO: i16 = 0x257;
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
pub const EX_UN_READ_MAIL_COUNT: i16 = 0x13F;
/// `ExPartyRoomMember` — the matching room's member list (G30).
pub const EX_PARTY_ROOM_MEMBER: i16 = 0x08;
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
pub const EX_INZONE_WAITING_INFO: i16 = 0x121;
/// `ExPrivateStoreSetWholeMsg` — the package-sell store title.
pub const EX_PRIVATE_STORE_WHOLE_MSG: i16 = 0x81;
pub const EX_SHOW_CREATE_PLEDGE: i16 = 0x1F0;
pub const EX_SUB_PLEDGE_SKILL_ADD: i16 = 0x77;
pub const EX_PRIVATE_STORE_BUYING_RESULT: i16 = 0x1C8;
pub const EX_PRIVATE_STORE_SELLING_RESULT: i16 = 0x1C9;
/// `ExCursedWeaponList` — the ids of every cursed weapon this server knows.
pub const EX_CURSED_WEAPON_LIST: i16 = 0x47;
/// `ExCursedWeaponLocation` — where the live ones currently are.
pub const EX_CURSED_WEAPON_LOCATION: i16 = 0x48;
pub const EX_MPCC_ROOM_INFO: i16 = 0x9C;
pub const EX_LIST_MPCC_WAITING: i16 = 0x9D;
pub const EX_DISSMISS_MPCC_ROOM: i16 = 0x9E;
pub const EX_MPCC_ROOM_MEMBER: i16 = 0xA0;
pub const EX_MPCC_PARTYMASTER_LIST: i16 = 0xA3;
pub const EX_IS_CHAR_NAME_CREATABLE: i16 = 0x10E;
pub const EX_SEND_MANOR_LIST: i16 = 0x22;
pub const EX_SHOW_CASTLE_INFO: i16 = 0x14;
/// `ExCastleState` (`CastleSideEffect`'s town greeting).
pub const EX_CASTLE_STATE: i16 = 0x130;
/// `ExPremiumManagerShowHtml` — the Game Assistant's side window.
pub const EX_PREMIUM_MANAGER_SHOW_HTML: i16 = 0x21C;
pub const EX_SHOW_FORTRESS_INFO: i16 = 0x15;
/// `ExShowAgitInfo` — every clan hall and its owner.
pub const EX_SHOW_AGIT_INFO: i16 = 0x16;
/// `ExAskCoupleAction` — "X asks you for a couple action".
pub const EX_ASK_COUPLE_ACTION: i16 = 0xBF;
/// `ExShowContactList` — the mail window's favourite names.
pub const EX_SHOW_POST_FRIEND: i16 = 0xD7;
/// `ExFriendDetailInfo` — one friend's card.
pub const EX_FRIEND_DETAIL_INFO: i16 = 0xEF;
/// `ExConfirmAddingContact`, sent under `EX_AGITAUCTION_CMD` as Java does.
pub const EX_AGITAUCTION_CMD: i16 = 0xD5;
/// `ExShowSeedMapInfo` — the Gracia seeds' states on the map.
pub const EX_SHOW_SEED_MAP_INFO: i16 = 0xA2;
/// `ExPostItemFee` — the fee for the items being attached to a letter.
pub const EX_POST_ITEM_FEE: i16 = 0xB6;
/// `ExBrLoadEventTopRankers` — an event's top rankers (always empty).
pub const EX_BR_LOAD_EVENT_TOP_RANKERS_ACK: i16 = 0xC1;
pub const EX_SHOW_SEED_INFO: i16 = 0x23;
pub const EX_SHOW_CROP_INFO: i16 = 0x24;
pub const EX_SHOW_MANOR_DEFAULT_INFO: i16 = 0x25;
pub const EX_SHOW_SEED_SETTING: i16 = 0x26;
pub const EX_SHOW_CROP_SETTING: i16 = 0x2B;
pub const EX_UI_SETTING: i16 = 0x71;
/// `ExTacticalSign` — the numbered token a party sticks over a creature's head.
pub const EX_TACTICAL_SIGN: i16 = 0x103;
pub const EX_ASK_MODIFY_PARTY_LOOTING: i16 = 0xC3;
pub const EX_SET_PARTY_LOOTING: i16 = 0xC4;
pub const EX_SHOW_QUEST_MARK: i16 = 0x21;
pub const EX_SHOW_SCREEN_MESSAGE: i16 = 0x39;
/// `ExPVPMatchCCRecord` — the TvT/CC scoreboard (G28).
pub const EX_PVP_MATCH_CCRECORD: i16 = 0x8A;
/// `ExItemAuctionInfoPacket` — the auctioneer's current/next auction window (G30.5).
pub const EX_ITEM_AUCTION_INFO: i16 = 0x69;
pub const EX_NPC_QUEST_HTML_MESSAGE: i16 = 0x8E;
pub const EX_QUEST_ITEM_LIST: i16 = 0xCA;
pub const EX_SERVER_PRIMITIVE: i16 = 0x11;
pub const EX_SET_COMPASS_ZONE_CODE: i16 = 0x33;
pub const EX_PCCAFE_POINT_INFO: i16 = 0x32;
pub const EX_VOTE_SYSTEM_INFO: i16 = 0xCD;
/// `ExSpawnEmitter` — the soul-absorb trail from a dying NPC to the player.
pub const EX_SPAWN_EMITTER: i16 = 0x5E;
pub const EX_FISHING_START: i16 = 0x1E;
pub const EX_FISHING_END: i16 = 0x1F;
pub const EX_USER_INFO_FISHING: i16 = 0x15C;
pub const EX_USER_INFO_CUBIC: i16 = 0x15A;
pub const EX_AUTO_FISH_AVAILABLE: i16 = 0x17E;
/// `PledgeSkillList` — the clan window's skill tab (`(id, level)` list).
pub const EX_PLEDGE_COUNT: i16 = 0x140;
pub const EX_PLEDGE_POWER_GRADE_LIST: i16 = 0x3D;
pub const EX_PLEDGE_RECEIVE_POWER_INFO: i16 = 0x3E;
pub const EX_PLEDGE_RECEIVE_MEMBER_INFO: i16 = 0x3F;
pub const EX_PLEDGE_RECEIVE_WAR_LIST: i16 = 0x40;
pub const EX_PLEDGE_RECEIVE_SUB_PLEDGE_CREATED: i16 = 0x41;
pub const EX_PLEDGE_EMBLEM: i16 = 0x1B;
pub const EX_PLEDGE_RECRUIT_BOARD_DETAIL: i16 = 0x145;
pub const EX_PLEDGE_WAITING_LIST_APPLIED: i16 = 0x146;
pub const EX_PLEDGE_WAITING_LIST: i16 = 0x147;
pub const EX_PLEDGE_WAITING_USER: i16 = 0x148;
pub const EX_PLEDGE_DRAFT_LIST_SEARCH: i16 = 0x149;
pub const EX_PLEDGE_WAITING_LIST_ALARM: i16 = 0x14A;
pub const EX_ACQUIRABLE_SKILL_LIST_BY_CLASS: i16 = 0xFD;
pub const EX_PLEDGE_SKILL_LIST: i16 = 0x3A;
/// `PledgeSkillListAdd` — one newly-learned clan skill `(id, level)`.
pub const EX_PLEDGE_SKILL_LIST_ADD: i16 = 0x3B;
/// `ExTeleportToLocationActivate` — the "teleport finished" packet; the
/// client stays on the loading screen until it arrives.
pub const EX_TELEPORT_TO_LOCATION_ACTIVATE: i16 = 0x14D;
/// `ExFlyMove` — the Sayune jump, sent to the jumper.
pub const EX_FLY_MOVE: i16 = 0xEB;
/// `ExFlyMoveBroadcast` — the Sayune jump as the onlookers see it.
pub const EX_FLY_MOVE_BROADCAST: i16 = 0x10B;
/// `ExShowUsm` — plays a client USM video.
pub const EX_SHOW_USM: i16 = 0x10C;
/// `ExChangeToAwakenedClass` — the awakening confirmation dialog for one
/// class id; the client answers with `RequestChangeToAwakenedClass`.
pub const EX_CHANGE_TO_AWAKENED_CLASS: i16 = 0x102;
/// `ExSendUIEvent` — the on-screen countdown / counter widget.
pub const EX_SEND_UI_EVENT: i16 = 0x8F;
/// `ExQuestNpcLogList` — a quest's kill counters in the quest window.
pub const EX_QUEST_NPC_LOG_LIST: i16 = 0xC9;
/// `ExNotifyFlyMoveStart` — lights the client's Sayune jump button.
pub const EX_NOTIFY_FLY_MOVE_START: i16 = 0x113;
/// `ExUserInfoAbnormalVisualEffect` — the abnormal-visual list (incl. GM
/// invisibility's STEALTH glow).
pub const EX_USER_INFO_ABNORMAL_VISUAL_EFFECT: i16 = 0x15B;
pub const EX_AUTO_SOUL_SHOT: i16 = 0x0C;
pub const EX_RED_SKY: i16 = 0x42;
/// `ServerPackets.EX_REGEN_MAX` — the potion regeneration bar.
pub const EX_REGEN_MAX: i16 = 0x01;
pub const EX_PUT_ENCHANT_TARGET_ITEM_RESULT: i16 = 0x82;
/// `ExMultiSellResult` — the post-exchange "you got N of X" acknowledgement.
pub const EX_MULTISELL_RESULT: i16 = 0x185;
pub const EX_PUT_ENCHANT_SCROLL_ITEM_RESULT: i16 = 0x155;
pub const EX_PUT_ENCHANT_SUPPORT_ITEM_RESULT: i16 = 0x83;
pub const EX_REMOVE_ENCHANT_SUPPORT_ITEM_RESULT: i16 = 0x156;
/// The blessing scroll window.
pub const EX_OPEN_BLESS_OPTION_SCROLL: i16 = 0x275;
pub const EX_BLESS_OPTION_PUT_ITEM: i16 = 0x276;
pub const EX_BLESS_OPTION_ENCHANT: i16 = 0x277;
pub const EX_BLESS_OPTION_CANCEL: i16 = 0x278;
pub const EX_BLESS_OPTION_PROB_LIST: i16 = 0x3B5;
pub const EX_SHOW_VARIATION_MAKE_WINDOW: i16 = 0x52;
pub const EX_SHOW_ENSOUL_WINDOW: i16 = 0x183;
pub const EX_ENSOUL_RESULT: i16 = 0x184;
pub const EX_ENSOUL_EXTRACTION_SHOW: i16 = 0x1B7;
pub const EX_ENSOUL_EXTRACTION_RESULT: i16 = 0x1B8;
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
pub const EX_MAGIC_ATTACK_INFO: i16 = 0xFE;

/// `ExDamagePopUp` — the floating damage number
/// (`ServerPackets.EX_DAMAGE_POPUP(0xFE, 0x394)`).
pub const EX_DAMAGE_POPUP: i16 = 0x394;

/// Siege registration (`CASTLE_SIEGE_INFO`) — the register/roster window.
pub const CASTLE_SIEGE_INFO: u8 = 0xC9;

/// Siege attacker roster (`CASTLE_SIEGE_ATTACKER_LIST`).
pub const CASTLE_SIEGE_ATTACKER_LIST: u8 = 0xCA;

/// Siege defender roster (`CASTLE_SIEGE_DEFENDER_LIST`).
pub const CASTLE_SIEGE_DEFENDER_LIST: u8 = 0xCB;

/// `ExNewHennaList` — the four-slot dye panel.
pub const EX_NEW_HENNA_LIST: i16 = 0x2D9;
/// `NewHennaEquip` — the draw result for one slot.
pub const EX_NEW_HENNA_EQUIP: i16 = 0x2DA;
/// `NewHennaUnequip` — the remove result for one slot.
pub const EX_NEW_HENNA_UNEQUIP: i16 = 0x2DB;
/// `ElementalSpiritInfo` — the spirit window.
pub const EX_ELEMENTAL_SPIRIT_INFO: i16 = 0x1F3;
/// `ElementalSpiritExtractInfo` — what an extraction would cost and give.
pub const EX_ELEMENTAL_SPIRIT_EXTRACT_INFO: i16 = 0x1F4;
/// `ElementalSpiritEvolutionInfo` — what evolving takes.
pub const EX_ELEMENTAL_SPIRIT_EVOLUTION_INFO: i16 = 0x1F5;
/// `ElementalSpiritEvolution` — an evolution's result.
pub const EX_ELEMENTAL_SPIRIT_EVOLUTION: i16 = 0x1F6;
/// `ElementalSpiritSetTalent` — a characteristics change's result.
pub const EX_ELEMENTAL_SPIRIT_SET_TALENT: i16 = 0x1F7;
/// `ElementalSpiritAbsorbInfo` — the items a spirit absorbs.
pub const EX_ELEMENTAL_SPIRIT_ABSORB_INFO: i16 = 0x1F8;
/// `ElementalSpiritAbsorb` — an absorption's result.
pub const EX_ELEMENTAL_SPIRIT_ABSORB: i16 = 0x1F9;
/// `ElementalSpiritExtract` — an extraction's result.
pub const EX_ELEMENTAL_SPIRIT_EXTRACT: i16 = 0x1FC;
/// `ExElementalSpiritGetExp` — a spirit's new exp.
pub const EX_ELEMENTAL_SPIRIT_GET_EXP: i16 = 0x200;
/// `ExElementalSpiritAttackType` — the active spirit's element.
pub const EX_ELEMENTAL_SPIRIT_ATTACK_TYPE: i16 = 0x334;
/// `NewHennaPotenSelect` — the potential chosen for a slot.
pub const EX_NEW_HENNA_POTEN_SELECT: i16 = 0x2DC;
/// `NewHennaPotenEnchant` — a potential enchant's result.
pub const EX_NEW_HENNA_POTEN_ENCHANT: i16 = 0x2DD;
/// `NewHennaPotenCompose` — a composition's result.
pub const EX_NEW_HENNA_COMPOSE: i16 = 0x2DE;
/// `NewHennaComposeProbList` — each worn dye's compositions and chances.
pub const EX_NEW_HENNA_COMPOSE_PROB_LIST: i16 = 0x398;
/// `NewHennaPotenEnchantReset` — the daily count refilled.
pub const EX_NEW_HENNA_POTEN_ENCHANT_RESET: i16 = 0x355;
/// `ExDungeonRankingMyInfo` — the clan dungeon ranking's own row.
pub const EX_INZONE_RANKING_MY_INFO: i16 = 0x356;
/// `ExDungeonRankingList` — the clan dungeon ranking.
pub const EX_INZONE_RANKING_LIST: i16 = 0x357;
/// `NewHennaPotenOpenslotProbInfo` — the next step's unlock chance and fee.
pub const EX_NEW_HENNA_POTEN_OPENSLOT_PROB_INFO: i16 = 0x39D;
/// `NewHennaPotenOpenslot` — a step unlock's result.
pub const EX_NEW_HENNA_POTEN_OPENSLOT: i16 = 0x39E;

/// `ExChangeNicknameEmote` — opens the title colour/emote window.
pub const EX_CHANGE_NICKNAME_COLOR_ICON: i16 = 0x2C8;
/// `ExClassChangeSetAlarm` — lights the HUD's class-change button.
pub const EX_CLASS_CHANGE_SET_ALARM: i16 = 0x20B;
/// `ExMax` — rides along with the assassination-point maximum.
pub const EX_MAX: i16 = 0x3C8;
/// `ExClassChangeUiOpen` — the coupon's class-change window.
pub const EX_CLASS_CHANGE_UI_OPEN: i16 = 0x3B3;
/// `ExClassChangeFail` — the coupon change was refused.
pub const EX_CLASS_CHANGE_FAIL: i16 = 0x3B4;
/// `ExAcquireSkillResult` — a skill-acquire outcome with its message.
pub const EX_ACQUIRE_SKILL_RESULT: i16 = 0x345;
pub const EX_ACQUIRE_SKILL_INFO: i16 = 0xFF;
pub const EX_ITEM_SCORE: i16 = 0x390;
pub const EX_ENEMY_KILL_LOG: i16 = 0x373;
pub const EX_PLEDGE_BONUS_UI_OPEN: i16 = 0x1B1;
pub const EX_PLEDGE_BONUS_LIST: i16 = 0x1B2;
pub const EX_PLEDGE_ACTIVITY_MARK_RESET: i16 = 0x1B3;
pub const EX_PLEDGE_DONATION_INFO: i16 = 0x2B1;
pub const EX_PLEDGE_DONATION_REQUEST: i16 = 0x2B2;
pub const EX_PLEDGE_CONTRIBUTION_LIST: i16 = 0x2B3;
pub const EX_PLEDGE_CLASSIC_RAID_INFO: i16 = 0x1D9;
pub const EX_PLEDGE_LEVEL_UP: i16 = 0x1E1;
pub const EX_PLEDGE_V3_INFO: i16 = 0x27B;
pub const EX_PLEDGE_ENEMY_INFO_LIST: i16 = 0x27C;
pub const EX_ALLIANCE_CREATE: i16 = 0x3C6;
pub const EX_ACTIVATE_AUTO_SHORTCUT: i16 = 0x21B;
pub const EX_AUTOPLAY_SETTING: i16 = 0x222;
pub const EX_AUTOPLAY_DO_MACRO: i16 = 0x223;
/// The client teleport window: `ExShowTeleportUi`, `ExTeleportFavoritesList`
/// and `ExRaidTeleportInfo`.
pub const EX_SHOW_TELEPORT_UI: i16 = 0x21A;
pub const EX_TELEPORT_FAVORITES_LIST: i16 = 0x268;
pub const EX_RAID_TELEPORT_INFO: i16 = 0x246;
/// Shared locations: `ExShowSharingLocationUi` and
/// `ExShowSharedLocationTeleportUi`.
pub const EX_SHARED_POSITION_SHARING_UI: i16 = 0x255;
pub const EX_SHARED_POSITION_TELEPORT_UI: i16 = 0x256;
/// The Essence quest window.
pub const EX_TELEPORT_UI: i16 = 0x31F;
pub const EX_QUEST_DIALOG: i16 = 0x339;
pub const EX_QUEST_NOTIFICATION: i16 = 0x33A;
pub const EX_QUEST_NOTIFICATION_ALL: i16 = 0x33B;
pub const EX_QUEST_UI: i16 = 0x33C;
pub const EX_QUEST_ACCEPTABLE_LIST: i16 = 0x33E;
pub const EX_MAGIC_SKILL_USE_GROUND: i16 = 0x2AA;
/// `ExUseSharedGroupItem` — an item's (shared-group) reuse gauge.
pub const EX_USE_SHARED_GROUP_ITEM: i16 = 0x4B;
/// The Essence pet window.
pub const EX_PET_SKILL_LIST: i16 = 0x274;
pub const EX_PET_INFO: i16 = 0x161;
pub const EX_PARTY_PET_WINDOW_ADD: i16 = 0x18;
pub const EX_PARTY_PET_WINDOW_UPDATE: i16 = 0x19;
pub const EX_PARTY_PET_WINDOW_DELETE: i16 = 0x6B;
/// The daily mission window.
pub const EX_ONE_DAY_REWARD_LIST: i16 = 0x1AB;
pub const EX_ONE_DAY_REWARD_INFO: i16 = 0x1AC;
pub const EX_MISSION_LEVEL_REWARD_LIST: i16 = 0x2F7;
/// The time-limited hunting zone window.
pub const EX_TIME_RESTRICT_FIELD_LIST: i16 = 0x22C;
pub const EX_TIME_RESTRICT_FIELD_USER_ENTER: i16 = 0x22D;
pub const EX_TIME_RESTRICT_FIELD_USER_CHARGE_RESULT: i16 = 0x22E;
pub const EX_TIME_RESTRICT_FIELD_USER_ALARM: i16 = 0x22F;
pub const EX_TIME_RESTRICT_FIELD_USER_EXIT: i16 = 0x230;
pub const EX_CLIENT_EFFECT_INFO: i16 = 0xC6;
pub const EX_TIME_RESTRICT_FIELD_DIE_LIMIT_TIME: i16 = 0x308;
pub const EX_FIELD_DIE_LIMIT_TIME: i16 = 0x333;
pub const EX_SHOW_PET_EXTRACT_SYSTEM: i16 = 0x280;
pub const EX_RESULT_PET_EXTRACT_SYSTEM: i16 = 0x281;
/// `ServerPackets.EX_SHOW_UPGRADE_SYSTEM`: the equipment upgrade window.
pub const EX_SHOW_UPGRADE_SYSTEM: i16 = 0x1D0;
pub const EX_ACQUIRE_PET_SKILL_RESULT: i16 = 0x39F;
/// The L-Coin store, special craft and clan shop.
pub const EX_PURCHASE_LIMIT_SHOP_ITEM_BUY: i16 = 0x209;
pub const EX_PURCHASE_LIMIT_SHOP_ITEM_LIST_NEW: i16 = 0x254;
pub const EX_PURCHASE_LIMIT_CRAFT_ITEM_LIST: i16 = 0x3BD;
pub const EX_BR_BUY_PRODUCT_ACK: i16 = 0xDC;
/// `ExBRGamePoint`.
pub const EX_BR_NOTIFY_GAME_POINT: i16 = 0xD9;
/// `ExBRProductList`.
pub const EX_BR_PRODUCT_LIST_ACK: i16 = 0xDA;
/// `ExBRProductInfo`.
pub const EX_BR_PRODUCT_INFO_ACK: i16 = 0xDB;
pub const EX_ITEM_ANNOUNCE: i16 = 0x201;
/// The collection window.
pub const EX_COLLECTION_INFO: i16 = 0x291;
pub const EX_COLLECTION_OPEN_UI: i16 = 0x292;
pub const EX_COLLECTION_CLOSE_UI: i16 = 0x293;
pub const EX_COLLECTION_LIST: i16 = 0x294;
pub const EX_COLLECTION_UPDATE_FAVORITE: i16 = 0x295;
pub const EX_COLLECTION_FAVORITE_LIST: i16 = 0x296;
pub const EX_COLLECTION_SUMMARY: i16 = 0x297;
pub const EX_COLLECTION_REGISTER: i16 = 0x298;
pub const EX_COLLECTION_COMPLETE: i16 = 0x299;
pub const EX_COLLECTION_RECEIVE_REWARD: i16 = 0x29A;
pub const EX_COLLECTION_ACTIVE_EVENT: i16 = 0x29C;
/// The ranking window.
pub const EX_RANKING_CHAR_INFO: i16 = 0x231;
pub const EX_RANKING_CHAR_HISTORY: i16 = 0x232;
pub const EX_RANKING_CHAR_RANKERS: i16 = 0x233;
pub const EX_RANKING_CHAR_BUFFZONE_NPC_INFO: i16 = 0x234;
pub const EX_RANKING_CHAR_BUFFZONE_NPC_POSITION: i16 = 0x235;
pub const EX_OLYMPIAD_MY_RANKING_INFO: i16 = 0x243;
pub const EX_OLYMPIAD_RANKING_INFO: i16 = 0x244;
pub const EX_OLYMPIAD_HERO_AND_LEGEND_INFO: i16 = 0x245;
pub const EX_PET_RANKING_MY_INFO: i16 = 0x28F;
pub const EX_PET_RANKING_LIST: i16 = 0x290;
pub const EX_PVP_RANKING_MY_INFO: i16 = 0x279;
pub const EX_PVP_RANKING_LIST: i16 = 0x27A;
pub const EX_PLEDGE_RANKING_MY_INFO: i16 = 0x2B4;
pub const EX_PLEDGE_RANKING_LIST: i16 = 0x2B5;
/// The EX2 packets (`ExUiFeatures`, `ExDamageMeter`): the first byte is a
/// sub-opcode. Same id as `EX_SAY2_FAIL`.
pub const EX_UI_FEATURES: i16 = 0x114;
/// The purge window.
pub const EX_SUBJUGATION_SIDEBAR: i16 = 0x2AB;
pub const EX_SUBJUGATION_LIST: i16 = 0x2AC;
pub const EX_SUBJUGATION_RANKING: i16 = 0x2AD;
pub const EX_SUBJUGATION_GACHA_UI: i16 = 0x2AE;
pub const EX_SUBJUGATION_GACHA: i16 = 0x2AF;
/// The Season Pass window.
pub const EX_L2PASS_SIMPLE_INFO: i16 = 0x2E2;
pub const EX_L2PASS_INFO: i16 = 0x2E3;
pub const EX_SAYHAS_SUPPORT_INFO: i16 = 0x2E4;
pub const EX_RES_ENCHANT_ITEM_FAIL_REWARD_INFO: i16 = 0x2E5;
pub const EX_CHANGED_ENCHANT_TARGET_ITEM_PROB_LIST: i16 = 0x2E6;
pub const EX_ENCHANT_CHALLENGE_POINT_INFO: i16 = 0x2E7;
pub const EX_SET_ENCHANT_CHALLENGE_POINT: i16 = 0x2E8;
pub const EX_RESET_ENCHANT_CHALLENGE_POINT: i16 = 0x2E9;
/// The world exchange, and `ExBRVersion` its gate sends.
pub const EX_WORLD_EXCHANGE_ITEM_LIST: i16 = 0x2FF;
pub const EX_WORLD_EXCHANGE_REGI_ITEM: i16 = 0x300;
pub const EX_WORLD_EXCHANGE_BUY_ITEM: i16 = 0x301;
pub const EX_WORLD_EXCHANGE_SETTLE_LIST: i16 = 0x302;
pub const EX_WORLD_EXCHANGE_SETTLE_RECV_RESULT: i16 = 0x303;
pub const EX_WORLD_EXCHANGE_SELL_COMPLETE_ALARM: i16 = 0x304;
pub const EX_BR_VERSION: i16 = 0x30B;
pub const EX_WORLD_EXCHANGE_AVERAGE_PRICE: i16 = 0x325;
pub const EX_WORLD_EXCHANGE_TOTAL_LIST: i16 = 0x326;
/// The relic window.
pub const EX_RELICS_ACTIVE_INFO: i16 = 0x35B;
pub const EX_RELICS_ANNOUNCE: i16 = 0x35C;
pub const EX_RELICS_LIST: i16 = 0x35D;
pub const EX_RELICS_SUMMON_RESULT: i16 = 0x35E;
pub const EX_RELICS_EXCHANGE_LIST: i16 = 0x35F;
pub const EX_RELICS_EXCHANGE: i16 = 0x360;
pub const EX_RELICS_EXCHANGE_CONFIRM: i16 = 0x361;
pub const EX_RELICS_UPGRADE: i16 = 0x362;
pub const EX_RELICS_COMBINATION: i16 = 0x363;
pub const EX_RELICS_COLLECTION_INFO: i16 = 0x364;
pub const EX_RELICS_COLLECTION_UPDATE: i16 = 0x365;
pub const EX_RELICS_UPDATE_LIST: i16 = 0x372;
pub const EX_RELICS_COLLECTION_COMPLETE_ANNOUNCE: i16 = 0x375;
pub const EX_RELICS_PROB_LIST: i16 = 0x39A;
// The Aden laboratory (`serverpackets/adenlab`).
pub const EX_ADENLAB_BOSS_LIST: i16 = 0x37F;
pub const EX_ADENLAB_UNLOCK_BOSS: i16 = 0x380;
pub const EX_ADENLAB_BOSS_INFO: i16 = 0x381;
pub const EX_ADENLAB_NORMAL_SLOT: i16 = 0x382;
pub const EX_ADENLAB_NORMAL_PLAY: i16 = 0x383;
pub const EX_ADENLAB_SPECIAL_SLOT: i16 = 0x384;
pub const EX_ADENLAB_SPECIAL_PROB: i16 = 0x385;
pub const EX_ADENLAB_SPECIAL_PLAY: i16 = 0x386;
pub const EX_ADENLAB_SPECIAL_FIX: i16 = 0x387;
pub const EX_ADENLAB_TRANSCEND_ENCHANT: i16 = 0x388;
pub const EX_ADENLAB_TRANSCEND_ANNOUNCE: i16 = 0x389;
pub const EX_ADENLAB_TRANSCEND_PROB: i16 = 0x38B;
/// `PopupEventHud` — an event's button on the HUD.
pub const EX_POPUP_EVENT_HUD: i16 = 0x392;
// Random craft (`serverpackets/randomcraft`, `CreateSlotProbList`).
pub const EX_CRAFT_INFO: i16 = 0x247;
pub const EX_CRAFT_EXTRACT: i16 = 0x248;
pub const EX_CRAFT_RANDOM_INFO: i16 = 0x249;
pub const EX_CRAFT_RANDOM_LOCK_SLOT: i16 = 0x24A;
pub const EX_CRAFT_RANDOM_REFRESH: i16 = 0x24B;
pub const EX_CRAFT_RANDOM_MAKE: i16 = 0x24C;
pub const EX_CRAFT_SLOT_PROB_LIST: i16 = 0x397;
// The achievement box (`serverpackets/achievementbox`).
pub const EX_STEADY_BOX_UI_INIT: i16 = 0x28B;
pub const EX_STEADY_ALL_BOX_UPDATE: i16 = 0x28C;
pub const EX_STEADY_BOX_REWARD: i16 = 0x28E;
// The prison (`serverpackets/prison`).
pub const EX_PRISON_USER_INFO: i16 = 0x329;
/// `OrcFortressSiegeInfoHUD`.
pub const EX_ADEN_FORTRESS_SIEGE_HUD_INFO: i16 = 0x253;
pub const EX_PRISON_USER_DONATION: i16 = 0x32A;
pub const EX_RELICS_SUMMON_LIST: i16 = 0x3A0;
pub const EX_RELICS_POINT_INFO: i16 = 0x3A1;
/// `ExBRNewIconCashBtnWnd` (Java `EX_BR_EXIST_NEW_PRODUCT_ACK`).
pub const EX_BR_EXIST_NEW_PRODUCT_ACK: i16 = 0x13D;
/// `ReceiveVipLuckyGameInfo`.
pub const EX_LUCKY_GAME_INFO: i16 = 0x189;
/// `ReceiveVipInfo`.
pub const EX_VIP_INFO: i16 = 0x18C;
/// `ExMagicLampInfo`.
pub const EX_MAGICLAMP_INFO: i16 = 0x353;
/// `ExMagicLampResult`.
pub const EX_MAGICLAMP_RESULT: i16 = 0x354;
/// `ExTrainingZone_Leaving`.
pub const EX_TRAININGZONE_LEAVING: i16 = 0x166;
/// `ExVipAttendanceItemList`.
pub const EX_VIP_ATTENDANCE_ITEMLIST: i16 = 0x181;
/// `ExVipAttendanceList`.
pub const EX_VIP_ATTENDANCE_LIST: i16 = 0x34F;
/// `ExVipAttendanceCheck`.
pub const EX_VIP_ATTENDANCE_CHECK: i16 = 0x350;
/// `ExVipAttendanceReward`.
pub const EX_VIP_ATTENDANCE_REWARD: i16 = 0x351;
/// `ExVipAttendanceNotify`.
pub const EX_VIP_ATTENDANCE_NOTIFY: i16 = 0x352;
/// `ReceiveBotCaptchaImage`.
pub const EX_CAPTCHA_IMAGE: i16 = 0x18E;
/// `ReceiveBotCaptchaResult`.
pub const EX_CAPTCHA_ANSWER_RESULT: i16 = 0x18F;
/// `ExPrivateStoreSearchItem`.
pub const EX_PRIVATE_STORE_SEARCH_ITEM: i16 = 0x2D6;
/// `ExPrivateStoreSearchHistory`.
pub const EX_PRIVATE_STORE_SEARCH_HISTORY: i16 = 0x2D7;
/// `RequestPrivateStoreSearchStatistics`.
pub const EX_PRIVATE_STORE_SEARCH_STATISTICS: i16 = 0x2D8;
/// `ExPvpBookShareRevengeList`.
pub const EX_PVPBOOK_SHARE_REVENGE_LIST: i16 = 0x29E;
/// `ExPvpBookShareRevengeKillerLocation`.
pub const EX_PVPBOOK_SHARE_REVENGE_KILLER_LOCATION: i16 = 0x29F;
/// `ExPvpBookShareRevengeNewRevengeInfo`.
pub const EX_PVPBOOK_SHARE_REVENGE_NEW_REVENGEINFO: i16 = 0x2A0;
/// `ExMableGameShowPlayerState`.
pub const EX_MABLE_GAME_SHOW_PLAYER_STATE: i16 = 0x26A;
/// `ExMableGameDiceResult`.
pub const EX_MABLE_GAME_DICE_RESULT: i16 = 0x26B;
/// `ExMableGameMove`.
pub const EX_MABLE_GAME_MOVE: i16 = 0x26C;
/// `ExMableGamePrison`.
pub const EX_MABLE_GAME_PRISON: i16 = 0x26D;
/// `ExMableGameRewardItem`.
pub const EX_MABLE_GAME_REWARD_ITEM: i16 = 0x26E;
/// `ExMableGameSkillInfo`.
pub const EX_MABLE_GAME_SKILL_INFO: i16 = 0x26F;
/// `ExMableGameMinigame`.
pub const EX_MABLE_GAME_MINIGAME: i16 = 0x270;
/// `ExMableGameUILauncher`.
pub const EX_MABLE_GAME_UI_LAUNCHER: i16 = 0x272;
/// `UniqueGachaSidebarInfo`.
pub const EX_UNIQUE_GACHA_SIDEBAR_INFO: i16 = 0x32C;
/// `UniqueGachaOpen`.
pub const EX_UNIQUE_GACHA_OPEN: i16 = 0x32D;
/// `UniqueGachaGame`.
pub const EX_UNIQUE_GACHA_GAME: i16 = 0x32E;
/// `UniqueGachaInvenItemList`.
pub const EX_UNIQUE_GACHA_INVEN_ITEM_LIST: i16 = 0x32F;
/// `UniqueGachaInvenGetItem`.
pub const EX_UNIQUE_GACHA_INVEN_GET_ITEM: i16 = 0x330;
/// `UniqueGachaInvenAddItem`.
pub const EX_UNIQUE_GACHA_INVEN_ADD_ITEM: i16 = 0x331;
/// `UniqueGachaHistory`.
pub const EX_UNIQUE_GACHA_HISTORY: i16 = 0x332;
/// `BalrogWarShowUI`.
pub const EX_BALROGWAR_SHOW_UI: i16 = 0x2F8;
/// `BalrogWarShowRanking`.
pub const EX_BALROGWAR_SHOW_RANKING: i16 = 0x2F9;
/// `BalrogWarGetReward`.
pub const EX_BALROGWAR_GET_REWARD: i16 = 0x2FA;
/// `BalrogWarHud`.
pub const EX_BALROGWAR_HUD: i16 = 0x2FB;
/// `BalrogWarBossInfo`.
pub const EX_BALROGWAR_BOSSINFO: i16 = 0x2FC;
/// `ExLetterCollectorUI` (`EX_LETTER_COLLECTOR_UI_LAUNCHER`).
pub const EX_LETTER_COLLECTOR_UI_LAUNCHER: i16 = 0x242;
/// `ExStartLuckyGame`.
pub const EX_START_LUCKY_GAME: i16 = 0x163;
/// `ExBettingLuckyGameResult`.
pub const EX_BETTING_LUCKY_GAME_RESULT: i16 = 0x164;
/// `ExBalthusEvent`.
pub const EX_BALTHUS_EVENT: i16 = 0x1A6;
/// `ExCrossEventData`.
pub const EX_CROSS_EVENT_DATA: i16 = 0x379;
/// `ExCrossEventInfo`.
pub const EX_CROSS_EVENT_INFO: i16 = 0x37A;
/// `ExCrossEventNormalReward`.
pub const EX_CROSS_EVENT_NORMAL_REWARD: i16 = 0x37B;
/// `ExCrossEventRareReward`.
pub const EX_CROSS_EVENT_RARE_REWARD: i16 = 0x37C;
/// `ExCrossEventReset`.
pub const EX_CROSS_EVENT_RESET: i16 = 0x37D;
/// `ExFestivalBmInfo`.
pub const EX_FESTIVAL_BM_INFO: i16 = 0x225;
/// `ExFestivalBmAllItemInfo`.
pub const EX_FESTIVAL_BM_ALL_ITEM_INFO: i16 = 0x226;
/// `ExFestivalBmTopItemInfo`.
pub const EX_FESTIVAL_BM_TOP_ITEM_INFO: i16 = 0x227;
/// `ExFestivalBmGame`.
pub const EX_FESTIVAL_BM_GAME: i16 = 0x228;
/// `ItemRestoreList`.
pub const EX_ITEM_RESTORE_LIST: i16 = 0x2B6;
/// `ItemRestoreResult`.
pub const EX_ITEM_RESTORE: i16 = 0x2B7;
/// `ExItemRestoreOpen`.
pub const EX_ITEM_RESTORE_OPEN: i16 = 0x32B;
/// `PaybackList`.
pub const EX_PAYBACK_LIST: i16 = 0x21E;
/// `PaybackGiveReward`.
pub const EX_PAYBACK_GIVE_REWARD: i16 = 0x21F;
/// `PaybackUILauncher`.
pub const EX_PAYBACK_UI_LAUNCHER: i16 = 0x220;
/// `ExDivideAdenaStart`.
pub const EX_DIVIDE_ADENA_START: i16 = 0x15E;
/// `ExDivideAdenaCancel`.
pub const EX_DIVIDE_ADENA_CANCEL: i16 = 0x15F;
/// `ExDivideAdenaDone`.
pub const EX_DIVIDE_ADENA_DONE: i16 = 0x160;
/// `ExGetCrystalizingEstimation` (`EX_RESPONSE_CRYSTALITEM_INFO`).
pub const EX_RESPONSE_CRYSTALITEM_INFO: i16 = 0xE4;
/// `ExNotifyPremiumItem` — "premium items are waiting".
pub const EX_NOTIFY_PREMIUM_ITEM: i16 = 0x86;
/// `ExGetPremiumItemList`.
pub const EX_PREMIUM_ITEM_LIST: i16 = 0x87;
/// `ExPartyMatchingRoomHistory` (`EX_PARTY_MATCHING_ROOM_HISTORY`).
pub const EX_PARTY_MATCHING_ROOM_HISTORY: i16 = 0x1A8;
/// `ExRequestNewInvitePartyInquiry` (`EX_REQUEST_INVITE_PARTY`).
pub const EX_REQUEST_INVITE_PARTY: i16 = 0x2DF;
/// `GetPledgeCrestPreset`.
pub const EX_GET_PLEDGE_CREST_PRESET: i16 = 0x335;
/// `ExPartyRoomAnnounce`.
pub const EX_PARTY_ROOM_ANNOUNCE: i16 = 0x3BE;
/// `ExShowBaseAttributeCancelWindow`.
pub const EX_SHOW_BASE_ATTRIBUTE_CANCEL_WINDOW: i16 = 0x75;
/// `ExBaseAttributeCancelResult`.
pub const EX_BASE_ATTRIBUTE_CANCEL_RESULT: i16 = 0x76;
/// `ExChangeAttributeInfo`.
pub const EX_CHANGE_ATTRIBUTE_INFO: i16 = 0x117;
/// `ExChangeAttributeOk`.
pub const EX_CHANGE_ATTRIBUTE_OK: i16 = 0x118;
/// `ExChangeAttributeFail`.
pub const EX_CHANGE_ATTRIBUTE_FAIL: i16 = 0x119;
/// `ExShuttleInfo`.
pub const EX_SHUTTLE_INFO: i16 = 0xCE;
/// `ExShuttleGetOn`.
pub const EX_GETON_SHUTTLE: i16 = 0xCF;
/// `ExShuttleGetOff`.
pub const EX_GETOFF_SHUTTLE: i16 = 0xD0;
/// `ExShuttleMove`.
pub const EX_SHUTTLE_MOVE: i16 = 0xD1;
/// `ExMoveToLocationInShuttle`.
pub const EX_MOVE_TO_LOCATION_IN_SHUTTLE: i16 = 0xD2;
/// `ExStopMoveInShuttle`.
pub const EX_STOP_MOVE_LOCATION_IN_SHUTTLE: i16 = 0xD3;
/// `ExCloseCommission`.
pub const EX_CLOSE_COMMISSION: i16 = 0x115;
/// `Ex2ndPasswordCheck`.
pub const EX_2ND_PASSWORD_CHECK: i16 = 0x108;
/// `Ex2ndPasswordVerify`.
pub const EX_2ND_PASSWORD_VERIFY: i16 = 0x109;
/// `Ex2ndPasswordAck`.
pub const EX_2ND_PASSWORD_ACK: i16 = 0x10A;
/// `ExMentorList`.
pub const EX_MENTOR_LIST: i16 = 0x11E;
/// `ListMenteeWaiting`.
pub const EX_MENTEE_WAITING_LIST: i16 = 0x120;
/// `ExChooseShapeShiftingItem`.
pub const EX_CHOOSE_SHAPE_SHIFTING_ITEM: i16 = 0x12C;
/// `ExPutShapeShiftingTargetItemResult`.
pub const EX_PUT_SHAPE_SHIFTING_TARGET_ITEM_RESULT: i16 = 0x12D;
/// `ExPutShapeShiftingExtractionItemResult`.
pub const EX_PUT_SHAPE_SHIFTING_EXTRACTION_ITEM_RESULT: i16 = 0x12E;
/// `ExShapeShiftingResult`.
pub const EX_SHAPE_SHIFTING_RESULT: i16 = 0x12F;
/// `ExResponseBeautyList`.
pub const EX_RESPONSE_BEAUTY_LIST: i16 = 0x138;
/// `ExResponseBeautyRegistReset`.
pub const EX_RESPONSE_BEAUTY_REGIST_RESET: i16 = 0x139;
/// `ExBeautyItemList`.
pub const EX_BEAUTY_ITEM_LIST: i16 = 0x17C;
/// `ExEnchantOneOK`.
pub const EX_ENCHANT_ONE_OK: i16 = 0x16B;
/// `ExEnchantOneFail`.
pub const EX_ENCHANT_ONE_FAIL: i16 = 0x16C;
/// `ExEnchantOneRemoveOK`.
pub const EX_ENCHANT_ONE_REMOVE_OK: i16 = 0x16D;
/// `ExEnchantOneRemoveFail`.
pub const EX_ENCHANT_ONE_REMOVE_FAIL: i16 = 0x16E;
/// `ExEnchantTwoOK`.
pub const EX_ENCHANT_TWO_OK: i16 = 0x16F;
/// `ExEnchantTwoFail`.
pub const EX_ENCHANT_TWO_FAIL: i16 = 0x170;
/// `ExEnchantTwoRemoveOK`.
pub const EX_ENCHANT_TWO_REMOVE_OK: i16 = 0x171;
/// `ExEnchantTwoRemoveFail`.
pub const EX_ENCHANT_TWO_REMOVE_FAIL: i16 = 0x172;
/// `ExEnchantSucess`.
pub const EX_ENCHANT_SUCCESS: i16 = 0x173;
/// `ExEnchantFail`.
pub const EX_ENCHANT_FAIL: i16 = 0x174;
/// `ExEnchantRetryToPutItemOk`.
pub const EX_ENCHANT_RETRY_TO_PUT_ITEMS_OK: i16 = 0x175;
/// `ExEnchantRetryToPutItemFail`.
pub const EX_ENCHANT_RETRY_TO_PUT_ITEMS_FAIL: i16 = 0x176;
/// `ExShowFortressSiegeInfo`.
pub const EX_SHOW_FORTRESS_SIEGE_INFO: i16 = 0x17;
/// `ExShowFortressMapInfo`.
pub const EX_SHOW_FORTRESS_MAP_INFO: i16 = 0x7E;
/// `ExRaidBossSpawnInfo`.
pub const EX_RAID_BOSS_SPAWN_INFO: i16 = 0x1BC;
/// `ExUpgradeSystemResult`.
pub const EX_UPGRADE_SYSTEM_RESULT: i16 = 0x1D1;
/// `ExUpgradeSystemNormalResult`.
pub const EX_UPGRADE_SYSTEM_NORMAL_RESULT: i16 = 0x207;
/// `ExOlympiadRecord`.
pub const EX_OLYMPIAD_RECORD: i16 = 0x1FE;
/// `ExOlympiadMatchMakingResult`.
pub const EX_OLYMPIAD_MATCH_MAKING_RESULT: i16 = 0x224;
/// `MercenaryCastleWarCastleInfo`.
pub const EX_MERCENARY_CASTLEWAR_CASTLE_INFO: i16 = 0x237;
/// `MercenaryCastleWarCastleSiegeInfo`.
pub const EX_MERCENARY_CASTLEWAR_CASTLE_SIEGE_HUD_INFO: i16 = 0x238;
pub const EX_MERCENARY_CASTLEWAR_CASTLE_SIEGE_INFO: i16 = 0x239;
/// `MercenaryCastleWarCastleSiegeAttackerList`.
pub const EX_MERCENARY_CASTLEWAR_CASTLE_SIEGE_ATTACKER_LIST: i16 = 0x23A;
/// `MercenaryCastleWarCastleSiegeDefenderList`.
pub const EX_MERCENARY_CASTLEWAR_CASTLE_SIEGE_DEFENDER_LIST: i16 = 0x23B;
/// `MercenaryPledgeMemberList`.
pub const EX_PLEDGE_MERCENARY_MEMBER_LIST: i16 = 0x23C;
/// `PvpBookList`.
pub const EX_PVPBOOK_LIST: i16 = 0x23D;
/// `ExPkPenaltyList`.
pub const EX_PK_PENALTY_LIST: i16 = 0x27E;
/// `ExPkPenaltyListOnlyLoc`.
pub const EX_PK_PENALTY_LIST_ONLY_LOC: i16 = 0x27F;
/// `ExPenaltyItemDrop`.
pub const EX_PENALTY_ITEM_DROP: i16 = 0x2A1;
/// `ExPenaltyItemList`.
pub const EX_PENALTY_ITEM_LIST: i16 = 0x2A2;
/// `ExPenaltyItemRestore`.
pub const EX_PENALTY_ITEM_RESTORE: i16 = 0x2A3;
/// `ExPenaltyItemInfo`.
pub const EX_PENALTY_ITEM_INFO: i16 = 0x2A9;
/// `ExUserWatcherTargetList`.
pub const EX_USER_WATCHER_TARGET_LIST: i16 = 0x2A4;
/// `ExUserWatcherTargetStatus`.
pub const EX_USER_WATCHER_TARGET_STATUS: i16 = 0x2A5;
/// `ExResetSelectMultiEnchantScroll`.
pub const EX_RES_SELECT_MULTI_ENCHANT_SCROLL: i16 = 0x2EA;
/// `ExResultSetMultiEnchantItemList`.
pub const EX_RES_SET_MULTI_ENCHANT_ITEM_LIST: i16 = 0x2EB;
/// `ExResultMultiEnchantItemList`.
pub const EX_RES_MULTI_ENCHANT_ITEM_LIST: i16 = 0x2EC;
/// `ExReadyItemAutoPeel`.
pub const EX_READY_ITEM_AUTO_PEEL: i16 = 0x305;
/// `ExResultItemAutoPeel`.
pub const EX_RESULT_ITEM_AUTO_PEEL: i16 = 0x306;
/// `ExStopItemAutoPeel`.
pub const EX_STOP_ITEM_AUTO_PEEL: i16 = 0x307;
/// `ExDualInventorySwap` (Java's `EX_DUAL_INVENTORY_INFO`).
pub const EX_DUAL_INVENTORY_INFO: i16 = 0x336;
/// `ExSpExtractInfo`.
pub const EX_SP_EXTRACT_INFO: i16 = 0x337;
/// `ExSpExtractItem`.
pub const EX_SP_EXTRACT_ITEM: i16 = 0x338;
/// `CreateItemProbList`.
pub const EX_CREATE_ITEM_PROB_LIST: i16 = 0x396;
/// `VariationProbList`.
pub const EX_VARIATION_PROB_LIST: i16 = 0x399;
/// `ExUpgradeSystemProbList`.
pub const EX_UPGRADE_SYSTEM_PROB_LIST: i16 = 0x39B;
/// `CombinationProbList`.
pub const EX_COMBINATION_PROB_LIST: i16 = 0x39C;
/// `ExCharacterStyleUseItem` — also what `ExChatBackGroundSettingNotification`
/// writes its id as.
pub const EX_CHARACTER_STYLE_USE_ITEM: i16 = 0x3B8;
/// `ExCharacterStyleList` — also `ExChatBackgroundList`'s id.
pub const EX_CHARACTER_STYLE_LIST: i16 = 0x3B9;
/// `ExDieInfo`.
pub const EX_DIE_INFO: i16 = 0x221;
/// `ExNewSkillToLearnByLevelUp`.
pub const EX_NEW_SKILL_TO_LEARN_BY_LEVEL_UP: i16 = 0x100;
/// `ExCharacterStyleRegister`.
pub const EX_CHARACTER_STYLE_REGIST: i16 = 0x3BA;
/// `ExCharacterStyleSelect`.
pub const EX_CHARACTER_STYLE_SELECT: i16 = 0x3BB;
/// `ExCharacterStyleUpdateFavorite`.
pub const EX_CHARACTER_STYLE_UPDATE_FAVORITE: i16 = 0x3BC;
/// `ExCharacterStyleUnregister`.
pub const EX_CHARACTER_STYLE_UNREGIST: i16 = 0x3C2;
/// `ExUpgradeProb`.
pub const EX_UPGRADE_PROB: i16 = 0x3C3;
/// `ExRaidDropItemAnnounce`.
pub const EX_RAID_DROP_ITEM_ANNOUNCE: i16 = 0x241;
