//! Not idempotent by itself: a row at 22 cannot tell whether it was shifted.
//! `down` moves anything worn in an agathion slot back to the bag.

use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

const FIRST_MOVED: i32 = 17;
const SHIFT: i32 = 5;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(&format!(
                "UPDATE items SET loc_data = loc_data + {SHIFT} \
                 WHERE loc = 'PAPERDOLL' AND loc_data >= {FIRST_MOVED}"
            ))
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        db.execute_unprepared(&format!(
            "UPDATE items SET loc = 'INVENTORY', loc_data = 0 \
             WHERE loc = 'PAPERDOLL' AND loc_data >= {FIRST_MOVED} \
             AND loc_data < {}",
            FIRST_MOVED + SHIFT
        ))
        .await?;
        db.execute_unprepared(&format!(
            "UPDATE items SET loc_data = loc_data - {SHIFT} \
             WHERE loc = 'PAPERDOLL' AND loc_data >= {}",
            FIRST_MOVED + SHIFT
        ))
        .await?;
        Ok(())
    }
}
