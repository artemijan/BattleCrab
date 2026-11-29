# Custom dist deviations

None on the Essence branch. The Essence port's rule (PLAN_SALVATION D8,
PLAN_ESSENCE "full Java parity") is that `dist/game` and the server behave as
the Essence Java does, quirks included, so there is nothing to list.

The entries that used to live here were removed with their Rust-side
behaviour and tests:

- the Advanced Headquarters half-damage fix (E13.10h-3: an advanced camp takes
  `value/2 + value`, as `SiegeFlagStatus.reduceHp` runs);
- `StrictDelevelSkillRemoval` (the key and the strict branch are gone);
- the accessory over-enchant ceiling (E13.10g-6: Java's protection as written);
- `HtmCache = True` (the dist ships `False`, as upstream);
- Quest 214's "Reinforced" wording (the Interlude quest is not in this dist).

The Interlude history is on the `interlude` branch.
