//! The database migrations, the schema's only definition. Each must stay
//! idempotent: `up` against the live database must change nothing.

pub use sea_orm_migration::prelude::*;

mod dialect;
mod m20260801_000001_baseline_login;
mod m20260801_000002_baseline_game;
mod m20260801_000003_master_accounts;
mod m20260908_000001_grandboss_real_hp;
mod m20261007_000001_ip_bans;
mod m20261028_000001_salvation;
mod m20261029_000001_paperdoll_37;
mod m20261030_000001_drop_interlude_tables;
mod m20261220_000001_fort_seed;
mod m20261224_000001_stale_class_buffs;
mod m20261230_000001_suppressed_buffs;
mod m20261230_000002_password_width;
mod m20261231_000001_mentee_key;
#[doc(hidden)]
pub mod testing;

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20260801_000001_baseline_login::Migration),
            Box::new(m20260801_000002_baseline_game::Migration),
            Box::new(m20260801_000003_master_accounts::Migration),
            Box::new(m20260908_000001_grandboss_real_hp::Migration),
            Box::new(m20261007_000001_ip_bans::Migration),
            Box::new(m20261028_000001_salvation::Migration),
            Box::new(m20261029_000001_paperdoll_37::Migration),
            Box::new(m20261030_000001_drop_interlude_tables::Migration),
            Box::new(m20261220_000001_fort_seed::Migration),
            Box::new(m20261224_000001_stale_class_buffs::Migration),
            Box::new(m20261230_000001_suppressed_buffs::Migration),
            Box::new(m20261230_000002_password_width::Migration),
            Box::new(m20261231_000001_mentee_key::Migration),
        ]
    }
}
