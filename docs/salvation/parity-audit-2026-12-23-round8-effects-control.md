# Parity audit 8: crowd-control, block and flag effects

Java = L2J_Mobius 368d1d560b0,
`L2J_Mobius_05.0_Salvation/dist/game/data/scripts/handlers/skill/effects/`,
with `Skill.java` (`applyEffects`), `EffectList.java`, `BuffInfo.java`,
`Formulas.java` and `Creature.java` for the helpers they call. Port =
`crates/gameserver/src/game_loop/`.
Severity: V visible in ordinary play, M minor/edge, J Java's own bug (the port
does what Java means).

**Effects covered (44).** Batch 2 of `coverage/scripts-handlers.md`: the 43
files of `build/control.rs` plus ReplaceSkillBySkill:

AbnormalShield, AirBind, Betray, Blink, BlinkSwap, BlockAbnormalSlot,
BlockAction, BlockActions, BlockChat, BlockControl, BlockEscape, BlockMove,
BlockParty, BlockResurrection, BlockSkill, Bluff, BuffBlock, CallRandomSkill,
ChangeBody, Compelling, Confuse, ConvertItem, DebuffBlock, Detection,
DisableSkill, DisableTargeting, Disarmor, Distrust, FakeDeath, Fear, Hide,
KnockBack, Mute, PhysicalDamageMute, PhysicalMute, PullBack,
ReplaceSkillBySkill, ResistSkill, Root, SilentMove, TransferHate,
Transformation, TriggerSkillByHpPercent, Untargetable.

Every handler was read line by line against its port: the `calcSuccess`,
`canStart`, `onStart`, `continuousInstant`, `instant` and `onExit` hooks,
and where each one sits in `Skill.applyEffects`' lifecycle. Findings: **4 V,
11 M, 4 J**, all V and M fixed. Nothing was compiled or run in this round; the
tests named below are new and have not been run.

## The lifecycle: shared

Java's order for a continuous skill: `calcEffectSuccess` (the land roll, the
casting resist, the abnormal shield, the spheric barrier), then each effect's
`continuousInstant`, then `EffectList.add`, which may refuse the buff (debuff
block, buff block, blocked slot, stacking). Only a buff that `add` keeps gets
its `BuffInfo.initializeEffects`, and so its `canStart` and `onStart`.
Restore at login and `StealAbnormal` go through the same path and run
`onStart` again.

1. **V: `onStart` work ran before the land roll.** The port ran Fear's first
   shove, FakeDeath, Betray, Transformation, ChangeBody and the
   BlockChat/BlockParty/BlockAction punishments in `apply_skill_effects`'
   instant pass. That pass comes before `apply_continuous_effects` rolls the
   land chance and checks the blocks. So a resisted or debuff-blocked fear
   still threw its victim, a resisted Betray still turned the summon, and a
   resisted ChangeBody curse transformed its victim for good: no buff landed,
   so nothing ever expired to revert it.
   **F**: new `effects/control.rs` `start_effects`, called from both success
   tails of `apply_continuous_effects` (NPC and player) once the buff is on.
   It holds every `onStart` of this family in effect order. The instant-pass
   arms are now no-ops with a pointer. The onStart hooks that sat in the
   pre-landing loop (Distrust, ReplaceSkillBySkill, Compelling, DisableSkill,
   Hide) moved there too. BlockParty and BlockAction joined the
   modifier-less list, so their buffs still land with no flag to carry them.
2. **M: a buff refused by stacking still ran its `continuousInstant`.** The
   player tail learns of a stacking refusal only from `ctx.apply`, after the
   pre-landing loop. **F**: new `model/player_buffs.rs` `stacking_conflict`,
   factored out of `Player::apply_buff` and used by both. A player target that
   already holds a stronger buff of the same abnormal type now refuses before
   BuffCasters, the tick chain and the pre-landing loop.
   (J: Java does run `continuousInstant` here, which leaves a refused
   Disarmor holding its slot blocked for good. See J2.)

## AbnormalShield

3. **V: the block counter was not ported.** The effect was only a flag.
   Java's mechanic is `Creature._abnormalShieldBlocks`: `onStart` sets it to
   `times`, and each debuff spends one and is resisted. `calcEffectSuccess`
   spends it after the casting-resist check and before the spheric barrier;
   `calcMagicAffected` spends it before the gaussian, followed by the
   `DEBUFF_BLOCK` refusal. `onExit` clears it. Carriers: Soul Protection
   1925, Angel of Death 10531, Slippery Scale and others.
   **F**: `SkillEffect::AbnormalShield { times }` (parsed with default -1),
   component `components::combat::AbnormalShieldBlocks`, set in
   `start_effects` and spent by `control::consume_abnormal_shield`. It is
   called in `continuous.rs`'s resist chain and in `instant.rs`
   `magical_attack_mp`, which also gained the missing `DEBUFF_BLOCK` refusal
   from `calcMagicAffected`. `ticks.rs` removes it on exit.

## Root

4. **V: a walk in flight continued.** `Root.onStart` is `stopMove(null)`
   unless the target is a raid. The port only refused *new* moves, so a
   victim already walking kept going to the end of the leg. **F**:
   `control::root_start`.

## Untargetable

5. **V: watchers kept the bearer selected.** `Untargetable.onStart` (player
   bearers only, via `canStart`) clears the target of every creature holding
   the bearer. Carriers: Flash 10793, Shadow Fake Death 10528 and others.
   **F**: `control::untargetable_start`: `release_target_holders`, plus
   `NpcAi.target` on visible NPCs.

## DisableTargeting

6. **M: `onStart` missing.** Java: `setTarget(null)`, `abortAttack()`,
   `abortCast()`, `setIntention(IDLE)`. Carriers: Mass Trick 10527, Illusion
   Trick 10551. **F**: `control::disable_targeting_start`. It uses
   `abort_cast_when_untargeted`: with the target already gone, Java's
   `canAbortCast` gate passes for any cast phase.

## Bluff

7. **M: NPC 35062 (siege Headquarters, type Monster) was not spared, and the
   check order differed.** Java rolls the chance first, then bails on 35062,
   raids and raid minions. **F**: `SIEGE_HEADQUARTERS_NPC`; the immunity check
   now comes after `confuse_chance_passes`. The parser now reads `chance` as
   an int.

## Confuse

8. **M: a confused player only swapped targets.** Java's `Confuse.instant`
   does `setTarget` and then `setIntention(ATTACK, target)`. The player
   branch of `retarget_onto` stopped at the target swap, so Madness 1105 left
   a player staring at the mob. **F**: `retarget_onto` calls
   `combat::resume_attack_intent` once the target took.

## FakeDeath

9. **M: no StopMove, and the cast stopped silently.** `FakeDeath.onStart`
   is `startFakeDeath`, which does `abortAttack`, `abortCast` and
   `stopMove(null)` (the `startParalyze` trio). The port used a silent
   `stop_casting` and removed `Movement` without broadcasting it. **F**:
   `fake_death` calls the new `control::start_paralyze`.

## Hide

10. **M: watchers' casts and player intents survived.** `Hide.onStart` makes
    every watcher of the bearer `setTarget(null)`, `abortAttack()`,
    `abortCast()` and `setIntention(IDLE)`. The port dropped only the target
    and the swing. **F**: in `hide_start`, the watchers now go through
    `abort_cast_when_untargeted` (Java's gate, true here because the target
    was just dropped), and a player watcher's `Intent` is removed.

## KnockBack

11. **M: the knock-down paralysis ran through the BlockActions interrupt.**
    `KnockBack.continuousInstant` (knock-down form) is `startParalyze()`,
    raid or not, and then the push. The port instead ran the BLOCK_ACTIONS
    interrupt from the tail. That interrupt skips raids and uses the
    ungated abort-all. **F**: the pre-landing loop's knock-down arm calls
    `start_paralyze` and then pushes, unless the victim is already down.

## Betray

12. **M: no `onExit`.** `Betray.onExit` sets the summon to
    `setIntention(IDLE)`. In the port a betrayed servitor kept attacking its
    owner after the debuff ended. **F**: new `servitor::summon_idle`
    (`set_follow_intention` then `set_follow_status(false)`), run from
    `handle_buff_expire_inner`.

## BlockActions

13. **M: the summon branch of `onExit` was missing.** When the effector is
    alive, the summon attacks it (`doAutoAttack`). The exception is a
    playable effector while the owner (`Summon.asPlayer()` is `_owner`) is
    unflagged: then the summon only gets its core AI back, which the port
    never turned off. **F**: `control::block_actions_summon_exit`, with the
    effector taken from `BuffCasters`.
14. **M (folded into 1): the interrupt** now runs from `start_effects`:
    raids are skipped, then `abort_all_skill_casters` and `start_paralyze`.

## BlockChat, BlockParty, BlockAction

15. **M: wrong punishment reasons.** Java's texts are "Chat banned bot
    report" (BlockChat), "Party banned by bot report" (BlockParty) and "block
    action debuff" (BlockAction). The port used the last one for all three.
    **F**: `start_bot_report_punishment` takes the reason. All three now
    start only for a player (`canStart`) and only once the buff has landed.

## Blink

16. **M: `timing` not parsed.** `Blink` reads `speed`, `delay` and
    `animationSpeed` for its `FlyToLocation`. No dist skill sets them, but
    the parser dropped them. **F**: `SkillEffect::Blink { timing }`, passed to
    `fly_creature_to`.

## J (kept as Java means)

- **J1, Blink**: Java never consults `canStart` for an instant effect, so its
  `!cannotEscape()` gate is dead code. The port keeps the escape gate.
- **J2, Disarmor**: Java runs `continuousInstant` before `EffectList.add`
  can refuse the buff, so a refused Disarmor leaves the slot blocked with no
  buff to unblock it. The stacking pre-check (finding 2) starts nothing for
  a refused buff.
- **J3, Mute and others**: `Creature.abortCast` is gated by
  `canAbortCast` (`getTarget() == null`), which in practice almost never
  passes for a caster mid-cast. Mute's `onStart` uses the ungated
  abort-all, as intended. `startParalyze` uses the launched-phase gate the
  port uses everywhere.
- **J4, Confuse**: Java's visible-creature list includes dead creatures, so a
  confused victim can be set on a corpse. The port's `visible_creatures`
  excludes them.

## New tests

- `abnormal_tests::gates::an_abnormal_shield_spends_one_block_per_debuff`
- `abnormal_tests::block_actions::a_root_stops_a_walk_in_flight`
- `abnormal_tests::block_actions::bluff_leaves_the_siege_headquarters_facing_its_way`
- `abnormal_tests::targeting::targeting_effects_drop_the_selections_they_forbid`
- `fear_tests::a_resisted_fear_moves_nobody`
- `fear_tests::an_out_stacked_fear_moves_nobody`
- `change_body_tests::a_resisted_curse_transforms_nobody`
- `confuse_tests::a_confused_player_attacks_the_bystander`
- `servitor_tests::servitor::a_servitor_lets_go_of_its_owner_when_betrayal_ends`

## Compared and found matching

AirBind (`continuousInstant` and exit), BlinkSwap, BlockAbnormalSlot,
BlockSkill, ResistSkill, TriggerSkillByHpPercent, CallRandomSkill,
ConvertItem, Detection, Disarmor (start and exit), Distrust (start and exit;
`visible_creatures` already filters the dead), Compelling, DisableSkill,
TransferHate (instant; `canStart` is not consulted), PullBack, KnockBack's
instant push and its "already down" lock, the FakeDeath tick, the Fear beats,
ReplaceSkillBySkill (start and exit through `skills::replace`), Mute,
PhysicalMute and PhysicalDamageMute `onStart`, and the flag-only effects
(BlockControl, BlockEscape, BlockMove, BlockResurrection, BuffBlock,
DebuffBlock, SilentMove).

## Not reached

- Transformation's `;`-separated id-list form: no dist skill uses it.
- ChangeBody and Transformation on NPCs: only players have a transform state
  in this port.
- BlockActions' allowed-skills list on raids.
- DisableSkill without a `disable` list.
- Untargetable and BlockChat `canStart` masking the flag on non-players: the
  flag is still stamped on an NPC bearer. No dist skill aims them at one.
