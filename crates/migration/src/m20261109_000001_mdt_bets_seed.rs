//! The eight `mdt_bets` lanes Essence's `dist/sql/game/mdt_bets.sql`
//! installs, each at 0. `MonsterRaceManager.calculateOdds` builds one odd
//! per stored lane, and the race end reads the winner's, so the lanes must
//! exist before the first race. A lane already stored keeps its bet.

use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for lane in 1..=8 {
            manager
                .exec_stmt(
                    Query::insert()
                        .into_table(Alias::new("mdt_bets"))
                        .columns([Alias::new("lane_id"), Alias::new("bet")])
                        .values_panic([lane.into(), 0.into()])
                        .on_conflict(
                            OnConflict::column(Alias::new("lane_id"))
                                .do_nothing()
                                .to_owned(),
                        )
                        .to_owned(),
                )
                .await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .exec_stmt(
                Query::delete()
                    .from_table(Alias::new("mdt_bets"))
                    .and_where(Expr::col(Alias::new("bet")).eq(0))
                    .to_owned(),
            )
            .await?;
        Ok(())
    }
}
