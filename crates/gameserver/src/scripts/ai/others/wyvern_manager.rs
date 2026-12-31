use crate::game_loop::quests::{QuestCtx, QuestScript};
use data::model::Player;
use data::model::components::space::Position;
use network::server_packets::{SmParam, sm_ids};

pub struct WyvernManager;

const CRYSTAL_B_GRADE: i32 = 1460;
const WYVERN: i32 = 12621;
const WYVERN_FEE: i64 = 25;
const STRIDER_LEVEL: i32 = 55;
const MOUNT_STRIDER: u8 = 1;
const STRIDERS: &[i32] = &[12526, 12527, 12528, 16038, 16039, 16040, 16068, 13197];

const MANAGER_IDS: &[i32] = &[
    35101, 35143, 35185, 35227, 35275, 35317, 35364, 35510, 35536, 35556, 35419, 35638, 36457,
    36458, 36459, 36460, 36461, 36462, 36463, 36464, 36465, 36466, 36467, 36468, 36469, 36470,
    36471, 36472, 36473, 36474, 36475, 36476, 36477,
];

#[derive(PartialEq)]
enum ManagerType {
    Castle,
    ClanHall,
    Fort,
}

fn manager_type(npc_id: i32) -> ManagerType {
    match npc_id {
        35419 | 35638 => ManagerType::ClanHall,
        36457..=36477 => ManagerType::Fort,
        _ => ManagerType::Castle,
    }
}

fn manager_castle_id(npc_id: i32) -> Option<i32> {
    Some(match npc_id {
        35101 => 1,
        35143 => 2,
        35185 => 3,
        35227 => 4,
        35275 => 5,
        35317 => 6,
        35364 => 7,
        35510 => 8,
        35556 => 9,
        _ => return None,
    })
}

fn castle_name(castle_id: i32) -> &'static str {
    match castle_id {
        1 => "Gludio",
        2 => "Dion",
        3 => "Giran",
        4 => "Oren",
        5 => "Aden",
        6 => "Innadril",
        7 => "Goddard",
        8 => "Rune",
        9 => "Schuttgart",
        _ => "",
    }
}

impl QuestScript for WyvernManager {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "WyvernManager"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/WyvernManager"
    }
    fn start_npcs(&self) -> &[i32] {
        MANAGER_IDS
    }
    fn talk_npcs(&self) -> &[i32] {
        MANAGER_IDS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        MANAGER_IDS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(main_page(ctx))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "Return" => Some(main_page(ctx)),
            "Help" => Some(match manager_type(ctx.npc_id) {
                ManagerType::Castle => replace_part(ctx, "wyvernmanager-03.html"),
                ManagerType::ClanHall | ManagerType::Fort => {
                    replace_part(ctx, "wyvernmanager-03b.html")
                }
            }),
            "RideWyvern" => {
                let cfg = &ctx.world.cfg.feature;
                if !cfg.allow_ride_wyvern_always {
                    if !cfg.allow_ride_wyvern_during_siege
                        && ctx.is_clan_leader()
                        && (player_in_siege(ctx) || manager_in_siege(ctx))
                        && !is_castle_lord_here(ctx)
                    {
                        crate::game_loop::helpers::send_sm_to_client(
                            ctx.world,
                            ctx.client_id,
                            sm_ids::S1_2,
                            &[SmParam::Text(
                                "You cannot summon a wyvern during a siege.".to_string(),
                            )],
                        );
                        return None;
                    }
                    if manager_type(ctx.npc_id) == ManagerType::Castle {
                        return Some("wyvernmanager-dusk.html".to_string());
                    }
                }
                Some(mount_wyvern(ctx))
            }
            _ => None,
        }
    }
}

/// Non-owners are turned away; castle managers show the Seal of Strife block
/// page unless `AllowRideWyvernAlways` is set, a flag the fortress managers
/// ignore.
fn main_page(ctx: &mut QuestCtx) -> String {
    if !is_owner_clan(ctx) {
        "wyvernmanager-02.html".to_string()
    } else if ctx.world.cfg.feature.allow_ride_wyvern_always
        || manager_type(ctx.npc_id) != ManagerType::Castle
    {
        replace_all(ctx)
    } else {
        "wyvernmanager-dusk.html".to_string()
    }
}

fn mount_wyvern(ctx: &mut QuestCtx) -> String {
    let riding_strider = ctx
        .world
        .objects
        .get_component::<Player>(&ctx.player)
        .is_some_and(|p| {
            p.is_mounted() && p.mount_level >= STRIDER_LEVEL && STRIDERS.contains(&p.mount_npc_id)
        });
    if !riding_strider {
        let strider = ctx
            .world
            .objects
            .get_component::<Player>(&ctx.player)
            .is_some_and(|p| p.mount_type == MOUNT_STRIDER);
        if !strider {
            ctx.send_sm(sm_ids::YOU_MAY_ONLY_RIDE_A_WYVERN_WHILE_YOU_RE_RIDING_A_STRIDER);
        }
        return replace_part(ctx, "wyvernmanager-05.html");
    }
    if !(is_owner_clan(ctx) && ctx.quest_items_count(CRYSTAL_B_GRADE) >= WYVERN_FEE) {
        return replace_part(ctx, "wyvernmanager-06.html");
    }
    ctx.take_items(CRYSTAL_B_GRADE, WYVERN_FEE);
    let player = ctx.player;
    crate::game_loop::admin::mounts::dismount(ctx.world, player);
    // Mount type 2 is a wyvern.
    crate::game_loop::admin::mounts::mount(ctx.world, player, WYVERN, 2, true);
    "wyvernmanager-04.html".to_string()
}

fn is_castle_lord_here(ctx: &QuestCtx) -> bool {
    let Some(pos) = ctx.world.objects.get_component::<Position>(&ctx.npc) else {
        return false;
    };
    let clan_id = ctx.player_clan_id();
    clan_id != 0
        && ctx
            .world
            .data
            .zone_data
            .siege_castle_at(pos.x, pos.y, pos.z)
            .and_then(|id| crate::game_loop::siege::owner_clan_id_opt(ctx.world, id))
            == Some(clan_id)
}

fn is_owner_clan(ctx: &QuestCtx) -> bool {
    let Some(p) = ctx.world.objects.get_component::<Player>(&ctx.player) else {
        return false;
    };
    // Check the clan's own leader id, not the cached flag on the player.
    let is_leader = p.clan_id != 0
        && ctx
            .world
            .clans
            .get(&p.clan_id)
            .is_some_and(|c| c.leader_id == ctx.player);
    if !is_leader {
        return false;
    }
    match manager_type(ctx.npc_id) {
        ManagerType::Castle => manager_castle_id(ctx.npc_id).is_some_and(|castle_id| {
            crate::game_loop::manor::castle_owner_clan_id(ctx.world, castle_id) == Some(p.clan_id)
        }),
        // No clan hall lists 35419 or 35638, so they never count as owned.
        ManagerType::ClanHall => hall_id_of_npc(ctx).is_some_and(|hall_id| {
            ctx.world
                .clan_halls
                .get(&hall_id)
                .is_some_and(|h| h.owner_id == p.clan_id)
        }),
        ManagerType::Fort => crate::scripts::ai::others::fortress_services::owns_fort_of_npc(ctx),
    }
}

fn hall_id_of_npc(ctx: &QuestCtx) -> Option<i32> {
    crate::game_loop::clans::hall_auction::hall_of_npc(ctx.world, ctx.npc, ctx.npc_id)
}

fn manager_in_siege(ctx: &QuestCtx) -> bool {
    if manager_type(ctx.npc_id) == ManagerType::Fort {
        return crate::scripts::ai::others::fortress_services::fort_id(ctx)
            .is_some_and(|id| crate::game_loop::fort::is_under_siege(ctx.world, id));
    }
    manager_castle_id(ctx.npc_id).is_some_and(|castle_id| {
        ctx.world
            .sieges
            .get(&castle_id)
            .is_some_and(|s| s.in_progress)
    })
}

fn player_in_siege(ctx: &QuestCtx) -> bool {
    let Some(pos) = ctx.world.objects.get_component::<Position>(&ctx.player) else {
        return false;
    };
    ctx.world
        .data
        .zone_data
        .siege_residences_at(pos.x, pos.y, pos.z)
        .any(|id| ctx.world.sieges.get(&id).is_some_and(|s| s.in_progress))
}

fn replace_all(ctx: &QuestCtx) -> String {
    let residence = match manager_type(ctx.npc_id) {
        ManagerType::Castle => manager_castle_id(ctx.npc_id)
            .map_or("", castle_name)
            .to_string(),
        ManagerType::ClanHall => hall_id_of_npc(ctx)
            .and_then(|id| ctx.world.clan_halls.get(&id))
            .map_or_default(|h| h.name.clone()),
        ManagerType::Fort => crate::scripts::ai::others::fortress_services::fort_id(ctx)
            .and_then(|id| ctx.world.forts.get(&id))
            .map_or_default(|f| f.name.clone()),
    };
    replace_part(ctx, "wyvernmanager-01.html").replace("%residence_name%", &residence)
}

fn replace_part(ctx: &QuestCtx, file: &str) -> String {
    crate::game_loop::helpers::read_htm_for(
        ctx.world,
        ctx.player,
        format!(
            "{}data/scripts/ai/others/WyvernManager/{file}",
            ctx.world.data.root
        ),
    )
    .unwrap_or_default()
    .replace("%wyvern_fee%", &WYVERN_FEE.to_string())
    .replace("%strider_level%", &STRIDER_LEVEL.to_string())
}
