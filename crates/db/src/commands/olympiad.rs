//! Olympiad and hero rows.

use crate::{
    DbCommand, DbEvent, EventTx, HeroRow, OlympiadNobleRow, delete, insert, load_hero_fights,
    update, update_by_id, upsert, warn_err,
};
use entities::entity::{
    characters, heroes, heroes_diary, items, olympiad_data, olympiad_fights, olympiad_nobles,
    olympiad_nobles_eom,
};
use entities::sea_orm::ActiveValue::Set;
use entities::sea_orm::{ColumnTrait, DatabaseConnection, DbErr, EntityTrait};

/// Run one of this module's `DbCommand`s; [`super::handle`] routes only
/// those here.
pub(super) async fn handle(db: &DatabaseConnection, event_tx: &EventTx, cmd: DbCommand) {
    let written = match cmd {
        DbCommand::SaveOlympiad {
            current_cycle,
            period,
            olympiad_end,
            validation_end,
            next_weekly_change,
            nobles,
        } => {
            let row = olympiad_data::Model {
                id: 0,
                current_cycle,
                period,
                olympiad_end,
                validation_end,
                next_weekly_change,
            };
            warn_err(upsert(db, row).await);
            return save_nobles(db, nobles).await;
        }
        DbCommand::DeleteOlympiadNobles => delete::<olympiad_nobles::Entity>(db, []).await,
        DbCommand::SaveHeroes { heroes } => return save_heroes(db, heroes).await,
        DbCommand::DeleteHeroItems { item_ids } => delete_hero_items(db, item_ids).await,
        DbCommand::SnapshotOlympiadEom => return snapshot_olympiad_eom(db).await,
        DbCommand::ClaimHero { char_id } => {
            let claimed = [(heroes::Column::Claimed, "true".into())];
            update_by_id::<heroes::Entity>(db, char_id, claimed).await
        }
        DbCommand::UpdateHeroMessage { char_id, message } => {
            let message = [(heroes::Column::Message, message.into())];
            update_by_id::<heroes::Entity>(db, char_id, message).await
        }
        DbCommand::SaveHeroDiary {
            char_id,
            time,
            action,
            param,
        } => {
            let row = heroes_diary::Model {
                char_id,
                time,
                action,
                param,
            };
            insert(db, row).await
        }
        DbCommand::SaveOlympiadFight {
            char_ids,
            classes,
            winner,
            start,
            time,
            classed,
        } => {
            let row = olympiad_fights::Model {
                char_one_id: char_ids[0],
                char_two_id: char_ids[1],
                char_one_class: classes[0],
                char_two_class: classes[1],
                winner,
                start,
                time,
                classed: i32::from(classed),
            };
            insert(db, row).await
        }
        DbCommand::LoadHeroFights { char_ids } => {
            let fights = load_hero_fights(db, &char_ids).await;
            let _ = event_tx.send(DbEvent::HeroFightsLoaded { fights });
            return;
        }
        _ => unreachable!("`db::commands::handle` routed a non-olympiad command here"),
    };
    warn_err(written);
}

async fn save_nobles(db: &DatabaseConnection, nobles: Vec<OlympiadNobleRow>) {
    for n in nobles {
        let row = olympiad_nobles::Model {
            char_id: n.char_id,
            class_id: n.class_id,
            olympiad_points: n.points,
            competitions_done: n.comp_done,
            competitions_won: n.comp_won,
            competitions_lost: n.comp_lost,
            competitions_drawn: n.comp_drawn,
            competitions_done_week: n.comp_done_week,
        };
        warn_err(upsert(db, row).await);
    }
}

async fn save_heroes(db: &DatabaseConnection, heroes: Vec<HeroRow>) {
    // `Hero.computeNewHeroes`: `UPDATE heroes SET played = 0`, then the new
    // crown. The old rows stay, so a hero crowned again counts on from them.
    let not_played = [(heroes::Column::Played, 0.into())];
    warn_err(update::<heroes::Entity>(db, not_played, []).await);
    for h in heroes {
        let row = heroes::ActiveModel {
            char_id: Set(h.char_id),
            class_id: Set(h.class_id),
            count: Set(h.count),
            played: Set(1),
            claimed: Set(h.claimed.to_string()),
            ..Default::default()
        };
        warn_err(upsert(db, row).await);
    }
}

async fn delete_hero_items(db: &DatabaseConnection, item_ids: Vec<i32>) -> Result<(), DbErr> {
    use entities::sea_orm::sea_query::Query;
    let privileged = Query::select()
        .column(characters::Column::CharId)
        .from(characters::Entity)
        .and_where(characters::Column::Accesslevel.gt(0))
        .to_owned();
    let theirs = [
        items::Column::ItemId.is_in(item_ids),
        items::Column::OwnerId.not_in_subquery(privileged),
    ];
    delete::<items::Entity>(db, theirs).await
}

async fn snapshot_olympiad_eom(db: &DatabaseConnection) {
    // Java runs `TRUNCATE olympiad_nobles_eom` then
    // `INSERT INTO olympiad_nobles_eom SELECT … FROM olympiad_nobles`.
    warn_err(delete::<olympiad_nobles_eom::Entity>(db, []).await);
    let live = olympiad_nobles::Entity::find().all(db).await;
    for n in live.unwrap_or_default() {
        let row = olympiad_nobles_eom::Model {
            char_id: n.char_id,
            class_id: n.class_id,
            olympiad_points: n.olympiad_points,
            competitions_done: n.competitions_done,
            competitions_won: n.competitions_won,
            competitions_lost: n.competitions_lost,
            competitions_drawn: n.competitions_drawn,
        };
        warn_err(insert(db, row).await);
    }
}
