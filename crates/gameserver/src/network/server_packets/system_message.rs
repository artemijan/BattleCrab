//! `SystemMessage` packet, its parameter types, and the `SystemMessageId`
//! constants the handlers emit.

use commons::network::PacketWriter;

use super::opcodes;

/// The `SystemMessageId` constants the cast pipeline sends (Java's enum has
/// ~6800 — added as handlers need them; the zero-parameter welcome message
/// keeps using `enter_world::system_message`).
pub mod sm_ids {
    // `Shutdown.sendServerQuit`.
    pub const THE_SERVER_WILL_BE_SHUT_DOWN_IN_S1_SEC_PLEASE_FIND_A_SAFE_PLACE_TO_LOG_OUT: i16 = 1;
    // Class transfer (Essence `setPlayerClass`, `UseItem`).
    pub const CONGRATULATIONS_YOU_VE_COMPLETED_THE_CLASS_CHANGE: i16 = 1308;
    pub const CONGRATULATIONS_YOU_VE_COMPLETED_YOUR_THIRD_CLASS_TRANSFER_QUEST: i16 = 1606;
    pub const YOU_DO_NOT_MEET_THE_REQUIRED_CONDITION_TO_EQUIP_THAT_ITEM: i16 = 1518;
    // `canManipulateWithItemId` refusals.
    pub const THE_ITEM_CANNOT_BE_DROPPED_2: i16 = 2065;
    pub const THIS_ITEM_CANNOT_BE_CRYSTALLIZED: i16 = 2171;
    pub const YOU_MAY_NOT_CRYSTALLIZE_THIS_ITEM_YOUR_CRYSTALLIZATION_SKILL_LEVEL_IS_TOO_LOW: i16 =
        562;
    pub const S1_HAS_BEEN_CRYSTALLIZED: i16 = 1258;
    pub const ANGEL_NEVIT_S_DESCENT_BONUS_TIME_S1: i16 = 3277;
    // `ClassChangeManager.canCheckAction` refusals.
    pub const YOU_CAN_CHANGE_THE_CLASS_ONLY_IN_A_PEACEFUL_ZONE: i16 = 5236;
    pub const NOT_AVAILABLE_IN_COMBAT: i16 = 13363;
    pub const YOU_CANNOT_CHANGE_CLASSES_WHILE_YOU_ARE_TRANSFORMED: i16 = 3677;
    pub const YOU_CANNOT_PERFORM_THIS_ACTION_WHILE_DEAD: i16 = 13180;
    pub const YOU_CANNOT_PERFORM_THIS_ACTION_WHILE_IMMOBILIZED_PETRIFIED_PARALIZED_ETC: i16 = 13853;
    pub const YOU_CANNOT_PERFORM_THIS_ACTION_WHILE_USING_PRIVATE_WORKSHOP_OR_PRIVATE_STORE: i16 =
        7426;
    /// `Clan leader privileges have been transferred to $c1.`
    pub const CLAN_LEADER_PRIVILEGES_HAVE_BEEN_TRANSFERRED_TO_C1: i16 = 1798;
    /// `You may not log out from this location.` — `.offlineplay` on a boat
    /// or in a peace zone.
    pub const YOU_MAY_NOT_LOG_OUT_FROM_THIS_LOCATION: i16 = 778;
    /// `60 min. have passed after the death of your character, so you were
    /// disconnected from the game.` — `DisconnectAfterDeath`.
    pub const SIXTY_MIN_HAVE_PASSED_AFTER_THE_DEATH_OF_YOUR_CHARACTER_SO_YOU_WERE_DISCONNECTED_FROM_THE_GAME: i16 = 5256;
    // Mounts / wyvern
    pub const YOU_CANNOT_DISMOUNT_FROM_THIS_ELEVATION: i16 = 1158;
    pub const YOU_ARE_NOT_ALLOWED_TO_DISMOUNT_IN_THIS_LOCATION: i16 = 1385;
    pub const YOU_MAY_ONLY_RIDE_A_WYVERN_WHILE_YOU_ARE_RIDING_A_STRIDER: i16 = 1249;
    /// `$s1 has been unequipped.` — the mount disarm.
    pub const S1_UNEQUIPPED: i16 = 417;
    /// `The equipment, +$s1 $s2, has been removed.` — enchanted variant.
    pub const S1_S2_UNEQUIPPED: i16 = 1064;
    pub const YOU_MAY_CREATE_UP_TO_48_MACROS: i16 = 797;
    pub const INVALID_MACRO_REFER_TO_THE_HELP_FILE_FOR_INSTRUCTIONS: i16 = 810;
    pub const MACRO_DESCRIPTIONS_MAY_CONTAIN_UP_TO_32_CHARACTERS: i16 = 837;
    pub const ENTER_THE_NAME_OF_THE_MACRO: i16 = 838;
    // User commands (`/time`, `/partyinfo`, `/channelinfo`, …) — G15.5 tail.
    /// `The current time is $s1:$s2.` (day) and its night variant.
    pub const THE_CURRENT_TIME_IS_S1_S2: i16 = 927;
    pub const THE_CURRENT_TIME_IS_S1_S2_NIGHT: i16 = 928;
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
    pub const ONLY_A_NOBLE_CLAN_LEADER_CAN_VIEW_THE_SIEGE_STATUS: i16 = 1694;
    pub const COMMAND_AVAILABLE_AFTER_THE_2ND_CLASS_TRANSFER: i16 = 1674;
    pub const THIS_DUNGEON_WILL_EXPIRE_IN_S1_MIN_YOU_WILL_BE_FORCED_OUT_OF_THE_DUNGEON_WHEN_THE_TIME_EXPIRES: i16 = 2106;
    pub const FOR_THE_CURRENT_OLYMPIAD_YOU_HAVE_PARTICIPATED: i16 = 1673;
    pub const THE_MATCHES_THIS_WEEK_ARE_ALL_CLASS_BATTLES: i16 = 3261;
    pub const C1_S_BIRTHDAY_IS_S3_S4_S2: i16 = 2450;
    // `/mount` — the strider gate ladder (Java `Player.mountPlayer`).
    pub const A_HUNGRY_STRIDER_CANNOT_BE_MOUNTED_OR_DISMOUNTED: i16 = 1008;
    pub const A_STRIDER_CANNOT_BE_RIDDEN_WHEN_DEAD: i16 = 1009;
    pub const A_DEAD_STRIDER_CANNOT_BE_RIDDEN: i16 = 1010;
    pub const A_STRIDER_IN_BATTLE_CANNOT_BE_RIDDEN: i16 = 1011;
    pub const A_STRIDER_CANNOT_BE_RIDDEN_WHILE_IN_BATTLE: i16 = 1012;
    pub const A_STRIDER_CAN_BE_RIDDEN_ONLY_WHEN_STANDING: i16 = 1013;
    /// "You cannot transform while sitting."
    pub const YOU_CANNOT_TRANSFORM_WHILE_SITTING: i16 = 2283;
    /// "You cannot use actions and skills while the character is sitting." —
    /// `Player.useMagic`'s `_waitTypeSitting` refusal, the blanket "stand up
    /// first" line rather than the transform-specific one above.
    pub const YOU_CANNOT_USE_ACTIONS_AND_SKILLS_WHILE_THE_CHARACTER_IS_SITTING: i16 = 31;
    /// "You cannot open a Private Store here." — `canOpenPrivateStore`'s
    /// `Custom/PrivateStoreRange.ini` spacing rule.
    pub const YOU_CANNOT_OPEN_A_PRIVATE_STORE_HERE: i16 = 1296;
    /// "Observation is only possible during a siege."
    pub const OBSERVATION_IS_ONLY_POSSIBLE_DURING_A_SIEGE: i16 = 780;
    /// "You may not observe a siege with a servitor summoned."
    pub const YOU_MAY_NOT_OBSERVE_A_SIEGE_WITH_A_SERVITOR_SUMMONED: i16 = 782;
    /// "You are too high to perform this action. Please lower your altitude and
    /// try again." — `CanUntransform`'s refusal for a rider outside a
    /// `LandingZone`.
    pub const YOU_ARE_TOO_HIGH_TO_PERFORM_THIS_ACTION: i16 = 2721;
    /// "You can't build headquarters here." — `BuildCampSkillCondition`'s
    /// `isInsideZone(ZoneId.HQ)` gate, the only one of its branches with a
    /// message of its own.
    pub const YOU_CAN_T_BUILD_HEADQUARTERS_HERE: i16 = 290;
    /// "You can't fish here." — `Fishing.castLine` with no FishingZone/WaterZone.
    pub const YOU_CAN_T_FISH_HERE: i16 = 1457;
    /// `Fishing.castLine`/`stopFishing(PLAYER_CANCEL)`.
    pub const YOUR_ATTEMPT_AT_FISHING_HAS_BEEN_CANCELLED: i16 = 1458;
    pub const YOU_MUST_PUT_BAIT_ON_YOUR_HOOK_BEFORE_YOU_CAN_FISH: i16 = 1454;
    /// `PremiumOnlyFishing` refusing a non-premium player.
    pub const YOU_CANNOT_FISH_AS_YOU_DO_NOT_MEET_THE_REQUIREMENTS: i16 = 4303;
    /// Premium-only bait on a non-premium player.
    pub const FAILED_PLEASE_TRY_AGAIN_USING_THE_CORRECT_BAIT: i16 = 4212;
    pub const YOU_DO_NOT_MEET_THE_FISHING_LEVEL_REQUIREMENTS: i16 = 4313;
    pub const YOU_DO_NOT_HAVE_A_FISHING_ROD: i16 = 1453;
    pub const YOU_CANNOT_FISH_WHILE_RIDING_AS_A_PASSENGER_OF_A_BOAT_OR_TRANSFORMED: i16 = 1456;
    pub const YOU_CANNOT_FISH_WHILE_USING_A_RECIPE_BOOK_PRIVATE_WORKSHOP_OR_PRIVATE_STORE: i16 =
        1638;
    pub const YOU_CANNOT_FISH_WHILE_UNDER_WATER: i16 = 1455;
    pub const YOU_CAST_YOUR_LINE_AND_START_TO_FISH: i16 = 1461;
    /// `stopFishing(PLAYER_STOP)` — the auto-fish button switched off.
    pub const YOU_REEL_YOUR_LINE_IN_AND_STOP_FISHING: i16 = 1460;
    pub const THE_BAIT_HAS_BEEN_LOST_BECAUSE_THE_FISH_GOT_AWAY: i16 = 1452;
    /// `Player.checkUseMagicConditions`: any skill while fishing.
    pub const ONLY_FISHING_SKILLS_MAY_BE_USED_AT_THIS_TIME: i16 = 1448;
    pub const YOU_ARE_TOO_FAR_AWAY_FROM_YOUR_MOUNT_TO_RIDE: i16 = 1846;
    /// "You are out of feed. Mount status canceled." — the mount feed task's
    /// force-dismount when the gauge empties.
    pub const YOU_ARE_OUT_OF_FEED_MOUNT_STATUS_CANCELED: i16 = 1248;
    /// `That character does not exist.` — the freight send with no other
    /// character on the account.
    pub const THAT_CHARACTER_DOES_NOT_EXIST: i16 = 873;
    pub const YOU_HAVE_NOT_DEPOSITED_ANY_ITEMS_IN_YOUR_WAREHOUSE: i16 = 282;
    // Augment window confirm steps (row 11).
    /// `This is not a suitable item.`
    pub const THIS_IS_NOT_A_SUITABLE_ITEM: i16 = 1960;
    /// `Augmentation removal can only be done on an augmented item.`
    pub const AUGMENTATION_REMOVAL_ONLY_ON_AN_AUGMENTED_ITEM: i16 = 1964;
    pub const ONCE_AN_ITEM_IS_AUGMENTED_IT_CANNOT_BE_AUGMENTED_AGAIN: i16 = 1970;
    pub const YOU_CANNOT_AUGMENT_ITEMS_WHILE_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP_IS_IN_OPERATION:
        i16 = 1972;
    pub const YOU_CANNOT_AUGMENT_ITEMS_WHILE_DEAD: i16 = 1974;
    pub const YOU_CANNOT_AUGMENT_ITEMS_WHILE_ENGAGED_IN_TRADE_ACTIVITIES: i16 = 1975;
    pub const YOU_CANNOT_AUGMENT_ITEMS_WHILE_PARALYZED: i16 = 1976;
    pub const YOU_CANNOT_AUGMENT_ITEMS_WHILE_FISHING: i16 = 1977;
    pub const YOU_CANNOT_AUGMENT_ITEMS_WHILE_SITTING: i16 = 1978;
    /// `Gemstone quantity is incorrect.`
    pub const GEMSTONE_QUANTITY_IS_INCORRECT: i16 = 1961;
    /// `Augmentation failed due to inappropriate conditions.`
    pub const AUGMENTATION_FAILED_DUE_TO_INAPPROPRIATE_CONDITIONS: i16 = 2001;
    /// `Augmentation requirements are not fulfilled.` (Essence
    /// `RequestExAddEnchantScrollItem` refusals.)
    pub const AUGMENTATION_REQUIREMENTS_ARE_NOT_FULFILLED: i16 = 355;
    // Datapack transfer restrictions (`is_dropable` / `is_tradable` /
    // `is_destroyable`), the refusals Java's item handlers send.
    /// `That item cannot be discarded.` (Java `RequestDropItem`.)
    pub const THAT_ITEM_CANNOT_BE_DISCARDED: i16 = 729;
    pub const AUGMENTED_ITEMS_CANNOT_BE_DROPPED: i16 = 2011;
    /// `You cannot discard something that far away from you.` — the drop
    /// location the client asked for is outside `RequestDropItem`'s 150/50 box.
    pub const YOU_CANNOT_DISCARD_SOMETHING_THAT_FAR_AWAY_FROM_YOU: i16 = 151;
    /// `While operating a private store or workshop, you cannot discard,
    /// destroy, or trade an item.`
    pub const WHILE_OPERATING_A_PRIVATE_STORE_OR_WORKSHOP_YOU_CANNOT_DISCARD_DESTROY_OR_TRADE_AN_ITEM: i16 = 1065;
    /// `You cannot do that while fishing.` (Java's `_2` variant.)
    pub const YOU_CANNOT_DO_THAT_WHILE_FISHING_2: i16 = 1470;
    /// `You cannot do that while fishing.` — Java's `_3` variant, same text on
    /// the next id. `SocialAction.useSocial` sends this one.
    pub const YOU_CANNOT_DO_THAT_WHILE_FISHING_3: i16 = 1471;
    pub const YOU_CANNOT_USE_QUEST_ITEMS: i16 = 148;
    /// `That item cannot be discarded or exchanged.` — the `TYPE2_QUEST` gate.
    pub const THAT_ITEM_CANNOT_BE_DISCARDED_OR_EXCHANGED: i16 = 603;
    /// `You cannot destroy or crystallize items while enchanting attributes.`
    /// — Java's `hasItemRequest()` refusal (an open enchant window).
    pub const YOU_CANNOT_DESTROY_OR_CRYSTALLIZE_ITEMS_WHILE_ENCHANTING_ATTRIBUTES: i16 = 4148;
    /// `This item cannot be traded or sold.` (Java's trade/store/mail refusal.)
    pub const THIS_ITEM_CANNOT_BE_TRADED_OR_SOLD: i16 = 99;
    /// `Another enchantment is in progress. Please complete the previous
    /// task, then try again` — the blessing scroll's `hasItemRequest()`
    /// refusal.
    pub const ANOTHER_ENCHANTMENT_IS_IN_PROGRESS_PLEASE_COMPLETE_THE_PREVIOUS_TASK_THEN_TRY_AGAIN:
        i16 = 2188;
    /// `This item cannot be destroyed.` (Java `RequestDestroyItem`.)
    pub const THIS_ITEM_CANNOT_BE_DESTROYED: i16 = 98;
    // Gatekeeper teleports (G15.5 tail).
    pub const YOU_CANNOT_TELEPORT_TO_A_VILLAGE_THAT_IS_IN_A_SIEGE: i16 = 707;
    pub const YOU_CANNOT_TELEPORT_WHILE_IN_POSSESSION_OF_A_WARD: i16 = 2778;
    // The client teleport window (E9).
    pub const YOU_CANNOT_TELEPORT_WHILE_IN_COMBAT: i16 = 5242;
    pub const DEAD_CHARACTERS_CANNOT_USE_TELEPORTATION: i16 = 5243;
    pub const YOU_CANNOT_TELEPORT_RIGHT_NOW: i16 = 7175;
    pub const THERE_ARE_NOT_ENOUGH_L_COINS: i16 = 13090;
    pub const TELEPORTATION_LIMIT_FOR_THE_COORDINATES_RECEIVED_IS_REACHED: i16 = 13182;
    pub const LOCATION_CANNOT_BE_SHARED_SINCE_THE_CONDITIONS_ARE_NOT_MET: i16 = 13188;
    pub const YOU_CANNOT_TELEPORT_TO_YOURSELF: i16 = 13353;
    // Time-limited hunting zones.
    pub const YOU_CANNOT_TELEPORT_IN_BATTLE: i16 = 7166;
    pub const THE_HUNTING_ZONE_S_USE_TIME_HAS_EXPIRED_SO_YOU_WERE_MOVED_OUTSIDE: i16 = 13012;
    pub const THE_TIME_FOR_HUNTING_IN_THIS_ZONE_EXPIRES_IN_S1_MIN_PLEASE_ADD_MORE_TIME: i16 = 13016;
    // Manor (G26). The ids come from `SystemMessageId.java`'s `@ClientString`
    // annotations — earlier manor slices assumed they weren't available here.
    /// `The manor information has been updated.`
    pub const THE_MANOR_INFORMATION_HAS_BEEN_UPDATED: i16 = 884;
    /// `You do not have enough funds in the clan warehouse for the Manor to operate.`
    pub const NOT_ENOUGH_FUNDS_IN_CLAN_WAREHOUSE_FOR_MANOR: i16 = 935;
    /// `This seed may not be sown here.`
    pub const THIS_SEED_MAY_NOT_BE_SOWN_HERE: i16 = 872;
    /// `A manor cannot be set up between 4:30 am and 8 pm.`
    pub const A_MANOR_CANNOT_BE_SET_UP_BETWEEN_4_30_AM_AND_8_PM: i16 = 1675;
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
    pub const YOU_HAVE_EQUIPPED_YOUR_S1: i16 = 49;
    /// `Equipped +$s1 $s2.` — the staged craft's per-grab line.
    pub const EQUIPPED_S1_S2: i16 = 368;
    /// `There are no communities in my clan. Clan communities are allowed for
    /// clans with skill levels of 2 and higher.`
    pub const NO_CLAN_COMMUNITY_UNDER_LEVEL_2: i16 = 1050;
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
    pub const S1_HAS_S2_MINUTE_S_OF_USAGE_TIME_REMAINING: i16 = 1814;
    pub const S2_WAS_DROPPED_IN_THE_S1_REGION: i16 = 1815;
    pub const THE_OWNER_OF_S2_HAS_APPEARED_IN_THE_S1_REGION: i16 = 1816;
    pub const S2_S_OWNER_HAS_LOGGED_INTO_THE_S1_REGION: i16 = 1817;
    pub const S1_HAS_DISAPPEARED: i16 = 1818;
    pub const C1_DOES_NOT_MEET_THE_PARTICIPATION_REQUIREMENTS_THE_OWNER_OF_S2_CANNOT_PARTICIPATE_IN_THE_OLYMPIAD: i16 = 1750;
    pub const SHOUT_AND_TRADE_CHATTING_CANNOT_BE_USED_WHILE_POSSESSING_A_CURSED_WEAPON: i16 = 2085;
    // Castle sieges (`//castlemanage`)
    // The registration-refusal block is contiguous (anchored by the already-
    // ported 638) in the Interlude systemmsg table.
    pub const ONLY_CLANS_OF_LEVEL_3_OR_ABOVE_MAY_REGISTER_FOR_A_CASTLE_SIEGE: i16 = 636;
    pub const CANNOT_BE_SUMMONED_IN_THIS_LOCATION: i16 = 650;
    pub const CASTLE_OWNING_CLANS_ARE_AUTOMATICALLY_REGISTERED_ON_THE_DEFENDING_SIDE: i16 = 688;
    pub const YOU_HAVE_ALREADY_REQUESTED_A_CASTLE_SIEGE: i16 = 638;
    pub const A_CLAN_THAT_OWNS_A_CASTLE_CANNOT_PARTICIPATE_IN_ANOTHER_SIEGE: i16 = 689;
    pub const NO_MORE_REGISTRATIONS_MAY_BE_ACCEPTED_FOR_THE_ATTACKER_SIDE: i16 = 648;
    pub const NO_MORE_REGISTRATIONS_MAY_BE_ACCEPTED_FOR_THE_DEFENDER_SIDE: i16 = 649;
    /// `S1_HAS_ANNOUNCED_THE_NEXT_CASTLE_SIEGE_TIME` — the Interlude id for the
    /// owner's `RequestSetCastleSiegeTime` announcement.
    pub const S1_HAS_ANNOUNCED_THE_NEXT_CASTLE_SIEGE_TIME: i16 = 292;
    /// `THE_REGISTRATION_TERM_FOR_S1_HAS_ENDED` (`@ClientString(id = 293)`) —
    /// broadcast when the siege auto-task closes attacker/defender registration.
    pub const THE_REGISTRATION_TERM_FOR_S1_HAS_ENDED: i16 = 293;
    /// `@ClientString(id = 295)`: a siege with no attackers, the castle owned.
    pub const S1_S_SIEGE_WAS_CANCELLED_BECAUSE_THERE_WERE_NO_CLANS_THAT_PARTICIPATED: i16 = 295;
    /// `@ClientString(id = 846)`: a siege with no attackers, the castle unowned.
    pub const THE_SIEGE_OF_S1_HAS_BEEN_CANCELLED_DUE_TO_LACK_OF_INTEREST: i16 = 846;
    /// `@ClientString(id = 4397)`: Gludio takes only level 3-4 clans.
    pub const ONLY_LEVEL_3_4_CLANS_CAN_PARTICIPATE_IN_CASTLE_SIEGE: i16 = 4397;
    pub const THE_S1_SIEGE_HAS_STARTED: i16 = 711;
    pub const THE_S1_SIEGE_HAS_FINISHED: i16 = 712;
    pub const CLAN_S1_IS_VICTORIOUS_OVER_S2_S_CASTLE_SIEGE: i16 = 291;
    pub const THE_SIEGE_OF_S1_HAS_ENDED_IN_A_DRAW: i16 = 856;
    // Clan admin (`//pledge`, `//give_clan_skills`)
    pub const S1_IS_NOT_A_CLAN_LEADER: i16 = 9;
    pub const THE_TARGET_MUST_BE_A_CLAN_MEMBER: i16 = 234;
    /// "Your title has been changed." — `RequestGiveNickName`'s success, sent
    /// to the *recipient* rather than the granter.
    pub const YOUR_TITLE_HAS_BEEN_CHANGED: i16 = 214;
    /// "Your clan has added $s1 point(s) to its Clan Reputation." — the
    /// member-level-up grant (`LevelUp…ReputationScore`).
    pub const YOUR_CLAN_HAS_ADDED_S1_POINTS_TO_ITS_CLAN_REPUTATION: i16 = 1781;
    /// "A player can only be granted a title if the clan is level 3 or above."
    pub const A_PLAYER_CAN_ONLY_BE_GRANTED_A_TITLE_IF_CLAN_LEVEL_3: i16 = 271;
    pub const THE_CLAN_SKILL_S1_HAS_BEEN_ADDED: i16 = 1788;
    pub const CLAN_HAS_DISPERSED: i16 = 193;
    pub const YOUR_CLAN_S_LEVEL_HAS_INCREASED: i16 = 274;
    pub const NOW_THAT_YOUR_CLAN_LEVEL_IS_ABOVE_LEVEL_5_IT_CAN_ACCUMULATE_CLAN_REPUTATION: i16 =
        1771;
    // Quests (G11): "earned" for quest gives, vs the loot "obtained" trio.
    pub const YOU_HAVE_OBTAINED_S1_ADENA_2: i16 = 52;
    pub const YOU_HAVE_EARNED_S2_S1_S: i16 = 53;
    pub const YOU_HAVE_EARNED_S1: i16 = 54;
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
    // Multisell (G30): the enchanted-product ack and the ingredient-shortfall
    // message.
    pub const YOU_HAVE_OBTAINED_S1_S2_2: i16 = 371;
    pub const YOU_NEED_S2_S1_S: i16 = 2961;
    // `MultiSellChoose`'s special-ingredient and enchanted-ingredient legs.
    pub const REQUIRED_S1: i16 = 2960;
    pub const YOU_DO_NOT_HAVE_ENOUGH_REPUTATION_POINTS: i16 = 2327;
    pub const NOT_ENOUGH_RAID_POINTS: i16 = 4211;
    pub const YOU_DO_NOT_HAVE_ENOUGH_ABUNDANCE_POINTS: i16 = 1710;
    pub const YOU_CONSUMED_S1_RAID_POINTS: i16 = 4209;
    pub const YOU_HAVE_OBTAINED_S1_ADENA: i16 = 28;
    pub const YOU_HAVE_OBTAINED_S1_X_S2: i16 = 29;
    pub const YOU_HAVE_OBTAINED_S1: i16 = 30;
    /// "You have obtained a +$s1 $s2." — the enchant-carrying grant message
    /// (`Restoration`/`RestorationRandom` when the created item is enchanted).
    pub const YOU_HAVE_OBTAINED_S1_S2: i16 = 369;
    // Item use (G14): `ExtractableItems` (pack/box unpacking).
    pub const FAILED_TO_CHANGE_THE_ITEM: i16 = 1669;
    /// `ExtractableItems`' bag gate (`isInventoryUnder80(false)`).
    /// `ExtractableItems`' PC point product.
    pub const YOU_HAVE_RECEIVED_S1_POINT_S_AS_A_DAILY_REWARD_FOR_USING_BLESSING_OF_ABUNDANCE: i16 =
        2393;
    pub const NOT_ENOUGH_SPACE_IN_INVENTORY_UNABLE_TO_PROCESS_THIS_REQUEST_UNTIL_YOUR_INVENTORY_S_WEIGHT_IS_LESS_THAN_80_AND_SLOT_COUNT_IS_LESS_THAN_90_OF_CAPACITY: i16 = 5215;
    pub const YOUR_INVENTORY_IS_FULL: i16 = 129;
    // Clan-hall lease (G24) — broadcast to the owning clan's online members.
    /// `Payment for your clan hall has not been made. Please make payment to
    /// your clan warehouse by $s1 tomorrow.` — takes the lease as an `Int`.
    pub const PAYMENT_FOR_YOUR_CLAN_HALL_HAS_NOT_BEEN_MADE: i16 = 1051;
    /// `The clan hall fee is one week overdue; therefore the clan hall
    /// ownership has been revoked.`
    pub const THE_CLAN_HALL_FEE_IS_ONE_WEEK_OVERDUE: i16 = 1052;
    // Castle-siege registration refusals (G24). Java sends one of these from
    // `Siege.checkIfCanRegister`, plus the dissolution guard in
    // `RequestJoinSiege` itself.
    /// `The deadline to register for the siege of $s1 has passed.` — takes a
    /// `CastleName` parameter.
    pub const THE_DEADLINE_TO_REGISTER_FOR_THE_SIEGE_OF_S1_HAS_PASSED: i16 = 845;
    pub const THIS_IS_NOT_THE_TIME_FOR_SIEGE_REGISTRATION: i16 = 660;
    pub const YOU_CANNOT_REGISTER_AS_AN_ATTACKER_BECAUSE_YOU_ARE_IN_AN_ALLIANCE_WITH_THE_CASTLE_OWNING_CLAN: i16 = 690;
    pub const YOUR_APPLICATION_HAS_BEEN_DENIED_BECAUSE_YOU_HAVE_ALREADY_SUBMITTED_A_REQUEST_FOR_ANOTHER_CASTLE_SIEGE: i16 = 639;
    pub const YOUR_CLAN_MAY_NOT_REGISTER_TO_PARTICIPATE_IN_A_SIEGE_WHILE_UNDER_A_GRACE_PERIOD_OF_THE_CLAN_S_DISSOLUTION: i16 = 1114;

    /// `The distance is too far and so the casting has been cancelled.`
    pub const THE_DISTANCE_IS_TOO_FAR_AND_SO_THE_CASTING_HAS_BEEN_CANCELLED: i16 = 748;
    /// `You have exceeded the weight limit.` — the bulk-purchase weight refusal.
    pub const YOU_HAVE_EXCEEDED_THE_WEIGHT_LIMIT: i16 = 422;
    pub const YOU_HAVE_AVOIDED_C1_S_ATTACK: i16 = 42;
    pub const YOU_HAVE_MISSED: i16 = 43;
    pub const CRITICAL_HIT: i16 = 44;
    pub const YOUR_LEVEL_HAS_INCREASED: i16 = 96;
    /// Java `SystemMessage(String)` / `Player.sendMessage(String)` — a bare
    /// `$s1` text line (`SystemMessageId.S1_2`).
    pub const S1_TEXT: i16 = 1987;
    /// "$c1 has resisted your $s2." — a debuff failed its landing roll
    /// (`Formulas.calcEffectSuccess`). Params: `[Text(targetName), SkillName]`.
    pub const C1_HAS_RESISTED_YOUR_S2: i16 = 139;
    /// "Drain was only 50% successful." — `calcMagicDam`'s half-damage branch
    /// on an HP-drain skill.
    pub const DRAIN_WAS_ONLY_50_SUCCESSFUL: i16 = 156;
    /// "You resisted $c1's drain." — shown to a *player target* that resisted
    /// an incoming drain. Params: `[Text(casterName)]`.
    pub const YOU_RESISTED_C1_S_DRAIN: i16 = 157;
    /// "Your attack has failed." — `calcMagicDam`'s half-damage branch on a
    /// non-drain magic skill.
    pub const YOUR_ATTACK_HAS_FAILED: i16 = 158;
    /// "You resisted $c1's magic." — shown to a *player target* that resisted
    /// an incoming spell. Params: `[Text(casterName)]`.
    pub const YOU_RESISTED_C1_S_MAGIC: i16 = 159;
    pub const YOU_HAVE_ACQUIRED_S1_XP: i16 = 45;
    pub const YOU_HAVE_ACQUIRED_S1_SP: i16 = 331;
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
    pub const YOU_NEED_S2_MORE_S1_S: i16 = 854;
    pub const YOU_FAILED_AT_MIXING_THE_ITEM: i16 = 719;
    pub const S1_DISAPPEARED: i16 = 302;
    /// `Incorrect item count.` — two ids with the same text: 347 is the
    /// soul crystal extraction's, 351 `Player.destroyItem`'s.
    pub const INCORRECT_ITEM_COUNT: i16 = 347;
    pub const INCORRECT_ITEM_COUNT_2: i16 = 351;
    pub const ATTRIBUTE_ITEM_USAGE_HAS_BEEN_CANCELLED: i16 = 2145;
    pub const S1_THE_ITEM_S_TEMPORARY_APPEARANCE_HAS_BEEN_RESET: i16 = 4113;
    pub const S1_S2_THE_ITEM_S_TEMPORARY_APPEARANCE_HAS_BEEN_RESET: i16 = 4117;
    pub const YOU_CANNOT_DO_THAT_WHILE_IN_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP: i16 = 4217;
    pub const YOU_CANNOT_USE_THIS_SYSTEM_DURING_TRADING_PRIVATE_STORE_AND_WORKSHOP_SETUP: i16 =
        6083;
    pub const APPEARANCE_MODIFICATION_OR_RESTORATION_IN_PROGRESS_PLEASE_TRY_AGAIN_AFTER_COMPLETING_THIS_TASK: i16 = 6084;
    pub const THIS_ITEM_CANNOT_BE_MODIFIED_OR_RESTORED: i16 = 6092;
    pub const THIS_ITEM_CANNOT_BE_EXTRACTED: i16 = 6093;
    pub const THIS_ITEM_DOES_NOT_MEET_REQUIREMENTS: i16 = 6094;
    pub const YOU_CANNOT_MODIFY_AS_YOU_DO_NOT_HAVE_ENOUGH_ADENA: i16 = 6099;
    pub const YOU_CANNOT_EXTRACT_FROM_ITEMS_THAT_ARE_HIGHER_GRADE_THAN_ITEMS_TO_BE_MODIFIED: i16 =
        6102;
    pub const YOU_CANNOT_MODIFY_OR_RESTORE_NO_GRADE_ITEMS: i16 = 6103;
    pub const WEAPONS_ONLY: i16 = 6104;
    pub const ARMOR_ONLY: i16 = 6105;
    pub const YOU_CANNOT_EXTRACT_FROM_A_MODIFIED_ITEM: i16 = 6106;
    pub const HEAD_ACCESSORIES_ONLY: i16 = 6110;
    pub const YOU_CANNOT_RESTORE_ITEMS_THAT_HAVE_NOT_BEEN_MODIFIED: i16 = 6112;
    pub const YOU_CANNOT_MODIFY_AN_EQUIPPED_ITEM_INTO_THE_APPEARANCE_OF_AN_UNEQUIPPABLE_ITEM_PLEASE_CHECK_RACE_GENDER_RESTRICTIONS_YOU_CAN_MODIFY_THE_APPEARANCE_IF_YOU_UNEQUIP_THE_ITEM: i16 = 6128;
    pub const S1_HAS_DECLINED_BECOMING_YOUR_MENTEE: i16 = 3699;
    pub const YOU_HAVE_DECLINED_S1_S_MENTORING_OFFER: i16 = 3700;
    pub const S1_S_S2_ATTRIBUTE_HAS_BEEN_REMOVED: i16 = 2176;
    pub const S1_S2_S_S3_ATTRIBUTE_HAS_BEEN_REMOVED: i16 = 2177;
    pub const S2_POWER_HAS_BEEN_REMOVED_FROM_S1_S3_RESISTANCE_IS_DECREASED: i16 = 3152;
    pub const YOU_DO_NOT_HAVE_ENOUGH_FUNDS_TO_CANCEL_THIS_ATTRIBUTE: i16 = 3156;
    pub const S3_POWER_HAS_BEEN_REMOVED_FROM_S1_S2_S4_RESISTANCE_IS_DECREASED: i16 = 3160;
    pub const S1_S_S2_ATTRIBUTE_HAS_SUCCESSFULLY_CHANGED_TO_S3_ATTRIBUTE: i16 = 3668;
    /// The limit shop's level gate.
    pub const YOUR_LEVEL_CANNOT_PURCHASE_THIS_ITEM: i16 = 6129;
    // Special craft (`RequestPurchaseLimitCraftItem`).
    pub const YOU_HAVE_NO_LIMITED_CRAFT_ATTEMPTS_LEFT: i16 = 13864;
    pub const FAILED_TO_BUY_PLEASE_REFRESH_AND_TRY_AGAIN: i16 = 13681;
    pub const THIS_IS_NOT_A_VALID_COMBINATION: i16 = 4221;
    pub const THE_ITEM_ENCHANTMENT_ERROR_PLEASE_TRY_AGAIN: i16 = 7188;
    /// The collection window.
    pub const S1_COLLECTION_IS_COMPLETE: i16 = 13316;
    pub const THIS_ITEM_CANNOT_BE_ADDED_TO_YOUR_COLLECTION: i16 = 13411;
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
    pub const SHOUT_CHAT_CANNOT_BE_USED_BELOW_LEVEL_S1: i16 = 4104;
    pub const GENERAL_CHAT_CANNOT_BE_USED_BELOW_LEVEL_S1: i16 = 4106;
    pub const WHISPER_CANNOT_BE_INITIATED_BELOW_LEVEL_S1: i16 = 4107;
    /// `ChatTrade`'s hard-coded level-20 refusal.
    pub const TRADE_CHAT_CANNOT_BE_USED_BELOW_LEVEL_S1: i16 = 4105;
    /// `Instance.onDeath`'s eject warning.
    pub const IF_YOU_ARE_NOT_RESURRECTED_WITHIN_S1_MINUTES_YOU_WILL_BE_EXPELLED: i16 = 3147;
    /// "Summoning your pet…" — the pet-manager evolve/restore flows (G29).
    pub const SUMMONING_YOUR_PET: i16 = 547;
    pub const S2_S1_S_DISAPPEARED: i16 = 301;
    pub const WHILE_YOU_ARE_ENGAGED_IN_COMBAT_YOU_CANNOT_OPERATE_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP: i16 = 1135;
    /// "The purchase price is higher than the amount of money that you have and
    /// so you cannot open a personal store."
    pub const THE_PURCHASE_PRICE_IS_HIGHER_THAN_YOUR_MONEY: i16 = 720;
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
    /// `BuffInfo` start/finish messages.
    pub const S1_HAS_WORN_OFF: i16 = 92;
    pub const YOU_FEEL_THE_S1_EFFECT: i16 = 110;
    pub const S1_HAS_BEEN_ABORTED: i16 = 335;
    pub const THE_EFFECT_OF_S1_HAS_BEEN_REMOVED: i16 = 749;
    pub const S1_IS_NOT_AVAILABLE_REUSE: i16 = 48;
    pub const INVALID_TARGET: i16 = 109;
    pub const THAT_NAME_CANNOT_BE_USED: i16 = 752;
    pub const YOU_CANNOT_GET_THE_SPECIAL_ITEM_AS_YOUR_INVENTORY_IS_FILLED_FOR_MORE_THAN_95: i16 =
        2333;
    pub const THERE_ARE_NO_MORE_DIMENSIONAL_ITEMS_TO_BE_FOUND: i16 = 2335;
    pub const ITEMS_FROM_GAME_ASSISTANTS_CANNOT_BE_EXCHANGED: i16 = 2376;
    pub const INCORRECT_NAME_PLEASE_TRY_AGAIN: i16 = 204;
    /// Spoil / Sweeper (`Spoil`/`Sweeper` effects, `ConditionPlayerCanSweep`).
    pub const SWEEPER_FAILED_TARGET_NOT_SPOILED: i16 = 343;
    pub const IT_HAS_ALREADY_BEEN_SPOILED: i16 = 357;
    pub const THE_SPOIL_CONDITION_HAS_BEEN_ACTIVATED: i16 = 612;
    pub const THE_TARGET_HAS_BEEN_ALREADY_ROBBED: i16 = 3712;
    pub const YOU_DO_NOT_HAVE_ENOUGH_TICKETS_YOU_CANNOT_CONTINUE_THE_GAME: i16 = 6139;
    pub const YOUR_INVENTORY_IS_EITHER_FULL_OR_OVERWEIGHT: i16 = 6140;
    pub const CONGRATULATIONS_C1_HAS_OBTAINED_S2_X_S3_IN_THE_STANDARD_LUCKY_GAME: i16 = 6141;
    pub const CONGRATULATIONS_C1_HAS_OBTAINED_S2_X_S3_IN_THE_PREMIUM_LUCKY_GAME: i16 = 6142;
    pub const THIS_ACCOUNT_HAS_ALREADY_RECEIVED_A_GIFT_THE_GIFT_CAN_ONLY_BE_GIVEN_ONCE_PER_ACCOUNT: i16 =
        3289;
    /// `ItemAction`'s mercenary-ticket pickup refusal.
    pub const YOU_ARE_NOT_AUTHORIZED_TO_CHANGE_MERCENARY_POSITIONS: i16 = 654;
    /// `DoorClick`'s confirmation to a clan-hall or fortress owner.
    pub const WOULD_YOU_LIKE_TO_OPEN_THE_GATE: i16 = 1140;
    pub const WOULD_YOU_LIKE_TO_CLOSE_THE_GATE: i16 = 1141;
    pub const THERE_ARE_NO_PRIORITY_RIGHTS_ON_A_SWEEPER: i16 = 683;
    pub const THE_CORPSE_IS_TOO_OLD_THE_SKILL_CANNOT_BE_USED: i16 = 1247;
    /// `checkInventorySlotsAndWeight(…, true, true)`'s skill line after
    /// YOUR_INVENTORY_IS_FULL — the `OpSweeper` refusal.
    pub const WEIGHT_AND_VOLUME_LIMIT_HAVE_BEEN_EXCEEDED_THAT_SKILL_IS_CURRENTLY_UNAVAILABLE: i16 =
        1123;
    /// `Player.onActionRequest` — the spawn-protection window ending.
    pub const YOU_ARE_NO_LONGER_PROTECTED_FROM_AGGRESSIVE_MONSTERS: i16 = 3108;
    /// `calcShldUse`'s two messages to a shielding player: a block, and a
    /// perfect block.
    pub const YOU_VE_BLOCKED_THE_ATTACK: i16 = 111;
    pub const YOUR_EXCELLENT_SHIELD_DEFENSE_WAS_A_SUCCESS: i16 = 1281;
    pub const YOUR_REPUTATION_HAS_BEEN_CHANGED_TO_S1: i16 = 1282;
    pub const NOTHING_HAPPENED: i16 = 61;
    /// `RequestEventBalthusToken` with no coins banked.
    pub const NO_SIBI_S_COINS_AVAILABLE: i16 = 3850;
    /// `Clan.addMemberOnlineTime`/`addHuntingPoints` — a clan bonus level
    /// reached.
    pub const YOUR_CLAN_HAS_ACHIEVED_LOGIN_BONUS_LV_S1: i16 = 6826;
    /// `PlayableStat.addReputationToClanBasedOnLevel`.
    pub const CLAN_REPUTATION_POINTS_S1: i16 = 1781;
    pub const YOUR_CLAN_HAS_ACHIEVED_HUNTING_BONUS_LV_S1: i16 = 6827;
    pub const CANNOT_SEE_TARGET: i16 = 181;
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
    pub const ENCHANT_SKILL_ROUTE_CHANGE_WAS_SUCCESSFUL: i16 = 2073;
    /// "Skill enchant failed. Current level of enchant skill $s1 will remain unchanged."
    pub const SKILL_ENCHANT_FAILED_CURRENT_LEVEL_WILL_REMAIN_UNCHANGED: i16 = 2074;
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
    pub const YOU_DO_NOT_HAVE_ENOUGH_ITEMS_TO_LEARN_THIS_SKILL: i16 = 276;
    pub const YOU_DO_NOT_HAVE_ENOUGH_SP_TO_LEARN_THIS_SKILL: i16 = 278;
    pub const YOU_DO_NOT_MEET_THE_SKILL_LEVEL_REQUIREMENTS: i16 = 2208;
    /// `You have learned the skill: $s1.` — `ExAcquireSkillResult`'s success.
    pub const YOU_HAVE_LEARNED_THE_SKILL_S1: i16 = 277;
    /// `You must learn the Onyx Beast skill before you can learn further
    /// skills.`
    pub const YOU_MUST_LEARN_THE_ONYX_BEAST_SKILL_BEFORE_YOU_CAN_LEARN_FURTHER_SKILLS: i16 = 2211;
    /// `The option is unavailable when using skills.`
    pub const THE_OPTION_IS_UNAVAILABLE_WHEN_USING_SKILLS: i16 = 4690;
    /// `You cannot use the skill enhancing function in this state. …` —
    /// Java's `…_IN_THIS_STATE_YOU_CAN_ENHANCE_SKILLS_WHEN_NOT_IN_BATTLE_…`.
    pub const YOU_CANNOT_USE_THE_SKILL_ENHANCING_FUNCTION_IN_THIS_STATE: i16 = 3028;
    /// `The previous level skill has not been learned.`
    pub const THE_PREVIOUS_LEVEL_SKILL_HAS_NOT_BEEN_LEARNED: i16 = 2220;
    // Shop (G12)
    pub const YOU_DO_NOT_HAVE_ENOUGH_ADENA: i16 = 279;
    // Private store trades (`TradeList.privateStoreBuy/Sell`)
    pub const C1_PURCHASED_S2: i16 = 378;
    pub const C1_PURCHASED_S3_S2_S: i16 = 380;
    pub const YOU_HAVE_PURCHASED_S2_FROM_C1: i16 = 559;
    pub const YOU_HAVE_PURCHASED_S3_S2_S_FROM_C1: i16 = 561;
    // Offline shops (G33)
    pub const DO_YOU_WISH_TO_EXIT_THE_GAME: i16 = 125;
    pub const PRIVATE_STORE_ALREADY_CLOSED: i16 = 349;
    // Monster Race: the ticket purchase reuses `YOU_HAVE_OBTAINED_S1_S2_2`
    // (371) with `[Int(raceNum), ItemName]`; the cycle's derby lines follow.
    pub const TICKETS_ARE_NOW_AVAILABLE_FOR_MONSTER_RACE_S1: i16 = 816;
    pub const NOW_SELLING_TICKETS_FOR_MONSTER_RACE_S1: i16 = 817;
    pub const TICKET_SALES_FOR_MONSTER_RACE_S1_ARE_CLOSED: i16 = 818;
    pub const TICKETS_SALES_ARE_CLOSED_FOR_MONSTER_RACE_S1_YOU_CAN_SEE_THE_AMOUNT_OF_WIN: i16 = 819;
    pub const MONSTER_RACE_S2_WILL_BEGIN_IN_S1_MIN: i16 = 820;
    pub const MONSTER_RACE_S1_WILL_BEGIN_IN_30_SEC: i16 = 821;
    pub const MONSTER_RACE_S1_IS_ABOUT_TO_BEGIN_COUNTDOWN_IN_5_SEC: i16 = 822;
    pub const THE_RACE_BEGINS_IN_S1_SEC: i16 = 823;
    pub const THEY_RE_OFF: i16 = 824;
    pub const MONSTER_RACE_S1_IS_FINISHED: i16 = 825;
    pub const FIRST_PRIZE_GOES_TO_THE_PLAYER_IN_LANE_S1_SECOND_PRIZE_GOES_TO_THE_PLAYER_IN_LANE_S2:
        i16 = 826;
    pub const YOU_HAVE_FAILED_TO_ACQUIRE_S1_ADENA: i16 = 58;
    pub const MONSTER_RACE_PAYOUT_INFORMATION_IS_NOT_AVAILABLE_WHILE_TICKETS_ARE_BEING_SOLD: i16 =
        1044;
    pub const MONSTER_RACE_TICKETS_ARE_NO_LONGER_AVAILABLE: i16 = 1046;
    // Item auction (G30.5). `*_S1` variants take `[Long(bid)]` / `[ItemName]`.
    pub const YOUR_BID_PRICE_MUST_BE_HIGHER_THAN_THE_MINIMUM_PRICE: i16 = 677;
    pub const YOU_HAVE_SUBMITTED_A_BID_FOR_THE_AUCTION_OF_S1: i16 = 678;
    pub const YOU_HAVE_CANCELED_YOUR_BID: i16 = 679;
    pub const THERE_ARE_NO_OFFERINGS_I_OWN_OR_I_MADE_A_BID_FOR: i16 = 1883;
    pub const IT_IS_NOT_AN_AUCTION_PERIOD: i16 = 2075;
    pub const THE_HIGHEST_BID_IS_OVER_999_9_BILLION: i16 = 2076;
    pub const YOUR_BID_MUST_BE_HIGHER_THAN_THE_CURRENT_HIGHEST_BID: i16 = 2077;
    pub const YOU_DO_NOT_HAVE_ENOUGH_ADENA_FOR_THIS_BID: i16 = 2078;
    pub const YOU_CURRENTLY_HAVE_THE_HIGHEST_BID_BUT_THE_RESERVE_HAS_NOT_BEEN_MET: i16 = 2079;
    pub const YOU_WERE_OUTBID_THE_NEW_HIGHEST_BID_IS_S1_ADENA: i16 = 2080;
    pub const BIDDER_EXISTS_THE_AUCTION_TIME_HAS_BEEN_EXTENDED_BY_5_MINUTES: i16 = 2159;
    pub const BIDDER_EXISTS_AUCTION_TIME_HAS_BEEN_EXTENDED_BY_3_MINUTES: i16 = 2160;
    // Instances (G27 / Frintezza).
    pub const YOU_DO_NOT_HAVE_ENOUGH_REQUIRED_ITEMS: i16 = 701;
    // Head Accessory Display (17192).
    pub const HEAD_ACCESSORIES_ARE_NO_LONGER_SHOWN: i16 = 4167;
    pub const HEAD_ACCESSORIES_ARE_VISIBLE_FROM_NOW_ON: i16 = 4168;
    // Henna / dye patterns (G16, Essence names).
    pub const PATTERN_WAS_DELETED: i16 = 878;
    pub const YOU_CANNOT_MAKE_A_PATTERN: i16 = 899;
    pub const YOU_DO_NOT_HAVE_ENOUGH_ADENA_TO_REGISTER_THE_ITEM: i16 = 3364;
    pub const YOU_DO_NOT_HAVE_ENOUGH_L2_COINS_ADD_MORE_L2_COINS_AND_TRY_AGAIN: i16 = 6800;
    pub const NOT_ENOUGH_L2_COINS: i16 = 7113;
    pub const NOT_ENOUGH_MONEY_TO_USE_THE_FUNCTION: i16 = 13052;
    pub const ADENA_DISTRIBUTION_HAS_STARTED: i16 = 4150;
    pub const ADENA_DISTRIBUTION_HAS_BEEN_CANCELLED: i16 = 4151;
    pub const THE_ADENA_IN_POSSESSION_HAS_BEEN_DECREASED_ADENA_DISTRIBUTION_HAS_BEEN_CANCELLED:
        i16 = 4152;
    pub const THE_DISTRIBUTION_PARTICIPANTS_HAVE_CHANGED_ADENA_DISTRIBUTION_HAS_BEEN_CANCELLED:
        i16 = 4153;
    pub const YOU_CANNOT_DISTRIBUTE_ADENA_IF_YOU_ARE_NOT_A_MEMBER_OF_AN_ALLIANCE_OR_A_COMMAND_CHANNEL: i16 = 4154;
    pub const YOU_CANNOT_PROCEED_AS_YOU_ARE_NOT_AN_ALLIANCE_LEADER_OR_PARTY_LEADER: i16 = 4155;
    pub const YOU_CANNOT_PROCEED_AS_YOU_ARE_NOT_A_PARTY_LEADER: i16 = 4156;
    pub const NOT_ENOUGH_ADENA_2: i16 = 4157;
    pub const DISTRIBUTION_CANNOT_PROCEED_AS_THERE_IS_INSUFFICIENT_ADENA_FOR_DISTRIBUTION: i16 =
        4161;
    // The attendance check.
    pub const DUE_TO_A_SYSTEM_ERROR_THE_ATTENDANCE_REWARD_CANNOT_BE_RECEIVED_PLEASE_TRY_AGAIN_LATER_BY_GOING_TO_MENU_ATTENDANCE_CHECK: i16 = 6179;
    pub const YOU_CAN_GET_S1_AS_A_VIP_REWARD_FOR_USING_PA_CLICK_ON_THE_REWARD_ICON: i16 = 6181;
    pub const YOUR_VIP_RANK_IS_TOO_LOW_TO_RECEIVE_THE_REWARD: i16 = 6183;
    // The captcha.
    pub const PLEASE_ENTER_THE_AUTHENTICATION_CODE_IN_TIME_TO_CONTINUE_PLAYING: i16 = 6803;
    pub const WRONG_AUTHENTICATION_CODE_IF_YOU_ENTER_THE_WRONG_CODE_S1_TIME_S_THE_SYSTEM_WILL_QUALIFY_YOU_AS_A_PROHIBITED_SOFTWARE_USER_AND_CHARGE_A_PENALTY_ATTEMPTS_LEFT_S2: i16 = 6805;
    pub const IDENTIFICATION_COMPLETED_HAVE_A_GOOD_TIME_WITH_LINEAGE_II_THANK_YOU: i16 = 6807;
    pub const IF_A_USER_ENTERS_A_WRONG_AUTHENTICATION_CODE_3_TIMES_IN_A_ROW_OR_DOES_NOT_ENTER_THE_CODE_IN_TIME_THE_SYSTEM_WILL_QUALIFY_HIM_AS_A_RULE_BREAKER_AND_CHARGE_HIS_ACCOUNT_WITH_A_PENALTY_S1: i16 = 6808;
    // Revenge history (E11.9b).
    pub const THE_ENEMY_IS_OFFLINE_AND_CANNOT_BE_FOUND_RIGHT_NOW: i16 = 7090;
    pub const THE_CHARACTER_IS_IN_A_LOCATION_WHERE_IT_IS_IMPOSSIBLE_TO_USE_THIS_FUNCTION: i16 =
        13053;
    pub const YOU_CANNOT_USE_TELEPORT_WHILE_YOU_ARE_DEAD: i16 = 2354;
    // The Season Pass.
    pub const SAYHA_S_GRACE_SUSTENTION_EFFECT_OF_THE_SEASON_PASS_IS_ACTIVATED_AVAILABLE_SAYHA_S_GRACE_SUSTENTION_TIME_IS_BEING_CONSUMED: i16 = 6212;
    pub const UNABLE_TO_ACTIVATE_YOU_CAN_USE_SAYHA_S_GRACE_SUSTENTION_EFFECT_OF_THE_SEASON_PASS_ONLY_IF_YOU_HAVE_AT_LEAST_35_000_SAYHA_S_GRACE_POINTS: i16 = 6213;
    pub const SAYHA_S_GRACE_SUSTENTION_EFFECT_OF_THE_SEASON_PASS_HAS_BEEN_DEACTIVATED_THE_SUSTENTION_TIME_YOU_HAVE_DOES_NOT_DECREASE: i16 = 6214;
    pub const YOUR_INVENTORY_S_WEIGHT_SLOT_LIMIT_HAS_BEEN_EXCEEDED_SO_YOU_CANNOT_RECEIVE_THE_REWARD_PLEASE_FREE_UP_SOME_SPACE_AND_TRY_AGAIN: i16 = 6216;
    pub const YOU_VE_GOT_S1_SAYHA_S_GRACE_SUSTENTION_POINT_S: i16 = 6219;
    pub const CURRENTLY_UNAVAILABLE_FOR_PURCHASE_YOU_CAN_BUY_THE_SEASON_PASS_ADDITIONAL_REWARDS_ONLY_UNTIL_6_30_A_M_OF_THE_SEASON_S_LAST_DAY: i16 = 6220;
    // The ranking leader's buff zone.
    pub const YOU_CANNOT_USE_LEADER_S_POWER_HERE: i16 = 13305;
    pub const THE_RANKING_LEADER_C1_HAS_USED_LEADER_S_POWER_IN_S2: i16 = 13306;
    pub const LEADER_POWER_COOLDOWN: i16 = 13307;
    pub const NO_SPIRITS_ARE_AVAILABLE: i16 = 5106;
    pub const CHARACTERISTICS_WERE_APPLIED_SUCCESSFULLY: i16 = 5116;
    pub const RESET_THE_SELECTED_SPIRIT_S_CHARACTERISTICS_SUCCESSFULLY: i16 = 5118;
    pub const UNABLE_TO_RESET_THE_SPIRIT_ATTRIBUTES_WHILE_IN_BATTLE: i16 = 5168;
    pub const YOU_HAVE_ACQUIRED_S1_S2_ATTRIBUTE_XP: i16 = 5170;
    pub const S1_ATTRIBUTE_SPIRIT_HAS_REACHED_LV_S2: i16 = 5171;
    pub const SUCCESSFUL_ABSORPTION: i16 = 5114;
    pub const CANNOT_EVOLVE_ABSORB_EXTRACT_WHILE_USING_THE_PRIVATE_STORE_WORKSHOP: i16 = 5113;
    pub const UNABLE_TO_ABSORB_DURING_BATTLE: i16 = 5167;
    pub const YOU_HAVE_REACHED_THE_MAXIMUM_LEVEL_AND_CANNOT_ABSORB_ANY_FURTHER: i16 = 5150;
    pub const NOT_ENOUGH_INGREDIENTS_TO_ABSORB: i16 = 5149;
    pub const S1_HAS_EVOLVED_TO_LV_S2: i16 = 5109;
    pub const UNABLE_TO_EVOLVE_DURING_BATTLE: i16 = 5164;
    pub const THIS_SPIRIT_CANNOT_EVOLVE: i16 = 5165;
    pub const NOT_ENOUGH_INGREDIENTS_FOR_EVOLUTION: i16 = 5144;
    pub const NOT_ENOUGH_ATTRIBUTE_XP_FOR_EXTRACTION: i16 = 5173;
    pub const NOT_ENOUGH_MATERIALS_FOR_EXTRACTION: i16 = 5147;
    pub const S1_ATTACK_CRITICAL_IS_ACTIVATED: i16 = 5174;
    pub const S1_HAS_DEALT_S3_DAMAGE_TO_S2_S4_ATTRIBUTE_DAMAGE: i16 = 5176;
    // World exchange (E9.13)
    pub const NO_SLOTS_AVAILABLE: i16 = 2398;
    pub const NO_ITEM_FOUND: i16 = 3373;
    pub const THE_ITEM_YOU_REGISTERED_HAS_BEEN_SOLD: i16 = 3490;
    pub const THE_REGISTRATION_PERIOD_FOR_THE_ITEM_YOU_REGISTERED_HAS_EXPIRED: i16 = 3492;
    pub const ITEM_OUT_OF_STOCK: i16 = 350;
    pub const ITEM_TO_BE_TRADED_DOES_NOT_EXIST: i16 = 4010;
    /// "You have obtained +$s1 x$s2." (enchant, item).
    pub const YOU_HAVE_OBTAINED_S1_X_S2_6: i16 = 13676;
    /// "You have obtained +$s1 $s2 x$s3." (item, count, enchant).
    pub const YOU_HAVE_OBTAINED_S1_S2_X_S3: i16 = 13675;
    // Resurrection by payment (E9.14).
    /// "Not enough items."
    pub const NOT_ENOUGH_ITEMS: i16 = 6848;
    // Relic summoning (E10.1b).
    /// "An error has occurred. Please try again later."
    pub const AN_ERROR_HAS_OCCURRED_PLEASE_TRY_AGAIN_LATER: i16 = 4334;
    /// "Summon/ compound is unavailable, as you have more than 100
    /// unconfirmed dolls."
    pub const SUMMON_COMPOUND_IS_UNAVAILABLE_AS_YOU_HAVE_MORE_THAN_100_UNCONFIRMED_DOLLS: i16 =
        13911;
    /// "Failure! All items have disappeared."
    pub const FAILURE_ALL_ITEMS_HAVE_DISAPPEARED: i16 = 13924;
    /// "Auto-compounding is cancelled. Not enough money."
    pub const AUTO_COMPOUNDING_IS_CANCELLED_NOT_ENOUGH_MONEY: i16 = 13698;
    // The Aden laboratory (E10.2).
    /// "The function is unavailable."
    pub const THE_FUNCTION_IS_UNAVAILABLE: i16 = 13581;
    /// "Not working. Please try again later."
    pub const NOT_WORKING_PLEASE_TRY_AGAIN_LATER: i16 = 213;
    // Random craft (E10.3).
    /// "Craft points +$s1."
    pub const CRAFT_POINTS_S1: i16 = 13100;
    // The prison (E10.5).
    /// "Your reputation has reached $s1, you'll be teleported to the
    /// Underground Labyrinth."
    pub const YOUR_REPUTATION_HAS_REACHED_S1_YOU_LL_BE_TELEPORTED_TO_THE_UNDERGROUND_LABYRINTH:
        i16 = 13748;
    /// "You cannot use this function in the Underground Labyrinth."
    pub const YOU_CANNOT_USE_THIS_FUNCTION_IN_THE_UNDERGROUND_LABYRINTH: i16 = 13749;
    /// `ZoneType.isAffected`'s level gate, shown as a screen message.
    pub const YOU_CANNOT_ENTER_AS_YOUR_LEVEL_DOES_NOT_MEET_THE_REQUIREMENTS: i16 = 13768;
    /// "If your reputation reaches $s1 or your PK counter is $s2 or less, you
    /// will be teleported to the Underground Labyrinth."
    pub const IF_YOUR_REPUTATION_REACHES_S1_OR_YOUR_PK_COUNTER_IS_S2_OR_LESS_YOU_WILL_BE_TELEPORTED_TO_THE_UNDERGROUND_LABYRINTH: i16 = 13793;
    /// "Your reputation has reached $s1 or your PK counter is $s2 or less, so
    /// you are teleported to the Underground Labyrinth."
    pub const YOUR_REPUTATION_HAS_REACHED_S1_OR_YOUR_PK_COUNTER_IS_S2_OR_LESS_SO_YOU_ARE_TELEPORTED_TO_THE_UNDERGROUND_LABYRINTH: i16 = 13794;
    // The Orc Fortress (E10)
    /// "The fortress battle starts in $s1 min."
    pub const THE_FORTRESS_BATTLE_STARTS_IN_S1_MIN: i16 = 2088;
    /// "The fortress battle starts in $s1 sec."
    pub const THE_FORTRESS_BATTLE_STARTS_IN_S1_SEC: i16 = 2089;
    /// "Seal the Seal Tower and conquer Orc Fortress!"
    pub const SEAL_THE_SEAL_TOWER_AND_CONQUER_ORC_FORTRESS: i16 = 5508;
    /// "The fortress battle has begun."
    pub const THE_FORTRESS_BATTLE_HAS_BEGUN: i16 = 13148;
    pub const C1_HAS_ACQUIRED_THE_FLAG: i16 = 2168;
    /// "Siege Camp is under attack."
    pub const SIEGE_CAMP_IS_UNDER_ATTACK: i16 = 286;
    /// "A fortress is under attack!"
    pub const A_FORTRESS_IS_UNDER_ATTACK: i16 = 2087;
    /// "Your clan has been registered to $s1's fortress battle."
    pub const YOUR_CLAN_HAS_BEEN_REGISTERED_TO_S1_S_FORTRESS_BATTLE: i16 = 2169;
    pub const THE_FORTRESS_BATTLE_OF_S1_HAS_FINISHED: i16 = 2183;
    pub const S1_IS_VICTORIOUS_IN_THE_FORTRESS_BATTLE_OF_S2: i16 = 2184;
    pub const THE_REBEL_ARMY_RECAPTURED_THE_FORTRESS: i16 = 2276;
    pub const S1_IS_TRYING_TO_DISPLAY_THE_FLAG: i16 = 13155;
    // Skill enchant extraction (E7)
    pub const EXTRACTED_S1_S2_SUCCESSFULLY: i16 = 5111;
    pub const UNABLE_TO_EXTRACT_WHILE_IN_COMBAT_MODE: i16 = 5162;
    pub const UNABLE_TO_EXTRACT_BECAUSE_INVENTORY_IS_FULL: i16 = 5163;
    pub const THE_ENCHANTMENT_CANNOT_BE_EXTRACTED: i16 = 13992;
    // User commands (G15.5)
    /// "Current Location: $s1" — the `/loc` fallback when the map region has
    /// no `locId` message.
    pub const CURRENT_LOCATION_S1: i16 = 2361;
    pub const YOU_HAVE_EXCEEDED_THE_QUANTITY_THAT_CAN_BE_INPUTTED: i16 = 1036;
    pub const EXCHANGE_IS_SUCCESSFUL: i16 = 4358;
    pub const DISTANCE_TOO_FAR_CASTING_CANCELLED: i16 = 748;
    pub const YOUR_TARGET_IS_OUT_OF_RANGE: i16 = 22;
    pub const S1_HP_HAS_BEEN_RESTORED: i16 = 1066;
    pub const S2_HP_HAS_BEEN_RESTORED_BY_C1: i16 = 1067;
    pub const YOU_HAVE_RECOVERED_S1_CP: i16 = 1405;
    pub const YOU_HAVE_RECOVERED_S2_CP_WITH_C1_S_HELP: i16 = 1406;
    pub const M_CRITICAL: i16 = 1280;
    pub const DUE_TO_THE_ELIXIR_S_EFFECT_YOUR_STATS_S1: i16 = 13279;
    pub const THE_ELIXIR_IS_UNAVAILABLE: i16 = 13280;
    /// "Recovers HP." — `Heal` from skill 4051.
    pub const RECOVERS_HP: i16 = 25;
    /// "Congratulations. Your raid was successful."
    pub const CONGRATULATIONS_YOUR_RAID_WAS_SUCCESSFUL: i16 = 1209;
    /// "You have earned $s1 raid point(s)."
    pub const YOU_HAVE_EARNED_S1_RAID_POINTS: i16 = 1725;
    /// "You already have a pet."
    pub const YOU_ALREADY_HAVE_A_PET: i16 = 543;
    /// "You cannot summon during combat." — `SummonItems`' attacking guard.
    pub const YOU_CANNOT_SUMMON_DURING_COMBAT: i16 = 578;
    /// `CanSummonPet`'s first two refusals.
    pub const YOU_MAY_NOT_SUMMON_MULTIPLE_PETS_AT_THE_SAME_TIME: i16 = 580;
    pub const YOU_CANNOT_SUMMON_DURING_A_TRADE_OR_WHILE_USING_A_PRIVATE_STORE: i16 = 577;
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
    /// "There is not much time remaining until the pet leaves."
    pub const THERE_IS_NOT_MUCH_TIME_REMAINING_UNTIL_THE_PET_LEAVES: i16 = 2372;
    /// "The pet is now leaving."
    pub const THE_PET_IS_NOW_LEAVING: i16 = 2373;
    /// "Your pet is starving and will not obey until it gets it's food. Feed your pet!"
    pub const YOUR_PET_IS_STARVING: i16 = 3213;
    /// "Your servitor passed away." — its lifetime ran out.
    pub const YOUR_SERVITOR_PASSED_AWAY: i16 = 1520;
    /// "The pet has been killed. If you don't resurrect it within 24 hours,
    /// the pet's body will disappear along with all the pet's items."
    ///
    /// Note 1519 vs 1520: this was written as the servitor-expiry id in G29
    /// slice 1, so an expiring servitor showed *this* text instead.
    pub const THE_PET_HAS_BEEN_KILLED: i16 = 1519;
    /// "A summoned monster uses $s1." — the periodic upkeep item.
    pub const A_SUMMONED_MONSTER_USES_S1: i16 = 1029;
    /// "Since you do not have enough items to maintain the servitor's stay, the
    /// servitor has disappeared."
    pub const NOT_ENOUGH_ITEMS_TO_MAINTAIN_SERVITOR: i16 = 1142;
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
    /// "You do not have a guardian."
    pub const YOU_DO_NOT_HAVE_A_GUARDIAN: i16 = 2312;
    // `RequestChangePetName`.
    /// "The name is already in use by another guardian."
    pub const THE_NAME_IS_ALREADY_IN_USE_BY_ANOTHER_GUARDIAN: i16 = 584;
    /// "The guardian's name includes prohibited characters."
    pub const THE_GUARDIAN_S_NAME_INCLUDES_PROHIBITED_CHARACTERS: i16 = 591;
    /// "You cannot set a name for the guardian."
    pub const YOU_CANNOT_SET_A_NAME_FOR_THE_GUARDIAN: i16 = 695;
    /// "Your pet uses $s1." — the baby pets' auto-heal announcement.
    pub const YOUR_PET_USES_S1: i16 = 1018;
    /// "When your pet's hunger gauge is at 0, you cannot use your pet."
    pub const WHEN_YOUR_PETS_HUNGER_GAUGE_IS_AT_0_YOU_CANNOT_USE_YOUR_PET: i16 = 3212;
    /// "Your pet cannot carry any more items." Java declares this string
    /// twice (545 and 546); `Pet.doPickupItem` sends 545.
    pub const YOUR_PET_CANNOT_CARRY_ANY_MORE_ITEMS: i16 = 545;
    /// "The guardian's inventory is full." — `RequestGiveItemToPet`'s weight
    /// refusal.
    pub const THE_GUARDIAN_S_INVENTORY_IS_FULL: i16 = 546;
    pub const YOU_CANNOT_TRANSFER_AN_ITEM_TO_A_DEAD_GUARDIAN: i16 = 590;
    /// "You can not try those items on at the same time." — two previewed
    /// items competing for one paperdoll slot.
    pub const YOU_CAN_NOT_TRY_THOSE_ITEMS_ON_AT_THE_SAME_TIME: i16 = 1368;
    /// "You are no longer trying on equipment." — the try-on timer expiring.
    pub const YOU_ARE_NO_LONGER_TRYING_ON_EQUIPMENT: i16 = 1306;
    /// "Dead pets cannot be returned to their summoning item."
    pub const DEAD_PETS_CANNOT_BE_RETURNED_TO_THEIR_SUMMONING_ITEM: i16 = 589;
    /// "A pet cannot be unsummoned during battle."
    pub const A_PET_CANNOT_BE_UNSUMMONED_DURING_BATTLE: i16 = 579;
    /// "You may not restore a hungry pet."
    pub const YOU_MAY_NOT_RESTORE_A_HUNGRY_PET: i16 = 594;
    /// "Your pet is too high level to control."
    pub const YOUR_PET_IS_TOO_HIGH_LEVEL_TO_CONTROL: i16 = 1918;
    /// "A servitor whom is engaged in battle cannot be de-activated."
    pub const A_SERVITOR_WHOM_IS_ENGAGED_IN_BATTLE_CANNOT_BE_DE_ACTIVATED: i16 = 1724;
    /// "Resurrection has already been proposed."
    pub const RESURRECTION_HAS_ALREADY_BEEN_PROPOSED: i16 = 1513;
    /// "$s1 cannot be used due to unsuitable terms."
    pub const S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS: i16 = 113;
    /// The Essence pet window.
    pub const YOU_CANNOT_EQUIP_S1_WITHOUT_EQUIPPING_A_BROOCH: i16 = 4237;
    pub const CANNOT_BE_SENT_VIA_MAIL_SOLD_AT_A_SHOP_OR_VIA_THE_AUCTION_THE_GUARDIAN_S_INVENTORY_IS_NOT_EMPTY_PLEASE_TAKE_EVERYTHING_FROM_THERE_FIRST: i16 = 3079;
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
    pub const IT_IS_NOT_POSSIBLE_TO_RESURRECT_IN_BATTLEGROUNDS: i16 = 1053;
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
    pub const ARCANE_SHIELD_S1_DECREASED_YOUR_MP_INSTEAD_OF_HP: i16 = 3255;
    pub const MP_BECAME_0_AND_THE_ARCANE_SHIELD_IS_DISAPPEARING: i16 = 3256;
    /// 1914 — `UseItem.reuseData`'s seconds-only line (skills use 2303).
    pub const S1_WILL_BE_AVAILABLE_AGAIN_IN_S2_SEC: i16 = 1914;
    pub const S1_WILL_BE_AVAILABLE_AGAIN_IN_S2_SEC_2: i16 = 2303;
    pub const S1_WILL_BE_AVAILABLE_AGAIN_IN_S2_MIN_S3_SEC: i16 = 2304;
    pub const S1_WILL_BE_AVAILABLE_AGAIN_IN_S2_H_S3_MIN_S4_SEC: i16 = 2305;
    // Clan membership lifecycle (G18 slice 1)
    pub const YOU_CANNOT_ASK_YOURSELF_TO_APPLY_TO_A_CLAN: i16 = 4;
    pub const REQUEST_TO_END_WAR_HAS_BEEN_DENIED: i16 = 228;
    /// "The $s1 clan did not respond…" — Java sends it with no parameter.
    pub const THE_S1_CLAN_DID_NOT_RESPOND_WAR_PROCLAMATION_HAS_BEEN_REFUSED_2: i16 = 626;
    pub const S1_IS_ALREADY_A_MEMBER_OF_ANOTHER_CLAN: i16 = 10;
    pub const CLAN_MEMBER_S1_HAS_BEEN_EXPELLED: i16 = 191;
    // Clan academy (G18.6) — the join/priv refusals already live below.
    pub const CONGRATULATIONS_YOU_WILL_NOW_GRADUATE_FROM_THE_CLAN_ACADEMY: i16 = 1749;
    pub const S2_HAS_BEEN_DESIGNATED_AS_THE_APPRENTICE_OF_CLAN_MEMBER_S1: i16 = 1755;
    pub const YOUR_APPRENTICE_S1_HAS_LOGGED_IN: i16 = 1756;
    pub const YOUR_SPONSOR_C1_HAS_LOGGED_IN: i16 = 1758;
    pub const YOU_DO_NOT_HAVE_THE_RIGHT_TO_DISMISS_AN_APPRENTICE: i16 = 1762;
    pub const S2_CLAN_MEMBER_C1_S_APPRENTICE_HAS_BEEN_REMOVED: i16 = 1763;
    pub const ENTERED_THE_CLAN: i16 = 195;
    pub const YOU_HAVE_WITHDRAWN_FROM_THE_CLAN: i16 = 197;
    pub const YOU_HAVE_RECENTLY_BEEN_DISMISSED_FROM_A_CLAN: i16 = 199;
    pub const YOU_ARE_NOT_A_CLAN_MEMBER_AND_CANNOT_PERFORM_THIS_ACTION: i16 = 212;
    pub const S1_HAS_JOINED_THE_CLAN: i16 = 222;
    pub const S1_HAS_WITHDRAWN_FROM_THE_CLAN: i16 = 223;
    pub const S1_DID_NOT_RESPOND_INVITATION_TO_THE_CLAN_HAS_BEEN_CANCELLED: i16 = 224;
    pub const YOU_DIDN_T_RESPOND_TO_S1_S_INVITATION_JOINING_HAS_BEEN_CANCELLED: i16 = 225;
    pub const AFTER_A_CLAN_MEMBER_IS_DISMISSED_THE_CLAN_MUST_WAIT_A_DAY: i16 = 231;
    pub const AFTER_LEAVING_A_CLAN_YOU_MUST_WAIT_A_DAY_BEFORE_JOINING_ANOTHER: i16 = 232;
    pub const THE_CLAN_IS_FULL: i16 = 233;
    pub const A_CLAN_LEADER_CANNOT_WITHDRAW_FROM_THEIR_OWN_CLAN: i16 = 239;
    pub const YOU_HAVE_ALREADY_REQUESTED_THE_DISSOLUTION_OF_S1_CLAN: i16 = 263;
    pub const YOU_CANNOT_DISSOLVE_A_CLAN_WHILE_ENGAGED_IN_A_WAR: i16 = 264;
    pub const YOU_CANNOT_DISSOLVE_A_CLAN_DURING_A_SIEGE: i16 = 265;
    pub const YOU_CANNOT_DISSOLVE_A_CLAN_WHILE_OWNING_A_CLAN_HALL_OR_CASTLE: i16 = 266;
    pub const YOU_CANNOT_DISMISS_YOURSELF: i16 = 269;
    pub const YOU_HAVE_SUCCEEDED_IN_EXPELLING_THE_CLAN_MEMBER: i16 = 309;
    pub const YOU_CANNOT_DISPERSE_THE_CLANS_IN_YOUR_ALLIANCE: i16 = 554;
    pub const C1_CANNOT_JOIN_THE_CLAN_ONE_DAY_HAS_NOT_PASSED_SINCE_LEAVING: i16 = 760;
    pub const C1_WILL_BE_ABLE_TO_JOIN_YOUR_CLAN_IN_S2_MIN_AFTER_LEAVING_THE_PREVIOUS_ONE: i16 =
        4519;
    pub const YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT: i16 = 794;
    pub const YOU_CANNOT_LEAVE_A_CLAN_WHILE_ENGAGED_IN_COMBAT: i16 = 1116;
    pub const A_CLAN_MEMBER_MAY_NOT_BE_DISMISSED_DURING_COMBAT: i16 = 1117;
    pub const IN_ORDER_TO_JOIN_THE_CLAN_ACADEMY_YOU_MUST_BE_UNAFFILIATED: i16 = 1734;
    pub const S1_DOES_NOT_MEET_THE_REQUIREMENTS_TO_JOIN_A_CLAN_ACADEMY: i16 = 1735;
    pub const S1_IS_FULL_AND_CANNOT_ACCEPT_ADDITIONAL_CLAN_MEMBERS: i16 = 1835;
    // Recruitment registry (G18 slice 8)
    pub const YOU_MAY_APPLY_FOR_ENTRY_AFTER_S1_MINUTES_DUE_TO_CANCELLING: i16 = 4038;
    pub const ENTRY_APPLICATION_COMPLETE_AUTO_CANCELLED_AFTER_30_DAYS: i16 = 4039;
    pub const ENTRY_APPLICATION_CANCELLED_YOU_MAY_APPLY_AFTER_5_MINUTES: i16 = 4040;
    pub const ENTERED_INTO_WAITING_LIST_AUTO_DELETED_AFTER_30_DAYS: i16 = 4043;
    pub const ONLY_THE_CLAN_LEADER_OR_RANK_MANAGER_MAY_REGISTER_THE_CLAN: i16 = 4031;
    // Crests (G18 slice 7)
    pub const THE_SIZE_OF_THE_IMAGE_FILE_IS_INAPPROPRIATE_16X12: i16 = 209;
    pub const PLEASE_ADJUST_THE_IMAGE_SIZE_TO_8X12: i16 = 476;
    pub const THE_FILE_FORMAT_BMP_256_COLORS_24X12_PIXELS: i16 = 211;
    pub const A_CLAN_CREST_CAN_ONLY_BE_REGISTERED_WHEN_THE_CLAN_S_SKILL_LEVEL_IS_3_OR_ABOVE: i16 =
        272;
    pub const AS_YOU_ARE_SCHEDULED_FOR_CLAN_DISSOLUTION_CANNOT_REGISTER_OR_DELETE_CREST: i16 = 552;
    pub const THE_CLAN_MARK_WAS_SUCCESSFULLY_REGISTERED_ON_ITEMS: i16 = 1663;
    pub const THE_CLAN_MARK_HAS_BEEN_DELETED: i16 = 1861;
    pub const THE_SIZE_OF_THE_UPLOADED_SYMBOL_DOES_NOT_MEET_STANDARDS: i16 = 3122;
    pub const THE_CREST_WAS_SUCCESSFULLY_REGISTERED: i16 = 3140;
    // Sub-pledges & academy (G18 slice 6)
    pub const YOUR_TITLE_CANNOT_EXCEED_16_CHARACTERS: i16 = 80;
    pub const TO_ESTABLISH_A_CLAN_ACADEMY_YOUR_CLAN_MUST_BE_LEVEL_5_OR_HIGHER: i16 = 1730;
    pub const CONGRATULATIONS_THE_S1_S_CLAN_ACADEMY_HAS_BEEN_CREATED: i16 = 1741;
    pub const THAT_PRIVILEGE_CANNOT_BE_GRANTED_TO_A_CLAN_ACADEMY_MEMBER: i16 = 1754;
    pub const THE_CONDITIONS_NECESSARY_TO_CREATE_A_MILITARY_UNIT_HAVE_NOT_BEEN_MET: i16 = 1791;
    pub const THE_KNIGHTS_OF_S1_HAVE_BEEN_CREATED: i16 = 1794;
    pub const THE_ROYAL_GUARD_OF_S1_HAVE_BEEN_CREATED: i16 = 1795;
    pub const C1_HAS_BEEN_SELECTED_AS_THE_CAPTAIN_OF_S2: i16 = 1793;
    pub const THE_ROYAL_GUARD_CAPTAIN_CANNOT_BE_APPOINTED: i16 = 1851;
    pub const THE_CAPTAIN_OF_THE_ORDER_OF_KNIGHTS_CANNOT_BE_APPOINTED: i16 = 1850;
    pub const ANOTHER_MILITARY_UNIT_ALREADY_USES_THAT_NAME: i16 = 1855;
    pub const YOUR_CLAN_HAS_ALREADY_ESTABLISHED_A_CLAN_ACADEMY: i16 = 1738;
    // Alliances (G18 slice 5)
    pub const THIS_FEATURE_IS_ONLY_AVAILABLE_TO_ALLIANCE_LEADERS: i16 = 464;
    pub const YOU_ARE_NOT_CURRENTLY_ALLIED_WITH_ANY_CLANS: i16 = 465;
    pub const YOU_HAVE_EXCEEDED_THE_LIMIT: i16 = 466;
    pub const MAY_NOT_ACCEPT_ANY_CLAN_WITHIN_A_DAY_AFTER_EXPELLING: i16 = 467;
    pub const WITHDRAWN_OR_EXPELLED_CLAN_CANNOT_ENTER_ALLIANCE_FOR_A_DAY: i16 = 468;
    pub const YOU_MAY_NOT_ALLY_WITH_A_CLAN_YOU_ARE_AT_WAR_WITH: i16 = 469;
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
    pub const YOU_ALREADY_BELONG_TO_ANOTHER_ALLIANCE: i16 = 502;
    pub const ONLY_CLAN_LEADERS_MAY_CREATE_ALLIANCES: i16 = 504;
    pub const YOU_ARE_NOT_A_CLAN_MEMBER_2: i16 = 3858;
    pub const CANNOT_CREATE_A_NEW_ALLIANCE_WITHIN_1_DAY_OF_DISSOLUTION: i16 = 505;
    pub const INCORRECT_ALLIANCE_NAME: i16 = 506;
    pub const INCORRECT_LENGTH_FOR_AN_ALLIANCE_NAME: i16 = 507;
    pub const THAT_ALLIANCE_NAME_ALREADY_EXISTS: i16 = 508;
    pub const YOU_HAVE_ACCEPTED_THE_ALLIANCE: i16 = 517;
    pub const YOU_HAVE_WITHDRAWN_FROM_THE_ALLIANCE: i16 = 519;
    pub const YOU_HAVE_SUCCEEDED_IN_EXPELLING_THE_CLAN: i16 = 521;
    pub const THE_ALLIANCE_HAS_BEEN_DISSOLVED: i16 = 523;
    pub const SUCCESSFULLY_ADDED_TO_YOUR_FRIEND_LIST: i16 = 525;
    pub const S1_LEADER_S2_HAS_REQUESTED_AN_ALLIANCE: i16 = 527;
    pub const TO_CREATE_AN_ALLIANCE_YOUR_CLAN_MUST_BE_LEVEL_5_OR_HIGHER: i16 = 549;
    pub const SCHEDULED_FOR_CLAN_DISSOLUTION_NO_ALLIANCE_CAN_BE_CREATED: i16 = 550;
    pub const S1_CLAN_IS_ALREADY_A_MEMBER_OF_S2_ALLIANCE: i16 = 691;
    pub const CANNOT_DISSOLVE_ALLIANCE_WHILE_AFFILIATED_CLAN_IN_SIEGE: i16 = 722;
    pub const THE_OPPOSING_CLAN_IS_PARTICIPATING_IN_A_SIEGE_BATTLE: i16 = 723;
    pub const S1_CLAN_CANNOT_JOIN_ALLIANCE_ONE_DAY_NOT_PASSED: i16 = 761;
    pub const YOU_ARE_NOT_IN_AN_ALLIANCE: i16 = 465;
    // Clan wars (G18 slice 4)
    pub const CLAN_WAR_STARTED_WITH_CLAN_S1: i16 = 215; // "the clan that cancels the war first will lose 500 reputation…"
    pub const YOUR_CLAN_LOST_500_REPUTATION_FOR_WITHDRAWING_FROM_THE_WAR: i16 = 260;
    pub const S1_HAS_DECLARED_A_CLAN_WAR_KILL_5_TO_START: i16 = 1561;
    pub const YOU_HAVE_DECLARED_A_CLAN_WAR_WITH_S1: i16 = 1562;
    pub const CLAN_WAR_NEEDS_LEVEL_3_AND_15_MEMBERS: i16 = 1564;
    pub const CLAN_WAR_TARGET_DOES_NOT_EXIST: i16 = 1565;
    pub const CANNOT_DECLARE_WAR_ON_ALLIED_CLAN: i16 = 1569;
    pub const CANNOT_DECLARE_WAR_ON_MORE_THAN_30_CLANS: i16 = 1570;
    pub const FOOL_YOU_CANNOT_DECLARE_WAR_AGAINST_YOUR_OWN_CLAN: i16 = 1610;
    pub const CEASE_FIRE_CANNOT_BE_CALLED_WHILE_MEMBERS_IN_BATTLE: i16 = 1677;
    pub const YOU_HAVE_NOT_DECLARED_A_CLAN_WAR_AGAINST_THE_CLAN_S1: i16 = 1678;
    pub const CANNOT_DECLARE_WAR_ON_DISSOLVING_CLAN: i16 = 1684;
    pub const THE_CLAN_REPUTATION_IS_TOO_LOW: i16 = 1860;
    pub const SINCE_THE_CLAN_REPUTATION_HAS_DROPPED_BELOW_0_YOUR_CLAN_SKILL_S_WILL_BE_DE_ACTIVATED:
        i16 = 1789;
    pub const CLAN_SKILLS_WILL_NOW_BE_ACTIVATED_SINCE_THE_CLAN_REPUTATION_IS_1_OR_HIGHER: i16 =
        1862;
    pub const CANNOT_DECLARE_DEFEAT_BEFORE_7_DAYS_WITH_CLAN_S1: i16 = 3283;
    pub const THE_WAR_ENDED_BY_YOUR_DEFEAT_DECLARATION_WITH_THE_S1_CLAN: i16 = 3284;
    pub const THE_WAR_ENDED_BY_THE_S1_CLAN_S_DEFEAT_DECLARATION: i16 = 3285;
    pub const CANNOT_DECLARE_WAR_21_DAYS_AFTER_DEFEAT_WITH_S1: i16 = 3286;
    pub const YOU_HAVE_ALREADY_BEEN_AT_WAR_WITH_THE_S1_CLAN_5_DAYS_MUST_PASS_BEFORE_YOU_CAN_DECLARE_WAR_AGAIN: i16 = 628;
    pub const ENTER_THE_NAME_OF_THE_CLAN_YOU_WISH_TO_END_THE_WAR_WITH: i16 = 253;
    pub const THE_CLAN_IS_NOT_FOUND_2: i16 = 13295;
    pub const C1_IS_KILLED_BY_A_MEMBER_OF_THE_S2_CLAN_CLAN_REPUTATION_POINTS_1: i16 = 3811;
    pub const A_MEMBER_OF_THE_S1_CLAN_IS_KILLED_BY_C2_CLAN_REPUTATION_POINTS_1: i16 = 3812;
    pub const BECAUSE_CLAN_S1_DID_NOT_FIGHT_BACK_THE_WAR_WAS_CANCELLED: i16 = 3813;
    pub const A_CLAN_WAR_DECLARED_BY_CLAN_S1_WAS_CANCELLED: i16 = 3814;
    pub const S1_MEMBER_KILLED_S2_MORE_KILLS_TO_START_WAR: i16 = 3815;
    // Clan ranks + leader transfer (G18 slice 3)
    pub const S1_DOES_NOT_EXIST: i16 = 2;
    pub const THAT_PLAYER_IS_NOT_CURRENTLY_ONLINE: i16 = 161;
    pub const CLAN_MEMBER_C1_S_PRIVILEGE_LEVEL_HAS_BEEN_CHANGED_TO_S2: i16 = 1761;
    // Clan level-up + pledge skill learning (G18 slice 2)
    pub const AS_YOU_ARE_SCHEDULED_FOR_CLAN_DISSOLUTION_LEVEL_CANNOT_INCREASE: i16 = 551;
    pub const YOU_DO_NOT_HAVE_ANY_FURTHER_SKILLS_TO_LEARN_COME_BACK_AT_LEVEL_S1: i16 = 607;
    pub const YOU_HAVE_SPENT_S1_ADENA: i16 = 672;
    pub const S1_POINTS_HAVE_BEEN_DEDUCTED_FROM_THE_CLAN_S_REPUTATION: i16 = 1787;
    pub const THE_CONDITIONS_TO_INCREASE_THE_CLAN_S_LEVEL_HAVE_NOT_BEEN_MET: i16 = 1790;
    pub const SKILL_ACQUIRE_FAILED_INSUFFICIENT_CLAN_REPUTATION: i16 = 1852;
    pub const NOT_ENOUGH_ITEMS_TO_LEARN_THE_SKILL: i16 = 276;
    pub const THIS_SQUAD_SKILL_HAS_ALREADY_BEEN_LEARNED: i16 = 2219;
    pub const THERE_ARE_NO_OTHER_SKILLS_TO_LEARN: i16 = 750;
    // Mail / post (G30)
    pub const IT_S_A_PAYMENT_REQUEST_TRANSACTION_PLEASE_ATTACH_THE_ITEM: i16 = 2966;
    pub const THE_MAIL_LIMIT_240_HAS_BEEN_EXCEEDED_AND_THIS_CANNOT_BE_FORWARDED: i16 = 2968;
    pub const YOU_CANNOT_FORWARD_IN_A_NON_PEACE_ZONE_LOCATION: i16 = 2970;
    pub const YOU_CANNOT_FORWARD_DURING_AN_EXCHANGE: i16 = 2971;
    pub const YOU_ARE_DEAD_AND_CANNOT_PERFORM_THIS_ACTION: i16 = 7428;
    pub const YOUR_RECIPE_BOOK_MAY_NOT_BE_ACCESSED_WHILE_USING_A_SKILL: i16 = 1124;
    pub const YOUR_GLOBAL_SUPPORT_REQUEST_CAN_CONTAIN_UP_TO_800_CHARACTERS: i16 = 971;
    pub const YOU_CANNOT_OPEN_A_PRIVATE_WORKSHOP_HERE: i16 = 1297;
    pub const YOU_CANNOT_EQUIP_ITEMS_WHEN_USING_SKILLS: i16 = 104;
    pub const ONLY_THE_LEADER_OF_THE_PARTY_CAN_TRANSFER_PARTY_LEADERSHIP_TO_ANOTHER_PLAYER: i16 =
        1399;
    pub const YOU_CAN_ONLY_SEND_MAIL_WHEN_IN_A_PEACEFUL_ZONE: i16 = 2970;
    pub const YOU_CANNOT_RECEIVE_ANYTHING_WHILE_ENCHANTING_IMBUING_WITH_ATTRIBUTES_OR_COMPOUNDING_WITH_JEWELS: i16 = 2979;
    pub const YOU_CANNOT_SEND_ANYTHING_WHILE_ENCHANTING_IMBUING_WITH_ATTRIBUTES_OR_COMPOUNDING_WITH_JEWELS: i16 = 2973;
    pub const UNAVAILABLE_WHILE_THE_ENCHANTING_IS_IN_PROCESS: i16 = 2985;
    pub const FAILED_TO_REMOVE_ENMITY: i16 = 563;
    pub const YOU_CANNOT_FORWARD_BECAUSE_THE_PRIVATE_STORE_OR_WORKSHOP_IS_IN_PROGRESS: i16 = 2972;
    pub const THE_ITEM_THAT_YOU_RE_TRYING_TO_SEND_CANNOT_BE_FORWARDED: i16 = 2974;
    pub const YOU_CANNOT_FORWARD_BECAUSE_YOU_DON_T_HAVE_ENOUGH_ADENA: i16 = 2975;
    pub const YOU_CANNOT_RECEIVE_IN_A_NON_PEACE_ZONE_LOCATION: i16 = 2976;
    pub const YOU_CANNOT_RECEIVE_DURING_AN_EXCHANGE: i16 = 2977;
    pub const YOU_CANNOT_RECEIVE_BECAUSE_THE_PRIVATE_STORE_OR_WORKSHOP_IS_IN_PROGRESS: i16 = 2978;
    pub const YOU_CANNOT_RECEIVE_BECAUSE_YOU_DON_T_HAVE_ENOUGH_ADENA: i16 = 2980;
    pub const YOU_COULD_NOT_RECEIVE_BECAUSE_YOUR_INVENTORY_IS_FULL: i16 = 2981;
    pub const YOU_CANNOT_CANCEL_IN_A_NON_PEACE_ZONE_LOCATION: i16 = 2982;
    pub const YOU_CANNOT_CANCEL_DURING_AN_EXCHANGE: i16 = 2983;
    pub const YOU_CANNOT_CANCEL_BECAUSE_THE_PRIVATE_STORE_OR_WORKSHOP_IS_IN_PROGRESS: i16 = 2984;
    pub const YOU_COULD_NOT_CANCEL_RECEIPT_BECAUSE_YOUR_INVENTORY_IS_FULL: i16 = 2988;
    pub const WHEN_THE_RECIPIENT_DOESN_T_EXIST_SENDING_MAIL_IS_NOT_POSSIBLE: i16 = 3002;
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
    pub const YOU_CANNOT_RECEIVE_OR_SEND_MAIL_WITH_ATTACHED_ITEMS_IN_NON_PEACE_ZONE_REGIONS: i16 =
        3066;
    pub const S1_CANCELED_THE_SENT_MAIL: i16 = 3067;
    pub const THE_MAIL_WAS_RETURNED_DUE_TO_THE_EXCEEDED_WAITING_TIME: i16 = 3068;
    pub const S1_ACQUIRED_THE_ATTACHED_ITEM_TO_YOUR_MAIL: i16 = 3072;
    pub const YOU_HAVE_ACQUIRED_S2_S1: i16 = 3073;
    pub const THE_ALLOWED_LENGTH_FOR_RECIPIENT_EXCEEDED: i16 = 3074;
    pub const THE_ALLOWED_LENGTH_FOR_A_TITLE_EXCEEDED: i16 = 3075;
    pub const YOU_CANNOT_SEND_MAIL_TO_THE_GM_STAFF: i16 = 1370;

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
    // `Player.doPickupItem` / `Pet.doPickupItem` / `Player.addItem(Item)`.
    pub const YOU_CANNOT_PICK_UP_OR_USE_ITEMS_WHILE_TRADING: i16 = 149;
    pub const ATTENTION_C1_HAS_PICKED_UP_S2: i16 = 1533;
    pub const ATTENTION_C1_HAS_PICKED_UP_S2_S3: i16 = 1534;
    pub const YOUR_GUARDIAN_HAS_PICKED_UP_S1: i16 = 1020;
    pub const YOUR_GUARDIAN_HAS_PICKED_UP_S1_X_S2: i16 = 1021;
    pub const YOUR_GUARDIAN_HAS_PICKED_UP_S1_S2: i16 = 1022;
    pub const YOUR_GUARDIAN_HAS_PICKED_UP_S1_ADENA: i16 = 1023;
    pub const YOU_HAVE_DROPPED_S1: i16 = 298;
    pub const C1_HAS_OBTAINED_S3_S2_S_BY_USING_SWEEPER: i16 = 608;
    pub const C1_HAS_OBTAINED_S2_BY_USING_SWEEPER: i16 = 609;
    pub const YOU_HAVE_EXCEEDED_YOUR_OUT_OF_POCKET_ADENA_LIMIT: i16 = 403;
    pub const C1_IS_INVITING_YOU_TO_A_COMMAND_CHANNEL_DO_YOU_ACCEPT: i16 = 1529;
    pub const ONLY_A_PARTY_LEADER_WHO_IS_ALSO_A_LV_5_CLAN_LEADER_CAN_CREATE_A_COMMAND_CHANNEL: i16 =
        1575;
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
    pub const YOU_HAVE_JOINED_A_PARTY: i16 = 106;
    pub const C1_HAS_JOINED_THE_PARTY: i16 = 107;
    pub const C1_HAS_LEFT_THE_PARTY: i16 = 108;
    pub const THE_TARGET_CANNOT_BE_INVITED: i16 = 152;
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
    pub const C1_HAS_OBTAINED_S3_S2: i16 = 299;
    pub const C1_HAS_OBTAINED_S2: i16 = 300;
    pub const THE_PLAYER_DECLINED_TO_JOIN_YOUR_PARTY: i16 = 305;
    pub const C1_HAS_BECOME_THE_PARTY_LEADER: i16 = 1384;
    pub const SLOW_DOWN_YOU_ARE_ALREADY_THE_PARTY_LEADER: i16 = 5559;
    pub const YOU_MAY_ONLY_TRANSFER_PARTY_LEADERSHIP: i16 = 1402;
    pub const REQUESTING_APPROVAL_FOR_CHANGING_PARTY_LOOT_TO_S1: i16 = 3135;
    pub const PARTY_LOOT_CHANGE_WAS_CANCELLED: i16 = 3137;
    pub const PARTY_LOOT_WAS_CHANGED_TO_S1: i16 = 3138;
    pub const C1_IS_SET_TO_REFUSE_PARTY_REQUESTS_AND_CANNOT_RECEIVE_A_PARTY_REQUEST: i16 = 3168;
    pub const PARTY_INVITATION_IS_SET_UP_TO_BE_REJECTED_AT_PREFERENCES_THE_PARTY_INVITATION_OF_C1_IS_AUTOMATICALLY_REJECTED: i16 = 2411;
    pub const PREFERENCES_IS_CONFIGURED_TO_REFUSE_FRIEND_REQUESTS_AND_THE_FRIEND_INVITATION_OF_C1_IS_AUTOMATICALLY_REJECTED: i16 = 3505;
    pub const A_USER_CURRENTLY_PARTICIPATING_IN_THE_OLYMPIAD_CANNOT_SEND_PARTY_AND_FRIEND_INVITATIONS: i16 = 3094;
    // Friends (G10)
    pub const S1_HAS_BEEN_ADDED_TO_YOUR_FRIENDS_LIST: i16 = 132;
    pub const YOU_CANNOT_ADD_YOURSELF_TO_YOUR_OWN_FRIEND_LIST: i16 = 165;
    pub const C1_IS_ALREADY_ON_YOUR_FRIEND_LIST: i16 = 167;
    pub const FRIEND_INVITE_TARGET_NOT_FOUND: i16 = 170;
    pub const C1_IS_NOT_ON_YOUR_FRIEND_LIST: i16 = 171;
    pub const S1_HAS_BEEN_ADDED_TO_YOUR_FRIENDS_LIST_2: i16 = 479;
    pub const S1_HAS_BEEN_REMOVED_FROM_YOUR_FRIENDS_LIST_2: i16 = 481;
    pub const THIS_PLAYER_IS_ALREADY_REGISTERED_ON_YOUR_FRIENDS_LIST: i16 = 484;
    pub const FRIENDS_LIST_HEADER: i16 = 487;
    pub const S1_CURRENTLY_ONLINE: i16 = 488;
    pub const S1_CURRENTLY_OFFLINE: i16 = 489;
    pub const FRIENDS_LIST_FOOTER: i16 = 490;
    pub const YOUR_FRIEND_S1_JUST_LOGGED_IN: i16 = 503;
    pub const FRIEND_ADDED_SUCCESSFULLY: i16 = 525;
    pub const YOU_HAVE_FAILED_TO_ADD_A_FRIEND: i16 = 526;
    pub const YOU_VE_REQUESTED_C1_TO_BE_ON_YOUR_FRIENDS_LIST: i16 = 2911;
    // Chat (G10)
    pub const THAT_PLAYER_IS_NOT_ONLINE: i16 = 145;
    pub const YOU_CANNOT_MOVE_DUE_TO_THE_WEIGHT_OF_YOUR_INVENTORY: i16 = 555;
    pub const C1_IS_ALREADY_TRADING_WITH_ANOTHER_PERSON_PLEASE_TRY_AGAIN_LATER: i16 = 143;
    pub const C1_HAS_ADDED_YOU_TO_THEIR_IGNORE_LIST: i16 = 619;
    pub const C1_HAS_BEEN_REPORTED_AS_AN_ILLEGAL_PROGRAM_USER_AND_IS_CURRENTLY_BEING_INVESTIGATED: i16 = 2481;
    pub const NO_EQUIPMENT_SLOT_AVAILABLE: i16 = 4218;
    // The agathion equip lines (`Player.useEquippableItem`).
    pub const S1_WAS_SUMMONED_AS_A_PRIMARY_AGATHION: i16 = 4521;
    pub const S1_S_POWER_WAS_UNLOCKED_THEREBY_ACTIVATING_ALL_ITS_ABILITIES: i16 = 4522;
    pub const S1_IS_SUMMONED_AS_A_SECONDARY_AGATHION: i16 = 4523;
    pub const ONLY_S1_S_UNIQUE_ABILITY_BECOMES_ACTIVE: i16 = 4524;
    pub const S1_S_POWER_WAS_SEALED: i16 = 4525;
    pub const S1_S2_WAS_SUMMONED_AS_A_PRIMARY_AGATHION: i16 = 4528;
    pub const S1_S2_S_POWER_WAS_UNLOCKED_THEREBY_ACTIVATING_ALL_ITS_ABILITIES: i16 = 4529;
    pub const S1_S2_IS_SUMMONED_AS_A_SECONDARY_AGATHION: i16 = 4530;
    pub const ONLY_S1_S2_S_UNIQUE_ABILITY_BECOMES_ACTIVE: i16 = 4531;
    pub const S1_S2_S_POWER_WAS_SEALED: i16 = 4532;
    pub const THE_ITEM_CANNOT_BE_USED_IN_THE_OLYMPIAD: i16 = 1508;
    pub const YOU_CANNOT_DESTROY_IT_BECAUSE_THE_NUMBER_IS_INCORRECT: i16 = 163;
    pub const THE_ITEM_CANNOT_BE_DROPPED: i16 = 98;
    pub const HERO_S_WEAPONS_CANNOT_BE_DESTROYED: i16 = 1845;
    pub const THE_GUARDIAN_CANNOT_BE_DESTROYED_AS_IT_IS_CURRENTLY_SUMMONED: i16 = 557;
    pub const S1_X_S2_DISAPPEARED: i16 = 301;
    pub const ITEMS_IN_A_PRIVATE_STORE_OR_A_PRIVATE_WORKSHOP_CANNOT_BE_USED: i16 = 1891;
    pub const TO_STORE_AN_ITEM_AT_THE_CLAN_WAREHOUSE_YOU_HAVE_TO_PAY_A_FEE_IN_L_COINS_ONLY_THE_CLAN_LEADER_CAN_WITHDRAW_ITEMS_FROM_THERE_CONTINUE: i16 = 1039;
    pub const C1_HAS_CONFIRMED_THE_TRADE: i16 = 121;
    pub const YOU_MAY_NO_LONGER_ADJUST_ITEMS_IN_THE_TRADE_BECAUSE_THE_TRADE_HAS_BEEN_CONFIRMED:
        i16 = 122;
    pub const YOUR_TRADE_WAS_SUCCESSFUL: i16 = 123;
    pub const C1_HAS_CANCELLED_THE_TRADE: i16 = 124;
    pub const WEIGHT_LIMIT_IS_EXCEEDED: i16 = 422;
    pub const KEYBOARD_INPUT_SPAM_WARNING: i16 = 1078;
    /// "If you try to chat before the prohibition is removed, the prohibition
    /// time will increase even further. $s1 sec. of prohibition is left." Java
    /// sends it bare, so the seconds are blank.
    pub const CHAT_BAN_TIME_WILL_INCREASE: i16 = 966;
    /// `ChatPetition`: the speaker has no consultation open.
    pub const YOU_ARE_NOT_IN_THE_GLOBAL_SUPPORT_CHAT: i16 = 745;
    /// `Say2`'s olympiad gate — every channel, no GM exemption.
    pub const YOU_CANNOT_CHAT_WHILE_PARTICIPATING_IN_THE_OLYMPIAD: i16 = 4172;
    /// `RequestNewInvitePartyInquiry`'s chat-ban answer.
    pub const YOU_ARE_NOT_ALLOWED_TO_CHAT_WITH_A_CONTACT_WHILE_A_CHATTING_BLOCK_IS_IMPOSED: i16 =
        1354;
    /// `RequestNewInvitePartyInquiry`'s observer answer.
    pub const YOU_CANNOT_CHAT_WHILE_IN_THE_SPECTATOR_MODE: i16 = 932;
    // World chat (`handlers/chathandlers/ChatWorld`). The quota line's text
    // names 18:30 while this server resets at 06:30 UTC — that string is the
    // client's, not a claim the port makes; see `game_loop::social::chat::world_chat`.
    pub const YOU_HAVE_SPENT_YOUR_WORLD_CHAT_QUOTA_FOR_THE_DAY: i16 = 4239;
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
    // Petitions (G31)
    pub const THE_GAME_CLIENT_ENCOUNTERED_AN_ERROR_PETITION_SERVER: i16 = 381;
    pub const THIS_ENDS_THE_GM_PETITION_CONSULTATION: i16 = 387;
    pub const NOT_UNDER_PETITION_CONSULTATION: i16 = 388;
    pub const YOUR_PETITION_APPLICATION_HAS_BEEN_ACCEPTED_RECEIPT_NO_IS_S1: i16 = 389;
    pub const YOU_MAY_ONLY_SUBMIT_ONE_PETITION_ACTIVE_AT_A_TIME: i16 = 390;
    pub const RECEIPT_NO_S1_PETITION_CANCELLED: i16 = 391;
    pub const FAILED_TO_CANCEL_PETITION: i16 = 393;
    pub const STARTING_PETITION_CONSULTATION_WITH_C1: i16 = 394;
    pub const PETITION_CONSULTATION_WITH_C1_HAS_ENDED: i16 = 395;
    pub const PETITION_APPLICATION_ACCEPTED: i16 = 406;
    pub const YOUR_PETITION_IS_BEING_PROCESSED: i16 = 407;
    pub const THERE_ARE_S1_PETITIONS_CURRENTLY_ON_THE_WAITING_LIST: i16 = 601;
    pub const THE_PETITION_SERVICE_IS_CURRENTLY_UNAVAILABLE: i16 = 602;
    pub const THERE_ARE_NO_GMS_CURRENTLY_VISIBLE: i16 = 702;
    /// `======<GM List>======` — the header `RequestGmList` prints above the
    /// names.
    pub const GM_LIST: i16 = 703;
    /// `GM : $c1` — one line per listed GM. Java fills it with `addString`,
    /// so the parameter is plain text despite the `$c1` spelling.
    pub const GM_C1: i16 = 704;
    pub const YOU_HAVE_SUBMITTED_S1_PETITIONS_YOU_MAY_SUBMIT_S2_MORE_TODAY: i16 = 730;
    pub const WE_HAVE_RECEIVED_S1_PETITIONS_FROM_YOU_TODAY_MAXIMUM: i16 = 733;
    pub const THE_PETITION_WAS_CANCELED_YOU_MAY_SUBMIT_S1_MORE_TODAY: i16 = 736;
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
    /// `Action`'s refusal for a player in observer mode.
    pub const YOU_CANNOT_USE_THIS_FUNCTION_IN_THE_SPECTATOR_MODE: i16 = 781;
    /// `MoveToLocation` inside `NpcTalkBlockingTime` after an NPC talk.
    pub const YOU_CANNOT_MOVE_WHILE_SPEAKING_TO_AN_NPC_ONE_MOMENT_PLEASE: i16 = 3226;
    // Bot reporting (`BotReportTable.reportBot`). Names shortened from the
    // client's; the full ones are in `commons::system_messages`.
    pub const CANNOT_REPORT_IN_PEACE_ZONE_OR_BATTLEGROUND: i16 = 2377;
    pub const CANNOT_REPORT_DURING_A_CLAN_WAR: i16 = 2378;
    pub const CANNOT_REPORT_A_CHARACTER_WITH_NO_XP_GAINED: i16 = 2379;
    pub const CANNOT_REPORT_THIS_PERSON_AGAIN: i16 = 2380;
    /// `$c1 was reported as a BOT.`
    pub const C1_WAS_REPORTED_AS_A_BOT: i16 = 2371;
    /// `You have used a report point on $c1. You have $s2 points remaining…`
    pub const YOU_REPORTED_C1_S2_POINTS_LEFT: i16 = 2468;
    /// `You have used all available points. Points are reset everyday at noon.`
    pub const ALL_REPORT_POINTS_USED: i16 = 2469;
    /// The olympiad / peace-zone / clan-war catch-all refusal.
    pub const THIS_CHARACTER_CANNOT_MAKE_A_REPORT: i16 = 2470;
    /// `…already been reported by either your clan or from your current IP.`
    pub const ALREADY_REPORTED_BY_CLAN_OR_IP: i16 = 2471;
    /// `You can make another report in $s1 minute(s). You have $s2 point(s)…`
    pub const YOU_CAN_MAKE_ANOTHER_REPORT_IN_S1_MINUTES_S2_POINTS_LEFT: i16 = 2774;
    /// `You have been reported as an illegal program user and cannot report…`
    pub const REPORTED_USERS_CANNOT_REPORT_OTHERS: i16 = 2748;
    /// `…so your actions have been restricted.` — the `BlockAction` refusal.
    pub const REPORTED_SO_YOUR_ACTIONS_ARE_RESTRICTED: i16 = 2485;
    pub const YOU_ARE_NOT_IN_A_PARTY: i16 = 4201;
    pub const YOU_ARE_NOT_IN_A_CLAN: i16 = 4202;
    // Boats (G24.5)
    pub const YOU_DO_NOT_POSSESS_THE_CORRECT_TICKET: i16 = 402;
    // Olympiad (G25)
    pub const C1_DOES_NOT_MEET_THE_REQUIREMENTS_ONLY_CHARACTERS_WITH_THE_2ND_CLASS_CHANGE_COMPLETED_CAN_TAKE_PART_IN_THE_OLYMPIAD: i16 = 1501;
    pub const THE_OLYMPIAD_IS_NOT_HELD_RIGHT_NOW: i16 = 1651;
    pub const YOU_MAY_NOT_OBSERVE_A_OLYMPIAD_GAMES_MATCH_WHILE_YOU_ARE_ON_THE_WAITING_LIST: i16 =
        1693;
    pub const OLYMPIAD_CAN_BE_WATCHES_IN_PEACE_ZONE_ONLY: i16 = 5183;
    pub const GAME_PARTICIPATION_REQUEST_MUST_BE_FILED_NOT_EARLIER_THAN_10_MIN_AFTER_THE_GAME_ENDS: i16 = 1803;
    pub const THE_MAXIMUM_NUMBER_OF_MATCHES_YOU_CAN_PARTICIPATE_IN_1_WEEK_IS_25: i16 = 3224;
    pub const YOU_VE_BEEN_REGISTERED_FOR_THE_OLYMPIAD_CLASS_MATCHES: i16 = 1503;
    pub const YOU_HAVE_REGISTERED_IN_THE_WORLD_OLYMPIAD: i16 = 1504;
    pub const YOU_HAVE_BEEN_REMOVED_FROM_THE_OLYMPIAD_WAITING_LIST: i16 = 1505;
    pub const YOU_ARE_NOT_CURRENTLY_REGISTERED_FOR_THE_OLYMPIAD: i16 = 1506;
    pub const C1_IS_ALREADY_REGISTERED_ON_THE_CLASS_MATCH_WAITING_LIST: i16 = 1689;
    pub const C1_IS_ALREADY_REGISTERED_FOR_ALL_CLASS_BATTLES: i16 = 1690;
    pub const CONGRATULATIONS_C1_YOU_WIN_THE_MATCH: i16 = 1497;
    pub const YOU_WILL_BE_TAKEN_TO_THE_OLYMPIC_STADIUM_IN_S1_SEC: i16 = 1492;
    pub const YOUR_OPPONENT_MADE_HASTE_WITH_THEIR_TAIL_BETWEEN_THEIR_LEGS_THE_MATCH_HAS_BEEN_CANCELLED: i16 = 1493;
    pub const YOUR_OPPONENT_DOES_NOT_MEET_THE_REQUIREMENTS_TO_DO_BATTLE_THE_MATCH_HAS_BEEN_CANCELLED: i16 = 1494;
    pub const THE_MATCH_BEGINS_IN_S1_SEC: i16 = 1495;
    pub const THE_MATCH_HAS_BEGUN_FIGHT: i16 = 1496;
    pub const YOU_WILL_BE_MOVED_BACK_TO_TOWN_IN_S1_SECOND_S: i16 = 1499;
    pub const C1_HAS_EARNED_OLYMPIAD_POINTS_X_S2: i16 = 1657;
    pub const C1_HAS_LOST_OLYMPIAD_POINTS_X_S2: i16 = 1658;
    pub const C1_CANNOT_PARTICIPATE_IN_THE_OLYMPIAD_AS_THEIR_INVENTORY_IS_FILLED_FOR_MORE_THAN_95: i16 = 1691;
    pub const C1_DOES_NOT_MEET_THE_PARTICIPATION_REQUIREMENTS_YOU_CANNOT_PARTICIPATE_IN_THE_OLYMPIAD_BECAUSE_YOU_HAVE_CHANGED_YOUR_CLASS_TO_SUBCLASS: i16 = 1692;
    pub const THE_GAMES_MAY_BE_DELAYED_DUE_TO_AN_INSUFFICIENT_NUMBER_OF_PLAYERS_WAITING: i16 = 1713;
    pub const C1_IS_DEAD_AND_CANNOT_PARTICIPATE_IN_THE_OLYMPIAD: i16 = 1858;
    pub const THE_GAME_ENDS_IN_S1_SEC: i16 = 1878;
    pub const HIDDEN_MSG_START_OLYMPIAD: i16 = 5185;
    pub const ROUND_S1_OF_THE_OLYMPIAD_GAMES_HAS_NOW_ENDED: i16 = 1640;
    pub const THE_OLYMPIAD_HAS_BEGUN: i16 = 1641;
    pub const THE_OLYMPIAD_IS_OVER: i16 = 1642;
    pub const THE_NPC_SERVER_IS_NOT_OPERATING_AT_THIS_TIME: i16 = 1278;
    pub const THE_OLYMPIAD_REGISTRATION_PERIOD_HAS_ENDED: i16 = 1919;
    pub const UNABLE_TO_PROCESS_THIS_REQUEST_UNTIL_YOUR_INVENTORY_S_WEIGHT_AND_SLOT_COUNT_ARE_LESS_THAN_80_PERCENT_OF_CAPACITY: i16 = 1118;
    pub const YOU_VE_ADDED_C1_TO_YOUR_SURVEILLANCE_LIST: i16 = 13354;
    pub const YOU_VE_REMOVED_C1_FROM_YOUR_SURVEILLANCE_LIST: i16 = 13355;
    pub const C1_FROM_YOUR_SURVEILLANCE_LIST_IS_OFFLINE: i16 = 13357;
    pub const MAXIMUM_NUMBER_OF_PEOPLE_ADDED_YOU_CANNOT_ADD_MORE: i16 = 13358;
    pub const THE_CHARACTER_IS_ALREADY_IN_YOUR_SURVEILLANCE_LIST: i16 = 13359;
    pub const YOU_CANNOT_ADD_YOURSELF_TO_YOUR_SURVEILLANCE_LIST: i16 = 13361;
    pub const NOT_ENOUGH: i16 = 13389;
    pub const CHARACTER_S_LEVEL_IS_TOO_LOW: i16 = 13390;
    // Castle war mercenaries
    pub const YOU_CANNOT_BE_A_MERCENARY_AT_THE_CLAN_YOU_ARE_A_MEMBER_OF: i16 = 13041;
    pub const ATTACKERS_AND_DEFENDERS_CANNOT_BE_RECRUITED_AS_MERCENARIES: i16 = 13042;
    pub const THE_CHARACTER_IS_PARTICIPATING_AS_A_MERCENARY: i16 = 13043;
    pub const YOUR_CHARACTER_DOES_NOT_MEET_THE_LEVEL_REQUIREMENTS_TO_BE_A_MERCENARY: i16 = 13044;
    pub const A_CHARACTER_WHICH_IS_A_MEMBER_OF_A_PARTY_CANNOT_FILE_A_MERCENARY_REQUEST: i16 = 13045;
    // Soulshots / spiritshots
    pub const THE_SOULSHOT_YOU_ARE_ATTEMPTING_TO_USE_DOES_NOT_MATCH_THE_GRADE_OF_YOUR_EQUIPPED_WEAPON: i16 = 337;
    pub const NOT_ENOUGH_SOULSHOTS: i16 = 338;
    pub const YOU_CANNOT_USE_SOULSHOTS: i16 = 339;
    pub const YOUR_SOULSHOTS_ARE_ENABLED: i16 = 342;
    pub const YOUR_SPIRITSHOT_DOES_NOT_MATCH_THE_WEAPON_S_GRADE: i16 = 530;
    pub const YOU_DO_NOT_HAVE_ENOUGH_SPIRITSHOT_FOR_THAT: i16 = 531;
    pub const YOU_CANNOT_USE_SPIRITSHOTS: i16 = 532;
    pub const YOUR_SPIRITSHOT_HAS_BEEN_ENABLED: i16 = 533;
    pub const THE_AUTOMATIC_USE_OF_S1_HAS_BEEN_ACTIVATED: i16 = 1433;
    pub const YOU_DO_NOT_HAVE_A_SERVITOR_AND_THEREFORE_CANNOT_USE_THE_AUTOMATIC_USE_FUNCTION: i16 =
        1676;
    pub const YOU_DON_T_HAVE_ENOUGH_SOULSHOTS_NEEDED_FOR_A_SERVITOR: i16 = 1701;
    pub const YOU_DON_T_HAVE_ENOUGH_SPIRITSHOTS_FOR_THE_SERVITOR: i16 = 1700;
    pub const THIS_ITEM_CANNOT_BE_TRANSFERRED_TO_A_GUARDIAN: i16 = 544;
    pub const SERVITORS_ARE_NOT_AVAILABLE_AT_THIS_TIME: i16 = 574;
    pub const A_DEAD_SERVITOR_CANNOT_USE_SOULSHOTS_SPIRITSHOTS: i16 = 1598;
    pub const THAT_IS_THE_WRONG_GRADE_OF_SOULSHOT_FOR_THAT_FISHING_POLE: i16 = 1479;
    pub const THE_AUTOMATIC_USE_OF_S1_HAS_BEEN_DEACTIVATED: i16 = 1434;
    pub const DUE_TO_INSUFFICIENT_S1_THE_AUTOMATIC_USE_FUNCTION_HAS_BEEN_DEACTIVATED: i16 = 1435;
    pub const DUE_TO_INSUFFICIENT_S1_THE_AUTOMATIC_USE_FUNCTION_CANNOT_BE_ACTIVATED: i16 = 1436;
    // Shadow Sense (294) — `NightStatModify.onDayNightChange`
    pub const IT_IS_NOW_MIDNIGHT_AND_THE_EFFECT_OF_S1_CAN_BE_FELT: i16 = 1131;
    pub const IT_IS_DAWN_AND_THE_EFFECT_OF_S1_WILL_NOW_DISAPPEAR: i16 = 1132;
    // Betray (1380) — `Summon.isBetrayed()`
    pub const YOUR_SERVITOR_IS_UNRESPONSIVE_AND_WILL_NOT_OBEY_ANY_ORDERS: i16 = 1864;
    // Chant of Gate / Summon Friend (`CallPc.checkSummonTargetStatus`)
    pub const C1_IS_ENGAGED_IN_COMBAT_AND_CANNOT_BE_SUMMONED_OR_TELEPORTED: i16 = 1843;
    pub const C1_IS_DEAD_AT_THE_MOMENT_AND_CANNOT_BE_SUMMONED_OR_TELEPORTED: i16 = 1844;
    pub const C1_IS_CURRENTLY_TRADING_OR_OPERATING_A_PRIVATE_STORE_AND_CANNOT_BE_SUMMONED_OR_TELEPORTED:
        i16 = 1898;
    // Unlock (skill 27 — OpenDoor)
    pub const THIS_DOOR_CANNOT_BE_UNLOCKED: i16 = 319;
    pub const YOU_HAVE_FAILED_TO_UNLOCK_THE_DOOR: i16 = 320;
    // Recommendations (RequestVoteNew / RecoGiveTask / GiveRecommendation)
    pub const SELECT_TARGET: i16 = 242;
    pub const THAT_IS_AN_INCORRECT_TARGET: i16 = 144;
    /// "Clan $s1 has succeeded in $s2!" — `Castle.engrave`.
    pub const CLAN_S1_HAS_SUCCEEDED_IN_S2: i16 = 285;
    /// "The opposing clan has started $s1." — the `TakeCastleStart` effect.
    pub const THE_OPPOSING_CLAN_HAS_STARTED_S1: i16 = 287;
    pub const YOU_CANNOT_RECOMMEND_YOURSELF: i16 = 829;
    pub const YOU_HAVE_RECOMMENDED_C1_YOU_HAVE_S2_RECOMMENDATIONS_LEFT: i16 = 830;
    pub const YOU_HAVE_BEEN_RECOMMENDED_BY_C1: i16 = 831;
    pub const YOUR_SELECTED_TARGET_CAN_NO_LONGER_RECEIVE_A_RECOMMENDATION: i16 = 1188;
    pub const YOU_ARE_OUT_OF_RECOMMENDATIONS_TRY_AGAIN_LATER: i16 = 3206;
    pub const YOU_OBTAINED_S1_RECOMMENDATION_S: i16 = 3207;
    /// "You earned $s1 PA Point(s)."
    pub const YOU_EARNED_S1_PA_POINT_S: i16 = 1707;
    /// "Double points! You earned $s1 PA Point(s)."
    pub const DOUBLE_POINTS_YOU_EARNED_S1_PA_POINT_S: i16 = 1708;
    /// "You have earned the maximum number of PA Points."
    pub const YOU_HAVE_EARNED_THE_MAXIMUM_NUMBER_OF_PA_POINTS: i16 = 2389;
    /// "Your skill was deactivated due to lack of MP." — a toggle's MP upkeep
    /// tick failing (`ManaDamOverTime`).
    pub const YOUR_SKILL_WAS_DEACTIVATED_DUE_TO_LACK_OF_MP: i16 = 140;
    /// "Your skill has been cancelled due to lack of HP." — a damage-over-time
    /// toggle that would leave its bearer below 1 HP.
    pub const YOUR_SKILL_HAS_BEEN_CANCELLED_DUE_TO_LACK_OF_HP: i16 = 610;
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
    pub const C1_IS_IN_AN_AREA_WHERE_DUEL_IS_NOT_ALLOWED_AND_YOU_CANNOT_APPLY_FOR_A_DUEL: i16 =
        2020;
    // Fake players' refusals.
    pub const YOU_HAVE_REQUESTED_A_TRADE_WITH_C1: i16 = 118;
    pub const C1_HAS_DENIED_YOUR_REQUEST_TO_TRADE: i16 = 119;
    pub const YOU_ARE_ALREADY_TRADING_WITH_SOMEONE: i16 = 142;
    pub const THIS_CHARACTER_IS_A_MEMBER_OF_ANOTHER_CLAN: i16 = 268;
    pub const THE_COUPLE_ACTION_REQUEST_HAS_BEEN_DENIED: i16 = 3119;
    pub const YOU_HAVE_REQUESTED_A_COUPLE_ACTION_WITH_C1: i16 = 3150;
    // `ContactList`.
    pub const S1_IS_ADDED_TO_YOUR_FAVORITE_CONTACTS_LIST: i16 = 3214;
    pub const S1_NOT_FOUND_PLEASE_TRY_ANOTHER_NAME: i16 = 3215;
    pub const THE_CHARACTER_IS_ALREADY_IN_YOUR_FAVORITE_CONTACTS_LIST: i16 = 3216;
    pub const THE_NAME_IS_NOT_CURRENTLY_REGISTERED: i16 = 3217;
    pub const S1_IS_REMOVED_FROM_YOUR_FAVORITE_CONTACTS_LIST: i16 = 3219;
    pub const YOU_CANNOT_ADD_YOURSELF: i16 = 3221;
    pub const YOU_CANNOT_ADD_MORE_THAN_100_CHARACTERS_TO_THE_LIST: i16 = 3222;
    // `useCoupleSocial` / `AnswerCoupleAction`.
    pub const THE_REQUEST_CANNOT_BE_COMPLETED_BECAUSE_THE_TARGET_DOES_NOT_MEET_LOCATION_REQUIREMENTS: i16 = 3120;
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
    pub const C1_IS_SET_TO_REFUSE_COUPLE_ACTIONS_AND_CANNOT_BE_REQUESTED_FOR_A_COUPLE_ACTION: i16 =
        3164;
    pub const YOU_ARE_UNABLE_TO_REQUEST_A_DUEL_AT_THIS_TIME: i16 = 1940;
    pub const THE_DUEL_STARTS_IN_S1_SEC: i16 = 1945;
    pub const LET_THE_DUEL_BEGIN: i16 = 1949;
    pub const C1_HAS_WON_THE_DUEL: i16 = 1950;
    pub const C1_S_PARTY_HAS_WON_THE_DUEL: i16 = 1951;
    /// `In a moment, you will be transported to the site where the duel will
    /// take place.`
    pub const IN_A_MOMENT_YOU_WILL_BE_TRANSPORTED_TO_THE_SITE_WHERE_THE_DUEL_WILL_TAKE_PLACE: i16 =
        1944;
    pub const THE_DUEL_HAS_ENDED_IN_A_TIE: i16 = 1498;
    pub const C1_CANNOT_DUEL_BECAUSE_C1_S_HP_OR_MP_IS_BELOW_50: i16 = 2019;
    pub const C1_CANNOT_DUEL_BECAUSE_C1_IS_CURRENTLY_ENGAGED_IN_BATTLE: i16 = 2021;
    pub const C1_IS_ALREADY_IN_A_DUEL: i16 = 2022;
    pub const C1_S_PARTY_HAS_BEEN_CHALLENGED_TO_A_DUEL: i16 = 1928;
    pub const C1_HAS_ACCEPTED_YOUR_CHALLENGE_TO_A_DUEL_THE_DUEL_WILL_BEGIN_IN_A_FEW_MOMENTS: i16 =
        1929;
    pub const YOU_HAVE_ACCEPTED_C1_S_CHALLENGE_A_DUEL_THE_DUEL_WILL_BEGIN_IN_A_FEW_MOMENTS: i16 =
        1930;
    pub const YOU_HAVE_ACCEPTED_C1_S_CHALLENGE_TO_A_PARTY_DUEL_THE_DUEL_WILL_BEGIN_IN_A_FEW_MOMENTS: i16 = 1933;
    pub const C1_HAS_ACCEPTED_YOUR_CHALLENGE_TO_DUEL_AGAINST_THEIR_PARTY_THE_DUEL_WILL_BEGIN_IN_A_FEW_MOMENTS: i16 = 1934;
    pub const THE_OPPOSING_PARTY_HAS_DECLINED_YOUR_CHALLENGE_TO_A_DUEL: i16 = 1936;
    pub const SINCE_THE_PERSON_YOU_CHALLENGED_IS_NOT_CURRENTLY_IN_A_PARTY_THEY_CANNOT_DUEL_AGAINST_YOUR_PARTY: i16 = 1937;
    pub const C1_HAS_CHALLENGED_YOU_TO_A_DUEL: i16 = 1938;
    pub const C1_S_PARTY_HAS_CHALLENGED_YOUR_PARTY_TO_A_DUEL: i16 = 1939;
    pub const THE_OPPOSING_PARTY_IS_CURRENTLY_UNABLE_TO_ACCEPT_A_CHALLENGE_TO_A_DUEL: i16 = 1942;
    pub const C1_IS_SET_TO_REFUSE_DUEL_REQUESTS_AND_CANNOT_RECEIVE_A_DUEL_REQUEST: i16 = 3169;
    pub const C1_CANNOT_DUEL_AS_THEY_ARE_CURRENTLY_IN_A_PRIVATE_STORE_OR_MANUFACTURE: i16 = 2017;
    pub const C1_CANNOT_DUEL_AS_THEY_ARE_CURRENTLY_FISHING: i16 = 2018;
    pub const C1_IS_IN_A_CHAOTIC_OR_PURPLE_STATE_AND_CANNOT_PARTICIPATE_IN_A_DUEL: i16 = 2023;
    pub const C1_IS_PARTICIPATING_IN_THE_OLYMPIAD_OR_THE_CEREMONY_OF_CHAOS_AND_THEREFORE_CANNOT_DUEL:
        i16 = 2024;
    pub const C1_IS_RIDING_A_BOAT_FENRIR_OR_STRIDER_AND_THEREFORE_CANNOT_DUEL: i16 = 2027;
    // Ranged attacks (G20).
    pub const YOU_HAVE_RUN_OUT_OF_ARROWS: i16 = 112;
    pub const YOU_CANNOT_ATTACK_BECAUSE_YOU_DON_T_HAVE_AN_ELEMENTAL_ORB: i16 = 13393;
    pub const YOUR_CROSSBOW_IS_PREPARING_TO_FIRE: i16 = 2224;
    // Vitality (G16): the four `PlayerStat.setVitalityPoints` notices.
    pub const YOUR_SAYHA_S_GRACE_IS_AT_MAXIMUM: i16 = 2314;
    pub const YOUR_SAYHA_S_GRACE_HAS_INCREASED: i16 = 2315;
    /// Kept for the record only — deliberately **never sent**; see
    /// `game_loop::character::vitality::set_vitality_points`.
    pub const YOUR_SAYHA_S_GRACE_HAS_DECREASED: i16 = 2316;
    pub const YOUR_SAYHA_S_GRACE_IS_FULLY_EXHAUSTED: i16 = 2317;
    // Transformation (G19): `ConditionPlayerCanTransform`'s cast refusals.
    pub const YOU_ALREADY_POLYMORPHED_AND_CANNOT_POLYMORPH_AGAIN: i16 = 2058;
    pub const YOU_CANNOT_TRANSFORM_WHILE_IN_THE_WATER: i16 = 2060;
    pub const YOU_CANNOT_TRANSFORM_WHILE_RIDING_A_GUARDIAN: i16 = 2063;
    /// `CanTransformSkillCondition`: a flying form east of `GRACIA_MAX_X`.
    pub const YOU_CANNOT_TRANSFORM_IN_THIS_LOCATION: i16 = 7364;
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
    /// "Only the clan leader is enabled."
    pub const ONLY_THE_CLAN_LEADER_IS_ENABLED: i16 = 236;
    /// "$s1 point(s) have been deducted from the clan's Reputation."
    pub const S1_POINTS_HAVE_BEEN_DEDUCTED_FROM_THE_CLAN_REPUTATION: i16 = 1787;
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
    pub const C1_CANNOT_ENTER_YET: i16 = 2100;
    pub const INSTANCE_ZONE_S1_S_ENTRY_HAS_BEEN_RESTRICTED_YOU_CAN_CHECK_THE_NEXT_POSSIBLE_ENTRY_TIME_WITH_INSTANCEZONE: i16 = 2720;
    pub const YOU_CANNOT_ENTER_AS_C1_IS_IN_ANOTHER_INSTANCE_ZONE: i16 = 2105;
    pub const YOU_CANNOT_ENTER_DUE_TO_THE_PARTY_HAVING_EXCEEDED_THE_LIMIT: i16 = 2102;
    pub const COMMAND_CHANNEL_INQUIRY: i16 = 13591;
    pub const YOU_ARE_NOT_IN_A_PARTY_SO_YOU_CANNOT_ENTER: i16 = 2101;
    pub const C1_IS_TOO_FAR_FROM_THE_INSTANCE_ZONE_ENTRANCE: i16 = 2096;
    pub const YOU_CANNOT_ENTER_BECAUSE_YOU_ARE_NOT_ASSOCIATED_WITH_THE_CURRENT_COMMAND_CHANNEL:
        i16 = 2103;
    pub const ONLY_A_PARTY_LEADER_CAN_MAKE_THE_REQUEST_TO_ENTER: i16 = 2185;
    pub const YOU_MUST_HAVE_A_MINIMUM_OF_S1_PEOPLE_TO_ENTER_THIS_INSTANCE_ZONE: i16 = 2793;
    pub const THE_MAXIMUM_NUMBER_OF_INSTANCE_ZONES_HAS_BEEN_EXCEEDED_YOU_CANNOT_ENTER: i16 = 2104;
    pub const THIS_INSTANT_ZONE_WILL_BE_TERMINATED_IN_S1_MIN_YOU_WILL_BE_FORCED_OUT_OF_THE_DUNGEON_WHEN_THE_TIME_EXPIRES: i16 = 2107;
    pub const THE_NUMBER_OF_INSTANT_ZONES_THAT_CAN_BE_CREATED_HAS_BEEN_EXCEEDED_PLEASE_TRY_AGAIN_LATER: i16 = 3148;
    // Enchanting (`RequestEnchantItem`, `RequestExTryToPutEnchantTargetItem`).
    pub const DOES_NOT_FIT_STRENGTHENING_CONDITIONS_OF_THE_SCROLL: i16 = 424;
    pub const THE_ENCHANT_VALUE_IS_DECREASED_BY_1: i16 = 13136;
    pub const THE_BLESSED_ENCHANT_FAILED_THE_ENCHANT_VALUE_OF_THE_ITEM_BECAME_0: i16 = 1517;
    pub const ENCHANT_FAILED_THE_ENCHANT_SKILL_FOR_THE_CORRESPONDING_ITEM_WILL_BE_EXACTLY_RETAINED: i16 = 6004;
    pub const C1_HAS_ENCHANTED_S3_UP_TO_S2: i16 = 3013;
    pub const YOU_CANNOT_ENCHANT_WHILE_OPERATING_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP: i16 = 1688;
    // The Balok battle.
    pub const THE_BOSS_EXTERMINATION_STARTS_IN_20_MIN: i16 = 13631;
    pub const THE_BOSS_EXTERMINATION_STARTS_IN_10_MIN: i16 = 13632;
    pub const THE_BOSS_EXTERMINATION_IS_ABOUT_TO_BEGIN: i16 = 13633;
    pub const MONSTERS_ARE_SPAWNING_ON_THE_BOSS_EXTERMINATION_BATTLEFIELD: i16 = 13634;
    pub const THREE_INTERMEDIATE_BOSSES_HAVE_SPAWNED: i16 = 13635;
    pub const TWO_INTERMEDIATE_BOSSES_HAVE_SPAWNED: i16 = 13636;
    pub const THE_FINAL_BOSS_HAS_APPEARED: i16 = 13637;
    pub const QUEEN_ISTINA_IS_HERE: i16 = 13638;
    pub const YOU_HAVE_WON_THE_BOSS_BATTLE: i16 = 13639;
    pub const YOU_HAVE_LOST_THE_BOSS_BATTLE: i16 = 13640;
    pub const YOU_HAVE_WON_THE_BATTLE_WITH_QUEEN_ISTINA: i16 = 13641;
    pub const YOU_HAVE_LOST_THE_BATTLE_WITH_QUEEN_ISTINA: i16 = 13642;
    pub const S1_HAS_EXPIRED: i16 = 6153;
    pub const C1_DIED_AND_DROPPED_S2_X_S3: i16 = 1208;
    pub const THANKS_TO_C1_S_FORTUNE_TIME_EFFECT_S2_X_S3_DROPPED: i16 = 13419;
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
/// count: `YOU_HAVE_OBTAINED_S1_X_S2` for a stack, `YOU_HAVE_OBTAINED_S1` for a
/// single item. (Adena and single enchanted items have their own messages —
/// callers with those cases branch before falling back to this.)
pub fn obtained_item_sm(item_id: i32, count: i64) -> Vec<u8> {
    if count > 1 {
        system_message_with(
            sm_ids::YOU_HAVE_OBTAINED_S1_X_S2,
            &[SmParam::ItemName(item_id), SmParam::Long(count)],
        )
    } else {
        system_message_with(sm_ids::YOU_HAVE_OBTAINED_S1, &[SmParam::ItemName(item_id)])
    }
}

/// Port of `serverpackets/SystemMessage.writeImpl` (the localisation branch
/// rewrites the packet as it is sent, see `data::localisation`): message id,
/// parameter count, then each parameter as a type byte + payload.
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
            SmParam::Byte(v) => {
                w.write_u8(20);
                w.write_u8(*v as u8);
            }
            SmParam::ElementName(v) => {
                w.write_u8(9);
                w.write_u8(*v as u8);
            }
            SmParam::SkillName { id, level } => {
                w.write_u8(4);
                w.write_i32(*id);
                w.write_i16(*level as i16);
                w.write_i16(0); // sub-level
            }
            SmParam::NpcName(template_id) => {
                w.write_u8(2);
                w.write_i32(1_000_000 + *template_id);
            }
            SmParam::ItemName(item_id) => {
                w.write_u8(3);
                w.write_i32(*item_id);
            }
            // Essence writes the castle, system string and instance name
            // ids as shorts.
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
            SmParam::InstanceName(id) => {
                w.write_u8(10);
                w.write_i16(*id as i16);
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

/// `SystemMessageId.S1_3` (id 2782, `"$s1"`) — the id the admin `ConfirmDlg`
/// uses, echoed back by the client in `DlgAnswer` so the reply can be matched
/// to its request.
pub const S1_3_MESSAGE_ID: i32 = 2782;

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
/// would have produced a subtly wrong packet.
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
            SmParam::Text(s) | SmParam::PlayerName(s) => {
                // `addString` — Java's Summon Friend prompt uses the plain
                // string form for the summoner's name, not the pc-name one.
                w.write_i32(0);
                w.write_string(s);
            }
            SmParam::Int(v) => {
                w.write_i32(1);
                w.write_i32(*v);
            }
            SmParam::ItemName(id) => {
                w.write_i32(4);
                w.write_i32(*id);
            }
            SmParam::ZoneName { x, y, z } => {
                w.write_i32(7);
                w.write_i32(*x);
                w.write_i32(*y);
                w.write_i32(*z);
            }
            // Nothing else has a caller yet; writing a wrong tag would
            // desynchronise the client's read of the whole packet, so an
            // unsupported param is dropped rather than guessed at.
            _ => {
                w.write_i32(0);
                w.write_string("");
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
