//! Monster Derby Track rows.

use crate::{DbCommand, update, upsert, warn_err};
use entities::entity::{mdt_bets, mdt_history};
use entities::sea_orm::DatabaseConnection;

/// Run one of this module's `DbCommand`s; [`super::handle`] routes only
/// those here.
pub(super) async fn handle(db: &DatabaseConnection, cmd: DbCommand) {
    let written = match cmd {
        DbCommand::SaveMdtHistory {
            race_id,
            first,
            second,
            odd_rate,
        } => {
            let row = mdt_history::Model {
                race_id,
                first: Some(first),
                second: Some(second),
                odd_rate: Some(odd_rate),
            };
            upsert(db, row).await
        }
        DbCommand::SaveMdtBet { lane, bet } => {
            let row = mdt_bets::Model {
                lane_id: lane,
                bet: Some(bet),
            };
            upsert(db, row).await
        }
        DbCommand::ClearMdtBets => {
            update::<mdt_bets::Entity>(db, [(mdt_bets::Column::Bet, 0.into())], []).await
        }
        _ => unreachable!("`db::commands::handle` routed a non-minigames command here"),
    };
    warn_err(written);
}
