//! Extended (`0xD0`) client sub-opcodes.

pub const REQUEST_MANOR_LIST: u16 = 0x01;
/// `RequestProcureCropList` — a player sells crops to a Manor Manager.
pub const REQUEST_PROCURE_CROP_LIST: u16 = 0x02;
/// `RequestSetSeed` — the manor owner submits the next-period seed setup.
pub const REQUEST_SET_SEED: u16 = 0x03;
/// `RequestSetCrop` — the manor owner submits the next-period crop setup.
pub const REQUEST_SET_CROP: u16 = 0x04;
pub const REQUEST_KEY_MAPPING: u16 = 0x21;
/// `RequestExRqItemLink` — a reader clicked a shift-clicked item link in a
/// chat line; the body is that item's object id. Answered with
/// `ExRpItemLink`, without which the link stays a bare "?".
pub const REQUEST_EX_RQ_ITEM_LINK: u16 = 0x1E;
pub const REQUEST_CHARACTER_NAME_CREATABLE: u16 = 0xA9;
/// `RequestEx2ndPasswordCheck` / `RequestEx2ndPasswordVerify` /
/// `RequestEx2ndPasswordReq` — the character-select PIN (`AUTHENTICATED`).
pub const REQUEST_EX_2ND_PASSWORD_CHECK: u16 = 0xA6;
pub const REQUEST_EX_2ND_PASSWORD_VERIFY: u16 = 0xA7;
pub const REQUEST_EX_2ND_PASSWORD_REQ: u16 = 0xA8;
/// `RequestChangeToAwakenedClass` — the answer to `ExChangeToAwakenedClass`:
/// 1 accepts the awakening.
pub const REQUEST_CALL_TO_CHANGE_CLASS: u16 = 0xA1;
pub const REQUEST_CHANGE_TO_AWAKENED_CLASS: u16 = 0xA2;
pub const REQUEST_USER_BAN_INFO: u16 = 0x15E;
/// `ExSendClientIni` — the client reports its `client.ini` after auth.
/// Mobius registers a `null` handler (no packet class), so it is consumed
/// and ignored.
pub const EX_SEND_CLIENT_INI: u16 = 0x104;
/// `RequestHardWareInfo` (G31) — the client's hardware fingerprint (MAC,
/// CPU, VGA, Windows build). Sendable at any connection state.
pub const REQUEST_HARDWARE_INFO: u16 = 0xAE;
/// `RequestFlyMove` — the next Sayune hop (the chosen location id).
pub const REQUEST_FLY_MOVE: u16 = 0x91;
/// `RequestFlyMoveStart` — the Sayune jump button was pressed.
pub const REQUEST_FLY_MOVE_START: u16 = 0xAD;
/// The My Teleports family: one Ex id whose first int picks the request
/// (`GamePacketHandler`'s special case — `ExClientPackets` lists 0x4E with a
/// null factory). 0 info, 1 save, 2 modify, 3 delete, 4 teleport, 5 change.
pub const EX_BOOKMARK_PACKET: u16 = 0x4E;
/// `RequestExMagicSkillUseGround` — a GROUND-target cast aimed at a world
/// position (G19, `PLAN_G19_GROUND_CHANNELING.md`).
pub const REQUEST_EX_MAGIC_SKILL_USE_GROUND: u16 = 0x41;
/// `EndScenePlayer` — the client's notice that a cinematic finished; the
/// body echoes the movie's client id.
pub const MOVE_TO_LOCATION_IN_AIR_SHIP: u16 = 0x20;
pub const MOVE_TO_LOCATION_AIR_SHIP: u16 = 0x35;
/// The lifts of Magmeld and Cruma Tower: on, off, and a step inside.
pub const REQUEST_SHUTTLE_GET_ON: u16 = 0x7C;
pub const REQUEST_SHUTTLE_GET_OFF: u16 = 0x7D;
pub const MOVE_TO_LOCATION_IN_SHUTTLE: u16 = 0x7E;
pub const CANNOT_MOVE_ANYMORE_IN_SHUTTLE: u16 = 0x7F;
/// The Ceremony of Chaos: join, cancel, give up, and the invitation.
pub const REQUEST_JOIN_CURIOUS_HOUSE: u16 = 0xBB;
pub const REQUEST_CANCEL_CURIOUS_HOUSE: u16 = 0xBC;
pub const REQUEST_LEAVE_CURIOUS_HOUSE: u16 = 0xBD;
pub const REQUEST_CURIOUS_HOUSE_HTML: u16 = 0xC1;
pub const REQUEST_EX_CUBE_GAME_CHANGE_TEAM: u16 = 0x57;
pub const END_SCENE_PLAYER: u16 = 0x58;
pub const REQUEST_EX_CUBE_GAME_READY_ANSWER: u16 = 0x59;
/// `RequestExEscapeScene` — the player pressed Esc during an escapable
/// cinematic (empty body).
pub const REQUEST_EX_ESCAPE_SCENE: u16 = 0x90;
/// `RequestConfirmTargetItem` — the augment window's first slot.
pub const REQUEST_CONFIRM_TARGET_ITEM: u16 = 0x26;
/// `RequestConfirmGemStone` — the augment window's fee slot.
pub const REQUEST_CONFIRM_GEMSTONE: u16 = 0x28;
/// `RequestConfirmCancelItem` — the augment *cancel* window's slot.
pub const REQUEST_CONFIRM_CANCEL_ITEM: u16 = 0x3F;
/// `RequestSaveKeyMapping` — store the client's key layout.
pub const REQUEST_SAVE_KEY_MAPPING: u16 = 0x22;
/// `RequestCursedWeaponList` — the client's cursed-weapon window opening.
pub const REQUEST_CURSED_WEAPON_LIST: u16 = 0x2A;
/// `RequestCursedWeaponLocation` — "where are they?" for that window.
pub const REQUEST_CURSED_WEAPON_LOCATION: u16 = 0x2B;
/// `SetPrivateStoreWholeMsg` — the package-sell store's title.
pub const SET_PRIVATE_STORE_WHOLE_MSG: u16 = 0x47;
/// Skill enchanting (G19, `PLAN_G19_SKILL_ENCHANT.md`).
pub const REQUEST_EX_ENCHANT_SKILL_INFO: u16 = 0x0E;
pub const REQUEST_EX_ENCHANT_SKILL: u16 = 0x0F;
pub const REQUEST_EX_ENCHANT_SKILL_INFO_DETAIL: u16 = 0x43;
/// Duels (G20) — `RequestDuelStart` / `AnswerStart` / `Surrender`.
pub const REQUEST_DUEL_START: u16 = 0x1B;
pub const REQUEST_DUEL_ANSWER_START: u16 = 0x1C;
pub const REQUEST_DUEL_SURRENDER: u16 = 0x42;
/// Olympiad observer mode: end / open list / refresh list.
pub const REQUEST_OLYMPIAD_OBSERVER_END: u16 = 0x29;
pub const REQUEST_OLYMPIAD_MATCH_LIST: u16 = 0x2E;
pub const REQUEST_EX_OLYMPIAD_MATCH_LIST_REFRESH: u16 = 0x85;
pub const REQUEST_GOTO_LOBBY: u16 = 0x33;
pub const REQUEST_CHANGE_PARTY_LEADER: u16 = 0x0C;
/// Mail / post (G30) — `RequestPostItemList` through
/// `RequestCancelPostAttachment`, Java's ex 0x62..0x6C block.
pub const REQUEST_POST_ITEM_LIST: u16 = 0x62;
pub const REQUEST_SEND_POST: u16 = 0x63;
pub const REQUEST_RECEIVED_POST_LIST: u16 = 0x64;
pub const REQUEST_DELETE_RECEIVED_POST: u16 = 0x65;
pub const REQUEST_RECEIVED_POST: u16 = 0x66;
pub const REQUEST_POST_ATTACHMENT: u16 = 0x67;
pub const REQUEST_REJECT_POST_ATTACHMENT: u16 = 0x68;
pub const REQUEST_SENT_POST_LIST: u16 = 0x69;
pub const REQUEST_DELETE_SENT_POST: u16 = 0x6A;
pub const REQUEST_SENT_POST: u16 = 0x6B;
pub const REQUEST_CANCEL_POST_ATTACHMENT: u16 = 0x6C;
/// `RequestRefundItem` — buy back items from the sell window's refund tab.
pub const REQUEST_REFUND_ITEM: u16 = 0x72;
/// `RequestBuySellUIClose` — the client closed a buy/sell window; the
/// server answers with a full inventory refresh (same as `RequestItemList`).
pub const REQUEST_BUY_SELL_UI_CLOSE: u16 = 0x73;
/// Command channels (MPCC): invite / answer / oust a party, and the CC
/// window's party-roster query.
pub const REQUEST_EX_ASK_JOIN_MPCC: u16 = 0x06;
pub const REQUEST_EX_ACCEPT_JOIN_MPCC: u16 = 0x07;
pub const REQUEST_EX_OUST_FROM_MPCC: u16 = 0x08;
pub const REQUEST_EX_MPCC_SHOW_PARTY_MEMBERS_INFO: u16 = 0x2D;
/// MPCC matching rooms (the CC counterpart of the party rooms).
pub const REQUEST_EX_LIST_MPCC_WAITING: u16 = 0x5A;
pub const REQUEST_EX_MANAGE_MPCC_ROOM: u16 = 0x5B;
pub const REQUEST_EX_JOIN_MPCC_ROOM: u16 = 0x5C;
pub const REQUEST_EX_OUST_FROM_MPCC_ROOM: u16 = 0x5D;
pub const REQUEST_EX_DISMISS_MPCC_ROOM: u16 = 0x5E;
pub const REQUEST_EX_WITHDRAW_MPCC_ROOM: u16 = 0x5F;
pub const REQUEST_EX_MPCC_PARTYMASTER_LIST: u16 = 0x61;
/// `RequestOustFromPartyRoom` (G30) — the room leader kicks a member.
pub const REQUEST_OUST_FROM_PARTY_ROOM: u16 = 0x09;
/// `RequestDismissPartyRoom` (G30) — the room leader disbands the room.
pub const REQUEST_DISMISS_PARTY_ROOM: u16 = 0x0A;
/// `RequestWithdrawPartyRoom` (G30) — leave the room you are in.
pub const REQUEST_WITHDRAW_PARTY_ROOM: u16 = 0x0B;
/// `RequestExitPartyMatchingWaitingRoom` (G30) — stop advertising yourself
/// as looking-for-party. No body.
pub const REQUEST_EXIT_PARTY_MATCHING_WAITING_ROOM: u16 = 0x25;
/// `RequestAskJoinPartyRoom` (G30) — invite a player to your room by name.
pub const REQUEST_ASK_JOIN_PARTY_ROOM: u16 = 0x2F;
/// `AnswerJoinPartyRoom` (G30) — accept/decline a room invitation.
pub const ANSWER_JOIN_PARTY_ROOM: u16 = 0x30;
/// `RequestListPartyMatchingWaitingRoom` (G30) — browse the players who are
/// advertising themselves as looking-for-party.
pub const REQUEST_LIST_PARTY_MATCHING_WAITING_ROOM: u16 = 0x31;
pub const REQUEST_PARTY_LOOT_MODIFICATION: u16 = 0x75;
pub const ANSWER_PARTY_LOOT_MODIFICATION: u16 = 0x76;
pub const REQUEST_SAVE_INVENTORY_ORDER: u16 = 0x24;
pub const REQUEST_STOP_MOVE: u16 = 0xED;
pub const EX_SEND_SELECTED_QUEST_ZONE_ID: u16 = 0xFF;
pub const REQUEST_AUTO_SOULSHOT: u16 = 0x0D;
/// `ExRequestAutoFish` — toggle the auto-fishing loop (G32).
pub const REQUEST_EX_AUTO_FISH: u16 = 0x105;
/// `RequestExTryToPutShapeShiftingTargetItem` — the item to restyle.
pub const REQUEST_EX_TRY_TO_PUT_SHAPE_SHIFTING_TARGET_ITEM: u16 = 0xC4;
/// `RequestExTryToPutShapeShiftingEnchantSupportItem` — the item to copy.
pub const REQUEST_EX_TRY_TO_PUT_SHAPE_SHIFTING_ENCHANT_SUPPORT_ITEM: u16 = 0xC5;
/// `RequestExCancelShape_Shifting_Item` — close the window.
pub const REQUEST_EX_CANCEL_SHAPE_SHIFTING_ITEM: u16 = 0xC6;
/// `RequestShapeShiftingItem` — apply the stone.
pub const REQUEST_SHAPE_SHIFTING_ITEM: u16 = 0xC7;
/// `RequestUserFactionInfo` — the factions window.
pub const REQUEST_USER_FACTION_INFO: u16 = 0x119;
/// `RequestItemEnsoul` — insert soul crystals into a weapon.
pub const REQUEST_ITEM_ENSOUL: u16 = 0x108;
/// `RequestTryEnSoulExtraction` — take one soul crystal option back out.
pub const REQUEST_TRY_EN_SOUL_EXTRACTION: u16 = 0x128;
/// `RequestExPledgeContributionRank` — every member's contribution.
pub const EX_PLEDGE_CONTRIBUTION_RANK: u16 = 0x13E;
/// `RequestExPledgeContributionInfo` — the player's own contribution.
pub const EX_PLEDGE_CONTRIBUTION_INFO: u16 = 0x13F;
/// `RequestExPledgeContributionReward` — claim the contribution fame.
pub const EX_PLEDGE_CONTRIBUTION_REWARD: u16 = 0x140;
/// `RequestExPledgeLevelUp` — the clan window's level-up button.
pub const EX_PLEDGE_LEVEL_UP: u16 = 0x141;
/// `RequestExPledgeMissionInfo` — open the clan mission window.
pub const EX_PLEDGE_MISSION_INFO: u16 = 0x142;
/// `RequestExPledgeMissionReward` — claim a clan mission.
pub const EX_PLEDGE_MISSION_REWARD: u16 = 0x143;
/// `RequestExPledgeMasteryInfo` — open the mastery tree.
pub const EX_PLEDGE_MASTERY_INFO: u16 = 0x144;
/// `RequestExPledgeMasterySet` — learn a mastery node.
pub const EX_PLEDGE_MASTERY_SET: u16 = 0x145;
/// `RequestExPledgeMasteryReset` — clear the tree.
pub const EX_PLEDGE_MASTERY_RESET: u16 = 0x146;
/// `RequestExPledgeSkillInfo` — one timed mastery skill's state.
pub const EX_PLEDGE_SKILL_INFO: u16 = 0x147;
/// `RequestExPledgeSkillActivate` — switch a timed mastery skill.
pub const EX_PLEDGE_SKILL_ACTIVATE: u16 = 0x148;
/// `RequestExPledgeItemList` — open the clan shop.
pub const EX_PLEDGE_ITEM_LIST: u16 = 0x149;
/// `RequestExPledgeAnnounce` — read the clan notice.
pub const EX_PLEDGE_ANNOUNCE: u16 = 0x14B;
/// `RequestExPledgeAnnounceSet` — write the clan notice.
pub const EX_PLEDGE_ANNOUNCE_SET: u16 = 0x14C;
/// `RequestExPledgeItemBuy` — buy from the clan shop.
pub const EX_PLEDGE_ITEM_BUY: u16 = 0x14F;
/// Item auction (G30.5): bid on / request info about an auctioneer's auction.
pub const REQUEST_BID_ITEM_AUCTION: u16 = 0x36;
pub const REQUEST_INFO_ITEM_AUCTION: u16 = 0x37;
/// `RequestAllCastleInfo` / `RequestAllFortressInfo` — sent by the world
/// map window when it opens (empty bodies).
pub const REQUEST_ALL_CASTLE_INFO: u16 = 0x39;
pub const REQUEST_ALL_FORTRESS_INFO: u16 = 0x3A;
/// `RequestFortressSiegeInfo` — every fortress under siege (empty body).
pub const REQUEST_FORTRESS_SIEGE_INFO: u16 = 0x3C;
/// `RequestFortressMapInfo` — one fortress (`fortId`).
pub const REQUEST_FORTRESS_MAP_INFO: u16 = 0x45;
/// `RequestExTryToPutEnchantTargetItem` — pick the item to enchant (`objectId`).
pub const REQUEST_EX_TRY_TO_PUT_ENCHANT_TARGET_ITEM: u16 = 0x49;
/// `RequestExCancelEnchantItem` — close the enchant window (empty body).
pub const REQUEST_EX_CANCEL_ENCHANT_ITEM: u16 = 0x4B;
/// `RequestExTryToPutEnchantSupportItem` — add a support item
/// (`supportObjId`, `enchantObjId`).
pub const REQUEST_EX_TRY_TO_PUT_ENCHANT_SUPPORT_ITEM: u16 = 0x4A;
/// `RequestExRemoveEnchantSupportItem` — clear the support (empty body).
pub const REQUEST_EX_REMOVE_ENCHANT_SUPPORT_ITEM: u16 = 0xE4;
/// `RequestExAddEnchantScrollItem` — scroll + target selection
/// (`scrollObjectId`, `enchantObjectId`).
pub const REQUEST_EX_ADD_ENCHANT_SCROLL_ITEM: u16 = 0xE3;
/// `RequestConfirmRefinerItem` — augment: pick the life stone (`targetObjId`,
/// `refinerObjId`).
pub const REQUEST_CONFIRM_REFINER_ITEM: u16 = 0x27;
/// `RequestRefine` — augment: apply (`targetObjId`, `mineralObjId`,
/// `feeObjId`, `feeCount:long`).
pub const REQUEST_REFINE: u16 = 0x3E;
/// `RequestRefineCancel` — remove an augment (`targetObjId`).
pub const REQUEST_REFINE_CANCEL: u16 = 0x40;
/// `RequestVoteNew` — recommend the currently-targeted player (`targetId`).
pub const REQUEST_VOTE_NEW: u16 = 0x7B;
/// `RequestDispel` — alt+click a buff icon to cancel it (`objectId`,
/// `skillId`, `skillLevel:short`, `skillSubLevel:short`).
pub const REQUEST_DISPEL: u16 = 0x48;
/// Clan entry (recruitment) queries the clan window fires on open.
/// `RequestPledgeRecruitInfo` (`clanId`) asks for a clan's recruitment
/// summary; the waiting/apply ones are empty-bodied status polls, and
/// `RequestPledgeRecruitBoardSearch` (`clanLevel`, `karma`, `type`,
/// `query:string`, `sort`, `descending`, `page`, `applicationType`) is the
/// recruit-board tab's filter search. The rest of the
/// `RequestPledgeRecruit*` family (board access/detail, waiting
/// list management, draft list) is the G18 `ClanEntryManager` port.
pub const REQUEST_PLEDGE_POWER_GRADE_LIST: u16 = 0x13;
pub const REQUEST_PLEDGE_MEMBER_POWER_INFO: u16 = 0x14;
/// `RequestPledgeSetAcademyMaster` — pair/unpair an academy member with a
/// sponsor (G18.6).
pub const REQUEST_PLEDGE_SET_ACADEMY_MASTER: u16 = 0x12;
pub const REQUEST_PLEDGE_SET_MEMBER_POWER_GRADE: u16 = 0x15;
pub const REQUEST_PLEDGE_MEMBER_INFO: u16 = 0x16;
pub const REQUEST_PLEDGE_REORGANIZE_MEMBER: u16 = 0x2C;
pub const REQUEST_PLEDGE_WAR_LIST: u16 = 0x17;
pub const REQUEST_EX_PLEDGE_CREST_LARGE: u16 = 0x10;
pub const REQUEST_EX_SET_PLEDGE_CREST_LARGE: u16 = 0x11;
pub const REQUEST_PLEDGE_RECRUIT_INFO: u16 = 0xD3;
pub const REQUEST_PLEDGE_RECRUIT_BOARD_SEARCH: u16 = 0xD4;
pub const REQUEST_PLEDGE_WAITING_APPLIED: u16 = 0xD8;
pub const REQUEST_PLEDGE_RECRUIT_APPLY_INFO: u16 = 0xDE;
pub const REQUEST_PLEDGE_RECRUIT_BOARD_ACCESS: u16 = 0xD5;
pub const REQUEST_PLEDGE_RECRUIT_BOARD_DETAIL: u16 = 0xD6;
pub const REQUEST_PLEDGE_WAITING_APPLY: u16 = 0xD7;
pub const REQUEST_PLEDGE_WAITING_LIST: u16 = 0xD9;
pub const REQUEST_PLEDGE_WAITING_USER: u16 = 0xDA;
pub const REQUEST_PLEDGE_WAITING_USER_ACCEPT: u16 = 0xDB;
pub const REQUEST_PLEDGE_DRAFT_LIST_SEARCH: u16 = 0xDC;
pub const REQUEST_PLEDGE_DRAFT_LIST_APPLY: u16 = 0xDD;
pub const REQUEST_PLEDGE_SIGN_IN_FOR_OPEN_JOINING_METHOD: u16 = 0x111;
/// The Beauty Shop.
pub const REQUEST_SHOW_BEAUTY_LIST: u16 = 0xCA;
pub const REQUEST_REGIST_BEAUTY: u16 = 0xCB;
pub const REQUEST_SHOW_RESET_SHOP_LIST: u16 = 0xCD;
pub const NOTIFY_EXIT_BEAUTY_SHOP: u16 = 0xE1;
/// The ability tree (`clientpackets/ability`).
pub const REQUEST_ACQUIRE_ABILITY_LIST: u16 = 0xE9;
pub const REQUEST_ABILITY_LIST: u16 = 0xEA;
pub const REQUEST_RESET_ABILITY_POINT: u16 = 0xEB;
pub const REQUEST_CHANGE_ABILITY_POINT: u16 = 0xEC;
pub const REQUEST_ABILITY_WND_OPEN: u16 = 0xEE;
pub const REQUEST_ABILITY_WND_CLOSE: u16 = 0xEF;
/// Elemental attributes.
pub const REQUEST_EX_REMOVE_ITEM_ATTRIBUTE: u16 = 0x23;
pub const REQUEST_EX_ENCHANT_ITEM_ATTRIBUTE: u16 = 0x32;
pub const SEND_CHANGE_ATTRIBUTE_TARGET_ITEM: u16 = 0xB0;
pub const REQUEST_CHANGE_ATTRIBUTE_ITEM: u16 = 0xB1;
pub const REQUEST_CHANGE_ATTRIBUTE_CANCEL: u16 = 0xB2;
/// Mentoring (`clientpackets/mentoring`).
pub const CONFIRM_MENTEE_ADD: u16 = 0xB4;
pub const REQUEST_MENTOR_CANCEL: u16 = 0xB5;
pub const REQUEST_MENTOR_LIST: u16 = 0xB6;
pub const REQUEST_MENTEE_ADD: u16 = 0xB7;
pub const REQUEST_MENTEE_WAITING_LIST: u16 = 0xB8;
/// `clientpackets/training/NotifyTrainingRoomEnd`.
pub const NOTIFY_TRAINING_ROOM_END: u16 = 0xF3;
/// Compound (`clientpackets/compound`).
pub const REQUEST_NEW_ENCHANT_PUSH_ONE: u16 = 0xF4;
pub const REQUEST_NEW_ENCHANT_REMOVE_ONE: u16 = 0xF5;
pub const REQUEST_NEW_ENCHANT_PUSH_TWO: u16 = 0xF6;
pub const REQUEST_NEW_ENCHANT_REMOVE_TWO: u16 = 0xF7;
pub const REQUEST_NEW_ENCHANT_CLOSE: u16 = 0xF8;
pub const REQUEST_NEW_ENCHANT_TRY: u16 = 0xF9;
pub const REQUEST_NEW_ENCHANT_RETRY_TO_PUT_ITEMS: u16 = 0xFA;
/// Alchemy (`clientpackets/alchemy`).
pub const REQUEST_ALCHEMY_SKILL_LIST: u16 = 0x100;
pub const REQUEST_ALCHEMY_TRY_MIX_CUBE: u16 = 0x101;
pub const REQUEST_ALCHEMY_CONVERSION: u16 = 0x102;
/// The Monster Book (`clientpackets/monsterbook`).
pub const REQUEST_MONSTER_BOOK_OPEN: u16 = 0x12D;
pub const REQUEST_MONSTER_BOOK_CLOSE: u16 = 0x12E;
pub const REQUEST_MONSTER_BOOK_REWARD: u16 = 0x12F;
/// Commission / auction house (`clientpackets/commission`).
pub const REQUEST_COMMISSION_REGISTRABLE_ITEM_LIST: u16 = 0x98;
pub const REQUEST_COMMISSION_INFO: u16 = 0x99;
pub const REQUEST_COMMISSION_REGISTER: u16 = 0x9A;
pub const REQUEST_COMMISSION_CANCEL: u16 = 0x9B;
pub const REQUEST_COMMISSION_DELETE: u16 = 0x9C;
pub const REQUEST_COMMISSION_LIST: u16 = 0x9D;
pub const REQUEST_COMMISSION_BUY_INFO: u16 = 0x9E;
pub const REQUEST_COMMISSION_BUY_ITEM: u16 = 0x9F;
pub const REQUEST_COMMISSION_REGISTERED_ITEM: u16 = 0xA0;
// R12: the smaller client packets.
pub const REQUEST_WRITE_HERO_WORDS: u16 = 0x05;
pub const REQUEST_EX_FISH_RANKING: u16 = 0x18;
pub const REQUEST_EX_CHANGE_NAME: u16 = 0x38;
pub const REQUEST_ALL_AGIT_INFO: u16 = 0x3B;
pub const REQUEST_GET_BOSS_RECORD: u16 = 0x3D;
pub const REQUEST_PVP_MATCH_RECORD: u16 = 0x46;
pub const REQUEST_CHANGE_NICKNAME_COLOR: u16 = 0x4C;
pub const REQUEST_RESET_NICKNAME: u16 = 0x4D;
pub const REQUEST_WITHDRAW_PREMIUM_ITEM: u16 = 0x4F;
pub const REQUEST_SEED_PHASE: u16 = 0x60;
pub const ANSWER_COUPLE_ACTION: u16 = 0x77;
pub const REQUEST_ADD_EXPAND_QUEST_ALARM: u16 = 0x7A;
pub const REQUEST_EX_ADD_CONTACT_TO_CONTACT_LIST: u16 = 0x81;
pub const REQUEST_EX_DELETE_CONTACT_FROM_CONTACT_LIST: u16 = 0x82;
pub const REQUEST_EX_SHOW_CONTACT_LIST: u16 = 0x83;
pub const REQUEST_EX_FRIEND_LIST_EXTENDED: u16 = 0x84;
pub const REQUEST_CRYSTALLIZE_ESTIMATE: u16 = 0x8E;
pub const REQUEST_CRYSTALLIZE_ITEM_CANCEL: u16 = 0x8F;
pub const REQUEST_FRIEND_DETAIL_INFO: u16 = 0x94;
pub const REQUEST_UPDATE_FRIEND_MEMO: u16 = 0x95;
pub const REQUEST_UPDATE_BLOCK_MEMO: u16 = 0x96;
pub const REQUEST_CLAN_ASK_JOIN_BY_NAME: u16 = 0xB9;
pub const REQUEST_IN_ZONE_WAITING_TIME: u16 = 0xBA;
pub const REQUEST_DIVIDE_ADENA_START: u16 = 0xE6;
pub const REQUEST_DIVIDE_ADENA_CANCEL: u16 = 0xE7;
pub const REQUEST_DIVIDE_ADENA: u16 = 0xE8;
pub const REQUEST_TARGET_ACTION_MENU: u16 = 0xFE;
pub const REQUEST_PARTY_MATCHING_HISTORY: u16 = 0x11C;
pub const REQUEST_BLOCK_MEMO_INFO: u16 = 0x127;
pub const REQUEST_RAIDBOSS_SPAWN_INFO: u16 = 0x129;
pub const REQUEST_RAID_SERVER_INFO: u16 = 0x12A;
pub const REQUEST_ITEM_AUCTION_STATUS: u16 = 0x12C;
/// `BrEventRankerList` — the event ranking request.
pub const BR_EVENT_RANKER_LIST: u16 = 0x78;
