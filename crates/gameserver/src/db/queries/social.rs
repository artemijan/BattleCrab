//! Mail, block lists and the moderation-row reads.

use super::super::ItemRow;
use commons::util::now_millis;
use models::entity;

use models::sea_orm::DatabaseConnection;
use models::sea_orm::{ColumnTrait, EntityTrait, QueryFilter, QueryOrder, QuerySelect};

/// Every persisted item auction + its bids, plus the next auction id (Java
/// `ItemAuctionManager` boot load: `MAX(auctionId)+1` and each instance's
/// `loadAuction`). Empty on this dist.
/// Java `MailManager.load` + the `loc = 'MAIL'` item rows, in one pass.
/// Tolerates the tables being absent (a minimal test schema has neither).
pub(crate) async fn load_mail(
    db: &DatabaseConnection,
) -> (Vec<crate::model::mail::Message>, Vec<(i32, Vec<ItemRow>)>) {
    use crate::model::mail::{MailType, Message};

    // The flag columns are enum('true','false') text; older rows may carry '1'.
    let truthy = |v: &str| v.eq_ignore_ascii_case("true") || v == "1";
    let messages = entity::messages::Entity::find()
        .order_by_asc(entity::messages::Column::Expiration)
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| Message {
            id: r.message_id,
            sender_id: r.sender_id,
            receiver_id: r.receiver_id,
            subject: r.subject.unwrap_or_default(),
            content: r.content.unwrap_or_default(),
            expiration: r.expiration,
            req_adena: r.req_adena,
            has_attachments: truthy(&r.has_attachments),
            unread: truthy(&r.is_unread),
            deleted_by_sender: truthy(&r.is_deleted_by_sender),
            deleted_by_receiver: truthy(&r.is_deleted_by_receiver),
            mail_type: MailType::from_id(r.send_by_system),
            returned: truthy(&r.is_returned),
            item_id: r.item_id,
            enchant_lvl: r.enchant_lvl,
            elementals: parse_elementals(r.elementals.as_deref()),
        })
        .collect();

    let mut by_message: std::collections::HashMap<i32, Vec<ItemRow>> =
        std::collections::HashMap::new();
    let rows = entity::items::Entity::find()
        .filter(entity::items::Column::Loc.eq("MAIL"))
        .all(db)
        .await
        .unwrap_or_default();
    // Attachments hang off the message through `loc_data`.
    for r in super::character_load::with_extras(db, rows).await {
        by_message.entry(r.loc_data).or_default().push(r);
    }
    (messages, by_message.into_iter().collect())
}
/// `PunishmentManager.load` (G31): every active punishment, minus the rows that
/// have already expired (Java skips them, counting them as "expired"). Returns
/// `(next_id, rows)` — `next_id` seeds the game-thread id allocator. Fail-open
/// (empty) if the table is absent, like a minimal test schema.
/// Java `BotReportTable.loadReportedCharData` — every stored report row.
/// Fail-open (empty) if the table is absent, like the other boot loaders.
pub(crate) async fn load_bot_reports(db: &DatabaseConnection) -> Vec<(i32, i32, i64)> {
    entity::bot_reported_char_data::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| (r.bot_id, r.reporter_id, r.report_date))
        .collect()
}
pub(crate) async fn load_punishments(
    db: &DatabaseConnection,
) -> (i32, Vec<crate::model::punishment::Punishment>) {
    use crate::model::punishment::{Punishment, PunishmentAffect, PunishmentType};

    let now = now_millis();
    let all = entity::punishments::Entity::find()
        .all(db)
        .await
        .unwrap_or_default();
    let rows: Vec<Punishment> = all
        .iter()
        .filter_map(|row| {
            let affect = PunishmentAffect::from_name(&row.affect)?;
            let ptype = PunishmentType::from_name(&row.r#type)?;
            // Java's `load` skips already-expired rows.
            if row.expiration > 0 && now > row.expiration {
                return None;
            }
            Some(Punishment {
                id: row.id,
                key: row.key.clone(),
                affect,
                ptype,
                expiration: row.expiration,
                reason: row.reason.clone(),
                punished_by: row.punished_by.clone(),
            })
        })
        .collect();

    // The id allocator must clear *every* persisted id, not just the still-active
    // ones — an expired row we filtered out above may still own the max id until
    // the operator purges it, and reusing that id would collide on INSERT.
    // `all` (not `rows`) on purpose: an expired row we filtered out still owns
    // its id.
    let loaded_max = all.iter().map(|row| row.id).max().unwrap_or(0);
    let next_id = (loaded_max + 1).max(1);
    (next_id, rows)
}
pub(crate) const BLOCK_RELATION: i32 = 1;
/// **Every** character's block list — Java `BlockList.loadList`, but read in
/// one pass at boot rather than per player, because the port keeps them in one
/// world-level map (see `World::block_lists`).
///
/// Java skips a row pointing at the owner (`friendId == objId`); kept, since a
/// self-block would make a player deaf to their own broadcast.
pub(crate) async fn load_all_block_lists(
    db: &DatabaseConnection,
) -> Vec<(i32, std::collections::HashSet<i32>)> {
    let mut out: std::collections::HashMap<i32, std::collections::HashSet<i32>> =
        std::collections::HashMap::new();
    for row in entity::character_friends::Entity::find()
        .filter(entity::character_friends::Column::Relation.eq(BLOCK_RELATION))
        .all(db)
        .await
        .unwrap_or_default()
    {
        if row.char_id != row.friend_id {
            out.entry(row.char_id).or_default().insert(row.friend_id);
        }
    }
    out.into_iter().collect()
}

/// `MentorManager.load` (`SELECT * FROM character_mentees`) and, for everyone
/// on either side, what `Mentee.load` reads of an offline character:
/// `(mentor, mentee)` pairs and `(charId, char_name, base_class, level)`.
pub(crate) async fn load_mentees(
    db: &DatabaseConnection,
) -> (Vec<(i32, i32)>, Vec<(i32, String, i32, i32)>) {
    let pairs: Vec<(i32, i32)> = entity::character_mentees::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| (r.mentor_id, r.char_id))
        .collect();
    let ids: std::collections::BTreeSet<i32> = pairs.iter().flat_map(|&(a, b)| [a, b]).collect();
    if ids.is_empty() {
        return (pairs, Vec::new());
    }
    let infos = entity::characters::Entity::find()
        .filter(entity::characters::Column::CharId.is_in(ids))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|c| (c.char_id, c.char_name, c.base_class, c.level.unwrap_or(1)))
        .collect();
    (pairs, infos)
}

/// Java's `MailMessage(ResultSet)`: `elementals` is six `;`-separated values;
/// anything else leaves them all zero.
fn parse_elementals(text: Option<&str>) -> [i32; 6] {
    let mut out = [0; 6];
    let Some(text) = text else {
        return out;
    };
    let parts: Vec<&str> = text.split(';').collect();
    if parts.len() == 6 {
        for (slot, part) in out.iter_mut().zip(parts) {
            *slot = part.trim().parse().unwrap_or(0);
        }
    }
    out
}

/// Java `PartyMatchingHistoryTable`'s load: the newest
/// `HISTORY_SIZE` rows. F125: Java reads them newest first and then appends
/// new rooms at the end, so the order flipped on every restart and the
/// overflow dropped the newest restored room; this returns them oldest first.
pub(crate) async fn load_party_matching_history(db: &DatabaseConnection) -> Vec<(String, String)> {
    let mut rows: Vec<(String, String)> = entity::party_matching_history::Entity::find()
        .order_by_desc(entity::party_matching_history::Column::Id)
        .limit(crate::model::matching_room::HISTORY_SIZE as u64)
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| (r.title.unwrap_or_default(), r.leader.unwrap_or_default()))
        .collect();
    rows.reverse();
    rows
}
