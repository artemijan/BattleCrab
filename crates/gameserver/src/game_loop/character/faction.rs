//! Faction amity: the points a player has with each guild and clan, the
//! level they make and the factions window. Java `Faction` and
//! `Player.getFactionPoints` and its neighbours. (The good/evil
//! `FactionSystem.ini` is another thing, and off on this dist.)

use crate::game_loop::helpers::{
    player_var_int, send_sm_to_player, send_to_player, set_player_var_int,
};
use crate::network::server_packets::{self, SmParam, sm_ids};
use crate::world::World;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Faction {
    BlackbirdClan,
    MotherTreeGuardians,
    GiantTrackers,
    UnworldlyVisitors,
    KingdomRoyalGuards,
    FishingGuild,
    HuntersGuild,
    AdventureGuild,
}

const ALL: [Faction; 8] = [
    Faction::BlackbirdClan,
    Faction::MotherTreeGuardians,
    Faction::GiantTrackers,
    Faction::UnworldlyVisitors,
    Faction::KingdomRoyalGuards,
    Faction::FishingGuild,
    Faction::HuntersGuild,
    Faction::AdventureGuild,
];

impl Faction {
    fn id(self) -> i32 {
        self as i32 + 1
    }

    /// The most points each level holds, from level 0.
    fn points(self) -> &'static [i32] {
        match self {
            Self::BlackbirdClan => &[200, 1200, 3200, 6200, 11200, 19200, 30200],
            Self::MotherTreeGuardians => &[100, 1000, 2800, 5500, 10000, 17200, 27100],
            Self::GiantTrackers => &[200, 1350, 3650, 7100, 12850, 22050, 34700],
            Self::UnworldlyVisitors => &[100, 1200, 3400, 6700, 12200, 21000, 33100],
            Self::KingdomRoyalGuards => &[
                100, 900, 2500, 4900, 8100, 12100, 16900, 22500, 29700, 38500, 48900,
            ],
            Self::FishingGuild => &[100, 7300, 18100, 32500, 53500, 78700, 106700],
            Self::HuntersGuild | Self::AdventureGuild => {
                &[200, 4000, 9600, 19900, 32500, 47200, 64000]
            }
        }
    }

    /// The player variable the points are kept in.
    fn variable(self) -> &'static str {
        match self {
            Self::BlackbirdClan => "BLACKBIRD_CLAN",
            Self::MotherTreeGuardians => "MOTHER_TREE_GUARDIANS",
            Self::GiantTrackers => "GIANT_TRACKERS",
            Self::UnworldlyVisitors => "UNWORLDLY_VISITORS",
            Self::KingdomRoyalGuards => "KINGDOM_ROYAL_GUARDS",
            Self::FishingGuild => "FISHING_GUILD",
            Self::HuntersGuild => "HUNTERS_GUILD",
            Self::AdventureGuild => "ADVENTURE_GUILD",
        }
    }

    /// `Faction.valueOf`: the variables carry the enum's names.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        ALL.into_iter().find(|f| f.variable() == name)
    }

    fn level_at(self, points: i32) -> usize {
        self.points().iter().position(|&p| points <= p).unwrap_or(0)
    }
}

fn points(world: &World, player: i32, faction: Faction) -> i32 {
    player_var_int(world, player, faction.variable(), 0)
}

/// `Player.getFactionLevel`.
pub(crate) fn level(world: &World, player: i32, faction: Faction) -> i32 {
    faction.level_at(points(world, player, faction)) as i32
}

/// `Player.getFactionProgress`: how far through the level the player is.
///
/// F211: Java measures from the end of the last level to the end of the
/// next one, so the bar fell back to nothing long before it was full.
fn progress(world: &World, player: i32, faction: Faction) -> f32 {
    let points = points(world, player, faction);
    let level = faction.level_at(points);
    let from = level.checked_sub(1).map_or(0, |l| faction.points()[l]);
    (points - from) as f32 / (faction.points()[level] - from) as f32
}

/// `Player.addFactionPoints`.
pub(crate) fn add_points(world: &mut World, player: i32, faction: Faction, count: i32) {
    let old_level = level(world, player, faction);
    let points = points(world, player, faction) + count;
    let most = faction.points()[faction.points().len() - 1];
    set_player_var_int(world, player, faction.variable(), points.min(most));
    let name = SmParam::FactionName(faction.id());
    if points < most {
        send_sm_to_player(
            world,
            player,
            sm_ids::YOU_OBTAINED_S1_FACTION_POINTS_FOR_S2,
            &[SmParam::Int(count), name.clone()],
        );
    }
    if old_level < level(world, player, faction) {
        send_sm_to_player(
            world,
            player,
            sm_ids::THE_AMITY_LEVEL_OF_S1_HAS_INCREASED_OPEN_THE_FACTIONS_WINDOW_TO_CHECK,
            &[name],
        );
    }
}

/// `RequestUserFactionInfo`.
pub(crate) fn handle_request_info(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let mut r = commons::network::PacketReader::new(body);
    let (Some(_), Some(open)) = (r.read_i32(), r.read_u8()) else {
        return;
    };
    let rows = ALL.map(|f| (f.id(), level(world, player, f), progress(world, player, f)));
    let pkt = server_packets::ex_faction_info(player, open != 0, &rows);
    send_to_player(world, player, pkt);
}
