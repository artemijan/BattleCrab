//! `instances/LeonasDungeon`: Leona Blackbird's dungeon (template 236).
//!
//! - The event NPC (15985) sends a party in; a GM may go alone.
//! - Inside, Leona (34357) hands out her weapon (the gun to a Sylph, the
//!   spear to anyone else), turns its wielder into her likeness, and sells
//!   her blessings for 50,000 adena: nine buffs and her XP Blessing at a
//!   random level from 1 to 4.
//! - Choosing a difficulty spawns that wave and locks the choice for a
//!   minute. The first choice starts the run: 30 minutes on the clock, the
//!   "Time left" window, the area's event trigger, Leona's display effect,
//!   and 60 ranking points a minute for everyone inside
//!   ([`crate::game_loop::events::leonas_dungeon`]).
//! - Leaving closes the window, ends a transformation, takes every effect
//!   off and takes Leona's weapon out of the right hand.
//!
//! # Java quirks kept
//!
//! - A party is entered member by member, and a member out of range is
//!   named but entered anyway.
//! - Changing the difficulty despawns the previous wave; choosing the
//!   current one again (its button is hidden, not refused) despawns and
//!   respawns it.
//! - The area's zone (18108866) does not exist, so its buff and debuff never
//!   land. As written, a creature outside an instance, or one that is not a
//!   player, would take the debuff.
//! - The "Time left" window sent on leaving is shown with zero time, not
//!   hidden.
//! - The transformation is the player's own cast of 48634, through the
//!   regular cast start.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets;

const LEONA: i32 = 34357;
/// `events/LeonasDungeonEvent`'s NPC, whose page offers the entry.
const EVENT_NPC: i32 = 15985;

const LEONA_WEAPON_SPEAR: i32 = 97508;
const LEONA_WEAPON_GUN: i32 = 97509;

const FORCE_BUFF: (i32, i32) = (4647, 4);
const FORCE_DEBUFF: (i32, i32) = (48403, 2);
const XP_BLESSING: i32 = 48836;
const LEONA_BUFFS: [(i32, i32); 10] = [
    (48640, 4), // Focus
    (48641, 4), // Death Whisper
    (48643, 3), // Haste
    (48645, 4), // Might
    (48647, 4), // Shield
    (48649, 3), // Wind Walk
    (48651, 3), // Berserker Spirit
    (48652, 2), // HP Recovery
    (48653, 2), // MP Recovery
    (XP_BLESSING, 1),
];
const TRANSFORM_SKILL: i32 = 48634;

const EVENT_TRIGGER_LEONAS_AREA: i32 = 18108866;
const TEMPLATE_ID: i32 = 236;

/// `NpcStringId.TIME_LEFT`.
const TIME_LEFT: i32 = 1811302;
const ADENA: i32 = 57;
const BUFF_PRICE: i64 = 50_000;

const DIFFICULTY: &str = "INSTANCE_DIFFICULTY";
const LOCK_TIME: &str = "INSTANCE_DIFFICULTY_LOCK_TIME";
const PLAYER_ENTER: &str = "PlayerEnter";
const RUNNING: &str = "Leona_Running";
/// The `RankingPointTask` fixed-rate task.
const RANKING_POINTS: &str = "RANKING_POINTS";

fn message(ctx: &QuestCtx, player: i32, text: &str) {
    if let Some(client) = crate::game_loop::helpers::client_for_player(ctx.world, player) {
        crate::game_loop::helpers::send_message(ctx.world, client, text);
    }
}

fn holds(ctx: &QuestCtx, item_id: i32) -> bool {
    crate::game_loop::character::inventory::count_of(ctx.world, ctx.player, item_id) > 0
}

/// `getInventory().isItemEquipped(itemId)`.
fn is_equipped(ctx: &QuestCtx, item_id: i32) -> bool {
    ctx.world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&ctx.player)
        .is_some_and(|inv| inv.equipped_items().iter().any(|i| i.item_id == item_id))
}

/// The page that offers each event.
fn page_offers(ctx: &QuestCtx, event: &str) -> bool {
    if event == "enterInstance" {
        ctx.npc_id == EVENT_NPC
    } else {
        ctx.npc_id == LEONA
    }
}

/// `enterInstance`.
fn enter(ctx: &mut QuestCtx) {
    let (player, npc) = (ctx.player, ctx.npc);
    if let Some(members) = ctx.party_members() {
        for member in members {
            let near = crate::geo::distance::distance_3d(ctx.world, member, npc)
                .is_some_and(|d| d < 1000.0);
            if !near {
                let name =
                    crate::game_loop::helpers::player_name(ctx.world, member).unwrap_or_default();
                message(ctx, player, &format!("Player {name} must go closer."));
            }
            if member == player {
                ctx.enter_instance(TEMPLATE_ID);
            } else {
                crate::game_loop::space::instances::enter_instance(ctx.world, member, TEMPLATE_ID);
            }
        }
    } else if crate::game_loop::helpers::is_gm(ctx.world, player) {
        ctx.enter_instance(TEMPLATE_ID);
        message(
            ctx,
            player,
            "SYS: You have entered as GM/Admin to Leona Dungeon.",
        );
    } else {
        message(ctx, player, "You must come with a party.");
    }
}

/// `setDifficulty`: the page without the current difficulty's button.
fn difficulty_page(ctx: &mut QuestCtx, instance: i32) -> Option<String> {
    let difficulty = ctx.instance_param(instance, DIFFICULTY);
    if difficulty == 0 {
        return Some("setDifficulty.htm".to_string());
    }
    let mut html = ctx.get_htm("setDifficulty.htm");
    let label = match difficulty {
        1 => Some("Low"),
        2 => Some("Medium"),
        3 => Some("High"),
        _ => None,
    };
    if let Some(label) = label {
        let button = format!(
            "<Button ALIGN=LEFT ICON=\"NORMAL\" action=\"bypass -h Script LeonasDungeon setDifficulty{difficulty}\">Difficulty - {label}</Button>"
        );
        html = html.replace(&button, "");
    }
    let (player, npc) = (ctx.player, ctx.npc);
    crate::game_loop::helpers::send_to_player(
        ctx.world,
        player,
        server_packets::npc_html_message(npc, &html),
    );
    None
}

/// `getBuff`.
fn get_buff(ctx: &mut QuestCtx) {
    let (player, npc) = (ctx.player, ctx.npc);
    let adena = crate::game_loop::character::inventory::count_of(ctx.world, player, ADENA);
    if adena < BUFF_PRICE {
        message(ctx, player, "You have not enough adena.");
        return;
    }
    let Some(client) = crate::game_loop::helpers::client_for_player(ctx.world, player) else {
        return;
    };
    if !crate::game_loop::character::inventory::destroy_item_by_item_id(
        ctx.world, client, player, ADENA, BUFF_PRICE, true,
    ) {
        return;
    }
    for (skill, level) in LEONA_BUFFS {
        let level = if skill == XP_BLESSING {
            1 + ctx.world.roll(4)
        } else {
            level
        };
        ctx.apply_skill_effects(skill, level, npc, player);
    }
}

/// `getTransform`: the player casts Leona's transformation.
fn get_transform(ctx: &mut QuestCtx) -> Option<String> {
    if !is_equipped(ctx, LEONA_WEAPON_SPEAR) && !is_equipped(ctx, LEONA_WEAPON_GUN) {
        return Some("notWeapon.htm".to_string());
    }
    let player = ctx.player;
    let client = crate::game_loop::helpers::client_for_player(ctx.world, player)?;
    let skill = crate::game_loop::skills::skill_by_id(ctx.world, TRANSFORM_SKILL, 1)?;
    crate::game_loop::skills::cast::start_casting(ctx.world, client, player, &skill, player);
    None
}

/// `getWeapon`.
fn get_weapon(ctx: &mut QuestCtx) -> Option<String> {
    if holds(ctx, LEONA_WEAPON_GUN) || holds(ctx, LEONA_WEAPON_SPEAR) {
        return Some("haveWeapon.htm".to_string());
    }
    let sylph = crate::game_loop::helpers::player_race(ctx.world, ctx.player)
        == Some(crate::enums::Race::Sylph);
    let weapon = if sylph {
        LEONA_WEAPON_GUN
    } else {
        LEONA_WEAPON_SPEAR
    };
    ctx.give_items(weapon, 1);
    Some("gotWeapon.htm".to_string())
}

/// `setDifficulty1` to `setDifficulty3`.
fn set_difficulty(ctx: &mut QuestCtx, instance: i32, chosen: i64) {
    let previous = ctx.instance_param(instance, DIFFICULTY);
    ctx.set_instance_param(instance, DIFFICULTY, chosen);
    let lock = ctx.world.now_millis() + 60_000;
    ctx.set_instance_param(instance, LOCK_TIME, lock);
    ctx.despawn_instance_group(instance, &format!("Mobs_{previous}"));
    ctx.spawn_instance_group(instance, &format!("MOBS_{chosen}"));
    if ctx.instance_param(instance, PLAYER_ENTER) == 0 {
        ctx.set_instance_param(instance, PLAYER_ENTER, 1);
        crate::game_loop::space::instances::set_duration(ctx.world, instance, 30);
        start_event(ctx, instance);
    }
}

/// `startEvent`.
fn start_event(ctx: &mut QuestCtx, instance: i32) {
    let (player, npc) = (ctx.player, ctx.npc);
    ctx.set_instance_param(instance, RUNNING, 1);
    let remaining = crate::game_loop::space::instances::remaining_ms(ctx.world, instance);
    let window = server_packets::ex_send_ui_event(
        player,
        false,
        false,
        (remaining / 1000) as i32,
        0,
        TIME_LEFT,
    );
    crate::game_loop::space::instances::broadcast_to_instance(ctx.world, instance, &window);
    crate::game_loop::space::instances::broadcast_to_instance(
        ctx.world,
        instance,
        &crate::network::enter_world::event_trigger(EVENT_TRIGGER_LEONAS_AREA, true),
    );
    if ctx.npc_id == LEONA {
        ctx.npc_set_display_effect(npc, 2);
    }
    ctx.start_quest_timer_for(RANKING_POINTS, 60_000, npc, 0, true);
}

/// `instances/LeonasDungeon/LeonasDungeon`.
pub struct LeonasDungeon;

impl QuestScript for LeonasDungeon {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "LeonasDungeon"
    }
    fn html_dir(&self) -> &'static str {
        "instances/LeonasDungeon"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LEONA]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[LEONA]
    }
    fn enter_zone_ids(&self) -> &[i32] {
        &[EVENT_TRIGGER_LEONAS_AREA]
    }
    fn instance_template_ids(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !page_offers(ctx, event) {
            return None;
        }
        let instance = ctx.player_instance();
        match event {
            "enterInstance" => enter(ctx),
            "setDifficulty" if instance != 0 => return difficulty_page(ctx, instance),
            "getBuff" if instance != 0 => get_buff(ctx),
            "getTransform" if instance != 0 => return get_transform(ctx),
            "getWeapon" if instance != 0 => return get_weapon(ctx),
            "setDifficulty1" if instance != 0 => set_difficulty(ctx, instance, 1),
            "setDifficulty2" if instance != 0 => set_difficulty(ctx, instance, 2),
            "setDifficulty3" if instance != 0 => set_difficulty(ctx, instance, 3),
            "exitInstance" if instance != 0 => {
                let player = ctx.player;
                ctx.eject_player(instance, player);
            }
            _ => {}
        }
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event != RANKING_POINTS {
            return;
        }
        let instance = ctx.npc_instance();
        for member in ctx.instance_players(instance) {
            crate::game_loop::events::leonas_dungeon::add_points_for_player(ctx.world, member, 60);
        }
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let instance = ctx.npc_instance();
        if instance == 0 {
            return None;
        }
        if ctx.instance_param(instance, LOCK_TIME) > ctx.world.now_millis() {
            return Some("34357-03.htm".to_string());
        }
        if ctx.instance_param(instance, PLAYER_ENTER) != 0 {
            Some("34357-02.htm".to_string())
        } else {
            Some("34357-01.htm".to_string())
        }
    }

    fn on_enter_zone(&self, ctx: &mut QuestCtx, creature: i32, _zone_id: i32) {
        let inside = crate::game_loop::helpers::instance_of(ctx.world, creature) != 0;
        let (skill, level) = if inside && ctx.player == creature {
            FORCE_BUFF
        } else {
            FORCE_DEBUFF
        };
        ctx.apply_skill_effects(skill, level, creature, creature);
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32) {
        let running = ctx.instance_param(instance_id, RUNNING) != 0;
        let remaining = crate::game_loop::space::instances::remaining_ms(ctx.world, instance_id);
        if remaining > 0 && running {
            ctx.send_ui_event(false, false, (remaining / 1000) as i32, 0, TIME_LEFT);
        }
    }

    fn on_instance_leave(&self, ctx: &mut QuestCtx, _instance_id: i32) {
        let player = ctx.player;
        ctx.send_ui_event(false, false, 0, 0, TIME_LEFT);
        if ctx.is_transformed() {
            crate::game_loop::admin::transforms::remove_transform(ctx.world, player);
        }
        crate::game_loop::skills::effects::expire_active_buffs(ctx.world, player);
        let rhand = ctx
            .world
            .objects
            .get_component::<crate::model::inventory::Inventory>(&player)
            .and_then(|inv| inv.paperdoll_item(crate::model::inventory::PaperdollSlot::RHand))
            .map(|item| (item.object_id, item.item_id));
        let Some((item_oid, item_id)) = rhand else {
            return;
        };
        if (item_id == LEONA_WEAPON_SPEAR || item_id == LEONA_WEAPON_GUN)
            && let Some(client) = crate::game_loop::helpers::client_for_player(ctx.world, player)
        {
            crate::game_loop::items::unequip_if_worn(ctx.world, client, player, item_oid);
        }
    }

    fn on_instance_destroy(&self, ctx: &mut QuestCtx, instance_id: i32) {
        if let Some(leona) = ctx.instance_npc(instance_id, LEONA) {
            ctx.cancel_timer(RANKING_POINTS, leona, 0);
        }
    }
}
