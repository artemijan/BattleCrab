//! One-off cleanup of `character_skills_save` buff rows (`restore_type = 0`)
//! for a character's inactive class indices. Builds before the per-class
//! store (2026-12-22) wrote buff rows under every index; with
//! `SubclassStoreSkillCooltime` on, the first switch to such an index would
//! bring the old buff back. Java never leaves one there without that option
//! (a switch stores the reuses alone), so dropping them loses nothing Java
//! would keep on the default configuration.
//!
//! The active index is the one the login computes: the `character_subclasses`
//! slot whose `class_id` is `characters.classid`, else 0. Reuse rows
//! (`restore_type = 1`) stay. A second `up` deletes only rows the server has
//! written since, so it is not rerun outside the tracker; `down` has nothing
//! to restore. `charId` is quoted for PostgreSQL, where the baseline made it
//! a case-sensitive identifier.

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
