//! Port of `BlackCouponManager` and the `events/BlackCoupon` script that
//! configures it: every item a failed enchant destroys is recorded, and
//! during the event a Black Coupon buys one back at its old enchant level.
//!
//! The record is kept whatever the dates: it goes to `black_coupon` in the
//! 30-minute save and at shutdown. The restore window, its list and the
//! login/logout bookkeeping only work in period.
//!
//! Java quirks kept:
//! - The event flag is taken once at boot; an event that starts or ends
//!   while the server runs keeps the boot answer for the list, and the
//!   login hooks follow the live dates.
//! - Out of period no coupon item is configured, so a restore request
//!   throws and answers nothing.
//! - Without the exchange list (`parseExchangeItemsBelow="false"`) the
//!   category comes from the template, where jewels are armor, so the
//!   accessory category never fills; and the login load throws at the first
//!   row, keeping only what it read before.
//! - The restored item comes in the coupon's count, not one.
//! - A restore asking an enchant level the player has no record at answers
//!   nothing, not a failure.
//! - The list's index byte is the last index of an equal record, so two
//!   records of the same item, level and time share one.
//! - The category byte the list sends is the enum's ordinal (0 to 3), the
//!   request's is its id (5 to 8).
//!
//! Not kept:
//! - The configured multisell and date range: their only readers are an
//!   unregistered client packet and an uncalled check.

use std::collections::HashMap;

use quick_xml::events::Event;

use crate::data::item_data::kinds::ItemKind;
use crate::data::xml;
use crate::db::{BlackCouponRow, DbCommand};
use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::network::server_packets as sp;
use crate::world::World;

const SCRIPT: &str = "BlackCoupon";
const DETAILS_FILE: &str = "data/scripts/events/BlackCoupon/eventDetails.xml";

/// `BlackCouponRestoreCategory`, in ordinal order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    Weapon,
    Armor,
    BossAccessories,
    Misc,
}

impl Category {
    const ALL: [Category; 4] = [
        Category::Weapon,
        Category::Armor,
        Category::BossAccessories,
        Category::Misc,
    ];

    fn ordinal(self) -> usize {
        self as usize
    }

    /// `getCategoryById`: the client's id, 5 to 8.
    fn by_id(id: i32) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.ordinal() as i32 + 5 == id)
    }

    fn by_name(name: &str) -> Option<Self> {
        match name {
            "WEAPON" => Some(Category::Weapon),
            "ARMOR" => Some(Category::Armor),
            "BOSS_ACCESSORIES" => Some(Category::BossAccessories),
            "MISC" => Some(Category::Misc),
            _ => None,
        }
    }
}

/// `ItemRestoreHolder`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Record {
    pub row: BlackCouponRow,
    pub repair_item_id: i32,
    pub need_to_store: bool,
}

impl Record {
    /// `equals`: everything but the store flag.
    fn same(&self, other: &Record) -> bool {
        self.row == other.row && self.repair_item_id == other.repair_item_id
    }
}

/// `BlackCouponManager`.
#[derive(Debug, Default)]
pub struct BlackCoupon {
    /// `_eventPeriod`, set at boot.
    pub event_period: bool,
    /// `_coupon`: unset outside the event.
    pub coupon: Option<(i32, i64)>,
    pub restore_id_from_xml: bool,
    /// `_xmlRestoreList`: broken id → its category and the id it comes back
    /// as.
    pub xml_restore: HashMap<i32, (Category, i32)>,
    /// `_playerRecords`, by owner then category ordinal.
    pub records: HashMap<i32, [Vec<Record>; 4]>,
    pub to_store: Vec<Record>,
    pub to_delete: Vec<Record>,
}

/// The script's constructor.
pub(crate) fn init(world: &mut World) {
    let in_period = world.long_time_events.is_event_period(SCRIPT);
    world.black_coupon.event_period = in_period;
    if in_period {
        let path = format!("{}{DETAILS_FILE}", world.data.root);
        let content = std::fs::read_to_string(path).unwrap_or_default();
        parse_details(&mut world.black_coupon, &content);
    }
}

/// `parseDocument`.
pub(crate) fn parse_details(bc: &mut BlackCoupon, content: &str) {
    let mut need_to_parse = true;
    let mut category: Option<Option<Category>> = None;
    let mut list: HashMap<i32, (Category, i32)> = HashMap::new();
    for event in xml::events(content) {
        match event {
            Event::Start(ref e) | Event::Empty(ref e) => match e.name().as_ref() {
                "configurations" => {
                    bc.coupon = Some((
                        xml::attr_i32(e, "couponID").unwrap_or(98022),
                        xml::attr_i64(e, "couponCount").unwrap_or(1),
                    ));
                    need_to_parse = xml::attr_str(e, "parseExchangeItemsBelow")
                        .is_none_or(|v| v.eq_ignore_ascii_case("true"));
                }
                "items" => {
                    category =
                        Some(xml::attr_str(e, "category").and_then(|c| Category::by_name(&c)));
                }
                "item" => {
                    let Some(cat) = category else { continue };
                    let Some(broken) = xml::attr_i32(e, "breakID") else {
                        continue;
                    };
                    let restore = xml::attr_i32(e, "restoreID").unwrap_or(broken);
                    // `getEnum` throws on a bad category, failing the file.
                    if let Some(cat) = cat {
                        list.insert(broken, (cat, restore));
                    }
                }
                _ => {}
            },
            Event::End(ref e) if e.name().as_ref() == "items" => category = None,
            _ => {}
        }
    }
    bc.restore_id_from_xml = need_to_parse;
    if need_to_parse {
        bc.xml_restore.extend(list);
    }
}

/// `getCategoryByItemId`. `None` also where Java throws on a missing
/// template.
fn category_of(world: &World, item_id: i32) -> Option<Category> {
    let bc = &world.black_coupon;
    if bc.restore_id_from_xml {
        return bc.xml_restore.get(&item_id).map(|&(c, _)| c);
    }
    let t = world.data.item_data.get(item_id)?;
    Some(match t.kind {
        ItemKind::Weapon => Category::Weapon,
        // Jewels are `Armor` in Java too, so the body-part branch for the
        // accessories sees only etc items, which have no body part.
        ItemKind::Armor => Category::Armor,
        _ => Category::Misc,
    })
}

/// The restore id of a broken item: the exchange list's, else itself.
fn repair_id(world: &World, item_id: i32) -> i32 {
    world
        .black_coupon
        .xml_restore
        .get(&item_id)
        .map_or(item_id, |&(_, id)| id)
}

/// `createNewRecord`: a failed enchant destroyed `item_id` at `enchant`.
pub(crate) fn create_new_record(
    world: &mut World,
    owner: i32,
    item_id: i32,
    enchant: i32,
    now: i64,
) {
    let mut record = Record {
        row: BlackCouponRow {
            owner_id: owner,
            item_id,
            enchant_level: i32::from(enchant as i16),
            add_time: now,
        },
        repair_item_id: item_id,
        need_to_store: true,
    };
    // Java shares one holder between the store list and the records, so
    // the restore id set below shows in both.
    let category = if world.black_coupon.event_period {
        category_of(world, item_id)
    } else {
        None
    };
    if category.is_some() {
        record.repair_item_id = repair_id(world, item_id);
    }
    world.black_coupon.to_store.push(record);
    let Some(category) = category else {
        return;
    };
    world.black_coupon.records.entry(owner).or_default()[category.ordinal()].push(record);
}

/// `onPlayerLogin` → `restorePlayerRecords`: ask for the owner's rows.
pub(crate) fn on_login(world: &mut World, owner: i32) {
    if world.long_time_events.is_event_period(SCRIPT) && world.black_coupon.event_period {
        let _ = world
            .db
            .send(DbCommand::LoadBlackCoupon { owner_id: owner });
    }
}

/// `restorePlayerRecords`' rows back from the database.
pub(crate) fn on_loaded(world: &mut World, owner: i32, rows: Vec<BlackCouponRow>) {
    if world
        .objects
        .get_component::<crate::model::Player>(&owner)
        .is_none()
    {
        return;
    }
    let mut formed: [Vec<Record>; 4] = Default::default();
    for row in rows {
        let Some(category) = category_of(world, row.item_id) else {
            continue;
        };
        // `_xmlRestoreList.get(item_id).values()` throws for an id the list
        // lacks, ending the read.
        let Some(&(_, repair)) = world.black_coupon.xml_restore.get(&row.item_id) else {
            tracing::warn!("BlackCouponManager: Problem loading event player records.");
            break;
        };
        let record = Record {
            row,
            repair_item_id: repair,
            need_to_store: false,
        };
        if world.black_coupon.to_delete.iter().any(|d| d.row == row) {
            continue;
        }
        formed[category.ordinal()].push(record);
    }
    world.black_coupon.records.insert(owner, formed);
}

/// `onPlayerLogout` → `removePlayerRecords`: write the owner's pending rows
/// and drop the records.
pub(crate) fn on_logout(world: &mut World, owner: i32) {
    if !world.long_time_events.is_event_period(SCRIPT) {
        return;
    }
    let bc = &mut world.black_coupon;
    let delete: Vec<BlackCouponRow> = bc
        .to_delete
        .iter()
        .filter(|r| r.row.owner_id == owner)
        .map(|r| r.row)
        .collect();
    bc.to_delete.retain(|r| r.row.owner_id != owner);
    let store: Vec<BlackCouponRow> = bc
        .to_store
        .iter()
        .filter(|r| r.row.owner_id == owner && r.need_to_store)
        .map(|r| r.row)
        .collect();
    bc.to_store.retain(|r| r.row.owner_id != owner);
    bc.records.remove(&owner);
    if !delete.is_empty() || !store.is_empty() {
        let _ = world.db.send(DbCommand::FlushBlackCoupon { delete, store });
    }
}

/// `storeMe`: the 30-minute save and shutdown.
pub(crate) fn store_me(world: &mut World) {
    let bc = &mut world.black_coupon;
    let delete: Vec<BlackCouponRow> = bc.to_delete.drain(..).map(|r| r.row).collect();
    let store: Vec<BlackCouponRow> = bc
        .to_store
        .drain(..)
        .filter(|r| r.need_to_store)
        .map(|r| r.row)
        .collect();
    if !delete.is_empty() || !store.is_empty() {
        let _ = world.db.send(DbCommand::FlushBlackCoupon { delete, store });
    }
}

/// `addToDelete`.
fn add_to_delete(world: &mut World, category: Category, record: Record) {
    let bc = &mut world.black_coupon;
    if record.need_to_store
        && let Some(i) = bc.to_store.iter().position(|r| r.same(&record))
    {
        bc.to_store.remove(i);
    }
    bc.to_delete.push(Record {
        need_to_store: false,
        ..record
    });
    if let Some(list) = bc
        .records
        .get_mut(&record.row.owner_id)
        .map(|m| &mut m[category.ordinal()])
        && let Some(i) = list.iter().position(|r| r.same(&record))
    {
        list.remove(i);
    }
}

/// `RequestItemRestoreList`.
pub(crate) fn handle_list(world: &mut World, client_id: u32, body: &[u8]) {
    if !world.black_coupon.event_period {
        return;
    }
    let Some(&id) = body.first() else {
        return;
    };
    let Some(player) = helpers::player_of(world, client_id) else {
        return;
    };
    // An unknown category throws on its ordinal.
    let Some(category) = Category::by_id(i32::from(id as i8)) else {
        return;
    };
    let records: Vec<Record> = world
        .black_coupon
        .records
        .get(&player)
        .map(|m| m[category.ordinal()].clone())
        .unwrap_or_default();
    let rows: Vec<(i32, i32, i32, i32)> = records
        .iter()
        .map(|r| {
            let last = records.iter().rposition(|o| o.same(r)).unwrap_or(0) as i32;
            (r.row.item_id, r.repair_item_id, r.row.enchant_level, last)
        })
        .collect();
    helpers::send_to_client(
        world,
        client_id,
        sp::item_restore_list(category.ordinal() as u8, &rows),
    );
}

/// `RequestItemRestore`.
pub(crate) fn handle_restore(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let (Some(broken), Some(enchant)) = (r.read_i32(), r.read_u8()) else {
        return;
    };
    let enchant = i32::from(enchant as i8);
    let Some(player) = helpers::player_of(world, client_id) else {
        return;
    };
    let Some((coupon_id, coupon_count)) = world.black_coupon.coupon else {
        return;
    };
    let fail = |world: &mut World| {
        helpers::send_to_client(world, client_id, sp::action_failed());
        helpers::send_to_client(world, client_id, sp::item_restore_result(1));
    };
    if inventory::count_of(world, player, coupon_id) < 1 {
        fail(world);
        return;
    }
    if !world.black_coupon.restore_id_from_xml && world.data.item_data.get(broken).is_none() {
        return;
    }
    let category = category_of(world, broken);
    let matching: Vec<Record> = category
        .and_then(|c| {
            world
                .black_coupon
                .records
                .get(&player)
                .map(|m| &m[c.ordinal()])
        })
        .map(|list| {
            list.iter()
                .filter(|r| r.row.item_id == broken)
                .copied()
                .collect()
        })
        .unwrap_or_default();
    if matching.is_empty() {
        fail(world);
        return;
    }
    let Some(record) = matching
        .iter()
        .filter(|r| r.row.enchant_level == enchant)
        .min_by_key(|r| r.row.add_time)
        .copied()
    else {
        return;
    };
    let Some(category) = category else {
        return;
    };
    inventory::destroy_item_by_item_id(world, client_id, player, coupon_id, coupon_count, true);
    inventory::give_item_with_earned_message_enchanted(
        world,
        client_id,
        player,
        record.repair_item_id,
        coupon_count,
        record.row.enchant_level,
    );
    add_to_delete(world, category, record);
    helpers::send_to_client(world, client_id, sp::item_restore_result(0));
}

/// `handlers/items/BlackCoupon`: open the restore window.
pub(crate) fn use_coupon(world: &mut World, client_id: u32, item_id: i32) -> bool {
    helpers::send_to_client(world, client_id, sp::ex_item_restore_open(item_id));
    true
}
