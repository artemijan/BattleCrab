# Salvation parity backlog

Every item the Salvation parity audits (`parity-audit-*.md`) left unfixed,
in one list. It is to be worked through right after the parity rounds
finish. Tick an item when it is fixed, then remove it; when a whole group
is done, remove the group.

Already tracked elsewhere, not repeated here: the "Still open" lists in `docs/PLAN_SALVATION.md` (what Salvation's datapack leaves out, and the dashboard icon atlas).

Each line: severity, what differs, and the audit it comes from (file name
without the `parity-audit-2026-12-2x-` prefix, then the section). Severity:
**V** visible in ordinary play, **M** minor or edge case, **J** Java's own
bug (the port copies it, or departs from it and needs a decision). Items
marked "Not compared" / "Not audited" were never checked against Java and
need an audit first. V items come first in each group.

## Items

- [ ] **M** Freight to an offline recipient is refused after the fact (items and fee come back a moment later); Java refuses up front — 2026-12-22 §Status (Freight)
- [ ] **M** Fishing: CharInfo writes zeros for the bob after fishing; Java writes the last bob location (zeros after a failed cast) with flag 0 — round4-fishing §4.11
- [ ] **M** addAdena callers' messages "You have failed to earn $s1 adena." and "You have exceeded your out-of-pocket adena limit." not sent (the cap itself is fixed) — round10-player-a §4.1
- [ ] **M** Not audited: recipe book registerCommonRecipeList/registerDwarvenRecipeList/unregisterRecipeList and their DB writes — round10-player-a §Not reached
- [ ] **M** Not audited: addItem(Item)'s cursed-weapon and combat-flag branches, addAncientAdena/reduceAncientAdena — round10-player-a §Not reached
- [ ] **M** Not audited: restoreRecipeBook's dwarven/common split per class index, restoreCharData's pet inventory restore — round10-player-b §Not reached
- [ ] **M** `add_item_dropping_overflow` does not drop-protect the item for the player (Java dropItem(..., true, true)) — round10-player-b §Not reached
- [ ] **M** RequestDropItem: the toss DropItem packet for a player's drop writes 0 for augmented/soul-crystal count, because `spawn_ground_item` broadcasts before the caller attaches `carried` (42 call sites) — round11-inventory-packets §2.2
- [ ] **M** RequestDropItem of a worn item: the port unequips with an InventoryUpdate; Java uses unEquipItemInSlot + broadcastUserInfo + a full sendItemList() — round11-inventory-packets §2.3
- [ ] **M** RequestDropItem: the flood gate is charged before the dead check; Java returns for a dead player first — round11-inventory-packets §2.4
- [ ] **M** ItemLifeTime: an item moved into the bag with under 1 min left can outlive its stamp by up to a minute; timed items in a pet bag, clan warehouse or mail are not swept — round12-item-conditions-timers §3.1
- [ ] **M** ItemAppearance: a look on a warehoused item ends only at the next load; the whole UserInfo is sent instead of Java's update — round12-item-conditions-timers §3.3
- [ ] **M** ItemsAutoDestroy: Java sweeps every 5 s (up to 5 s late); the port fires exactly on the delay — round12-item-conditions-timers §3.4.3
- [ ] **M** BuyList restock: Java's sweep runs every 60 s; the port fires on the exact deadline — round12-item-conditions-timers §3.5.2
- [ ] **M** Inventory.reloadEquippedItems on a subclass switch not ported: no re-add of item skills the new expertise allows, no re-fired ON_EQUIP/ON_UNEQUIP skills (agathion summons), no re-derived armor sets — round12-items-a §1.4
- [ ] **M** Double-clicking arrows/bolts does nothing (`is_worn_by_use` excludes them); Java equips them through equipItem with the same-grade gate — round12-items-a §2.3
- [ ] **M** Inventory.restore does not move a non-hero's worn hero item back to the bag at login — round12-items-a §2.4
- [ ] **M** destroyItemByItemId: Java destroys nothing when a multi-count destroy of a non-stackable finds too few unworn copies; the port clamps — round12-items-a §3.1
- [ ] **M** WeaponType.ETC folds into None in `kinds.rs` (44 dist items), so its own attack trait is lost and FIST's is used — round12-items-a §5.2
- [ ] **M** Not compared: Item.setEnchantLevel agathion sub-skill swap and clearArmorSetEnchant — round12-items-b §Not reached
- [ ] **M** Not compared: giveSkillsToOwner/removeSkillsFromOwner for ENCHT_ATTR_RUNE items — round12-items-b §Not reached
- [ ] **M** Not compared: visual-set skills (applyVisualSetSkills) — round12-items-b §Not reached
- [ ] **M** Not compared: Item.dropMe geodata Z/position clamp — round12-items-b §Not reached
- [ ] **M** CursedWeaponsManager.controlPlayers at boot (reset reputation on stray holders) not ported — round13-skill-trees-item-data §7.1.6
- [ ] **M** ItemsOnGroundManager: the port stores drop_time -1 for an NPC drop whose decay is not armed (Java keeps a real stamp) — round13-skill-trees-item-data §7.2.3
- [ ] **M** The `pets` DB row is deleted on only three item-destroy paths; should be every collar destroy — round13-skill-trees-item-data §7.3.2
- [ ] **J** Drop roll kept as Java writes it: grouped drops roll per line against the cumulative chance, and the occurrence test applies the per-id rate twice (`NpcTemplate.calculateDrops`, pinned by `drop_parity_tests`); fix per the Salvation-quirks rule — 2026-12-22 §Status (Drops), §E
- [ ] **J** Duplicate item id 48133 in two ItemData files: Java keeps whichever its hash set puts last, the port the one that sorts first; pick one rule on purpose — round8-templates §ItemData 12
- [ ] **M** PetSkillData keeps a row whose skill is missing from SkillData (Java skips it at load) — round14-pets-clans-daily §2.1
- [ ] **M** Pet names: `char::is_alphanumeric` accepts non-decimal numerics Java's `isLetterOrDigit` refuses (the name template refuses them next) — round14-pets-clans-daily §3.2
- [ ] **M** PlayableStat: a missing pet level row in the level scan — round14-summons-pets §7.3
- [ ] **M** A shot item leaving the bag does not disarm its auto-use (the removal funnel runs after the item is gone) — round16-skill-progression-windows §2.3
- [ ] **M** Alchemy cube: malformed item counts are dropped where Java answers `FAIL_ITEM_WRONG`; the Air Stone count is not saturated to `int` — round16-cc-duels-side-systems §5.2–5.3
- [ ] **M** `ExMultiSellResult` carries the amount given, not the stack size Java writes — round17-map-info-premium-packets §Left
- [ ] **M** `CursedWeapon.increaseKills` broadcasts UserInfo (Java: to the wielder only) — round17-player-holders §2.7

## Skills/effects

- [ ] **M** Magic crit is rolled once per cast for every skill (`game_loop/skills/effects/mod.rs` ~line 575); Java rolls it only inside damage effects. Shifts the RNG stream, no visible effect — found in conversation (round 13)
- [ ] **M** Not compared: Player.checkPlayerSkills/deacreaseSkillLevel vs `delevel_skill_changes` (round 11 thought round 2 did it; round 2 lists it as not covered) — 2026-12-22-round2 §Skill learning, Not covered
- [ ] **M** Not compared: GM skill grants, clan-skill social-class gating, regiveTemporarySkills, giveAvailableAutoGetSkills — 2026-12-22-round2 §Skill learning, Not covered, round10-player-a §Not reached
- [ ] **M** Not checked: Ertheia race-skill grant path — 2026-12-22-round2 §Skill learning, Not covered
- [ ] **M** RealDamage to 0 HP in the Olympiad: the port's player_do_die ends the match; Java leaves the player standing at 0 HP — round7-effects-damage §Not reached
- [ ] **M** Lethal's message to a summon caster: Java's effector.sendPacket on a summon forwards to the owner; the port only messages player casters — round7-effects-damage §Not reached
- [ ] **M** Not compared: StealAbnormal's effector on the stolen copy, and getBuffCount's hidden-buff subtraction — round7-effects-damage §Not reached
- [ ] **M** ChangeBody and Transformation on NPCs: only players have a transform state in the port — round8-effects-control §Not reached
- [ ] **M** Not compared: BlockActions' allowed-skills list on raids — round8-effects-control §Not reached
- [ ] **M** Not compared: DisableSkill with no `disable` list — round8-effects-control §Not reached
- [ ] **M** Not re-audited: Heal's magic-crit roll order relative to the other rolls (single roll per cast) — round8-effects-heal-buff §Not reached
- [ ] **M** Cancel duration uses the skill's abnormal_time instead of the BuffInfo's remaining time — round8-stats-formulas §Left as they are
- [ ] **V** Skill `attachSkillList` not used: auto use's attach checks, and `Player.useMagic`'s `getAttachedSkill` — under a stance, Elemental Spike 11011 / Crash 11017 and the other `attachToggleGroupId` skills (17) should cast as the element's variant (Feoh wizards) — round8-templates §Skill; round14-automation-handlers-flood §Left
- [ ] **M** NPC buff stacking: apply_buff_to_npc has no abnormal-type stacking — round8-templates §Not reached
- [ ] **M** The same skill from two casters: the buff list is keyed by skill id — round8-templates §Not reached
- [ ] **M** Transform: an auto-get skill raised by a level-up while transformed goes back to its pre-transform level on untransform — round8-templates §Not reached
- [ ] **M** BuffInfo.setInUse(true): a buff restored at login and later un-parked should not say "felt" (hideStartMessage); ActiveBuff does not keep that flag — round9-skill-runtime §4.4
- [ ] **M** Skill.activateSkill: buffing a flagged summon should update the caster's PvP status — round9-skill-runtime §Not reached
- [ ] **M** Not compared: TimeStamp item-reuse half (shared item reuse groups) and getRemaining rounding — round9-skill-runtime §Not reached
- [ ] **M** Not compared: EffectType enum-to-handler mapping (used by dispel-by-type) — round9-skill-runtime §Not reached
- [ ] **M** EffectFlag RELAXING, CONDITIONAL_BLOCK_ACTIONS, DOUBLE_CAST, ATTACK_BEHIND, PROTECTION_BLESSING have no bit; check their handlers model them — round9-skill-runtime §Not reached
- [ ] **M** Not re-audited: raid-curse leg in Attackable.reduceCurrentHp — round9-skill-runtime §Not reached
- [ ] **M** Not audited: Player.useMagic reuse system messages — round9-skill-runtime §Not reached
- [ ] **M** Not audited: findFistsWeaponItem (unarmed template: atk speed 325, range 40, random damage) — round10-player-a §Not reached
- [ ] **M** OpResurrection on a living target: Java sends S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS twice; the port once (same for BuildCamp, PossessHolything) — round10-skill-conditions §5.2
- [ ] **M** `started_skills` (`triggers.rs`) gates a passive's trigger effects on the PASSIVE scope; Java's EffectList.addPassive starts them unchecked — round11-passive-conditions §4.3
- [ ] **M** CallSkill passives Good/Bad of Life (22175) and State of the Mind (22176): the pump keeps only stat modifiers, so their CallSkill never runs — round11-passive-conditions §4.4
- [ ] **M** useMagic failed-condition nextAction CAST (re-enter the cast intention) not ported; only ATTACK was done — round11-player-c §2.7
- [ ] **M** useMagic: getAttachedSkill (stance-attached elemental skills) not ported — round11-player-c §2.8
- [ ] **M** useMagic: double-cast queueing (DOUBLE_CAST) not ported — round11-player-c §2.8, round8-creature §Not reached
- [ ] **M** useMagic: the "do not queue a skill called by an item" rule not ported — round11-player-c §2.8
- [ ] **M** Not audited: Player.restoreEffects buff half and its disableSkill for short remaining reuses — round11-player-c §Not reached
- [ ] **M** TargetMe on a summon: Java's isPlayable includes summons (target swap and lock); the port locks players only — round12-summon-gather-aggro §1.9
- [ ] **M** ImmobilePetBuff gate not ported (SKIP in census) — round12-summon-gather-aggro §4.9
- [ ] **M** Trap.isVisibleFor: in the Olympiad the other side sees the trap; the port hides an armed trap from every in-match viewer but its owner — round13-skill-objects §2.2
- [ ] **M** NPC transforms (the isNpc branches of Transform) not ported — round13-skill-objects §4.7
- [ ] **M** SkillOperateType.isActive leaves out DA3 (and CA2); the port's `Active` includes DA3 — round13-skill-objects §5.2
- [ ] **M** giveAvailableSkills: Java stops a running non-necessary toggle it is about to replace; the port does not — round13-skill-trees-item-data §1.3
- [ ] **M** MaxHp/MaxMp/MaxCp `heal` runs at once after the recompute; Java delays it 100 ms — round13-stat-registries §2.5
- [ ] **M** ClassChange effect runs at once; Java defers it 500 ms (and has an isSubclassLocked term) — round13-utility-effects §5.3
- [ ] **M** No display id on skills: CallSkill's MagicSkillUse and SkillList send the skill id/level, not getDisplayId/getDisplayLevel; SkillList also lacks Java's 300 ms debounce — round13-utility-effects §5.4, round11-player-c §6.3
- [ ] **M** AddSkillBySkill skips the recalculateStats + broadcastUserInfo Java runs 100 ms after a raise — round13-utility-effects §5.5
- [ ] **J** Inner Rhythm (428) TargetMyParty passive condition: Java checks it against the current selection; the port always passes it (kept deliberately) — round11-passive-conditions §2.3
- [ ] **J** Dead* scopes: Java also accepts (and resurrects) a living summon whose owner is a dead group member; the port takes players only — round11-targets-scopes §2.12
- [ ] **J** RecoverVitalityInPeaceZone onExit amount×100 bonus never fires in Java (removeActive drops the BuffInfo first); the port does not pay it either; decide whether to fix — round13-utility-effects §5.6
- [ ] **M** Auto play: FOLLOW on the party leader (no player follow intention); servitor assist at the player's target — round14-automation-handlers-flood §Left
- [ ] **M** Auto use: servitor/pet skills and the auto-action loop — round14-automation-handlers-flood §Left
- [ ] **M** EffectZone skill conditions, `unitTick`, `maxDynamicSkillCount`; SwampZone `eventId` triggers and summon slowdown — round14-zones-world §2.4–2.7

## NPC/AI

- [ ] **V** PlayerClick on a non-attackable player: Java sets FOLLOW; the port has no player follow intention (sends only ActionFailed) — round10-item-click-handlers §4.3
- [ ] **V** SummonClick on another player's summon: Java's FOLLOW not ported (no player follow intention) — round10-item-click-handlers §4.4
- [ ] **V** NpcClick talk: the NPC's onRandomAnimation on talk not done (Folk carry no NpcAi throttle) — round10-item-click-handlers §5.2
- [ ] **M** Passive-stance sidestep (SummonAI.avoidAttack): the port moves at once, not on Java's next 100 ms tick, and an evaded blow does not trigger it — 2026-12-22-round2 §Status (Pets 2.9)
- [ ] **M** Not compared line by line: unsummon on a subclass change (Player.setActiveClass) — 2026-12-22-round2 §Pets, Not reached
- [ ] **M** Being attacked should make an NPC think at once (Java onIntentionAttack after the first blow); the port waits for the next 1 s think — round7-monster-ai §4.4
- [ ] **M** NPC isInCombat (attack stance) not modelled; the ATTACK intention stands in (RandomAnimation, minion onAssist) — round7-monster-ai §5.2
- [ ] **M** CreatureSeeTaskManager: Java sweeps only NPCs in active regions; `handle_creature_see_sweep` sweeps every registered creature (~34 test fixtures depend on this) — round7-monster-ai §6.1
- [ ] **M** CoreAiDisabled: the port's early return skips the thinkActive scan bookkeeping and the leash that Java still runs — round7-monster-ai §6.3
- [ ] **M** set_active sets walking speed; Java's setIntention(ACTIVE) leaves the gait to thinkActive — round7-monster-ai §6.4
- [ ] **M** The `[A]` aggressive title decoration ignores the PASSIVE effect (npc_info cannot read effects) — round8-creature §7.10
- [ ] **M** NPC setRunning: no run-speed guard and no NpcInfo resend — round8-creature §7.12
- [ ] **M** NPC no-path fallbacks missing: the Attackable 500-unit grid search, the straight move, dangerousFall, the control-blocked gate, the NPC water clip — round8-creature §8.8
- [ ] **M** Not compared: NPC AI skill categorisation (`npc_ai_skills.rs`) — round8-templates §Not reached
- [ ] **M** PlayerStatus duel defeat: also set the attacker's AI ACTIVE with ActionFailed, disableAllSkills and stop regen on the loser — round9-hp-npc §1.7
- [ ] **M** Regen task phase: Java starts it on the first HP loss; the port runs one global 3 s tick (up to 3 s offset on the first tick) — round9-hp-npc §4
- [ ] **M** Npc.broadcastSay with NPC_GENERAL should use radius 1250; the port's say helpers take the radius from each caller (per-caller review) — round9-hp-npc §6.4
- [ ] **M** Not audited: Npc.getCastle/getClanHall lookups and their range rules — round9-hp-npc §Not reached
- [ ] **M** Not audited: Attackable.returnHome — round9-hp-npc §Not reached
- [ ] **M** Not audited: Playable.checkIfPvP and the rest of Playable after doDie — round9-hp-npc §Not reached
- [ ] **M** DecoyClick not compared; reachable now that round 13 spawns a real Decoy (Confusion Decoy 10775) — round10-item-click-handlers §Not reached
- [ ] **M** setReputation guard wake (IDLE guards go ACTIVE when a player turns PK) not ported; port guards always scan — round10-player-a §2.4
- [ ] **M** PlayerAI.onActionAttacked from SkillCaster (bad non-damage skill on a player): the servitor owner-defence hook sits only on the damage path — round10-player-ai §Not reached
- [ ] **M** Passive.onStart (Veil 106, Requiem 1049) sets only the PASSIVE flag; Java also drops the monster's target, sets it walking and sets intention ACTIVE — round11-stat-effects §4.1
- [ ] **M** WalkingManager: onArrived's 10-unit "really arrived" check and the 10 s startMoving retry for a busy NPC not ported — round11-world-data §Not reached
- [ ] **M** NPC passive skills are not gated by their conditions: `npc_stats::npc_passive_mods` folds template passives with no PASSIVE-scope check; Java checks them on the NPC's recalculation — round11-passive-conditions §4.2, round12-clan-passives-night §4.2
- [ ] **M** MinionList.onAssist leader test is `!_master.isInCombat()` (attack stance, 15 s tail); the port checks for an attack intention — round13-npc-world §3.2
- [ ] **M** MinionRespawnTask revives the same minion object; the port spawns a fresh one through the top-up — round13-npc-world §3.3
- [ ] **M** NpcStat.getPhysicalAttackAngle (template `width`) not ported; only NPC multi-target auto-attack (ATTACK_COUNT_MAX > 1) reads it; the sweep itself is not ported either — round13-npc-world §5.2, round8-templates §Not reached
- [ ] **M** FriendlyMob (5 quest pixies) has no AI in the port; Java runs AttackableAI, so they hit back when struck — round13-npc-world §6.2
- [ ] **M** CommandChannelTimer expires the loot claim on a 10 s poll (interval to interval + 10 s); the port expires it exactly at the interval — round13-npc-world §7.3
- [ ] **M** Decoy.sendPacket forwards packets to the owner; the port has no such forwarding (nothing sends to a decoy today) — round13-skill-objects §3.4
- [ ] **M** Doppelganger copies the owner's pvp flag and team once at spawn; Java reads them live — round13-skill-objects §3.5
- [ ] **M** Doppelganger's 3-arg reduceCurrentHp damage message to the owner not ported — round13-skill-objects §3.6
- [ ] **M** NPC normal follow re-aims on a 1 s chain timed from each follow's start, not Java's one server-wide 1000 ms `CreatureFollowTaskManager` schedule — chase re-aim check 2026-12-24
- [ ] **M** The player chase never pathfinds (`chase_pawn` sets `geo_path: None`), so Java's 2 s geodata re-aim timeout never applies — chase re-aim check 2026-12-24
- [ ] **M** Summon `setImmobilized` does not remember the follow state — round14-summons-pets §2.4
- [ ] **M** Pet `doRevive`'s `setRunning` (port pets always run); `Pet.getSkillLevel` — round14-summons-pets §3.2, §3.4
- [ ] **M** TeleportZone does not teleport NPCs; WaterZone does not refresh NpcInfo for NPCs — round14-zones-world §4.2, §4.3
- [ ] **M** World regions are 2D (Salvation's use z layers); no explicit IDLE→ACTIVE wake in `World.addVisibleObject` — round14-zones-world §8.2, §8.3
- [ ] **M** QuestTimer is not cancelled on NPC decay (call sites bind the context NPC by default where Java may pass null); no player-less or repeating QuestTimer — round15-quest-runtime-instances §2.2–2.3
- [ ] **M** Quest timers are keyed (quest, name) per player, not (npc, player) — round15-quest-api §4.2
- [ ] **M** The Block-Carrying Girl does not respawn within her nine seconds — round15-residences-minigames-seasonal §6.2
- [ ] **M** `Doorman.isAutoAttackable` for a monster is never asked; `SiegeFlag.onAction`'s 100 height limit not checked — round16-castles-forts §7.2, §8.2
- [ ] **M** Siege Defender: `addDamageHate`'s zero-hate skip for a registered defender; `useMagic` heal target (J: Java picks another field's defenders) — round18-castle-fort-scripts §4.4–4.5
- [ ] **M** Kamaloka first-room minion killed by no player is not respawned; Kartia Watchman's flight at half HP and the walk after a route's end; Elise's 1 % heal floor read as dead — round18-kamaloka-kartia §2.3, §4.4, §5.4
- [ ] **M** HurnakMobMsg: a dead Noctum/Krakia's pending ATTACK line is not said — round18-class-skill-npcs §4.2

## Network/packets

- [ ] **M** Not compared: canManufacture/canPerformTransaction flood protectors on the recipe packets — 2026-12-22-round2 §Crafting/augment, Not reached
- [ ] **M** Not compared: order of friend online/offline notices at EnterWorld and logout — 2026-12-22-round2 §Chat, Not covered
- [ ] **M** Manor RequestProcureCropList: Java takes the castle from npc.getCastle() and refuses a mismatched manor_id; the port trusts the packet — round4-manor §Not reached
- [ ] **M** No NPC attack stance broadcast (AutoAttackStart/Stop from clientStartAutoAttack/clientStopAutoAttack for NPCs) — round7-monster-ai §Not reached
- [ ] **M** Teleport packet details: DeleteObject/TeleportToLocation order, StopMove broadcast before the teleport, zone revalidation before Appearing, heading for heading 0 — round8-creature §2.8
- [ ] **M** Not compared: broadcastMoveToLocation (MoveToPawn vs MoveToLocation, the once-a-second resend) — round8-creature §Not reached
- [ ] **M** Npc.showChatWindow: send ActionFailed on the `Chat N` bypass and on script-opened windows (today only the Action click path sends it) — round9-hp-npc §6.1
- [ ] **M** NPC broadcastStatusUpdate when only MP regenerates (no StatusUpdate is sent for MP-only regen) — round9-hp-npc §4 Not reached
- [ ] **M** UserInfo always sends the full mask; Java sends only the requested blocks on partial updates — round9-info-packets §UserInfo 6
- [ ] **M** AbnormalStatusUpdate/PartySpelled write sub-level 0 (ActiveBuff keeps none), so enchanted buffs show their base icon (`write_spelled_buff`) — round9-info-packets §AbnormalStatusUpdate 2
- [ ] **M** AbnormalStatusUpdate: aura skills (A5/A6) should send time -1 (isAura()); the buff writer does not tell auras apart — round9-info-packets §Not reached
- [ ] **M** NpcInfo: NPC water state (SWIM_OR_FLY=1) and NPC invisibility (STEALTH entry) not modelled — round9-info-packets §Not reached, round8-templates §Not reached
- [ ] **M** SummonInfo: the summon water/fly and transformation blocks not modelled — round9-info-packets §Not reached
- [ ] **M** CharSelectionInfo: item display ids in the lobby not modelled — round9-session §Not reached
- [ ] **M** Not compared: GameClient outbound queue, encryption hand-off, per-client IP/HWID bookkeeping fields — round9-session §Not reached
- [ ] **M** Not compared: GamePacketHandler ConnectionState sets of the other ~400 opcodes (each port handler checks its own) — round9-session §Not reached
- [ ] **M** CharacterCreate race/class/appearance checks run in a different order from Java (only matters for a forged packet) — round9-session §2.3
- [ ] **M** RequestTargetActionMenu scan walks creatures only; Java walks every visible WorldObject, so a siege door with the right id is missed — round10-combat-packets §1.11
- [ ] **M** AttackRequest on an unselected target selects and attacks in one step; Java's target.onAction only selects. Needs a decision — round10-combat-packets §2.8
- [ ] **M** MoveToLocation: the port corrects the target Z by collision height, which Java 368d1d560b0 does not (added later, 7680f6aba); geodata adaptation to decide on — round10-combat-packets §3.7
- [ ] **M** ValidatePosition clears the blink flag at once (Java after 100 ms) and also re-runs zone revalidation — round10-combat-packets §3.8
- [ ] **M** `magic_skill_use_raw` (~20 script/NPC sites) writes no ground point in MagicSkillUse — round10-combat-packets §4.4
- [ ] **M** MagicSkillUse actionId pair is always 0; Java fills it for summon skills started by RequestActionUse (client cooldown display) — round10-combat-packets §4.5
- [ ] **M** onActionRequest for RequestMagicSkillUse is hoisted to dispatch; Java calls it inside useMagic after its checks, so in the port a refused cast still ends spawn protection — round10-combat-packets §4.6
- [ ] **M** Not audited: Player.sendDamageMessage's EVADED ExMagicAttackInfo — round10-combat-packets §Not reached
- [ ] **M** ItemClick refusal also sets the target and IDLE in Java; the port's target model is creature-only, so only the message goes out — round10-item-click-handlers §Not reached
- [ ] **M** useEquippableItem: Java's second, delayed ExUserInfoEquipSlot omitted (noted in `finish_equip_change`) — round10-player-a §1.5
- [ ] **M** Relation loop lacks the isVisibleFor(player) filter for a hidden GM: the hidden GM's summons' relation entries still reach onlookers — round10-player-a §2.5
- [ ] **M** Not traced: Broadcast.toKnownPlayers' RelationChanged side effect for CharInfo, toPlayersTargettingMyself, toKnownPlayersInRadius/toSelfAndKnownPlayersInRadius callers — round10-player-ai §Not reached
- [ ] **M** Party/Olympiad/duel HP updates go out on every change; Java's needCp/Hp/MpUpdate send PartySmallWindowUpdate only on a bar-pixel move with the changed parts, and Olympiad audience/duel get CP/HP only — round10-player-b §3.3
- [ ] **M** `pvp::update_pvp_flag` sends RelationChanged without updating `known_relations`, so a later CharInfo may resend the relation once — round10-player-b §Not reached
- [ ] **M** Item row T1 of an unworn item is 0, not Item._locData (slot saved by RequestSaveInventoryOrder); check whether the client grid reads it — round11-inventory-packets §3.2
- [ ] **M** sendItemList/sendInventoryUpdate/updateAdenaAndWeight/sendStorageMaxCount have no 100/250/800 ms debounce like Java (one update per change, decision F131) — round11-inventory-packets §3.6, round11-player-c/-d §Not reached
- [ ] **M** Not audited: the trade-row writeItem(ItemInfo, count) variant (writes 1 for customType2) and the TradeItem/WarehouseItem/Product ItemInfo constructors — round11-inventory-packets §Not reached
- [ ] **M** Per-player html action registry (`addHtmlAction`/`validateHtmlAction`/`clearHtmlActions`) not ported: a client can send any bypass, not only one from its last page — round12-bypass-board-commands §Left, round11-player-c §Not reached
- [ ] **M** Item.getVisualId() race filter not applied to item rows (0 when the appearance stone's races exclude the owner) — round12-items-b §4.5
- [ ] **M** The GM bypass-exception page — round14-npc-dialogs-messages §2.7
- [ ] **M** The 77 Java `broadcastPacket(new NpcSay…)` sites are not told apart from `broadcastSay` in scripts using `ctx.npc_say` (all get the 1250 radius) — round14-npc-dialogs-messages §5.3
- [ ] **M** `SmParam::SkillName` has no sub-level and no display-id text branch (24 sites) — round14-npc-dialogs-messages §6.3
- [ ] **V** Client check: the summon-type byte now follows Java (servitor 1, pet 2); confirm the pet/servitor windows and party summon rows — round14-summons-pets §1.1
- [ ] **V** Client check: type-1 `ExShowScreenMessage` (TvT banners, Sibi coin line) and the SystemMessage byte parameter (type 20, CoC countdown) — round14-npc-dialogs-messages §6
- [ ] **M** Party, clan and alliance invites share one request slot (`PendingRequest`): a pending party invite makes a clan invite answer "on another task" — round15-party-window-rooms §4.3
- [ ] **M** `ExStorageMaxCount`'s 300 ms debounce (the F131 one-update-per-change decision) — round16-skill-progression-windows §2.4
- [ ] **V** Macros holding a SHORTCUT command are refused (SM 810): a port-only anti-AFK rule Java does not have — needs the user's decision — round16-skill-progression-windows §3.3

## Bosses/instances

- [ ] **M** Not checked: whether the start-of-siege teleport PvP-flags evicted players through zone revalidation (Java evicts before it activates the zone) — 2026-12-23-round3 §Sieges, Not reached
- [ ] **M** Not compared: castle chamberlain door/trap prices and function rental, mass gatekeeper, the siege RelationChanged bits — 2026-12-23-round3 §Sieges, Not reached
- [ ] **M** Baium PLAYER_PORT/SPAWN_ARCHANGEL fallback picks the nearest lair player; Java takes the first its scan yields — round5-bosses-a §2.4
- [ ] **M** Zaken CavernOfThePirateCaptain `call`: the port also checks the player is still in the instance before the crew attacks — round5-bosses-a §9
- [ ] **M** Octavis ATTACK_TIMER range test is 3D in the port, 2D in Java — round5-bosses-b §4.2
- [ ] **M** Istina battleTeleport answers only while the fight is on; Java teleports in any status — round5-bosses-b §5.2
- [ ] **M** Freya IceQueensCastle ATTACK_KNIGHT: the port adds hate only; Java also sets the attack intention — round5-bosses-b §7.1
- [ ] **M** Not traced: grand boss respawn bookkeeping on kill (GrandBossManager status and respawn_time) boss by boss — round5-bosses-b §Not reached
- [ ] **M** Not compared: Seven Signs/Freya instance templates' spawn lists and door states beyond what the scripts name — round9-quests §Not reached
- [ ] **M** Not audited: Ice Queen's Castle fights (IceQueensCastle, IceQueensCastleBattle, FreyasSteward, Sirra), only the 10285/10286 hand-offs — round9-quests §Not reached
- [ ] **J** Sailren: a kill outside the zone is ignored (Java behaviour copied) — round5-bosses-a §7.9
- [ ] **J** Anais CHECK with only summons attacking: Java NPEs; the port returns before spawning the ward but still spends the furnace count — round5-bosses-b §1.2
- [ ] **J** Lindvior: the ten-minute `clean`/_collapseTask after `lindvior5` not ported; `lindvior4` small-whirlwind deletion replaced by F239's health-mark stages — round5-bosses-b §3.2, §Not reached
- [ ] **M** Freya's movie group is the instance's players, not Java's 8000 range — round14-npc-dialogs-messages §7.5
- [ ] **M** Not compared: `Doppelganger.onTeleported`, `Cubic.onTeleported` — round14-summons-pets §Left
- [ ] **M** `Instance.spawnGroup` returns only this call's NPCs (Java: every NPC the group's lines hold); ON_INSTANCE_CREATED/DESTROY/STATUS_CHANGE live per script — round15-quest-runtime-instances §6.3–6.4
- [ ] **J** Rune harbor dock lock never holds in Java (index 3 of 3); the busy-dock wait is not ported — round15-residences-minigames-seasonal §3.2
- [ ] **M** `Castle.removeOwner` through clan dissolution not compared — round16-castles-forts §1.3
- [ ] **M** Duel arena closes after the teleport home, not when the duel is decided; arena spawns are a fixed pair, not a random spawn from each half — round17-player-holders §1.14
- [ ] **M** Balok's kill: Java's `removeNpcs()` makes corpses, eye and gate vanish at once; the port lets them decay — round18-r18-bosses-seeds §3.2
- [ ] **M** Toyron reads the instance the player stands in (Java `getPlayerInstance(player, true)`); castle/fortress dungeons ask the script's conditions before the template's (refusal page only) — round18-class-skill-npcs §2.2; round18-castle-fort-scripts §7.2
- [ ] **M** GainakSiege: no `NO_SUMMON_FRIEND` on the battlefield while active (Java FIXME) — round18-missing-scripts §2.5
- [ ] **M** Venom: the gatekeeper Massymore is not deleted at boot when Venom is dead (J: fix, don't keep) — round19-late-areas §2.4
- [ ] **M** Lair of Antharas guards/mages are not turned back to their spawn heading at home (`Npc` keeps no spawn heading); Theorn's first call comes on the folk table's period, not 3 s after spawn — round20-dragon-valley-small-areas §1.3, §5.5
- [ ] **M** Balthus companions Kayleen, Elias, Ultrian, Narita fold Java's attack-then-cast opening into one clock; Stig does not fight back the gem dragons in status 1 — round20-balthus-knights §2.6, §2.8
- [ ] **M** Ceremony of Chaos: servitors are not hidden in the waiting room, no "0 sec" line; TvT: a stopped event's phase timers can reach a restarted one — round20-events-ceremony-of-chaos §Left
- [ ] **M** PrisonGuards `CHECK_HOME` reads the attack intention, not the attack stance (a guard can go home up to 15 s sooner); a ferry waiting off a busy harbor stays "under way" (Java: stopped) — round20-monsters-servitors-vehicles §Left
- [ ] **M** DayNightSpawns: a respawn pending at a phase's end that falls due in the next matching phase stacks on that phase's fresh spawns (Java's `despawnAll` cancels it); `npc_stay_put`/`npc_set_random_walking` assume random animation on when no `SpawnActivity` yet — round20-monsters-servitors-vehicles §Left
- [ ] **M** Not compared line by line: the airship helm, `MoveToLocationAirShip`, `AirshipAction`, fuel packets — round20-monsters-servitors-vehicles §Left
- [ ] **M** Apherus: a summon can walk into the shut prison (zone hook hears players only); Eilhalder's `isInCombat` read as a non-empty hate list; Rooney's teleport forgets only those outside his new 3×3 regions — round20-small-area-scripts §Left
- [ ] **M** `target::set_target` returns early on an unchanged target (Java's `setTarget` still sends `ValidateLocation`; fixed only for door/static shift-click); a second click on a targeted decoy goes to `interact_with_npc` (Java: plain `setTarget`); a refused mercenary ticket doesn't set the target and idle the AI — round21-shiftclick-user-actions §Left
- [ ] **M** AutoPlay `.playskills`: transient (clan) skills not listed and the order is by id; a learned skill sharing id/level with a worn item's skill stays listed (Java strikes it) — round21-voiced-commands §Left
- [ ] **M** Seed of Annihilation: the ways teleport only players (Java: any creature); Q454's soldier is matched by whom he follows, not his target — round19-late-areas §3.4
- [ ] **M** Handy's Block Checker: with the event disabled the managers answer nothing instead of their default window — round19-late-areas §6.1
- [ ] **M** Chambers of Delusion: the chests' call reaches the whole instance, not 2000; Ashen Shadow's town-exit teleport is a second late and skips the dead (shared `send_back`) — round19-caverns-chambers §7.3, §8.3
- [ ] **M** Sel Mahum: `SCE_CAMPFIRE_END` sends home only the leaders at the fire and takes the sign down (Java: every non-fighting leader within 600, sign kept 5 min); a soldier takes the drill index only when at ease — round19-outposts-wild-areas §2.4, §2.6
- [ ] **M** Outposts: all seven NPCs registered for talk (Java three); Stakato chief and Spicula elite guards' spawn headings; Orbis spawn's `stopSkillEffects` — round19-outposts-wild-areas §1.2, §4.4–4.5
- [ ] **M** Primeval Isle: the Trex's special rolls are drawn even with the skill on reuse; the herd's flight point is not geo-validated — round19-outposts-wild-areas §7.8–7.9
- [ ] **M** Pailaka Rune Castle: waves are set on the victims by hate, not Java's 1-HP blows; Disciples' Necropolis busy-caster skip left to `npc_do_cast` — round19-pailaka-seven-signs §7.1, §9.1
- [ ] **M** Memory of Disaster opening goes to the entering player only; Mystic Tavern employee's heading is not reset on the walk home; Story of Freya Knights/Ice Knight don't trade the 1-point blows; Story of Tauti Deton follows any leader, hunters skip the jittered move — round19-story-raid-instances §3.3, §5.3, §6.3, §7.4–7.5

## Quests

- [ ] **M** A re-clicked stale accept button answers nothing where Java returns the page: left only for the start buttons whose Java case does more than `startQuest` (an item, a sound, a teleport) or whose port arm has another shape; the ~150 plain ones were fixed in round 23 — round7-quests-a §10398, round23-backlog-quests §7
- [ ] **M** `in_range_of_npc` (plain distance) in the non-quest AI/instance scripts (anais, balok_warzone, ice_queens_castle_battle, nerva_prison, seed_of_annihilation, beleth, trasken and others) not compared against Java's `checkIfInRange` (radii, instance); the quest scripts were sorted in round 23 — round7-quests-b §Not reached, round23-backlog-quests §10
- [ ] **M** Movie ids 24-30 not checked against the client's movie table — round9-quests §Not reached
- [ ] **M** Q454: the soldier's `onAttacked` half (script value 1, AI reset, `SAY_TIMER1`) needs the Folk soldier to be struck, which nothing allows; the `onCreatureSee` run was ported in round 23 — round9-quests §Not reached, round23-backlog-quests §21
- [ ] **M** Q465: nothing in Java frees a Fairy Citizen (32923), so no Mark of Friendship is given and the quest cannot finish; a stranger's freed citizen gets the no-quest page where Java shows nothing — round22-quests-b7 §Left
- [ ] **M** Q10876, 10882, 10883: no source for the stew, the storybooks or the two bosses (Java's own TODOs), so they cannot finish — round22-quests-b9 §Left
- [ ] **M** Q10766/10767: only alchemy fires the new item-create event; an item got by trade or a GM moves the quest on at the next talk — round22-quests-b11 §Left
- [ ] **M** Q188 is offered to anyone who finished 184 without a certificate, even after spending it on 186 (as Java; 185's path checks 186/187 untaken): bug or intended choice needs a user decision — round22-quests-b5 §Left
- [ ] **M** Q10353, 482, 483: Rieyi, Kyuori and Ende spawn nowhere in Salvation's data; 10353's buttons name a `Rieye` script Java lacks too — round22-quests-b5 §Left
- [ ] **J** Q623 The Finest Food: a roll of 940–999 takes 300 ingredients and pays nothing (Java quirk copied) — round5-quests-a §623.1
- [ ] **J** Q10530: Java's Den of Evil hint shown at Dragon Valley is kept as written — round7-quests-b §Not reached

## Admin

- [ ] **M** Snoop: NPC lines and announcements are not mirrored to snoopers (Java's CreatureSay.runImpl mirrors every line a receiver gets) — 2026-12-22-round2 §Status (Chat 1.12)
- [ ] **M** Fixed values set by CreatureStat skip validateValue in Java; the port's callers clamp after finalize (only admin commands set them) — round8-stats-formulas §Left as they are
- [ ] **M** EffectList.add: the GM canGiveDamage debuff refusal not ported — round9-skill-runtime §3.4
- [ ] **M** NpcShiftClick GM window: stat-cell number formatting not compared cell by cell — round10-item-click-handlers §7
- [ ] **M** UseItem GM branch runs `admin_use_item` without Java's obj.isItem() test — round11-inventory-packets §1.3
- [ ] **M** SpawnData.addNewSpawn/deleteSpawn (admin permanent spawn writing XML) not ported (deviation noted in `game_loop/admin/spawn.rs`) — round11-world-data §Not reached
- [ ] **M** HWID bans re-check only on the next HWID packet; no immediate kick when applied (BanHandler HWID arm) — round12-bypass-board-commands §2.5
- [ ] **M** `//geomap_reload` (GeoEngine.reloadRegion) not ported; needs the region table behind a lock or atomic swap — round12-geodata §Left
- [ ] **M** Shutdown: restart/shutdown exit codes, `PrecautionaryRestartManager`, DB backup; per-manager save list not checked one by one — round15-lifecycle-vehicles §Left
- [ ] **M** `AdminCommandHandler` confirm text: Java "want execute", port "want to execute" — round17-beauty-contacts-gm-packets §Left
- [ ] **M** PunishmentTask: an ended row is deleted (Java keeps it with expiration = now); a punishment started already expired is applied and stored — round17-player-holders §9.4
- [ ] **M** `//setclass` keeps learned skills (Java clears and re-rewards) — round18-admin-characters §Left
- [ ] **M** IP punishment: no DNS resolution, no own-host refusal, `$` not doubled in reasons; `//kick_non_gm` leaves offline shops; `//force_peti` refuses a second petition for one player — round18-admin-characters §Left
- [ ] **M** `petinfo.htm` race/AI and `charinfo.htm` MP/CP regen and AI intention show N/A; `//online` peak count is the current count — round18-admin-characters §Left
- [ ] **M** `//cast` applies effects without `doCast` or target-type resolution; `//setskill` persists (Java session-only) — round19-admin-stats-items-skills §Left
- [ ] **M** `//res` on dead pets, `//add_level` on pets, `//setundying`/`//setinvis` on NPCs; `//ave_abnormal` radius form reaches players only — round19-admin-stats-items-skills §Left
- [ ] **M** `//gmspeed` scales the final speed, not the base value; `//delete_item` lookup — round19-admin-stats-items-skills §Left
- [ ] **M** Runtime admin spawns don't respawn (`respawn`/`permanent` ignored); `//spawn_misc` not ported; `//zone_check` leaves out spawn territories and shows the town point for castle/hall/flag lines — round20-admin-world §Left
- [ ] **M** `//instancezone_clear` for an offline name prints `null`; `$boid`/`$tboid` are 0 (a player's boat not tracked) — round20-admin-world §Left
- [ ] **M** Antharas: after an admin abort the stale 5-minute wave beat can double the waves of a fight restarted inside that window (scheduler has no cancel) — round21-admin-bosses-events-quests §Left
- [ ] **M** `//cw_add` to a rider whose dismount is refused grants nothing (Java drops the weapon at the target's feet); `//cw_reload` does not restore weapon state from the DB; FightCalculator answers `INVALID_TARGET` on a door; `//quest_info` lists listener types in a fixed order with no Timers rows — round21-admin-bosses-events-quests §Left
- [ ] **M** AdminClanHall `teleport` ignores the XML location heading (hall points carry none) — round21-admin-residences-clans §Left

## Data/datapack

- [ ] **M** Not compared: skill and henna persistence in `db/` (removed/learned skills, henna rows) — 2026-12-22-round2 §Skill learning, Not covered
- [ ] **M** Check Java's enchant route values against the port's `enchant_routes` starts (only the packet arithmetic was compared) — 2026-12-22-round2 §Skill learning, Not covered
- [ ] **M** Variations.xml: option ids missing from OptionData (Java skips them, the port keeps them), and the same option twice in a category (Java keeps one, the port counts both) — 2026-12-22-round2 §Crafting/augment, Not reached
- [ ] **M** Not compared: persistence SQL for friends, blocks, clan hall bids and functions — 2026-12-22-round2 §Clan halls, Not covered
- [ ] **M** Not compared: `fishingSkillTree.xml` contents — round4-fishing §Not reached
- [ ] **M** NpcData `<sex>` and `<parameters><location>` not compared; a repeated skill id whose later level is missing from SkillData not handled (Java keeps the earlier one) — round8-templates §Not reached
- [ ] **M** Stored Z not run through GeoEngine.getHeight on load (`from_char` has no geodata) — round10-player-b §4.5
- [ ] **M** EnchantSkillHolder required-item order: Java HashSet order; the port keeps file order — round13-skill-trees-item-data §2.2
- [ ] **M** Recipes.xml: item 5008 taught by recipes 138 and 436 (138 asks for the scroll itself); Java's findAny meets 138, the port keeps 436 — round13-skill-trees-item-data §5.5
- [ ] **M** ClanHallData keeps a `<door>` id DoorData does not know (Java drops it) — round14-pets-clans-daily §8.2

## Other

- [ ] **M** Olympiad: one spectator spot per stadium (Java a random `spectatorSpawns` entry); admin/script kills of a competitor take the fall path; CoC start's exit for an olympiad spectator — round23-backlog-other-a §7–9
- [ ] **M** Item auction / commission DB-failure branches (deleteItemFromDB false, insert exceptions) not ported; the port's writes are fire-and-forget — round4-auction §Not reached
- [ ] **M** `teleToLocation(loc, false)` callers with OffsetOnTeleportEnabled on scatter in Java; the port teleports them exactly (not audited caller by caller) — round23-backlog-other-a §14
- [ ] **M** Polearm sweep leaves doors out — round23-backlog-other-a §15
- [ ] **M** Bow-draw cast break not modelled — round23-backlog-other-a §17
- [ ] **M** A player's walk keeps the client's z; Java takes the geodata floor — round8-creature §8.7
- [ ] **M** Movement details: no MoveToLocation sync on arrival, arrival timing (3D minus collision), the Attackable layer-jump guard, destination rounding — round8-creature §8.9
- [ ] **M** Not compared (Creature): the summon run/walk leg, computeStatusUpdate, setXYZ — round8-creature §Not reached
- [ ] **M** Not audited: Player fields block (lines 1-860) beyond the fields the audited methods read — round10-player-a §Not reached
- [ ] **M** In-game clock anchored to UTC midnight; Java's GameTimeTaskManager._referenceTime is local midnight, so on a non-UTC server day/night and the CharSelected clock shift — round10-player-ai §6.1
- [ ] **M** Olympiad fighter's pre-arena _lastLoc not saved by storeCharBase during a match (the port keeps Fighter::return_pos) — round10-player-b §4.4
- [ ] **M** Community board forums (getMail, getMemo) not modelled — round10-player-b §Not reached
- [ ] **M** Observer mode does not set setBlockActions(true) (the observer gates on Action/useMagic cover it) — round11-player-c §4.1
- [ ] **M** Not audited: isBlocking/isBlocked and the refusal toggles, setTeam's summon status broadcast, startWarnUserTakeBreak — round11-player-c §Not reached
- [ ] **M** Not audited: mount feeding (startFeed, setCurrentFeed, isHungry, storePetFood), the mount branch of getCollisionRadius/Height, enteredNoLanding/exitedNoLanding — round11-player-d §Not reached
- [ ] **M** Not audited: stopAllTasks one by one, prime points, getPlayerSide — round11-player-d §Not reached
- [ ] **M** Dismount user command: the rented-pet arm (`Player.isRentedPet`) has no counterpart; the port has no wyvern/strider rental — round12-bypass-board-commands §Left
- [ ] **M** DropSearchBoard (community board) not compared; Java does not register it in MasterHandler, so check first whether it is reachable — round12-bypass-board-commands §Left
- [ ] **M** PathFindBuffers: the port sorts buffer sizes (Java takes the first fitting size in file order) and skips a malformed entry (Java aborts boot) — round12-geodata §4.4
- [ ] **M** Object form of `canSeeTarget` (true for a door/artefact, false across instances) not used at ~25 other callers (cast range conditions, channeling, NPC AIs, scripts) — round12-geodata §Left
- [ ] **M** DoorData.checkIfDoorsBetween and FenceData.checkIfFenceBetween (`geo/doors.rs`, `geo/fences.rs`) not compared — round12-geodata §Left
- [ ] **M** MessageDeletion uses a 10 s sweep where Java uses an exact timer — round12-item-conditions-timers §3.6
- [ ] **M** PlayerAutoSave: Java saves the first due entry in hash order, the port the lowest object id — round12-item-conditions-timers §3.7
- [ ] **M** Teleport half-price window reads UTC; Java reads server local time — round13-skill-trees-item-data §5.6
- [ ] **M** OffsetOnTeleportEnabled=False: `CharacterConfig::teleport_offset` returns 0 and cancels explicit randomOffset callers; Java still scatters by MaxOffsetOnTeleport when randomOffset > 0 — round13-utility-effects §5.2
- [ ] **J** calculateKarmaGain overwrites the summon karma value in Java; not in the port, needs a decision (round 8 may have settled it) — 2026-12-22 §E (Not in the port)
- [ ] **J** `_bbstopics` goes to HomeBoard and does nothing (Java's HashMap prefix order sends it there before MemoBoard); the port copies this, it should reach MemoBoard — round12-bypass-board-commands §3.3
- [ ] **M** Flood: log prefix text; the hoisted gates charge before each handler's own early returns — round14-automation-handlers-flood §Left
- [ ] **M** HtmCache: a dangling `<!--` is dropped rather than kept; `CheckHtmlEncoding`'s `data/lang` skip — round14-automation-handlers-flood §Left
- [ ] **M** The jail's 2 s return delay; PeaceZoneMode 1 skips NO_STORE — round14-zones-world §3.6, §3.8
- [ ] **M** `java.awt.Polygon.contains` edge rules for polygon zones — round14-zones-world §7.2
- [ ] **M** Login link: `setClientTracert` (dualbox strict mode) not kept; `sendTempBan`/`sendMail`/`sendChangePassword` callers not ported — round15-lifecycle-vehicles §Left
- [ ] **M** Cron (`SchedulingPattern`) and LongTimeEvent dates run in UTC; a broken LongTimeEvent config still loads its dates — round15-lifecycle-vehicles §Left; round15-quest-runtime-instances §5.3–5.4
- [ ] **M** `residence_function_data`'s days-only duration reader; TimeUtil date formatters and `getNextTime` not compared; GameServer boot order not compared per manager — round15-lifecycle-vehicles §Left
- [ ] **M** `findNearestCastle`'s truncated `long` distance (sub-unit); `AttackerRespawn` not read (0 on this dist) — round15-residences-minigames-seasonal §1.3, §2.2
- [ ] **M** Sub-pledge clan skill rows folded into / dropped from the main set at restore; expired ally/character penalties not zeroed at restore; alliance names accept non-decimal numerics — round16-clans §1.3, §4.2, §6.5
- [ ] **M** `NpcTalkBlockingTime` not ported for movement packets (0 on the dist) — round16-vehicle-minigame-packets §2.8
- [ ] **M** SubClassHolder: stored subclass level/exp not clamped on restore — round17-player-holders §5
- [ ] **M** `JailZone.onExit`: Java's delayed, scattered keep-in teleport and lack of a GM exemption — round17-vehicles-doors-misc §7.3
- [ ] **M** Teleporter half-price window read in UTC — round17-economy-leftovers §Left

## Won't fix (reason recorded)

- [ ] **M** Fake players' shots — 2026-12-22 §Status (Monster shots) (fake players off)
- [ ] **M** Monster shots almost never fire (796 templates at 30 % carry no count, 148 with a count have chance 0) — 2026-12-22 §Status (Monster shots) (datapack quirk kept as Java)
- [ ] **M** Daily/weekly resets, Olympiad class week and windows, castle siege hours, clan hall auction dates run in UTC where Java uses server time — 2026-12-22 §Status (UTC), 2026-12-22-round2 §Clan halls 3.8, 2026-12-23-round3 §1.6 (hosts run in UTC)
- [ ] **M** Olympiad: a defaulted match is dropped at once — 2026-12-22 §C (deliberate deviation F259)
- [ ] **M** Resurrection on a siege field: the battleground scroll is let through — 2026-12-22 §A (deliberate)
- [ ] **M** A bad chat type or empty text is dropped, not disconnected — 2026-12-22-round2 §Status (Chat 1.14) (deliberate deviation)
- [ ] **M** Faction chat and ChatRandomizer — 2026-12-22-round2 §Chat, Not covered (faction system off)
- [ ] **M** Fake-player whisper branch — 2026-12-22-round2 §Chat, Not covered (fake players off)
- [ ] **M** Siege maxConcurrent (5) — 2026-12-23-round3 §1.5 (never reached on this dist)
- [ ] **M** OpFishingCast/OpFishingPumping/OpFishingReeling conditions and the fishing skills — round4-fishing §Not reached (no dist skill uses them)
- [ ] **M** PlayerStat rod branch NPE for a rod with no `<rod>` row — round4-fishing §Not reached (unreachable)
- [ ] **M** SellListProcure server packet — round4-manor §Not reached (nothing in Java sends it)
- [ ] **M** How the client draws the manor windows — round4-manor §Not reached (client-only)
- [ ] **M** Q843 weekly report to Q837 RequestFromTheGiantTrackers — round6-quests-a §Not reached (Java's own `not_done/`)
- [ ] **M** Q843 Krenaht gives the Shine Stone, mission replies check cond 1 + trust, cond-1 talk offers `08a` — round6-quests-c §843.5 (kept as F237 decided)
- [ ] **M** Q846 captives free on talk, counts under their written ids, boxes 47175–47177, paid page `_13{,a,b}` — round6-quests-c §846.5 (kept as F237 decided; datapack lacks Java's menu page)
- [ ] **M** CancelReturn in DispelByCategory/DispelBySlotProbability — round7-effects-damage §Not reached (config off)
- [ ] **M** ClassBalance damage multipliers — round7-effects-damage §Not reached (Custom/ClassBalance.ini empty)
- [ ] **M** AttackTrait with an `<amount>` key: Java throws on load, the port merges a harmless NONE — round7-effects-damage §Not reached (no dist data uses it)
- [ ] **M** MagicalDamageRange/FatalBlow `power` has no default — round7-effects-damage §Not reached (every dist skill sets it)
- [ ] **M** EnergyDamage criticalChance read with getInt — round7-effects-damage §Not reached (every dist value is whole)
- [ ] **M** ATTACKABLES_CAMP_PLAYER_CORPSES branch — round7-monster-ai §4.5 (config off)
- [ ] **M** Npc.hasRandomAnimation tests MAX_NPC_ANIMATION for every NPC; the port uses the monster bound for attackables — round7-monster-ai §5.3 (both keys positive on the dist)
- [ ] **M** Fake-player branches of AttackableAI/Creature — round7-monster-ai §Not reached (no fake players)
- [ ] **M** A confused player may force-attack (gate missing) — round8-creature §5.16 (CONFUSED never set on the dist)
- [ ] **M** Transformation's `;`-separated id-list form — round8-effects-control §Not reached (no dist skill uses it)
- [ ] **M** Untargetable and BlockChat canStart do not mask the flag on non-players — round8-effects-control §Not reached (no dist skill aims them at one)
- [ ] **M** Restoration on a pet target (pet inventory + PetItemList) — round8-effects-heal-buff §Not reached (no Restoration item usable by a pet)
- [ ] **M** RestorationRandom per-Item aggregation — round8-effects-heal-buff §Not reached (no group lists an item twice)
- [ ] **M** Relax/ChameleonRest NPC branch (setIntention(REST)) — round8-effects-heal-buff §Not reached (no NPC carries either)
- [ ] **M** Over-time effect parsers require power/ticks where Java defaults power to 0 — round8-effects-heal-buff §Over-time effects (every carrier names both)
- [ ] **M** Generic Quest button at a warning fire, the Enforcer or the control device for a completed quest — round8-quests §Not reached (those pages have no such button)
- [ ] **M** Counter attack with damage ≤ 0 returns before the messages — round8-stats-formulas §Left as they are (cannot come up with dist data)
- [ ] **M** npc_regen decides "raid" from the template type, not the instance raid flag — round8-stats-formulas §Left as they are (both multipliers 1 on the dist)
- [ ] **M** NPC move-type regen term — round8-stats-formulas §Left as they are (no NPC carries StatByMoveType skills)
- [ ] **M** ADD_MAX_PHYSICAL_CRITICAL_RATE and SPEED_LIMIT stats — round8-stats-formulas §Not reached (no dist skill uses them)
- [ ] **M** Olympiad enchant limits — round8-stats-formulas §Not reached (all -1 on the dist)
- [ ] **M** canDoubleCast tag not read — round8-templates §SkillData 14 (no DoubleCast effect on the dist)
- [ ] **M** A value Java fails to parse drops the item in Java; the port takes defaults — round8-templates §Not reached (every dist value parses)
- [ ] **M** ClientHardwareInfoHolder fields not stored — round9-session §Not reached (only needed if HardwareInfo limits are enabled)
- [ ] **M** Champion lottery's instance gate — round9-hp-npc §5.8 (ChampionEnable false)
- [ ] **M** FakePlayerInfo has no writer — round9-info-packets §Not reached (fake players off)
- [ ] **M** NOPVPZONE compass code — round9-info-packets §Not reached (no NoPvPZone in the datapack)
- [ ] **M** Player.canLogout isSubclassLocked — round9-session §4.2 (a class change runs inside one packet)
- [ ] **M** EnterWorld branches: PC café points, attendance, wedding, restart schedule, server news, screen welcome, delayed HWID checks, fake players, CnameTemplate, StartingLevel/SP — round9-session §Not reached (configs off or inert)
- [ ] **M** EffectList is7Signs exemption from limit eviction — round9-skill-runtime §3.4 (no Seven Signs skill)
- [ ] **M** TeleportToUndergroundColiseum `.htm` echo — round9-town-npcs §Compared (nothing sends it)
- [ ] **M** Teleport sends one ActionFailed; Java sends NORMAL and NORMAL_SECOND — round10-combat-packets §3.9 (no DoubleCast skill on the dist)
- [ ] **M** Npc talk blocking (notMoveUntil, NpcTalkBlockingTime, PLAYER_MOVEMENT_BLOCK_TIME) — round10-combat-packets §Not reached, round10-item-click-handlers §Not reached (inert at dist value 0)
- [ ] **M** Airship helm click (ControllableAirShip) — round10-combat-packets §Not reached (no controllable airship spawns)
- [ ] **M** MercTicket refusals send an extra ActionFailed — round10-item-click-handlers §3.3 (client-only, no state change)
- [ ] **M** NpcClick fake-player follow — round10-item-click-handlers §Not reached (no fake players)
- [ ] **M** useEquippableItem's abortAttack() — round10-player-a §1.5 (unreachable: a mid-swing equip is queued)
- [ ] **M** DecayTaskManager player branch OfflinePlayLogoutOnDeath / DisconnectAfterDeath — round10-player-ai §Not reached (offline play off; DisconnectAfterDeath False)
- [ ] **M** disarmWeapons combat-flag refusal and abortAttack() — round10-player-b §5.1 (unreachable)
- [ ] **M** startOfflinePlay — round10-player-b §Not reached (offline play off)
- [ ] **M** Wedding fields and engageAnswer — round10-player-b §Not reached (AllowWedding off)
- [ ] **M** UseItem's ON_ITEM_USE event — round11-inventory-packets §1.2 (no dist script listens)
- [ ] **M** isCrafting() not in the appearance-stone busy gate — round11-inventory-packets §7.2 (unreachable)
- [ ] **M** No re-read of passives on a selection change (TARGET-condition passives 19269/19286/35121) — round11-passive-conditions §3.7 (matches Java)
- [ ] **M** isAutoAttackable `wantsPeace` arm — round11-player-c §1.8 (never set at this revision)
- [ ] **M** isAutoAttackable faction good/evil arms — round11-player-c §1.8 (faction system off)
- [ ] **M** teleToLocation flying-mount z clamp — round11-player-c §5.5 (Java undoes it; no state change)
- [ ] **M** stopRentPet — round11-player-c §Not reached (no callers)
- [ ] **M** deleteMe: WYVERN_BREATH removal, stopAllToggles/Passives/Options, variables saveNow, inventory/warehouse/freight deleteMe, clearRefund — round11-player-d §1.4 (go with the despawn)
- [ ] **M** getSkillList revelation-skill re-adds while transformed — round11-player-d §2.3 (no state change)
- [ ] **M** Player.sendInfo `rc2` reverse RelationChanged (the viewer's relation sent to the subject) — round11-player-d §3.4, round9-info-packets §RelationChanged 3 (covered by both-way CharInfo)
- [ ] **M** isSilenceMode(playerObjId)/addSilenceModeExcluded — round11-player-d §Not reached (SilenceModeExclude off)
- [ ] **M** getAttendanceInfo/setAttendanceInfo — round11-player-d §Not reached (VIP attendance out of scope)
- [ ] **M** setLang/getHtmlPrefix — round11-player-d §Not reached (multilingual off)
- [ ] **M** canAttackCreature — round11-player-d §Not reached (no caller in Java)
- [ ] **M** TwoHandedSwordBonus `speedAmount` → MOVE_SPEED — round11-stat-effects §2.2 (nothing reads it, no carrier)
- [ ] **M** `pCritRate` PER in TwoHandedSwordBonus — round11-stat-effects §2.5 (no carrier declares PER)
- [ ] **M** ReduceDropPenalty type ANY — round11-stat-effects §4.3 (no carrier declares ANY)
- [ ] **M** spawnAnimation (13 instance NPCs) — round11-world-data §Not reached (client-only visual)
- [ ] **M** Parse-time skip of spawn lines with an unknown npc id (the port skips at spawn time) — round11-world-data §Not reached (same effect)
- [ ] **M** Dynamic zone ids (300000+) for id-less zones — round11-world-data §Not reached (nothing addresses them by id)
- [ ] **M** Time user command: DisplayServerTime — round12-bypass-board-commands §Left (config False on this dist)
- [ ] **M** Loc: Java's getParamCount message check — round12-bypass-board-commands §Left (message already built with the right count)
- [ ] **M** Unstuck: faction check — round12-bypass-board-commands §Left (faction system off)
- [ ] **M** NpcViewMod: RAID_*_RESPAWN_MULTIPLIER — round12-bypass-board-commands §Left (1.0 on this dist)
- [ ] **M** NpcViewMod NPE on an item with no template — round12-bypass-board-commands §Left (Java crash)
- [ ] **M** TerritoryStatus NPE on a castle owner clan missing from the table — round12-bypass-board-commands §Left (Java crash)
- [ ] **M** OpSocialClass other than -1: moving a member between sub-pledges re-reads no passives — round12-clan-passives-night §4.1 (no dist carrier uses another value)
- [ ] **M** ~80 parsePlayerCondition/parseTargetCondition arms and `<using>`/`<game>` elements for item conditions — round12-item-conditions-timers §1.1, §7.2 (no dist item uses them; a test guards it)
- [ ] **M** A malformed condition value drops one attribute where Java loses the whole file — round12-item-conditions-timers §1.2 (every dist value parses)
- [ ] **M** "Proper talisman display on login" (setPaperdollItem re-adding skills before hasEnteredWorld) — round12-items-a §1.6 (unreachable)
- [ ] **M** SiegeZone condition for a non-player in an inactive castle zone answers the NOT_ZONE bit — round12-items-b §2.5 (none of the 22 items is pet gear)
- [ ] **M** ItemTemplate.getDefaultEnchantLevel (`enchanted`) not read — round12-items-b §3.2 (no dist auction item uses it)
- [ ] **M** An offline item-auction winner's prize is written with mana -1 — round12-items-b §4.4 (no auctioned shadow item)
- [ ] **M** Item restore keeps attributes/soul crystals for non-equipable rows — round12-items-b §4.6 (unreachable)
- [ ] **M** Item event dispatches (ON_ITEM_*) — round12-items-b §Not reached (no listener on this dist)
- [ ] **M** AddHate `affectSummoner` parameter — round12-summon-gather-aggro §1.10 (no dist skill sets it)
- [ ] **M** Accepting a Summon Friend into an instance world — round12-summon-gather-aggro §3.6 (unreachable: the instance gate refuses the cast)
- [ ] **M** SummonNpc `randomOffset` and the Decoy branch — round12-summon-gather-aggro §4.7 (dist values read false; no SummonNpc targets a Decoy)
- [ ] **M** TrapRemove ON_TRAP_ACTION event — round12-summon-gather-aggro §4.8 (no script listens)
- [ ] **M** DlgAnswer `.offlineplay` and wedding (USER_ENGAGE) branches — round13-net-b5 §2.4 (custom features, off)
- [ ] **M** MerchantZeroSellPrice in ExBuySellList/RequestSellItem/RequestRefundItem — round13-net-b5 §6.3 (custom config off)
- [ ] **M** Guard faction branches of isAutoAttackable/onAction — round13-npc-world §1.3 (faction system off)
- [ ] **M** Monster.isAutoAttackable GUARD_ATTACK_AGGRO_MOB and fake-player arms — round13-npc-world §2.9, round7-monster-ai §6.5 (config off, no fake players)
- [ ] **M** Monster.setUseRaidCurse — round13-npc-world §2.10 (never called; default matches)
- [ ] **M** Spawn getHighZ for a `zone=` spawn — round13-npc-world §4.3 (no dist spawn uses zone=)
- [ ] **M** Script-set raid minion with no master counts for the CC loot claim — round13-npc-world §7.3 (not on the dist)
- [ ] **M** ArrivedTask.broadcastInfo on walker arrival — round13-npc-world §7.4 (client refresh, no state change)
- [ ] **M** Walker route with `repeat` and no repeat style (Java stops at the last node, the port ends the route) — round13-npc-world §7.5 (no dist route has it)
- [ ] **M** Cubic MagicSkillUse broadcast from the owner, not the cubic — round13-skill-objects §1.13 (client-only, same animation)
- [ ] **M** Load-time item-type check skipping bad enchant scrolls/supports — round13-skill-trees-item-data §3.3 (all dist entries pass)
- [ ] **M** `magicWeapon` compared case-sensitively — round13-skill-trees-item-data §3.4 (dist writes lowercase)
- [ ] **M** EnchantItemOptionsData log counter counts a line Java skips — round13-skill-trees-item-data §3.4 (log only)
- [ ] **M** ensoulFees.xml declares grade C twice; the second kept as Java — round13-skill-trees-item-data §5.7 (datapack quirk kept)
- [ ] **M** ImmobileDamageBonus/ImmobileDamageResist/PveRaid*DamageBonus not in EFFECT_REGISTRY; DragonWeaponDefence has no carrier — round13-stat-registries §1.4 (no dist data uses them)
- [ ] **M** AbstractStatEffect inCombat/magicWeapon/twoHandWeapon conditions on registry carriers ignored — round13-stat-registries §2.7 (no dist carrier)
- [ ] **J** Summons come back on the first action whenever it comes, pet and servitor both; Java restores only during spawn protection and drops the pet if a servitor came back first — 2026-12-22-round2 §Status (Pets 1.9) (kept deviation)
- [ ] **J** Q10360 `classChange` stricter than Java's childOf check — round6-quests-b §10360 (Java hole closed on purpose)
- [ ] **J** Q10880/10881 second NPC answers noItem.html for a CREATED quest in Java; the port lists a CREATED quest only at its start NPC — round6-quests-d §10880/10881 (engine-wide quest-list rule)
- [ ] **J** NpcData hitTime stored from `<stats>`, and `<abnormalResist magical>` vs Java's `magic` — round8-templates §NpcData 9-10 (no reader on either side)
- [ ] **J** EnchantItemHPBonusData getOlyEnchantLevel never caps the Olympiad armour enchant — round8-templates §EnchantItemHPBonusData 1 (OlympiadArmorEnchantLimit -1 on the dist)
- [ ] **J** Blacksmith Pinter 30298 academy page 30298-1.htm missing from the datapack; the port serves the ordinary page — round9-hp-npc §6.3 (datapack quirk)
- [ ] **J** CanTransform skill condition refuses a TvT registrant; Java's condition has no event leg — round10-skill-conditions §1.5 (kept stricter on purpose)
- [ ] **J** GetMomentum._ticks static in Java; the port keeps each effect's own — round11-stat-effects §4.2 (one carrier, same result)
- [ ] **J** ConditionPlayerIsInCombat is inverted in Java; not built — round12-items-b §2.6 (no dist carrier declares inCombat)
- [ ] **M** An empty bypass is dropped rather than disconnecting the client — deliberate (G11) — round14-npc-dialogs-messages §2.6
- [ ] **M** AdminCommandHandler: case-insensitive lookup and the confirm text's "to" — deliberate — round14-automation-handlers-flood §Left
- [ ] **M** `PledgeReceiveWarList` shows WIN/LOSS for a surrendered war's last 5 s — kept, it is what the codes mean — round14-clan-admin §6.4
- [ ] **M** No builders for the SystemMessageId and 13-argument `ExShowScreenMessage` forms — no caller — round14-npc-dialogs-messages §6.4
- [ ] **M** Pet ride `slowFly`/`fastFly` and ClanHallData `<teleportList>` not parsed — nothing reads them in Java — round14-pets-clans-daily §1.4, §8.3
- [ ] **M** `Pet.dropAllItems` — no caller in Java — round14-summons-pets §3.5
- [ ] **M** npc 36478's `restore-unsummonpet.htm` — npc not spawned on this dist — round14-summons-pets §4.7
- [ ] **M** TamedBeast non-Freya branches — nothing on Salvation spawns them — round14-summons-pets §6.4
- [ ] **M** Login link: a revision mismatch closes and reconnects where Java hangs — J, the port's is better — round15-lifecycle-vehicles §Left
- [ ] **M** `ExPledgeItemList` row without item block for a missing template — ClanShopData never loads such a product — round15-clan-recruit-pledge-v2 §Left
- [ ] **M** Recruitment board / waiting list unsorted order — undefined in Java too — round15-clan-recruit-pledge-v2 §Left
- [ ] **M** InstanceTemplate `<time eject>`, `allowPlayerSummon`, `<rates>`, RANDOM exit, buff WHITELIST/BLACKLIST not read — no dist template has them — round15-quest-runtime-instances §7.3
- [ ] **M** `getRandomPartyMember(player)`/`(player, npc)` helpers — no quest uses them — round15-quest-api §3.3
- [ ] **M** PolygonTerritory weighted points; `removeDragonWeapons`; alchemy `category` — no user / no caller / unread in Java — round15-lifecycle-vehicles; round15-residences-minigames-seasonal §5.2, §10.2
- [ ] **M** `FortSiege.checkAutoTask`'s second start chain — J, a duplicate countdown — round16-castles-forts §5.2
- [ ] **M** IdManager freed-id reuse — the monotonic counter is safe and never collides — round16-admin-services §Left
- [ ] **M** AdminData undefined access level, SchemeBuffer NPC pages, wedding cleanup, AntiFeedManager — no such id / NPC not spawned / mod not ported / disabled on the dist — round16-admin-services §Left
- [ ] **M** `ExBasicActionList` id order, cursed weapon list order, MPCC accept left pending, second `RequestShuttleGetOn` — HashMap order or same as Java — round16-skill-progression-windows §4.5; round16-vehicle-minigame-packets §4.5, §6.2; round16-cc-duels-side-systems §4.4
- [ ] **M** Skill/item displayId, premium herb arm, Olympiad ObserverReturn, observation setBlockActions, vote fake-player arm, enchant down supports/attribute safe scrolls, controllable airship helm, door group cascades/emitters, wedding mod — none on the dist / covered by other gates / mod off — round17-beauty-contacts-gm-packets; round17-map-info-premium-packets; round17-economy-leftovers; round17-vehicles-doors-misc; round17-player-holders
- [ ] **M** `//tracert` hops, strict-dualbox hardware pack, JVM fields in `//serverinfo`/`//server_shutdown`, `//reload` of compiled-in sections, port-only `//login_ban` kept — no JVM / compiled in / login relay — round18-admin-characters §Left
- [ ] **M** Minigame restart torchlight (hand-made bypass), Harnak untriggered timers, Wastelands corpse fixation — unreachable / no trigger in Java / sensible reading — round18-class-skill-npcs §3.2, §5.3; round18-missing-scripts §4.4





- **M** Q756: the Lesser Zahak drop of Zahak's Petra is the port's own (F216); kept by user decision 2026-12-24, without it the quest cannot start — round22-quests-b8 §Left
