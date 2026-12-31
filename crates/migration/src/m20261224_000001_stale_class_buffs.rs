//! Not to be rerun outside the tracker: it would delete rows the server has
//! written since. `charId` is quoted because PostgreSQL holds it
//! case-sensitive.

use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "DELETE FROM character_skills_save WHERE restore_type = 0 \
                 AND class_index <> COALESCE(( \
                     SELECT s.class_index FROM character_subclasses s \
                     JOIN characters c ON c.\"charId\" = s.\"charId\" \
                     WHERE s.\"charId\" = character_skills_save.\"charId\" \
                     AND s.class_id = c.classid), 0)",
            )
            .await?;
        Ok(())
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Ok(())
    }
}
