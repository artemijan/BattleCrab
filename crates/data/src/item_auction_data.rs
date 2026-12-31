use crate::xml;
use crate::xml::attr_i32_trimmed as attr_i32;
use commons::number::ToNumber;
use quick_xml::events::{BytesStart, Event};
use tracing::info;

pub const ITEM_AUCTIONS_FILE: &str = "data/ItemAuctions.xml";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AuctionItem {
    pub auction_item_id: i32,
    pub auction_length_min: i32,
    pub auction_init_bid: i64,
    pub item_id: i32,
    pub item_count: i64,
    pub enchant_level: i32,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct AuctionSchedule {
    pub interval_days: Option<i32>,
    /// `Mon=0..=Sun=6`; the XML uses `1=Mon..7=Sun`.
    pub weekday: Option<u32>,
    pub hour: u32,
    pub minute: u32,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AuctionInstanceCfg {
    pub instance_id: i32,
    pub schedule: AuctionSchedule,
    pub items: Vec<AuctionItem>,
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct ItemAuctionData {
    by_id: rustc_hash::FxHashMap<i32, AuctionInstanceCfg>,
}

impl ItemAuctionData {
    pub fn load_from(root: &str) -> Self {
        let path = format!("{root}{ITEM_AUCTIONS_FILE}");
        let mut by_id = rustc_hash::FxHashMap::default();
        if let Ok(content) = std::fs::read_to_string(&path) {
            for cfg in parse(&content) {
                by_id.insert(cfg.instance_id, cfg);
            }
        }
        info!("ItemAuctionData: Loaded {} instances.", by_id.len());
        Self { by_id }
    }

    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn get(&self, instance_id: i32) -> Option<&AuctionInstanceCfg> {
        self.by_id.get(&instance_id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &AuctionInstanceCfg> {
        self.by_id.values()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn insert_for_test(&mut self, cfg: AuctionInstanceCfg) {
        self.by_id.insert(cfg.instance_id, cfg);
    }
}

fn parse(content: &str) -> Vec<AuctionInstanceCfg> {
    let mut out = Vec::new();
    let mut cur: Option<AuctionInstanceCfg> = None;
    for event in xml::events(content) {
        match event {
            Event::Start(e) | Event::Empty(e) => match e.name().as_ref() {
                "instance" => {
                    if let Some(cfg) = parse_instance(&e) {
                        cur = Some(cfg);
                    }
                }
                "item" => {
                    if let (Some(cfg), Some(item)) = (cur.as_mut(), parse_item(&e)) {
                        cfg.items.push(item);
                    }
                }
                "extra" => {
                    if let Some(lvl) = attr_i32(&e, "enchant_level")
                        && let Some(item) = cur.as_mut().and_then(|c| c.items.last_mut())
                    {
                        item.enchant_level = lvl;
                    }
                }
                _ => {}
            },
            Event::End(e) if e.name().as_ref() == "instance" => {
                if let Some(cfg) = cur.take()
                    && !cfg.items.is_empty()
                {
                    out.push(cfg);
                }
            }
            _ => {}
        }
    }
    out
}

fn parse_instance(e: &BytesStart) -> Option<AuctionInstanceCfg> {
    let instance_id = attr_i32(e, "id")?;
    let hour = attr_i32(e, "hour_of_day")
        .filter(|h| (0..=23).contains(h))?
        .to_u32();
    let minute = attr_i32(e, "minute_of_hour")
        .unwrap_or(0)
        .clamp(0, 59)
        .to_u32();
    let interval_days = attr_i32(e, "interval").filter(|&i| i >= 1);
    let weekday = attr_i32(e, "day_of_week")
        .filter(|&d| (1..=7).contains(&d))
        .map(|d| (d - 1).to_u32());
    if interval_days.is_none() && weekday.is_none() {
        return None;
    }
    Some(AuctionInstanceCfg {
        instance_id,
        schedule: AuctionSchedule {
            interval_days,
            weekday,
            hour,
            minute,
        },
        items: Vec::new(),
    })
}

fn parse_item(e: &BytesStart) -> Option<AuctionItem> {
    let auction_length_min = attr_i32(e, "auctionLength").filter(|&l| l >= 1)?;
    Some(AuctionItem {
        auction_item_id: attr_i32(e, "auctionItemId")?,
        auction_length_min,
        auction_init_bid: i64::from(attr_i32(e, "auctionInitBid").unwrap_or(0)),
        item_id: attr_i32(e, "itemId")?,
        item_count: i64::from(attr_i32(e, "itemCount").unwrap_or(1)),
        enchant_level: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_an_interval_instance_with_items() {
        let xml = r#"<list>
            <instance id="31113" interval="1" hour_of_day="20" minute_of_hour="30">
                <item auctionItemId="1" itemId="9901" itemCount="1" auctionInitBid="100000" auctionLength="300">
                    <extra enchant_level="15" />
                </item>
                <item auctionItemId="2" itemId="9902" itemCount="2" auctionInitBid="50000" auctionLength="300" />
            </instance>
        </list>"#;
        let cfgs = parse(xml);
        assert_eq!(cfgs.len(), 1);
        let c = &cfgs[0];
        assert_eq!(c.instance_id, 31113);
        assert_eq!(c.schedule.interval_days, Some(1));
        assert_eq!(c.schedule.weekday, None);
        assert_eq!((c.schedule.hour, c.schedule.minute), (20, 30));
        assert_eq!(c.items.len(), 2);
        assert_eq!(c.items[0].item_id, 9901);
        assert_eq!(c.items[0].enchant_level, 15);
        assert_eq!(c.items[0].auction_init_bid, 100_000);
        assert_eq!(c.items[1].item_count, 2);
    }

    #[test]
    fn parses_a_weekday_instance_and_normalizes_the_day() {
        let xml = r#"<list>
            <instance id="1" day_of_week="7" hour_of_day="19" minute_of_hour="0">
                <item auctionItemId="1" itemId="57" itemCount="1" auctionInitBid="1" auctionLength="10" />
            </instance>
        </list>"#;
        let cfgs = parse(xml);
        assert_eq!(cfgs[0].schedule.weekday, Some(6));
        assert_eq!(cfgs[0].schedule.interval_days, None);
    }

    #[test]
    fn an_instance_with_no_items_is_dropped() {
        let xml = r#"<list><instance id="1" interval="1" hour_of_day="1" /></list>"#;
        assert!(parse(xml).is_empty(), "Java: 'No items defined'");
    }
}
