use rustc_hash::FxHashMap;

#[derive(Debug, Clone, Default)]
pub struct SeedProduction {
    pub seed_id: i32,
    pub amount: i64,
    pub price: i64,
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

#[derive(Debug, Clone, Default)]
pub struct CropProcure {
    pub crop_id: i32,
    pub amount: i64,
    pub price: i64,
    pub start_amount: i64,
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

trait ManorLine: Clone {
    fn item_id(&self) -> i32;
    fn amount(&mut self) -> &mut i64;
    fn start_amount(&self) -> i64;

    fn decrease_amount(&mut self, value: i64) -> bool {
        let left = *self.amount() - value;
        if left < 0 {
            return false;
        }
        *self.amount() = left;
        true
    }
}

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

/// `Approved` is the default: the manor trades and the setup is locked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ManorMode {
    Disabled,
    Modifiable,
    Maintenance,
    #[default]
    Approved,
}

#[derive(Debug, Default)]
pub struct ManorState {
    mode: ManorMode,
    seeds: Periods<SeedProduction>,
    crops: Periods<CropProcure>,
}

impl ManorState {
    #[must_use]
    pub fn mode(&self) -> ManorMode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: ManorMode) {
        self.mode = mode;
    }

    #[must_use]
    pub fn is_manor_approved(&self) -> bool {
        self.mode == ManorMode::Approved
    }

    #[must_use]
    pub fn is_modifiable_period(&self) -> bool {
        self.mode == ManorMode::Modifiable
    }

    #[must_use]
    pub fn is_under_maintenance(&self) -> bool {
        self.mode == ManorMode::Maintenance
    }

    #[must_use]
    pub fn seed_production(&self, castle: i32, next: bool) -> &[SeedProduction] {
        self.seeds.list(castle, next)
    }

    #[must_use]
    pub fn seed_product(&self, castle: i32, seed_id: i32, next: bool) -> Option<&SeedProduction> {
        self.seeds.line(castle, seed_id, next)
    }

    #[must_use]
    pub fn crop_procure(&self, castle: i32, next: bool) -> &[CropProcure] {
        self.crops.list(castle, next)
    }

    #[must_use]
    pub fn crop_procure_for(&self, castle: i32, crop_id: i32, next: bool) -> Option<&CropProcure> {
        self.crops.line(castle, crop_id, next)
    }

    pub fn set_seed_production(&mut self, castle: i32, next: bool, list: Vec<SeedProduction>) {
        self.seeds.set(castle, next, list);
    }

    pub fn set_crop_procure(&mut self, castle: i32, next: bool, list: Vec<CropProcure>) {
        self.crops.set(castle, next, list);
    }

    pub fn set_next_seed_production(&mut self, castle: i32, list: Vec<SeedProduction>) {
        self.set_seed_production(castle, true, list);
    }

    pub fn set_next_crop_procure(&mut self, castle: i32, list: Vec<CropProcure>) {
        self.set_crop_procure(castle, true, list);
    }

    pub fn decrease_seed_amount(&mut self, castle: i32, seed_id: i32, value: i64) -> bool {
        self.seeds.decrease(castle, seed_id, value)
    }

    pub fn decrease_crop_amount(&mut self, castle: i32, crop_id: i32, value: i64) -> bool {
        self.crops.decrease(castle, crop_id, value)
    }

    pub fn reset(&mut self, castle: i32) {
        self.seeds.remove(castle);
        self.crops.remove(castle);
    }

    /// The data half of the daily rollover: the caller does the payouts,
    /// refunds and charges.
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

        assert_eq!(m.seed_production(1, false).len(), 1);
        assert!(m.seed_production(1, true).is_empty());
        assert_eq!(m.seed_product(1, 5016, false).unwrap().amount, 100);
        assert!(m.seed_product(1, 9999, false).is_none());

        assert!(m.crop_procure(1, false).is_empty());
        assert_eq!(m.crop_procure_for(1, 5073, true).unwrap().reward_type, 1);

        assert!(m.seed_production(9, false).is_empty());
    }

    #[test]
    fn roll_period_promotes_next_and_resets() {
        let mut m = ManorState::default();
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

        let cur = m.seed_production(1, false);
        assert_eq!(cur.len(), 1);
        assert_eq!(cur[0].seed_id, 5016);
        assert_eq!(cur[0].amount, 300, "current carries the next-period amount");
        let next = m.seed_production(1, true);
        assert_eq!(next.len(), 1);
        assert_eq!(next[0].amount, 500, "next resets to its start amount");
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
