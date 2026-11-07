//! The two `announcements` rows Essence's `dist/sql/game/announcements.sql`
//! installs: `NORMAL` lines every player is sent on entering the world.
//! Remove them with `//announces remove <id>`.

use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

const ROWS: &[&str] = &[
    "Thanks for using L2jMobius!",
    "[=http://www.l2jmobius.org/=]",
];

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for content in ROWS {
            manager
                .exec_stmt(
                    Query::insert()
                        .into_table(Alias::new("announcements"))
                        .columns([
                            Alias::new("type"),
                            Alias::new("author"),
                            Alias::new("content"),
                        ])
                        .values_panic([0.into(), "L2jMobius".into(), (*content).into()])
                        .to_owned(),
                )
                .await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for content in ROWS {
            manager
                .exec_stmt(
                    Query::delete()
                        .from_table(Alias::new("announcements"))
                        .and_where(Expr::col(Alias::new("author")).eq("L2jMobius"))
                        .and_where(Expr::col(Alias::new("content")).eq(*content))
                        .to_owned(),
                )
                .await?;
        }
        Ok(())
    }
}
