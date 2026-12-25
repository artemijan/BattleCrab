//! `SystemMessage` packet, its parameter types, and the `SystemMessageId`
//! constants the handlers emit.

use commons::network::PacketWriter;

use super::opcodes;

/// The `SystemMessageId` constants the cast pipeline sends (Java's enum has
/// ~6800 — added as handlers need them; the zero-parameter welcome message
/// keeps using `enter_world::system_message`).
pub mod sm_ids {
    /// `The server will be coming down in $s1 sec. Please find a safe place to
    /// log out.` (`Shutdown.sendServerQuit`).
    pub const THE_SERVER_WILL_BE_COMING_DOWN_IN_S1_SEC_PLEASE_FIND_A_SAFE_PLACE_TO_LOG_OUT: i16 = 1;
    pub const YOU_CANNOT_MOVE_DUE_TO_THE_WEIGHT_OF_YOUR_INVENTORY: i16 = 555;
    pub const YOU_CANNOT_MOVE_WHILE_SPEAKING_TO_AN_NPC_ONE_MOMENT_PLEASE: i16 = 3226;
    /// `The castle gate has been destroyed.` (`Door.doDie` during a siege).
    pub const THE_CASTLE_GATE_HAS_BEEN_DESTROYED: i16 = 288;
    // `BuffInfo`'s start and finish lines (`SystemMessageId.java` 327, 381,
    // 1056, 2298).
    /// `$s1 has worn off.`
    pub const S1_HAS_WORN_OFF: i16 = 92;
    /// `$s1's effect can be felt.`
    pub const S1_S_EFFECT_CAN_BE_FELT: i16 = 110;
    /// `$s1 has been aborted.`
    pub const S1_HAS_BEEN_ABORTED: i16 = 335;
    /// `The effect of $s1 has been removed.`
    pub const THE_EFFECT_OF_S1_HAS_BEEN_REMOVED: i16 = 749;
    // Change Hair Accessory (17192).
    pub const HAIR_ACCESSORIES_WILL_NO_LONGER_BE_DISPLAYED: i16 = 4167;
    pub const HAIR_ACCESSORIES_WILL_BE_DISPLAYED_FROM_NOW_ON: i16 = 4168;
    /// `Clan leader privileges have been transferred to $c1.`
    pub const CLAN_LEADER_PRIVILEGES_HAVE_BEEN_TRANSFERRED_TO_C1: i16 = 1798;
    // Mounts / wyvern
    pub const YOU_CANNOT_DISMOUNT_FROM_THIS_ELEVATION: i16 = 1158;
    pub const YOU_ARE_NOT_ALLOWED_TO_DISMOUNT_IN_THIS_LOCATION: i16 = 1385;
    /// `NoLandingZone.onEnter`: the warning before the dismount.
    pub const THIS_AREA_CANNOT_BE_ENTERED_WHILE_MOUNTED_ATOP_OF_A_WYVERN_YOU_WILL_BE_DISMOUNTED_FROM_YOUR_WYVERN_IF_YOU_DO_NOT_LEAVE: i16 = 1687;
    /// `You have played for $s1 hr. Please take a break.` (`WarnUserTakeBreakTask`).
    pub const YOU_HAVE_PLAYED_FOR_S1_HR_PLEASE_TAKE_A_BREAK: i16 = 764;
    /// `$s1 has been unequipped.` — the mount disarm.
    pub const S1_HAS_BEEN_UNEQUIPPED: i16 = 417;
    /// `+$s1 $s2 has been unequipped.` — enchanted variant.
    pub const S1_S2_HAS_BEEN_UNEQUIPPED: i16 = 1064;
    pub const YOU_MAY_CREATE_UP_TO_48_MACROS: i16 = 797;
    pub const INVALID_MACRO_REFER_TO_THE_HELP_FILE_FOR_INSTRUCTIONS: i16 = 810;
    pub const YOU_ARE_STUCK_YOU_WILL_BE_TRANSPORTED_TO_THE_NEAREST_VILLAGE_IN_FIVE_MIN: i16 = 809;
    pub const MACRO_DESCRIPTIONS_MAY_CONTAIN_UP_TO_32_CHARACTERS: i16 = 837;
    pub const ENTER_THE_NAME_OF_THE_MACRO: i16 = 838;
    // User commands (`/time`, `/partyinfo`, `/channelinfo`, …) — G15.5 tail.
    /// `The current time is $s1:$s2.` (day) and its night variant.
    pub const THE_CURRENT_TIME_IS_S1_S2: i16 = 927;
    pub const THE_CURRENT_TIME_IS_S1_S2_2: i16 = 928;
    pub const PARTY_INFORMATION: i16 = 1030;
    pub const LOOTING_METHOD_FINDERS_KEEPERS: i16 = 1031;
    pub const LOOTING_METHOD_RANDOM: i16 = 1032;
    pub const LOOTING_METHOD_RANDOM_INCLUDING_SPOIL: i16 = 1033;
    pub const LOOTING_METHOD_BY_TURN: i16 = 1034;
    pub const LOOTING_METHOD_BY_TURN_INCLUDING_SPOIL: i16 = 1035;
    pub const CLANS_YOU_VE_DECLARED_WAR_ON: i16 = 1571;
    pub const CLANS_THAT_HAVE_DECLARED_WAR_ON_YOU: i16 = 1572;
    pub const NOT_JOINED_IN_ANY_CLAN: i16 = 238;
    /// `$s1 ($s2 alliance)` / `$s1 (no alliance exists)` — one clan-war row.
    pub const S1_S2_ALLIANCE: i16 = 1200;
    pub const S1_NO_ALLIANCE_EXISTS: i16 = 1202;
    /// `$c1 used $s3 on $c2.` — the party's tactical-sign announcement, where
    /// `$s3` is a `SysString` naming the token.
    pub const C1_USED_S3_ON_C2: i16 = 3463;
    pub const ONLY_A_PARTY_LEADER_CAN_LEAVE_A_COMMAND_CHANNEL: i16 = 1683;
    pub const ONLY_A_CLAN_LEADER_THAT_IS_A_NOBLESSE_EXALTED_CAN_VIEW_THE_SIEGE_WAR_STATUS_WINDOW_DURING_A_SIEGE_WAR: i16 = 1694;
    pub const THIS_COMMAND_CAN_ONLY_BE_USED_WHEN_THE_TARGET_IS_AN_AWAKENED_NOBLESSE_EXALTED: i16 =
        1674;
    pub const THIS_DUNGEON_WILL_EXPIRE_IN_S1_MIN_YOU_WILL_BE_FORCED_OUT_OF_THE_DUNGEON_WHEN_THE_TIME_EXPIRES: i16 = 2106;
    // Awakening (`AwakeningMaster.onPlayerChangeToAwakenedClass`).
    pub const CONGRATULATIONS_YOU_VE_COMPLETED_A_CLASS_TRANSFER: i16 = 1308;
    pub const YOU_CANNOT_AWAKEN_DUE_TO_YOUR_CURRENT_INVENTORY_WEIGHT_PLEASE_ORGANIZE_YOUR_INVENTORY_AND_TRY_AGAIN_DWARVEN_CHARACTERS_MUST_BE_AT_20_OR_BELOW_THE_INVENTORY_MAX_TO_AWAKEN: i16 = 3652;
    pub const YOU_CANNOT_AWAKEN_WHILE_YOU_RE_TRANSFORMED_OR_RIDING: i16 = 3655;
    pub const YOU_CANNOT_AWAKEN_WHEN_YOU_ARE_A_HERO_OR_ON_THE_WAIT_LIST_FOR_HERO_STATUS: i16 = 4277;
    pub const FOR_THE_CURRENT_OLYMPIAD_YOU_HAVE_PARTICIPATED_IN_S1_MATCH_ES_AND_HAD_S2_WIN_S_AND_S3_DEFEAT_S_YOU_CURRENTLY_HAVE_S4_OLYMPIAD_POINT_S: i16 = 1673;
    pub const THIS_WEEK_YOU_CAN_PARTICIPATE_IN_A_TOTAL_OF_S1_MATCHES: i16 = 3261;
    pub const HAPPY_BIRTHDAY_ALEGRIA_HAS_SENT_YOU_A_BIRTHDAY_GIFT: i16 = 2448;
    pub const THERE_ARE_S1_DAYS_REMAINING_UNTIL_YOUR_BIRTHDAY_ON_YOUR_BIRTHDAY_YOU_WILL_RECEIVE_A_GIFT_THAT_ALEGRIA_HAS_CAREFULLY_PREPARED: i16 = 2449;
    pub const C1_S_BIRTHDAY_IS_S3_S4_S2: i16 = 2450;
    // `/mount` — the strider gate ladder (Java `Player.mountPlayer`).
    pub const YOU_CAN_NEITHER_MOUNT_NOR_DISMOUNT_WHILE_HUNGRY: i16 = 1008;
    pub const YOU_CANNOT_USE_A_MOUNT_WHILE_DEAD: i16 = 1009;
    pub const YOU_CANNOT_USE_A_DEAD_MOUNT: i16 = 1010;
    pub const YOU_CANNOT_USE_A_MOUNT_THAT_IS_IN_BATTLE: i16 = 1011;
    pub const YOU_CANNOT_USE_A_MOUNT_WHILE_IN_BATTLE: i16 = 1012;
    pub const YOU_MUST_BE_STANDING_TO_USE_A_MOUNT: i16 = 1013;
    /// "You cannot transform while sitting."
    pub const YOU_CANNOT_TRANSFORM_WHILE_SITTING: i16 = 2283;
    /// "You cannot use actions and skills while the character is sitting." —
    /// `Player.useMagic`'s `_waitTypeSitting` refusal, the blanket "stand up
    /// first" line rather than the transform-specific one above.
    pub const YOU_CANNOT_MOVE_WHILE_SITTING: i16 = 31;
    /// "You cannot open a Private Store here." — `canOpenPrivateStore`'s
    /// `Custom/PrivateStoreRange.ini` spacing rule.
    pub const YOU_CANNOT_OPEN_A_PRIVATE_STORE_HERE: i16 = 1296;
    /// "Observation is only possible during a siege."
    pub const OBSERVATION_IS_ONLY_POSSIBLE_DURING_A_SIEGE: i16 = 780;
    /// "You may not observe a siege with a servitor summoned."
    pub const YOU_MAY_NOT_OBSERVE_A_SIEGE_WITH_A_PET_OR_SERVITOR_SUMMONED: i16 = 782;
    /// "You are too high to perform this action. Please lower your altitude and
    /// try again." — `CanUntransform`'s refusal for a rider outside a
    /// `LandingZone`.
    pub const YOU_ARE_TOO_HIGH_TO_PERFORM_THIS_ACTION_PLEASE_LOWER_YOUR_ALTITUDE_AND_TRY_AGAIN:
        i16 = 2721;
    /// "You can't build headquarters here." — `BuildCampSkillCondition`'s
    /// `isInsideZone(ZoneId.HQ)` gate, the only one of its branches with a
    /// message of its own.
    pub const YOU_CANNOT_SET_UP_A_BASE_HERE: i16 = 290;
    /// "You can't fish here." — `Fishing.castLine` with no FishingZone/WaterZone.
    pub const YOU_CAN_T_FISH_HERE_YOUR_CHARACTER_IS_NOT_FACING_WATER_OR_YOU_ARE_NOT_IN_A_FISHING_GROUND: i16 = 1457;
    /// "Only fishing skills may be used at this time." — `Player.useMagic`
    /// while fishing.
    pub const ONLY_FISHING_SKILLS_MAY_BE_USED_AT_THIS_TIME: i16 = 1448;
    /// "The bait has been lost because the fish got away." — a lost reel.
    pub const THE_BAIT_HAS_BEEN_LOST_BECAUSE_THE_FISH_GOT_AWAY: i16 = 1452;
    pub const YOU_DO_NOT_HAVE_A_FISHING_POLE_EQUIPPED: i16 = 1453;
    pub const YOU_MUST_PUT_BAIT_ON_YOUR_HOOK_BEFORE_YOU_CAN_FISH: i16 = 1454;
    pub const YOU_CANNOT_FISH_WHILE_UNDER_WATER: i16 = 1455;
    pub const YOU_CANNOT_FISH_WHEN_TRANSFORMED_OR_WHILE_RIDING_AS_A_PASSENGER_OF_A_BOAT_IT_S_AGAINST_THE_RULES: i16 = 1456;
    pub const YOUR_ATTEMPT_AT_FISHING_HAS_BEEN_CANCELLED: i16 = 1458;
    pub const YOU_REEL_YOUR_LINE_IN_AND_STOP_FISHING: i16 = 1460;
    pub const YOU_CAST_YOUR_LINE_AND_START_TO_FISH: i16 = 1461;
    pub const C1_CANNOT_DUEL_BECAUSE_C1_IS_CURRENTLY_FISHING: i16 = 2018;
    pub const FAILED_PLEASE_TRY_AGAIN_USING_THE_CORRECT_BAIT: i16 = 4212;
    pub const FISHING_IS_AVAILABLE_TO_PREMIUM_USERS_ONLY: i16 = 4303;
    pub const YOU_DO_NOT_MEET_THE_FISHING_LEVEL_REQUIREMENTS: i16 = 4313;
    pub const YOU_ARE_TOO_FAR_AWAY_FROM_YOUR_MOUNT_TO_RIDE: i16 = 1846;
    /// "You are out of feed. Mount status canceled." — the mount feed task's
    /// force-dismount when the gauge empties.
    pub const YOU_ARE_OUT_OF_FEED_MOUNT_STATUS_CANCELED: i16 = 1248;
    /// The wyvern manager, to someone not riding a strider.
    pub const YOU_MAY_ONLY_RIDE_A_WYVERN_WHILE_YOU_RE_RIDING_A_STRIDER: i16 = 1249;
    /// `That character does not exist.` — the freight send with no other
    /// character on the account.
    pub const THAT_CHARACTER_DOES_NOT_EXIST: i16 = 873;
    // Augment window confirm steps (row 11).
    /// `This is not a suitable item.`
    pub const THIS_IS_NOT_A_SUITABLE_ITEM: i16 = 1960;
    /// `Augmentation removal can only be done on an augmented item.`
    pub const AUGMENTATION_REMOVAL_CAN_ONLY_BE_DONE_ON_AN_AUGMENTED_ITEM: i16 = 1964;
    pub const GEMSTONE_QUANTITY_IS_INCORRECT: i16 = 1961;
    // `UseItem`'s gates.
    pub const YOU_CANNOT_USE_QUEST_ITEMS: i16 = 148;
    pub const YOU_MAY_NOT_USE_ITEMS_IN_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP: i16 = 1891;
    pub const NO_EQUIPMENT_SLOT_AVAILABLE: i16 = 4218;
    pub const YOU_CANNOT_EQUIP_S1_WITHOUT_EQUIPPING_A_BROOCH: i16 = 4237;
    // `Player.useEquippableItem`'s agathion lines (`SystemMessageId.java`
    // 4521-4532).
    pub const S1_WAS_SUMMONED_AS_A_PRIMARY_AGATHION: i16 = 4521;
    pub const S1_S_POWER_WAS_UNLOCKED_THEREBY_ACTIVATING_ALL_ITS_ABILITIES: i16 = 4522;
    pub const S1_WAS_SUMMONED_AS_A_SECONDARY_AGATHION: i16 = 4523;
    pub const ONLY_S1_S_UNIQUE_ABILITY_BECOMES_ACTIVE: i16 = 4524;
    pub const S1_S_POWER_WAS_SEALED: i16 = 4525;
    pub const S1_S2_WAS_SUMMONED_AS_A_PRIMARY_AGATHION: i16 = 4528;
    pub const S1_S2_S_POWER_WAS_UNLOCKED_THEREBY_ACTIVATING_ALL_ITS_ABILITIES: i16 = 4529;
    pub const S1_S2_WAS_SUMMONED_AS_A_SECONDARY_AGATHION: i16 = 4530;
    pub const ONLY_S1_S2_S_UNIQUE_ABILITY_BECOMES_ACTIVE: i16 = 4531;
    pub const S1_S2_S_POWER_WAS_SEALED: i16 = 4532;
    pub const ONCE_AN_ITEM_IS_AUGMENTED_IT_CANNOT_BE_AUGMENTED_AGAIN: i16 = 1970;
    /// The `AbstractRefinePacket.isValid(player)` refusals.
    pub const YOU_CANNOT_AUGMENT_ITEMS_WHILE_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP_IS_IN_OPERATION:
        i16 = 1972;
    pub const YOU_CANNOT_AUGMENT_ITEMS_WHILE_DEAD: i16 = 1974;
    pub const YOU_CANNOT_AUGMENT_ITEMS_WHILE_ENGAGED_IN_TRADE_ACTIVITIES: i16 = 1975;
    pub const YOU_CANNOT_AUGMENT_ITEMS_WHILE_PARALYZED: i16 = 1976;
    pub const YOU_CANNOT_AUGMENT_ITEMS_WHILE_FISHING: i16 = 1977;
    pub const YOU_CANNOT_AUGMENT_ITEMS_WHILE_SITTING_DOWN: i16 = 1978;
    pub const AUGMENTATION_FAILED_DUE_TO_INAPPROPRIATE_CONDITIONS: i16 = 2001;
    // Datapack transfer restrictions (`is_dropable` / `is_tradable` /
    // `is_destroyable`), the refusals Java's item handlers send.
    /// `That item cannot be discarded.` (Java `RequestDropItem`.)
    pub const THAT_ITEM_CANNOT_BE_DISCARDED: i16 = 729;
    pub const THE_AUGMENTED_ITEM_CANNOT_BE_DISCARDED: i16 = 2011;
    /// `You cannot discard something that far away from you.` — the drop
    /// location the client asked for is outside `RequestDropItem`'s 150/50 box.
    pub const YOU_CANNOT_DISCARD_SOMETHING_THAT_FAR_AWAY_FROM_YOU: i16 = 151;
    /// `While operating a private store or workshop, you cannot discard,
    /// destroy, or trade an item.`
    pub const WHILE_OPERATING_A_PRIVATE_STORE_OR_WORKSHOP_YOU_CANNOT_DISCARD_DESTROY_OR_TRADE_AN_ITEM: i16 = 1065;
    /// `You cannot do that while fishing.` (Java's `_2` variant.)
    pub const YOU_CANNOT_FISH_WHILE_USING_A_RECIPE_BOOK_PRIVATE_WORKSHOP_OR_PRIVATE_STORE: i16 =
        1638;
    pub const YOU_CANNOT_DO_THAT_WHILE_FISHING_2: i16 = 1470;
    /// `You cannot do that while fishing.` — Java's `_3` variant, same text on
    /// the next id. `SocialAction.useSocial` sends this one.
    pub const YOU_CANNOT_DO_THAT_WHILE_FISHING_3: i16 = 1471;
    /// `That item cannot be discarded or exchanged.` — the `TYPE2_QUEST` gate.
    pub const THAT_ITEM_CANNOT_BE_DISCARDED_OR_EXCHANGED: i16 = 603;
    /// `You cannot destroy or crystallize items while enchanting attributes.`
    /// — Java's `hasItemRequest()` refusal (an open enchant window).
    pub const YOU_CANNOT_DESTROY_OR_CRYSTALLIZE_ITEMS_WHILE_ENCHANTING_ATTRIBUTES: i16 = 4148;
    /// `This item cannot be traded or sold.` (Java's trade/store/mail refusal.)
    pub const THIS_ITEM_CANNOT_BE_TRADED_OR_SOLD: i16 = 99;
    /// `This item cannot be destroyed.` (Java `RequestDestroyItem`.)
    pub const THIS_ITEM_CANNOT_BE_DESTROYED: i16 = 98;
    pub const YOUR_CLAN_HAS_ADDED_S1_POINT_S_TO_ITS_CLAN_REPUTATION: i16 = 1781;
    pub const YOU_HAVE_ACQUIRED_50_CLAN_REPUTATION: i16 = 2326;
    pub const THE_COLLECTION_HAS_FAILED: i16 = 2424;
    pub const YOUR_COLLECTION_HAS_SUCCEEDED: i16 = 2500;
    pub const YOU_CANNOT_DESTROY_IT_BECAUSE_THE_NUMBER_IS_INCORRECT: i16 = 163;
    pub const AS_YOUR_PET_IS_CURRENTLY_OUT_ITS_SUMMONING_ITEM_CANNOT_BE_DESTROYED: i16 = 557;
    pub const HERO_WEAPONS_CANNOT_BE_DESTROYED: i16 = 1845;
    // Gatekeeper teleports (G15.5 tail).
    pub const YOU_CANNOT_TELEPORT_TO_A_VILLAGE_THAT_IS_IN_A_SIEGE: i16 = 707;
    pub const YOU_CANNOT_TELEPORT_WHILE_IN_POSSESSION_OF_A_WARD: i16 = 2778;
    // Manor (G26). The ids come from `SystemMessageId.java`'s `@ClientString`
    // annotations — earlier manor slices assumed they weren't available here.
    /// `The manor information has been updated.`
    pub const THE_MANOR_INFORMATION_HAS_BEEN_UPDATED: i16 = 884;
    /// `You do not have enough funds in the clan warehouse for the Manor to operate.`
    pub const YOU_DO_NOT_HAVE_ENOUGH_FUNDS_IN_THE_CLAN_WAREHOUSE_FOR_THE_MANOR_TO_OPERATE: i16 =
        935;
    /// `This seed may not be sown here.`
    pub const THIS_SEED_MAY_NOT_BE_SOWN_HERE: i16 = 872;
    /// `A manor cannot be set up between 4:30 am and 8 pm.`
    pub const A_MANOR_CANNOT_BE_SET_UP_BETWEEN_4_30_AM_AND_8_PM: i16 = 1675;
    pub const THE_MANOR_SYSTEM_IS_CURRENTLY_UNDER_MAINTENANCE: i16 = 879;
    /// `* Here, you can buy only seeds of $s1 Manor.`
    pub const HERE_YOU_CAN_BUY_ONLY_SEEDS_OF_S1_MANOR: i16 = 1605;
    /// `Failed in trading $s2 of $s1 crops.`
    pub const FAILED_IN_TRADING_S2_OF_S1_CROPS: i16 = 1491;
    // Community board (G30)
    pub const THE_COMMUNITY_SERVER_IS_CURRENTLY_OFFLINE: i16 = 938;
    // Clans (G11)
    pub const S1_ALREADY_EXISTS: i16 = 5;
    pub const YOUR_CLAN_HAS_BEEN_CREATED: i16 = 189;
    pub const YOU_HAVE_FAILED_TO_CREATE_A_CLAN: i16 = 190;
    pub const YOU_DO_NOT_MEET_THE_CRITERIA_IN_ORDER_TO_CREATE_A_CLAN: i16 = 229;
    pub const YOU_MUST_WAIT_10_DAYS_BEFORE_CREATING_A_NEW_CLAN: i16 = 230;
    pub const CLAN_NAME_IS_INVALID: i16 = 261;
    pub const CLAN_NAME_S_LENGTH_IS_INCORRECT: i16 = 262;
    // Cursed weapons (`//cw_*`). Ids straight off Java's `@ClientString`
    // annotations — 1815 is the *drop* line and 1817 the *login* one; they are
    // easy to swap by counting up from 1816, which is what a first pass here
    // did (the drop announce rendered as "…'s owner has logged into…").
    pub const EQUIPPED_S1: i16 = 49;
    /// `Equipped +$s1 $s2.` — the staged craft's per-grab line.
    pub const EQUIPPED_S1_S2: i16 = 368;
    /// `There are no communities in my clan. Clan communities are allowed for
    /// clans with skill levels of 2 and higher.`
    pub const THERE_ARE_NO_COMMUNITIES_IN_MY_CLAN_CLAN_COMMUNITIES_ARE_ALLOWED_FOR_CLANS_WITH_SKILL_LEVELS_OF_2_AND_HIGHER: i16 = 1050;
    // Shadow-item mana countdown (`Item.decreaseMana`) — the warnings a worn
    // shadow weapon prints as its charge runs out, then its farewell.
    /// `$s1's remaining Mana is now 10.`
    pub const S1_S_REMAINING_MANA_IS_NOW_10: i16 = 1979;
    /// `$s1's remaining Mana is now 5.`
    pub const S1_S_REMAINING_MANA_IS_NOW_5: i16 = 1980;
    /// `$s1's remaining Mana is now 1. It will disappear soon.`
    pub const S1_S_REMAINING_MANA_IS_NOW_1_IT_WILL_DISAPPEAR_SOON: i16 = 1981;
    /// `$s1's remaining Mana is now 0, and the item has disappeared.`
    pub const S1_S_REMAINING_MANA_IS_NOW_0_AND_THE_ITEM_HAS_DISAPPEARED: i16 = 1982;
    pub const EMPTY_3: i16 = 490;
    pub const S1_HAS_S2_MIN_OF_USAGE_TIME_REMAINING: i16 = 1814;
    pub const S2_WAS_DROPPED_IN_THE_S1_REGION: i16 = 1815;
    pub const THE_OWNER_OF_S2_HAS_APPEARED_IN_THE_S1_REGION: i16 = 1816;
    pub const S2_S_OWNER_HAS_LOGGED_INTO_THE_S1_REGION: i16 = 1817;
    pub const S1_HAS_DISAPPEARED: i16 = 1818;
    pub const C1_DOES_NOT_MEET_THE_PARTICIPATION_REQUIREMENTS_THE_OWNER_OF_S2_CANNOT_PARTICIPATE_IN_THE_OLYMPIAD: i16 = 1750;
    pub const SHOUT_AND_TRADE_CHATTING_CANNOT_BE_USED_WHILE_POSSESSING_A_CURSED_WEAPON: i16 = 2085;
    // Castle sieges (`//castlemanage`)
    pub const ONLY_CLANS_OF_LEVEL_5_OR_ABOVE_MAY_REGISTER_FOR_A_CASTLE_SIEGE: i16 = 645;
    pub const CASTLE_OWNING_CLANS_ARE_AUTOMATICALLY_REGISTERED_ON_THE_DEFENDING_SIDE: i16 = 688;
    pub const YOU_HAVE_ALREADY_REQUESTED_A_CASTLE_SIEGE: i16 = 638;
    pub const A_CLAN_THAT_OWNS_A_CASTLE_CANNOT_PARTICIPATE_IN_ANOTHER_SIEGE: i16 = 689;
    pub const NO_MORE_REGISTRATIONS_MAY_BE_ACCEPTED_FOR_THE_ATTACKER_SIDE: i16 = 648;
    pub const NO_MORE_REGISTRATIONS_MAY_BE_ACCEPTED_FOR_THE_DEFENDER_SIDE: i16 = 649;
    /// The owner's `RequestSetCastleSiegeTime` announcement.
    pub const S1_HAS_ANNOUNCED_THE_NEXT_CASTLE_SIEGE_TIME: i16 = 292;
    /// `THE_REGISTRATION_TERM_FOR_S1_HAS_ENDED` (`@ClientString(id = 293)`) —
    /// broadcast when the siege auto-task closes attacker/defender registration.
    pub const THE_REGISTRATION_TERM_FOR_S1_HAS_ENDED: i16 = 293;
    pub const THE_S1_SIEGE_HAS_STARTED: i16 = 711;
    pub const THE_S1_SIEGE_HAS_FINISHED: i16 = 712;
    pub const CLAN_S1_IS_VICTORIOUS_OVER_S2_S_CASTLE_SIEGE: i16 = 291;
    pub const THE_SIEGE_OF_S1_HAS_ENDED_IN_A_DRAW: i16 = 856;
    // `Siege.startSiege` with no attackers, `ScheduleEndSiegeTask`'s countdown,
    // `Castle.updateClansReputation` and `SiegeFlag.reduceCurrentHp`.
    pub const THE_SIEGE_OF_S1_HAS_BEEN_CANCELED_DUE_TO_LACK_OF_INTEREST: i16 = 846;
    pub const S1_S_SIEGE_WAS_CANCELED_BECAUSE_THERE_WERE_NO_CLANS_THAT_PARTICIPATED: i16 = 295;
    pub const S1_HR_UNTIL_CASTLE_SIEGE_CONCLUSION: i16 = 358;
    pub const S1_MIN_UNTIL_CASTLE_SIEGE_CONCLUSION: i16 = 359;
    pub const THIS_CASTLE_SIEGE_WILL_END_IN_S1_SEC: i16 = 360;
    pub const SINCE_YOUR_CLAN_WAS_DEFEATED_IN_A_SIEGE_S1_POINT_S_HAVE_BEEN_DEDUCTED_FROM_YOUR_CLAN_REPUTATION_AND_GIVEN_TO_THE_OPPOSING_CLAN: i16 = 1772;
    pub const SINCE_YOUR_CLAN_EMERGED_VICTORIOUS_FROM_THE_SIEGE_S1_POINT_S_HAVE_BEEN_ADDED_TO_YOUR_CLAN_REPUTATION: i16 = 1773;
    pub const YOUR_BASE_IS_BEING_ATTACKED: i16 = 286;
    // Clan admin (`//pledge`, `//give_clan_skills`)
    pub const S1_IS_NOT_A_CLAN_LEADER: i16 = 9;
    pub const THE_TARGET_MUST_BE_A_CLAN_MEMBER: i16 = 234;
    /// "Your title has been changed." — `RequestGiveNickName`'s success, sent
    /// to the *recipient* rather than the granter.
    pub const YOUR_TITLE_HAS_BEEN_CHANGED: i16 = 214;
    /// "A player can only be granted a title if the clan is level 3 or above."
    pub const THE_CLAN_MUST_BE_LEVEL_3_OR_ABOVE_TO_GRANT_A_TITLE: i16 = 271;
    pub const THE_CLAN_SKILL_S1_HAS_BEEN_ADDED: i16 = 1788;
    /// "Since the Clan Reputation has dropped below 0, your clan skill(s) will
    /// be de-activated." (`Clan.setReputationScore`).
    pub const SINCE_THE_CLAN_REPUTATION_HAS_DROPPED_BELOW_0_YOUR_CLAN_SKILL_S_WILL_BE_DE_ACTIVATED:
        i16 = 1789;
    /// "Clan skills will now be activated since the Clan Reputation is 1 or
    /// higher." (`Clan.setReputationScore`).
    pub const CLAN_SKILLS_WILL_NOW_BE_ACTIVATED_SINCE_THE_CLAN_REPUTATION_IS_1_OR_HIGHER: i16 =
        1862;
    /// "Please create your clan name." (`VillageMaster`'s `change_clan_leader`
    /// with no name).
    pub const PLEASE_CREATE_YOUR_CLAN_NAME: i16 = 188;
    pub const CLAN_HAS_DISPERSED: i16 = 193;
    pub const YOUR_CLAN_LEVEL_HAS_RISEN: i16 = 274;
    pub const YOUR_CONTRIBUTION_SCORE_HAS_INCREASED_BY_S1: i16 = 1267;
    pub const YOU_ACQUIRED_S1_INDIVIDUAL_FAME: i16 = 3764;
    pub const YOU_EARNED_S1_CLAN_REPUTATION_POINTS_FOR_YOUR_CLAN: i16 = 4695;
    pub const NOW_THAT_YOUR_CLAN_LEVEL_IS_ABOVE_LEVEL_5_IT_CAN_ACCUMULATE_CLAN_REPUTATION: i16 =
        1771;
    // Quests (G11): "earned" for quest gives, vs the loot "obtained" trio.
    pub const YOU_HAVE_EARNED_S1_ADENA: i16 = 52;
    pub const YOU_HAVE_EARNED_S2_S1_S: i16 = 53;
    pub const YOU_HAVE_EARNED_S1: i16 = 54;
    pub const YOU_HAVE_FAILED_TO_EARN_S1_ADENA: i16 = 58;
    // Soul crystals (Q350 "Enhance Your Weapon") — the absorb flavour trio.
    // `BROKE` is unreachable on this dist: Q350's only `exchangeCrystal` call
    // passes `broke = false`. It is carried anyway as the pair to `SUCCEEDED`,
    // so the set reads the way Java's does.
    pub const THE_SOUL_CRYSTAL_SUCCEEDED_IN_ABSORBING_A_SOUL: i16 = 974;
    pub const THE_SOUL_CRYSTAL_WAS_NOT_ABLE_TO_ABSORB_THE_SOUL: i16 = 975;
    pub const THE_SOUL_CRYSTAL_BROKE_BECAUSE_IT_WAS_NOT_ABLE_TO_ENDURE_THE_SOUL_ENERGY: i16 = 976;
    pub const THE_SOUL_CRYSTAL_IS_REFUSING_TO_ABSORB_THE_SOUL: i16 = 978;
    // Manor (G26): `Sow` reports its result to the whole party, `Harvesting`
    // refuses a non-seeder privately.
    pub const THE_SEED_WAS_SUCCESSFULLY_SOWN: i16 = 889;
    pub const THE_SEED_WAS_NOT_SOWN: i16 = 890;
    pub const YOU_ARE_NOT_AUTHORIZED_TO_HARVEST: i16 = 891;
    pub const THE_HARVEST_HAS_FAILED: i16 = 892;
    pub const THE_HARVEST_FAILED_BECAUSE_THE_SEED_WAS_NOT_SOWN: i16 = 893;
    /// `$c1 harvested $s3 $s2(s).`
    pub const C1_HARVESTED_S3_S2_S: i16 = 1137;
    /// `$c1 harvested $s2.`
    pub const C1_HARVESTED_S2: i16 = 1138;
    pub const WOULD_YOU_LIKE_TO_OPEN_THE_GATE: i16 = 1140;
    pub const WOULD_YOU_LIKE_TO_CLOSE_THE_GATE: i16 = 1141;
    pub const THE_TARGET_IS_UNAVAILABLE_FOR_SEEDING: i16 = 1516;
    // Multisell (G30): the enchanted-product ack and the ingredient-shortfall
    // message.
    pub const ACQUIRED_S1_S2: i16 = 371;
    pub const YOU_NEED_S2_S1_S: i16 = 2961;
    pub const YOU_HAVE_OBTAINED_S1_ADENA: i16 = 28;
    pub const YOU_HAVE_OBTAINED_S2_S1: i16 = 29;
    pub const YOU_HAVE_OBTAINED_S1: i16 = 30;
    /// "You have obtained a +$s1 $s2." — the enchant-carrying grant message
    /// (`Restoration`/`RestorationRandom` when the created item is enchanted).
    pub const YOU_HAVE_OBTAINED_A_S1_S2: i16 = 369;
    // Item use (G14): `ExtractableItems` (pack/box unpacking).
    pub const THERE_WAS_NOTHING_FOUND_INSIDE: i16 = 1669;
    pub const YOUR_INVENTORY_IS_FULL: i16 = 129;
    pub const YOU_CANNOT_USE_THE_BEAUTY_SHOP_WHILE_REGISTERED_IN_THE_OLYMPIAD: i16 = 4127;
    // Clan-hall lease (G24) — broadcast to the owning clan's online members.
    /// `Payment for your clan hall has not been made. Please make payment to
    /// your clan warehouse by $s1 tomorrow.` — takes the lease as an `Int`.
    pub const PAYMENT_FOR_YOUR_CLAN_HALL_HAS_NOT_BEEN_MADE_PLEASE_MAKE_PAYMENT_TO_YOUR_CLAN_WAREHOUSE_BY_S1_TOMORROW: i16 = 1051;
    /// `The clan hall fee is one week overdue; therefore the clan hall
    /// ownership has been revoked.`
    pub const THE_CLAN_HALL_FEE_IS_ONE_WEEK_OVERDUE_THEREFORE_THE_CLAN_HALL_OWNERSHIP_HAS_BEEN_REVOKED: i16 = 1052;
    // Castle-siege registration refusals (G24). Java sends one of these from
    // `Siege.checkIfCanRegister`, plus the dissolution guard in
    // `RequestJoinSiege` itself.
    /// `The deadline to register for the siege of $s1 has passed.` — takes a
    /// `CastleName` parameter.
    pub const THE_DEADLINE_TO_REGISTER_FOR_THE_SIEGE_OF_S1_HAS_PASSED: i16 = 845;
    pub const THIS_IS_NOT_THE_TIME_FOR_SIEGE_REGISTRATION_AND_SO_REGISTRATION_AND_CANCELLATION_CANNOT_BE_DONE: i16 = 660;
    pub const YOU_CANNOT_REGISTER_AS_AN_ATTACKER_BECAUSE_YOU_ARE_IN_AN_ALLIANCE_WITH_THE_CASTLE_OWNING_CLAN: i16 = 690;
    pub const YOUR_APPLICATION_HAS_BEEN_DENIED_BECAUSE_YOU_HAVE_ALREADY_SUBMITTED_A_REQUEST_FOR_ANOTHER_CASTLE_SIEGE: i16 = 639;
    pub const YOUR_CLAN_MAY_NOT_REGISTER_TO_PARTICIPATE_IN_A_SIEGE_WHILE_UNDER_A_GRACE_PERIOD_OF_THE_CLAN_S_DISSOLUTION: i16 = 1114;

    /// `The distance is too far and so the casting has been cancelled.`
    pub const THE_DISTANCE_IS_TOO_FAR_AND_SO_THE_CASTING_HAS_BEEN_STOPPED: i16 = 748;
    /// `You have exceeded the weight limit.` — the bulk-purchase weight refusal.
    pub const YOU_ARE_LOGGED_IN_TO_TWO_PLACES_IF_YOU_SUSPECT_ACCOUNT_THEFT_WE_RECOMMEND_CHANGING_YOUR_PASSWORD_SCANNING_YOUR_COMPUTER_FOR_VIRUSES_AND_USING_AN_ANTI_VIRUS_SOFTWARE: i16 = 421;
    pub const THIS_QUEST_CANNOT_BE_DELETED: i16 = 4091;
    pub const YOU_HAVE_EXCEEDED_THE_WEIGHT_LIMIT: i16 = 422;
    pub const YOU_HAVE_AVOIDED_C1_S_ATTACK: i16 = 42;
    pub const YOU_HAVE_MISSED: i16 = 43;
    pub const CRITICAL_HIT: i16 = 44;
    pub const YOUR_LEVEL_HAS_INCREASED: i16 = 96;
    /// Java `SystemMessage(String)` / `Player.sendMessage(String)` — a bare
    /// `$s1` text line (`SystemMessageId.S1_2`).
    pub const S1_2: i16 = 1983;
    /// `$s1` (`SystemMessageId.S1_3`) — the PK/PvP announcement
    /// (`Custom/PvpAnnounce.ini`).
    pub const S1_3: i16 = 1987;
    /// "$c1 has resisted your $s2." — a debuff failed its landing roll
    /// (`Formulas.calcEffectSuccess`). Params: `[Text(targetName), SkillName]`.
    pub const C1_HAS_RESISTED_YOUR_S2: i16 = 139;
    pub const THE_OPPOSING_CLAN_HAS_STARTED_S1: i16 = 287;
    /// "Drain was only 50% successful." — `calcMagicDam`'s half-damage branch
    /// on an HP-drain skill.
    pub const DRAIN_WAS_ONLY_50_PERCENT_SUCCESSFUL: i16 = 156;
    /// "You resisted $c1's drain." — shown to a *player target* that resisted
    /// an incoming drain. Params: `[Text(casterName)]`.
    pub const YOU_RESISTED_C1_S_DRAIN: i16 = 157;
    /// "Your attack has failed." — `calcMagicDam`'s half-damage branch on a
    /// non-drain magic skill.
    pub const YOUR_ATTACK_HAS_FAILED: i16 = 158;
    /// "You resisted $c1's magic." — shown to a *player target* that resisted
    /// an incoming spell. Params: `[Text(casterName)]`.
    pub const YOU_RESISTED_C1_S_MAGIC: i16 = 159;
    pub const YOU_HAVE_ACQUIRED_S1_SP: i16 = 331;
    pub const YOU_HAVE_EARNED_S1_XP: i16 = 45;
    pub const YOUR_SP_HAS_DECREASED_BY_S1: i16 = 538;
    pub const YOUR_XP_HAS_DECREASED_BY_S1: i16 = 539;
    pub const C1_HAS_EVADED_C2_S_ATTACK: i16 = 2264;
    pub const C1_S_ATTACK_WENT_ASTRAY: i16 = 2265;
    pub const C1_LANDED_A_CRITICAL_HIT: i16 = 2266;
    /// `Player.sendDamageMessage`: shown to the attacker when the target
    /// silently blocks the hit (invul / HP-block) instead of the damage line.
    pub const THE_ATTACK_HAS_BEEN_BLOCKED: i16 = 1996;
    /// `Player.sendDamageMessage`: the attacker's line against a door / control
    /// tower — a plain damage number with no target name.
    pub const YOU_HIT_FOR_S1_DAMAGE: i16 = 35;
    /// `Summon.sendDamageMessage`'s crit line for a pet, sent to its owner.
    pub const PET_S_CRITICAL_HIT: i16 = 1017;
    /// `Summon.sendDamageMessage`'s crit line for a servitor.
    pub const SUMMONED_MONSTER_S_CRITICAL_HIT: i16 = 1028;
    pub const YOU_HAVE_ACQUIRED_S1_XP_BONUS_S2_AND_S3_SP_BONUS_S4: i16 = 3259;
    pub const NOT_ENOUGH_HP: i16 = 23;
    pub const NOT_ENOUGH_MP: i16 = 24;
    // Crafting (G15.7).
    pub const S1_HAS_BEEN_ADDED: i16 = 851;
    pub const THAT_RECIPE_IS_ALREADY_REGISTERED: i16 = 840;
    pub const THE_RECIPE_CANNOT_BE_REGISTERED_YOU_DO_NOT_HAVE_THE_ABILITY_TO_CREATE_ITEMS: i16 =
        1061;
    pub const YOUR_CREATE_ITEM_LEVEL_IS_TOO_LOW_TO_REGISTER_THIS_RECIPE: i16 = 404;
    pub const UP_TO_S1_RECIPES_CAN_BE_REGISTERED: i16 = 894;
    pub const YOU_MAY_NOT_ALTER_YOUR_RECIPE_BOOK_WHILE_ENGAGED_IN_MANUFACTURING: i16 = 853;
    // The Salvation craft packets (`RequestRecipe*`, `RecipeHolder`,
    // `Player.tryLuck`).
    pub const THE_RECIPE_IS_INCORRECT: i16 = 852;
    pub const NO_RECIPES_HAVE_BEEN_REGISTERED: i16 = 895;
    pub const QUEST_RECIPES_CAN_NOT_BE_REGISTERED: i16 = 896;
    pub const YOUR_RECIPE_BOOK_MAY_NOT_BE_ACCESSED_WHILE_USING_A_SKILL: i16 = 1124;
    pub const A_PRIVATE_STORE_MAY_NOT_BE_OPENED_WHILE_USING_A_SKILL: i16 = 1128;
    pub const YOUR_REPUTATION_HAS_BEEN_CHANGED_TO_S1: i16 = 1282;
    pub const YOU_CANNOT_OPEN_A_PRIVATE_WORKSHOP_HERE: i16 = 1297;
    pub const ITEMS_ARE_NOT_AVAILABLE_FOR_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP: i16 = 1578;
    pub const CRAFTING_CRITICAL: i16 = 4029;
    pub const LADY_LUCK_SMILES_UPON_YOU: i16 = 4244;
    pub const CURRENTLY_CRAFTING_AN_ITEM_PLEASE_WAIT: i16 = 7204;
    pub const YOU_NEED_S2_MORE_S1_S: i16 = 854;
    pub const YOU_FAILED_AT_MIXING_THE_ITEM: i16 = 719;
    pub const S1_DISAPPEARED: i16 = 302;
    /// `Incorrect item count.` — two ids with the same text: 347 is the
    /// soul crystal extraction's, 351 `Player.destroyItem`'s.
    pub const INCORRECT_ITEM_COUNT: i16 = 347;
    pub const CHAT_ENABLED: i16 = 345;
    pub const CHAT_DISABLED: i16 = 346;
    pub const INCORRECT_ITEM_COUNT_2: i16 = 351;
    // Soul crystal system (`RequestItemEnsoul`).
    pub const CANNOT_USE_THE_SOUL_CRYSTAL_SYSTEM_WHILE_USING_THE_PRIVATE_STORE_WORKSHOP: i16 = 4337;
    pub const CANNOT_USE_THE_SOUL_CRYSTAL_SYSTEM_WHILE_FROZEN: i16 = 4338;
    pub const CANNOT_USE_THE_SOUL_CRYSTAL_SYSTEM_WHILE_DEAD: i16 = 4339;
    pub const CANNOT_USE_THE_SOUL_CRYSTAL_SYSTEM_WHILE_TRADING: i16 = 4340;
    pub const CANNOT_USE_THE_SOUL_CRYSTAL_SYSTEM_WHILE_PETRIFIED: i16 = 4341;
    pub const CANNOT_USE_THE_SOUL_CRYSTAL_SYSTEM_WHILE_FISHING: i16 = 4342;
    pub const CANNOT_USE_THE_SOUL_CRYSTAL_SYSTEM_WHILE_SEATED: i16 = 4343;
    pub const CANNOT_USE_THE_SOUL_CRYSTAL_SYSTEM_WHILE_IN_BATTLE: i16 = 4344;
    pub const INVALID_SOUL_CRYSTAL: i16 = 4349;
    /// "You have taken $s1 damage because you were unable to breathe." — the
    /// drowning beat (`WaterTask`).
    pub const YOU_HAVE_TAKEN_S1_DAMAGE_BECAUSE_YOU_WERE_UNABLE_TO_BREATHE: i16 = 297;
    /// "You received $s1 falling damage." — the `_fallingDamageTask` beat.
    pub const YOU_RECEIVED_S1_FALLING_DAMAGE: i16 = 296;
    /// The three `MinimumChatLevel` refusals — one per channel, which is why
    /// the gate cannot be written once and shared.
    pub const SHOUT_CHAT_CANNOT_BE_USED_BY_NON_PREMIUM_USERS_LV_S1_OR_LOWER: i16 = 4104;
    pub const GENERAL_CHAT_CANNOT_BE_USED_BY_NON_PREMIUM_USERS_LV_S1_OR_LOWER: i16 = 4106;
    pub const NON_PREMIUM_USERS_LV_S1_OR_LOWER_CAN_RESPOND_TO_A_WHISPER_BUT_CANNOT_INITIATE_IT:
        i16 = 4107;
    /// `ChatTrade`'s hard-coded level-20 refusal.
    pub const TRADE_CHAT_CANNOT_BE_USED_BY_NON_PREMIUM_USERS_LV_S1_OR_LOWER: i16 = 4105;
    /// `Instance.onDeath`'s eject warning.
    pub const IF_YOU_ARE_NOT_RESURRECTED_WITHIN_S1_MIN_YOU_WILL_BE_EXPELLED_FROM_THE_INSTANT_ZONE: i16 = 3147;
    /// "Summoning your pet…" — the pet-manager evolve/restore flows (G29).
    pub const SUMMONING_YOUR_PET: i16 = 547;
    pub const S2_S1_S_DISAPPEARED: i16 = 301;
    pub const WHILE_YOU_ARE_ENGAGED_IN_COMBAT_YOU_CANNOT_OPERATE_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP: i16 = 1135;
    /// "The purchase price is higher than the amount of money that you have and
    /// so you cannot open a personal store."
    pub const THE_PURCHASE_PRICE_IS_HIGHER_THAN_THE_AMOUNT_OF_MONEY_THAT_YOU_HAVE_AND_SO_YOU_CANNOT_OPEN_A_PERSONAL_STORE: i16 = 720;
    pub const S2_HAS_BEEN_CREATED_FOR_C1_AFTER_THE_PAYMENT_OF_S3_ADENA_WAS_RECEIVED: i16 = 1145;
    pub const C1_CREATED_S2_AFTER_RECEIVING_S3_ADENA: i16 = 1146;
    pub const S3_S2_S_HAVE_BEEN_CREATED_FOR_C1_AT_THE_PRICE_OF_S4_ADENA: i16 = 1147;
    pub const C1_CREATED_S3_S2_S_AT_THE_PRICE_OF_S4_ADENA: i16 = 1148;
    pub const YOU_FAILED_TO_CREATE_S2_FOR_C1_AT_THE_PRICE_OF_S3_ADENA: i16 = 1149;
    pub const C1_HAS_FAILED_TO_CREATE_S2_AT_THE_PRICE_OF_S3_ADENA: i16 = 1150;
    /// `OpenCommonRecipeBook`/`OpenDwarfRecipeBook` — a craft skill used while a
    /// private store is up.
    pub const ITEM_CREATION_IS_NOT_POSSIBLE_WHILE_ENGAGED_IN_A_TRADE: i16 = 1125;
    pub const YOUR_CASTING_HAS_BEEN_INTERRUPTED: i16 = 27;
    pub const YOU_USE_S1: i16 = 46;
    pub const S1_IS_NOT_AVAILABLE_AT_THIS_TIME_BEING_PREPARED_FOR_REUSE: i16 = 48;
    pub const INVALID_TARGET: i16 = 109;
    pub const THE_TRAP_DEVICE_HAS_BEEN_STOPPED: i16 = 715;
    /// My Teleports (`Player.teleportBookmark*`, `AddTeleportBookmarkSlot`).
    pub const YOU_CANNOT_USE_MY_TELEPORTS_DURING_A_BATTLE: i16 = 2348;
    pub const YOU_CANNOT_USE_MY_TELEPORTS_WHILE_PARTICIPATING_A_LARGE_SCALE_BATTLE_SUCH_AS_A_CASTLE_SIEGE_FORTRESS_SIEGE_OR_CLAN_HALL_SIEGE: i16 = 2349;
    pub const YOU_CANNOT_USE_MY_TELEPORTS_DURING_A_DUEL: i16 = 2350;
    pub const YOU_CANNOT_USE_MY_TELEPORTS_WHILE_FLYING: i16 = 2351;
    pub const YOU_CANNOT_USE_MY_TELEPORTS_WHILE_PARTICIPATING_IN_AN_OLYMPIAD_MATCH: i16 = 2352;
    pub const YOU_CANNOT_USE_MY_TELEPORTS_WHILE_YOU_ARE_IN_A_PETRIFIED_OR_PARALYZED_STATE: i16 =
        2353;
    pub const YOU_CANNOT_USE_MY_TELEPORTS_WHILE_YOU_ARE_DEAD: i16 = 2354;
    pub const YOU_CANNOT_USE_MY_TELEPORTS_IN_THIS_AREA: i16 = 2355;
    pub const YOU_CANNOT_USE_MY_TELEPORTS_UNDERWATER: i16 = 2356;
    pub const YOU_HAVE_NO_SPACE_TO_SAVE_THE_TELEPORT_LOCATION: i16 = 2358;
    pub const YOU_CANNOT_TELEPORT_BECAUSE_YOU_DO_NOT_HAVE_A_TELEPORT_ITEM: i16 = 2359;
    pub const YOUR_NUMBER_OF_MY_TELEPORTS_SLOTS_HAS_REACHED_ITS_MAXIMUM_LIMIT: i16 = 2390;
    pub const THE_NUMBER_OF_MY_TELEPORTS_SLOTS_HAS_BEEN_INCREASED: i16 = 2409;
    pub const THE_MATCH_C1_PREVIOUSLY_PARTICIPATED_IN_SHOULD_END_BEFORE_YOU_APPLY_PLEASE_TRY_AGAIN_LATER: i16 = 1502;
    pub const THE_MATCH_IS_BEING_PREPARED_PLEASE_TRY_AGAIN_LATER: i16 = 2701;
    pub const TEAM_MEMBERS_WERE_MODIFIED_BECAUSE_THE_TEAMS_WERE_UNBALANCED: i16 = 2703;
    pub const YOU_CANNOT_REGISTER_BECAUSE_CAPACITY_HAS_BEEN_EXCEEDED: i16 = 2704;
    pub const YOU_MUST_WAIT_10_SEC_BEFORE_ATTEMPTING_TO_REGISTER_AGAIN: i16 = 2707;
    pub const YOU_CANNOT_REGISTER_WHILE_IN_POSSESSION_OF_A_CURSED_WEAPON: i16 = 2708;
    pub const APPLICANTS_FOR_THE_OLYMPIAD_UNDERGROUND_COLISEUM_OR_KRATEI_S_CUBE_MATCHES_CANNOT_REGISTER: i16 = 2709;
    pub const THE_C1_TEAM_HAS_WON: i16 = 2928;
    /// Airships (`AirShipGludioGracia.onEvent`, the summon conditions).
    pub const YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_TRANSFORMED: i16 = 2247;
    pub const YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_PETRIFIED: i16 = 2248;
    pub const YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_DEAD: i16 = 2249;
    pub const YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_FISHING: i16 = 2250;
    pub const YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_IN_BATTLE: i16 = 2251;
    pub const YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_IN_A_DUEL: i16 = 2252;
    pub const YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_SITTING: i16 = 2253;
    pub const YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_CASTING: i16 = 2254;
    pub const YOU_CANNOT_BOARD_AN_AIRSHIP_WHEN_A_CURSED_WEAPON_IS_EQUIPPED: i16 = 2255;
    pub const YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_HOLDING_A_FLAG: i16 = 2256;
    pub const YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_A_PET_OR_A_SERVITOR_IS_SUMMONED: i16 = 2257;
    pub const A_SERVITOR_OR_PET_CANNOT_BE_SUMMONED_WHILE_ON_AN_AIRSHIP: i16 = 2909;
    pub const THIS_ACTION_IS_PROHIBITED_WHILE_MOUNTED_OR_ON_AN_AIRSHIP: i16 = 2728;
    /// Clan airships (`AirShipController`, `ControllableAirShip`,
    /// `MoveToLocationAirShip`).
    pub const IN_ORDER_TO_ACQUIRE_AN_AIRSHIP_THE_CLAN_S_LEVEL_MUST_BE_LEVEL_5_OR_ABOVE: i16 = 2456;
    pub const AN_AIRSHIP_CANNOT_BE_SUMMONED_BECAUSE_EITHER_YOU_HAVE_NOT_REGISTERED_YOUR_AIRSHIP_LICENSE_OR_THE_AIRSHIP_HAS_NOT_YET_BEEN_SUMMONED: i16 = 2457;
    pub const YOUR_CLAN_S_AIRSHIP_IS_ALREADY_BEING_USED_BY_ANOTHER_CLAN_MEMBER: i16 = 2458;
    pub const THE_AIRSHIP_SUMMON_LICENSE_HAS_ALREADY_BEEN_ACQUIRED: i16 = 2459;
    pub const THE_CLAN_OWNED_AIRSHIP_ALREADY_EXISTS: i16 = 2460;
    pub const AIRSHIP_SUMMON_LICENSE_REGISTRATION_CAN_ONLY_BE_DONE_BY_THE_CLAN_LEADER: i16 = 2461;
    pub const AN_AIRSHIP_CANNOT_BE_SUMMONED_BECAUSE_YOU_DON_T_HAVE_ENOUGH_S1: i16 = 2462;
    pub const THE_AIRSHIP_S_FUEL_EP_WILL_SOON_RUN_OUT: i16 = 2463;
    pub const THE_AIRSHIP_S_FUEL_EP_HAS_RUN_OUT_THE_AIRSHIP_S_SPEED_WILL_BE_GREATLY_DECREASED_IN_THIS_CONDITION: i16 = 2464;
    pub const YOUR_AIRSHIP_CANNOT_TELEPORT_BECAUSE_DUE_TO_LOW_FUEL: i16 = 2491;
    pub const ANOTHER_AIRSHIP_HAS_ALREADY_BEEN_SUMMONED_PLEASE_TRY_AGAIN_LATER: i16 = 2722;
    pub const YOU_CANNOT_CONTROL_THE_HELM_WHILE_TRANSFORMED: i16 = 2729;
    pub const YOU_CANNOT_CONTROL_THE_HELM_WHILE_YOU_ARE_PETRIFIED: i16 = 2730;
    pub const YOU_CANNOT_CONTROL_THE_HELM_WHEN_YOU_ARE_DEAD: i16 = 2731;
    pub const YOU_CANNOT_CONTROL_THE_HELM_WHILE_FISHING: i16 = 2732;
    pub const YOU_CANNOT_CONTROL_THE_HELM_WHILE_IN_A_BATTLE: i16 = 2733;
    pub const YOU_CANNOT_CONTROL_THE_HELM_WHILE_IN_A_DUEL: i16 = 2734;
    pub const YOU_CANNOT_CONTROL_THE_HELM_WHILE_IN_A_SITTING_POSITION: i16 = 2735;
    pub const YOU_CANNOT_CONTROL_THE_HELM_WHILE_USING_A_SKILL: i16 = 2736;
    pub const YOU_CANNOT_CONTROL_THE_HELM_WHILE_A_CURSED_WEAPON_IS_EQUIPPED: i16 = 2737;
    pub const YOU_CANNOT_CONTROL_THE_HELM_WHILE_HOLDING_A_FLAG: i16 = 2738;
    pub const YOU_CANNOT_CONTROL_BECAUSE_YOU_ARE_TOO_FAR: i16 = 2762;
    pub const THE_AIRSHIP_SUMMON_LICENSE_HAS_BEEN_ENTERED_YOUR_CLAN_CAN_NOW_SUMMON_THE_AIRSHIP:
        i16 = 2777;
    pub const YOU_CANNOT_USE_MY_TELEPORTS_TO_REACH_THIS_AREA: i16 = 2410;
    pub const YOU_CANNOT_BOOKMARK_THIS_LOCATION_BECAUSE_YOU_DO_NOT_HAVE_A_MY_TELEPORT_FLAG: i16 =
        6501;
    /// Spoil / Sweeper (`Spoil`/`Sweeper` effects, `ConditionPlayerCanSweep`).
    pub const SWEEPER_FAILED_TARGET_NOT_SPOILED: i16 = 343;
    pub const IT_HAS_ALREADY_BEEN_SPOILED: i16 = 357;
    pub const THE_SPOIL_CONDITION_HAS_BEEN_ACTIVATED: i16 = 612;
    pub const PLUNDER_SKILL_HAS_BEEN_ALREADY_USED_ON_THIS_TARGET: i16 = 3712;
    /// `ItemAction`'s mercenary-ticket pickup refusal.
    pub const YOU_DO_NOT_HAVE_THE_AUTHORITY_TO_CANCEL_MERCENARY_POSITIONING: i16 = 654;
    pub const THERE_ARE_NO_PRIORITY_RIGHTS_ON_A_SWEEPER: i16 = 683;
    pub const THE_CORPSE_IS_TOO_OLD_THE_SKILL_CANNOT_BE_USED: i16 = 1247;
    /// `checkInventorySlotsAndWeight(…, true, true)`'s skill line after
    /// YOUR_INVENTORY_IS_FULL — the `OpSweeper` refusal.
    pub const WEIGHT_AND_VOLUME_LIMIT_HAVE_BEEN_EXCEEDED_THAT_SKILL_IS_CURRENTLY_UNAVAILABLE: i16 =
        1123;
    /// `Player.onActionRequest` — the spawn-protection window ending.
    pub const YOU_ARE_NO_LONGER_PROTECTED_FROM_AGGRESSIVE_MONSTERS: i16 = 3108;
    /// "Your shield defense has succeeded." — a block that is not a perfect one.
    pub const YOUR_SHIELD_DEFENSE_HAS_SUCCEEDED: i16 = 111;
    pub const YOUR_EXCELLENT_SHIELD_DEFENSE_WAS_A_SUCCESS: i16 = 1281;
    pub const NOTHING_HAPPENED: i16 = 61;
    pub const CANNOT_SEE_TARGET: i16 = 181;
    /// `//unspawnall`'s broadcast.
    pub const THE_NPC_SERVER_IS_NOT_OPERATING_AT_THIS_TIME: i16 = 1278;
    /// `Creature.doAttack`: a non-attack weapon (`isAttackWeapon="false"`).
    pub const YOU_LOOK_ODDLY_AT_THE_FISHING_POLE_IN_DISBELIEF_AND_REALIZE_THAT_YOU_CAN_T_ATTACK_ANYTHING_WITH_THIS: i16 = 1472;
    pub const THAT_WEAPON_CANNOT_PERFORM_ANY_ATTACKS: i16 = 2066;
    /// `SkillCaster.checkUseConditions`: a `useWeaponSkillsOnly` weapon.
    pub const THAT_WEAPON_CANNOT_USE_ANY_OTHER_SKILL_EXCEPT_THE_WEAPON_S_SKILL: i16 = 2067;
    /// "There are not enough necessary items to use the skill." — the reagent
    /// gate (`SkillCaster.checkUseConditions`, G19).
    pub const THERE_ARE_NOT_ENOUGH_NECESSARY_ITEMS_TO_USE_THE_SKILL: i16 = 2156;
    // Skill enchanting (G19 slice 2)
    pub const YOU_DO_NOT_HAVE_ALL_OF_THE_ITEMS_NEEDED_TO_ENCHANT_THAT_SKILL: i16 = 1439;
    /// "Skill enchant was successful! $s1 has been enchanted."
    pub const SKILL_ENCHANT_WAS_SUCCESSFUL_S1_HAS_BEEN_ENCHANTED: i16 = 1440;
    pub const SKILL_ENCHANT_FAILED_THE_SKILL_WILL_BE_INITIALIZED: i16 = 1441;
    pub const YOU_DO_NOT_HAVE_ENOUGH_SP_TO_ENCHANT_THAT_SKILL: i16 = 1443;
    /// "Enchant skill route change was successful. Lv of enchant skill $s1 will remain."
    pub const ENCHANT_SKILL_ROUTE_CHANGE_WAS_SUCCESSFUL_LV_OF_ENCHANT_SKILL_S1_WILL_REMAIN: i16 =
        2073;
    /// "Skill enchant failed. Current level of enchant skill $s1 will remain unchanged."
    pub const SKILL_ENCHANT_FAILED_CURRENT_LEVEL_OF_ENCHANT_SKILL_S1_WILL_REMAIN_UNCHANGED: i16 =
        2074;
    // GM silence / message refusal (G13.B)
    pub const THAT_PERSON_IS_IN_MESSAGE_REFUSAL_MODE: i16 = 176;
    pub const MESSAGE_REFUSAL_MODE: i16 = 177;
    pub const MESSAGE_ACCEPTANCE_MODE: i16 = 178;
    // Zones (G12)
    pub const YOU_MAY_NOT_ATTACK_THIS_TARGET_IN_A_PEACEFUL_ZONE: i16 = 85;
    pub const YOU_CANNOT_USE_SKILLS_THAT_MAY_HARM_OTHER_PLAYERS_IN_HERE: i16 = 2167;
    /// `targethandlers/{Target,EnemyNot}.java` — a rush skill whose straight
    /// line to the target is not walkable.
    pub const THE_TARGET_IS_LOCATED_WHERE_YOU_CANNOT_CHARGE: i16 = 2187;
    // Siege zone (combat zone) enter/exit
    pub const YOU_HAVE_ENTERED_A_COMBAT_ZONE: i16 = 283;
    pub const YOU_HAVE_LEFT_A_COMBAT_ZONE: i16 = 284;
    /// "Clan member $c1 was named a hero. $s2 points have been added to your
    /// Clan Reputation." — `Hero.claimHero`, broadcast to the hero's clan.
    pub const CLAN_MEMBER_C1_WAS_NAMED_A_HERO_S2_POINTS_HAVE_BEEN_ADDED_TO_YOUR_CLAN_REPUTATION:
        i16 = 1776;
    // Skill acquisition (G13.9)
    pub const YOU_DO_NOT_HAVE_THE_NECESSARY_MATERIALS_OR_PREREQUISITES_TO_LEARN_THIS_SKILL: i16 =
        276;
    pub const YOU_DO_NOT_HAVE_ENOUGH_SP_TO_LEARN_THIS_SKILL: i16 = 278;
    pub const YOU_DO_NOT_MEET_THE_SKILL_LEVEL_REQUIREMENTS: i16 = 2208;
    /// `The previous level skill has not been learned.`
    pub const THE_PREVIOUS_LEVEL_SKILL_HAS_NOT_BEEN_LEARNED: i16 = 2220;
    // Shop (G12)
    pub const YOU_DO_NOT_HAVE_ENOUGH_ADENA: i16 = 279;
    // Offline shops (G33)
    pub const DO_YOU_WISH_TO_EXIT_THE_GAME: i16 = 125;
    pub const PRIVATE_STORE_ALREADY_CLOSED: i16 = 349;
    // Monster Race (G26.5). Reuses `ACQUIRED_S1_S2` (371) above for the ticket
    // buy, with params `[Int(raceNum), ItemName]`.
    pub const MONSTER_RACE_PAYOUT_INFORMATION_IS_NOT_AVAILABLE_WHILE_TICKETS_ARE_BEING_SOLD: i16 =
        1044;
    pub const MONSTER_RACE_TICKETS_ARE_NO_LONGER_AVAILABLE: i16 = 1046;
    /// The race cycle's announcements (`MonsterRaceManager.Announcement`).
    pub const TICKETS_ARE_NOW_AVAILABLE_FOR_MONSTER_RACE_S1: i16 = 816;
    pub const NOW_SELLING_TICKETS_FOR_MONSTER_RACE_S1: i16 = 817;
    pub const TICKET_SALES_FOR_THE_MONSTER_RACE_WILL_END_IN_S1_MIN: i16 = 818;
    pub const TICKETS_SALES_ARE_CLOSED_FOR_MONSTER_RACE_S1_ODDS_ARE_POSTED: i16 = 819;
    pub const MONSTER_RACE_S2_WILL_BEGIN_IN_S1_MIN: i16 = 820;
    pub const MONSTER_RACE_S1_WILL_BEGIN_IN_30_SEC: i16 = 821;
    pub const MONSTER_RACE_S1_IS_ABOUT_TO_BEGIN_COUNTDOWN_IN_FIVE_SEC: i16 = 822;
    pub const THE_RACE_WILL_BEGIN_IN_S1_SEC: i16 = 823;
    pub const THEY_RE_OFF: i16 = 824;
    pub const MONSTER_RACE_S1_IS_FINISHED: i16 = 825;
    pub const FIRST_PRIZE_GOES_TO_THE_PLAYER_IN_LANE_S1_SECOND_PRIZE_GOES_TO_THE_PLAYER_IN_LANE_S2:
        i16 = 826;
    // Item auction (G30.5). `*_S1` variants take `[Long(bid)]` / `[ItemName]`.
    pub const YOUR_BID_PRICE_MUST_BE_HIGHER_THAN_THE_MINIMUM_PRICE_CURRENTLY_BEING_BID: i16 = 677;
    pub const YOU_HAVE_SUBMITTED_A_BID_FOR_THE_AUCTION_OF_S1: i16 = 678;
    pub const YOU_HAVE_CANCELED_YOUR_BID: i16 = 679;
    pub const THERE_ARE_NO_OFFERINGS_I_OWN_OR_I_MADE_A_BID_FOR: i16 = 1883;
    pub const IT_IS_NOT_AN_AUCTION_PERIOD: i16 = 2075;
    pub const THE_HIGHEST_BID_IS_OVER_999_9_BILLION_THEREFORE_YOU_CANNOT_PLACE_A_BID: i16 = 2076;
    pub const YOUR_BID_MUST_BE_HIGHER_THAN_THE_CURRENT_HIGHEST_BID: i16 = 2077;
    pub const YOU_DO_NOT_HAVE_ENOUGH_ADENA_FOR_THIS_BID: i16 = 2078;
    pub const YOU_CURRENTLY_HAVE_THE_HIGHEST_BID_BUT_THE_RESERVE_HAS_NOT_BEEN_MET: i16 = 2079;
    pub const YOU_WERE_OUTBID_THE_NEW_HIGHEST_BID_IS_S1_ADENA: i16 = 2080;
    pub const YOU_HAVE_BID_THE_HIGHEST_PRICE_AND_HAVE_WON_THE_ITEM_THE_ITEM_CAN_BE_FOUND_IN_YOUR_PERSONAL_WAREHOUSE: i16 =
        2131;
    /// "$s1's auction has ended." — `[Int(auctionId)]`.
    pub const S1_S_AUCTION_HAS_ENDED: i16 = 2173;
    // Clan-hall auction (`ClanHallAuctioneer`).
    pub const YOU_CAN_PARTICIPATE_IN_THE_CLAN_HALL_AUCTION_IF_YOUR_CLAN_LEVEL_IS_4_OR_ABOVE_AND_YOU_ARE_THE_CLAN_LEADER_OR_HAVE_THE_AUCTION_RIGHT: i16 =
        673;
    pub const THERE_ARE_NO_CLAN_HALLS_UP_FOR_AUCTION: i16 = 675;
    pub const SINCE_YOU_HAVE_ALREADY_SUBMITTED_A_BID_YOU_ARE_NOT_ALLOWED_TO_PARTICIPATE_IN_ANOTHER_AUCTION_AT_THIS_TIME: i16 =
        676;
    pub const YOU_DO_NOT_MEET_THE_REQUIREMENTS_TO_PARTICIPATE_IN_AN_AUCTION: i16 = 680;
    pub const YOU_HAVE_REGISTERED_FOR_A_CLAN_HALL_AUCTION: i16 = 1004;
    pub const THERE_IS_NOT_ENOUGH_ADENA_IN_THE_CLAN_HALL_WAREHOUSE: i16 = 1005;
    pub const YOUR_BID_HAS_BEEN_SUCCESSFULLY_PLACED: i16 = 1006;
    pub const YOU_MUST_HAVE_RIGHTS_TO_A_CLAN_HALL_AUCTION_IN_ORDER_TO_MAKE_A_BID_FOR_PROVISIONAL_CLAN_HALL: i16 =
        3472;
    pub const YOU_ALREADY_HAVE_A_CLAN_HALL_SO_YOU_CANNOT_BID: i16 = 7451;
    pub const BIDDER_EXISTS_THE_AUCTION_TIME_HAS_BEEN_EXTENDED_BY_5_MIN: i16 = 2159;
    pub const BIDDER_EXISTS_AUCTION_TIME_HAS_BEEN_EXTENDED_BY_3_MIN: i16 = 2160;
    // Instances (G27 / Frintezza).
    pub const YOU_DO_NOT_HAVE_ENOUGH_REQUIRED_ITEMS: i16 = 701;
    // Henna / dye symbols (G16).
    pub const THE_SYMBOL_HAS_BEEN_ADDED: i16 = 877;
    pub const THE_SYMBOL_HAS_BEEN_DELETED: i16 = 878;
    pub const THE_SYMBOL_CANNOT_BE_DRAWN: i16 = 899;
    pub const NO_SLOT_EXISTS_TO_DRAW_THE_SYMBOL: i16 = 900;
    // User commands (G15.5)
    /// "Current Location: $s1" — the `/loc` fallback when the map region has
    /// no `locId` message.
    pub const CURRENT_LOCATION_S1: i16 = 2361;
    pub const YOU_HAVE_EXCEEDED_THE_QUANTITY_THAT_CAN_BE_INPUTTED: i16 = 1036;
    pub const YOU_HAVE_EXCEEDED_YOUR_OUT_OF_POCKET_ADENA_LIMIT: i16 = 403;
    pub const C1_PURCHASED_S2: i16 = 378;
    pub const YOU_CANNOT_PICK_UP_OR_USE_ITEMS_WHILE_TRADING: i16 = 149;
    pub const A_USER_CURRENTLY_PARTICIPATING_IN_THE_OLYMPIAD_CANNOT_SEND_PARTY_AND_FRIEND_INVITATIONS:
        i16 = 3094;
    pub const C1_S_PARTY_HAS_BEEN_CHALLENGED_TO_A_DUEL: i16 = 1928;
    pub const C1_HAS_ACCEPTED_YOUR_CHALLENGE_TO_A_DUEL_THE_DUEL_WILL_BEGIN_IN_A_FEW_MOMENTS: i16 =
        1929;
    pub const YOU_HAVE_ACCEPTED_C1_S_CHALLENGE_A_DUEL_THE_DUEL_WILL_BEGIN_IN_A_FEW_MOMENTS: i16 =
        1930;
    pub const YOU_HAVE_ACCEPTED_C1_S_CHALLENGE_TO_A_PARTY_DUEL_THE_DUEL_WILL_BEGIN_IN_A_FEW_MOMENTS:
        i16 = 1933;
    pub const S1_HAS_ACCEPTED_YOUR_CHALLENGE_TO_DUEL_AGAINST_THEIR_PARTY_THE_DUEL_WILL_BEGIN_IN_A_FEW_MOMENTS:
        i16 = 1934;
    pub const THE_OPPOSING_PARTY_HAS_DECLINED_YOUR_CHALLENGE_TO_A_DUEL: i16 = 1936;
    pub const SINCE_THE_PERSON_YOU_CHALLENGED_IS_NOT_CURRENTLY_IN_A_PARTY_THEY_CANNOT_DUEL_AGAINST_YOUR_PARTY:
        i16 = 1937;
    pub const C1_HAS_CHALLENGED_YOU_TO_A_DUEL: i16 = 1938;
    pub const C1_S_PARTY_HAS_CHALLENGED_YOUR_PARTY_TO_A_DUEL: i16 = 1939;
    pub const THE_OPPOSING_PARTY_IS_CURRENTLY_UNABLE_TO_ACCEPT_A_CHALLENGE_TO_A_DUEL: i16 = 1942;
    pub const C1_IS_SET_TO_REFUSE_DUEL_REQUESTS_AND_CANNOT_RECEIVE_A_DUEL_REQUEST: i16 = 3169;
    pub const YOU_HAVE_REQUESTED_A_TRADE_WITH_C1: i16 = 118;
    pub const C1_HAS_DENIED_YOUR_REQUEST_TO_TRADE: i16 = 119;
    pub const YOU_BEGIN_TRADING_WITH_C1: i16 = 120;
    pub const C1_HAS_CONFIRMED_THE_TRADE: i16 = 121;
    pub const YOU_MAY_NO_LONGER_ADJUST_ITEMS_IN_THE_TRADE_BECAUSE_THE_TRADE_HAS_BEEN_CONFIRMED:
        i16 = 122;
    pub const YOUR_TRADE_WAS_SUCCESSFUL: i16 = 123;
    pub const C1_HAS_CANCELLED_THE_TRADE: i16 = 124;
    pub const YOU_ARE_ALREADY_TRADING_WITH_SOMEONE: i16 = 142;
    pub const C1_IS_ALREADY_TRADING_WITH_ANOTHER_PERSON_PLEASE_TRY_AGAIN_LATER: i16 = 143;
    pub const C1_HAS_BEEN_REPORTED_AS_AN_ILLEGAL_PROGRAM_USER_AND_IS_CURRENTLY_BEING_INVESTIGATED:
        i16 = 2481;
    pub const YOUR_PET_CANNOT_CARRY_ANY_MORE_ITEMS_2: i16 = 546;
    pub const YOUR_PET_IS_DEAD_AND_ANY_ATTEMPT_YOU_MAKE_TO_GIVE_IT_SOMETHING_GOES_UNRECOGNIZED:
        i16 = 590;
    pub const C1_PURCHASED_S3_S2_S: i16 = 380;
    pub const YOU_HAVE_PURCHASED_S2_FROM_C1: i16 = 559;
    pub const YOU_HAVE_PURCHASED_S3_S2_S_FROM_C1: i16 = 561;
    pub const THE_TRADE_WAS_SUCCESSFUL: i16 = 4358;
    pub const ONLY_CHARACTERS_OF_LEVEL_S1_OR_HIGHER_ARE_ELIGIBLE_FOR_REWARDS: i16 = 4428;
    pub const THIS_ITEM_CANNOT_BE_COMBINED: i16 = 4247;
    pub const NOT_ENOUGH_INGREDIENTS: i16 = 4259;
    pub const YOU_CANNOT_USE_ALCHEMY_DURING_BATTLE: i16 = 4270;
    pub const YOU_CANNOT_COMBINE_ITEMS_THAT_HAVE_BEEN_ENCHANTED_OR_AUGMENTED: i16 = 4279;
    pub const YOU_CANNOT_USE_ALCHEMY_WHILE_TRADING_OR_USING_A_PRIVATE_STORE_OR_SHOP: i16 = 4280;
    pub const YOU_CANNOT_USE_ALCHEMY_WHILE_DEAD: i16 = 4281;
    pub const YOU_CANNOT_USE_ALCHEMY_WHILE_IMMOBILE: i16 = 4282;
    pub const THERE_IS_NOT_ENOUGH_INVENTORY_SPACE_PLEASE_MAKE_MORE_ROOM_AND_TRY_AGAIN: i16 = 3675;
    pub const S1_WILL_BE_AVAILABLE_FOR_RE_USE_AFTER_S2_HR_S3_MIN: i16 = 2230;
    pub const YOU_HAVE_OBTAINED_S1_SIBI_S_COINS: i16 = 3849;
    pub const THERE_ARE_S1_HR_AND_S2_MIN_REMAINING_UNTIL_THE_ITEM_CAN_BE_OBTAINED_AGAIN: i16 = 2034;
    pub const THERE_ARE_S1_MIN_REMAINING_UNTIL_THE_ITEM_CAN_BE_OBTAINED_AGAIN: i16 = 2035;
    pub const YOU_HAVE_DEFEATED_THOMAS_D_TURKEY_AND_RESCUED_SANTA: i16 = 2934;
    pub const THOMAS_D_TURKEY_HAS_APPEARED_PLEASE_SAVE_SANTA: i16 = 2933;
    pub const YOU_DID_NOT_RESCUE_SANTA_AND_THOMAS_D_TURKEY_HAS_DISAPPEARED: i16 = 6505;
    pub const THE_AMITY_LEVEL_OF_S1_HAS_INCREASED_OPEN_THE_FACTIONS_WINDOW_TO_CHECK: i16 = 4423;
    pub const YOU_OBTAINED_S1_FACTION_POINTS_FOR_S2: i16 = 4451;
    pub const YOUR_TARGET_IS_OUT_OF_RANGE: i16 = 22;
    pub const S1_HP_HAS_BEEN_RESTORED: i16 = 1066;
    pub const S2_HP_HAS_BEEN_RESTORED_BY_C1: i16 = 1067;
    /// `Heal`'s line for Cubic Heal (4051), in place of the restored count.
    pub const REJUVENATING_HP: i16 = 25;
    pub const S1_CP_HAS_BEEN_RESTORED: i16 = 1405;
    pub const S2_CP_HAS_BEEN_RESTORED_BY_C1: i16 = 1406;
    pub const YOU_DO_NOT_MEET_THE_REQUIRED_CONDITION_TO_EQUIP_THAT_ITEM: i16 = 1518;
    pub const YOUR_SERVITOR_HAS_VANISHED_YOU_LL_NEED_TO_SUMMON_A_NEW_ONE: i16 = 1521;
    pub const ARCANE_SHIELD_DECREASED_YOUR_MP_BY_S1_INSTEAD_OF_HP: i16 = 3255;
    pub const MP_BECAME_0_AND_THE_ARCANE_SHIELD_IS_DISAPPEARING: i16 = 3256;
    pub const M_CRITICAL: i16 = 1280;
    /// "Congratulations. Your raid was successful."
    pub const CONGRATULATIONS_YOUR_RAID_WAS_SUCCESSFUL: i16 = 1209;
    /// "You have earned $s1 raid point(s)."
    pub const YOU_HAVE_EARNED_S1_RAID_POINT_S: i16 = 1725;
    /// "You already have a pet."
    pub const YOU_ALREADY_HAVE_A_PET: i16 = 543;
    /// "You cannot summon during combat." — `SummonItems`' attacking guard.
    pub const YOU_CANNOT_SUMMON_DURING_COMBAT: i16 = 578;
    /// `CanSummonPet`'s first two refusals.
    pub const YOU_MAY_NOT_SUMMON_MULTIPLE_PETS_AT_THE_SAME_TIME: i16 = 580;
    pub const YOU_CANNOT_SUMMON_DURING_A_TRADE_OR_WHILE_USING_A_PRIVATE_STORE: i16 = 577;
    /// "You may not summon from your current location." — `CallPc
    /// .checkSummonTargetStatus` from inside an instance.
    pub const YOU_MAY_NOT_SUMMON_FROM_YOUR_CURRENT_LOCATION: i16 = 650;
    /// "$c1 has rolled a $s2." — the party dice result.
    pub const C1_HAS_ROLLED_A_S2: i16 = 834;
    /// "You may not throw the dice at this time. Try again later."
    pub const YOU_MAY_NOT_THROW_THE_DICE_AT_THIS_TIME_TRY_AGAIN_LATER: i16 = 835;
    /// "Your pet gained $s1 XP."
    pub const YOUR_PET_GAINED_S1_XP: i16 = 1014;
    /// "Your pet ate a little, but is still hungry."
    pub const YOUR_PET_ATE_A_LITTLE_BUT_IS_STILL_HUNGRY: i16 = 596;
    /// "This pet cannot use this item."
    pub const THIS_PET_CANNOT_USE_THIS_ITEM: i16 = 972;
    /// "Your pet was hungry so it ate $s1."
    pub const YOUR_PET_WAS_HUNGRY_SO_IT_ATE_S1: i16 = 1527;
    /// "Your pet is tired of starving and has left you."
    pub const YOUR_PET_IS_TIRED_OF_STARVING_AND_HAS_LEFT_YOU: i16 = 593;
    /// "Your pet is very hungry. Please be careful."
    pub const YOUR_PET_IS_VERY_HUNGRY_PLEASE_BE_CAREFUL: i16 = 597;
    /// "Your pet picked up $s1."
    pub const YOUR_PET_PICKED_UP_S1: i16 = 1020;
    /// "Your pet picked up $s2 $s1(s)."
    pub const YOUR_PET_PICKED_UP_S2_S1_S: i16 = 1021;
    /// "Your pet picked up +$s1 $s2."
    pub const YOUR_PET_PICKED_UP_S1_S2: i16 = 1022;
    /// "Your pet picked up $s1 Adena."
    pub const YOUR_PET_PICKED_UP_S1_ADENA: i16 = 1023;
    /// "Your pet put on $s1."
    pub const YOUR_PET_PUT_ON_S1: i16 = 1024;
    /// "Your pet took off $s1."
    pub const YOUR_PET_TOOK_OFF_S1: i16 = 1025;
    /// "There is not much time remaining until the pet leaves."
    pub const THERE_IS_NOT_MUCH_TIME_REMAINING_UNTIL_THE_PET_LEAVES: i16 = 2372;
    /// "The pet is now leaving."
    pub const THE_PET_IS_NOW_LEAVING: i16 = 2373;
    /// "Your pet is starving and will not obey until it gets it's food. Feed your pet!"
    pub const YOUR_PET_IS_STARVING_AND_WILL_NOT_OBEY_UNTIL_IT_GETS_IT_S_FOOD_FEED_YOUR_PET: i16 =
        3213;
    /// "Your servitor passed away." — its lifetime ran out.
    pub const YOUR_SERVITOR_PASSED_AWAY: i16 = 1520;
    /// "There are items in your Pet Inventory rendering you unable to
    /// sell/trade/drop pet summoning items. Please empty your Pet Inventory."
    /// — `Summon.unSummon` with a loaded pet bag.
    pub const THERE_ARE_ITEMS_IN_YOUR_PET_INVENTORY_RENDERING_YOU_UNABLE_TO_SELL_TRADE_DROP_PET_SUMMONING_ITEMS_PLEASE_EMPTY_YOUR_PET_INVENTORY: i16 = 3079;
    /// "The pet has been killed. If you don't resurrect it within 24 hours,
    /// the pet's body will disappear along with all the pet's items."
    ///
    /// Note 1519 vs 1520: this was written as the servitor-expiry id in G29
    /// slice 1, so an expiring servitor showed *this* text instead.
    pub const THE_PET_HAS_BEEN_KILLED_IF_YOU_DON_T_RESURRECT_IT_WITHIN_24_HR_THE_PET_S_BODY_WILL_DISAPPEAR_ALONG_WITH_ALL_THE_PET_S_ITEMS: i16 = 1519;
    /// "A summoned monster uses $s1." — the periodic upkeep item.
    pub const A_SUMMONED_MONSTER_USES_S1: i16 = 1029;
    /// "Since you do not have enough items to maintain the servitor's stay, the
    /// servitor has disappeared."
    pub const SINCE_YOU_DO_NOT_HAVE_ENOUGH_ITEMS_TO_MAINTAIN_THE_SERVITOR_S_STAY_THE_SERVITOR_HAS_DISAPPEARED: i16 = 1143;
    /// "You do not have a servitor."
    pub const YOU_DO_NOT_HAVE_A_SERVITOR: i16 = 2311;
    // Mercenary posting (`handlers/itemhandlers/MercTicket`).
    /// "Place $s1 in the current location and direction. Do you wish to continue?"
    pub const PLACE_S1_IN_THE_CURRENT_LOCATION_AND_DIRECTION_DO_YOU_WISH_TO_CONTINUE: i16 = 651;
    /// "You do not have the authority to position mercenaries."
    pub const YOU_DO_NOT_HAVE_THE_AUTHORITY_TO_POSITION_MERCENARIES: i16 = 653;
    /// "Mercenaries cannot be positioned here."
    pub const MERCENARIES_CANNOT_BE_POSITIONED_HERE: i16 = 655;
    /// "This mercenary cannot be positioned anymore."
    pub const THIS_MERCENARY_CANNOT_BE_POSITIONED_ANYMORE: i16 = 656;
    /// "Positioning cannot be done here because the distance between
    /// mercenaries is too short."
    pub const POSITIONING_CANNOT_BE_DONE_HERE_BECAUSE_THE_DISTANCE_BETWEEN_MERCENARIES_IS_TOO_SHORT:
        i16 = 657;
    // The pet-window orders (`handlers/playeractions/Pet*`).
    /// "You do not have a pet."
    pub const YOU_DO_NOT_HAVE_A_PET: i16 = 2312;
    /// "Your pet uses $s1." — the baby pets' auto-heal announcement.
    pub const YOUR_PET_USES_S1: i16 = 1018;
    /// "When your pet's hunger gauge is at 0, you cannot use your pet."
    pub const WHEN_YOUR_PET_S_HUNGER_GAUGE_IS_AT_0_YOU_CANNOT_USE_YOUR_PET: i16 = 3212;
    /// "Your pet cannot carry any more items." Java declares this string
    /// twice (545 and 546); `Pet.doPickupItem` sends 545.
    pub const YOUR_PET_CANNOT_CARRY_ANY_MORE_ITEMS: i16 = 545;
    /// "You can not try those items on at the same time." — two previewed
    /// items competing for one paperdoll slot.
    pub const YOU_CAN_NOT_TRY_THOSE_ITEMS_ON_AT_THE_SAME_TIME: i16 = 1368;
    /// "You are no longer trying on equipment." — the try-on timer expiring.
    pub const S1_HAS_EXPIRED: i16 = 2364;
    pub const YOU_ARE_NO_LONGER_TRYING_ON_EQUIPMENT_2: i16 = 1306;
    /// "Dead pets cannot be returned to their summoning item."
    pub const DEAD_PETS_CANNOT_BE_RETURNED_TO_THEIR_SUMMONING_ITEM: i16 = 589;
    /// "A pet cannot be unsummoned during battle."
    pub const A_PET_CANNOT_BE_UNSUMMONED_DURING_BATTLE: i16 = 579;
    /// "You may not restore a hungry pet."
    pub const YOU_MAY_NOT_RESTORE_A_HUNGRY_PET: i16 = 594;
    /// "Your pet is too high level to control."
    pub const YOUR_PET_IS_TOO_HIGH_LEVEL_TO_CONTROL: i16 = 1918;
    /// "Force attack is impossible against a temporary allied member during a
    /// siege." — `Summon.canAttack` on a siege friend.
    pub const FORCE_ATTACK_IS_IMPOSSIBLE_AGAINST_A_TEMPORARY_ALLIED_MEMBER_DURING_A_SIEGE: i16 =
        2158;
    /// "That pet/servitor skill cannot be used because it is recharging." —
    /// `Summon.useMagic` on a skill still on reuse.
    pub const THAT_PET_SERVITOR_SKILL_CANNOT_BE_USED_BECAUSE_IT_IS_RECHARGING: i16 = 2396;
    /// "A servitor whom is engaged in battle cannot be de-activated."
    pub const A_SERVITOR_WHOM_IS_ENGAGED_IN_BATTLE_CANNOT_BE_DE_ACTIVATED: i16 = 1724;
    /// "Resurrection has already been proposed."
    pub const RESURRECTION_HAS_ALREADY_BEEN_PROPOSED: i16 = 1513;
    /// "$s1 cannot be used due to unsuitable terms."
    pub const S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS: i16 = 113;
    pub const YOUR_CHARM_OF_COURAGE_IS_TRYING_TO_RESURRECT_YOU_WOULD_YOU_LIKE_TO_RESURRECT_NOW:
        i16 = 2306;
    pub const YOU_CANNOT_CHANGE_WEAPONS_DURING_AN_ATTACK: i16 = 104;
    pub const THAT_ITEM_CANNOT_BE_TAKEN_OFF: i16 = 2065;
    pub const YOU_VE_EXCEEDED_THE_LIMIT_AND_CANNOT_RETRIEVE_THE_ITEM_PLEASE_CHECK_YOUR_LIMIT_IN_THE_INVENTORY: i16 = 7452;
    // Item conditions (`ItemTemplate.checkCondition`) — the two Olympiad
    // refusals it picks between by whether the item is equippable.
    pub const YOU_CANNOT_EQUIP_THAT_ITEM_IN_A_OLYMPIAD_MATCH: i16 = 1507;
    pub const YOU_CANNOT_USE_THAT_ITEM_IN_A_OLYMPIAD_MATCH: i16 = 1508;
    /// `Player.checkItemRestriction`'s cloak arm, which ends the sweep.
    pub const YOUR_CLOAK_HAS_BEEN_UNEQUIPPED_BECAUSE_YOUR_ARMOR_SET_IS_NO_LONGER_COMPLETE: i16 =
        2451;
    /// "Reject resurrection."
    pub const REJECT_RESURRECTION: i16 = 356;
    /// "If a base camp does not exist, resurrection is not possible."
    pub const IF_A_BASE_CAMP_DOES_NOT_EXIST_RESURRECTION_IS_NOT_POSSIBLE: i16 = 716;
    /// "The guardian tower has been destroyed and resurrection is not possible."
    pub const THE_GUARDIAN_TOWER_HAS_BEEN_DESTROYED_AND_RESURRECTION_IS_NOT_POSSIBLE: i16 = 717;
    /// "It is not possible to resurrect in battlegrounds where a siege war is
    /// taking place."
    pub const IT_IS_NOT_POSSIBLE_TO_RESURRECT_IN_BATTLEGROUNDS_WHERE_A_SIEGE_WAR_IS_TAKING_PLACE:
        i16 = 1053;
    /// "$s1 MP has been restored." — a self-cast recharge.
    pub const S1_MP_HAS_BEEN_RESTORED: i16 = 1068;
    /// "$s2 MP has been restored by $c1." — someone else recharged you.
    pub const S2_MP_HAS_BEEN_RESTORED_BY_C1: i16 = 1069;
    /// "$s2's MP has been drained by $c1." — the drain victim's notice.
    pub const S2_S_MP_HAS_BEEN_DRAINED_BY_C1: i16 = 970;
    /// "Your opponent's MP was reduced by $s1." — the caster's own.
    pub const YOUR_OPPONENT_S_MP_WAS_REDUCED_BY_S1: i16 = 1867;
    /// "$c1 resisted $c2's drain." — the victim's notice when `calcMagicAffected` fails.
    pub const C1_RESISTED_C2_S_DRAIN: i16 = 2267;
    pub const C1_HAS_INFLICTED_S3_DAMAGE_ON_C2: i16 = 2261;
    pub const C1_HAS_RECEIVED_S3_DAMAGE_FROM_C2: i16 = 2262;
    pub const YOUR_PET_RECEIVED_S2_DAMAGE_BY_C1: i16 = 1016;
    pub const YOU_HAVE_DEALT_S1_DAMAGE_TO_YOUR_TARGET_AND_S2_DAMAGE_TO_THE_SERVITOR: i16 = 1130;
    pub const THERE_ARE_S2_SEC_REMAINING_IN_S1_S_RE_USE_TIME: i16 = 2303;
    pub const THERE_ARE_S2_MIN_S3_SEC_REMAINING_IN_S1_S_RE_USE_TIME: i16 = 2304;
    pub const THERE_ARE_S2_HR_S3_MIN_AND_S4_SEC_REMAINING_IN_S1_S_RE_USE_TIME: i16 = 2305;
    // Clan membership lifecycle (G18 slice 1)
    pub const YOU_CANNOT_ASK_YOURSELF_TO_APPLY_TO_A_CLAN: i16 = 4;
    pub const S1_IS_ALREADY_A_MEMBER_OF_ANOTHER_CLAN: i16 = 10;
    pub const S1_HAS_BEEN_DISMISSED: i16 = 191;
    // Clan academy (G18.6) — the join/priv refusals already live below.
    pub const CONGRATULATIONS_YOU_WILL_NOW_GRADUATE_FROM_THE_CLAN_ACADEMY_AND_LEAVE_YOUR_CURRENT_CLAN_YOU_CAN_NOW_JOIN_A_CLAN_WITHOUT_BEING_SUBJECT_TO_ANY_PENALTIES: i16 = 1749;
    pub const S2_HAS_BEEN_DESIGNATED_AS_THE_APPRENTICE_OF_CLAN_MEMBER_S1: i16 = 1755;
    pub const YOUR_APPRENTICE_S1_HAS_LOGGED_IN: i16 = 1756;
    pub const YOUR_SPONSOR_C1_HAS_LOGGED_IN: i16 = 1758;
    pub const YOU_DO_NOT_HAVE_THE_RIGHT_TO_DISMISS_AN_APPRENTICE: i16 = 1762;
    pub const S2_CLAN_MEMBER_C1_S_APPRENTICE_HAS_BEEN_REMOVED: i16 = 1763;
    pub const ENTERED_THE_CLAN: i16 = 195;
    pub const YOU_HAVE_LEFT_THE_CLAN: i16 = 197;
    pub const YOU_HAVE_RECENTLY_BEEN_DISMISSED_FROM_A_CLAN_YOU_ARE_NOT_ALLOWED_TO_JOIN_ANOTHER_CLAN_FOR_24_HR: i16 = 199;
    pub const CLAN_MEMBER_S1_HAS_LOGGED_INTO_GAME: i16 = 304;
    pub const YOU_ARE_NOT_A_CLAN_MEMBER_AND_CANNOT_PERFORM_THIS_ACTION: i16 = 212;
    pub const S1_HAS_JOINED_THE_CLAN: i16 = 222;
    pub const S1_HAS_WITHDRAWN_FROM_THE_CLAN: i16 = 223;
    pub const S1_DID_NOT_RESPOND_INVITATION_TO_THE_CLAN_HAS_BEEN_CANCELLED: i16 = 224;
    pub const THAT_PLAYER_ALREADY_BELONGS_TO_ANOTHER_CLAN: i16 = 268;
    pub const YOU_DIDN_T_RESPOND_TO_S1_S_INVITATION_JOINING_HAS_BEEN_CANCELLED: i16 = 225;
    pub const AFTER_A_CLAN_MEMBER_IS_DISMISSED_FROM_A_CLAN_THE_CLAN_MUST_WAIT_AT_LEAST_A_DAY_BEFORE_ACCEPTING_A_NEW_MEMBER: i16 = 231;
    pub const AFTER_LEAVING_OR_HAVING_BEEN_DISMISSED_FROM_A_CLAN_YOU_MUST_WAIT_AT_LEAST_A_DAY_BEFORE_JOINING_ANOTHER_CLAN: i16 = 232;
    pub const THIS_CLAN_IS_FULL_AND_CANNOT_ACCEPT_NEW_MEMBERS_AT_THIS_TIME: i16 = 233;
    pub const A_CLAN_LEADER_CANNOT_WITHDRAW_FROM_THEIR_OWN_CLAN: i16 = 239;
    pub const YOU_HAVE_ALREADY_REQUESTED_THE_DISSOLUTION_OF_YOUR_CLAN: i16 = 263;
    pub const YOU_CANNOT_DISSOLVE_A_CLAN_WHILE_ENGAGED_IN_A_WAR: i16 = 264;
    pub const YOU_CANNOT_DISSOLVE_A_CLAN_DURING_A_SIEGE_OR_WHILE_PROTECTING_A_CASTLE: i16 = 265;
    pub const YOU_CANNOT_DISSOLVE_A_CLAN_WHILE_OWNING_A_CLAN_HALL_OR_CASTLE: i16 = 266;
    pub const YOU_CANNOT_DISMISS_YOURSELF: i16 = 269;
    pub const YOU_HAVE_SUCCEEDED_IN_EXPELLING_THE_CLAN_MEMBER: i16 = 309;
    pub const THE_OPPOSING_CLAN_HAS_REQUESTED_TO_DISSOLVE: i16 = 554;
    pub const C1_CANNOT_JOIN_THE_CLAN_BECAUSE_ONE_DAY_HAS_NOT_YET_PASSED_SINCE_THEY_LEFT_ANOTHER_CLAN: i16 = 760;
    pub const YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT: i16 = 794;
    pub const YOU_CANNOT_LEAVE_A_CLAN_WHILE_ENGAGED_IN_COMBAT: i16 = 1116;
    pub const A_CLAN_MEMBER_MAY_NOT_BE_DISMISSED_DURING_COMBAT: i16 = 1117;
    pub const IN_ORDER_TO_JOIN_THE_CLAN_ACADEMY_YOU_MUST_BE_UNAFFILIATED_WITH_A_CLAN_AND_BE_AN_UNAWAKENED_CHARACTER_LV_84_OR_BELOW_FPR_BOTH_MAIN_AND_SUBCLASS: i16 = 1734;
    pub const S1_DOES_NOT_MEET_THE_REQUIREMENTS_TO_JOIN_A_CLAN_ACADEMY: i16 = 1735;
    pub const S1_IS_FULL_AND_CANNOT_ACCEPT_ADDITIONAL_CLAN_MEMBERS_AT_THIS_TIME: i16 = 1835;
    // Recruitment registry (G18 slice 8)
    pub const YOU_MAY_APPLY_FOR_ENTRY_AFTER_S1_MIN_DUE_TO_CANCELLING_YOUR_APPLICATION: i16 = 4038;
    pub const ENTRY_APPLICATION_COMPLETE_USE_MY_APPLICATION_TO_CHECK_OR_CANCEL_YOUR_APPLICATION_APPLICATION_IS_AUTOMATICALLY_CANCELLED_AFTER_30_DAYS_IF_YOU_CANCEL_APPLICATION_YOU_CANNOT_APPLY_AGAIN_FOR_5_MIN: i16 = 4039;
    pub const ENTRY_APPLICATION_CANCELLED_YOU_MAY_APPLY_TO_A_NEW_CLAN_AFTER_5_MIN: i16 = 4040;
    pub const ENTERED_INTO_WAITING_LIST_NAME_IS_AUTOMATICALLY_DELETED_AFTER_30_DAYS_IF_DELETE_FROM_WAITING_LIST_IS_USED_YOU_CANNOT_ENTER_NAMES_INTO_THE_WAITING_LIST_FOR_5_MIN: i16 = 4043;
    pub const ONLY_THE_CLAN_LEADER_OR_SOMEONE_WITH_RANK_MANAGEMENT_AUTHORITY_MAY_REGISTER_THE_CLAN: i16 = 4031;
    // Crests (G18 slice 7)
    pub const THE_SIZE_OF_THE_IMAGE_FILE_IS_INAPPROPRIATE_PLEASE_ADJUST_TO_16X12_PIXELS: i16 = 209;
    pub const PLEASE_ADJUST_THE_IMAGE_SIZE_TO_8X12: i16 = 476;
    pub const A_CLAN_CREST_CAN_ONLY_BE_REGISTERED_WHEN_THE_CLAN_S_SKILL_LEVEL_IS_3_OR_ABOVE: i16 =
        272;
    pub const AS_YOU_ARE_CURRENTLY_SCHEDULE_FOR_CLAN_DISSOLUTION_YOU_CANNOT_REGISTER_OR_DELETE_A_CLAN_CREST: i16 = 552;
    pub const THE_CLAN_MARK_WAS_SUCCESSFULLY_REGISTERED_THE_SYMBOL_WILL_APPEAR_ON_THE_CLAN_FLAG_AND_THE_INSIGNIA_IS_ONLY_DISPLAYED_ON_ITEMS_PERTAINING_TO_A_CLAN_THAT_OWNS_A_CLAN_HALL_OR_CASTLE: i16 = 1663;
    pub const THE_CLAN_MARK_HAS_BEEN_DELETED: i16 = 1861;
    pub const THE_SIZE_OF_THE_UPLOADED_SYMBOL_DOES_NOT_MEET_THE_STANDARD_REQUIREMENTS: i16 = 3122;
    pub const THE_CREST_WAS_SUCCESSFULLY_REGISTERED: i16 = 3140;
    // Sub-pledges & academy (G18 slice 6)
    pub const YOUR_TITLE_CANNOT_EXCEED_16_CHARACTERS_IN_LENGTH_PLEASE_TRY_AGAIN: i16 = 80;
    pub const TO_ESTABLISH_A_CLAN_ACADEMY_YOUR_CLAN_MUST_BE_LEVEL_5_OR_HIGHER: i16 = 1730;
    pub const CONGRATULATIONS_THE_S1_S_CLAN_ACADEMY_HAS_BEEN_CREATED: i16 = 1741;
    pub const THAT_PRIVILEGE_CANNOT_BE_GRANTED_TO_A_CLAN_ACADEMY_MEMBER: i16 = 1754;
    pub const THE_CONDITIONS_NECESSARY_TO_CREATE_A_MILITARY_UNIT_HAVE_NOT_BEEN_MET: i16 = 1791;
    pub const THE_KNIGHTS_OF_S1_HAVE_BEEN_CREATED: i16 = 1794;
    pub const THE_ROYAL_GUARD_OF_S1_HAVE_BEEN_CREATED: i16 = 1795;
    pub const C1_HAS_BEEN_SELECTED_AS_THE_CAPTAIN_OF_S2: i16 = 1793;
    pub const THE_ROYAL_GUARD_CAPTAIN_CANNOT_BE_APPOINTED: i16 = 1851;
    pub const THE_CAPTAIN_OF_THE_ORDER_OF_KNIGHTS_CANNOT_BE_APPOINTED: i16 = 1850;
    pub const ANOTHER_MILITARY_UNIT_IS_ALREADY_USING_THAT_NAME_PLEASE_ENTER_A_DIFFERENT_NAME: i16 =
        1855;
    pub const YOUR_CLAN_HAS_ALREADY_ESTABLISHED_A_CLAN_ACADEMY: i16 = 1738;
    // Alliances (G18 slice 5)
    pub const THIS_FEATURE_IS_ONLY_AVAILABLE_TO_ALLIANCE_LEADERS: i16 = 464;
    pub const YOU_ARE_NOT_CURRENTLY_ALLIED_WITH_ANY_CLANS: i16 = 465;
    pub const YOU_HAVE_EXCEEDED_THE_LIMIT: i16 = 466;
    pub const YOU_MAY_NOT_ACCEPT_ANY_CLAN_WITHIN_A_DAY_AFTER_EXPELLING_ANOTHER_CLAN: i16 = 467;
    pub const A_CLAN_THAT_HAS_WITHDRAWN_OR_BEEN_EXPELLED_CANNOT_ENTER_INTO_AN_ALLIANCE_WITHIN_ONE_DAY_OF_WITHDRAWAL_OR_EXPULSION: i16 = 468;
    pub const YOU_MAY_NOT_ALLY_WITH_A_CLAN_YOU_ARE_CURRENTLY_AT_WAR_WITH_THAT_WOULD_BE_DIABOLICAL_AND_TREACHEROUS: i16 = 469;
    pub const ONLY_THE_CLAN_LEADER_MAY_APPLY_FOR_WITHDRAWAL_FROM_THE_ALLIANCE: i16 = 470;
    pub const ALLIANCE_LEADERS_CANNOT_WITHDRAW: i16 = 471;
    pub const DIFFERENT_ALLIANCE: i16 = 473;
    pub const THAT_CLAN_DOES_NOT_EXIST: i16 = 474;
    pub const NO_RESPONSE_INVITATION_TO_JOIN_AN_ALLIANCE_HAS_BEEN_CANCELLED: i16 = 477;
    pub const NO_RESPONSE_YOUR_ENTRANCE_TO_THE_ALLIANCE_HAS_BEEN_CANCELLED: i16 = 478;
    pub const ALLIANCE_INFORMATION: i16 = 491;
    pub const ALLIANCE_NAME_S1: i16 = 492;
    pub const CONNECTION_S1_TOTAL_S2: i16 = 493;
    pub const ALLIANCE_LEADER_S2_OF_S1: i16 = 494;
    pub const AFFILIATED_CLANS_TOTAL_S1_CLAN_S: i16 = 495;
    pub const CLAN_INFORMATION: i16 = 496;
    pub const CLAN_NAME_S1: i16 = 497;
    pub const CLAN_LEADER_S1: i16 = 498;
    pub const CLAN_LEVEL_S1: i16 = 499;
    pub const EMPTY_4: i16 = 500;
    pub const EMPTY_5: i16 = 501;
    pub const YOU_HAVE_INVITED_SOMEONE_TO_YOUR_ALLIANCE: i16 = 510;
    pub const YOU_ALREADY_BELONG_TO_ANOTHER_ALLIANCE: i16 = 502;
    pub const ONLY_CLAN_LEADERS_MAY_CREATE_ALLIANCES: i16 = 504;
    pub const YOU_CANNOT_CREATE_A_NEW_ALLIANCE_WITHIN_1_DAY_OF_DISSOLUTION: i16 = 505;
    pub const INCORRECT_ALLIANCE_NAME_PLEASE_TRY_AGAIN: i16 = 506;
    pub const INCORRECT_LENGTH_FOR_AN_ALLIANCE_NAME: i16 = 507;
    pub const THAT_ALLIANCE_NAME_ALREADY_EXISTS: i16 = 508;
    pub const YOU_HAVE_ACCEPTED_THE_ALLIANCE: i16 = 517;
    pub const YOU_HAVE_WITHDRAWN_FROM_THE_ALLIANCE: i16 = 519;
    pub const YOU_HAVE_SUCCEEDED_IN_EXPELLING_THE_CLAN: i16 = 521;
    pub const THE_ALLIANCE_HAS_BEEN_DISSOLVED: i16 = 523;
    pub const THAT_PERSON_HAS_BEEN_SUCCESSFULLY_ADDED_TO_YOUR_FRIEND_LIST: i16 = 525;
    pub const S1_LEADER_S2_HAS_REQUESTED_AN_ALLIANCE: i16 = 527;
    pub const TO_CREATE_AN_ALLIANCE_YOUR_CLAN_MUST_BE_LEVEL_5_OR_HIGHER: i16 = 549;
    pub const AS_YOU_ARE_CURRENTLY_SCHEDULE_FOR_CLAN_DISSOLUTION_NO_ALLIANCE_CAN_BE_CREATED: i16 =
        550;
    pub const S1_CLAN_IS_ALREADY_A_MEMBER_OF_S2_ALLIANCE: i16 = 691;
    pub const YOU_CANNOT_DISSOLVE_AN_ALLIANCE_WHILE_AN_AFFILIATED_CLAN_IS_PARTICIPATING_IN_A_SIEGE_BATTLE: i16 = 722;
    pub const THE_OPPOSING_CLAN_IS_PARTICIPATING_IN_A_SIEGE_BATTLE: i16 = 723;
    pub const S1_CLAN_CANNOT_JOIN_THE_ALLIANCE_BECAUSE_ONE_DAY_HAS_NOT_YET_PASSED_SINCE_THEY_LEFT_ANOTHER_ALLIANCE: i16 = 761;
    pub const YOU_ARE_NOT_IN_AN_ALLIANCE: i16 = 4203;
    // Clan wars (G18 slice 4)
    pub const CLAN_WAR_STARTED_WITH_CLAN_S1: i16 = 215; // "the clan that cancels the war first will lose 500 reputation…"
    pub const YOUR_CLAN_LOST_10_000_REPUTATION_POINTS_FOR_WITHDRAWING_FROM_THE_CLAN_WAR: i16 = 260;
    pub const S1_HAS_DECLARED_A_CLAN_WAR_THE_WAR_WILL_AUTOMATICALLY_START_IF_YOU_KILL_S1_CLAN_MEMBERS_5_TIMES_WITHIN_A_WEEK: i16 = 1561;
    pub const YOU_HAVE_DECLARED_A_CLAN_WAR_WITH_S1: i16 = 1562;
    pub const A_CLAN_WAR_CAN_ONLY_BE_DECLARED_IF_THE_CLAN_IS_LEVEL_5_OR_ABOVE_AND_THE_NUMBER_OF_CLAN_MEMBERS_IS_FIFTEEN_OR_GREATER: i16 = 1564;
    pub const A_CLAN_WAR_CANNOT_BE_DECLARED_AGAINST_A_CLAN_THAT_DOES_NOT_EXIST: i16 = 1565;
    pub const A_DECLARATION_OF_CLAN_WAR_AGAINST_AN_ALLIED_CLAN_CAN_T_BE_MADE: i16 = 1569;
    pub const A_DECLARATION_OF_WAR_AGAINST_MORE_THAN_30_CLANS_CAN_T_BE_MADE_AT_THE_SAME_TIME: i16 =
        1570;
    pub const FOOL_YOU_CANNOT_DECLARE_WAR_AGAINST_YOUR_OWN_CLAN: i16 = 1610;
    pub const A_CEASE_FIRE_DURING_A_CLAN_WAR_CAN_NOT_BE_CALLED_WHILE_MEMBERS_OF_YOUR_CLAN_ARE_ENGAGED_IN_BATTLE: i16 = 1677;
    pub const YOU_HAVE_NOT_DECLARED_A_CLAN_WAR_AGAINST_THE_CLAN_S1: i16 = 1678;
    pub const A_CLAN_WAR_CAN_NOT_BE_DECLARED_AGAINST_A_CLAN_THAT_IS_BEING_DISSOLVED: i16 = 1684;
    pub const THE_CLAN_REPUTATION_IS_TOO_LOW: i16 = 1860;
    pub const YOU_DON_T_HAVE_ENOUGH_CLAN_REPUTATION_POINTS_TO_DO_THAT: i16 = 2327;
    pub const S1_CLAN_REPUTATION_HAS_BEEN_CONSUMED: i16 = 3639;
    pub const S1_FAME_HAS_BEEN_CONSUMED: i16 = 3640;
    pub const YOU_CANNOT_DECLARE_DEFEAT_AS_IT_HAS_NOT_BEEN_7_DAYS_SINCE_STARTING_A_CLAN_WAR_WITH_CLAN_S1: i16 = 3283;
    pub const THE_WAR_ENDED_BY_YOUR_DEFEAT_DECLARATION_WITH_THE_S1_CLAN: i16 = 3284;
    pub const THE_WAR_ENDED_BY_THE_S1_CLAN_S_DEFEAT_DECLARATION_YOU_HAVE_WON_THE_CLAN_WAR_OVER_THE_S1_CLAN: i16 = 3285;
    pub const YOU_CAN_T_DECLARE_A_WAR_BECAUSE_THE_21_DAY_PERIOD_HASN_T_PASSED_AFTER_A_DEFEAT_DECLARATION_WITH_THE_S1_CLAN: i16 = 3286;
    pub const BECAUSE_C1_WAS_KILLED_BY_A_CLAN_MEMBER_OF_S2_CLAN_REPUTATION_DECREASED_BY_1: i16 =
        3811;
    pub const BECAUSE_A_CLAN_MEMBER_OF_S1_WAS_KILLED_BY_C2_CLAN_REPUTATION_INCREASED_BY_1_A_CLAN_MEMBER_OF_S1_WAS_KILLED_BY_C2: i16 = 3812;
    pub const BECAUSE_CLAN_S1_DID_NOT_FIGHT_BACK_FOR_1_WEEK_THE_CLAN_WAR_WAS_CANCELLED: i16 = 3813;
    pub const A_CLAN_WAR_DECLARED_BY_CLAN_S1_WAS_CANCELLED: i16 = 3814;
    pub const A_CLAN_MEMBER_OF_S1_WAS_KILLED_BY_YOUR_CLAN_MEMBER_IF_YOUR_CLAN_KILLS_S2_MEMBERS_OF_CLAN_S1_A_CLAN_WAR_WITH_CLAN_S1_WILL_START: i16 = 3815;
    // Clan ranks + leader transfer (G18 slice 3)
    pub const S1_DOES_NOT_EXIST: i16 = 2;
    pub const THAT_PLAYER_IS_NOT_CURRENTLY_ONLINE: i16 = 161;
    pub const CLAN_MEMBER_C1_S_PRIVILEGE_LEVEL_HAS_BEEN_CHANGED_TO_S2: i16 = 1761;
    // Clan level-up + pledge skill learning (G18 slice 2)
    pub const AS_YOU_ARE_CURRENTLY_SCHEDULE_FOR_CLAN_DISSOLUTION_YOUR_CLAN_LEVEL_CANNOT_BE_INCREASED: i16 = 551;
    pub const YOU_DO_NOT_HAVE_ANY_FURTHER_SKILLS_TO_LEARN_COME_BACK_WHEN_YOU_HAVE_REACHED_LEVEL_S1: i16 = 607;
    pub const S1_ADENA_DISAPPEARED: i16 = 672;
    pub const S1_POINT_S_HAVE_BEEN_DEDUCTED_FROM_THE_CLAN_S_REPUTATION: i16 = 1787;
    pub const THE_CONDITIONS_NECESSARY_TO_INCREASE_THE_CLAN_S_LEVEL_HAVE_NOT_BEEN_MET: i16 = 1790;
    pub const THE_ATTEMPT_TO_ACQUIRE_THE_SKILL_HAS_FAILED_BECAUSE_OF_AN_INSUFFICIENT_CLAN_REPUTATION: i16 = 1852;
    // Mail / post (G30)
    pub const IT_S_A_PAYMENT_REQUEST_TRANSACTION_PLEASE_ATTACH_THE_ITEM: i16 = 2966;
    pub const THE_MAIL_LIMIT_240_HAS_BEEN_EXCEEDED_AND_THIS_CANNOT_BE_FORWARDED: i16 = 2968;
    pub const YOU_CANNOT_FORWARD_IN_A_NON_PEACE_ZONE_LOCATION: i16 = 2970;
    pub const YOU_CANNOT_FORWARD_DURING_AN_EXCHANGE: i16 = 2971;
    pub const YOU_CANNOT_SEND_MAIL_WHILE_ENCHANTING_AN_ITEM_BESTOWING_AN_ATTRIBUTE_OR_COMBINING_JEWELS: i16 = 2973;
    pub const THE_PREVIOUS_MAIL_WAS_FORWARDED_LESS_THAN_1_MIN_AGO_AND_THIS_CANNOT_BE_FORWARDED:
        i16 = 2969;
    pub const YOU_CANNOT_FORWARD_BECAUSE_THE_PRIVATE_STORE_OR_WORKSHOP_IS_IN_PROGRESS: i16 = 2972;
    pub const THE_ITEM_THAT_YOU_RE_TRYING_TO_SEND_CANNOT_BE_FORWARDED_BECAUSE_IT_ISN_T_PROPER: i16 =
        2974;
    pub const YOU_CANNOT_FORWARD_BECAUSE_YOU_DON_T_HAVE_ENOUGH_ADENA: i16 = 2975;
    pub const YOU_CANNOT_RECEIVE_IN_A_NON_PEACE_ZONE_LOCATION: i16 = 2976;
    pub const YOU_CANNOT_RECEIVE_DURING_AN_EXCHANGE: i16 = 2977;
    pub const YOU_CANNOT_RECEIVE_BECAUSE_THE_PRIVATE_STORE_OR_WORKSHOP_IS_IN_PROGRESS: i16 = 2978;
    pub const YOU_FAILED_AT_SENDING_THE_PACKAGE_BECAUSE_YOU_ARE_TOO_FAR_FROM_THE_WAREHOUSE: i16 =
        763;
    pub const ITEMS_LEFT_AT_THE_CLAN_HALL_WAREHOUSE_CAN_ONLY_BE_RETRIEVED_BY_THE_CLAN_LEADER_DO_YOU_WANT_TO_CONTINUE: i16 = 1039;
    pub const YOU_CANNOT_RECEIVE_MAIL_WHILE_ENCHANTING_AN_ITEM_BESTOWING_AN_ATTRIBUTE_OR_COMBINING_JEWELS: i16 = 2979;
    pub const YOU_CANNOT_RECEIVE_BECAUSE_YOU_DON_T_HAVE_ENOUGH_ADENA: i16 = 2980;
    pub const YOU_CANNOT_CANCEL_DURING_AN_ITEM_ENHANCEMENT_OR_ATTRIBUTE_ENHANCEMENT: i16 = 2985;
    pub const YOU_COULD_NOT_RECEIVE_BECAUSE_YOUR_INVENTORY_IS_FULL: i16 = 2981;
    pub const YOU_CANNOT_CANCEL_IN_A_NON_PEACE_ZONE_LOCATION: i16 = 2982;
    pub const YOU_CANNOT_CANCEL_DURING_AN_EXCHANGE: i16 = 2983;
    pub const YOU_CANNOT_CANCEL_BECAUSE_THE_PRIVATE_STORE_OR_WORKSHOP_IS_IN_PROGRESS: i16 = 2984;
    pub const YOU_COULD_NOT_CANCEL_RECEIPT_BECAUSE_YOUR_INVENTORY_IS_FULL: i16 = 2988;
    pub const WHEN_THE_RECIPIENT_DOESN_T_EXIST_OR_THE_CHARACTER_HAS_BEEN_DELETED_SENDING_MAIL_IS_NOT_POSSIBLE: i16 = 3002;
    pub const MAIL_SUCCESSFULLY_SENT: i16 = 3009;
    pub const MAIL_SUCCESSFULLY_RETURNED: i16 = 3010;
    pub const MAIL_SUCCESSFULLY_CANCELLED: i16 = 3011;
    pub const MAIL_SUCCESSFULLY_RECEIVED: i16 = 3012;
    pub const ITEM_SELECTION_IS_POSSIBLE_UP_TO_8: i16 = 3016;
    pub const YOU_CANNOT_SEND_A_MAIL_TO_YOURSELF: i16 = 3019;
    pub const WHEN_NOT_ENTERING_THE_AMOUNT_FOR_THE_PAYMENT_REQUEST_YOU_CANNOT_SEND_ANY_MAIL: i16 =
        3020;
    pub const S2_HAS_MADE_A_PAYMENT_OF_S1_ADENA_PER_YOUR_PAYMENT_REQUEST_MAIL: i16 = 3025;
    pub const S1_RETURNED_THE_MAIL: i16 = 3029;
    pub const YOU_CANNOT_CANCEL_SENT_MAIL_SINCE_THE_RECIPIENT_RECEIVED_IT: i16 = 3030;
    // Seven Signs, Seal of the Emperor (196).
    pub const BY_USING_THE_SKILL_OF_EINHASAD_S_HOLY_SWORD_DEFEAT_THE_EVIL_LILIMS: i16 = 3031;
    pub const BY_USING_THE_INVISIBLE_SKILL_SNEAK_INTO_THE_DAWN_S_DOCUMENT_STORAGE: i16 = 3033;
    pub const MALE_GUARDS_CAN_DETECT_THE_CONCEALMENT_BUT_THE_FEMALE_GUARDS_CANNOT: i16 = 3037;
    pub const FEMALE_GUARDS_NOTICE_THE_DISGUISES_FROM_FAR_AWAY_BETTER_THAN_THE_MALE_GUARDS_DO_SO_BEWARE:
        i16 = 3038;
    pub const THE_SEALING_DEVICE_GLITTERS_AND_MOVES_ACTIVATION_COMPLETE_NORMALLY: i16 = 3060;
    pub const BY_USING_THE_HOLY_WATER_OF_EINHASAD_OPEN_THE_DOOR_POSSESSED_BY_THE_CURSE_OF_FLAMES:
        i16 = 3039;
    pub const BY_USING_THE_COURT_WIZARD_S_MAGIC_STAFF_OPEN_THE_DOOR_ON_WHICH_THE_MAGICIAN_S_BARRIER_IS_PLACED:
        i16 = 3040;
    pub const YOU_CANNOT_RECEIVE_OR_SEND_MAIL_WITH_ATTACHED_ITEMS_IN_NON_PEACE_ZONE_REGIONS: i16 =
        3066;
    pub const S1_CANCELED_THE_SENT_MAIL: i16 = 3067;
    pub const THE_MAIL_WAS_RETURNED_DUE_TO_THE_EXCEEDED_WAITING_TIME: i16 = 3068;
    pub const S1_ACQUIRED_THE_ATTACHED_ITEM_TO_YOUR_MAIL: i16 = 3072;
    pub const YOU_HAVE_ACQUIRED_S2_S1: i16 = 3073;
    pub const THE_ALLOWED_LENGTH_FOR_RECIPIENT_EXCEEDED: i16 = 3074;
    pub const THE_ALLOWED_LENGTH_FOR_A_TITLE_EXCEEDED: i16 = 3075;
    pub const YOUR_MESSAGE_TO_C1_DID_NOT_REACH_ITS_RECIPIENT_YOU_CANNOT_SEND_MAIL_TO_THE_GM_STAFF: i16 = 1370;

    // Party matching rooms (G30)
    pub const YOU_HAVE_CREATED_A_PARTY_ROOM: i16 = 1388;
    pub const YOU_HAVE_EXITED_THE_PARTY_ROOM: i16 = 1391;
    pub const C1_HAS_LEFT_THE_PARTY_ROOM: i16 = 1392;
    pub const YOU_HAVE_BEEN_OUSTED_FROM_THE_PARTY_ROOM: i16 = 1393;
    pub const C1_HAS_BEEN_KICKED_FROM_THE_PARTY_ROOM: i16 = 1394;
    pub const THE_PARTY_ROOM_HAS_BEEN_DISBANDED: i16 = 1395;
    pub const THE_LIST_OF_PARTY_ROOMS_CAN_ONLY_BE_VIEWED_BY_A_PERSON_WHO_IS_NOT_PART_OF_A_PARTY:
        i16 = 1396;
    pub const THE_LEADER_OF_THE_PARTY_ROOM_HAS_CHANGED: i16 = 1397;
    pub const YOU_DO_NOT_MEET_THE_REQUIREMENTS_TO_ENTER_THAT_PARTY_ROOM: i16 = 1413;
    pub const YOU_CANNOT_DISMISS_A_PARTY_MEMBER_BY_FORCE: i16 = 1699;
    pub const THE_RECIPIENT_OF_YOUR_INVITATION_DID_NOT_ACCEPT_THE_PARTY_MATCHING_INVITATION: i16 =
        1728;
    pub const C1_HAS_ENTERED_THE_PARTY_ROOM: i16 = 1900;

    // Command channels / MPCC
    pub const YOUR_TARGET_CANNOT_BE_FOUND: i16 = 50;
    pub const YOU_CANNOT_USE_THIS_ON_YOURSELF: i16 = 51;
    // Loot protection (pickup refusals)
    pub const YOU_HAVE_FAILED_TO_PICK_UP_S1_ADENA: i16 = 55;
    pub const YOU_HAVE_FAILED_TO_PICK_UP_S1: i16 = 56;
    pub const YOU_HAVE_FAILED_TO_PICK_UP_S2_S1_S: i16 = 57;
    // `Player.doPickupItem`'s weapon/armor announcement
    pub const ATTENTION_C1_HAS_PICKED_UP_S2: i16 = 1533;
    pub const ATTENTION_C1_HAS_PICKED_UP_S2_S3: i16 = 1534;
    pub const C1_IS_INVITING_YOU_TO_A_COMMAND_CHANNEL_DO_YOU_ACCEPT: i16 = 1529;
    pub const COMMAND_CHANNELS_CAN_ONLY_BE_FORMED_BY_A_PARTY_LEADER_WHO_IS_ALSO_THE_LEADER_OF_A_LEVEL_5_CLAN: i16 = 1574;
    pub const THE_COMMAND_CHANNEL_HAS_BEEN_FORMED: i16 = 1580;
    pub const THE_COMMAND_CHANNEL_HAS_BEEN_DISBANDED: i16 = 1581;
    pub const YOU_HAVE_JOINED_THE_COMMAND_CHANNEL: i16 = 1582;
    pub const YOU_HAVE_QUIT_THE_COMMAND_CHANNEL: i16 = 1586;
    pub const C1_S_PARTY_HAS_LEFT_THE_COMMAND_CHANNEL: i16 = 1587;
    pub const YOU_WERE_DISMISSED_FROM_THE_COMMAND_CHANNEL: i16 = 1583;
    pub const C1_S_PARTY_HAS_BEEN_DISMISSED_FROM_THE_COMMAND_CHANNEL: i16 = 1584;
    pub const COMMAND_CHANNEL_AUTHORITY_HAS_BEEN_TRANSFERRED_TO_C1: i16 = 1589;
    pub const YOU_DO_NOT_HAVE_AUTHORITY_TO_INVITE_SOMEONE_TO_THE_COMMAND_CHANNEL: i16 = 1593;
    pub const C1_S_PARTY_IS_ALREADY_A_MEMBER_OF_THE_COMMAND_CHANNEL: i16 = 1594;
    // MPCC matching rooms
    pub const THE_COMMAND_CHANNEL_MATCHING_ROOM_WAS_CANCELLED: i16 = 2994;
    pub const YOU_CANNOT_ENTER_THE_COMMAND_CHANNEL_MATCHING_ROOM_BECAUSE_YOU_DO_NOT_MEET_THE_REQUIREMENTS: i16 = 2996;
    pub const YOU_EXITED_FROM_THE_COMMAND_CHANNEL_MATCHING_ROOM: i16 = 2997;
    pub const YOU_WERE_EXPELLED_FROM_THE_COMMAND_CHANNEL_MATCHING_ROOM: i16 = 2998;
    pub const THE_COMMAND_CHANNEL_AFFILIATED_PARTY_S_PARTY_MEMBER_CANNOT_USE_THE_MATCHING_SCREEN:
        i16 = 2999;
    pub const THE_COMMAND_CHANNEL_MATCHING_ROOM_WAS_CREATED: i16 = 3000;
    pub const THE_COMMAND_CHANNEL_MATCHING_ROOM_INFORMATION_WAS_EDITED: i16 = 3001;
    pub const C1_ENTERED_THE_COMMAND_CHANNEL_MATCHING_ROOM: i16 = 3003;

    // Party (G10)
    pub const C1_HAS_BEEN_INVITED_TO_THE_PARTY: i16 = 105;
    pub const YOU_HAVE_JOINED_S1_S_PARTY: i16 = 106;
    pub const C1_HAS_JOINED_THE_PARTY: i16 = 107;
    pub const C1_HAS_LEFT_THE_PARTY: i16 = 108;
    pub const YOU_HAVE_INVITED_THE_WRONG_TARGET: i16 = 152;
    pub const C1_IS_ON_ANOTHER_TASK_PLEASE_TRY_AGAIN_LATER: i16 = 153;
    pub const ONLY_THE_LEADER_CAN_GIVE_OUT_INVITATIONS: i16 = 154;
    pub const THE_PARTY_IS_FULL: i16 = 155;
    pub const C1_IS_A_MEMBER_OF_ANOTHER_PARTY_AND_CANNOT_BE_INVITED: i16 = 160;
    pub const WAITING_FOR_ANOTHER_REPLY: i16 = 164;
    pub const YOU_MUST_FIRST_SELECT_A_USER_TO_INVITE_TO_YOUR_PARTY: i16 = 185;
    pub const YOU_HAVE_WITHDRAWN_FROM_THE_PARTY: i16 = 200;
    pub const C1_WAS_EXPELLED_FROM_THE_PARTY: i16 = 201;
    pub const YOU_HAVE_BEEN_EXPELLED_FROM_THE_PARTY: i16 = 202;
    pub const THE_PARTY_HAS_DISPERSED: i16 = 203;
    pub const INCORRECT_NAME_PLEASE_TRY_AGAIN: i16 = 204;
    pub const C1_HAS_OBTAINED_S3_S2: i16 = 299;
    pub const C1_HAS_OBTAINED_S2: i16 = 300;
    pub const THE_PLAYER_DECLINED_TO_JOIN_YOUR_PARTY: i16 = 305;
    pub const C1_HAS_BECOME_THE_PARTY_LEADER: i16 = 1384;
    pub const SLOW_DOWN_YOU_ARE_ALREADY_THE_PARTY_LEADER: i16 = 1401;
    pub const YOU_MAY_ONLY_TRANSFER_PARTY_LEADERSHIP_TO_ANOTHER_MEMBER_OF_THE_PARTY: i16 = 1402;
    pub const REQUESTING_APPROVAL_FOR_CHANGING_PARTY_LOOT_TO_S1: i16 = 3135;
    pub const PARTY_LOOT_CHANGE_WAS_CANCELLED: i16 = 3137;
    pub const PARTY_LOOT_WAS_CHANGED_TO_S1: i16 = 3138;
    pub const C1_IS_SET_TO_REFUSE_PARTY_REQUESTS_AND_CANNOT_RECEIVE_A_PARTY_REQUEST: i16 = 3168;
    // Friends (G10)
    pub const S1_HAS_BEEN_ADDED_TO_YOUR_FRIENDS_LIST: i16 = 132;
    pub const YOU_CANNOT_ADD_YOURSELF_TO_YOUR_OWN_FRIEND_LIST: i16 = 165;
    pub const C1_IS_ALREADY_ON_YOUR_FRIEND_LIST: i16 = 167;
    pub const THE_USER_WHO_REQUESTED_TO_BECOME_FRIENDS_IS_NOT_FOUND_IN_THE_GAME: i16 = 170;
    pub const C1_IS_NOT_ON_YOUR_FRIEND_LIST: i16 = 171;
    pub const S1_HAS_JOINED_AS_A_FRIEND: i16 = 479;
    pub const S1_HAS_BEEN_DELETED_FROM_YOUR_FRIENDS_LIST: i16 = 481;
    pub const THIS_PLAYER_IS_ALREADY_REGISTERED_ON_YOUR_FRIENDS_LIST: i16 = 484;
    pub const FRIENDS_LIST: i16 = 487;
    pub const S1_CURRENTLY_ONLINE: i16 = 488;
    pub const S1_CURRENTLY_OFFLINE: i16 = 489;
    pub const YOUR_FRIEND_S1_JUST_LOGGED_IN: i16 = 503;
    pub const YOU_HAVE_FAILED_TO_ADD_A_FRIEND_TO_YOUR_FRIENDS_LIST: i16 = 526;
    pub const YOU_VE_REQUESTED_C1_TO_BE_ON_YOUR_FRIENDS_LIST: i16 = 2911;
    // Chat (G10)
    pub const THAT_PLAYER_IS_NOT_ONLINE: i16 = 145;
    pub const WHEN_A_USER_S_KEYBOARD_INPUT_EXCEEDS_A_CERTAIN_CUMULATIVE_SCORE_A_CHAT_BAN_WILL_BE_APPLIED_THIS_IS_DONE_TO_DISCOURAGE_SPAMMING_PLEASE_AVOID_POSTING_THE_SAME_MESSAGE_MULTIPLE_TIMES_DURING_A_SHORT_PERIOD: i16 = 1078;
    /// `Say2`'s olympiad gate — every channel, no GM exemption.
    pub const YOU_CANNOT_CHAT_WHILE_PARTICIPATING_IN_THE_OLYMPIAD: i16 = 4172;
    // World chat (`handlers/chathandlers/ChatWorld`). The quota line's text
    // names 18:30 while this server resets at 06:30 UTC — that string is the
    // client's, not a claim the port makes; see `game_loop::social::chat::channels::world_chat`.
    pub const YOU_HAVE_SPENT_YOUR_WORLD_CHAT_QUOTA_FOR_THE_DAY_THE_WORLD_CHAT_QUOTA_RESETS_AT_7AM_EVERYDAY: i16 = 4239;
    pub const YOU_CAN_USE_WORLD_CHAT_FROM_LV_S1: i16 = 4240;
    pub const YOU_HAVE_S1_SEC_UNTIL_YOU_ARE_ABLE_TO_USE_WORLD_CHAT: i16 = 4241;
    /// `ChatHeroVoice`'s refusal to a non-hero speaker.
    pub const ONLY_HEROES_CAN_ENTER_THE_HERO_CHANNEL: i16 = 4204;
    // Block list (`RequestBlock` / `BlockList`). The friends-list, incorrect-
    // target and message-refusal/acceptance lines this flow also sends are
    // already declared above, with the friend and GM-silence features.
    pub const YOU_HAVE_FAILED_TO_REGISTER_THE_USER_TO_YOUR_IGNORE_LIST: i16 = 615;
    pub const S1_HAS_BEEN_ADDED_TO_YOUR_IGNORE_LIST: i16 = 617;
    pub const S1_HAS_BEEN_REMOVED_FROM_YOUR_IGNORE_LIST: i16 = 618;
    pub const C1_HAS_PLACED_YOU_ON_HIS_HER_IGNORE_LIST: i16 = 619;
    pub const YOU_MAY_NOT_IMPOSE_A_BLOCK_ON_A_GM: i16 = 827;
    pub const YOU_HAVE_BLOCKED_C1: i16 = 2057;
    pub const C1_HAS_BLOCKED_YOU_YOU_CANNOT_SEND_MAIL_TO_C1: i16 = 1228;
    // Punishment / moderation (G31)
    pub const CHATTING_IS_CURRENTLY_PROHIBITED: i16 = 147;
    pub const CHATTING_IS_CURRENTLY_PROHIBITED_IF_YOU_TRY_TO_CHAT_BEFORE_THE_PROHIBITION_IS_REMOVED_THE_PROHIBITION_TIME_WILL_INCREASE_EVEN_FURTHER_CHATTING_BAN_TIME_REMAINING_S1_SEC: i16 = 966;
    pub const YOU_ARE_CURRENTLY_NOT_IN_A_PETITION_CHAT: i16 = 745;
    // Petitions (G31)
    pub const THE_GAME_CLIENT_ENCOUNTERED_AN_ERROR_AND_WAS_UNABLE_TO_CONNECT_TO_THE_PETITION_SERVER: i16 = 381;
    pub const THIS_ENDS_THE_GM_PETITION_CONSULTATION_NPLEASE_GIVE_US_FEEDBACK_ON_THE_PETITION_SERVICE: i16 = 387;
    pub const NOT_UNDER_PETITION_CONSULTATION: i16 = 388;
    pub const YOUR_PETITION_APPLICATION_HAS_BEEN_ACCEPTED_NRECEIPT_NO_IS_S1: i16 = 389;
    pub const YOU_MAY_ONLY_SUBMIT_ONE_PETITION_ACTIVE_AT_A_TIME: i16 = 390;
    pub const RECEIPT_NO_S1_PETITION_CANCELLED: i16 = 391;
    pub const FAILED_TO_CANCEL_PETITION_PLEASE_TRY_AGAIN_LATER: i16 = 393;
    pub const STARTING_PETITION_CONSULTATION_WITH_C1: i16 = 394;
    pub const PETITION_CONSULTATION_WITH_C1_HAS_ENDED: i16 = 395;
    pub const PETITION_APPLICATION_ACCEPTED: i16 = 406;
    pub const YOUR_PETITION_IS_BEING_PROCESSED: i16 = 407;
    pub const THERE_ARE_S1_PETITIONS_CURRENTLY_ON_THE_WAITING_LIST: i16 = 601;
    pub const THE_PETITION_SERVICE_IS_CURRENTLY_UNAVAILABLE_PLEASE_SEND_A_SUPPORT_TICKET_BY_VISITING_HTTPS_SUPPORT_4GAME_COM: i16 = 602;
    pub const THERE_ARE_NO_GMS_CURRENTLY_VISIBLE_IN_THE_PUBLIC_LIST_AS_THEY_MAY_BE_PERFORMING_OTHER_FUNCTIONS_AT_THE_MOMENT: i16 = 702;
    pub const THE_PETITION_CAN_CONTAIN_UP_TO_800_CHARACTERS: i16 = 971;
    /// `======<GM List>======` — the header `RequestGmList` prints above the
    /// names.
    pub const GM_LIST: i16 = 703;
    /// `GM : $c1` — one line per listed GM. Java fills it with `addString`,
    /// so the parameter is plain text despite the `$c1` spelling.
    pub const GM_C1: i16 = 704;
    pub const YOU_HAVE_SUBMITTED_S1_PETITION_S_NYOU_MAY_SUBMIT_S2_MORE_PETITION_S_TODAY: i16 = 730;
    pub const WE_HAVE_RECEIVED_S1_PETITIONS_FROM_YOU_TODAY_AND_THAT_IS_THE_MAXIMUM_THAT_YOU_CAN_SUBMIT_IN_ONE_DAY_YOU_CANNOT_SUBMIT_ANY_MORE_PETITIONS: i16 = 733;
    pub const THE_PETITION_WAS_CANCELED_YOU_MAY_SUBMIT_S1_MORE_PETITION_S_TODAY: i16 = 736;
    pub const YOU_HAVE_NOT_SUBMITTED_A_PETITION: i16 = 738;
    pub const C1_HAS_BEEN_REPORTED_AS_AN_ILLEGAL_PROGRAM_USER_AND_CANNOT_JOIN_A_PARTY: i16 = 2482;
    pub const YOU_HAVE_BEEN_REPORTED_AS_AN_ILLEGAL_PROGRAM_USER_SO_PARTICIPATING_IN_A_PARTY_IS_NOT_ALLOWED:
        i16 = 2484;
    pub const YOU_HAVE_BEEN_REPORTED_AS_AN_ILLEGAL_PROGRAM_USER_SO_CHATTING_IS_NOT_ALLOWED: i16 =
        2483;
    /// `RequestActionUse`'s bot-penalty refusal — the action bar is blocked
    /// while a `BOT_PENALTY` buff names that action.
    pub const YOU_HAVE_BEEN_REPORTED_AS_AN_ILLEGAL_PROGRAM_USER_SO_YOUR_ACTIONS_HAVE_BEEN_RESTRICTED:
        i16 = 2485;
    // Bot reporting (`BotReportTable.reportBot`).
    pub const YOU_CANNOT_REPORT_A_CHARACTER_IN_THIS_AREA: i16 = 2377;
    pub const YOU_CANNOT_REPORT_WHEN_A_CLAN_WAR_HAS_BEEN_DECLARED: i16 = 2378;
    pub const YOU_CANNOT_REPORT_A_CHARACTER_WHO_HAS_NOT_ACQUIRED_ANY_XP_AFTER_CONNECTING: i16 =
        2379;
    pub const YOU_CANNOT_REPORT_THIS_PERSON_AGAIN_AT_THIS_TIME: i16 = 2380;
    /// `$c1 was reported as a BOT.`
    pub const C1_WAS_REPORTED_AS_A_BOT: i16 = 2371;
    /// `You have used a report point on $c1. You have $s2 points remaining…`
    pub const YOU_HAVE_USED_A_REPORT_POINT_ON_C1_YOU_HAVE_S2_POINTS_REMAINING_ON_THIS_ACCOUNT: i16 =
        2468;
    /// `You have used all available points. Points are reset everyday at noon.`
    pub const YOU_SPENT_ALL_AVAILABLE_POINTS_THEY_WILL_BECOME_AVAILABLE_WHEN_THEY_ARE_RESET_AT_06_30_AM_EVERY_DAY: i16 = 2469;
    /// The olympiad / peace-zone / clan-war catch-all refusal.
    pub const THIS_CHARACTER_CANNOT_MAKE_A_REPORT_YOU_CANNOT_MAKE_A_REPORT_WHILE_LOCATED_INSIDE_A_PEACE_ZONE_OR_A_BATTLEGROUND_WHILE_YOU_ARE_AN_OPPOSING_CLAN_MEMBER_DURING_A_CLAN_WAR_OR_WHILE_PARTICIPATING_IN_THE_OLYMPIAD: i16 = 2470;
    /// `…already been reported by either your clan or from your current IP.`
    pub const THIS_CHARACTER_CANNOT_MAKE_A_REPORT_THE_TARGET_HAS_ALREADY_BEEN_REPORTED_BY_EITHER_YOUR_CLAN_OR_ALLIANCE_OR_HAS_ALREADY_BEEN_REPORTED_FROM_YOUR_CURRENT_IP: i16 = 2471;
    /// `You can make another report in $s1 minute(s). You have $s2 point(s)…`
    pub const YOU_CAN_MAKE_ANOTHER_REPORT_IN_S1_MIN_YOU_HAVE_S2_POINT_S_REMAINING_ON_THIS_ACCOUNT: i16 = 2774;
    /// `You have been reported as an illegal program user and cannot report…`
    pub const YOU_HAVE_BEEN_REPORTED_AS_AN_ILLEGAL_PROGRAM_USER_AND_CANNOT_REPORT_OTHER_USERS: i16 =
        2748;
    pub const YOU_ARE_NOT_IN_A_PARTY: i16 = 4201;
    pub const YOU_ARE_NOT_IN_A_CLAN: i16 = 4202;
    // Boats (G24.5)
    pub const YOU_DO_NOT_POSSESS_THE_CORRECT_TICKET_TO_BOARD_THE_BOAT: i16 = 402;
    // RequestMoveToLocationInVehicle's refusals.
    pub const YOU_SHOULD_RELEASE_YOUR_PET_OR_SERVITOR_SO_THAT_IT_DOES_NOT_FALL_OFF_OF_THE_BOAT_AND_DROWN: i16 = 1523;
    pub const YOU_CANNOT_POLYMORPH_WHILE_RIDING_A_BOAT: i16 = 2182;
    // Olympiad (G25)
    pub const C1_DOES_NOT_MEET_THE_PARTICIPATION_REQUIREMENTS_ONLY_NOBLESSE_EXALTED_CHARACTERS_CAN_PARTICIPATE_IN_THE_OLYMPIAD: i16 = 1501;
    pub const THE_OLYMPIAD_GAMES_ARE_NOT_CURRENTLY_IN_PROGRESS: i16 = 1651;
    pub const PARTICIPATION_REQUESTS_ARE_NO_LONGER_BEING_ACCEPTED: i16 = 1803;
    pub const THE_MAXIMUM_MATCHES_YOU_CAN_PARTICIPATE_IN_1_WEEK_IS_30: i16 = 3224;
    pub const YOU_HAVE_BEEN_REGISTERED_FOR_THE_OLYMPIAD_WAITING_LIST_FOR_A_CLASS_BATTLE: i16 = 1503;
    pub const YOU_ARE_CURRENTLY_REGISTERED_FOR_A_1V1_CLASS_IRRELEVANT_MATCH: i16 = 1504;
    pub const YOU_HAVE_BEEN_REMOVED_FROM_THE_OLYMPIAD_WAITING_LIST: i16 = 1505;
    pub const YOU_ARE_NOT_CURRENTLY_REGISTERED_FOR_THE_OLYMPIAD: i16 = 1506;
    pub const THE_NEW_SUBCLASS_HAS_BEEN_ADDED: i16 = 1269;
    pub const CANNOT_USE_THIS_FUNCTION_WHILE_CASTING_A_SKILL: i16 = 4690;
    pub const YOU_CANNOT_USE_THE_SKILL_ENHANCING_FUNCTION_IN_THIS_STATE_YOU_CAN_ENHANCE_SKILLS_WHEN_NOT_IN_BATTLE_AND_CANNOT_USE_THE_FUNCTION_WHILE_TRANSFORMED_IN_BATTLE_ON_A_MOUNT_OR_WHILE_THE_SKILL_IS_ON_COOLDOWN: i16 = 3028;
    pub const YOU_MUST_LEARN_THE_ONYX_BEAST_SKILL_BEFORE_YOU_CAN_LEARN_FURTHER_SKILLS: i16 = 2211;
    pub const THIS_SKILL_CANNOT_BE_LEARNED_WHILE_IN_THE_SUBCLASS_STATE_PLEASE_TRY_AGAIN_AFTER_CHANGING_TO_THE_MAIN_CLASS: i16 = 2273;
    pub const THERE_ARE_NO_OTHER_SKILLS_TO_LEARN: i16 = 750;
    pub const REACH_LEVEL_85_TO_USE_THE_ABILITY: i16 = 4195;
    pub const YOU_CANNOT_USE_OR_RESET_ABILITY_POINTS_WHILE_PARTICIPATING_IN_THE_OLYMPIAD_OR_CEREMONY_OF_CHAOS: i16 = 4296;
    pub const YOU_DO_NOT_HAVE_ENOUGH_SP_FOR_THIS: i16 = 93;
    pub const YOU_HAVE_EARNED_S1_2: i16 = 277;
    pub const YOU_CANNOT_RESET_THE_SKILL_LINK_BECAUSE_THERE_IS_NOT_ENOUGH_ADENA: i16 = 3080;
    pub const YOU_HAVE_NOT_COMPLETED_THE_NECESSARY_QUEST_FOR_SKILL_ACQUISITION: i16 = 2212;
    pub const THERE_ARE_NO_OTHER_SKILLS_TO_LEARN_PLEASE_COME_BACK_AFTER_S1ND_CLASS_CHANGE: i16 =
        2225;
    pub const YOU_HAVE_SUCCESSFULLY_SWITCHED_S1_TO_S2: i16 = 1270;
    pub const SUBCLASS_S1_HAS_BEEN_UPGRADED_TO_DUEL_CLASS_S2_CONGRATULATIONS: i16 = 3279;
    pub const C1_IS_ALREADY_REGISTERED_ON_THE_CLASS_MATCH_WAITING_LIST: i16 = 1689;
    pub const C1_IS_ALREADY_REGISTERED_ON_THE_WAITING_LIST_FOR_THE_ALL_CLASS_BATTLE: i16 = 1690;
    pub const YOU_WILL_BE_MOVED_TO_THE_OLYMPIAD_STADIUM_IN_S1_SEC: i16 = 1492;
    pub const YOUR_OPPONENT_MADE_HASTE_WITH_THEIR_TAIL_BETWEEN_THEIR_LEGS_THE_MATCH_HAS_BEEN_CANCELLED: i16 = 1493;
    pub const YOUR_OPPONENT_DOES_NOT_MEET_THE_REQUIREMENTS_TO_DO_BATTLE_THE_MATCH_HAS_BEEN_CANCELLED: i16 = 1494;
    pub const THE_MATCH_WILL_START_IN_S1_SEC: i16 = 1495;
    pub const THE_MATCH_HAS_STARTED_FIGHT: i16 = 1496;
    pub const CONGRATULATIONS_C1_YOU_WIN_THE_MATCH: i16 = 1497;
    pub const THERE_IS_NO_VICTOR_THE_MATCH_ENDS_IN_A_TIE: i16 = 1498;
    pub const YOU_WILL_BE_MOVED_BACK_TO_TOWN_IN_S1_SEC: i16 = 1499;
    pub const YOU_CANNOT_USE_THAT_SKILL_IN_A_OLYMPIAD_MATCH: i16 = 1509;
    pub const ROUND_S1_OF_THE_OLYMPIAD_GAMES_HAS_STARTED: i16 = 1639;
    /// "Sharpen your swords, tighten the stitching in your armor, and make
    /// haste to a Olympiad Manager!"
    pub const SHARPEN_YOUR_SWORDS_TIGHTEN_THE_STITCHING_IN_YOUR_ARMOR_AND_MAKE_HASTE_TO_A_OLYMPIAD_MANAGER_BATTLES_IN_THE_OLYMPIAD_GAMES_ARE_NOW_TAKING_PLACE: i16 = 1641;
    /// "Much carnage has been left for the cleanup crew of the Olympiad
    /// Stadium."
    pub const MUCH_CARNAGE_HAS_BEEN_LEFT_FOR_THE_CLEANUP_CREW_OF_THE_OLYMPIAD_STADIUM_BATTLES_IN_THE_OLYMPIAD_GAMES_ARE_NOW_OVER: i16 = 1642;
    pub const C1_HAS_EARNED_S2_POINTS_IN_THE_OLYMPIAD_GAMES: i16 = 1657;
    pub const C1_HAS_LOST_S2_POINTS_IN_THE_OLYMPIAD_GAMES: i16 = 1658;
    pub const C1_DOES_NOT_MEET_THE_PARTICIPATION_REQUIREMENTS_AS_THE_INVENTORY_WEIGHT_SLOT_IS_FILLED_BEYOND_80: i16 = 1691;
    pub const C1_DOES_NOT_MEET_THE_PARTICIPATION_REQUIREMENTS_YOU_CANNOT_PARTICIPATE_IN_THE_OLYMPIAD_BECAUSE_YOU_HAVE_CHANGED_YOUR_CLASS_TO_SUBCLASS: i16 = 1692;
    pub const YOU_MAY_NOT_OBSERVE_A_OLYMPIAD_GAMES_MATCH_WHILE_YOU_ARE_ON_THE_WAITING_LIST: i16 =
        1693;
    pub const THE_GAMES_MAY_BE_DELAYED_DUE_TO_AN_INSUFFICIENT_NUMBER_OF_PLAYERS_WAITING: i16 = 1713;
    pub const C1_IS_CURRENTLY_DEAD_AND_CANNOT_PARTICIPATE_IN_THE_OLYMPIAD: i16 = 1858;
    pub const THE_GAME_WILL_END_IN_S1_SEC: i16 = 1878;
    pub const THE_OLYMPIAD_REGISTRATION_PERIOD_HAS_ENDED: i16 = 1919;
    pub const ROUND_S1_OF_THE_OLYMPIAD_GAMES_HAS_NOW_ENDED: i16 = 1640;
    pub const UNABLE_TO_PROCESS_THIS_REQUEST_UNTIL_YOUR_INVENTORY_S_WEIGHT_AND_SLOT_COUNT_ARE_LESS_THAN_80_PERCENT_OF_CAPACITY: i16 = 1118;
    // Soulshots / spiritshots
    pub const THE_SOULSHOT_YOU_ARE_ATTEMPTING_TO_USE_DOES_NOT_MATCH_THE_GRADE_OF_YOUR_EQUIPPED_WEAPON: i16 = 337;
    pub const YOU_DO_NOT_HAVE_ENOUGH_SOULSHOTS_FOR_THAT: i16 = 338;
    pub const CANNOT_USE_SOULSHOTS: i16 = 339;
    pub const YOUR_SOULSHOTS_ARE_ENABLED: i16 = 342;
    pub const YOUR_SPIRITSHOT_DOES_NOT_MATCH_THE_WEAPON_S_GRADE: i16 = 530;
    pub const YOU_DO_NOT_HAVE_ENOUGH_SPIRITSHOT_FOR_THAT: i16 = 531;
    pub const YOU_MAY_NOT_USE_SPIRITSHOTS: i16 = 532;
    pub const YOUR_SPIRITSHOT_HAS_BEEN_ENABLED: i16 = 533;
    pub const THE_AUTOMATIC_USE_OF_S1_HAS_BEEN_ACTIVATED: i16 = 1433;
    pub const S1_HAS_BEEN_ACTIVATED: i16 = 2012;
    /// "You do not have a servitor and therefore cannot use the
    /// automatic-use function."
    pub const YOU_DO_NOT_HAVE_A_SERVITOR_OR_PET_AND_THEREFORE_CANNOT_USE_THE_AUTOMATIC_USE_FUNCTION: i16 = 1676;
    /// "You don't have enough soulshots needed for a servitor."
    pub const YOU_DON_T_HAVE_ENOUGH_SOULSHOTS_NEEDED_FOR_A_PET_SERVITOR: i16 = 1701;
    pub const YOU_DON_T_HAVE_ENOUGH_SPIRITSHOTS_NEEDED_FOR_A_PET_SERVITOR: i16 = 1700;
    pub const PETS_AND_SERVITORS_ARE_NOT_AVAILABLE_AT_THIS_TIME: i16 = 574;
    pub const SOULSHOTS_AND_SPIRITSHOTS_ARE_NOT_AVAILABLE_FOR_A_DEAD_PET_OR_SERVITOR_SAD_ISN_T_IT: i16 = 1598;
    pub const THAT_IS_THE_WRONG_GRADE_OF_SOULSHOT_FOR_THAT_FISHING_POLE: i16 = 1479;
    pub const THE_AUTOMATIC_USE_OF_S1_HAS_BEEN_DEACTIVATED: i16 = 1434;
    pub const DUE_TO_INSUFFICIENT_S1_THE_AUTOMATIC_USE_FUNCTION_HAS_BEEN_DEACTIVATED: i16 = 1435;
    pub const DUE_TO_INSUFFICIENT_S1_THE_AUTOMATIC_USE_FUNCTION_CANNOT_BE_ACTIVATED: i16 = 1436;
    // Shadow Sense (294) — `NightStatModify.onDayNightChange`
    pub const IT_IS_NOW_MIDNIGHT_AND_THE_EFFECT_OF_S1_CAN_BE_FELT: i16 = 1131;
    pub const IT_IS_DAWN_AND_THE_EFFECT_OF_S1_WILL_NOW_DISAPPEAR: i16 = 1132;
    // Betray (1380) — `Summon.isBetrayed()`
    pub const YOUR_PET_SERVITOR_IS_UNRESPONSIVE_AND_WILL_NOT_OBEY_ANY_ORDERS: i16 = 1864;
    // Chant of Gate / Summon Friend (`CallPc.checkSummonTargetStatus`)
    pub const C1_IS_ENGAGED_IN_COMBAT_AND_CANNOT_BE_SUMMONED_OR_TELEPORTED: i16 = 1843;
    pub const C1_IS_DEAD_AT_THE_MOMENT_AND_CANNOT_BE_SUMMONED_OR_TELEPORTED: i16 = 1844;
    pub const C1_IS_CURRENTLY_TRADING_OR_OPERATING_A_PRIVATE_STORE_AND_CANNOT_BE_SUMMONED_OR_TELEPORTED:
        i16 = 1898;
    // Fortresses
    pub const S1_CLAN_IS_TRYING_TO_DISPLAY_A_FLAG: i16 = 2050;
    pub const A_FORTRESS_IS_UNDER_ATTACK: i16 = 2087;
    pub const S1_MIN_UNTIL_THE_FORTRESS_BATTLE_STARTS: i16 = 2088;
    pub const S1_SEC_UNTIL_THE_FORTRESS_BATTLE_STARTS: i16 = 2089;
    pub const THE_FORTRESS_BATTLE_S1_HAS_BEGUN: i16 = 2090;
    pub const THE_BARRACKS_HAVE_BEEN_SEIZED: i16 = 2164;
    pub const THE_BARRACKS_FUNCTION_HAS_BEEN_RESTORED: i16 = 2165;
    pub const ALL_BARRACKS_ARE_OCCUPIED: i16 = 2166;
    pub const C1_HAS_ACQUIRED_THE_FLAG: i16 = 2168;
    pub const YOUR_CLAN_HAS_BEEN_REGISTERED_TO_S1_S_FORTRESS_BATTLE: i16 = 2169;
    pub const THE_FORTRESS_BATTLE_OF_S1_HAS_FINISHED: i16 = 2183;
    pub const S1_IS_VICTORIOUS_IN_THE_FORTRESS_BATTLE_OF_S2: i16 = 2184;
    pub const THE_BALLISTA_HAS_BEEN_SUCCESSFULLY_DESTROYED_THE_CLAN_REPUTATION_WILL_BE_INCREASED:
        i16 = 2217;
    pub const THE_REBEL_ARMY_RECAPTURED_THE_FORTRESS: i16 = 2276;
    // Unlock (skill 27 — OpenDoor)
    pub const THIS_DOOR_CANNOT_BE_UNLOCKED: i16 = 319;
    pub const YOU_HAVE_FAILED_TO_UNLOCK_THE_DOOR: i16 = 320;
    // Recommendations (RequestVoteNew / RecoGiveTask / GiveRecommendation)
    pub const SELECT_TARGET: i16 = 242;
    pub const THAT_IS_AN_INCORRECT_TARGET: i16 = 144;
    /// "Clan $s1 has succeeded in $s2!" — `Castle.engrave`.
    pub const CLAN_S1_HAS_SUCCEEDED_IN_S2: i16 = 285;
    pub const YOU_CANNOT_RECOMMEND_YOURSELF: i16 = 829;
    pub const YOU_HAVE_RECOMMENDED_C1_YOU_HAVE_S2_RECOMMENDATIONS_LEFT: i16 = 830;
    pub const YOU_HAVE_BEEN_RECOMMENDED_BY_C1: i16 = 831;
    pub const YOUR_SELECTED_TARGET_CAN_NO_LONGER_RECEIVE_A_RECOMMENDATION: i16 = 1188;
    pub const YOU_ARE_OUT_OF_RECOMMENDATIONS_TRY_AGAIN_LATER: i16 = 3206;
    pub const YOU_OBTAINED_S1_RECOMMENDATION_S: i16 = 3207;
    /// "You earned $s1 PA Point(s)."
    pub const YOU_EARNED_S1_PA_POINT_S: i16 = 1707;
    pub const YOU_VE_BEEN_AFFLICTED_BY_SHILEN_S_BREATH_LEVEL_S1: i16 = 1916;
    pub const SHILEN_S_BREATH_HAS_BEEN_PURIFIED: i16 = 1917;
    /// "Double points! You earned $s1 PA Point(s)."
    pub const DOUBLE_POINTS_YOU_EARNED_S1_PA_POINT_S: i16 = 1708;
    /// "You have earned the maximum number of PA Points."
    pub const YOU_HAVE_EARNED_THE_MAXIMUM_NUMBER_OF_PA_POINTS: i16 = 2389;
    /// "Your skill was deactivated due to lack of MP." — a toggle's MP upkeep
    /// tick failing (`ManaDamOverTime`).
    pub const YOUR_SKILL_WAS_DEACTIVATED_DUE_TO_LACK_OF_MP: i16 = 140;
    /// `Your skill has been canceled due to lack of HP.` — a damage-over-time
    /// toggle about to bleed its bearer out.
    pub const YOUR_SKILL_HAS_BEEN_CANCELED_DUE_TO_LACK_OF_HP: i16 = 610;
    /// `THAT_SKILL_HAS_BEEN_DE_ACTIVATED_AS_HP_WAS_FULLY_RECOVERED`
    /// (`@ClientString(id = 175)`) — Relax switching itself off at full HP.
    pub const THAT_SKILL_HAS_BEEN_DE_ACTIVATED_AS_HP_WAS_FULLY_RECOVERED: i16 = 175;
    /// "Over-hit!" — the notice for a killing blow that overshot. Java's
    /// companion message 362 (the bonus *amount*) is defined but never sent in
    /// this build, so it is not ported.
    pub const OVER_HIT: i16 = 361;
    // Duels (G20).
    pub const THERE_IS_NO_OPPONENT_TO_RECEIVE_YOUR_CHALLENGE_FOR_A_DUEL: i16 = 1926;
    pub const C1_HAS_BEEN_CHALLENGED_TO_A_DUEL: i16 = 1927;
    pub const C1_IS_TOO_FAR_AWAY_TO_RECEIVE_A_DUEL_CHALLENGE: i16 = 2028;
    pub const C1_HAS_DECLINED_YOUR_CHALLENGE_TO_A_DUEL: i16 = 1931;
    pub const YOU_ARE_UNABLE_TO_REQUEST_A_DUEL_AT_THIS_TIME: i16 = 1940;
    pub const THE_DUEL_WILL_BEGIN_IN_S1_SEC: i16 = 1945;
    pub const LET_THE_DUEL_BEGIN: i16 = 1949;
    pub const C1_HAS_WON_THE_DUEL: i16 = 1950;
    pub const C1_S_PARTY_HAS_WON_THE_DUEL: i16 = 1951;
    /// `In a moment, you will be transported to the site where the duel will
    /// take place.`
    pub const IN_A_MOMENT_YOU_WILL_BE_TRANSPORTED_TO_THE_SITE_WHERE_THE_DUEL_WILL_TAKE_PLACE: i16 =
        1944;
    pub const THE_DUEL_HAS_ENDED_IN_A_TIE: i16 = 1952;
    pub const C1_CANNOT_DUEL_BECAUSE_C1_S_HP_OR_MP_IS_BELOW_50: i16 = 2019;
    pub const C1_CANNOT_DUEL_BECAUSE_C1_IS_CURRENTLY_ENGAGED_IN_BATTLE: i16 = 2021;
    pub const C1_CANNOT_DUEL_BECAUSE_C1_IS_ALREADY_ENGAGED_IN_A_DUEL: i16 = 2022;
    pub const C1_IS_IN_AN_AREA_WHERE_DUEL_IS_NOT_ALLOWED_AND_YOU_CANNOT_APPLY_FOR_A_DUEL: i16 =
        2020;
    pub const C1_CANNOT_DUEL_BECAUSE_C1_IS_IN_A_CHAOTIC_OR_PURPLE_STATE: i16 = 2023;
    pub const C1_CANNOT_DUEL_BECAUSE_C1_IS_CURRENTLY_RIDING_A_BOAT_FENRIR_OR_STRIDER: i16 = 2027;
    // Ranged attacks (G20).
    pub const YOU_HAVE_RUN_OUT_OF_ARROWS: i16 = 112;
    pub const YOUR_CROSSBOW_IS_PREPARING_TO_FIRE: i16 = 2224;
    // Vitality (G16): the four `PlayerStat.setVitalityPoints` notices.
    pub const YOUR_VITALITY_IS_AT_MAXIMUM: i16 = 2314;
    pub const YOUR_VITALITY_HAS_INCREASED: i16 = 2315;
    /// Kept for the record only — deliberately **never sent** (it would fire on
    /// nearly every monster kill); see `game_loop::character::vitality::set_vitality_points`.
    pub const YOUR_VITALITY_HAS_DECREASED: i16 = 2316;
    pub const YOUR_VITALITY_IS_FULLY_EXHAUSTED: i16 = 2317;
    // Transformation (G19): `ConditionPlayerCanTransform`'s cast refusals.
    pub const YOU_ALREADY_POLYMORPHED_AND_CANNOT_POLYMORPH_AGAIN: i16 = 2058;
    pub const YOU_CANNOT_POLYMORPH_INTO_THE_DESIRED_FORM_IN_WATER: i16 = 2060;
    pub const YOU_CANNOT_TRANSFORM_WHILE_RIDING_A_PET: i16 = 2063;
    // Force/charges (G19): `FocusMomentum`/`GetMomentum`.
    pub const YOUR_FORCE_HAS_INCREASED_TO_LEVEL_S1: i16 = 323;
    pub const YOUR_FORCE_HAS_REACHED_MAXIMUM_CAPACITY: i16 = 324;
    // Souls (S7): `Player.increaseSouls`, `FocusSouls`, `SoulEating`.
    pub const YOUR_SOUL_COUNT_HAS_INCREASED_BY_S1_IT_IS_NOW_AT_S2: i16 = 2162;
    pub const SOUL_CANNOT_BE_INCREASED_ANYMORE: i16 = 2163;
    pub const SOUL_CANNOT_BE_ABSORBED_ANYMORE: i16 = 2186;
    /// "A skill is ready to be used again." — the Skill Mastery proc.
    pub const A_SKILL_IS_READY_TO_BE_USED_AGAIN: i16 = 2015;
    /// "$c1 is performing a counterattack." / "You countered $c1's attack." —
    /// the `CounterPhysicalSkill` pair (`Formulas.calcCounterAttack`).
    pub const C1_IS_PERFORMING_A_COUNTERATTACK: i16 = 1997;
    pub const YOU_COUNTERED_C1_S_ATTACK: i16 = 1998;
    /// "$c1 dodged the attack." / "You have dodged $c1's attack." — the
    /// `SkillEvasion` pair (`Formulas.calcSkillEvasion`).
    pub const C1_DODGED_THE_ATTACK: i16 = 1999;
    pub const YOU_HAVE_DODGED_C1_S_ATTACK: i16 = 2000;
    /// "Failed to change enmity." — a locked target refusing a new selection.
    pub const FAILED_TO_CHANGE_ENMITY: i16 = 564;
    /// "Failed to remove enmity." — `RequestTargetCanceld` on a locked target.
    pub const FAILED_TO_REMOVE_ENMITY: i16 = 563;
    /// "Observers cannot participate." — `Action` from a spectator.
    pub const OBSERVERS_CANNOT_PARTICIPATE: i16 = 781;
    /// "This is not allowed while riding a ferry or boat." — `AttackRequest`.
    pub const THIS_IS_NOT_ALLOWED_WHILE_RIDING_A_FERRY_OR_BOAT: i16 = 1129;
    /// "Only the clan leader is enabled."
    pub const ONLY_THE_CLAN_LEADER_IS_ENABLED: i16 = 236;
    /// "$c1 wishes to summon you from $s2. Do you accept?"
    pub const C1_WISHES_TO_SUMMON_YOU_FROM_S2_DO_YOU_ACCEPT: i16 = 1842;
    /// "$s1 is required for summoning."
    pub const S1_IS_REQUIRED_FOR_SUMMONING: i16 = 1897;
    /// "You have acquired $s1 fame."
    pub const YOU_HAVE_ACQUIRED_S1_FAME: i16 = 2319;
    /// "You cannot use summoning or teleporting in this area."
    pub const YOU_CANNOT_USE_SUMMONING_OR_TELEPORTING_IN_THIS_AREA: i16 = 1899;
    /// "$c1 is in an area which blocks summoning or teleporting."
    pub const C1_IS_IN_AN_AREA_WHICH_BLOCKS_SUMMONING_OR_TELEPORTING: i16 = 1895;
    /// "$c1 is in an area which blocks summoning or teleporting." — the second
    /// client string with the same text. Java uses this one for the observer /
    /// olympiad-registered case and 1895 for the zone case; identical to read,
    /// distinct on the wire, so both are kept rather than collapsed.
    pub const C1_IS_IN_AN_AREA_WHICH_BLOCKS_SUMMONING_OR_TELEPORTING_2: i16 = 1908;
    /// "A user participating in the Olympiad cannot use summoning or teleporting."
    pub const A_USER_PARTICIPATING_IN_THE_OLYMPIAD_CANNOT_USE_SUMMONING_OR_TELEPORTING: i16 = 1911;
    // Lethal (G19): `Lethal.instant`'s outcome messages.
    pub const LETHAL_STRIKE: i16 = 1667;
    pub const HIT_WITH_LETHAL_STRIKE: i16 = 1668;
    pub const HALF_KILL: i16 = 2336;
    pub const YOUR_CP_WAS_DRAINED_BECAUSE_YOU_WERE_HIT_WITH_A_HALF_KILL_SKILL: i16 = 2337;
    // Sayune (`RequestFlyMoveStart`, `SkillCaster.checkUseConditions`).
    pub const YOU_MAY_NOT_USE_SAYUNE_WHILE_PET_OR_SUMMONED_PET_IS_OUT: i16 = 3625;
    pub const YOU_CANNOT_USE_SKILLS_IN_THE_CORRESPONDING_REGION: i16 = 3648;
    pub const YOU_CANNOT_USE_SAYUNE_WHILE_IN_A_CHAOTIC_STATE: i16 = 3654;
    pub const SAYUNE_CANNOT_BE_USED_WHILE_TAKING_OTHER_ACTIONS: i16 = 4205;
    // Instance entry and lifetime (`InstanceScript.enterInstance`, `Instance`).
    pub const C1_S_LEVEL_DOES_NOT_CORRESPOND_TO_THE_REQUIREMENTS_FOR_ENTRY: i16 = 2097;
    pub const YOU_HAVE_ENTERED_ANOTHER_INSTANT_ZONE_THEREFORE_YOU_CANNOT_ENTER_CORRESPONDING_DUNGEON: i16 = 2105;
    pub const THIS_INSTANT_ZONE_WILL_BE_TERMINATED_IN_S1_MIN_YOU_WILL_BE_FORCED_OUT_OF_THE_DUNGEON_WHEN_THE_TIME_EXPIRES: i16 = 2107;
    pub const THE_NUMBER_OF_INSTANT_ZONES_THAT_CAN_BE_CREATED_HAS_BEEN_EXCEEDED_PLEASE_TRY_AGAIN_LATER: i16 = 3148;
    pub const C1_S_QUEST_REQUIREMENT_IS_NOT_SUFFICIENT_AND_CANNOT_BE_ENTERED: i16 = 2098;
    pub const C1_S_ITEM_REQUIREMENT_IS_NOT_SUFFICIENT_AND_CANNOT_BE_ENTERED: i16 = 2099;
    pub const C1_MAY_NOT_RE_ENTER_YET: i16 = 2100;
    pub const C1_IS_IN_A_LOCATION_WHICH_CANNOT_BE_ENTERED_THEREFORE_IT_CANNOT_BE_PROCESSED: i16 =
        2096;
    pub const YOU_ARE_NOT_CURRENTLY_IN_A_PARTY_SO_YOU_CANNOT_ENTER: i16 = 2101;
    pub const YOU_CANNOT_ENTER_BECAUSE_YOU_DO_NOT_MEET_THE_REQUIREMENTS: i16 = 2706;
    pub const YOU_CANNOT_ENTER_DUE_TO_THE_PARTY_HAVING_EXCEEDED_THE_LIMIT: i16 = 2102;
    pub const YOU_CANNOT_ENTER_BECAUSE_YOU_ARE_NOT_ASSOCIATED_WITH_THE_CURRENT_COMMAND_CHANNEL:
        i16 = 2103;
    pub const ONLY_A_PARTY_LEADER_CAN_MAKE_THE_REQUEST_TO_ENTER: i16 = 2185;
    pub const YOU_MUST_HAVE_A_MINIMUM_OF_S1_PEOPLE_TO_ENTER_THIS_INSTANCE_ZONE: i16 = 2793;
    pub const INSTANT_ZONE_S1_S_ENTRY_HAS_BEEN_RESTRICTED_YOU_CAN_CHECK_THE_NEXT_POSSIBLE_ENTRY_TIME_BY_USING_THE_COMMAND_INSTANCEZONE: i16 = 2720;
    // Appearance stones (`AppearanceStone.checkConditions`, the four
    // shape-shifting packets, `Item.onVisualLifeTimeEnd`).
    pub const YOUR_PET_CANNOT_CARRY_THIS_ITEM: i16 = 544;

    // Elemental attributes (`RequestExEnchantItemAttribute`,
    // `RequestExRemoveItemAttribute`, `RequestChangeAttributeItem`, the
    // `EnchantAttribute` and `ChangeAttributeCrystal` handlers).
    pub const YOU_CANNOT_ADD_ELEMENTAL_POWER_WHILE_OPERATING_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP:
        i16 = 2143;
    pub const ATTRIBUTE_ITEM_USAGE_HAS_BEEN_CANCELLED: i16 = 2145;
    pub const ELEMENTAL_POWER_ENHANCER_USAGE_REQUIREMENT_IS_NOT_SUFFICIENT: i16 = 2146;
    pub const S2_ELEMENTAL_POWER_HAS_BEEN_ADDED_SUCCESSFULLY_TO_S1: i16 = 2147;
    pub const S3_ELEMENTAL_POWER_HAS_BEEN_ADDED_SUCCESSFULLY_TO_S1_S2: i16 = 2148;
    pub const YOU_HAVE_FAILED_TO_ADD_ELEMENTAL_POWER: i16 = 2149;
    pub const ANOTHER_ELEMENTAL_POWER_HAS_ALREADY_BEEN_ADDED_THIS_ELEMENTAL_POWER_CANNOT_BE_ADDED:
        i16 = 2150;
    pub const S1_S_S2_ATTRIBUTE_HAS_BEEN_REMOVED: i16 = 2176;
    pub const S1_S2_S_S3_ATTRIBUTE_HAS_BEEN_REMOVED: i16 = 2177;
    pub const ANOTHER_ENCHANTMENT_IS_IN_PROGRESS_PLEASE_COMPLETE_THE_PREVIOUS_TASK_THEN_TRY_AGAIN:
        i16 = 2188;
    pub const THE_S2_S_ATTRIBUTE_WAS_SUCCESSFULLY_BESTOWED_ON_S1_AND_RESISTANCE_TO_S3_WAS_INCREASED:
        i16 = 3144;
    pub const S1_S_S2_ATTRIBUTE_WAS_REMOVED_AND_RESISTANCE_TO_S3_WAS_DECREASED: i16 = 3152;
    pub const YOU_DO_NOT_HAVE_ENOUGH_FUNDS_TO_CANCEL_THIS_ATTRIBUTE: i16 = 3156;
    pub const S1_S2_S_S3_ATTRIBUTE_WAS_REMOVED_SO_RESISTANCE_TO_S4_WAS_DECREASED: i16 = 3160;
    pub const THE_S3_S_ATTRIBUTE_WAS_SUCCESSFULLY_BESTOWED_ON_S1_S2_AND_RESISTANCE_TO_S4_WAS_INCREASED:
        i16 = 3163;
    pub const YOU_CANNOT_CHANGE_AN_ATTRIBUTE_WHILE_USING_A_PRIVATE_STORE_OR_WORKSHOP: i16 = 3659;
    pub const S1_S_S2_ATTRIBUTE_HAS_SUCCESSFULLY_CHANGED_TO_S3_ATTRIBUTE: i16 = 3668;
    pub const THE_ITEM_FOR_CHANGING_AN_ATTRIBUTE_DOES_NOT_EXIST: i16 = 3669;
    pub const YOU_CANNOT_DO_THAT_WHILE_TRADING: i16 = 4223;
    // Mentoring (R7).
    pub const THE_MENTORING_RELATIONSHIP_WITH_S1_HAS_BEEN_CANCELED_THE_MENTOR_CANNOT_OBTAIN_ANOTHER_MENTEE_FOR_TWO_DAYS: i16 = 3689;
    pub const FROM_NOW_ON_S1_WILL_BE_YOUR_MENTOR: i16 = 3691;
    pub const FROM_NOW_ON_S1_WILL_BE_YOUR_MENTEE: i16 = 3692;
    pub const A_MENTOR_CAN_HAVE_UP_TO_3_MENTEES_AT_THE_SAME_TIME: i16 = 3693;
    pub const YOU_MUST_AWAKEN_IN_ORDER_TO_BECOME_A_MENTOR: i16 = 3694;
    pub const YOUR_MENTEE_S1_HAS_CONNECTED: i16 = 3695;
    pub const YOUR_MENTOR_S1_HAS_CONNECTED: i16 = 3696;
    pub const YOUR_MENTEE_S1_HAS_DISCONNECTED: i16 = 3697;
    pub const YOUR_MENTOR_S1_HAS_DISCONNECTED: i16 = 3698;
    pub const S1_HAS_DECLINED_BECOMING_YOUR_MENTEE: i16 = 3699;
    pub const YOU_HAVE_DECLINED_S1_S_MENTORING_OFFER: i16 = 3700;
    pub const YOU_CANNOT_BECOME_YOUR_OWN_MENTEE: i16 = 3701;
    pub const S1_ALREADY_HAS_A_MENTOR: i16 = 3702;
    pub const S1_IS_ABOVE_LEVEL_85_AND_CANNOT_BECOME_A_MENTEE: i16 = 3703;
    pub const S1_HAS_AWAKENED_AND_THE_MENTOR_MENTEE_RELATIONSHIP_HAS_ENDED_THE_MENTOR_CANNOT_OBTAIN_ANOTHER_MENTEE_FOR_ONE_DAY_AFTER_THE_MENTEE_S_GRADUATION: i16 = 3705;
    pub const YOUR_MENTOR_MENTEE_RELATIONSHIP_WITH_YOUR_MENTOR_S1_HAS_ENDED_AS_YOU_ARE_AN_AWAKENED_CHARACTER_OF_LV_85_OR_ABOVE_YOU_CAN_NO_LONGER_BE_PAIRED_WITH_A_MENTOR: i16 = 3706;
    pub const YOU_HAVE_OFFERED_TO_BECOME_S1_S_MENTOR: i16 = 3707;
    pub const INVITATION_CAN_OCCUR_ONLY_WHEN_THE_MENTEE_IS_IN_MAIN_CLASS_STATUS: i16 = 3710;
    pub const YOU_CAN_BOND_WITH_A_NEW_MENTEE_IN_S1_D_S2_HR_S3_MIN: i16 = 3713;
    // The auction house (R9).
    pub const THE_ITEM_CANNOT_BE_REGISTERED_BECAUSE_REQUIREMENTS_ARE_NOT_MET: i16 = 3363;
    pub const YOU_DO_NOT_HAVE_ENOUGH_ADENA_TO_REGISTER_THE_ITEM: i16 = 3364;
    pub const THE_ITEM_HAS_FAILED_TO_BE_REGISTERED: i16 = 3365;
    pub const CANCELLATION_OF_SALE_HAS_FAILED_BECAUSE_REQUIREMENTS_ARE_NOT_MET: i16 = 3366;
    pub const ITEM_PURCHASE_IS_NOT_AVAILABLE_BECAUSE_THE_CORRESPONDING_ITEM_DOES_NOT_EXIST: i16 =
        3370;
    pub const ITEM_PURCHASE_HAS_FAILED: i16 = 3371;
    pub const THE_MAXIMUM_NUMBER_OF_AUCTION_HOUSE_ITEMS_FOR_REGISTRATION_IS_10: i16 = 3414;
    pub const IF_THE_WEIGHT_IS_80_OR_MORE_AND_THE_INVENTORY_NUMBER_IS_90_OR_MORE_PURCHASE_CANCELLATION_IS_NOT_POSSIBLE: i16 = 3481;
    pub const THE_ITEM_HAS_BEEN_SUCCESSFULLY_REGISTERED: i16 = 3484;
    pub const CANCELLATION_OF_SALE_FOR_THE_ITEM_IS_SUCCESSFUL: i16 = 3485;
    pub const THE_ITEM_YOU_REGISTERED_HAS_BEEN_SOLD: i16 = 3490;
    pub const S1_HAS_BEEN_SOLD: i16 = 3491;
    pub const THE_REGISTRATION_PERIOD_FOR_THE_ITEM_YOU_REGISTERED_HAS_EXPIRED: i16 = 3492;
    pub const THE_AUCTION_HOUSE_REGISTRATION_PERIOD_HAS_EXPIRED_AND_THE_CORRESPONDING_ITEM_IS_BEING_FORWARDED: i16 = 3493;
    // Royal Training Camp.
    pub const YOU_HAVE_COMPLETED_TRAINING_IN_THE_ROYAL_TRAINING_CAMP_AND_OBTAINED_S1_XP_AND_S2_SP: i16 = 6138;
    pub const YOU_CANNOT_RECEIVE_REWARDS_FOR_TRAINING_IF_YOU_HAVE_TRAINED_FOR_LESS_THAN_1_MIN: i16 =
        6154;
    pub const CALCULATING_XP_AND_SP_OBTAINED_FROM_TRAINING: i16 = 6161;
    pub const YOU_CAN_ONLY_BE_REWARDED_AS_THE_CLASS_IN_WHICH_YOU_ENTERED_THE_TRAINING_CAMP: i16 =
        6163;
    pub const ONLY_ONE_CHARACTER_PER_ACCOUNT_MAY_ENTER_AT_ANY_TIME: i16 = 6166;
    pub const YOU_CANNOT_ENTER_THE_TRAINING_CAMP_WHILE_IN_A_PARTY_OR_USING_THE_AUTOMATIC_REPLACEMENT_SYSTEM: i16 = 6167;
    pub const YOU_CANNOT_ENTER_THE_TRAINING_CAMP_WITH_A_MOUNT_OR_IN_A_TRANSFORMED_STATE: i16 = 6168;
    pub const YOU_HAVE_COMPLETED_THE_DAY_S_TRAINING: i16 = 6169;
    pub const LV_S1_OR_ABOVE: i16 = 6170;
    pub const LV_S1_OR_BELOW: i16 = 6171;
    // R12: adena distribution.
    pub const ADENA_DISTRIBUTION_HAS_STARTED: i16 = 4150;
    pub const ADENA_DISTRIBUTION_HAS_BEEN_CANCELLED: i16 = 4151;
    pub const THE_ADENA_IN_POSSESSION_HAS_BEEN_DECREASED_ADENA_DISTRIBUTION_HAS_BEEN_CANCELLED:
        i16 = 4152;
    pub const THE_DISTRIBUTION_PARTICIPANTS_HAVE_CHANGED_ADENA_DISTRIBUTION_HAS_BEEN_CANCELLED:
        i16 = 4153;
    pub const YOU_CANNOT_PROCEED_AS_YOU_ARE_NOT_IN_AN_ALLIANCE_OR_PARTY: i16 = 4154;
    pub const YOU_CANNOT_PROCEED_AS_YOU_ARE_NOT_AN_ALLIANCE_LEADER_OR_PARTY_LEADER: i16 = 4155;
    pub const YOU_CANNOT_PROCEED_AS_YOU_ARE_NOT_A_PARTY_LEADER: i16 = 4156;
    pub const YOU_CANNOT_PROCEED_AS_THERE_IS_INSUFFICIENT_ADENA: i16 = 4157;
    pub const DISTRIBUTION_CANNOT_PROCEED_AS_THERE_IS_INSUFFICIENT_ADENA_FOR_DISTRIBUTION: i16 =
        4161;
    // R12: crystallization, contacts, pet names, couple actions, dimensional items.
    pub const YOU_MAY_NOT_CRYSTALLIZE_THIS_ITEM_YOUR_CRYSTALLIZATION_SKILL_LEVEL_IS_TOO_LOW: i16 =
        562;
    pub const S1_HAS_BEEN_CRYSTALLIZED: i16 = 1258;
    pub const THIS_ITEM_CANNOT_BE_CRYSTALLIZED: i16 = 2171;
    pub const CRYSTALLIZATION_CANNOT_BE_PROCEEDED_BECAUSE_THERE_ARE_NO_ITEMS_REGISTERED: i16 = 3276;
    pub const S1_WAS_SUCCESSFULLY_ADDED_TO_YOUR_CONTACT_LIST: i16 = 3214;
    pub const THE_NAME_S1_DOESN_T_EXIST_PLEASE_TRY_ANOTHER_NAME: i16 = 3215;
    pub const THE_NAME_ALREADY_EXISTS_ON_THE_ADDED_LIST: i16 = 3216;
    pub const THE_NAME_IS_NOT_CURRENTLY_REGISTERED: i16 = 3217;
    pub const S1_WAS_SUCCESSFULLY_DELETED_FROM_YOUR_CONTACT_LIST: i16 = 3219;
    pub const YOU_CANNOT_ADD_YOUR_OWN_NAME: i16 = 3221;
    pub const THE_MAXIMUM_NUMBER_OF_NAMES_100_HAS_BEEN_REACHED_YOU_CANNOT_REGISTER_ANY_MORE: i16 =
        3222;
    pub const THERE_IS_A_SPACE_IN_THE_NAME: i16 = 581;
    pub const THIS_IS_ALREADY_IN_USE_BY_ANOTHER_PET: i16 = 584;
    pub const AN_INVALID_CHARACTER_IS_INCLUDED_IN_THE_PET_S_NAME: i16 = 591;
    pub const YOU_CANNOT_SET_THE_NAME_OF_THE_PET: i16 = 695;
    pub const THE_COUPLE_ACTION_WAS_DENIED: i16 = 3119;
    pub const THE_COUPLE_ACTION_WAS_CANCELLED: i16 = 3121;
    pub const C1_IS_IN_PRIVATE_STORE_MODE_OR_IN_A_BATTLE_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION: i16 = 3123;
    pub const C1_IS_FISHING_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION: i16 = 3124;
    pub const C1_IS_IN_A_BATTLE_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION: i16 = 3125;
    pub const C1_IS_ALREADY_PARTICIPATING_IN_A_COUPLE_ACTION_AND_CANNOT_BE_REQUESTED_FOR_ANOTHER_COUPLE_ACTION: i16 = 3126;
    pub const C1_IS_IN_A_CHAOTIC_STATE_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION: i16 = 3127;
    pub const C1_IS_PARTICIPATING_IN_THE_OLYMPIAD_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION: i16 =
        3128;
    pub const C1_IS_IN_A_CASTLE_SIEGE_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION: i16 = 3130;
    pub const C1_IS_RIDING_A_SHIP_STEED_OR_STRIDER_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION:
        i16 = 3131;
    pub const C1_IS_CURRENTLY_TELEPORTING_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION: i16 = 3132;
    pub const C1_IS_CURRENTLY_TRANSFORMING_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION: i16 = 3133;
    pub const C1_IS_CURRENTLY_DEAD_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION: i16 = 3139;
    pub const YOU_HAVE_REQUESTED_A_COUPLE_ACTION_WITH_C1: i16 = 3150;
    pub const THE_REQUEST_CANNOT_BE_COMPLETED_BECAUSE_THE_TARGET_DOES_NOT_MEET_LOCATION_REQUIREMENTS: i16 = 3120;
    pub const C1_IS_SET_TO_REFUSE_COUPLE_ACTIONS_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION: i16 =
        3164;
    pub const YOU_CANNOT_RECEIVE_THE_DIMENSIONAL_ITEM_BECAUSE_YOU_HAVE_EXCEED_YOUR_INVENTORY_WEIGHT_QUANTITY_LIMIT: i16 = 2333;
    pub const THERE_ARE_NO_MORE_DIMENSIONAL_ITEMS_TO_BE_FOUND: i16 = 2335;
    pub const YOU_CANNOT_RECEIVE_A_DIMENSIONAL_ITEM_DURING_AN_EXCHANGE: i16 = 2376;
    pub const S1_HAS_BEEN_RESTORED_TO_ITS_PREVIOUS_APPEARANCE_AS_ITS_TEMPORARY_MODIFICATION_HAS_EXPIRED: i16 = 4113;
    pub const S1_S2_HAS_BEEN_RESTORED_TO_ITS_PREVIOUS_APPEARANCE_AS_ITS_TEMPORARY_MODIFICATION_HAS_EXPIRED: i16 = 4117;
    pub const YOU_CANNOT_DO_THAT_WHILE_IN_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP: i16 = 4217;
    pub const YOU_CANNOT_USE_THIS_SYSTEM_DURING_TRADING_PRIVATE_STORE_AND_WORKSHOP_SETUP: i16 =
        6083;
    pub const APPEARANCE_MODIFICATION_OR_RESTORATION_IN_PROGRESS_PLEASE_TRY_AGAIN_AFTER_COMPLETING_THIS_TASK: i16 = 6084;
    pub const THIS_ITEM_CANNOT_BE_MODIFIED_OR_RESTORED: i16 = 6092;
    pub const THIS_ITEM_CANNOT_BE_USED_AS_AN_APPEARANCE_WEAPON: i16 = 6093;
    pub const THIS_ITEM_DOES_NOT_MEET_REQUIREMENTS: i16 = 6094;
    pub const YOU_CANNOT_MODIFY_AS_YOU_DO_NOT_HAVE_ENOUGH_ADENA: i16 = 6099;
    pub const YOU_CANNOT_EXTRACT_FROM_ITEMS_THAT_ARE_HIGHER_GRADE_THAN_ITEMS_TO_BE_MODIFIED: i16 =
        6102;
    pub const YOU_CANNOT_MODIFY_OR_RESTORE_NO_GRADE_ITEMS: i16 = 6103;
    pub const WEAPONS_ONLY: i16 = 6104;
    pub const ARMOR_ONLY: i16 = 6105;
    pub const YOU_CANNOT_EXTRACT_FROM_A_MODIFIED_ITEM: i16 = 6106;
    pub const HAIR_ACCESSORIES_ONLY: i16 = 6110;
    pub const YOU_CANNOT_RESTORE_ITEMS_THAT_HAVE_NOT_BEEN_MODIFIED: i16 = 6112;
    pub const YOU_CANNOT_MODIFY_AN_EQUIPPED_ITEM_INTO_THE_APPEARANCE_OF_AN_UNEQUIPPABLE_ITEM_PLEASE_CHECK_RACE_GENDER_RESTRICTIONS_YOU_CAN_MODIFY_THE_APPEARANCE_IF_YOU_UNEQUIP_THE_ITEM: i16 = 6128;
    // Krateis' Cube, the Underground Coliseum and the Ceremony of Chaos.
    pub const THE_GAME_WILL_END_IN_S1_SEC_2: i16 = 1915;
    pub const RESURRECTION_WILL_TAKE_PLACE_IN_THE_WAITING_ROOM_AFTER_S1_SEC: i16 = 2370;
    pub const THE_RED_TEAM_IS_VICTORIOUS: i16 = 2427;
    pub const THE_BLUE_TEAM_IS_VICTORIOUS: i16 = 2428;
    pub const YOU_CANNOT_BE_SIMULTANEOUSLY_REGISTERED_FOR_PVP_MATCHES_SUCH_AS_THE_OLYMPIAD_UNDERGROUND_COLISEUM_AERIAL_CLEFT_KRATEI_S_CUBE_AND_HANDY_S_BLOCK_CHECKERS: i16 = 2754;
    pub const YOU_CAN_PROCEED_ONLY_WHEN_THE_INVENTORY_WEIGHT_IS_BELOW_80_PERCENT_AND_THE_QUANTITY_IS_BELOW_90_PERCENT: i16 = 3262;
    pub const YOU_CANNOT_REGISTER_IN_THE_WAITING_LIST_WHILE_BEING_INSIDE_OF_A_BATTLEGROUND: i16 =
        3517;
    pub const WAITING_LIST_REGISTRATION_IS_NOT_ALLOWED_WHILE_THE_CURSED_SWORD_IS_BEING_USED: i16 =
        3518;
    pub const YOU_CANNOT_REGISTER_IN_THE_WAITING_LIST_DURING_A_DUEL: i16 = 3519;
    pub const YOU_CANNOT_REGISTER_IN_THE_WAITING_LIST_WHILE_PARTICIPATING_IN_OLYMPIAD: i16 = 3520;
    pub const YOU_CANNOT_REGISTER_FOR_THE_WAITING_LIST_WHILE_PARTICIPATING_IN_ANOTHER_EVENT: i16 =
        3521;
    pub const YOU_CANNOT_REGISTER_FOR_THE_WAITING_LIST_ON_THE_BATTLEFIELD_CASTLE_SIEGE_FORTRESS_SIEGE: i16 = 3522;
    pub const YOU_MAY_NOT_REGISTER_WHILE_USING_THE_INSTANT_ZONE: i16 = 3534;
    #[doc(hidden)] // name too long for a doc page file name
    pub const YOU_ARE_NOW_ON_THE_WAITING_LIST_YOU_WILL_AUTOMATICALLY_BE_TELEPORTED_WHEN_THE_TOURNAMENT_STARTS_AND_WILL_BE_REMOVED_FROM_THE_WAITING_LIST_IF_YOU_LOG_OUT_IF_YOU_CANCEL_REGISTRATION_WITHIN_THE_LAST_MIN_OF_ENTERING_THE_ARENA_AFTER_SIGNING_UP_30_TIMES_OR_MORE_OR_FORFEIT_AFTER_ENTERING_THE_ARENA_30_TIMES_OR_MORE_DURING_A_CYCLE_YOU_BECOME_INELIGIBLE_FOR_PARTICIPATION_IN_THE_CEREMONY_OF_CHAOS_UNTIL_THE_NEXT_CYCLE_ALL_THE_BUFFS_EXCEPT_THE_VITALITY_BUFF_WILL_BE_REMOVED_ONCE_YOU_ENTER_THE_ARENAS: i16 = 3732;
    pub const ONLY_CHARACTERS_LEVEL_85_OR_ABOVE_MAY_PARTICIPATE_IN_THE_TOURNAMENT: i16 = 3733;
    pub const THERE_ARE_TOO_MANY_CHALLENGERS_YOU_CANNOT_PARTICIPATE_NOW: i16 = 3734;
    #[doc(hidden)] // name too long for a doc page file name
    pub const YOU_HAVE_BEEN_TAKEN_OFF_THE_WAIT_LIST_YOU_MAY_ONLY_ENTER_THE_WAIT_LIST_ON_MON_THURS_EVERY_QUARTER_OF_AN_HR_FOR_5_MIN_BETWEEN_20_00_AND_23_40_IF_YOU_CANCEL_REGISTRATION_OR_CHOOSE_TO_FORFEIT_AFTER_ENTERING_A_MATCH_30_TIMES_OR_MORE_DURING_A_CYCLE_YOU_MUST_WAIT_UNTIL_THE_NEXT_CYCLE_TO_PARTICIPATE_IN_THE_CEREMONY_OF_CHAOS_UPON_ENTERING_THE_ARENA_ALL_BUFFS_EXCLUDING_VITALITY_BUFFS_ARE_REMOVED: i16 = 3736;
    pub const YOU_WILL_BE_MOVED_TO_THE_ARENA_IN_S1_SEC: i16 = 3737;
    pub const PROVE_YOUR_ABILITIES: i16 = 3744;
    pub const THERE_ARE_NO_ALLIES_HERE_EVERYONE_IS_AN_ENEMY: i16 = 3745;
    pub const IT_WILL_BE_A_LONELY_BATTLE_BUT_I_WISH_YOU_VICTORY: i16 = 3746;
    pub const IN_S1_SEC_YOU_WILL_BE_MOVED_TO_WHERE_YOU_WERE_BEFORE_THE_CEREMONY_OF_CHAOS: i16 =
        3749;
    pub const ONLY_CHARACTERS_WHO_ARE_A_PART_OF_A_CLAN_OF_LEVEL_6_OR_ABOVE_MAY_PARTICIPATE: i16 =
        3774;
    pub const ONLY_CHARACTERS_WHO_HAVE_COMPLETED_THE_3RD_CLASS_TRANSFER_MAY_PARTICIPATE: i16 = 3775;
    pub const YOU_ARE_ON_THE_WAITING_LIST_FOR_THE_CEREMONY_OF_CHAOS: i16 = 3777;
    pub const REGISTRATION_FOR_THE_CEREMONY_OF_CHAOS_HAS_BEGUN: i16 = 3781;
    pub const REGISTRATION_FOR_THE_CEREMONY_OF_CHAOS_HAS_ENDED: i16 = 3782;
    pub const YOU_HAVE_BEEN_TRANSPORTED_OUT_OF_THE_CEREMONY_OF_CHAOS_AS_YOU_HAVE_FORFEITED_THE_MATCH: i16 = 3793;
    pub const YOU_CANNOT_PARTICIPATE_IN_THE_CEREMONY_OF_CHAOS_AS_A_FLYING_TRANSFORMED_OBJECT: i16 =
        3853;
    pub const EXCEPT_THE_VITALITY_BUFF_ALL_BUFFS_INCLUDING_ART_OF_SEDUCTION_WILL_BE_DELETED: i16 =
        3890;
    pub const YOU_CANNOT_PARTICIPATE_IN_THE_CEREMONY_OF_CHAOS_WHILE_FISHING: i16 = 4215;
    // Enchant window (`EnchantScrolls`, `RequestEnchantItem`, `RequestEx*Enchant*`).
    pub const SELECT_ITEM_TO_ENCHANT: i16 = 303;
    pub const INAPPROPRIATE_ENCHANT_CONDITIONS: i16 = 355;
    pub const DOES_NOT_FIT_STRENGTHENING_CONDITIONS_OF_THE_SCROLL: i16 = 424;
    pub const THE_BLESSED_ENCHANT_FAILED_THE_ENCHANT_VALUE_OF_THE_ITEM_BECAME_0: i16 = 1517;
    pub const YOU_CANNOT_ENCHANT_WHILE_OPERATING_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP: i16 = 1688;
    /// `$c1 has successfully enchanted a +$s2 $s3.`
    pub const C1_HAS_SUCCESSFULLY_ENCHANTED_A_S2_S3: i16 = 3013;
    pub const ENCHANT_FAILED_THE_ENCHANT_VALUE_FOR_THE_CORRESPONDING_ITEM_WILL_BE_EXACTLY_RETAINED: i16 = 6004;
    /// `$c1 cannot duel because $c1 is currently engaged in a private store or
    /// manufacture.`
    pub const C1_CANNOT_DUEL_BECAUSE_C1_IS_CURRENTLY_ENGAGED_IN_A_PRIVATE_STORE_OR_MANUFACTURE:
        i16 = 2017;
    /// `$c1 is attempting to resurrect you and restore your XP $s2 ($s3%).
    /// Accept?` — the `ConfirmDlg` of `Player.reviveRequest`.
    pub const C1_IS_ATTEMPTING_TO_RESURRECT_YOU_AND_RESTORE_YOUR_XP_S2_S3_ACCEPT: i16 = 1510;
    // Drops, sweeper, warehouse, party, clan notice, class transfer.
    pub const YOU_HAVE_NOT_DEPOSITED_ANY_ITEMS_IN_YOUR_WAREHOUSE: i16 = 282;
    pub const YOU_HAVE_DROPPED_S1: i16 = 298;
    /// `$c1 has obtained $s3 $s2(s) by using sweeper.`
    pub const C1_HAS_OBTAINED_S3_S2_S_BY_USING_SWEEPER: i16 = 608;
    /// `$c1 has obtained $s2 by using sweeper.`
    pub const C1_HAS_OBTAINED_S2_BY_USING_SWEEPER: i16 = 609;
    pub const YOU_DO_NOT_HAVE_THE_RIGHT_TO_USE_THE_CLAN_WAREHOUSE: i16 = 709;
    pub const ONLY_CLANS_OF_CLAN_LEVEL_1_OR_ABOVE_CAN_USE_A_CLAN_WAREHOUSE: i16 = 710;
    /// `$c1 died and dropped $s3 $s2(s).`
    pub const C1_DIED_AND_DROPPED_S3_S2_S: i16 = 1208;
    pub const ONLY_THE_LEADER_OF_THE_PARTY_CAN_TRANSFER_PARTY_LEADERSHIP_TO_ANOTHER_PLAYER: i16 =
        1399;
    pub const YOUR_CLAN_NOTICE_HAS_BEEN_SAVED: i16 = 1556;
    pub const CONGRATULATIONS_YOU_VE_COMPLETED_YOUR_THIRD_CLASS_TRANSFER_QUEST: i16 = 1606;
    /// `You need a(n) $s1.`
    pub const YOU_NEED_A_N_S1: i16 = 2960;
}

// The parameter type now lives in `commons` alongside the generated message
// table, so a call site can build a message with the typed constructors and
// hand its params straight to the writer below without a conversion.
pub use commons::system_messages::SmParam;

/// Encode a message built from the generated table.
///
/// The typed constructors return a `commons` `SystemMessage`; this is the only
/// place that turns one into bytes.
pub fn system_message(sm: &commons::system_messages::SystemMessage) -> Vec<u8> {
    system_message_with(sm.id as i16, &sm.params)
}

/// The "You have obtained …" pair every plain item grant sends, keyed on the
/// count: `YOU_HAVE_OBTAINED_S2_S1` for a stack, `YOU_HAVE_OBTAINED_S1` for a
/// single item. (Adena and single enchanted items have their own messages —
/// callers with those cases branch before falling back to this.)
pub fn obtained_item_sm(item_id: i32, count: i64) -> Vec<u8> {
    if count > 1 {
        system_message_with(
            sm_ids::YOU_HAVE_OBTAINED_S2_S1,
            &[SmParam::ItemName(item_id), SmParam::Long(count)],
        )
    } else {
        system_message_with(sm_ids::YOU_HAVE_OBTAINED_S1, &[SmParam::ItemName(item_id)])
    }
}

/// Port of `serverpackets/SystemMessage.writeImpl` (localisation branch
/// skipped — `MULTILANG_ENABLE` is off by default): message id, parameter
/// count, then each parameter as a type byte + payload.
pub fn system_message_with(message_id: i16, params: &[SmParam]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::SYSTEM_MESSAGE);
    w.write_i16(message_id);
    w.write_u8(params.len() as u8);
    for param in params {
        match param {
            SmParam::Text(s) => {
                w.write_u8(0);
                w.write_string(s);
            }
            SmParam::Int(v) => {
                w.write_u8(1);
                w.write_i32(*v);
            }
            SmParam::SkillName {
                id,
                level,
                sub_level,
            } => {
                w.write_u8(4);
                w.write_i32(*id);
                w.write_i16(*level as i16);
                w.write_i16(*sub_level as i16);
            }
            SmParam::NpcName(template_id) => {
                w.write_u8(2);
                w.write_i32(1_000_000 + *template_id);
            }
            SmParam::ItemName(item_id) => {
                w.write_u8(3);
                w.write_i32(*item_id);
            }
            // Salvation writes the castle, system-string and class ids as
            // shorts; the Interlude layout had them as ints, which shifted
            // every parameter after one.
            SmParam::CastleName(castle_id) => {
                w.write_u8(5);
                w.write_i16(*castle_id as i16);
            }
            SmParam::Long(v) => {
                w.write_u8(6);
                w.write_i64(*v);
            }
            SmParam::ZoneName { x, y, z } => {
                w.write_u8(7);
                w.write_i32(*x);
                w.write_i32(*y);
                w.write_i32(*z);
            }
            SmParam::PlayerName(s) => {
                w.write_u8(12);
                w.write_string(s);
            }
            SmParam::SysString(id) => {
                w.write_u8(13);
                w.write_i16(*id as i16);
            }
            SmParam::ElementName(id) => {
                w.write_u8(9);
                w.write_u8(*id as u8);
            }
            SmParam::InstanceName(id) => {
                w.write_u8(10);
                w.write_i16(*id as i16);
            }
            SmParam::ClassId(id) => {
                w.write_u8(15);
                w.write_i16(*id as i16);
            }
            SmParam::Byte(v) => {
                w.write_u8(20);
                w.write_u8(*v as u8);
            }
            SmParam::FactionName(id) => {
                w.write_u8(24);
                w.write_u8(*id as u8);
            }
            SmParam::Popup {
                target,
                attacker,
                damage,
            } => {
                w.write_u8(16);
                w.write_i32(*target);
                w.write_i32(*attacker);
                w.write_i32(*damage);
            }
        }
    }
    w.into_bytes()
}

/// `SystemMessageId.S1_3` (id 1987, `"$s1"`) — the id the admin `ConfirmDlg`
/// uses, echoed back by the client in `DlgAnswer` so the reply can be matched
/// to its request.
pub const S1_3_MESSAGE_ID: i32 = 1987;

/// `ConfirmDlg` with a bare system message and no parameters — the shape the
/// `.offline` command uses (`new ConfirmDlg(SystemMessageId.…)`). The client
/// echoes `message_id` back in `DlgAnswer`, which is how the reply is routed.
pub fn confirm_dlg(message_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::CONFIRM_DLG);
    w.write_i32(message_id);
    w.write_i32(0); // parameter count
    w.write_i32(0); // time
    w.write_i32(0); // requesterId
    w.into_bytes()
}

/// `serverpackets/ConfirmDlg` in full: a message id, typed parameters, an
/// auto-decline `time`, and the `requesterId` the client echoes back in
/// `DlgAnswer`.
///
/// The two narrower builders above are special cases of this one. The type
/// tags are the **same values** `SystemMessage` uses, but written as 32-bit
/// here rather than 8-bit — the one place where reusing `SmParam`'s writer
/// would have produced a subtly wrong packet. The payloads are the ones
/// `ConfirmDlg.writeImpl` writes per type, which match `system_message_with`.
pub fn confirm_dlg_with(
    message_id: i32,
    params: &[SmParam],
    time_ms: i32,
    requester_id: i32,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::CONFIRM_DLG);
    w.write_i32(message_id);
    w.write_i32(params.len() as i32);
    for p in params {
        match p {
            // `addString` — Java's Summon Friend prompt uses the plain
            // string form for the summoner's name, not the pc-name one.
            SmParam::Text(s) => {
                w.write_i32(0);
                w.write_string(s);
            }
            SmParam::Int(v) => {
                w.write_i32(1);
                w.write_i32(*v);
            }
            SmParam::NpcName(template_id) => {
                w.write_i32(2);
                w.write_i32(1_000_000 + *template_id);
            }
            SmParam::ItemName(id) => {
                w.write_i32(3);
                w.write_i32(*id);
            }
            SmParam::SkillName {
                id,
                level,
                sub_level,
            } => {
                w.write_i32(4);
                w.write_i32(*id);
                w.write_i16(*level as i16);
                w.write_i16(*sub_level as i16);
            }
            SmParam::CastleName(castle_id) => {
                w.write_i32(5);
                w.write_i16(*castle_id as i16);
            }
            SmParam::Long(v) => {
                w.write_i32(6);
                w.write_i64(*v);
            }
            SmParam::ZoneName { x, y, z } => {
                w.write_i32(7);
                w.write_i32(*x);
                w.write_i32(*y);
                w.write_i32(*z);
            }
            SmParam::ElementName(id) => {
                w.write_i32(9);
                w.write_u8(*id as u8);
            }
            SmParam::InstanceName(id) => {
                w.write_i32(10);
                w.write_i16(*id as i16);
            }
            // `addPcName` — the resurrection proposal's `$c1`.
            SmParam::PlayerName(s) => {
                w.write_i32(12);
                w.write_string(s);
            }
            SmParam::SysString(id) => {
                w.write_i32(13);
                w.write_i16(*id as i16);
            }
            SmParam::ClassId(id) => {
                w.write_i32(15);
                w.write_i16(*id as i16);
            }
            SmParam::Popup {
                target,
                attacker,
                damage,
            } => {
                w.write_i32(16);
                w.write_i32(*target);
                w.write_i32(*attacker);
                w.write_i32(*damage);
            }
            SmParam::Byte(v) => {
                w.write_i32(20);
                w.write_u8(*v as u8);
            }
            SmParam::FactionName(id) => {
                w.write_i32(24);
                w.write_u8(*id as u8);
            }
        }
    }
    w.write_i32(time_ms);
    w.write_i32(requester_id);
    w.into_bytes()
}

/// Port of `serverpackets/ConfirmDlg` for the admin-confirm case: an
/// `S1_3` message with a single text param (the "Are you sure…?" prompt).
///
/// Wire format differs from `SystemMessage`: the message id and parameter
/// count are 32-bit, each param's type tag is 32-bit (here `TYPE_TEXT` = 0),
/// and the packet ends with `time` then `requesterId` (both 0 for admin
/// confirms — no auto-decline timer, no requester object).
pub fn confirm_dlg_text(text: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::CONFIRM_DLG);
    w.write_i32(S1_3_MESSAGE_ID);
    w.write_i32(1); // parameter count
    w.write_i32(0); // TYPE_TEXT
    w.write_string(text);
    w.write_i32(0); // time
    w.write_i32(0); // requesterId
    w.into_bytes()
}
