//! `custom_mail` is inbound only: an outside tool writes rows, and the server
//! delivers and deletes them. A row waits until its recipient is online.

use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::mail::{MailType, Message};
use db::{CustomMailRow, DbCommand};

use crate::game_loop::helpers::{client_for_player, send_to_player};

/// `DatabaseQueryDelay` is in seconds.
pub(crate) fn poll_period_ticks(world: &World) -> u64 {
    world.cfg.custom_mail.query_delay_secs.max(1).to_u64() * 10
}

pub(crate) fn poll(world: &mut World) {
    if !world.cfg.custom_mail.enabled {
        return;
    }
    let _ = world.db.send(DbCommand::LoadCustomMail);
}

pub(crate) fn apply_loaded(world: &mut World, rows: Vec<CustomMailRow>) {
    for row in rows {
        // An offline recipient's row stays for a later pass; an unattended shop
        // counts as online.
        if client_for_player(world, row.receiver).is_none()
            && !crate::game_loop::commerce::offline_trade::is_offline_trader(world, row.receiver)
        {
            continue;
        }
        deliver(world, &row);
        let _ = world.db.send(DbCommand::DeleteCustomMail {
            date: row.date.clone(),
            receiver: row.receiver,
        });
        tracing::info!("CustomMail: message sent to character {}.", row.receiver);
    }
}

fn deliver(world: &mut World, row: &CustomMailRow) {
    let items = parse_item_list(&row.items);
    let Some(message_id) = world.alloc_object_id() else {
        return;
    };
    // Tests the raw text: a row whose items do not parse is still a gift.
    let mail_type = if row.items.is_empty() {
        MailType::Regular
    } else {
        MailType::PrimeShopGift
    };
    let mut msg = Message::new_system_mail(
        message_id,
        row.receiver,
        row.subject.clone(),
        row.message.clone(),
        mail_type,
        commons::util::now_millis(),
    );
    msg.has_attachments = !items.is_empty();
    world.mail.insert(msg);
    'items: for &(item_id, count, enchant) in &items {
        let Some((stackable, mana)) = world
            .data
            .item_data
            .get(item_id)
            .map(|t| (t.is_stackable, t.duration))
        else {
            continue;
        };
        let instances = if stackable || !world.cfg.general.multiple_item_drop {
            1
        } else {
            count.max(0)
        };
        let per_instance = if stackable { count } else { 1 };
        for _ in 0..instances {
            let Some(object_id) = world.alloc_object_id() else {
                break 'items;
            };
            let catalog = &world.data.item_data;
            world
                .mail
                .attachments
                .entry(message_id)
                .or_default()
                .insert_instance(catalog, object_id, item_id, per_instance, enchant, mana);
        }
    }
    crate::game_loop::mail::persist_message(world, message_id);
    if !items.is_empty() {
        crate::game_loop::mail::persist_attachments(world, message_id);
    }
    send_to_player(
        world,
        row.receiver,
        network::server_packets::ex_notice_post_arrived(true),
    );
    crate::game_loop::mail::send_unread_count(world, row.receiver);
}

/// `itemId count enchant;itemId count;itemId;...`: a bare id means one, enchant
/// defaults to 0, and unparseable entries are skipped.
fn parse_item_list(raw: &str) -> Vec<(i32, i64, i32)> {
    let mut out = Vec::new();
    for entry in raw.split(';') {
        let entry = entry.trim();
        if entry.is_empty() {
            continue;
        }
        if entry.contains(' ') {
            let parts: Vec<&str> = entry.split_whitespace().collect();
            let (Some(Ok(id)), Some(Ok(count))) = (
                parts.first().map(|p| p.parse::<i32>()),
                parts.get(1).map(|p| p.parse::<i64>()),
            ) else {
                continue;
            };
            let enchant = parts.get(2).and_then(|p| p.parse().ok()).unwrap_or(0);
            out.push((id, count, enchant));
        } else if let Ok(id) = entry.parse::<i32>() {
            out.push((id, 1, 0));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::parse_item_list;

    #[test]
    fn the_item_list_parses_each_shape() {
        assert_eq!(
            parse_item_list("57 1000;5592 3 0;1540"),
            vec![(57, 1000, 0), (5592, 3, 0), (1540, 1, 0)],
            "id+count, id+count+enchant, and a bare id"
        );
        assert_eq!(
            parse_item_list("6364 1 6"),
            vec![(6364, 1, 6)],
            "the third field is the enchant"
        );
        commons::assert_empty!(parse_item_list(""));
        assert_eq!(
            parse_item_list("junk;57 abc;;57 5"),
            vec![(57, 5, 0)],
            "unparseable entries are skipped, not fatal"
        );
    }
}
