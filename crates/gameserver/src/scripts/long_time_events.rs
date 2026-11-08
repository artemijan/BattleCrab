//! The NPC halves of the `events/*` `LongTimeEvent` scripts. The event
//! lifecycle (dates, spawns, drops, messages) is
//! `game_loop/events/long_time_event.rs`; these answer the event NPCs once
//! they stand in town.

use crate::game_loop::quests::{QuestCtx, QuestScript};

/// Adela.
const ADELA: [i32; 1] = [34456];
/// Leona.
const LEONA: [i32; 1] = [15985];

/// `events/LegendOfTheWaterTemple`: Adela's one page.
pub struct LegendOfTheWaterTemple;

impl QuestScript for LegendOfTheWaterTemple {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "LegendOfTheWaterTemple"
    }
    fn html_dir(&self) -> &'static str {
        "events/LegendOfTheWaterTemple"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &ADELA
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("34456.html".to_string())
    }
}

/// `events/LeonasDungeonEvent`: Leona's page and the ranking it links to.
/// The login listener is `leonas_dungeon::on_enter_world`.
pub struct LeonasDungeonEvent;

impl QuestScript for LeonasDungeonEvent {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "LeonasDungeonEvent"
    }
    fn html_dir(&self) -> &'static str {
        "events/LeonasDungeonEvent"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &LEONA
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &LEONA
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("15985.htm".to_string())
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        // `NpcHtmlMessage(html)`: no NPC object id, sent directly.
        if event == "showRanking" {
            let html = crate::game_loop::events::leonas_dungeon::ranking_html(ctx.world);
            crate::game_loop::helpers::send_to_client(
                ctx.world,
                ctx.client_id,
                crate::network::server_packets::npc_html_message(0, &html),
            );
        }
        None
    }
}

/// Makhi.
const MAKHI: [i32; 1] = [34194];
/// `ContinuedRaid`'s trial items and the buff each one buys, in the order
/// Java checks them.
const CONTINUED_RAID_BUFFS: [(i32, i32); 3] = [(97784, 48003), (97785, 48004), (97786, 48005)];
/// The variable the daily reset clears.
pub(crate) const DAILY_CONTINUED_RAID_GET_REWARD: &str = "DAILY_CONTINUED_RAID_GET_REWARD";

/// `events/ContinuedRaid`: Makhi's teleport and the trial buffs. The daily
/// reset half is [`continued_raid_daily_reset`].
///
/// Java quirks kept:
/// - The script registers whatever the dates and its NPC answers outside
///   the period (Makhi only stands in it).
/// - The buff goes to the buyer and to every player in sight within 500, each
///   casting it on themselves.
pub struct ContinuedRaid;

impl QuestScript for ContinuedRaid {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ContinuedRaid"
    }
    fn html_dir(&self) -> &'static str {
        "events/ContinuedRaid"
    }
    fn start_npcs(&self) -> &[i32] {
        &MAKHI
    }
    fn talk_npcs(&self) -> &[i32] {
        &MAKHI
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &MAKHI
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.htm", ctx.npc_id))
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "34194.htm" | "34194-1.htm" => return Some(event.to_string()),
            "TELE_TO_EVENT" if ctx.npc_id == MAKHI[0] => ctx.teleport_to(43560, 206532, -3761),
            "BUFF" if ctx.npc_id == MAKHI[0] => {
                let held = CONTINUED_RAID_BUFFS.iter().find(|(item, _)| {
                    crate::game_loop::character::inventory::count_of(ctx.world, ctx.player, *item)
                        > 0
                });
                let Some(&(item, skill_id)) = held else {
                    crate::game_loop::helpers::send_message(
                        ctx.world,
                        ctx.client_id,
                        "You do not have the required item to receive a buff.",
                    );
                    return None;
                };
                if !crate::game_loop::character::inventory::destroy_item_by_item_id(
                    ctx.world,
                    ctx.client_id,
                    ctx.player,
                    item,
                    1,
                    true,
                ) {
                    return None;
                }
                let skill = crate::game_loop::skills::skill_by_id(ctx.world, skill_id, 1)?;
                let others = ctx.visible_players(ctx.player, 500);
                crate::game_loop::skills::cast::trigger_cast(
                    ctx.world,
                    ctx.player,
                    ctx.player,
                    skill.clone(),
                );
                for other in others {
                    crate::game_loop::skills::cast::trigger_cast(
                        ctx.world,
                        other,
                        other,
                        skill.clone(),
                    );
                }
            }
            _ => {}
        }
        None
    }
}

/// `ContinuedRaid.onDailyReset`: in the event period, clear the daily reward
/// flag for everyone.
pub(crate) fn continued_raid_daily_reset(world: &mut crate::world::World) {
    if !world.long_time_events.is_event_period("ContinuedRaid") {
        return;
    }
    let _ = world.db.send(crate::db::DbCommand::DeleteCharVarForAll {
        var: DAILY_CONTINUED_RAID_GET_REWARD.to_string(),
    });
    let online: Vec<i32> = world.in_game_player_oids().collect();
    for oid in online {
        crate::game_loop::helpers::unset_player_var(world, oid, DAILY_CONTINUED_RAID_GET_REWARD);
    }
    tracing::info!("ContinuedRaid has been reset.");
}

/// Antri and Jio.
const ANTRI: i32 = 34184;
const JIO: i32 = 34185;
const ANTRI_JIO: [i32; 2] = [ANTRI, JIO];

/// `events/DefeatTheQueen`: Antri's teleport to the Ant Nest and Jio's
/// prophecy buff and exit inside the Queen Ant instance.
///
/// Java quirks kept:
/// - Outside the event period every link is dead, but the first-talk pages
///   still open.
/// - Jio's level gate only picks the page; the links behind it don't check.
pub struct DefeatTheQueen;

impl QuestScript for DefeatTheQueen {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "DefeatTheQueen"
    }
    fn html_dir(&self) -> &'static str {
        "events/DefeatTheQueen"
    }
    fn start_npcs(&self) -> &[i32] {
        &ANTRI_JIO
    }
    fn talk_npcs(&self) -> &[i32] {
        &ANTRI_JIO
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &ANTRI_JIO
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.npc_id == JIO {
            if ctx.npc_instance() != 0 {
                return Some("34185-2.htm".to_string());
            }
            if ctx.player_level() < 65 {
                return Some("34185-1.htm".to_string());
            }
        }
        Some(format!("{}.htm", ctx.npc_id))
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.world.long_time_events.is_event_period("DefeatTheQueen") {
            return None;
        }
        match event {
            "34184.htm" | "34184-1.htm" => return Some(event.to_string()),
            "TeleportToAntNest" if ctx.npc_id == ANTRI => ctx.teleport_to(-9997, 175533, -4152),
            "ExitInstance" if ctx.npc_id == JIO => {
                let instance = ctx.npc_instance();
                if instance != 0 {
                    let player = ctx.player;
                    ctx.eject_player(instance, player);
                }
            }
            "GiveAntProphecy" if ctx.npc_id == JIO && ctx.npc_instance() != 0 => {
                if let Some(skill) = crate::game_loop::skills::skill_by_id(ctx.world, 48200, 1) {
                    crate::game_loop::skills::cast::trigger_cast(
                        ctx.world, ctx.npc, ctx.player, skill,
                    );
                }
            }
            _ => {}
        }
        None
    }
}

const BONNIE: [i32; 1] = [crate::game_loop::events::keber::BONNIE];

/// `events/BattleWithKeber`: Bonnie's teleports and the battle's spawn and
/// kill hooks. The battle itself is `game_loop/events/keber.rs`; every hook
/// here is inert unless the event was current at boot (Java registers them
/// only then, so Bonnie's first talk then shows nothing here rather than her
/// default page).
pub struct BattleWithKeber;

impl QuestScript for BattleWithKeber {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "BattleWithKeber"
    }
    fn html_dir(&self) -> &'static str {
        "events/BattleWithKeber"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &BONNIE
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &BONNIE
    }
    fn kill_npcs(&self) -> &[i32] {
        &crate::game_loop::events::keber::KILL_IDS
    }
    fn spawn_npcs(&self) -> &[i32] {
        &crate::game_loop::events::keber::SPAWN_IDS
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if !ctx.world.keber.registered {
            return None;
        }
        Some("34216-01.html".to_string())
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.world.keber.registered {
            return None;
        }
        use crate::game_loop::events::keber::TELEPORTS;
        match event {
            "34216-02.html" => Some(
                ctx.get_htm("34216-02.html")
                    .replace("%n1%", &TELEPORTS[0].1.to_string())
                    .replace("%n2%", &TELEPORTS[1].1.to_string())
                    .replace("%n3%", &TELEPORTS[2].1.to_string()),
            ),
            "TELEPORT_01" | "TELEPORT_02" | "TELEPORT_03" => {
                let i = match event {
                    "TELEPORT_01" => 0,
                    "TELEPORT_02" => 1,
                    _ => 2,
                };
                let ((x, y, z), fare) = TELEPORTS[i];
                if ctx.quest_items_count(57) < fare {
                    return Some("34216-04.html".to_string());
                }
                // The fare is checked, never taken.
                ctx.teleport_to(x, y, z);
                Some("34216-03.html".to_string())
            }
            _ => None,
        }
    }
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        crate::game_loop::events::keber::on_spawn(ctx.world, ctx.npc, ctx.npc_id);
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        crate::game_loop::events::keber::on_kill(
            ctx.world,
            ctx.npc,
            ctx.npc_id,
            ctx.player,
            ctx.client_id,
        );
    }
}

const RUDOLPH_SANTA: [i32; 2] = [
    crate::game_loop::events::holiday::RUDOLPH,
    crate::game_loop::events::holiday::SANTA,
];
const HOLIDAY_SPAWN_IDS: [i32; 3] = [
    crate::game_loop::events::holiday::RUDOLPH,
    crate::game_loop::events::holiday::TREE,
    crate::game_loop::events::holiday::SANTA,
];

/// `events/HolidayOutOfSchedule`: Rudolph's way to Santa and Santa's daily
/// gift. The trees and Santa's visits are `game_loop/events/holiday.rs`;
/// like there, every hook here is inert unless the event was current at
/// boot.
pub struct HolidayOutOfSchedule;

fn rudolph_dialogue(ctx: &QuestCtx) -> String {
    let suffix = if ctx.world.holiday.santa_active {
        "b"
    } else {
        "a"
    };
    format!("34338-00_{suffix}.htm")
}

impl QuestScript for HolidayOutOfSchedule {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "HolidayOutOfSchedule"
    }
    fn html_dir(&self) -> &'static str {
        "events/HolidayOutOfSchedule"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &RUDOLPH_SANTA
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &RUDOLPH_SANTA
    }
    fn spawn_npcs(&self) -> &[i32] {
        &HOLIDAY_SPAWN_IDS
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if !ctx.world.holiday.registered {
            return None;
        }
        if ctx.npc_id == crate::game_loop::events::holiday::RUDOLPH {
            return Some(rudolph_dialogue(ctx));
        }
        Some(format!("{}-00.htm", ctx.npc_id))
    }
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        if ctx.npc_id == crate::game_loop::events::holiday::TREE {
            crate::game_loop::events::holiday::on_tree_spawn(ctx.world, ctx.npc);
        }
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        use crate::game_loop::events::holiday;
        if !ctx.world.holiday.registered || ctx.npc == 0 {
            return None;
        }
        if ctx.npc_id == holiday::RUDOLPH {
            match event {
                "34338-01.htm" => return Some(event.to_string()),
                "BACK" => return Some(rudolph_dialogue(ctx)),
                "GOTO_SANTA" => {
                    let active = ctx.world.holiday.santa_active;
                    if active && let Some(idx) = ctx.world.holiday.santa_location {
                        let (x, y, z, _) = holiday::SANTA_LOCATIONS[idx][2];
                        ctx.teleport_to(x, y, z);
                    }
                    return Some(format!("34338-0{}.htm", if active { "2" } else { "3" }));
                }
                _ => {}
            }
        } else if ctx.npc_id == holiday::SANTA && event.eq_ignore_ascii_case("GET_SANTA_GIFT") {
            let day = holiday::day_of_month(commons::util::now_millis());
            if crate::game_loop::helpers::account_var_int(
                ctx.world,
                ctx.player,
                holiday::GIFT_VAR,
                0,
            ) != day
            {
                for (item_id, count) in holiday::SANTA_GIFT {
                    crate::game_loop::character::inventory::give_item_with_earned_message(
                        ctx.world,
                        ctx.client_id,
                        ctx.player,
                        item_id,
                        count,
                    );
                }
                crate::game_loop::helpers::set_account_var_int(
                    ctx.world,
                    ctx.player,
                    holiday::GIFT_VAR,
                    day,
                );
            } else {
                crate::game_loop::helpers::send_to_client(
                    ctx.world,
                    ctx.client_id,
                    crate::network::server_packets::system_message_with(
                        crate::network::server_packets::sm_ids::THIS_ACCOUNT_HAS_ALREADY_RECEIVED_A_GIFT_THE_GIFT_CAN_ONLY_BE_GIVEN_ONCE_PER_ACCOUNT,
                        &[],
                    ),
                );
            }
            return Some("34339-01.htm".to_string());
        }
        None
    }
}

/// Augustina.
const AUGUSTINA: [i32; 1] = [34163];
/// Augustina's daily-reward variable: the time the next reward opens.
pub(crate) const AUGUSTINA_REWARD_VAR: &str = "AUGUSTINA_REWARD_VAR";

/// A `getVariables().getLong(key, 0)`.
fn player_var_long(ctx: &QuestCtx, key: &str) -> i64 {
    crate::game_loop::helpers::player_var(ctx.world, ctx.player, key)
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

/// `events/BlossomFestival`: Augustina's daily reward for level 60 and up.
///
/// Java quirks kept:
/// - The script answers whatever the dates; Augustina only stands in them.
/// - The reward reopens 24 hours after it was taken, not at the daily reset.
pub struct BlossomFestival;

impl QuestScript for BlossomFestival {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "BlossomFestival"
    }
    fn html_dir(&self) -> &'static str {
        "events/BlossomFestival"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &AUGUSTINA
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &AUGUSTINA
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("34163-01.html".to_string())
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "34163-02.html" | "34163-03.html" => Some(event.to_string()),
            "reward" => {
                if ctx.player_level() < 60 {
                    return Some("34163-04.html".to_string());
                }
                let now = commons::util::now_millis();
                if player_var_long(ctx, AUGUSTINA_REWARD_VAR) >= now {
                    return Some("34163-05.html".to_string());
                }
                crate::game_loop::helpers::set_player_var(
                    ctx.world,
                    ctx.player,
                    AUGUSTINA_REWARD_VAR,
                    (now + 86_400_000).to_string(),
                );
                ctx.give_items(94448, 1);
                None
            }
            _ => None,
        }
    }
}

/// Chef Monkey.
const CHEF_MONKEY: [i32; 1] = [34292];

/// `events/ChefMonkeyEvent`: Chef Monkey's page; its links are multisells.
pub struct ChefMonkeyEvent;

impl QuestScript for ChefMonkeyEvent {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ChefMonkeyEvent"
    }
    fn html_dir(&self) -> &'static str {
        "events/ChefMonkeyEvent"
    }
    fn start_npcs(&self) -> &[i32] {
        &CHEF_MONKEY
    }
    fn talk_npcs(&self) -> &[i32] {
        &CHEF_MONKEY
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &CHEF_MONKEY
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("34292-01.htm".to_string())
    }
}

/// Eve.
const EVE: [i32; 1] = [31855];

/// `events/EveTheFortuneTeller`: Eve opens the lucky game
/// (`game_loop/events/lucky_game.rs`).
///
/// Java quirks kept:
/// - Her pages link to `8542.htm` and `8542-1.htm`, which the script never
///   answers; only `31855.htm` and `31855-1.htm` echo.
pub struct EveTheFortuneTeller;

impl QuestScript for EveTheFortuneTeller {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "EveTheFortuneTeller"
    }
    fn html_dir(&self) -> &'static str {
        "events/EveTheFortuneTeller"
    }
    fn start_npcs(&self) -> &[i32] {
        &EVE
    }
    fn talk_npcs(&self) -> &[i32] {
        &EVE
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &EVE
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("31855.htm".to_string())
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        use crate::game_loop::events::lucky_game;
        let (game_type, ticket) = match event {
            "31855.htm" | "31855-1.htm" => return Some(event.to_string()),
            "FortuneReadingGame" => (lucky_game::NORMAL, lucky_game::FORTUNE_READING_TICKET),
            "LuxuryFortuneReadingGame" => (
                lucky_game::LUXURY,
                lucky_game::LUXURY_FORTUNE_READING_TICKET,
            ),
            _ => return None,
        };
        let pkt = if crate::game_loop::stats::weight::is_inventory_under_80(ctx.world, ctx.player) {
            let held =
                crate::game_loop::character::inventory::count_of(ctx.world, ctx.player, ticket);
            crate::network::server_packets::ex_start_lucky_game(game_type, held)
        } else {
            crate::network::server_packets::system_message_with(
                crate::network::server_packets::sm_ids::UNABLE_TO_PROCESS_THIS_REQUEST_UNTIL_YOUR_INVENTORY_S_WEIGHT_AND_SLOT_COUNT_ARE_LESS_THAN_80_PERCENT_OF_CAPACITY,
                &[],
            )
        };
        crate::game_loop::helpers::send_to_client(ctx.world, ctx.client_id, pkt);
        None
    }
}

/// Verlin's Messenger.
const VERLINS_MESSENGER: [i32; 1] = [9034];
/// The time Verlin's protection reopens.
pub(crate) const VERLIN_REWARD_VAR: &str = "VERLIN_REWARD_VAR";

/// `events/FortuneHunters`: Verlin's Messenger's protection buff, once a
/// day.
///
/// Java quirks kept:
/// - The buff reopens 24 hours after it was taken, not at the daily reset.
pub struct FortuneHunters;

impl QuestScript for FortuneHunters {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "FortuneHunters"
    }
    fn html_dir(&self) -> &'static str {
        "events/FortuneHunters"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &VERLINS_MESSENGER
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &VERLINS_MESSENGER
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("9034-01.html".to_string())
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "buff" {
            return None;
        }
        let now = commons::util::now_millis();
        if player_var_long(ctx, VERLIN_REWARD_VAR) - now > 0 {
            return Some("9034-02.html".to_string());
        }
        crate::game_loop::helpers::set_player_var(
            ctx.world,
            ctx.player,
            VERLIN_REWARD_VAR,
            (now + 86_400_000).to_string(),
        );
        if let Some(skill) = crate::game_loop::skills::skill_by_id(ctx.world, 59853, 1) {
            crate::game_loop::skills::cast::trigger_cast(ctx.world, ctx.npc, ctx.player, skill);
        }
        None
    }
}

/// Sibi, the Balthus Knights' Supply Officer.
const SIBI: [i32; 1] = [34262];

/// `events/BalthusFestival`: Sibi's supply box and shop, and the lottery
/// window at login. The lottery is `game_loop/events/balthus.rs`.
///
/// Java quirks kept:
/// - The script registers whatever the dates, so the supply box answers
///   whenever Sibi stands.
/// - The box is taken from level 65 (the lottery's level), not the 20 its
///   page names, and a fee short is answered with the page that says the
///   player is no Balthus Knight.
/// - The next box comes at the next 06:30, however soon that is.
pub struct BalthusFestival;

impl QuestScript for BalthusFestival {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "BalthusFestival"
    }
    fn html_dir(&self) -> &'static str {
        "events/BalthusFestival"
    }
    fn start_npcs(&self) -> &[i32] {
        &SIBI
    }
    fn talk_npcs(&self) -> &[i32] {
        &SIBI
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &SIBI
    }
    fn handles_global_events(&self) -> bool {
        true
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let html = ctx.get_htm("34262.htm");
        let pkt = crate::network::server_packets::npc_html_message_sized(ctx.npc, 0, &html, 1);
        crate::game_loop::helpers::send_to_client(ctx.world, ctx.client_id, pkt);
        None
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        use crate::game_loop::events::balthus;
        match event {
            "34262-1.htm" => {
                if ctx.world.balthus.daily_supply_item.is_some() {
                    Some("34262-1.htm".to_string())
                } else {
                    Some("34262-1b.htm".to_string())
                }
            }
            "34262-shop.htm" => Some(event.to_string()),
            "giveSupplyBox" => {
                let b = &ctx.world.balthus;
                let Some((item, count)) = b.daily_supply_item else {
                    return Some("34262-1b.htm".to_string());
                };
                let fee = b.daily_supply_fee_item;
                if ctx.player_level() < b.minimum_level {
                    return Some("34262-2.htm".to_string());
                }
                let now = commons::util::now_millis();
                if player_var_long(ctx, balthus::BAG_VAR) > now {
                    return Some("34262-3.htm".to_string());
                }
                if let Some((fee_id, fee_count)) = fee {
                    let inv = crate::game_loop::character::inventory::count_of(
                        ctx.world, ctx.player, fee_id,
                    );
                    if inv < fee_count
                        || !crate::game_loop::character::inventory::destroy_item_by_item_id(
                            ctx.world,
                            ctx.client_id,
                            ctx.player,
                            fee_id,
                            fee_count,
                            true,
                        )
                    {
                        return Some("34262-2.htm".to_string());
                    }
                }
                ctx.give_items(item, count);
                let next = commons::cron::SchedulingPattern::parse("30 6 * * *")
                    .and_then(|p| p.next_after(now))
                    .unwrap_or(0);
                crate::game_loop::helpers::set_player_var(
                    ctx.world,
                    ctx.player,
                    balthus::BAG_VAR,
                    next.to_string(),
                );
                None
            }
            _ => None,
        }
    }
    fn on_login(&self, ctx: &mut QuestCtx) {
        crate::game_loop::events::balthus::on_login(ctx.world, ctx.client_id, ctx.player);
    }
}

/// `events/GoldenWheel`: the payback event's login hook. The manager and
/// its other listeners are `game_loop/events/golden_wheel.rs`.
pub struct GoldenWheel;

impl QuestScript for GoldenWheel {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "GoldenWheel"
    }
    fn html_dir(&self) -> &'static str {
        "events/GoldenWheel"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn handles_global_events(&self) -> bool {
        true
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_login(&self, ctx: &mut QuestCtx) {
        crate::game_loop::events::golden_wheel::on_login(ctx.world, ctx.client_id, ctx.player);
    }
}

/// `events/BlackCoupon`: the restore records' login hook. The manager is
/// `game_loop/events/black_coupon.rs`; logout is in the save path.
pub struct BlackCoupon;

impl QuestScript for BlackCoupon {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "BlackCoupon"
    }
    fn html_dir(&self) -> &'static str {
        "events/BlackCoupon"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn handles_global_events(&self) -> bool {
        true
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_login(&self, ctx: &mut QuestCtx) {
        crate::game_loop::events::black_coupon::on_login(ctx.world, ctx.player);
    }
}

/// `events/SecretShop`: in period, the top rewards at login. The manager is
/// `game_loop/events/secret_shop.rs`, started and stopped with the event.
pub struct SecretShop;

impl QuestScript for SecretShop {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "SecretShop"
    }
    fn html_dir(&self) -> &'static str {
        "events/SecretShop"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn handles_global_events(&self) -> bool {
        true
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_login(&self, ctx: &mut QuestCtx) {
        crate::game_loop::events::secret_shop::on_login(
            ctx.world,
            ctx.player,
            commons::util::now_millis(),
        );
    }
}

/// `events/CrossEvent`: the board's restore and, in period, its window at
/// login. The manager is `game_loop/events/cross_event.rs`.
pub struct CrossEvent;

impl QuestScript for CrossEvent {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "CrossEvent"
    }
    fn html_dir(&self) -> &'static str {
        "events/CrossEvent"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn handles_global_events(&self) -> bool {
        true
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_login(&self, ctx: &mut QuestCtx) {
        crate::game_loop::events::cross_event::on_login(ctx.world, ctx.client_id, ctx.player);
    }
}
