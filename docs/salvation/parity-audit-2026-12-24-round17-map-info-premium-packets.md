# Parity audit 17: map, info and premium packets (core-network batch 13, second half)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/network/`: `clientpackets/{RequestExChangeName,RequestInzoneWaitingTime,RequestGetBossRecord,RequestAllCastleInfo,RequestAllFortressInfo,RequestFortressMapInfo,RequestFortressSiegeInfo,RequestSiegeInfo,RequestSeedPhase,RequestShowMiniMap,RequestBuySellUIClose,RequestNetPing,BrEventRankerList,ObserverReturn,RequestWithDrawPremiumItem,RequestVoteNew}.java`, `serverpackets/{ExInzoneWaiting,ExShowSeedMapInfo,ShowMiniMap,ShowTownMap,ShowCalculator,ExTacticalSign,ExMultiSellResult,NetPing,ObservationMode,ObservationReturn,ExRedSky,SunRise,SunSet,ShowXMasSeal,ExBrBroadcastEventState,ExGetPremiumItemList,ExVoteSystemInfo,ExChangeClientEffectInfo,ExShowChannelingEffect,Ride,ExBirthdayPopup,ExBrLoadEventTopRankers,ExBrPremiumState,ExNeedToChangeName,ExNotifyPremiumItem,ExSubPledgeSkillAdd}.java`, `enums/SayuneType.java`, with the parts of `Player.java` (`loadPremiumItemList`, `updatePremiumItem`, `deletePremiumItem`, `storeItemReuseDelay`, `addItem`, `giveRecom`, `enterObserverMode`/`leaveObserverMode`, `mount`/`dismount`, `setPremiumStatus`), `managers/{InstanceManager,PremiumManager}.java` and the opcode tables (`ClientPackets`, `ExClientPackets`, `ServerPackets`) they lean on. Port = `crates/gameserver/src`: `game_loop/client/{dispatch,user_commands}.rs`, `game_loop/space/{instances,observation,sayune}.rs`, `game_loop/items/premium_items.rs`, `game_loop/character/reco.rs`, `game_loop/admin/{premium,mounts}.rs`, `game_loop/party/tactical.rs`, `network/server_packets/{party,quest,manor,door,effect,movement,npc,char_info,multisell,opcodes}.rs`, `network/client_packets/{opcodes,ex_opcodes}.rs`, `db/{commands/social,queries/character_load,queries/character_store}.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise the reason it was left.

Line numbers on the port side are from before this pass. The pass was built and passed clippy and `cargo dupes check`; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round17_map_info_premium_packets_tests.rs`.

Every opcode in the batch was checked against Java's three tables: the 12 ex client ids (0x38 `RequestExChangeName` … 0xBA `RequestInzoneWaitingTime`), the 4 base client ids (0x6C, 0xAA, 0xB1, 0xC1) and the 24 server ids all match. Every server packet's body was compared field by field.

## 1. Instance zone window

Java `RequestInzoneWaitingTime`, `ExInzoneWaiting`, `InstanceManager.getPlayerInstance`/`getAllInstanceTimes` vs `dispatch.rs`, `user_commands::send_inzone_waiting`, `instances::{current_template_id, instance_times_left}`, `server_packets::ex_inzone_waiting`.

1. **V: the window named the instance the player stood in, not the one they were bound to.** `ExInzoneWaiting` reads `getPlayerInstance(player, false)`, whose `false` walks the live instances for `isAllowed(player)`. So a player who stepped out of a running instance still sees it as current, and a GM visiting one that does not list them sees -1. The port read the instance of the player's position. **F** `current_template_id` asks `allowed_instance_of`; the party waiting-room list (`ExListPartyMatchingWaitingRoom`, the same Java call) uses the same helper and is fixed with it. Test `the_inzone_window_names_the_instance_the_player_is_bound_to`.
2. Compared and matching: `_hide = readByte() == 0` and the leading `!hide` byte, the `/instancezone` user command's `hide = false`, the expired penalties deleted (memory and DB) before listing, seconds left truncated as `TimeUnit.toSeconds`.

## 2. Castle, fortress, siege and seed info requests

Java `RequestAllCastleInfo`, `RequestAllFortressInfo`, `RequestFortressMapInfo`, `RequestFortressSiegeInfo`, `RequestSiegeInfo`, `RequestSeedPhase`, `ExShowSeedMapInfo`, `PartyMemberPosition` vs `dispatch.rs`, `server_packets::{party_member_position, ex_show_seed_map_info}`.

1. Compared and matching: the castle request's `ExShowCastleInfo` plus `PartyMemberPosition` (every member, self included) for a party member; the fortress list; the map info for a known fort or `ActionFailed` for an unknown id; one `ExShowFortressSiegeInfo` per fort under siege; `RequestSiegeInfo` empty in Java and dropped; the seed map's 2 rows (`2770 + SoD state`, Seed of Infinity's fixed 2766). The residence server packets themselves were audited in round 16 (castles-forts).

## 3. Maps, calculator, Christmas seal, town map

Java `RequestShowMiniMap`, `ShowMiniMap`, `ShowTownMap`, `ShowCalculator`, `ShowXMasSeal`, `handlers/items/{Maps,Calculator,SpecialXMas}`, `StaticObject` vs `dispatch.rs`, `items/etc_item.rs`, `community_board/drop_search.rs`, `combat/target.rs`, `server_packets::{show_mini_map, show_town_map, show_calculator, show_xmas_seal}`.

1. Compared and matching: `ShowMiniMap(0)` for the map button, the item's id for a map item, `-1` from the drop search; the trailing Seven Signs byte 0; the town map's `"town_map." + texture` (the port adds the prefix in the builder rather than at the static object, same bytes); calculator and seal keyed by item id.

## 4. Tactical signs, multisell result, buy/sell close, net ping, event rankers

Java `ExTacticalSign`, `Party.{addTacticalSign,applyTacticalSigns}`, `ExMultiSellResult`, `MultiSellChoose`, `RequestBuySellUIClose`, `RequestNetPing`, `NetPing`, `BrEventRankerList`, `ExBrLoadEventTopRankers` vs `party/tactical.rs`, `commerce/multisell.rs`, `dispatch.rs`.

1. **M: `ExMultiSellResult`'s count.** `MultiSellChoose` passes `addedItem.getCount()`, the whole stack after the add; the port passes the amount the exchange gave. Left: what the client does with the field is not known, and the call site is the multisell exchange's (economy), not this batch's.
2. Compared and matching: the tactical sign's `(target, token)` body and its three placing arms plus the join/leave refresh; the result packet's byte/int/int layout; `RequestBuySellUIClose` → `sendItemList` behind `isInventoryDisabled` (the same refresh as `RequestItemList`); `NetPing` with the game time (round 7); `BrEventRankerList` answering with Java's TODO zeros (round 7).

## 5. Observation mode

Java `ObserverReturn`, `ObservationMode`, `ObservationReturn`, `Player.{enterObserverMode,leaveObserverMode,setObserving}` vs `space/observation.rs`, `server_packets::{observation_mode, observation_return}`.

1. **M: `ObserverReturn` from an Olympiad spectator.** Java's guard is `inObserverMode()`, one flag for both kinds, so the packet would take an Olympiad spectator back through the plain `leaveObserverMode`. The port answers it for the plain observer only. Left: the Olympiad window leaves through `RequestOlympiadObserverEnd`; the client does not send `ObserverReturn` there.
2. **M: `setBlockActions` and the IDLE intention.** Left, as the code already says: the observer's own gates (`Action`, `useMagic`, the move refusal) cover what the block does, and the teleport back leaves the player idle.
3. Compared and matching: `ObservationMode`'s `x, y, z, 0, 0xC0`; `ObservationReturn` at the return point after the teleport; target dropped on both legs; a GM stays invisible and invulnerable on the way out.

## 6. Sky, sun and event state

Java `ExRedSky`, `SunRise`, `SunSet`, `ExBrBroadcastEventState`, `ExChangeClientEffectInfo`, `ExShowChannelingEffect` vs `server_packets/effect.rs`, `quest.rs`, `admin/effects.rs`, `items/cursed_weapon.rs`, `scripts/{seasonal_events,ice_queens_castle_battle}.rs`, `quests/{ctx_ai,ctx_instance}.rs`.

1. Compared and matching: `ExRedSky(duration)` from `//atmosphere red` and the cursed weapon's 10 s; the bodyless sun packets (sent only by `//atmosphere` in Java); `ExBrBroadcastEventState`'s two-argument form, whose null strings Java writes as a lone terminator, the port as `""` (same bytes); the Freya hall state `(0, 0, 1|2)`; the channeling chain's caster/target/state.

## 7. Premium items, premium state

Java `ExGetPremiumItemList`, `RequestWithDrawPremiumItem`, `ExNotifyPremiumItem`, `ExBrPremiumState`, `Player.{loadPremiumItemList,updatePremiumItem,deletePremiumItem,addItem,setPremiumStatus}`, `PremiumManager` vs `items/premium_items.rs`, `admin/premium.rs`, `db/commands/social.rs`, `db/queries/character_load.rs`.

1. **M: a withdrawn item never dropped from a full bag.** `addItem(TRANSFER, …, true)` drops the created item at the player's feet when the bag is past its slot limit afterwards; the withdrawal's "under 90 %" gate does not stop several non-stackables from crossing it. The port only added. **F** `premium_items::give` adds through `add_item_dropping_overflow`. Test `a_dimensional_item_past_the_slot_limit_drops_at_the_feet`.
2. **M: the herb arm of `addItem`** (an `exImmediateEffect` etc item is cast, not kept). Left: no Dimensional Merchant item is a herb.
3. **M: `ExBrPremiumState` at expiry while online** (coverage note "the port has no expiry timer"). The timer exists now (`PremiumExpire`, armed at login and by `addPremiumTime`); it had no test. **F** test `premium_running_out_online_sends_the_state`.
4. Compared and matching: the list's `long num, int itemId, long count, int 0, string sender` rows in ascending number (Java's `ConcurrentSkipListMap`, the port's `BTreeMap`); the withdrawal's guard order (count, owner with the punishment, empty list with the punishment, weight/90 % slots, transaction, unknown number, count short) and messages; the remainder updated or the row deleted, then the refreshed list or "no more items"; `loadPremiumItemList`'s columns; `updatePremiumItem`/`deletePremiumItem` keyed by `(charId, itemNum)`; `ExNotifyPremiumItem` at login when items wait; `ExBrPremiumState`'s `objectId, byte`.
5. Backlog: `storeItemReuseDelay` (the other half of the round-10 line) was also compared: every live item stamp with time left, replaced as a set for the character, with `reuseDelay` and the absolute end. Matching.

## 8. Recommendations, Ride, Sayune

Java `RequestVoteNew`, `ExVoteSystemInfo`, `Player.giveRecom`, `Ride`, `Player.{mount,dismount}`, `SayuneType`, `SayuneRequest`, `MoveToLocation`'s Sayune teleport vs `character/reco.rs`, `admin/mounts.rs`, `space/{sayune,position}.rs`.

1. **M: the fake-player arm of `RequestVoteNew`.** Left: fake players are off on the dist (`EnableFakePlayers = False`), as the code records.
2. Compared and matching: the vote's guard order and messages, `incRecomHave`/`decRecomLeft` capped at 255/0, both `ExVoteSystemInfo`s and the user-info refreshes; `ExVoteSystemInfo`'s zero bonus fields and its other senders (login, level up, daily reset, `GiveRecommendation`); `Ride`'s body with the bare `npcId + 1000000` (also on dismount) after the mount state is set or cleared; `SayuneType`'s three ordinals and the start/multi-way/one-way choice.

## 9. n/a and logging-only packets

1. `RequestExChangeName` and `RequestGetBossRecord` only log in Java; dropped. `ExNeedToChangeName` has no sender (named only in a Javadoc), `ExBirthdayPopup`'s one send is commented out in `EnterWorld`, and `ExSubPledgeSkillAdd` needs a squad skill from `RequestAcquireSkill`'s sub-pledge tree, which Salvation's `skillTrees` do not ship. All three confirmed n/a.

## Behaviour changes other tests may see

- `ExInzoneWaiting` and the party waiting-room list report the instance a player is allowed in rather than the one they stand in; a test that moves a player into an instance without `add_allowed` now sees -1.
- A Dimensional Merchant withdrawal into an over-full bag drops the last item created and adds "You have dropped $s1."

## Left

- `ExMultiSellResult` carries the amount given, not the stack size Java writes (client use unknown; call site in the multisell exchange).
- `addItem`'s herb arm on a premium withdrawal (no premium herb).
- `ObserverReturn` from an Olympiad spectator (the client leaves through `RequestOlympiadObserverEnd`).
- `setBlockActions`/IDLE on observation mode (covered by the observer's own gates).
- `RequestVoteNew`'s fake-player arm (fake players off).
