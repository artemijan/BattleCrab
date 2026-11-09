//! Friends, block lists, mail, and the moderation rows (punishments, bot
//! reports, petition feedback).

use super::super::BLOCK_RELATION;
use super::super::BirthdayDay;
use super::super::BirthdayMatch;
use super::super::CustomMailRow;
use super::super::DbEvent;
use super::super::EventTx;
use super::super::ItemRow;
use super::super::MailRow;
use super::super::item_row_model;
use super::super::warn_err;
use super::clear_mail_items;
use models::entity;
use models::sea_orm::ActiveValue::NotSet;
use models::sea_orm::ActiveValue::Set;
use models::sea_orm::Condition;
use models::sea_orm::DatabaseConnection;
use models::sea_orm::sea_query::OnConflict;
use models::sea_orm::{ColumnTrait, EntityTrait, QueryFilter};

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

/// `ExRequestUserWatcherAdd`'s row.
pub(super) async fn insert_surveillance(db: &DatabaseConnection, char_id: i32, target_id: i32) {
    warn_err(
        entity::character_surveillances::Entity::insert(
            entity::character_surveillances::ActiveModel {
                char_id: Set(char_id),
                target_id: Set(target_id),
            },
        )
        .exec_without_returning(db)
        .await,
    );
}

/// `ExRequestUserWatcherDelete`'s `DELETE … WHERE (charId=? AND targetId=?)`.
pub(super) async fn delete_surveillance(db: &DatabaseConnection, char_id: i32, target_id: i32) {
    warn_err(
        entity::character_surveillances::Entity::delete_many()
            .filter(entity::character_surveillances::Column::CharId.eq(char_id))
            .filter(entity::character_surveillances::Column::TargetId.eq(target_id))
            .exec(db)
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
            entity::items::Entity::insert(item_row_model(owner_id, it, Some(("MAIL", message_id))))
                .exec(db)
                .await,
        );
    }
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

pub(super) async fn delete_punishment(db: &DatabaseConnection, id: i32) {
    warn_err(entity::punishments::Entity::delete_by_id(id).exec(db).await);
}

pub(super) async fn ban_ip(db: &DatabaseConnection, ip: &str, expires_at: i64, reason: &str) {
    let now = commons::util::now_millis();
    warn_err(
        models::repo::ip_bans::ban_at_least(db, ip, expires_at, reason, "game_server", now)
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

/// `new Couple(player1, player2)`'s insert: not married, both dates now.
/// MySQL's `setBoolean` writes the flag as `"0"`/`"1"`.
pub(super) async fn insert_couple(db: &DatabaseConnection, couple: crate::model::wedding::Couple) {
    warn_err(
        entity::mods_wedding::Entity::insert(entity::mods_wedding::ActiveModel {
            id: Set(couple.id),
            player1_id: Set(couple.player1_id),
            player2_id: Set(couple.player2_id),
            married: Set(Some(if couple.married { "1" } else { "0" }.to_string())),
            affiance_date: Set(Some(couple.affianced_date)),
            wedding_date: Set(Some(couple.wedding_date)),
        })
        .exec_without_returning(db)
        .await,
    );
}

/// `Couple.marry`: `married = true` (stored `"1"`) and the wedding date.
pub(super) async fn marry_couple(db: &DatabaseConnection, id: i32, wedding_date: i64) {
    warn_err(
        entity::mods_wedding::Entity::update_many()
            .col_expr(
                entity::mods_wedding::Column::Married,
                models::sea_orm::sea_query::Expr::value("1"),
            )
            .col_expr(
                entity::mods_wedding::Column::WeddingDate,
                models::sea_orm::sea_query::Expr::value(wedding_date),
            )
            .filter(entity::mods_wedding::Column::Id.eq(id))
            .exec(db)
            .await,
    );
}

/// `Couple.divorce`: the row deleted.
pub(super) async fn delete_couple(db: &DatabaseConnection, id: i32) {
    warn_err(
        entity::mods_wedding::Entity::delete_by_id(id)
            .exec(db)
            .await,
    );
}

/// `ContactList.add`: `REPLACE INTO character_contacts` — the row has no
/// other column, so an existing one is kept as is.
pub(super) async fn add_contact(db: &DatabaseConnection, char_id: i32, contact_id: i32) {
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

/// `ContactList.remove`.
pub(super) async fn remove_contact(db: &DatabaseConnection, char_id: i32, contact_id: i32) {
    warn_err(
        entity::character_contacts::Entity::delete_many()
            .filter(entity::character_contacts::Column::CharId.eq(char_id))
            .filter(entity::character_contacts::Column::ContactId.eq(contact_id))
            .exec(db)
            .await,
    );
}

/// `ExFriendDetailInfo`'s `CharInfoTable` reads (`getLevelById`,
/// `getClassIdById`, `getClanIdById`, `getCharacterCreationDate`, and for
/// `ExBlockDetailInfo` `getLastAccessDelay`) and `getFriendMemo`'s
/// `SELECT memo FROM character_friends`.
pub(super) async fn load_friend_detail(
    db: &DatabaseConnection,
    event_tx: &EventTx,
    (client_id, owner_id, friend_id): (u32, i32, i32),
    name: String,
    block: bool,
) {
    let row = entity::characters::Entity::find_by_id(friend_id)
        .one(db)
        .await
        .ok()
        .flatten()
        .map(|c| crate::db::FriendDetailRow {
            level: c.level.unwrap_or(0),
            class_id: c.classid.unwrap_or(0),
            clan_id: c.clanid.unwrap_or(0),
            create_date: c.create_date,
            last_access: c.last_access,
        });
    let memo = entity::character_friends::Entity::find()
        .filter(entity::character_friends::Column::CharId.eq(owner_id))
        .filter(entity::character_friends::Column::FriendId.eq(friend_id))
        .one(db)
        .await
        .ok()
        .flatten()
        .map(|f| f.memo);
    let _ = event_tx.send(DbEvent::FriendDetailLoaded {
        client_id,
        friend_id,
        name,
        row,
        memo,
        block,
    });
}

/// `Player.updateFriendMemo`'s write: the memo as sent (the cache gets the
/// cleaned one).
pub(super) async fn update_friend_memo(
    db: &DatabaseConnection,
    owner_id: i32,
    friend_id: i32,
    memo: String,
) {
    warn_err(
        entity::character_friends::Entity::update_many()
            .col_expr(entity::character_friends::Column::Memo, Some(memo).into())
            .filter(entity::character_friends::Column::CharId.eq(owner_id))
            .filter(entity::character_friends::Column::FriendId.eq(friend_id))
            .exec(db)
            .await,
    );
}

/// `Player.updatePremiumItem`: `UPDATE character_premium_items SET itemCount`.
pub(super) async fn update_premium_item(
    db: &DatabaseConnection,
    char_id: i32,
    item_num: i32,
    count: i64,
) {
    warn_err(
        entity::character_premium_items::Entity::update_many()
            .col_expr(
                entity::character_premium_items::Column::ItemCount,
                count.into(),
            )
            .filter(entity::character_premium_items::Column::CharId.eq(char_id))
            .filter(entity::character_premium_items::Column::ItemNum.eq(item_num))
            .exec(db)
            .await,
    );
}

/// `Player.deletePremiumItem`.
pub(super) async fn delete_premium_item(db: &DatabaseConnection, char_id: i32, item_num: i32) {
    warn_err(
        entity::character_premium_items::Entity::delete_many()
            .filter(entity::character_premium_items::Column::CharId.eq(char_id))
            .filter(entity::character_premium_items::Column::ItemNum.eq(item_num))
            .exec(db)
            .await,
    );
}

/// `PartyMatchingHistoryTable.storeMe`: the table emptied, then each entry
/// inserted in the history's order.
pub(super) async fn store_party_matching_history(
    db: &DatabaseConnection,
    rows: Vec<(String, String)>,
) {
    use entity::party_matching_history::{ActiveModel, Entity};
    warn_err(Entity::delete_many().exec(db).await);
    for (title, leader) in rows {
        warn_err(
            Entity::insert(ActiveModel {
                title: Set(Some(title)),
                leader: Set(Some(leader)),
                ..Default::default()
            })
            .exec(db)
            .await,
        );
    }
}
