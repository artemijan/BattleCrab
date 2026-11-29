//! Extended (`0xD0`) client sub-opcodes.

pub const REQUEST_MANOR_LIST: u16 = 0x01;
/// `RequestProcureCropList` — a player sells crops to a Manor Manager.
pub const REQUEST_PROCURE_CROP_LIST: u16 = 0x02;
/// `RequestSetSeed` — the manor owner submits the next-period seed setup.
pub const REQUEST_SET_SEED: u16 = 0x03;
/// `RequestSetCrop` — the manor owner submits the next-period crop setup.
pub const REQUEST_SET_CROP: u16 = 0x04;
/// `RequestWriteHeroWords` — a hero's words for the diary window.
pub const EX_WRITE_HERO_WORDS: u16 = 0x05;
/// `RequestExFishRanking` — Java only logs it.
pub const EX_FISH_RANKING: u16 = 0x18;
/// `RequestExChangeName` — Java only logs it.
pub const EX_CHANGE_NAME: u16 = 0x38;
/// `RequestAllAgitInfo` — the clan hall list.
pub const EX_SHOW_AGIT_INFO: u16 = 0x3B;
/// `RequestGetBossRecord` — Java only logs it ("unused packet").
pub const EX_GET_BOSS_RECORD: u16 = 0x3D;
/// `RequestChangeNicknameColor` — the older title-colour window's answer.
pub const EX_CHANGE_NICKNAME_COLOR: u16 = 0x4C;
/// `RequestResetNickname` — clear the title and its colour.
pub const EX_REQUEST_RESET_NICKNAME: u16 = 0x4D;
/// `AnswerCoupleAction` — the answer to `ExAskCoupleAction`.
pub const EX_ANSWER_COUPLE_ACTION: u16 = 0x7A;
/// `RequestSeedPhase` — the Gracia seed map.
pub const EX_SEED_PHASE: u16 = 0x60;
/// `RequestPostItemFee` — the attachment fee preview.
pub const EX_POST_ITEM_FEE: u16 = 0x6D;
/// `BrEventRankerList` — an event's top rankers.
pub const EX_BR_LOAD_EVENT_TOP_RANKERS_REQ: u16 = 0x7B;
/// `RequestAddExpandQuestAlarm` — a quest's kill counters.
pub const EX_QUEST_NPC_LOG_LIST: u16 = 0x7D;
/// `RequestExAddContactToContactList`.
pub const EX_ADD_POST_FRIEND: u16 = 0x84;
/// `RequestExDeleteContactFromContactList`.
pub const EX_DELETE_POST_FRIEND: u16 = 0x85;
/// `RequestExShowContactList`.
pub const EX_SHOW_POST_FRIEND: u16 = 0x86;
/// `RequestExFriendListExtended`.
pub const EX_FRIEND_LIST_FOR_POSTBOX: u16 = 0x87;
/// `RequestFriendDetailInfo`.
pub const EX_FRIEND_DETAIL_INFO: u16 = 0x97;
/// `RequestUpdateFriendMemo`.
pub const EX_UPDATE_FRIEND_MEMO: u16 = 0x98;
/// `RequestBlockMemo` — Java runs the friend memo update.
pub const EX_UPDATE_BLOCK_MEMO: u16 = 0x99;
/// `RequestClanAskJoinByName`.
pub const EX_JOIN_PLEDGE_BY_NAME: u16 = 0xBC;
/// `RequestInzoneWaitingTime` — `0` hides the window.
pub const EX_INZONE_WAITING_TIME: u16 = 0xBD;
/// `RequestDivideAdenaStart`.
pub const EX_DIVIDE_ADENA_START: u16 = 0xE9;
/// `RequestDivideAdenaCancel`.
pub const EX_DIVIDE_ADENA_CANCEL: u16 = 0xEA;
/// `RequestDivideAdena`.
pub const EX_DIVIDE_ADENA: u16 = 0xEB;
/// `RequestWithDrawPremiumItem`.
pub const EX_WITHDRAW_PREMIUM_ITEM: u16 = 0x4F;
/// `RequestCrystallizeEstimate`.
pub const EX_REQUEST_CRYSTALITEM_INFO: u16 = 0x91;
/// `RequestCrystallizeItemCancel`.
pub const EX_REQUEST_CRYSTALITEM_CANCEL: u16 = 0x92;
/// `RequestTargetActionMenu`.
pub const EX_TARGET: u16 = 0x100;
/// `RequestPCCafeCouponUse` — logged only.
pub const EX_PCCAFE_COUPON_USE: u16 = 0x19;
/// `RequestCreatePledge`.
pub const EX_CREATE_PLEDGE: u16 = 0x14F;
/// `ExInteractModify` — the party/friend invite preferences.
pub const EX_INTERACT_MODIFY: u16 = 0x161;
/// `ExOpenHtml`.
pub const EX_OPEN_HTML: u16 = 0x166;
/// `RequestPartyMatchingHistory`.
pub const EX_PARTY_MATCHING_ROOM_HISTORY: u16 = 0x11E;
/// `RequestNewInvitePartyInquiry`.
pub const EX_REQUEST_INVITE_PARTY: u16 = 0x221;
/// `RequestSetPledgeCrestPreset`.
pub const EX_SET_PLEDGE_CREST_PRESET: u16 = 0x267;
/// `RequestGetPledgeCrestPreset`.
pub const EX_GET_PLEDGE_CREST_PRESET: u16 = 0x268;
/// `RequestPartyMatchingAnnounce`.
pub const EX_PARTY_ROOM_ANNOUNCE: u16 = 0x2D4;
/// `ExSetStatusBonus`.
pub const EX_SET_STATUS_BONUS: u16 = 0x194;
/// `ExResetStatusBonus`.
pub const EX_RESET_STATUS_BONUS: u16 = 0x195;
/// `RequestMultisellList`.
pub const EX_MULTI_SELL_LIST: u16 = 0x1A1;
/// `ExSaveItemAnnounceSetting`.
pub const EX_SAVE_ITEM_ANNOUNCE_SETTING: u16 = 0x1A2;
pub const REQUEST_KEY_MAPPING: u16 = 0x21;
/// `RequestExRqItemLink` — a reader clicked a shift-clicked item link in a
/// chat line; the body is that item's object id. Answered with
/// `ExRpItemLink`, without which the link stays a bare "?".
pub const REQUEST_EX_RQ_ITEM_LINK: u16 = 0x1E;
pub const REQUEST_CHARACTER_NAME_CREATABLE: u16 = 0xAC;
/// `RequestChangeToAwakenedClass` — the answer to `ExChangeToAwakenedClass`:
/// 1 accepts the awakening.
pub const REQUEST_CHANGE_TO_AWAKENED_CLASS: u16 = 0xA5;
pub const REQUEST_USER_BAN_INFO: u16 = 0x160;
/// `ExRequestClassChange` — the class picked in the transfer window.
pub const EX_REQUEST_CLASS_CHANGE: u16 = 0x167;
/// `ExRequestClassChangeVerifying` — may the class-change button light?
pub const EX_REQUEST_CLASS_CHANGE_VERIFYING: u16 = 0x168;
/// `ExClassChange` — the class-change coupon window's confirm.
pub const EX_CLASS_CHANGE: u16 = 0x2CB;
/// `ExSendClientIni` (Essence `EX_CLIENT_INI`) — the client reports its
/// `client.ini` after auth.
/// Mobius registers a `null` handler (no packet class), so it is consumed
/// and ignored.
pub const EX_SEND_CLIENT_INI: u16 = 0x106;
/// `RequestHardWareInfo` (G31) — the client's hardware fingerprint (MAC,
/// CPU, VGA, Windows build). Sendable at any connection state.
pub const REQUEST_HARDWARE_INFO: u16 = 0xB1;
/// `RequestFlyMove` — the next Sayune hop (the chosen location id).
pub const REQUEST_FLY_MOVE: u16 = 0x94;
/// `RequestFlyMoveStart` — the Sayune jump button was pressed.
pub const REQUEST_FLY_MOVE_START: u16 = 0xB0;
/// `RequestExMagicSkillUseGround` — a GROUND-target cast aimed at a world
/// position (G19, PLAN_G19_GROUND_CHANNELING.md).
pub const REQUEST_EX_MAGIC_SKILL_USE_GROUND: u16 = 0x41;
/// `EndScenePlayer` — the client's notice that a cinematic finished; the
/// body echoes the movie's client id.
pub const END_SCENE_PLAYER: u16 = 0x58;
/// `RequestExEscapeScene` — the player pressed Esc during an escapable
/// cinematic (empty body).
pub const REQUEST_EX_ESCAPE_SCENE: u16 = 0x93;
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
/// Skill enchanting (G19, PLAN_G19_SKILL_ENCHANT.md).
pub const REQUEST_EX_ENCHANT_SKILL_INFO: u16 = 0x0E;
pub const REQUEST_EX_ENCHANT_SKILL: u16 = 0x0F;
pub const REQUEST_EX_ENCHANT_SKILL_INFO_DETAIL: u16 = 0x43;
/// Essence's star enchant window: `RequestExSkillEnchantInfo` and
/// `RequestExSkillEnchantCharge`.
pub const EX_SKILL_ENCHANT_INFO: u16 = 0x273;
pub const EX_SKILL_ENCHANT_CHARGE: u16 = 0x274;
/// The L-Coin pair: `RequestExtractSkillEnchant` turns a +N into a
/// guaranteed coupon, `RequestSkillEnchantConfirm` spends one.
pub const EX_EXTRACT_SKILL_ENCHANT: u16 = 0x2AE;
pub const EX_REQUEST_SKILL_ENCHANT_CONFIRM: u16 = 0x2AF;
/// Duels (G20) — `RequestDuelStart` / `AnswerStart` / `Surrender`.
pub const REQUEST_DUEL_START: u16 = 0x1B;
pub const REQUEST_DUEL_ANSWER_START: u16 = 0x1C;
pub const REQUEST_DUEL_SURRENDER: u16 = 0x42;
/// Olympiad observer mode: end / open list / refresh list.
pub const REQUEST_OLYMPIAD_OBSERVER_END: u16 = 0x29;
pub const REQUEST_OLYMPIAD_MATCH_LIST: u16 = 0x2E;
pub const REQUEST_EX_OLYMPIAD_MATCH_LIST_REFRESH: u16 = 0x88;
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
pub const REQUEST_REFUND_ITEM: u16 = 0x75;
/// `RequestBuySellUIClose` — the client closed a buy/sell window; the
/// server answers with a full inventory refresh (same as `RequestItemList`).
pub const REQUEST_BUY_SELL_UI_CLOSE: u16 = 0x76;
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
pub const REQUEST_PARTY_LOOT_MODIFICATION: u16 = 0x78;
pub const ANSWER_PARTY_LOOT_MODIFICATION: u16 = 0x79;
pub const REQUEST_SAVE_INVENTORY_ORDER: u16 = 0x24;
pub const REQUEST_STOP_MOVE: u16 = 0xF0;
pub const EX_SEND_SELECTED_QUEST_ZONE_ID: u16 = 0x101;
pub const REQUEST_AUTO_SOULSHOT: u16 = 0x0D;
/// `ExRequestAutoFish` — toggle the auto-fishing loop (G32).
pub const REQUEST_EX_AUTO_FISH: u16 = 0x107;
/// `RequestItemEnsoul` — insert soul crystals into a weapon.
pub const REQUEST_ITEM_ENSOUL: u16 = 0x10A;
/// `RequestPledgeBonusOpen`/`RewardList`/`Reward` — the clan bonus window.
pub const REQUEST_PLEDGE_BONUS_OPEN: u16 = 0x124;
pub const REQUEST_PLEDGE_BONUS_REWARD_LIST: u16 = 0x125;
pub const REQUEST_PLEDGE_BONUS_REWARD: u16 = 0x126;
/// The Pledge V3 window: `RequestExPledgeV3Info` (`c page`),
/// `RequestExPledgeEnemyInfoList` (`d clanId`), `RequestExPledgeEnemyRegister`
/// (sized name), `RequestExPledgeEnemyDelete` (`d clanId`) and
/// `RequestExPledgeV3SetAnnounce` (sized text, `c showOnEnter`).
pub const REQUEST_EX_PLEDGE_V3_INFO: u16 = 0x1CA;
pub const REQUEST_EX_PLEDGE_ENEMY_INFO_LIST: u16 = 0x1CB;
pub const REQUEST_EX_PLEDGE_ENEMY_REGISTER: u16 = 0x1CC;
pub const REQUEST_EX_PLEDGE_ENEMY_DELETE: u16 = 0x1CD;
pub const REQUEST_EX_PLEDGE_V3_SET_ANNOUNCE: u16 = 0x1CF;
/// The donation window: `RequestExPledgeDonationInfo` (empty),
/// `RequestExPledgeDonationRequest` (`c type`) and
/// `RequestExPledgeContributionList` (empty).
pub const REQUEST_EX_PLEDGE_DONATION_INFO: u16 = 0x1F5;
pub const REQUEST_EX_PLEDGE_DONATION_REQUEST: u16 = 0x1F6;
pub const REQUEST_EX_PLEDGE_CONTRIBUTION_LIST: u16 = 0x1F7;
/// `ExRequestActivateAutoShortcut` (`h position`, `c active`) and
/// `ExAutoPlaySetting` (the auto-play window): Essence's auto play.
pub const EX_REQUEST_ACTIVATE_AUTO_SHORTCUT: u16 = 0x173;
pub const EX_AUTO_PLAY_SETTING: u16 = 0x179;
/// The client teleport window: `ExRequestTeleport` (`d teleportId`),
/// `ExRequestTeleportFavoriteList` (empty), `ExRequestTeleportFavoritesUIToggle`
/// (`c enable`), `ExRequestTeleportFavoritesAddDel` (`c enable, d teleportId`),
/// `RequestRaidTeleportInfo` (empty) and `ExTeleportToRaidPosition`
/// (`d raidId`).
pub const EX_REQUEST_TELEPORT: u16 = 0x169;
pub const EX_TELEPORT_FAVORITES_LIST: u16 = 0x1B5;
pub const EX_TELEPORT_FAVORITES_UI_TOGGLE: u16 = 0x1B6;
pub const EX_TELEPORT_FAVORITES_ADD_DEL: u16 = 0x1B7;
/// The Essence quest window: `RequestExTeleportUI` (empty),
/// `RequestExQuestTeleport` / `Cancel` / `Complete` (`d questId`),
/// `RequestExQuestAccept` (`d questId, c accepted`) and the three empty
/// list requests.
pub const EX_TELEPORT_UI: u16 = 0x259;
pub const EX_QUEST_TELEPORT: u16 = 0x26C;
pub const EX_QUEST_ACCEPT: u16 = 0x26D;
pub const EX_QUEST_CANCEL: u16 = 0x26E;
pub const EX_QUEST_COMPLETE: u16 = 0x26F;
pub const EX_QUEST_NOTIFICATION_ALL: u16 = 0x270;
pub const EX_QUEST_UI: u16 = 0x271;
pub const EX_QUEST_ACCEPTABLE_LIST: u16 = 0x272;
pub const EX_RAID_TELEPORT_INFO: u16 = 0x19A;
pub const EX_TELEPORT_TO_RAID_POSITION: u16 = 0x19B;
/// Shared locations: `ExRequestSharingLocationUi` (empty),
/// `ExRequestSharedLocationTeleportUi` and `ExRequestSharedLocationTeleport`
/// (`d id * 256 + 1`).
pub const EX_SHARED_POSITION_SHARING_UI: u16 = 0x1A4;
pub const EX_SHARED_POSITION_TELEPORT_UI: u16 = 0x1A5;
pub const EX_SHARED_POSITION_TELEPORT: u16 = 0x1A6;
/// `AllyCreate` (`d objectId`, sized name): Essence's alliance window.
pub const EX_ALLIANCE_CREATE: u16 = 0x2D7;
/// `RequestTryEnSoulExtraction` — take one soul crystal option back out.
pub const REQUEST_TRY_EN_SOUL_EXTRACTION: u16 = 0x12A;
/// Item auction (G30.5): bid on / request info about an auctioneer's auction.
pub const REQUEST_BID_ITEM_AUCTION: u16 = 0x36;
pub const REQUEST_INFO_ITEM_AUCTION: u16 = 0x37;
/// `RequestAllCastleInfo` / `RequestAllFortressInfo` — sent by the world
/// map window when it opens (empty bodies).
pub const REQUEST_ALL_CASTLE_INFO: u16 = 0x39;
pub const REQUEST_ALL_FORTRESS_INFO: u16 = 0x3A;
/// `RequestExTryToPutEnchantTargetItem` — pick the item to enchant (`objectId`).
pub const REQUEST_EX_TRY_TO_PUT_ENCHANT_TARGET_ITEM: u16 = 0x49;
/// `RequestExCancelEnchantItem` — close the enchant window (empty body).
pub const REQUEST_EX_CANCEL_ENCHANT_ITEM: u16 = 0x4B;
/// `RequestExTryToPutEnchantSupportItem` — add a support item
/// (`supportObjId`, `enchantObjId`).
pub const REQUEST_EX_TRY_TO_PUT_ENCHANT_SUPPORT_ITEM: u16 = 0x4A;
/// `RequestExRemoveEnchantSupportItem` — clear the support (empty body).
pub const REQUEST_EX_REMOVE_ENCHANT_SUPPORT_ITEM: u16 = 0xE7;
/// `RequestExAddEnchantScrollItem` — scroll + target selection
/// (`scrollObjectId`, `enchantObjectId`).
pub const REQUEST_EX_ADD_ENCHANT_SCROLL_ITEM: u16 = 0xE6;
/// `RequestConfirmRefinerItem` — augment: pick the life stone (`targetObjId`,
/// `refinerObjId`).
pub const REQUEST_CONFIRM_REFINER_ITEM: u16 = 0x27;
/// `RequestRefine` — augment: apply (`targetObjId`, `mineralObjId`,
/// `feeObjId`, `feeCount:long`).
pub const REQUEST_REFINE: u16 = 0x3E;
/// `RequestRefineCancel` — remove an augment (`targetObjId`).
pub const REQUEST_REFINE_CANCEL: u16 = 0x40;
/// `RequestVoteNew` — recommend the currently-targeted player (`targetId`).
pub const REQUEST_VOTE_NEW: u16 = 0x7E;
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
pub const REQUEST_PLEDGE_RECRUIT_INFO: u16 = 0xD6;
pub const REQUEST_PLEDGE_RECRUIT_BOARD_SEARCH: u16 = 0xD7;
pub const REQUEST_PLEDGE_WAITING_APPLIED: u16 = 0xDB;
pub const REQUEST_PLEDGE_RECRUIT_APPLY_INFO: u16 = 0xE1;
pub const REQUEST_PLEDGE_RECRUIT_BOARD_ACCESS: u16 = 0xD8;
pub const REQUEST_PLEDGE_RECRUIT_BOARD_DETAIL: u16 = 0xD9;
pub const REQUEST_PLEDGE_WAITING_APPLY: u16 = 0xDA;
pub const REQUEST_PLEDGE_WAITING_LIST: u16 = 0xDC;
pub const REQUEST_PLEDGE_WAITING_USER: u16 = 0xDD;
pub const REQUEST_PLEDGE_WAITING_USER_ACCEPT: u16 = 0xDE;
pub const REQUEST_PLEDGE_DRAFT_LIST_SEARCH: u16 = 0xDF;
pub const REQUEST_PLEDGE_DRAFT_LIST_APPLY: u16 = 0xE0;
pub const REQUEST_PLEDGE_SIGN_IN_FOR_OPEN_JOINING_METHOD: u16 = 0x113;

/// The four-slot dye panel: `RequestNewHennaList` (empty),
/// `RequestNewHennaEquip` (`c slot, d itemObjectId, d costItemId`),
/// `RequestNewHennaUnequip` (`c slot, d costItemId`) and
/// `RequestNewHennaUnequipInfo` (`d dyeId`).
pub const REQUEST_NEW_HENNA_LIST: u16 = 0x21B;
pub const REQUEST_NEW_HENNA_EQUIP: u16 = 0x21C;
pub const REQUEST_NEW_HENNA_UNEQUIP: u16 = 0x21D;
pub const REQUEST_NEW_HENNA_UNEQUIP_INFO: u16 = 0x255;
/// The dye potentials: `RequestNewHennaPotenSelect` (`c slot, d potenId`),
/// `RequestNewHennaPotenEnchant` (`c slot, d costItemId`),
/// `ExRequestNewHennaEnchantReset` (`d costItemId`),
/// `RequestNewHennaPotenOpenslotProbInfo` (`d slot`) and
/// `RequestNewHennaPotenOpenslot` (`d slot, d step, d feeItemId`).
pub const REQUEST_NEW_HENNA_POTEN_SELECT: u16 = 0x21E;
pub const REQUEST_NEW_HENNA_POTEN_ENCHANT: u16 = 0x21F;
pub const EX_REQUEST_NEW_HENNA_ENCHANT_RESET: u16 = 0x283;
pub const REQUEST_NEW_HENNA_POTEN_OPENSLOT_PROB_INFO: u16 = 0x2BA;
pub const REQUEST_NEW_HENNA_POTEN_OPENSLOT: u16 = 0x2BB;
/// The elemental spirit window: `ExElementalSpiritInfo` (`c type`),
/// `…ExtractInfo` and `…Extract` (`c type`), `…EvolutionInfo` and
/// `…Evolution` (`c type`), `…SetTalent` (`c type, c 4, then per
/// characteristic c id, c points`), `ExElementalInitTalent` (`c type`),
/// `…AbsorbInfo` (`c unk, c type`) and `…Absorb` (`c type, d 1, d itemId,
/// d amount`).
pub const EX_ELEMENTAL_SPIRIT_INFO: u16 = 0x152;
pub const EX_ELEMENTAL_SPIRIT_EXTRACT_INFO: u16 = 0x153;
pub const EX_ELEMENTAL_SPIRIT_EXTRACT: u16 = 0x154;
pub const EX_ELEMENTAL_SPIRIT_EVOLUTION_INFO: u16 = 0x155;
pub const EX_ELEMENTAL_SPIRIT_EVOLUTION: u16 = 0x156;
pub const EX_ELEMENTAL_SPIRIT_SET_TALENT: u16 = 0x157;
pub const EX_ELEMENTAL_SPIRIT_INIT_TALENT: u16 = 0x158;
pub const EX_ELEMENTAL_SPIRIT_ABSORB_INFO: u16 = 0x159;
pub const EX_ELEMENTAL_SPIRIT_ABSORB: u16 = 0x15A;

/// Dye composition: `RequestNewHennaCompose` (`d slot, d itemObjectId,
/// d itemObjectId`, -1 for none) and `RequestNewHennaComposeProbList`
/// (empty).
pub const REQUEST_NEW_HENNA_COMPOSE: u16 = 0x220;
pub const REQUEST_NEW_HENNA_COMPOSE_PROB_LIST: u16 = 0x2B2;

/// `RequestBRVersion` (CONNECTED, AUTHENTICATED), empty. Java answers
/// `ExBRVersion` only with the world exchange on.
pub const EX_BR_VERSION: u16 = 0x24D;

/// The world exchange window (`clientpackets/worldexchange`).
pub const EX_WORLD_EXCHANGE_ITEM_LIST: u16 = 0x241;
pub const EX_WORLD_EXCHANGE_REGI_ITEM: u16 = 0x242;
pub const EX_WORLD_EXCHANGE_BUY_ITEM: u16 = 0x243;
pub const EX_WORLD_EXCHANGE_SETTLE_LIST: u16 = 0x244;
pub const EX_WORLD_EXCHANGE_SETTLE_RECV_RESULT: u16 = 0x245;
pub const EX_WORLD_EXCHANGE_AVERAGE_PRICE: u16 = 0x25D;
pub const EX_WORLD_EXCHANGE_TOTAL_LIST: u16 = 0x25E;

/// The relic window (`clientpackets/relics`).
pub const EX_RELICS_OPEN_UI: u16 = 0x288;
pub const EX_RELICS_CLOSE_UI: u16 = 0x289;
pub const EX_RELICS_SUMMON_CLOSE_UI: u16 = 0x28A;
pub const EX_RELICS_ACTIVE: u16 = 0x28B;
pub const EX_RELICS_SUMMON: u16 = 0x28C;
pub const EX_RELICS_EXCHANGE: u16 = 0x28D;
pub const EX_RELICS_EXCHANGE_CONFIRM: u16 = 0x28E;
pub const EX_RELICS_UPGRADE: u16 = 0x28F;
pub const EX_RELICS_COMBINATION: u16 = 0x290;
pub const EX_RELICS_COMBINATION_COMPLETE: u16 = 0x29B;
pub const EX_RELICS_PROB_LIST: u16 = 0x2B4;
pub const EX_RELICS_ID_SUMMON: u16 = 0x2B7;
pub const EX_RELICS_SUMMON_LIST: u16 = 0x2B8;
pub const EX_RELICS_CONFIRM_COMBINATION: u16 = 0x2B9;

/// The Aden laboratory (`clientpackets/adenlab`).
pub const EX_ADENLAB_BOSS_LIST: u16 = 0x2A2;
pub const EX_ADENLAB_UNLOCK_BOSS: u16 = 0x2A3;
pub const EX_ADENLAB_BOSS_INFO: u16 = 0x2A4;
pub const EX_ADENLAB_NORMAL_SLOT: u16 = 0x2A5;
pub const EX_ADENLAB_NORMAL_PLAY: u16 = 0x2A6;
pub const EX_ADENLAB_SPECIAL_SLOT: u16 = 0x2A7;
pub const EX_ADENLAB_SPECIAL_PROB: u16 = 0x2A8;
pub const EX_ADENLAB_SPECIAL_PLAY: u16 = 0x2A9;
pub const EX_ADENLAB_SPECIAL_FIX: u16 = 0x2AA;
pub const EX_ADENLAB_TRANSCEND_ENCHANT: u16 = 0x2AB;
pub const EX_ADENLAB_TRANSCEND_PROB: u16 = 0x2AC;

/// Random craft (`clientpackets/randomcraft`, `RequestCreateSlotProbList`).
pub const EX_CRAFT_EXTRACT: u16 = 0x19C;
pub const EX_CRAFT_RANDOM_INFO: u16 = 0x19D;
pub const EX_CRAFT_RANDOM_LOCK_SLOT: u16 = 0x19E;
pub const EX_CRAFT_RANDOM_REFRESH: u16 = 0x19F;
pub const EX_CRAFT_RANDOM_MAKE: u16 = 0x1A0;
pub const EX_CRAFT_SLOT_PROB_LIST: u16 = 0x2B1;

/// The achievement box (`clientpackets/steadybox`).
pub const EX_STEADY_BOX_LOAD: u16 = 0x1D7;
pub const EX_STEADY_OPEN_SLOT: u16 = 0x1D8;
pub const EX_STEADY_OPEN_BOX: u16 = 0x1D9;
pub const EX_STEADY_GET_REWARD: u16 = 0x1DA;

/// The prison (`clientpackets/prison`).
pub const EX_PRISON_USER_INFO: u16 = 0x25F;
pub const EX_PRISON_USER_DONATION: u16 = 0x260;

/// The Essence pet window (`clientpackets/pet`).
pub const EX_PET_EQUIP_ITEM: u16 = 0x1A8;
pub const EX_PET_UNEQUIP_ITEM: u16 = 0x1A9;
pub const EX_EVOLVE_PET: u16 = 0x1B2;
pub const EX_ACQUIRE_PET_SKILL: u16 = 0x1C9;
pub const EX_TRY_PET_EXTRACT_SYSTEM: u16 = 0x1CE;
/// The daily mission window.
pub const EX_TODOLIST: u16 = 0x120;
pub const EX_ONE_DAY_RECEIVE_REWARD: u16 = 0x122;
pub const EX_MISSION_LEVEL_REWARD_LIST: u16 = 0x239;
pub const EX_MISSION_LEVEL_RECEIVE_REWARD: u16 = 0x23A;
pub const EX_MISSION_LEVEL_JUMP_LEVEL: u16 = 0x23B;
/// The time-limited hunting zone window.
pub const EX_TIME_RESTRICT_FIELD_LIST: u16 = 0x181;
pub const EX_TIME_RESTRICT_FIELD_USER_ENTER: u16 = 0x182;
pub const EX_TIME_RESTRICT_FIELD_USER_LEAVE: u16 = 0x183;
/// The L-Coin store, special craft and clan shop.
pub const EX_PURCHASE_LIMIT_SHOP_ITEM_LIST: u16 = 0x164;
pub const EX_PURCHASE_LIMIT_SHOP_ITEM_BUY: u16 = 0x165;
pub const EX_PURCHASE_LIMIT_CRAFT_ITEM: u16 = 0x2D3;
/// The collection window.
pub const EX_COLLECTION_OPEN_UI: u16 = 0x1DD;
pub const EX_COLLECTION_CLOSE_UI: u16 = 0x1DE;
pub const EX_COLLECTION_LIST: u16 = 0x1DF;
pub const EX_COLLECTION_UPDATE_FAVORITE: u16 = 0x1E0;
pub const EX_COLLECTION_FAVORITE_LIST: u16 = 0x1E1;
pub const EX_COLLECTION_SUMMARY: u16 = 0x1E2;
pub const EX_COLLECTION_REGISTER: u16 = 0x1E3;
pub const EX_COLLECTION_RECEIVE_REWARD: u16 = 0x1E4;
/// The enchant window's failure preview, challenge points and result view.
pub const EX_REQ_ENCHANT_FAIL_REWARD_INFO: u16 = 0x22A;
pub const EX_SET_ENCHANT_CHALLENGE_POINT: u16 = 0x22B;
pub const EX_RESET_ENCHANT_CHALLENGE_POINT: u16 = 0x22C;
pub const EX_REQ_VIEW_ENCHANT_RESULT: u16 = 0x22D;
/// `RequestChangeNicknameEmote` — the title colour/emote window's answer.
pub const EX_CHANGE_NICKNAME_COLOR_ICON: u16 = 0x20A;
/// The ranking window.
pub const EX_RANKING_CHAR_INFO: u16 = 0x184;
pub const EX_RANKING_CHAR_HISTORY: u16 = 0x185;
pub const EX_RANKING_CHAR_RANKERS: u16 = 0x186;
pub const EX_RANKING_CHAR_SPAWN_BUFFZONE_NPC: u16 = 0x187;
pub const EX_RANKING_CHAR_BUFFZONE_NPC_POSITION: u16 = 0x188;
pub const EX_OLYMPIAD_MY_RANKING_INFO: u16 = 0x196;
pub const EX_OLYMPIAD_RANKING_INFO: u16 = 0x197;
pub const EX_OLYMPIAD_HERO_AND_LEGEND_INFO: u16 = 0x198;
pub const EX_PET_RANKING_MY_INFO: u16 = 0x1DB;
pub const EX_PET_RANKING_LIST: u16 = 0x1DC;
pub const EX_PVP_RANKING_MY_INFO: u16 = 0x1C7;
pub const EX_PVP_RANKING_LIST: u16 = 0x1C8;
pub const EX_PLEDGE_RANKING_MY_INFO: u16 = 0x1F8;
pub const EX_PLEDGE_RANKING_LIST: u16 = 0x1F9;
/// `RequestEx2Packet`: the EX2 requests, of which only the Damage Meter
/// subscribe (sub-opcode 0x11) is handled.
pub const EX_DPSVR: u16 = 0x1B9;
/// The Season Pass window.
pub const EX_L2PASS_INFO: u16 = 0x225;
pub const EX_L2PASS_REQUEST_REWARD: u16 = 0x226;
pub const EX_L2PASS_REQUEST_REWARD_ALL: u16 = 0x227;
pub const EX_L2PASS_BUY_PREMIUM: u16 = 0x228;
pub const EX_SAYHAS_SUPPORT_TOGGLE: u16 = 0x229;
/// The purge window.
pub const EX_SUBJUGATION_LIST: u16 = 0x1F1;
pub const EX_SUBJUGATION_RANKING: u16 = 0x1F2;
pub const EX_SUBJUGATION_GACHA_UI: u16 = 0x1F3;
pub const EX_SUBJUGATION_GACHA: u16 = 0x1F4;
/// IN_GAME telemetry and anti-bot reports Essence registers with a `null`
/// handler: consumed and ignored.
pub const EX_BLOCK_PACKET_FOR_AD: u16 = 0x15F;
pub const EX_NET_LATENCY: u16 = 0x1BB;
pub const EX_TIMER_CHECK: u16 = 0x1D6;
pub const EX_PACKETREADCOUNTPERSECOND: u16 = 0x223;
pub const EX_PREPARE_LOGIN: u16 = 0x287;
pub const EX_CHECK_CLIENT_INFO: u16 = 0x2C3;
/// `EX_USER_BOOKMARK`: the teleport-bookmark packets, null-handled.
pub const EX_USER_BOOKMARK: u16 = 0x4E;
/// `RequestVipLuckGameInfo`.
pub const EX_REQUEST_LUCKY_GAME_INFO: u16 = 0x10D;
/// `ExRequestVipInfo`.
pub const EX_VIP_INFO: u16 = 0x110;
/// `ExMagicLampGameInfo`: Java reads and does nothing.
pub const EX_MAGICLAMP_GAME_INFO: u16 = 0x171;
/// `ExMagicLampGameStart`: Java reads and does nothing.
pub const EX_MAGICLAMP_GAME_START: u16 = 0x172;
/// `NotifyTrainingRoomEnd`.
pub const EX_TRAININGZONE_LEAVING: u16 = 0xF5;
/// `RequestVipAttendanceItemList` (`EX_REQUEST_VIP_ATTENDANCE_ITEMLIST`).
pub const EX_REQUEST_VIP_ATTENDANCE_ITEMLIST: u16 = 0x108;
/// `RequestVipAttendanceCheck` (`EX_REQUEST_VIP_ATTENDANCE_CHECK`).
pub const EX_REQUEST_VIP_ATTENDANCE_CHECK: u16 = 0x109;
/// `RequestVipAttendanceItemList` again (`EX_VIP_ATTENDANCE_LIST`).
pub const EX_VIP_ATTENDANCE_LIST: u16 = 0x27F;
/// `RequestVipAttendanceCheck` again (`EX_VIP_ATTENDANCE_CHECK`).
pub const EX_VIP_ATTENDANCE_CHECK: u16 = 0x280;
/// `RequestVipAttendanceItemReward` (`EX_VIP_ATTENDANCE_REWARD`).
pub const EX_VIP_ATTENDANCE_REWARD: u16 = 0x281;
/// `RequestCaptchaAnswer`.
pub const EX_CAPTCHA_ANSWER: u16 = 0x111;
/// `RequestRefreshCaptcha`.
pub const EX_REFRESH_CAPTCHA_IMAGE: u16 = 0x112;
/// `ExRequestPrivateStoreSearchList`.
pub const EX_PRIVATE_STORE_SEARCH_LIST: u16 = 0x216;
/// `ExRequestPrivateStoreSearchStatistics`.
pub const EX_PRIVATE_STORE_SEARCH_STATISTICS: u16 = 0x217;
/// `RequestExPvpBookShareRevengeList`.
pub const EX_PVPBOOK_SHARE_REVENGE_LIST: u16 = 0x1E5;
/// `RequestExPvpBookShareRevengeReqShareRevengeInfo`.
pub const EX_PVPBOOK_SHARE_REVENGE_REQ_SHARE_REVENGEINFO: u16 = 0x1E6;
/// `RequestExPvpBookShareRevengeKillerLocation`.
pub const EX_PVPBOOK_SHARE_REVENGE_KILLER_LOCATION: u16 = 0x1E7;
/// `RequestExPvpBookShareRevengeTeleportToKiller`.
pub const EX_PVPBOOK_SHARE_REVENGE_TELEPORT_TO_KILLER: u16 = 0x1E8;
/// `RequestExPvpBookShareRevengeSharedTeleportToKiller`.
pub const EX_PVPBOOK_SHARE_REVENGE_SHARED_TELEPORT_TO_KILLER: u16 = 0x1E9;
/// `ExRequestMableGameOpen`.
pub const EX_MABLE_GAME_OPEN: u16 = 0x1BC;
/// `ExRequestMableGameRollDice`.
pub const EX_MABLE_GAME_ROLL_DICE: u16 = 0x1BD;
/// `ExRequestMableGamePopupOk`.
pub const EX_MABLE_GAME_POPUP_OK: u16 = 0x1BE;
/// `ExRequestMableGameReset`.
pub const EX_MABLE_GAME_RESET: u16 = 0x1BF;
/// `ExRequestMableGameClose`.
pub const EX_MABLE_GAME_CLOSE: u16 = 0x1C0;
/// `ExUniqueGachaOpen`.
pub const EX_UNIQUE_GACHA_OPEN: u16 = 0x262;
/// `ExUniqueGachaGame`.
pub const EX_UNIQUE_GACHA_GAME: u16 = 0x263;
/// `ExUniqueGachaInvenItemList`.
pub const EX_UNIQUE_GACHA_INVEN_ITEM_LIST: u16 = 0x264;
/// `ExUniqueGachaInvenGetItem`.
pub const EX_UNIQUE_GACHA_INVEN_GET_ITEM: u16 = 0x265;
/// `ExUniqueGachaHistory`.
pub const EX_UNIQUE_GACHA_HISTORY: u16 = 0x266;
/// `ExBalrogWarTeleport`.
pub const EX_BALROGWAR_TELEPORT: u16 = 0x23C;
/// `ExBalrogWarShowUI`.
pub const EX_BALROGWAR_SHOW_UI: u16 = 0x23D;
/// `ExBalrogWarShowRanking`.
pub const EX_BALROGWAR_SHOW_RANKING: u16 = 0x23E;
/// `ExBalrogWarGetReward`.
pub const EX_BALROGWAR_GET_REWARD: u16 = 0x23F;
/// `ExLetterCollectorTakeReward`.
pub const EX_LETTER_COLLECTOR_TAKE_REWARD: u16 = 0x193;
/// `RequestLuckyGameStartInfo`: Java reads and does nothing.
pub const EX_START_LUCKY_GAME: u16 = 0xF3;
/// `RequestLuckyGamePlay`.
pub const EX_BETTING_LUCKY_GAME: u16 = 0xF4;
/// `RequestEventBalthusToken`.
pub const EX_REQUEST_BALTHUS_TOKEN: u16 = 0x11D;
/// `RequestCrossEventData`: Java reads a byte and does nothing.
pub const EX_CROSS_EVENT_DATA: u16 = 0x29D;
/// `RequestCrossEventInfo`.
pub const EX_CROSS_EVENT_INFO: u16 = 0x29E;
/// `RequestCrossEventNormalReward`.
pub const EX_CROSS_EVENT_NORMAL_REWARD: u16 = 0x29F;
/// `RequestCrossEventRareReward`.
pub const EX_CROSS_EVENT_RARE_REWARD: u16 = 0x2A0;
/// `RequestCrossEventReset`.
pub const EX_CROSS_EVENT_RESET: u16 = 0x2A1;
/// `ExRequestFestivalBmInfo`.
pub const EX_FESTIVAL_BM_INFO: u16 = 0x17C;
/// `ExRequestFestivalBmGame`.
pub const EX_FESTIVAL_BM_GAME: u16 = 0x17D;
/// `RequestItemRestoreList`.
pub const EX_ITEM_RESTORE_LIST: u16 = 0x1FA;
/// `RequestItemRestore`.
pub const EX_ITEM_RESTORE: u16 = 0x1FB;
/// `RequestDungeonRankingMyInfo` (`d rankingId`).
pub const EX_INZONE_RANKING_MY_INFO: u16 = 0x284;
/// `RequestDungeonRankingList` (`d rankingId, c scope, c season`).
pub const EX_INZONE_RANKING_LIST: u16 = 0x285;
/// `RequestBlessOptionPutItem` (`d objectId`).
pub const EX_BLESS_OPTION_PUT_ITEM: u16 = 0x1C4;
/// `RequestBlessOptionEnchant` (`d scrollItemId, d itemObjectId`).
pub const EX_BLESS_OPTION_ENCHANT: u16 = 0x1C5;
/// `RequestBlessOptionCancel`.
pub const EX_BLESS_OPTION_CANCEL: u16 = 0x1C6;
/// `RequestBlessOptionProbList` (`d scrollId, d itemId`).
pub const EX_BLESS_OPTION_PROB_LIST: u16 = 0x2CE;
/// `ExPaybackList`.
pub const EX_PAYBACK_LIST: u16 = 0x177;
/// `ExPaybackGiveReward`.
pub const EX_PAYBACK_GIVE_REWARD: u16 = 0x178;
/// `RequestExRemoveItemAttribute`.
pub const EX_REQUEST_BASE_ATTRIBUTE_CANCEL: u16 = 0x23;
/// `RequestExEnchantItemAttribute`.
pub const EX_CHOOSE_INVENTORY_ATTRIBUTE_ITEM: u16 = 0x32;
/// `SendChangeAttributeTargetItem`.
pub const EX_CHANGE_ATTRIBUTE_ITEM: u16 = 0xB3;
/// `RequestChangeAttributeItem`.
pub const EX_REQUEST_CHANGE_ATTRIBUTE: u16 = 0xB4;
/// `RequestChangeAttributeCancel`.
pub const EX_CHANGE_ATTRIBUTE_CANCEL: u16 = 0xB5;
/// `MoveToLocationInAirShip`.
pub const EX_MOVE_TO_LOCATION_IN_AIRSHIP: u16 = 0x20;
/// `MoveToLocationAirShip`.
pub const EX_MOVE_TO_LOCATION_AIRSHIP: u16 = 0x35;
/// `RequestShuttleGetOn`.
pub const EX_GETON_SHUTTLE: u16 = 0x7F;
/// `RequestShuttleGetOff`.
pub const EX_GETOFF_SHUTTLE: u16 = 0x80;
/// `MoveToLocationInShuttle`.
pub const EX_MOVE_TO_LOCATION_IN_SHUTTLE: u16 = 0x81;
/// `CannotMoveAnymoreInShuttle`.
pub const EX_CAN_NOT_MOVE_ANYMORE_IN_SHUTTLE: u16 = 0x82;
/// `RequestBRGamePoint`.
pub const EX_BR_GAME_POINT_REQ: u16 = 0x89;
/// `RequestBRProductList`.
pub const EX_BR_PRODUCT_LIST_REQ: u16 = 0x8A;
/// `RequestBRProductInfo`.
pub const EX_BR_PRODUCT_INFO_REQ: u16 = 0x8B;
/// `RequestBRBuyProduct`.
pub const EX_BR_BUY_PRODUCT_REQ: u16 = 0x8C;
/// `RequestBRRecentProductList`.
pub const EX_BR_RECENT_PRODUCT_REQ: u16 = 0x8D;
/// `RequestBRPresentBuyProduct`.
pub const EX_BR_BUY_PRODUCT_GIFT_REQ: u16 = 0xB6;
/// `RequestCommissionRegistrableItemList`.
pub const EX_REQUEST_COMMISSION_ITEM_LIST: u16 = 0x9B;
/// `RequestCommissionInfo`.
pub const EX_REQUEST_COMMISSION_INFO: u16 = 0x9C;
/// `RequestCommissionRegister`.
pub const EX_REQUEST_COMMISSION_REGISTER: u16 = 0x9D;
/// `RequestCommissionCancel`.
pub const EX_REQUEST_COMMISSION_CANCEL: u16 = 0x9E;
/// `RequestCommissionDelete`.
pub const EX_REQUEST_COMMISSION_DELETE: u16 = 0x9F;
/// `RequestCommissionList`.
pub const EX_REQUEST_COMMISSION_SEARCH: u16 = 0xA0;
/// `RequestCommissionBuyInfo`.
pub const EX_REQUEST_COMMISSION_BUY_INFO: u16 = 0xA1;
/// `RequestCommissionBuyItem`.
pub const EX_REQUEST_COMMISSION_BUY_ITEM: u16 = 0xA2;
/// `RequestCommissionRegisteredItem`.
pub const EX_REQUEST_COMMISSION_REGISTERED_ITEM: u16 = 0xA3;
/// `RequestEx2ndPasswordCheck`.
pub const EX_2ND_PASSWORD_CHECK: u16 = 0xA9;
/// `RequestEx2ndPasswordVerify`.
pub const EX_2ND_PASSWORD_VERIFY: u16 = 0xAA;
/// `RequestEx2ndPasswordReq`.
pub const EX_2ND_PASSWORD_REQ: u16 = 0xAB;
/// `ConfirmMenteeAdd`.
pub const EX_MENTOR_ADD: u16 = 0xB7;
/// `RequestMentorCancel`.
pub const EX_MENTOR_CANCEL: u16 = 0xB8;
/// `RequestMentorList`.
pub const EX_MENTOR_LIST: u16 = 0xB9;
/// `RequestMenteeAdd`.
pub const EX_REQUEST_MENTOR_ADD: u16 = 0xBA;
/// `RequestMenteeWaitingList`.
pub const EX_MENTEE_WAITING_LIST: u16 = 0xBB;
/// `RequestExTryToPutShapeShiftingTargetItem`.
pub const EX_TRY_TO_PUT_SHAPE_SHIFTING_TARGET_ITEM: u16 = 0xC7;
/// `RequestExTryToPutShapeShiftingEnchantSupportItem`.
pub const EX_TRY_TO_PUT_SHAPE_SHIFTING_EXTRACTION_ITEM: u16 = 0xC8;
/// `RequestExCancelShape_Shifting_Item`.
pub const EX_CANCEL_SHAPE_SHIFTING: u16 = 0xC9;
/// `RequestShapeShiftingItem`.
pub const EX_REQUEST_SHAPE_SHIFTING: u16 = 0xCA;
/// `RequestShowBeautyList`.
pub const EX_REQUEST_SHOW_REGIST_BEAUTY: u16 = 0xCD;
/// `RequestRegistBeauty`.
pub const EX_REQUEST_REGIST_BEAUTY: u16 = 0xCE;
/// `RequestShowResetShopList`.
pub const EX_REQUEST_RESET_BEAUTY: u16 = 0xD0;
/// `NotifyExitBeautyShop`.
pub const EX_NOTIFY_EXIT_BEAUTYSHOP: u16 = 0xE4;
/// `RequestNewEnchantPushOne`.
pub const EX_ENCHANT_ONE: u16 = 0xF6;
/// `RequestNewEnchantRemoveOne`.
pub const EX_ENCHANT_ONE_REMOVE: u16 = 0xF7;
/// `RequestNewEnchantPushTwo`.
pub const EX_ENCHANT_TWO: u16 = 0xF8;
/// `RequestNewEnchantRemoveTwo`.
pub const EX_ENCHANT_TWO_REMOVE: u16 = 0xF9;
/// `RequestNewEnchantClose`.
pub const EX_ENCHANT_CLOSE: u16 = 0xFA;
/// `RequestNewEnchantTry`.
pub const EX_ENCHANT_TRY: u16 = 0xFB;
/// `RequestNewEnchantRetryToPutItems`.
pub const EX_ENCHANT_RETRY_TO_PUT_ITEMS: u16 = 0xFC;
/// `RequestFortressSiegeInfo`.
pub const EX_SHOW_FORTRESS_SIEGE_INFO: u16 = 0x3C;
/// `RequestFortressMapInfo`.
pub const EX_SHOW_FORTRESS_MAP_INFO: u16 = 0x45;
/// `RequestPVPMatchRecord`.
pub const EX_REQUEST_PVPMATCH_RECORD: u16 = 0x46;
/// `RequestAlchemySkillList`.
pub const EX_ALCHEMY_SKILL_LIST: u16 = 0x102;
/// `RequestBlockDetailInfo`.
pub const EX_BLOCK_DETAIL_INFO: u16 = 0x129;
/// `RequestRaidBossSpawnInfo`.
pub const EX_RAID_BOSS_SPAWN_INFO: u16 = 0x12B;
/// `RequestRaidServerInfo`.
pub const EX_RAID_SERVER_INFO: u16 = 0x12C;
/// `RequestUpgradeSystemResult`.
pub const EX_UPGRADE_SYSTEM_REQUEST: u16 = 0x138;
/// `ExUpgradeSystemNormalRequest`.
pub const EX_UPGRADE_SYSTEM_NORMAL_REQUEST: u16 = 0x163;
/// `OlympiadMatchMaking`.
pub const EX_OLYMPIAD_MATCH_MAKING: u16 = 0x17A;
/// `OlympiadMatchMakingCancel`.
pub const EX_OLYMPIAD_MATCH_MAKING_CANCEL: u16 = 0x17B;
/// `OlympiadUI`.
pub const EX_OLYMPIAD_UI: u16 = 0x1A3;
/// `ExPledgeMercenaryRecruitInfoSet`.
pub const EX_PLEDGE_MERCENARY_RECRUIT_INFO_SET: u16 = 0x189;
/// `ExMercenaryCastleWarCastleSiegeInfo`.
pub const EX_MERCENARY_CASTLEWAR_CASTLE_INFO: u16 = 0x18A;
/// `ExMercenaryCastleWarCastleSiegeHudInfo`.
pub const EX_MERCENARY_CASTLEWAR_CASTLE_SIEGE_INFO: u16 = 0x18B;
/// `ExMercenaryCastleWarCastleSiegeAttackerList`.
pub const EX_MERCENARY_CASTLEWAR_CASTLE_SIEGE_ATTACKER_LIST: u16 = 0x18C;
/// `ExMercenaryCastleWarCastleSiegeDefenderList`.
pub const EX_MERCENARY_CASTLEWAR_CASTLE_SIEGE_DEFENDER_LIST: u16 = 0x18D;
/// `ExPledgeMercenaryMemberList`.
pub const EX_PLEDGE_MERCENARY_MEMBER_LIST: u16 = 0x18E;
/// `ExPledgeMercenaryMemberJoin`.
pub const EX_PLEDGE_MERCENARY_MEMBER_JOIN: u16 = 0x18F;
/// `ExPvpBookList`.
pub const EX_PVPBOOK_LIST: u16 = 0x190;
/// `ExCastleWarObserverStart`.
pub const EX_CASTLEWAR_OBSERVER_START: u16 = 0x199;
/// `RequestExPkPenaltyList`.
pub const EX_PK_PENALTY_LIST: u16 = 0x1C2;
/// `RequestExPkPenaltyListOnlyLoc`.
pub const EX_PK_PENALTY_LIST_ONLY_LOC: u16 = 0x1C3;
/// `ExRequestPenaltyItemList`.
pub const EX_PENALTY_ITEM_LIST: u16 = 0x1EA;
/// `ExRequestPenaltyItemRestore`.
pub const EX_PENALTY_ITEM_RESTORE: u16 = 0x1EB;
/// `ExRequestUserWatcherTargetList`.
pub const EX_USER_WATCHER_TARGET_LIST: u16 = 0x1EC;
/// `ExRequestUserWatcherAdd`.
pub const EX_USER_WATCHER_ADD: u16 = 0x1ED;
/// `ExRequestUserWatcherDelete`.
pub const EX_USER_WATCHER_DELETE: u16 = 0x1EE;
/// `ExRequestStartMultiEnchantScroll`.
pub const EX_REQ_START_MULTI_ENCHANT_SCROLL: u16 = 0x22E;
/// `ExRequestViewMultiEnchantResult`.
pub const EX_REQ_VIEW_MULTI_ENCHANT_RESULT: u16 = 0x22F;
/// `ExRequestFinishMultiEnchantScroll`.
pub const EX_REQ_FINISH_MULTI_ENCHANT_SCROLL: u16 = 0x230;
/// `ExRequestSetMultiEnchantItemList`.
pub const EX_REQ_SET_MULTI_ENCHANT_ITEM_LIST: u16 = 0x232;
/// `ExRequestMultiEnchantItemList`.
pub const EX_REQ_MULTI_ENCHANT_ITEM_LIST: u16 = 0x233;
/// `ExRequestReadyItemAutoPeel`.
pub const EX_READY_ITEM_AUTO_PEEL: u16 = 0x246;
/// `ExRequestItemAutoPeel`.
pub const EX_REQUEST_ITEM_AUTO_PEEL: u16 = 0x247;
/// `ExRequestStopItemAutoPeel`.
pub const EX_STOP_ITEM_AUTO_PEEL: u16 = 0x248;
/// `ExVariationOpenUi`.
pub const EX_VARIATION_OPEN_UI: u16 = 0x249;
/// `ExVariationCloseUi`.
pub const EX_VARIATION_CLOSE_UI: u16 = 0x24A;
/// `ExApplyVariationOption`.
pub const EX_APPLY_VARIATION_OPTION: u16 = 0x24B;
/// `RequestExDualInventorySwap`.
pub const EX_DUAL_INVENTORY_SWAP: u16 = 0x269;
/// `RequestExSpExtractInfo`.
pub const EX_SP_EXTRACT_INFO: u16 = 0x26A;
/// `RequestExSpExtractItem`.
pub const EX_SP_EXTRACT_ITEM: u16 = 0x26B;
/// `RequestCreateItemProbList`.
pub const EX_CREATE_ITEM_PROB_LIST: u16 = 0x2B0;
/// `RequestVariationProbList`.
pub const EX_VARIATION_PROB_LIST: u16 = 0x2B3;
/// `RequestUpgradeSystemProbList`.
pub const EX_UPGRADE_SYSTEM_PROB_LIST: u16 = 0x2B5;
/// `RequestCombinationProbList`.
pub const EX_COMBINATION_PROB_LIST: u16 = 0x2B6;
/// `ExRequestCharacterStyleList`.
pub const EX_CHARACTER_STYLE_LIST: u16 = 0x2CF;
/// `ExRequestCharacterStyleRegister`.
pub const EX_CHARACTER_STYLE_REGIST: u16 = 0x2D0;
/// `ExRequestCharacterStyleSelect`.
pub const EX_CHARACTER_STYLE_SELECT: u16 = 0x2D1;
/// `ExRequestCharacterStyleUpdateFavorite`.
pub const EX_CHARACTER_STYLE_UPDATE_FAVORITE: u16 = 0x2D2;
/// `ExRequestCharacterStyleUnregister`.
pub const EX_CHARACTER_STYLE_UNREGIST: u16 = 0x2D5;
/// `RequestUpgradeProb`.
pub const EX_UPGRADE_PROB: u16 = 0x2D6;
