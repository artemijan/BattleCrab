# Parity audit 18: castles, fortresses, clan services (scripts batch 4)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `dist/game/data/scripts/`: `ai/others/{Ballista,CastleSideEffect,SiegeGuards}.java`, `ai/others/{CastleAmbassador,CastleBlacksmith,CastleChamberlain,CastleCourtMagician,CastleDoorManager,CastleMercenaryManager,CastleTeleporter,CastleWarehouse,ClanTrader,FameManager,FortressArcherCaptain,Proclaimer,ProvisionalHalls,SupportUnitCaptain,WyvernManager}/*.java`, `instances/{CastleDungeon,FortressDungeon}/*.java`, `village_master/{AllianceMaster,ClanMaster}/*.java` (22 units), with the core they lean on (`Castle.{openCloseDoor,getDoor,setDoorUpgrade,updateFunctions}`, `Defender.java`, `AttackableAI.thinkActive`'s `returnHome` call, `InstanceScript.enterInstance`, `RequestAcquireSkill.showSubUnitSkillList`, `Player.storeMe`/`deleteMe` order). Port = `crates/gameserver/src`: `scripts/{fortress_services,castle_services,castle_chamberlain,clan_trader,fame_manager,proclaimer,provisional_halls,siege_guards,wyvern_manager,castle_dungeon,fortress_dungeon,alliance_master,clan_master}.rs`, `game_loop/siege/{doors,treasury}.rs`, `game_loop/fort/{owner,npcs,mod}.rs`, `game_loop/combat/target.rs`, `game_loop/npc/ai/think.rs`, `game_loop/clans/clan_skills.rs`, `game_loop/net/persistence.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" with the reason.

The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round18_castle_fort_scripts_tests.rs`. Round 16 (`parity-audit-2026-12-24-round16-castles-forts.md`) audited the castle and fortress model, the functions and `Defender`; this pass took its §4.4 backlog line (the siege guard AI) as part of `SiegeGuards`.

## 1. CastleChamberlain

Java `CastleChamberlain.java` vs `scripts/ai/others/castle_chamberlain.rs`, `game_loop/siege/{treasury,doors}.rs`. The coverage row said "manor bypasses only"; the whole console is ported (reports, vault, doors, door and trap upgrades, the five functions, banish, siege list, products, cloak, crown) and was compared branch by branch.

1. **V: the lord got the wrong cloak.** `give_cloak` gives `LORD_CLOAK_OF_LIGHT` 34996 (Cloak of Radiant Light) or `LORD_CLOAK_OF_DARK` 34997 (Cloak of Cold Darkness) by the castle's side. The port gave 34925/34926, the court magician's member cloaks. **F** the ids. Test `the_chamberlain_gives_the_lords_own_cloak`.
2. **J: a negative withdrawal credits the treasury.** `withdraw` parses the amount with `Long.parseLong` and checks only `amount <= treasury`; `withdraw -500` adds 500 to the vault and "pays" the player nothing. The port did the same. **F** (J, fixed) a negative amount moves nothing and returns the main page. Test `a_negative_withdrawal_moves_nothing`.
3. **M: any door in the world from the bypass.** `operate_door` goes through `Castle.openCloseDoor`, which acts on `getDoor(doorId)` — the castle's own doors (those in its siege zone). The port opened or closed whatever door id the bypass named. `upgrade_doors_confirm` likewise needs `castle.getDoor(doors[0])` and `setDoorUpgrade` finds each door by the same lookup; the port upgraded any door. **F** `siege::doors::castle_door`/`open_close_door`; the chamberlain's own copy of a close-by-id search is gone. Test `the_chamberlain_moves_only_its_castles_doors`.
4. Compared and matching: the rights (`isOwner`, `isMyLord`, each `ClanAccess` against the port's `CS_*` bit by ordinal), `fort_status` (the fortress list, the 1300133/1300134 type and 1300122–1300124 state strings), `siege_functions` (`isDomainFortressInContractStatus`, the first two fortresses for Gludio and Aden), `manage_doors`/`upgrade_doors` pages, the trap pages (Aden's `17a`), `upgrade_trap_confirm`, `receive_report`, the vault pages and `deposit` (`0 < amount < MAX_ADENA`), `manage_functions`, banish, `doors`, `funcConfirmHtml`/`funcReplace`/`getFunctionFee`/`getFunctionRatio`, `set_func` (lease from the buyer's inventory, as `updateFunctions`), `functions`, `teleport`/`goto` (the `tel<level>` list and its level check), `buffer`/`cast_buff` (the 28 buffs), `list_siege_clans`, `manor` (the `ALLOW_MANOR` line), `products`/`buy` (taxed), `give_crown`. A door price of 0 (an invalid level only a forged bypass names) is refused rather than upgrading for free; `cast_buff` compares the NPC's MP with the whole cost (Java compares `mpConsume` alone and then fails the cast in `checkUseConditions`, so the result is the "not enough MP" page either way).
5. The manor bypass listener (`onNpcManorBypass`) was audited with the manor (R4) and not redone.

## 2. Castle staff

Java `CastleBlacksmith`, `CastleCourtMagician`, `CastleDoorManager`, `CastleMercenaryManager`, `CastleSideEffect`, `CastleTeleporter`, `CastleWarehouse` vs `scripts/ai/others/castle_services.rs`, `game_loop/npc/area.rs`.

1. **M: the doorman moved any door.** `CastleDoorManager.manageDoors` goes through `Castle.openCloseDoor` (the castle's own doors). **F** through `siege::doors::open_close_door`, as §1.3. `others_scripts_tests.rs`'s doorman test now places Gludio's gates where they stand.
2. **M: a bare `manageDoors`/`teleport` showed nothing.** Java answers `isOwningClan && hasMoreTokens` with the console action and anything else with the `-no` page; the port returned nothing when the argument was missing. **F**.
3. **M: a second copy of `CS_OPEN_DOOR`.** `castle_services.rs` defined its own constant beside `model::clan::CS_OPEN_DOOR`. **F** the model's is used.
4. Compared and matching: the blacksmith's `hasRights` and its single `-02` page; the warehouse pages, `Receive` (the Blood Alliance count paid and reset) and `Exchange` (one for 30 Blood Oaths); the mercenary manager's rights, siege page, `limit` pages (Aden, Rune, the rest) and `buy` (window untaxed); `CastleSideEffect` (every castle's `ExCastleState` on entering the nine town zones); the teleporter's pages, the mass teleport (30 s, 8 min with the towers down, the region-wide shout, `oustAllPlayers`, armed once), `teleportMe` (the two rolls of `getTeleportLocation`, post 5 for the owner's leader); the court magician (F143's 793 for the R85 active list kept; the 43-entry common list with `chance <= 42`; the class-specific list by `AWAKENED_CT` place; `squadSkill` ending in "no other skills" since Salvation ships no sub-pledge tree; `clanTeleport` through `CallPc.checkSummonTargetStatus`; the side cloak once).

## 3. Fortress staff and the ballista

Java `FortressArcherCaptain`, `SupportUnitCaptain`, `CastleAmbassador`, `Ballista` vs `scripts/ai/others/fortress_services.rs`, `game_loop/fort/{owner,npcs,mod}.rs`.

1. Compared and matching: the archer captain's two pages; the support unit captain's rights, `giveTalisman` (the court magician's ladder; the last band's `getRandom(46)` with 42–45 giving White Talisman - Fire), `squadSkill`; the envoy (`signed`/`rejected` by state, the three-second leave, the hour's stay ending in independence, a lordless castle sending nobody, F260's leader-only answers kept); the ballista (core AI off, undying, 40 % of a targeted Ballista Bomb, the reputation for a level-5 clan during the siege).

## 4. SiegeGuards and the Defender

Java `SiegeGuards.java`, `actor/instance/Defender.java`, `AttackableAI.thinkActive` vs `scripts/ai/others/siege_guards.rs`, `game_loop/npc/ai/think.rs`, `game_loop/combat/target.rs`, `game_loop/siege/battlefield.rs`.

1. **M: a siege guard talked and attacked at any height.** `Defender.onAction` (inherited by `FortCommander`): the second click attacks when the guard is auto-attackable, not a corpse and within 600 in height; otherwise the player walks up if out of reach and nothing more — a guard never opens a chat window. The port used the generic NPC click (no height limit, the talk path for a non-attackable guard). **F** a `Defender` branch in `interact_with_npc`. Test `a_siege_guard_click_attacks_within_600_and_never_talks`.
2. Compared and matching: the four id lists (504 ids, the stationary mercenaries including the battlefield gatekeepers); `onSpawn` (no random walk, only swordsmen and pikemen move); `onAttack`'s `stopHating` of another field's defender; the aggro scan (the port's every-think guard scan in `think.rs` against `AggroCheckTask`'s three-second one: anyone but a registered defender, in sight); the despawn at the siege's end (`siege/mod.rs`, `fort/npcs.rs`).
3. Compared and matching: `Defender.returnHome`'s 40 (and `FortCommander`'s 200). `AttackableAI.thinkActive` calls `returnHome` only past `MaxDriftRange` (300), which already lies outside both radii; the port's walk home in `think_active` (drifted past 300, nothing to chase, a mobile NPC) gives the same result, and an immobile guard stays (Java's `getWalkSpeed() <= 0`).
4. **M: `Defender.addDamageHate`'s zero-hate skip** (a registered defender's 0-damage, aggro ≤ 1 hate is dropped). Left: core AI hate plumbing; the port's guard scan already leaves defenders out.
5. **J: `Defender.useMagic` heals the wrong side.** Its heal target is the lowest-HP `Defender` or a player with `siegeState == 2` who is *not* registered on this field — another castle's defender. Left: NPC heal targeting is core AI (`npc/cast.rs`); when it is taken up the fix is the registered defenders.

## 5. Wyvern, fame and clan traders, the proclaimer

Java `WyvernManager`, `FameManager`, `ClanTrader`, `Proclaimer` vs `scripts/{wyvern_manager,fame_manager,clan_trader,proclaimer}.rs`.

1. **M: Valens was missing.** Java's `MANAGERS` lists 35638 (Valens, Fortress of the Dead) as a clan-hall wyvern manager; the port did not register him. **F**. Test `valens_answers_and_wants_a_strider`.
2. **M: the siege refusal hit the wrong people.** `RideWyvern` (with `AllowRideWyvernAlways` off and `AllowRideWyvernDuringSiege` off) refuses a clan *leader* in a siege — the player in a live siege zone or the manager's residence under siege — unless the castle where the manager stands is his clan's, with "You cannot summon a wyvern during a siege." The port refused anyone, made no lord exemption and had other words. **F**.
3. **M: no strider rule message.** `mountWyvern` sends `YOU_MAY_ONLY_RIDE_A_WYVERN_WHILE_YOU_RE_RIDING_A_STRIDER` (1249) with page `-05` when the player is not on a strider at all. **F** (and the id added to `sm_ids`).
4. **J: anyone in the clan could trade at the clan trader.** `ClanTrader.onFirstTalk` shows the exchange to the leader or a `MEMBER_FAME` holder only, but `exchange-ba/bo/ke` check nothing, so any member's forged bypass turned items into reputation. **F** (J, fixed) the same right on the exchanges (`-06` otherwise). Test `the_clan_trader_refuses_a_member_without_the_right`.
5. Compared and matching: the wyvern pages (`Return`, `Help`'s two pages, the Dusk page for castle managers), `isOwnerClan` by type, the fee and level, the exchange; the fame manager (both trades, the level-40 second-class gate, the pages); `repinfo`; the proclaimer (the whisper, the owner page, Blessing of Light, the Dark-side page).

## 6. Provisional halls

Java `ProvisionalHalls.java` vs `scripts/ai/others/provisional_halls.rs`.

1. Compared and matching: the nine halls in Java's order, the weekend gate, the leader and hideout checks, the price, the lease dated from Saturday 00:01, the hall owner set and revoked, the restart re-arm (at least a second, 30 s early), `enter`/`leave` with the stored return point and its default, the reset a minute early. The week and midnight are reckoned in UTC like the rest of the port's calendar code, where Java's `Calendar` uses the host's zone.

## 7. Castle and fortress dungeons

Java `CastleDungeon.java`, `FortressDungeon.java`, `InstanceScript.enterInstance` vs `scripts/{castle_dungeon,fortress_dungeon}.rs`.

1. Compared and matching: the warden → template maps, the three gang rows and the two-minute spawn, the status steps, the marks shared among those at cond 1 of 511/512, the finish, the day lock per template (persisted, F251/F260), the fortress state pages, GMs skipping every check.
2. **M: the order of the refusals.** Java checks the instance template's own conditions before the script's (`validateConditions`), so a party failing both sees the template's page; the port asks the script's first. Left: the template conditions run inside the shared `enter_instance`; only the page differs.

## 8. AllianceMaster and ClanMaster

Java `AllianceMaster.java`, `ClanMaster.java` vs `scripts/{alliance_master,clan_master}.rs`, `game_loop/clans/{clan_skills,membership,mod}.rs`, `game_loop/character/subclass.rs`.

1. **M: seven made-up leader pages.** The port's `LEADER_REQUIRED` had `9000-12a` … `9000-15` besides Java's four; this dist ships none of those pages. **F** Java's four.
2. **J: Clan Advent outlived the leader's absence.** `ClanMaster` lights Clan Advent while the leader is online and strips it on logout, but `Disconnection` stores the player before `deleteMe` fires the (asynchronous) logout listener, so the aura is saved with the buffs and a member logging in later with the leader away has it back. The port saved it the same way. **F** (J, fixed) `buffs_to_save` skips Clan Advent; login relights it by the listener's rule. Test `clan_advent_is_not_saved_with_the_buffs`.
3. Compared and matching: the alliance menu and its clan gate; the clan pages; the five Clan Advent listeners (login, logout, profession change, clan join, clan leave), whose stale "not ported" note in `clan_master.rs` is corrected.

## Left

- §4.4 `Defender.addDamageHate`'s zero-hate skip for a registered defender: core AI hate plumbing.
- §4.5 (J) `Defender.useMagic` heal target (Java picks another field's defenders; the fix is the registered ones): core AI (`npc/cast.rs`).
- §7.2 The dungeons ask the script's conditions before the template's: only the refusal page differs.
