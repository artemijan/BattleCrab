# Parity audit, 2026-12-22

Read-only comparison of the port with Java `368d1d560b0`, by area. Every line
is a finding from reading both sides; none was run. **V** = re-read and
confirmed by hand afterwards, **F** = fixed. Unmarked lines are still to be
verified before they are fixed. Rust paths are under
`crates/gameserver/src/`.

## Status, 2026-12-22 evening

The findings below were fixed the same day, by area, and the suite is green
(4652). What is **not** fixed:

- **Drops.** The grouped drop roll and its occurrence test stay as Java
  writes them: `drop_parity_tests` holds the port to Java's roll order, and
  the "one roll per group" reading is a change of drop rates, not a repair.
- **Exp.** Java's party branch charges vitality on a raid; not ported.
- **Death.** The clan siege kill/death counters (no fields on the clan).
- **Resurrection.** The dialog is still the server-rendered sentence (sm
  1510 and the long / pc-name tags of `ConfirmDlg` are missing);
  ResurrectionSpecial's reviver (`ActiveBuff` keeps no effector);
  `teleport_to_town` lands unscattered.
- **Shots.** Monsters' shots (`<shots>` is not parsed), the blessed beast
  spiritshot (no blessed flag on a summon's charge), beast auto-shots on
  unsummon, fishing shots (rod, grade, Golden).
- **Enchant.** Seven system messages with no id in `sm_ids` (355, 303, 424,
  1688, 3013, 6004, 1517), the announce line among them.
- **Stores.** Duel and fishing in store mode refuse without Java's line
  (2017, 1638 missing from `sm_ids`).
- **Warehouse.** For an offline recipient, freight neither merges stacks nor
  counts the rows already there (`add_freight_items`).
- **Multisell.** A list with no `<npcs>` is still allowed from any NPC; an
  enchanted ingredient is matched at exactly its level.
- **Board.** The 500 ms between the map and the radar on an NPC trace.
- **Gatekeepers.** The quest-recommendation landing pages (30006, 30134,
  30256, 30848); the epic-transform block on the `chat` verb.
- **Class change.** `restoreEffects` and the recipe book on a class switch
  (the port keeps neither per class); NoblessMaster's item cost and level.
- **Q10338** is still hidden from an active dual class by its start
  condition, as in Java.
- UTC where Java uses server time (instance resets, half-price window,
  Olympiad class week): the hosts run in UTC.

Corrections to the findings: resurrection *is* refused on a siege field in
Java (`targethandlers/PcBody`, the battleground line only), so that rule
stays, with the battleground scroll let through; freight was already
flood-gated by opcode; the map regions' `isOther` list is never read by
Java.

Several local `const`s carry message ids that belong in `sm_ids` (298, 1208,
608, 609, 282, 709, 710, 2960, 1399, 1556, 1606).

## A. Core loop

### Drops
- **V F** Auto-looted adena is discarded with `AutoLoot = False` (shipped):
  `give_item` returned early (`combat/death/rewards.rs`). Party path too.
- Drops are rolled for the top individual; Java rolls for the top party's
  leader when the party out-damaged him (`rewards.rs:128-140`).
- Ground drops are not scattered (Java ±70, z+20; one object per
  non-stackable with MultipleItemDrop).
- No raid drop announcement (`C1_DIED_AND_DROPPED_S3_S2_S`).
- A raid drop with no command-channel claim has no 15 s owner protection.
- Amount rounding differs only with fractional amount bonuses.

### Exp and SP
- Level-gap table is another table: Java gives nothing at a gap of
  `MonsterExpMaxLevelDifference` (11) either way and reduces only an 85+
  player 3-10 levels below the mob; the port reduces players above the mob,
  never zeroes, and never reads the key (`model/formulas/progression.rs:7-19`).
- Party exp can be paid twice when a member who dealt damage is dead at the
  kill (`rewards.rs` ~305-372).
- Raid and grand boss exp gets vitality and exp bonuses; Java's does not
  (`RaidBossUseVitality = False`). Java's party branch still consumes
  vitality on a raid; the port does not.
- No over-hit bonus in the party branch. A dead solo attacker is rewarded.
- Party validity ignores the instance; range is 2D where Java's is 3D.

### Player death
- A siege zone counts as a free-death zone whether or not a siege runs: no
  exp loss, no Shilen's Breath, no war credit (`space/zones.rs`,
  `death/player_death.rs:128-150`, `shilens_breath.rs:52-53`).
- An active siege is not a PvP zone for kills and drops: karma and PK count
  are given, a PK can drop items; clan siege kill/death counters are missing.
- The lost-exp record is not cleared at death, at To Village or on a subclass
  change: a later resurrection restores exp from an older death.
- A cursed-weapon wielder or flag carrier still loses exp; so does anyone
  killed by a cursed-weapon wielder.
- Karma is not cut by a quarter on death.
- A PK killed by a monster or guard drops nothing (Java rolls the karma drop).
- Reputation changes from a kill bypass `set_reputation`: no message.
- Killing or attacking another player's summon: no karma, no flag.
- Minor: the 10% exp cap, academy members in the war quarter, karma drops
  not scattered and unannounced, title colour refreshed on PK kills.
- Not traced: deaths with no killer.

### Resurrection and restart
- `revive_request` is not cleared by a revive: ignoring a dialog and going to
  the village refuses every later resurrection.
- Die packet's To Village flag uses the wrong state (Charm of Courage,
  Salvation deaths show no button).
- A pet raised by a plain Resurrection gets 1 HP / 0 MP (Java 65% HP).
- **To Village, Escape or a board teleport inside an instance leaves the
  player tagged with the instance** (`death/restart.rs:442`): they land in an
  empty town. Same root cause in the community board and instance sections.
- Chaotic respawn points, the siege "other" spawns and the banned-race
  redirect of the map regions are not loaded.
- No landing scatter (±50). Revive waits for the client's Appearing.
- No jail handling in restart. Bad restart types fall through to town.
- The port refuses single-target resurrection on an active siege field; Java
  never does (`ConditionPlayerCanResurrect` is unused).
- The dialog is a server-rendered sentence instead of the client string with
  name, exp and power; any DlgAnswer is routed to the revive handler while a
  request is pending; ResurrectionSpecial names the dead player as reviver.
- The instance dead-eject timer is not cancelled on revive.

### Shots
- The charge is spent per target, not per cast (AoE: first target only).
- A soulshot is spent by any non-magic skill, potions and buffs included
  (Java: only skills with a physical attack effect).
- No recharge after a cast or a landed hit; the spiritshot cast-speed bonus
  is lost after the first cast.
- A weapon swap keeps the charge. Monsters never use shots (`<shots>`).
- Running out: no `ExAutoSoulShot(off)` nor message, the icon stays lit.
- Summon shots: no confirm packet, soulshot only, beast shots by hand do
  nothing, Blessed Beast Spiritshot is plain, not disabled on unsummon.
- Fishing shots: no rod/grade check, Golden shot doubles instead of
  guaranteeing.

### Enchanting
- A broken +N item returns base crystals only; `crystal_count_at` ignores
  +1..+3.
- Blessed scroll + blessed support is always refused (22 supports).
- No enchant system message of any kind; no +6/+7/+15 announce or firework.
- No private-store / trade gate; the window opens while mounted or casting;
  cancel sends no `EnchantResult(2)`.

## B. Economy

### Private store
- Every Java path that clears the store type exists in the port; both depend
  on the client's quit packet.
- **Buy store: selling into it fails whenever the seller lacks an earlier
  wanted line** — the list is filtered but the slot indexes the full list
  (`commerce/private_store.rs:1103-1127`, `1236-1245`).
- **Package-sale stores cannot be opened by a customer**
  (`is_store_owner` is type 1 only).
- The first store of a session opens with an empty title (`handle_set_msg`
  needs the component to exist).
- Items with reference price 0 never appear in the sell manage list; listed
  stackables are not reduced.
- Clicking a store opens the window at any distance instead of walking up.
- `PrivateStoreMsg` is broadcast, Java echoes to the owner only.
- A wanted line keeps the packet's enchant (Java always +0).
- Store spacing ignores collision radii and instances.
- Sit/stand has no `_sittingInProgress` guard: stand-up twice within 2.5 s
  can leave a store owner flagged standing.
- Store mode is not checked by duel, enchant and fishing.
- Manufacture: opcode 0xB9 is handled (Java: null); action 51 has extra
  refusals.

### Trade
- Matches.

### Warehouse
- Withdraw with nothing stored opens an empty window instead of the message.
- Clan warehouse refusals are silent; a privileged non-leader cannot view.
- Freight: the 200-slot cap ignores what is already there; offline delivery
  does not merge stacks; no flood gate; no active-trade check.

### Mail
- COD payment sends no adena messages.
- A rejected mail notifies the sender twice.
- Expired system mail with attachments goes to warehouse rows of owner -1
  (Java: the receiver's warehouse): the items are lost.

### NPC shops
- Refund stacks are not merged (the 12-entry cap fills sooner).
- Multisell: no NPC re-validation (range, instance); amount cap 999 999
  instead of `MultisellAmountLimit`; enchanted ingredients refused silently
  (177 rows, Ferris's list among them); product `enchantmentLevel` not
  applied; no window re-send; clan reputation deducted before the adena
  check; equipped and enchanted copies can be consumed; enchant carry-over
  only for inventory rows.
- A list with no `<npcs>`: Java allows no NPC, the port allows all.

## C. Group and town

### Party
- **Items picked up from the ground ignore the loot rule** and ground adena
  is not shared (`items/ground_items.rs:281-378`).
- The adena split drops the remainder; a share of 0 gives nobody anything.
- The looter is picked without the inventory-capacity filter.
- Sweep in a party: no party message, adena not split.
- The joiner gets "C1 has joined" about themselves; a declined first invite
  sends no "dispersed"; coliseum refusals and non-leader leader change are
  silent; leadership can go to a member in a duel; a loot vote dies silently
  when a member leaves.

### Clan
- **Clan war needs level 3 (Java 5); stopping costs 500 reputation (Java
  10,000); surrender 500 (Java 5,000)** (`clans/wars.rs`).
- The attacker can make a war mutual alone.
- Academy members get the 1-day join penalty.
- Non-ASCII clan names are refused (Java: any letter or digit).

### Community board
- The combat check treats siege-zone geometry as "in siege": anyone standing
  in a castle or fortress siege area cannot use the board
  (`community_board/util.rs:101-106`).
- Fake death is not blocked. The karma gate also blocks the retail tabs.
- Board teleport does not leave the instance.
- **Clan notice text is not sanitised: a leader can inject HTML and bypass
  links into members' login popup** (`community_board/clan.rs:255`,
  `client/lobby.rs:1137-1160`).
- Region detail page missing; clan list, clan home and notice pages are
  simplified; notice write sends no message and does not truncate.
- Drop search: chance shown with two decimals; NPC trace opens no map.

### Gatekeepers
- A dead player is charged and not moved; a fake-death player is moved.
- No epic-transform block, no quest-zone priority buttons, no
  quest-recommendation landing pages, no fee "disappeared" messages.

### Instances
- Any teleport but `instances::exit` leaves the player in the instance (see
  Resurrection).
- Logging out inside does not start the empty-destroy timer.
- The generic re-entry check (`C1_MAY_NOT_RE_ENTER_YET`) is missing: Nornil's
  Garden and Kimerian Common have no lockout.
- A stale empty-destroy task destroys a re-entered instance early.
- Daily and weekly resets, the gatekeeper half-price window and the Olympiad
  class week are in UTC where Java uses server time.

### Olympiad registration
- Matches, but for the deliberate F259 (a defaulted match is dropped at once).

## D. Class changes

Every script on the path exists and its quest logic matches (Q10331, Q10360,
Q10751-10753, Q10472, Q10338, the awakening master, Day of Destiny
Q10341-10346 for the third class).

- The shared class-change helper (`character/subclass.rs:593-690`) leaves out
  what `Player.setPlayerClass` sends: the class-transfer system message
  (1308 / 1606), `ExSubjobInfo(CLASS_CHANGED)`, `PledgeShowMemberListUpdate`
  to the clan, the friends' class notice, and targeting oneself.
- Q10338 and the awakening master refuse a dual class where Java lets it
  through (and gives Chaos Pomander 37375).
- `show_quest_window` lacks the weight / inventory-90% refusal and the
  40-quest `fullquest.html`.

## E. Java's own bugs

Copied by the port (to fix): Q10331 and Q10360 accept a crafted
`classChange;<id>` for classes far beyond the step; Day of Destiny's
`classTransfer` checks neither cond 13 nor the NPC; Q10752 shows no page on
any step and respawns the ghost on every click; Q10753 rewinds on a second
click and shows the academy graduation string; party exp applies the damage
fraction twice with outsiders; group drops roll per line against the
cumulative chance; the occurrence test applies the per-id rate twice;
package sales accept partial counts; duplicate lines oversell a buy store; a
trade failing at the second confirm locks both lists until relog; logout
mid-trade does not cancel it; the deposit fee is charged for skipped lines;
any clan member can toggle the clan notice; `ON_FINISH` penalty applied
twice; an expired instance-time row blocks the next penalty.

Not in the port (decide before "restoring"): `calculateKarmaGain` overwrites
the summon value; the mutual-war flags are swapped; the teleporter's
nearest-castle siege check; `privateStoreBuy` never counts weight or slots.

## F. Early game, noblesse, Raina

Tutorial and the level 1-20 chain (Q10330, Q10332-10337, Q10544) match.

- **Every noble gets the seven Exalted skills for free**: the noble grant
  adds every row of the noble tree, Java only the `autoGet` ones
  (`admin/hero.rs:161-180`, `model/player_load.rs:561-565`).
- **A new subclass or dual class gets only autoGet skills**; Java stores the
  whole class tree up to level 40 / 85 (`character/subclass.rs:67-111`).
- **Adding a subclass does not strip buffs or cubics and sends no
  `ShortcutInit`**; `set_active_class` also skips `SkillCoolTime`,
  `EtcStatusUpdate`, the charge reset, the recipe book and the level-up
  animation (`subclass.rs:118-368`).
- Raina reawaken gives back the old class's cloak (`scripts/raina.rs:313-326`).
- Q10369: Lanya's `bottle` button has no handler; the quest is listed red on
  a main class where Java hides it; `set_noble` runs inside the simulated
  quest-window probe; Eva's space advances the cond only on a successful
  entry.
- NoblessMaster: no item cost, always level 1 (no effect at the defaults).
- Q10544: the journal's skipped-step flags differ.
- `startQuest` does not send the NPC log list.
- Java's own: Mila's last button (Q10330) is dead; the spare bottle is given
  at cond 5 where 6 is meant; Eva's Avatar has no first-talk page; Raina's
  ask 6 re-checks neither race, level nor class; the subclass certificate is
  required but never taken; an awakened base can list its own sister classes.
