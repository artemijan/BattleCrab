//! Friends, block lists, mail, and the moderation rows (punishments, bot
//! reports, petition feedback).

use crate::{
    BLOCK_RELATION, BirthdayDay, BirthdayMatch, DbCommand, DbEvent, EventTx, MailRow, delete,
    insert, insert_new, update, update_by_id, upsert, warn_err,
};
use data::model::char_data::ItemRow;
use entities::entity::{
    bot_reported_char_data, character_contacts, character_friends, character_mentees,
    character_premium_items, characters, custom_mail, items, messages, party_matching_history,
    petition_feedback, pets, punishments,
};
use entities::sea_orm::ActiveValue::{NotSet, Set};
use entities::sea_orm::sea_query::{Expr, ExprTrait, Func};
use entities::sea_orm::{ColumnTrait, DatabaseConnection, DbErr, EntityTrait, QueryFilter};

/// Run one of this module's `DbCommand`s; [`super::handle`] routes only
/// those here.
pub(super) async fn handle(db: &DatabaseConnection, event_tx: &EventTx, cmd: DbCommand) {
    let written = match cmd {
        // Both directions in one statement, as Java's two-row INSERT does.
        DbCommand::InsertFriendPair { a, b } => {
            insert_new(db, [relation(a, b, 0), relation(b, a, 0)]).await
        }
        // Java `BlockList.updateInDB(add)` — one row, one direction,
        // `relation = 1`. Unlike a friendship, blocking is not mutual.
        DbCommand::InsertBlock { owner, target } => {
            insert_new(db, [relation(owner, target, BLOCK_RELATION)]).await
        }
        DbCommand::DeleteBlock { owner, target } => {
            use character_friends::Column;
            let row = [
                Column::CharId.eq(owner),
                Column::FriendId.eq(target),
                Column::Relation.eq(BLOCK_RELATION),
            ];
            delete::<character_friends::Entity>(db, row).await
        }
        DbCommand::InsertMentee { char_id, mentor_id } => {
            let row = character_mentees::ActiveModel {
                char_id: Set(char_id),
                mentor_id: Set(mentor_id),
            };
            insert_new(db, [row]).await
        }
        DbCommand::DeleteMentee { mentor_id, char_id } => {
            use character_mentees::Column;
            let row = [Column::MentorId.eq(mentor_id), Column::CharId.eq(char_id)];
            delete::<character_mentees::Entity>(db, row).await
        }
        // NOTE: this one is deliberately **not** filtered by `relation`,
        // matching Java's `RequestFriendDel`
        // (`DELETE ... WHERE (charId=? AND friendId=?) OR (...)`). So
        // removing a friendship also clears a block row for the same pair
        // in either direction — a real upstream quirk, reachable when one
        // side blocks and the other later befriends and unfriends. Ported
        // as behaviour rather than intent; the block commands above are
        // relation-scoped precisely so they cannot do the reverse.
        DbCommand::DeleteFriendPair { a, b } => {
            use character_friends::Column::{CharId, FriendId};
            let either_way = CharId
                .eq(a)
                .and(FriendId.eq(b))
                .or(CharId.eq(b).and(FriendId.eq(a)));
            delete::<character_friends::Entity>(db, [either_way]).await
        }
        DbCommand::UpdateFriendMemo {
            char_id,
            friend_id,
            memo,
        } => {
            use character_friends::Column;
            let row = [Column::CharId.eq(char_id), Column::FriendId.eq(friend_id)];
            update::<character_friends::Entity>(db, [(Column::Memo, memo.into())], row).await
        }
        DbCommand::UpdatePremiumItem {
            char_id,
            item_num,
            count,
        } => {
            let left = [(character_premium_items::Column::ItemCount, count.into())];
            let row = premium_item(char_id, item_num);
            update::<character_premium_items::Entity>(db, left, row).await
        }
        DbCommand::DeletePremiumItem { char_id, item_num } => {
            let row = premium_item(char_id, item_num);
            delete::<character_premium_items::Entity>(db, row).await
        }
        DbCommand::InsertPartyMatchingHistory { title, leader } => {
            return insert_party_matching_history(db, title, leader).await;
        }
        DbCommand::StoreContact {
            char_id,
            contact_id,
        } => {
            let row = character_contacts::ActiveModel {
                char_id: Set(char_id),
                contact_id: Set(contact_id),
            };
            insert_new(db, [row]).await
        }
        DbCommand::DeleteContact {
            char_id,
            contact_id,
        } => {
            use character_contacts::Column;
            let row = [Column::CharId.eq(char_id), Column::ContactId.eq(contact_id)];
            delete::<character_contacts::Entity>(db, row).await
        }
        DbCommand::CheckPetName {
            client_id,
            name,
            pet_item_id,
        } => return check_pet_name(db, event_tx, client_id, name, pet_item_id).await,
        DbCommand::LoadCharDetail {
            client_id,
            name,
            char_id,
        } => return load_char_detail(db, event_tx, client_id, name, char_id).await,
        DbCommand::StoreMail { message } => store_mail(db, message).await,
        DbCommand::UpdateMailFlags {
            message_id,
            unread,
            has_attachments,
            deleted_by_sender,
            deleted_by_receiver,
        } => {
            use messages::Column;
            let flags = [
                (Column::IsUnread, unread),
                (Column::HasAttachments, has_attachments),
                (Column::IsDeletedBySender, deleted_by_sender),
                (Column::IsDeletedByReceiver, deleted_by_receiver),
            ];
            let cols = flags.map(|(col, on)| (col, on.to_string().into()));
            update_by_id::<messages::Entity>(db, message_id, cols).await
        }
        DbCommand::DeleteMail { message_id } => {
            warn_err(messages::Entity::delete_by_id(message_id).exec(db).await);
            clear_mail_items(db, message_id).await
        }
        DbCommand::StoreMailItems {
            message_id,
            owner_id,
            items,
        } => return store_mail_items(db, message_id, owner_id, items).await,
        DbCommand::LoadCustomMail => return load_custom_mail(db, event_tx).await,
        DbCommand::LoadBirthdays { days } => return load_birthdays(db, event_tx, days).await,
        DbCommand::DeleteCustomMail { date, receiver } => {
            use custom_mail::Column;
            let row = [Column::Date.eq(date), Column::Receiver.eq(receiver)];
            delete::<custom_mail::Entity>(db, row).await
        }
        DbCommand::StoreBotReports { rows } => return store_bot_reports(db, rows).await,
        DbCommand::StorePunishment {
            id,
            key,
            affect,
            ptype,
            expiration,
            reason,
            punished_by,
        } => {
            let row = punishments::Model {
                id,
                key,
                affect,
                r#type: ptype,
                expiration,
                reason,
                punished_by,
            };
            upsert(db, row).await
        }
        DbCommand::ExpirePunishment { id, at } => {
            let expired = [(punishments::Column::Expiration, at.into())];
            update_by_id::<punishments::Entity>(db, id, expired).await
        }
        DbCommand::BanIp {
            ip,
            expires_at,
            reason,
        } => {
            let now = commons::util::now_millis();
            let by = "game_server";
            entities::repo::ip_bans::ban_at_least(db, &ip, expires_at, &reason, by, now)
                .await
                .map(drop)
        }
        DbCommand::StorePetitionFeedback {
            char_name,
            gm_name,
            rate,
            message,
            date,
        } => {
            let row = petition_feedback::Model {
                char_name,
                gm_name,
                rate,
                message,
                date,
            };
            insert(db, row).await
        }
        _ => unreachable!("`db::commands::handle` routed a non-social command here"),
    };
    warn_err(written);
}

/// A `character_friends` row, the memo left to its default.
fn relation(char_id: i32, friend_id: i32, relation: i32) -> character_friends::ActiveModel {
    character_friends::ActiveModel {
        char_id: Set(char_id),
        friend_id: Set(friend_id),
        relation: Set(relation),
        memo: NotSet,
    }
}

/// The key of one premium item.
fn premium_item(char_id: i32, item_num: i32) -> [Expr; 2] {
    use character_premium_items::Column;
    [Column::CharId.eq(char_id), Column::ItemNum.eq(item_num)]
}

async fn store_mail(db: &DatabaseConnection, message: MailRow) -> Result<(), DbErr> {
    let elementals = message.elementals.map(|value| value.to_string());
    // The boolean-ish columns are enum('true','false') text.
    let row = messages::ActiveModel {
        message_id: Set(message.message_id),
        sender_id: Set(message.sender_id),
        receiver_id: Set(message.receiver_id),
        subject: Set(Some(message.subject)),
        content: Set(Some(message.content)),
        expiration: Set(message.expiration),
        req_adena: Set(message.req_adena),
        has_attachments: Set(message.has_attachments.to_string()),
        is_unread: Set(message.unread.to_string()),
        is_deleted_by_sender: Set(message.deleted_by_sender.to_string()),
        is_deleted_by_receiver: Set(message.deleted_by_receiver.to_string()),
        send_by_system: Set(message.send_by_system),
        is_returned: Set(message.returned.to_string()),
        item_id: Set(message.item_id),
        enchant_lvl: Set(message.enchant_lvl),
        elementals: Set(Some(elementals.join(";"))),
        ..Default::default()
    };
    upsert(db, row).await
}

/// Drop every item attached to a mail message.
///
/// `loc = 'MAIL'` **and** `loc_data = <message id>` together: `loc_data` is a
/// generic slot number reused by every storage kind, so filtering on it alone
/// would take warehouse and paperdoll rows with it.
///
/// Both the delete of a message and the store of one begin here — the store
/// because it rewrites the attachment set wholesale, and re-inserting over a
/// stale row would leave items the sender has already taken back.
async fn clear_mail_items(db: &DatabaseConnection, message_id: i32) -> Result<(), DbErr> {
    let attached = [
        items::Column::Loc.eq("MAIL"),
        items::Column::LocData.eq(message_id),
    ];
    delete::<items::Entity>(db, attached).await
}

async fn store_mail_items(
    db: &DatabaseConnection,
    message_id: i32,
    owner_id: i32,
    items: Vec<ItemRow>,
) {
    warn_err(clear_mail_items(db, message_id).await);
    super::store_items_at(db, owner_id, ("MAIL", message_id), &items).await;
}

async fn load_custom_mail(db: &DatabaseConnection, event_tx: &EventTx) {
    let rows = custom_mail::Entity::find().all(db).await;
    let _ = event_tx.send(DbEvent::CustomMailLoaded {
        rows: rows.unwrap_or_default(),
    });
}

async fn load_birthdays(db: &DatabaseConnection, event_tx: &EventTx, days: Vec<BirthdayDay>) {
    // Java `TaskBirthday.QUERY`: `createDate LIKE '%-MM-DD'`, one
    // query per day it is catching up on.
    let mut rows = Vec::new();
    for day in days {
        let matches = characters::Entity::find()
            .filter(characters::Column::CreateDate.like(format!("%-{}", day.month_day)))
            .all(db)
            .await
            .unwrap_or_default();
        for c in matches {
            rows.push(BirthdayMatch {
                char_id: c.char_id,
                name: c.char_name,
                create_date: c.create_date,
                year: day.year,
            });
        }
    }
    let _ = event_tx.send(DbEvent::BirthdaysLoaded { rows });
}

async fn store_bot_reports(db: &DatabaseConnection, rows: Vec<(i32, i32, i64)>) {
    // Java clears first and re-inserts the whole table.
    warn_err(delete::<bot_reported_char_data::Entity>(db, []).await);
    for (bot_id, reporter_id, report_date) in rows {
        let row = bot_reported_char_data::Model {
            bot_id,
            reporter_id,
            report_date,
        };
        warn_err(insert(db, row).await);
    }
}

/// `SELECT p.name FROM pets p JOIN items i ON p.item_obj_id = i.object_id
/// WHERE p.name=? AND i.item_id=?`. Java's `pets` table is
/// `utf8_unicode_ci`, so the name match ignores case: `lower()` on both
/// sides, as the character-name check does.
async fn check_pet_name(
    db: &DatabaseConnection,
    event_tx: &EventTx,
    client_id: u32,
    name: String,
    pet_item_id: i32,
) {
    let collars: Vec<i32> = pets::Entity::find()
        .filter(Expr::expr(Func::lower(Expr::col(pets::Column::Name))).eq(name.to_lowercase()))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|p| p.item_obj_id)
        .collect();
    let exists = !collars.is_empty()
        && items::Entity::find()
            .filter(items::Column::ObjectId.is_in(collars))
            .filter(items::Column::ItemId.eq(pet_item_id))
            .one(db)
            .await
            .ok()
            .flatten()
            .is_some();
    let _ = event_tx.send(DbEvent::PetNameChecked {
        client_id,
        name,
        exists,
    });
}

async fn load_char_detail(
    db: &DatabaseConnection,
    event_tx: &EventTx,
    client_id: u32,
    name: String,
    char_id: i32,
) {
    let detail = characters::Entity::find_by_id(char_id)
        .one(db)
        .await
        .ok()
        .flatten()
        .map(|row| crate::CharDetailRow {
            char_id,
            level: row.level.unwrap_or(0),
            class_id: row.classid.unwrap_or(0),
            clan_id: row.clanid.unwrap_or(0),
            create_date: row.create_date,
            last_access: row.last_access,
        });
    let _ = event_tx.send(DbEvent::CharDetailLoaded {
        client_id,
        name,
        detail,
    });
}

async fn insert_party_matching_history(db: &DatabaseConnection, title: String, leader: String) {
    use entities::sea_orm::{QueryOrder, QuerySelect};
    use party_matching_history::{ActiveModel, Column, Entity};
    let row = ActiveModel {
        id: NotSet,
        title: Set(Some(title)),
        leader: Set(Some(leader)),
    };
    warn_err(insert(db, row).await);
    // Keep the newest rows only: everything below the oldest one kept goes.
    let keep = data::model::matching_room::HISTORY_SIZE as u64;
    if let Ok(Some(oldest_kept)) = Entity::find()
        .order_by_desc(Column::Id)
        .offset(keep - 1)
        .one(db)
        .await
    {
        warn_err(delete::<Entity>(db, [Column::Id.lt(oldest_kept.id)]).await);
    }
}
