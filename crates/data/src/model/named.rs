use crate::model::castle::Castle;
use crate::model::char_data::FriendInfo;
use crate::model::clan::{Clan, ClanMember};
use crate::npc_data::NpcTemplate;

pub trait Named {
    fn name(&self) -> &str;
}

macro_rules! named {
    ($($kind:ty),+) => {
        $(impl Named for $kind {
            fn name(&self) -> &str {
                &self.name
            }
        })+
    };
}

named!(Castle, Clan, ClanMember, FriendInfo, NpcTemplate);

pub fn find_named<'a, T: Named>(
    items: impl IntoIterator<Item = &'a T>,
    name: &str,
) -> Option<&'a T> {
    items
        .into_iter()
        .find(|item| item.name().eq_ignore_ascii_case(name))
}
