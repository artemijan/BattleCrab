//! Castle-manor runtime state — port of `CastleManorManager`'s per-castle
//! production/procure lists (`model/SeedProduction`, `model/CropProcure`). The
//! static seed catalogue lives in [`crate::manor_data`]; this is the
//! *live* state a castle owner sets up: how much of each seed the manor sells
//! (production) and how much of each crop it buys back (procure), for the
//! current and next manor period.
//!
//! Loaded at boot from `castle_manor_production` / `castle_manor_procure`
//! (`DbEvent::ManorLoaded`). The manor-period [`ManorMode`] (APPROVED /
//! MODIFIABLE / MAINTENANCE) is driven by the wall-clock scheduler in
//! `game_loop::manor`, which also runs the daily [`ManorState::roll_period`]
//! production rollover and the economic settlement Java folds into it (crop
//! payout to the clan warehouse, treasury refund/charge) — see
//! `advance_manor_mode`.

use rustc_hash::FxHashMap;

/// Java `model/SeedProduction` — one seed line the manor offers for sale.
#[derive(Debug, Clone, Default)]
pub struct SeedProduction {
    /// Java `_seedId`.
    pub seed_id: i32,
    /// `_amount` — quantity left to sell (mutated as players buy seeds).
    pub amount: i64,
    pub price: i64,
    /// `_startAmount` — the quantity originally set up (the display's "total").
    pub start_amount: i64,
}

impl ManorLine for SeedProduction {
    fn item_id(&self) -> i32 {
        self.seed_id
    }
    fn amount(&mut self) -> &mut i64 {
        &mut self.amount
    }
    fn start_amount(&self) -> i64 {
        self.start_amount
    }
}

/// Java `model/CropProcure` (a `SeedProduction` plus a reward type) — one crop
/// line the manor buys back. The `id` here is the **crop** id.
#[derive(Debug, Clone, Default)]
pub struct CropProcure {
    pub crop_id: i32,
    /// Quantity left to buy (mutated as players sell crops).
    pub amount: i64,
    pub price: i64,
    pub start_amount: i64,
    /// Java `_rewardType` (0/1/2) — which reward the crop is exchanged for.
    pub reward_type: i32,
}

impl ManorLine for CropProcure {
    fn item_id(&self) -> i32 {
        self.crop_id
    }
    fn amount(&mut self) -> &mut i64 {
        &mut self.amount
    }
    fn start_amount(&self) -> i64 {
        self.start_amount
    }
}

/// What a seed line and a crop line have in common (Java's `CropProcure`
/// extends `SeedProduction`).
trait ManorLine: Clone {
    fn item_id(&self) -> i32;
    fn amount(&mut self) -> &mut i64;
    fn start_amount(&self) -> i64;

    /// Java `decreaseAmount`: subtract `value`, refusing (returning `false`)
    /// if it would go negative.
    fn decrease_amount(&mut self, value: i64) -> bool {
        let left = *self.amount() - value;
        if left < 0 {
            return false;
        }
        *self.amount() = left;
        true
    }
}

/// Every castle's lines of one kind, for the current and the next period.
#[derive(Debug, Default)]
struct Periods<T> {
    current: FxHashMap<i32, Vec<T>>,
    next: FxHashMap<i32, Vec<T>>,
}

impl<T: ManorLine> Periods<T> {
    fn list(&self, castle: i32, next: bool) -> &[T] {
        let period = if next { &self.next } else { &self.current };
        period.get(&castle).map_or(&[], Vec::as_slice)
    }

    fn line(&self, castle: i32, item_id: i32, next: bool) -> Option<&T> {
        self.list(castle, next)
            .iter()
            .find(|line| line.item_id() == item_id)
    }

    fn set(&mut self, castle: i32, next: bool, list: Vec<T>) {
        let period = if next {
            &mut self.next
        } else {
            &mut self.current
        };
        period.insert(castle, list);
    }

    /// Takes `value` off a current line; `false`, and no change, when there is
    /// no such line or it holds less.
    fn decrease(&mut self, castle: i32, item_id: i32, value: i64) -> bool {
        self.current
            .get_mut(&castle)
            .and_then(|list| list.iter_mut().find(|line| line.item_id() == item_id))
            .is_some_and(|line| line.decrease_amount(value))
    }

    fn remove(&mut self, castle: i32) {
        self.current.remove(&castle);
        self.next.remove(&castle);
    }

    /// The next period becomes the current one, carrying whatever amounts the
    /// owner set up, and is itself filled up to the start amounts again.
    fn roll(&mut self, castle: i32) {
        let lines = self.list(castle, true).to_vec();
        let mut fresh = lines.clone();
        for line in &mut fresh {
            *line.amount() = line.start_amount();
        }
        self.set(castle, false, lines);
        self.set(castle, true, fresh);
    }
}

/// Java `enums/ManorMode` — the manor's period phase. Ordinals match Java (the
/// mode is driven by a wall-clock schedule at boot; the scheduler + period
/// rollover are not ported yet, so the mode stays at its default). `APPROVED`
/// is the Java field default (`_mode = ManorMode.APPROVED`): the settled state
/// where the manor sells/buys but the setup is locked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ManorMode {
    Disabled,
    Modifiable,
    Maintenance,
    #[default]
    Approved,
}

/// Per-castle manor production/procure lists for the current and next period
/// (Java `CastleManorManager._production/_productionNext/_procure/_procureNext`,
/// keyed by castle id), plus the period [`ManorMode`].
#[derive(Debug, Default)]
pub struct ManorState {
    mode: ManorMode,
    seeds: Periods<SeedProduction>,
    crops: Periods<CropProcure>,
}

impl ManorState {
    /// Java `getManorMode` — the current period phase.
    #[must_use]
    pub fn mode(&self) -> ManorMode {
        self.mode
    }

    /// Set the period phase (Java's `scheduleModeChange` transitions; here
    /// driven by tests / a future scheduler).
    pub fn set_mode(&mut self, mode: ManorMode) {
        self.mode = mode;
    }

    /// Java `isManorApproved` — the settled phase (setup locked).
    #[must_use]
    pub fn is_manor_approved(&self) -> bool {
        self.mode == ManorMode::Approved
    }

    /// Java `isModifiablePeriod` — the owner may edit the next-period setup.
    #[must_use]
    pub fn is_modifiable_period(&self) -> bool {
        self.mode == ManorMode::Modifiable
    }

    /// Java `isUnderMaintenance` — the daily production/procure rollover window.
    #[must_use]
    pub fn is_under_maintenance(&self) -> bool {
        self.mode == ManorMode::Maintenance
    }

    /// Java `getSeedProduction(castleId, nextPeriod)`.
    #[must_use]
    pub fn seed_production(&self, castle: i32, next: bool) -> &[SeedProduction] {
        self.seeds.list(castle, next)
    }

    /// Java `getSeedProduct(castleId, seedId, nextPeriod)`.
    #[must_use]
    pub fn seed_product(&self, castle: i32, seed_id: i32, next: bool) -> Option<&SeedProduction> {
        self.seeds.line(castle, seed_id, next)
    }

    /// Java `getCropProcure(castleId, nextPeriod)`.
    #[must_use]
    pub fn crop_procure(&self, castle: i32, next: bool) -> &[CropProcure] {
        self.crops.list(castle, next)
    }

    /// Java `getCropProcure(castleId, cropId, nextPeriod)`.
    #[must_use]
    pub fn crop_procure_for(&self, castle: i32, crop_id: i32, next: bool) -> Option<&CropProcure> {
        self.crops.line(castle, crop_id, next)
    }

    /// Install a castle's seed-production list for a period (boot load / setup).
    pub fn set_seed_production(&mut self, castle: i32, next: bool, list: Vec<SeedProduction>) {
        self.seeds.set(castle, next, list);
    }

    /// Install a castle's crop-procure list for a period (boot load / setup).
    pub fn set_crop_procure(&mut self, castle: i32, next: bool, list: Vec<CropProcure>) {
        self.crops.set(castle, next, list);
    }

    /// Java `setNextSeedProduction(list, castleId)` — replace the castle's
    /// next-period seed setup (the owner's `RequestSetSeed`).
    pub fn set_next_seed_production(&mut self, castle: i32, list: Vec<SeedProduction>) {
        self.set_seed_production(castle, true, list);
    }

    /// Java `setNextCropProcure(list, castleId)` — replace the castle's
    /// next-period crop setup (the owner's `RequestSetCrop`).
    pub fn set_next_crop_procure(&mut self, castle: i32, list: Vec<CropProcure>) {
        self.set_crop_procure(castle, true, list);
    }

    /// Decrease a current-period seed's remaining amount (a player bought
    /// `value` of it). Returns `false` — leaving the amount unchanged — when the
    /// seed is absent or the buy would overdraw (Java `SeedProduction.decreaseAmount`).
    pub fn decrease_seed_amount(&mut self, castle: i32, seed_id: i32, value: i64) -> bool {
        self.seeds.decrease(castle, seed_id, value)
    }

    /// Decrease a current-period crop's remaining amount (a player sold `value`
    /// of it). Same semantics as [`Self::decrease_seed_amount`].
    pub fn decrease_crop_amount(&mut self, castle: i32, crop_id: i32, value: i64) -> bool {
        self.crops.decrease(castle, crop_id, value)
    }

    /// Java `resetManorData(castleId)`: drop every period list of the castle
    /// (its owner is gone).
    pub fn reset(&mut self, castle: i32) {
        self.seeds.remove(castle);
        self.crops.remove(castle);
    }

    /// The daily production rollover (the data half of Java `changeMode`'s
    /// `APPROVED` case): the castle's next-period setup becomes current, and the
    /// next period is re-seeded from it with amounts reset to their start (a
    /// fresh full period). Java shares the `SeedProduction`/`CropProcure` objects
    /// between the two lists (a latent aliasing quirk); this port keeps them
    /// independent clones, which matches the intended "next starts fresh"
    /// semantics — and is observably equivalent, since a setup always writes
    /// `amount == startAmount` and only the *current* lists are decremented by
    /// players. The economic settlement around this call (crop payout, treasury
    /// refund/charge, affordability gating) lives at the caller.
    pub fn roll_period(&mut self, castle: i32) {
        self.seeds.roll(castle);
        self.crops.roll(castle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn period_and_lookup_getters() {
        let mut m = ManorState::default();
        m.set_seed_production(
            1,
            false,
            vec![SeedProduction {
                seed_id: 5016,
                amount: 100,
                price: 3,
                start_amount: 100,
            }],
        );
        m.set_crop_procure(
            1,
            true,
            vec![CropProcure {
                crop_id: 5073,
                amount: 50,
                price: 9,
                start_amount: 50,
                reward_type: 1,
            }],
        );

        // Current-period seed production is set; next-period is empty.
        assert_eq!(m.seed_production(1, false).len(), 1);
        assert!(m.seed_production(1, true).is_empty());
        assert_eq!(m.seed_product(1, 5016, false).unwrap().amount, 100);
        assert!(m.seed_product(1, 9999, false).is_none());

        // Crop procure was set for the next period only.
        assert!(m.crop_procure(1, false).is_empty());
        assert_eq!(m.crop_procure_for(1, 5073, true).unwrap().reward_type, 1);

        // An unknown castle is empty, not a panic.
        assert!(m.seed_production(9, false).is_empty());
    }

    #[test]
    fn roll_period_promotes_next_and_resets() {
        let mut m = ManorState::default();
        // Next-period setup with a mid-period amount (300) below its start (500).
        m.set_next_seed_production(
            1,
            vec![SeedProduction {
                seed_id: 5016,
                amount: 300,
                price: 3,
                start_amount: 500,
            }],
        );
        assert!(
            m.seed_production(1, false).is_empty(),
            "current empty before roll"
        );

        m.roll_period(1);

        // Next → current, carrying its amount.
        let cur = m.seed_production(1, false);
        assert_eq!(cur.len(), 1);
        assert_eq!(cur[0].seed_id, 5016);
        assert_eq!(cur[0].amount, 300, "current carries the next-period amount");
        // Next is re-seeded with amounts reset to start (a fresh full period).
        let next = m.seed_production(1, true);
        assert_eq!(next.len(), 1);
        assert_eq!(next[0].amount, 500, "next resets to its start amount");
        // The two lists are independent (no Java-style aliasing).
        assert_ne!(cur[0].amount, next[0].amount);
    }

    #[test]
    fn decrease_amount_refuses_negative() {
        let mut s = SeedProduction {
            seed_id: 1,
            amount: 10,
            price: 1,
            start_amount: 10,
        };
        assert!(s.decrease_amount(4));
        assert_eq!(s.amount, 6);
        assert!(!s.decrease_amount(7), "would go negative → refused");
        assert_eq!(s.amount, 6, "amount unchanged on refusal");
    }
}
