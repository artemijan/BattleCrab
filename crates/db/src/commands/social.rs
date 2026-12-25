//! Friends, block lists, mail, and the moderation rows (punishments, bot
//! reports, petition feedback).

use super::super::BLOCK_RELATION;
use super::super::BirthdayDay;
use super::super::BirthdayMatch;
use super::super::CustomMailRow;
use super::super::DbCommand;
use super::super::DbEvent;
use super::super::EventTx;
use super::super::MailRow;
use super::super::item_row_model;
use super::super::item_row_upsert;
use super::super::warn_err;
use super::clear_mail_items;
use data::model::char_data::ItemRow;
use entities::entity;
use entities::sea_orm::ActiveValue::NotSet;
use entities::sea_orm::ActiveValue::Set;
use entities::sea_orm::Condition;
use entities::sea_orm::DatabaseConnection;
use entities::sea_orm::sea_query::OnConflict;
use entities::sea_orm::sea_query::{Expr, ExprTrait, Func};
use entities::sea_orm::{ColumnTrait, EntityTrait, QueryFilter};

/// Run one of this module's `DbCommand`s; [`super::handle`] routes only
/// those here.
pub(super) async fn handle(db: &DatabaseConnection, event_tx: &EventTx, cmd: DbCommand) {
    match cmd {
        DbCommand::InsertFriendPair { a, b } => insert_friend_pair(db, a, b).await,
        DbCommand::InsertBlock { owner, target } => insert_block(db, owner, target).await,
        DbCommand::DeleteBlock { owner, target } => delete_block(db, owner, target).await,
        DbCommand::InsertMentee { char_id, mentor_id } => {
            insert_mentee(db, char_id, mentor_id).await
        }
        DbCommand::DeleteMentee { mentor_id, char_id } => {
            delete_mentee(db, mentor_id, char_id).await
        }
        DbCommand::DeleteFriendPair { a, b } => delete_friend_pair(db, a, b).await,
        DbCommand::UpdateFriendMemo {
            char_id,
            friend_id,
            memo,
        } => update_friend_memo(db, char_id, friend_id, memo).await,
        DbCommand::UpdatePremiumItem {
            char_id,
            item_num,
            count,
        } => update_premium_item(db, char_id, item_num, count).await,
        DbCommand::DeletePremiumItem { char_id, item_num } => {
            delete_premium_item(db, char_id, item_num).await
        }
        DbCommand::InsertPartyMatchingHistory { title, leader } => {
            insert_party_matching_history(db, title, leader).await
        }
        DbCommand::StoreContact {
            char_id,
            contact_id,
        } => store_contact(db, char_id, contact_id).await,
        DbCommand::DeleteContact {
            char_id,
            contact_id,
        } => delete_contact(db, char_id, contact_id).await,
        DbCommand::CheckPetName {
            client_id,
            name,
            pet_item_id,
        } => check_pet_name(db, event_tx, client_id, name, pet_item_id).await,
        DbCommand::LoadCharDetail {
            client_id,
            name,
            char_id,
        } => load_char_detail(db, event_tx, client_id, name, char_id).await,
        DbCommand::StoreMail { message } => store_mail(db, message).await,
        DbCommand::UpdateMailFlags {
            message_id,
            unread,
            has_attachments,
            deleted_by_sender,
            deleted_by_receiver,
        } => {
            update_mail_flags(
                db,
                message_id,
                unread,
                has_attachments,
                deleted_by_sender,
                deleted_by_receiver,
            )
            .await
        }
        DbCommand::DeleteMail { message_id } => delete_mail(db, message_id).await,
        DbCommand::StoreMailItems {
            message_id,
            owner_id,
            items,
        } => store_mail_items(db, message_id, owner_id, items).await,
        DbCommand::LoadCustomMail => load_custom_mail(db, event_tx).await,
        DbCommand::LoadBirthdays { days } => load_birthdays(db, event_tx, days).await,
        DbCommand::DeleteCustomMail { date, receiver } => {
            delete_custom_mail(db, date, receiver).await
        }
        DbCommand::StoreBotReports { rows } => store_bot_reports(db, rows).await,
        DbCommand::StorePunishment {
            id,
            key,
            affect,
            ptype,
            expiration,
            reason,
            punished_by,
        } => store_punishment(db, id, key, affect, ptype, expiration, reason, punished_by).await,
        DbCommand::ExpirePunishment { id, at } => expire_punishment(db, id, at).await,
        DbCommand::BanIp {
            ip,
            expires_at,
            reason,
        } => ban_ip(db, &ip, expires_at, &reason).await,
        DbCommand::StorePetitionFeedback {
            char_name,
            gm_name,
            rate,
            message,
            date,
        } => store_petition_feedback(db, char_name, gm_name, rate, message, date).await,
        _ => unreachable!("`db::commands::handle` routed a non-social command here"),
    }
}

pub(super) async fn insert_friend_pair(db: &DatabaseConnection, a: i32, b: i32) {
    // Both directions in one statement, as Java's two-row INSERT does.
    warn_err(
        entity::character_friends::Entity::insert_many([
            entity::character_friends::ActiveModel {
                char_id: Set(a),
                friend_id: Set(b),
                relation: Set(0),
                memo: NotSet,
            },
            entity::character_friends::ActiveModel {
                char_id: Set(b),
                friend_id: Set(a),
                relation: Set(0),
                memo: NotSet,
            },
        ])
        .on_conflict(
            OnConflict::columns([
                entity::character_friends::Column::CharId,
                entity::character_friends::Column::FriendId,
            ])
            .do_nothing()
            .to_owned(),
        )
        .exec_without_returning(db)
        .await,
    );
}

pub(super) async fn insert_block(db: &DatabaseConnection, owner: i32, target: i32) {
    // Java `BlockList.updateInDB(add)` — one row, one direction,
    // `relation = 1`. Unlike a friendship, blocking is not mutual.
    warn_err(
        entity::character_friends::Entity::insert(entity::character_friends::ActiveModel {
            char_id: Set(owner),
            friend_id: Set(target),
            relation: Set(BLOCK_RELATION),
            memo: NotSet,
        })
        .on_conflict(
            OnConflict::columns([
                entity::character_friends::Column::CharId,
                entity::character_friends::Column::FriendId,
            ])
            .do_nothing()
            .to_owned(),
        )
        .exec_without_returning(db)
        .await,
    );
}

pub(super) async fn delete_block(db: &DatabaseConnection, owner: i32, target: i32) {
    warn_err(
        entity::character_friends::Entity::delete_many()
            .filter(entity::character_friends::Column::CharId.eq(owner))
            .filter(entity::character_friends::Column::FriendId.eq(target))
            .filter(entity::character_friends::Column::Relation.eq(BLOCK_RELATION))
            .exec(db)
            .await,
    );
}

pub(super) async fn insert_mentee(db: &DatabaseConnection, char_id: i32, mentor_id: i32) {
    warn_err(
        entity::character_mentees::Entity::insert(entity::character_mentees::ActiveModel {
            char_id: Set(char_id),
            mentor_id: Set(mentor_id),
        })
        .on_conflict(
            OnConflict::columns([
                entity::character_mentees::Column::CharId,
                entity::character_mentees::Column::MentorId,
            ])
            .do_nothing()
            .to_owned(),
        )
        .exec_without_returning(db)
        .await,
    );
}

pub(super) async fn delete_mentee(db: &DatabaseConnection, mentor_id: i32, char_id: i32) {
    warn_err(
        entity::character_mentees::Entity::delete_many()
            .filter(entity::character_mentees::Column::MentorId.eq(mentor_id))
            .filter(entity::character_mentees::Column::CharId.eq(char_id))
            .exec(db)
            .await,
    );
}

/// NOTE: this one is deliberately **not** filtered by `relation`,
/// matching Java's `RequestFriendDel`
/// (`DELETE ... WHERE (charId=? AND friendId=?) OR (...)`). So
/// removing a friendship also clears a block row for the same pair
/// in either direction — a real upstream quirk, reachable when one
/// side blocks and the other later befriends and unfriends. Ported
/// as behaviour rather than intent; the block commands above are
/// relation-scoped precisely so they cannot do the reverse.
pub(super) async fn delete_friend_pair(db: &DatabaseConnection, a: i32, b: i32) {
    warn_err(
        entity::character_friends::Entity::delete_many()
            .filter(
                Condition::any()
                    .add(
                        Condition::all()
                            .add(entity::character_friends::Column::CharId.eq(a))
                            .add(entity::character_friends::Column::FriendId.eq(b)),
                    )
                    .add(
                        Condition::all()
                            .add(entity::character_friends::Column::CharId.eq(b))
                            .add(entity::character_friends::Column::FriendId.eq(a)),
                    ),
            )
            .exec(db)
            .await,
    );
}

pub(super) async fn store_mail(db: &DatabaseConnection, message: MailRow) {
    // The boolean-ish columns are enum('true','false') text.
    let b = |v: bool| if v { "true" } else { "false" }.to_string();
    warn_err(
        entity::messages::Entity::insert(entity::messages::ActiveModel {
            message_id: Set(message.message_id),
            sender_id: Set(message.sender_id),
            receiver_id: Set(message.receiver_id),
            subject: Set(Some(message.subject.clone())),
            content: Set(Some(message.content.clone())),
            expiration: Set(message.expiration),
            req_adena: Set(message.req_adena),
            has_attachments: Set(b(message.has_attachments)),
            is_unread: Set(b(message.unread)),
            is_deleted_by_sender: Set(b(message.deleted_by_sender)),
            is_deleted_by_receiver: Set(b(message.deleted_by_receiver)),
            send_by_system: Set(message.send_by_system),
            is_returned: Set(b(message.returned)),
            item_id: Set(message.item_id),
            enchant_lvl: Set(message.enchant_lvl),
            elementals: Set(Some(
                message
                    .elementals
                    .iter()
                    .map(i32::to_string)
                    .collect::<Vec<_>>()
                    .join(";"),
            )),
            ..Default::default()
        })
        .on_conflict(
            OnConflict::column(entity::messages::Column::MessageId)
                .update_columns([
                    entity::messages::Column::SenderId,
                    entity::messages::Column::ReceiverId,
                    entity::messages::Column::Subject,
                    entity::messages::Column::Content,
                    entity::messages::Column::Expiration,
                    entity::messages::Column::ReqAdena,
                    entity::messages::Column::HasAttachments,
                    entity::messages::Column::IsUnread,
                    entity::messages::Column::IsDeletedBySender,
                    entity::messages::Column::IsDeletedByReceiver,
                    entity::messages::Column::SendBySystem,
                    entity::messages::Column::IsReturned,
                    entity::messages::Column::ItemId,
                    entity::messages::Column::EnchantLvl,
                    entity::messages::Column::Elementals,
                ])
                .to_owned(),
        )
        .exec(db)
        .await,
    );
}

pub(super) async fn update_mail_flags(
    db: &DatabaseConnection,
    message_id: i32,
    unread: bool,
    has_attachments: bool,
    deleted_by_sender: bool,
    deleted_by_receiver: bool,
) {
    let b = |v: bool| if v { "true" } else { "false" };
    warn_err(
        entity::messages::Entity::update_many()
            .col_expr(entity::messages::Column::IsUnread, b(unread).into())
            .col_expr(
                entity::messages::Column::HasAttachments,
                b(has_attachments).into(),
            )
            .col_expr(
                entity::messages::Column::IsDeletedBySender,
                b(deleted_by_sender).into(),
            )
            .col_expr(
                entity::messages::Column::IsDeletedByReceiver,
                b(deleted_by_receiver).into(),
            )
            .filter(entity::messages::Column::MessageId.eq(message_id))
            .exec(db)
            .await,
    );
}

pub(super) async fn delete_mail(db: &DatabaseConnection, message_id: i32) {
    warn_err(
        entity::messages::Entity::delete_by_id(message_id)
            .exec(db)
            .await,
    );
    clear_mail_items(db, message_id).await;
}

pub(super) async fn store_mail_items(
    db: &DatabaseConnection,
    message_id: i32,
    owner_id: i32,
    items: Vec<ItemRow>,
) {
    clear_mail_items(db, message_id).await;
    for it in &items {
        warn_err(
            // An attachment that kept its object id may still have its
            // sender's `INVENTORY` row: overwrite it.
            entity::items::Entity::insert(item_row_model(owner_id, it, Some(("MAIL", message_id))))
                .on_conflict(item_row_upsert())
                .exec(db)
                .await,
        );
    }
    warn_err(crate::queries::store_item_extras(db, &items).await);
}

pub(super) async fn load_custom_mail(db: &DatabaseConnection, event_tx: &EventTx) {
    let rows = entity::custom_mail::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| CustomMailRow {
            date: r.date,
            receiver: r.receiver,
            subject: r.subject,
            message: r.message,
            items: r.items,
        })
        .collect();
    let _ = event_tx.send(DbEvent::CustomMailLoaded { rows });
}

pub(super) async fn load_birthdays(
    db: &DatabaseConnection,
    event_tx: &EventTx,
    days: Vec<BirthdayDay>,
) {
    // Java `TaskBirthday.QUERY`: `createDate LIKE '%-MM-DD'`, one
    // query per day it is catching up on.
    let mut rows = Vec::new();
    for day in days {
        let matches = entity::characters::Entity::find()
            .filter(entity::characters::Column::CreateDate.like(format!("%-{}", day.month_day)))
            .all(db)
            .await
            .unwrap_or_default();
        rows.extend(matches.into_iter().map(|c| BirthdayMatch {
            char_id: c.char_id,
            name: c.char_name,
            create_date: c.create_date,
            year: day.year,
        }));
    }
    let _ = event_tx.send(DbEvent::BirthdaysLoaded { rows });
}

pub(super) async fn delete_custom_mail(db: &DatabaseConnection, date: String, receiver: i32) {
    warn_err(
        entity::custom_mail::Entity::delete_many()
            .filter(entity::custom_mail::Column::Date.eq(date))
            .filter(entity::custom_mail::Column::Receiver.eq(receiver))
            .exec(db)
            .await,
    );
}

pub(super) async fn store_bot_reports(db: &DatabaseConnection, rows: Vec<(i32, i32, i64)>) {
    // Java clears first and re-inserts the whole table.
    warn_err(
        entity::bot_reported_char_data::Entity::delete_many()
            .exec(db)
            .await,
    );
    for (bot_id, reporter_id, report_date) in rows {
        warn_err(
            entity::bot_reported_char_data::Entity::insert(
                entity::bot_reported_char_data::ActiveModel {
                    bot_id: Set(bot_id),
                    reporter_id: Set(reporter_id),
                    report_date: Set(report_date),
                },
            )
            .exec(db)
            .await,
        );
    }
}

pub(super) async fn store_punishment(
    db: &DatabaseConnection,
    id: i32,
    key: String,
    affect: String,
    ptype: String,
    expiration: i64,
    reason: String,
    punished_by: String,
) {
    warn_err(
        entity::punishments::Entity::insert(entity::punishments::ActiveModel {
            id: Set(id),
            key: Set(key),
            affect: Set(affect),
            r#type: Set(ptype),
            expiration: Set(expiration),
            reason: Set(reason),
            punished_by: Set(punished_by),
        })
        .on_conflict(
            OnConflict::column(entity::punishments::Column::Id)
                .update_columns([
                    entity::punishments::Column::Key,
                    entity::punishments::Column::Affect,
                    entity::punishments::Column::Type,
                    entity::punishments::Column::Expiration,
                    entity::punishments::Column::Reason,
                    entity::punishments::Column::PunishedBy,
                ])
                .to_owned(),
        )
        .exec(db)
        .await,
    );
}

pub(super) async fn expire_punishment(db: &DatabaseConnection, id: i32, at: i64) {
    warn_err(
        entity::punishments::Entity::update_many()
            .col_expr(entity::punishments::Column::Expiration, Expr::value(at))
            .filter(entity::punishments::Column::Id.eq(id))
            .exec(db)
            .await,
    );
}

pub(super) async fn ban_ip(db: &DatabaseConnection, ip: &str, expires_at: i64, reason: &str) {
    let now = commons::util::now_millis();
    warn_err(
        entities::repo::ip_bans::ban_at_least(db, ip, expires_at, reason, "game_server", now)
            .await
            .map(|_| ()),
    );
}

pub(super) async fn store_petition_feedback(
    db: &DatabaseConnection,
    char_name: String,
    gm_name: String,
    rate: i32,
    message: String,
    date: i64,
) {
    warn_err(
        entity::petition_feedback::Entity::insert(entity::petition_feedback::ActiveModel {
            char_name: Set(char_name),
            gm_name: Set(gm_name),
            rate: Set(rate),
            message: Set(message),
            date: Set(date),
        })
        .exec(db)
        .await,
    );
}

pub(super) async fn update_friend_memo(
    db: &DatabaseConnection,
    char_id: i32,
    friend_id: i32,
    memo: String,
) {
    use entities::sea_orm::sea_query::Expr;
    warn_err(
        entity::character_friends::Entity::update_many()
            .col_expr(entity::character_friends::Column::Memo, Expr::value(memo))
            .filter(entity::character_friends::Column::CharId.eq(char_id))
            .filter(entity::character_friends::Column::FriendId.eq(friend_id))
            .exec(db)
            .await,
    );
}

pub(super) async fn update_premium_item(
    db: &DatabaseConnection,
    char_id: i32,
    item_num: i32,
    count: i64,
) {
    use entities::sea_orm::sea_query::Expr;
    warn_err(
        entity::character_premium_items::Entity::update_many()
            .col_expr(
                entity::character_premium_items::Column::ItemCount,
                Expr::value(count),
            )
            .filter(entity::character_premium_items::Column::CharId.eq(char_id))
            .filter(entity::character_premium_items::Column::ItemNum.eq(item_num))
            .exec(db)
            .await,
    );
}

pub(super) async fn delete_premium_item(db: &DatabaseConnection, char_id: i32, item_num: i32) {
    warn_err(
        entity::character_premium_items::Entity::delete_many()
            .filter(entity::character_premium_items::Column::CharId.eq(char_id))
            .filter(entity::character_premium_items::Column::ItemNum.eq(item_num))
            .exec(db)
            .await,
    );
}

pub(super) async fn store_contact(db: &DatabaseConnection, char_id: i32, contact_id: i32) {
    warn_err(
        entity::character_contacts::Entity::insert(entity::character_contacts::ActiveModel {
            char_id: Set(char_id),
            contact_id: Set(contact_id),
        })
        .on_conflict(
            OnConflict::columns([
                entity::character_contacts::Column::CharId,
                entity::character_contacts::Column::ContactId,
            ])
            .do_nothing()
            .to_owned(),
        )
        .exec_without_returning(db)
        .await,
    );
}

pub(super) async fn delete_contact(db: &DatabaseConnection, char_id: i32, contact_id: i32) {
    warn_err(
        entity::character_contacts::Entity::delete_many()
            .filter(entity::character_contacts::Column::CharId.eq(char_id))
            .filter(entity::character_contacts::Column::ContactId.eq(contact_id))
            .exec(db)
            .await,
    );
}

/// `SELECT p.name FROM pets p JOIN items i ON p.item_obj_id = i.object_id
/// WHERE p.name=? AND i.item_id=?`. Java's `pets` table is
/// `utf8_unicode_ci`, so the name match ignores case: `lower()` on both
/// sides, as the character-name check does.
pub(super) async fn check_pet_name(
    db: &DatabaseConnection,
    event_tx: &EventTx,
    client_id: u32,
    name: String,
    pet_item_id: i32,
) {
    let collars: Vec<i32> = entity::pets::Entity::find()
        .filter(
            Expr::expr(Func::lower(Expr::col(entity::pets::Column::Name))).eq(name.to_lowercase()),
        )
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|p| p.item_obj_id)
        .collect();
    let exists = !collars.is_empty()
        && entity::items::Entity::find()
            .filter(entity::items::Column::ObjectId.is_in(collars))
            .filter(entity::items::Column::ItemId.eq(pet_item_id))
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

pub(super) async fn load_char_detail(
    db: &DatabaseConnection,
    event_tx: &EventTx,
    client_id: u32,
    name: String,
    char_id: i32,
) {
    let detail = entity::characters::Entity::find_by_id(char_id)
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

pub(super) async fn insert_party_matching_history(
    db: &DatabaseConnection,
    title: String,
    leader: String,
) {
    use entities::sea_orm::{QueryOrder, QuerySelect};
    use entity::party_matching_history::{ActiveModel, Column, Entity};
    warn_err(
        Entity::insert(ActiveModel {
            id: NotSet,
            title: Set(Some(title)),
            leader: Set(Some(leader)),
        })
        .exec(db)
        .await,
    );
    // Keep the newest rows only: everything below the oldest one kept goes.
    let keep = data::model::matching_room::HISTORY_SIZE as u64;
    if let Ok(Some(oldest_kept)) = Entity::find()
        .order_by_desc(Column::Id)
        .offset(keep - 1)
        .one(db)
        .await
    {
        warn_err(
            Entity::delete_many()
                .filter(Column::Id.lt(oldest_kept.id))
                .exec(db)
                .await,
        );
    }
}
