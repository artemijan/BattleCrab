//! Saving Santa, `events/SavingSanta`: Thomas D. Turkey holds Santa, and four
//! wins over him at scissors, rock and paper set Santa free, who then visits
//! the fighters; and Santa's helpers trade ornaments for trees and hats.
//!
//! F262, what Java had wrong here:
//! - An event that began while the server ran registered none of its NPCs.
//! - The visits read and wrote the variables of a player who was not there,
//!   which threw an exception, so Santa never came to anyone new.
//! - The turkey's lines from the first lost round on were one off.
//! - The weapon page opened to whoever had no ticket, and refused who had both
//!   kinds; a jackpot ticket also got an `incorrect item count`; and a
//!   hand-made bypass threw one for a weapon that is not there.
//! - Whoever won after the turkey had already left was paid again, with
//!   another sled.
//! - Nobody heard why the 50,000 Adena hat did not come.
//!
//! Java's `onAggroRangeEnter` line (`NPC_STRINGS[8]`, "I guess you came to
//! rescue Santa") never runs: the script registers no aggro-range id, and the
//! turkey is a Folk with no aggro range (the script's own FIXME). Datapack as
//! written, so the port has no such line either.

use super::seasonal_events::{self, pay};

use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{self, player};
use crate::game_loop::mail::in_peace_zone;
use crate::game_loop::net::broadcast::broadcast_from;
use crate::game_loop::quests::{QuestCtx, QuestScript, timers};
use crate::game_loop::skills::effects::maybe_buff_level;
use crate::model::inventory::ItemInstance;
use crate::network::server_packets::{self, sm_ids};
use crate::world::World;

/// `ChatType.NPC_SHOUT`.
const NPC_SHOUT: i32 = 23;

const NAME: &str = "SavingSanta";

const SANTA_TRAINEE: i32 = 31863;
const SPECIAL_TREE: i32 = 13007;
const HOLIDAY_SANTA: i32 = 104;
const HOLIDAY_SLED: i32 = 105;
const THOMAS: i32 = 13183;
const THOMAS_AT: (i32, i32, i32, i32) = (117_935, -126_003, -2585, 54_625);

const TREE_ITEMS: [(i32, i64); 4] = [(5556, 4), (5557, 4), (5558, 10), (5559, 1)];
const TREE: i32 = 5560;
const SPECIAL_TREE_ITEM: i32 = 5561;
const SANTAS_HAT: i32 = 7836;
const SAVING_SANTA_HAT: i32 = 20100;
const SAVING_SANTA_HAT_PRICE: i64 = 50_000;
const PRESENT: i32 = 20101;
const JACKPOT_PRESENT: i32 = 20102;
const WEAPON_TICKET: i32 = 20107;
const JACKPOT_WEAPON_TICKET: i32 = 20108;
const WEAPONS: [i32; 14] = [
    14621, 14622, 14625, 14623, 14624, 14630, 14631, 14628, 14627, 14626, 14674, 14632, 14634,
    14633,
];

const ATTACK_TURKEY: (i32, i32) = (6116, 1);
/// Scissors, rock and paper at levels 1 to 3, as the player's are.
const TURKEYS_CHOICE: i32 = 6100;
const PLAYERS_CHOICE: i32 = 23019;
/// What the hat casts for the three.
const HAT_SKILLS: std::ops::RangeInclusive<i32> = 21014..=21016;
const WINS: i32 = 23022;
const RESET_WINS: i32 = 23023;
const STUPID_TURKEYS_MISTAKE: i32 = 23018;
const HOLIDAY_FESTIVAL: i32 = 23017;
const SPECIAL_TREE_RECOVERY: i32 = 2139;

// NpcString ids: the first six are said while he waits for a challenge.
const IT_S_HURTING: i32 = 1_800_718;
const THOSE_OF_YOU_WHO_LOST_GO_AWAY: i32 = 1_800_724;
const AH_OKAY: i32 = 1_800_727;
const STOP_IT_NO_MORE: i32 = 1_800_731;
const I_HAVE_TO_RELEASE_SANTA: i32 = 1_800_732;
const OH_I_M_BORED: i32 = 1_800_734;
const OH_HO_HO_HAPPY_HOLIDAYS: i32 = 1_800_736;
const THANK_YOU_FOR_RESCUING_ME: i32 = 1_800_740;
const I_HAVE_A_GIFT_FOR_S1: i32 = 1_800_742;
const I_HOPE_YOU_LIKE_THE_GIFT: i32 = 1_800_743;
const PERHAPS_A_BIG_PRESENT: i32 = 1_800_744;
const MANY_BLESSINGS_TO_S1_WHO_SAVED_ME: i32 = 1_800_747;

const LAST_SANTA_REWARD: &str = "LAST_SANTA_REWARD";
const BETWEEN_VISITS_MS: i64 = 12 * 3_600_000;

#[derive(Debug)]
pub struct SavingSantaState {
    santa_free: bool,
    /// The next present is the big one.
    jackpot: bool,
    /// The turkey has challenged and not yet shown his hand.
    open_for_challenge: bool,
    /// What he is about to show.
    choice: i32,
    thomas: i32,
    /// Account → when Santa last came.
    visited: std::collections::HashMap<String, i64>,
}

impl Default for SavingSantaState {
    fn default() -> Self {
        Self {
            santa_free: true,
            jackpot: false,
            open_for_challenge: false,
            choice: 0,
            thomas: 0,
            visited: Default::default(),
        }
    }
}

#[cfg(test)]
impl SavingSantaState {
    pub(crate) fn is_open(&self) -> bool {
        self.open_for_challenge
    }
    pub(crate) fn set_choice(&mut self, choice: i32) {
        self.choice = choice;
    }
}

/// `startEvent`: the trees heal and the turkey comes.
pub(crate) fn start(world: &mut World) {
    timers::add(world, NAME, "SpecialTreeHeal", 5000, 0, 0, false);
    timers::add(world, NAME, "ThomasQuest", 1000, 0, 0, false);
}

pub struct SavingSanta;

impl SavingSanta {
    fn announce(ctx: &QuestCtx, message: i16) {
        let packet = server_packets::system_message_with(message, &[]);
        ctx.world.broadcast_to_all_online(&packet);
    }

    fn thomas_comes(ctx: &mut QuestCtx) {
        ctx.add_timer("ThomasQuest", 14_400_000, 0, 0);
        let Some(thomas) = ctx.add_spawn(THOMAS, THOMAS_AT, false, 1_800_000, 0) else {
            return;
        };
        Self::announce(ctx, sm_ids::THOMAS_D_TURKEY_HAS_APPEARED_PLEASE_SAVE_SANTA);
        ctx.world.saving_santa.thomas = thomas;
        ctx.world.saving_santa.santa_free = false;
        ctx.add_timer("ThomasCast1", 15_000, 0, 0);
    }

    /// His challenge, then his hand, while he stands.
    fn thomas_plays(ctx: &mut QuestCtx, challenge: bool) {
        let thomas = ctx.world.saving_santa.thomas;
        if ctx.is_oid_dead(thomas) {
            if !ctx.world.saving_santa.santa_free {
                Self::announce(
                    ctx,
                    sm_ids::YOU_DID_NOT_RESCUE_SANTA_AND_THOMAS_D_TURKEY_HAS_DISAPPEARED,
                );
                ctx.world.saving_santa.open_for_challenge = false;
            }
            return;
        }
        if challenge {
            ctx.world.saving_santa.open_for_challenge = true;
            ctx.add_timer("ThomasCast2", 4000, 0, 0);
            ctx.npc_do_cast(thomas, thomas, ATTACK_TURKEY);
        } else {
            ctx.add_timer("ThomasCast1", 13_000, 0, 0);
            let choice = ctx.roll(3) + 1;
            ctx.world.saving_santa.choice = choice;
            ctx.npc_do_cast(thomas, thomas, (TURKEYS_CHOICE, choice));
        }
        let line = IT_S_HURTING + ctx.roll(6);
        ctx.npc_say_known_of(thomas, line);
    }

    /// `pl` beat him for the fourth time.
    fn santa_is_free(ctx: &mut QuestCtx, winner: i32) {
        Self::announce(
            ctx,
            sm_ids::YOU_HAVE_DEFEATED_THOMAS_D_TURKEY_AND_RESCUED_SANTA,
        );
        let line = I_HAVE_TO_RELEASE_SANTA + ctx.roll(2);
        ctx.npc_say_known_of(ctx.npc, line);
        ctx.add_timer("SantaSpawn", 120_000, 0, 0);
        ctx.retarget(winner);
        if let Some(sled) = ctx.add_spawn(HOLIDAY_SLED, THOMAS_AT, false, 12_000, 0) {
            let packet = server_packets::npc_say_param_typed(
                sled,
                HOLIDAY_SLED,
                NPC_SHOUT,
                MANY_BLESSINGS_TO_S1_WHO_SAVED_ME,
                &ctx.player_name(),
            );
            broadcast_from(ctx.world, sled, &packet);
            ctx.npc_say_known_of(sled, OH_HO_HO_HAPPY_HOLIDAYS);
            ctx.add_timer("SledAnimation", 7000, sled, 0);
        }
        let jackpot = ctx.roll(100) > 90;
        if jackpot {
            ctx.world.saving_santa.jackpot = true;
        }
        ctx.give_items(if jackpot { JACKPOT_PRESENT } else { PRESENT }, 1);
        ctx.world.saving_santa.santa_free = true;
        ctx.delete_npc();
    }

    /// Santa comes to whoever is fighting, once in twelve hours.
    fn visits(ctx: &mut QuestCtx) {
        if !ctx.world.saving_santa.santa_free {
            return;
        }
        ctx.add_timer("SantaSpawn", 120_000, 0, 0);
        let now = ctx.world.now_millis();
        let online: Vec<i32> = ctx.world.in_game_player_oids().collect();
        for oid in online {
            let Some(p) = player(ctx.world, oid) else {
                continue;
            };
            let (account, flying) = (p.account.clone(), p.is_flying());
            if p.level < 20
                || flying
                || !crate::game_loop::combat::has_attack_stance(ctx.world, oid)
                || in_peace_zone(ctx.world, oid)
            {
                continue;
            }
            ctx.retarget(oid);
            let visited = ctx.world.saving_santa.visited.get(&account).copied();
            let last = visited.or_else(|| ctx.player_var(LAST_SANTA_REWARD)?.parse().ok());
            if last.is_some_and(|at| now - at < BETWEEN_VISITS_MS) {
                continue;
            }
            let Some((px, py, pz, _)) = ctx.npc_location(oid) else {
                continue;
            };
            let x = px + if ctx.roll(2) == 0 { -50 } else { 50 };
            let y = py + if ctx.roll(2) == 0 { -50 } else { 50 };
            let heading =
                crate::model::movement::calculate_heading(f64::from(px - x), f64::from(py - y));
            let Some(santa) = ctx.add_spawn(HOLIDAY_SANTA, (x, y, pz, heading), false, 30_000, 0)
            else {
                continue;
            };
            ctx.world.saving_santa.visited.insert(account, now);
            ctx.set_player_var(LAST_SANTA_REWARD, &now.to_string());
            ctx.add_timer("SantaRewarding0", 500, santa, oid);
        }
    }

    /// The Special Holiday Tree mends whoever stands at it.
    fn trees_heal(ctx: &mut QuestCtx) {
        ctx.add_timer("SpecialTreeHeal", 9000, 0, 0);
        for tree in ctx.world.npcs_with_id(SPECIAL_TREE).to_vec() {
            let Some((x, y, ..)) = ctx.npc_location(tree) else {
                continue;
            };
            for near in ctx.visible_players(tree, 100) {
                if ctx
                    .npc_location(near)
                    .is_some_and(|(px, py, ..)| (px - x).abs() < 60 && (py - y).abs() < 60)
                {
                    ctx.apply_skill_effects(SPECIAL_TREE_RECOVERY, 1, tree, near);
                }
            }
        }
    }

    /// What the trade asks, what there is of it, and the button if it is
    /// enough.
    fn offer(ctx: &QuestCtx, title: &str, icon: &str, asked: &[(i32, i64)], buy: &str) -> String {
        let mut rows = String::new();
        let mut enough = true;
        for &(item, count) in asked {
            let held = ctx.quest_items_count(item);
            let mark = if held >= count {
                "<font color=0FF000>OK</font>"
            } else {
                enough = false;
                "<font color=8ae2ffb>NO</font>"
            };
            let name = ctx.item_name(item);
            rows += &format!(
                "<tr><td>{name}</td><td width=40>{held}</td><td width=40>{mark}</td></tr>"
            );
        }
        let end = if enough {
            format!(
                "<table width=260><tr><td><center><button value=\"Get the {}\" action=\"bypass -h Script SavingSanta {buy}\" width=110 height=20 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></center></td></tr></table>",
                if buy.ends_with("Tree") { "tree" } else { "hat" }
            )
        } else {
            "<br><br><center>You do not have enough items.</center>".to_string()
        };
        format!(
            "<html><title>Christmas Event</title><body><br><br><table width=260><tr><td><font color=LEVEL>{title}</font></td><td width=40><img src=\"{icon}\" width=32 height=32></td><td width=40></td></tr></table><br><br><table width=260>{rows}</table>{end}</body></html>"
        )
    }

    fn trade(ctx: &mut QuestCtx, asked: &[(i32, i64)], item: i32) {
        ctx.play_sound("ItemSound.quest_middle");
        if asked
            .iter()
            .any(|&(id, count)| ctx.quest_items_count(id) < count)
        {
            ctx.send_sm(sm_ids::INCORRECT_ITEM_COUNT_2);
            return;
        }
        for &(id, count) in asked {
            inventory::destroy_item_by_item_id(ctx.world, ctx.player, id, count);
        }
        ctx.give_items(item, 1);
    }

    /// `weapon_1` to `weapon_14`: +10 for the jackpot's ticket, +4 to +16 for
    /// the other.
    fn weapon(ctx: &mut QuestCtx, number: &str) -> Option<String> {
        let weapon = number
            .parse::<usize>()
            .ok()
            .and_then(|n| WEAPONS.get(n.checked_sub(1)?).copied())?;
        let (ticket, enchant) = if ctx.quest_items_count(JACKPOT_WEAPON_TICKET) > 0 {
            (JACKPOT_WEAPON_TICKET, 10)
        } else if ctx.quest_items_count(WEAPON_TICKET) > 0 {
            (WEAPON_TICKET, 4 + ctx.roll(13))
        } else {
            return Some("savingsanta-noweapon.htm".to_string());
        };
        inventory::destroy_item_by_item_id(ctx.world, ctx.player, ticket, 1);
        let item = ItemInstance::detached(0, weapon, 1, enchant);
        let client_id = helpers::client_for_player(ctx.world, ctx.player)?;
        inventory::give_item_with_earned_message_carrying(
            ctx.world, client_id, ctx.player, weapon, 1, &item,
        );
        None
    }
}

impl QuestScript for SavingSanta {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        NAME
    }
    fn html_dir(&self) -> &'static str {
        "events/SavingSanta"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SANTA_TRAINEE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SANTA_TRAINEE]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[SANTA_TRAINEE, THOMAS, HOLIDAY_SANTA, HOLIDAY_SLED]
    }
    fn skill_see_npcs(&self) -> &[i32] {
        &[THOMAS]
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &[THOMAS]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.npc_id == SANTA_TRAINEE).then(|| "savingsanta.htm".to_string())
    }

    /// A hat's scissors, rock or paper against the turkey.
    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, _level: i32, _targets: &[i32]) {
        if ctx.world.saving_santa.open_for_challenge && HAT_SKILLS.contains(&skill_id) {
            let choice = skill_id - HAT_SKILLS.start() + 1;
            ctx.cast_visual_at(ctx.player, ctx.player, PLAYERS_CHOICE, choice, 3000, 1);
            ctx.apply_skill_effects(PLAYERS_CHOICE, choice, ctx.player, ctx.player);
        }
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, skill_id: i32) {
        if skill_id != TURKEYS_CHOICE {
            return;
        }
        ctx.world.saving_santa.open_for_challenge = false;
        for pl in ctx.visible_players(ctx.npc, 600) {
            let Some(shown) = maybe_buff_level(ctx.world, pl, PLAYERS_CHOICE) else {
                continue;
            };
            match (shown - ctx.world.saving_santa.choice).rem_euclid(3) {
                0 => ctx.npc_say_known_of(ctx.npc, OH_I_M_BORED),
                2 => {
                    let line = THOSE_OF_YOU_WHO_LOST_GO_AWAY + ctx.roll(2);
                    ctx.npc_say_known_of(ctx.npc, line);
                    ctx.cast_visual_at(pl, pl, RESET_WINS, 1, 3000, 1);
                    ctx.stop_skill_effects(pl, WINS);
                }
                _ => {
                    let wins = maybe_buff_level(ctx.world, pl, WINS).unwrap_or(0) + 1;
                    ctx.cast_visual_at(pl, pl, WINS, wins, 3000, 1);
                    ctx.apply_skill_effects(WINS, wins, pl, pl);
                    match wins {
                        1 | 2 => {
                            // J, fixed: Java's `NPC_STRINGS[10 + rnd(4)]` is
                            // one off (its array lacks 1800730); the four
                            // lines its comment names are 1800727..=1800730.
                            let line = AH_OKAY + ctx.roll(4);
                            ctx.npc_say_known_of(ctx.npc, line);
                        }
                        3 => {
                            ctx.apply_skill_effects(STUPID_TURKEYS_MISTAKE, 1, pl, pl);
                            ctx.npc_say_known_of(ctx.npc, STOP_IT_NO_MORE);
                        }
                        4 => {
                            Self::santa_is_free(ctx, pl);
                            return;
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if !ctx.world.long_time_events.is_event_period(NAME) {
            return;
        }
        match event {
            "ThomasQuest" => Self::thomas_comes(ctx),
            "ThomasCast1" => Self::thomas_plays(ctx, true),
            "ThomasCast2" => Self::thomas_plays(ctx, false),
            "SledAnimation" => ctx.npc_social_action(ctx.npc, 1),
            "SpecialTreeHeal" => Self::trees_heal(ctx),
            "SantaSpawn" => Self::visits(ctx),
            "SantaRewarding0" => {
                ctx.add_timer("SantaRewarding1", 9500, ctx.npc, ctx.player);
                ctx.npc_social_action(ctx.npc, 3);
            }
            "SantaRewarding1" => {
                ctx.add_timer("SantaRewarding2", 5000, ctx.npc, ctx.player);
                ctx.npc_social_action(ctx.npc, 1);
                ctx.npc_say_known_of(ctx.npc, THANK_YOU_FOR_RESCUING_ME);
            }
            "SantaRewarding2" => {
                ctx.add_timer("SantaRewarding3", 5000, ctx.npc, ctx.player);
                let name = ctx.player_name();
                // `npc.broadcastPacket(iHaveAGift)`: every known player.
                crate::game_loop::npc::say::npc_say_known_param(
                    ctx.world,
                    ctx.npc,
                    I_HAVE_A_GIFT_FOR_S1,
                    Some(&name),
                );
            }
            "SantaRewarding3" => {
                ctx.npc_social_action(ctx.npc, 2);
                if std::mem::take(&mut ctx.world.saving_santa.jackpot) {
                    ctx.npc_say_known_of(ctx.npc, PERHAPS_A_BIG_PRESENT);
                    ctx.give_items(JACKPOT_PRESENT, 1);
                } else {
                    ctx.npc_say_known_of(ctx.npc, I_HOPE_YOU_LIKE_THE_GIFT);
                    ctx.give_items(PRESENT, 1);
                }
            }
            _ => {}
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        const TREE_ICON: &str = "Icon.etc_x_mas_tree_i00";
        const HAT_ICON: &str = "Icon.Accessory_santas_cap_i00";
        const TEN_TREES: [(i32, i64); 1] = [(TREE, 10)];
        const HAT_PRICE: [(i32, i64); 1] = [(seasonal_events::ADENA, SAVING_SANTA_HAT_PRICE)];
        if !ctx.world.long_time_events.is_event_period(NAME) || ctx.npc_id != SANTA_TRAINEE {
            return None;
        }
        match event {
            "Tree" => {
                let title = "Christmas Tree";
                return Some(Self::offer(ctx, title, TREE_ICON, &TREE_ITEMS, "buyTree"));
            }
            "SpecialTree" => {
                let title = "Special Christmas Tree";
                let buy = "buySpecialTree";
                return Some(Self::offer(ctx, title, TREE_ICON, &TEN_TREES, buy));
            }
            "SantaHat" => {
                let title = "Santa's Hat";
                return Some(Self::offer(ctx, title, HAT_ICON, &TEN_TREES, "buyHat"));
            }
            "SavingSantaHat" => {
                let title = "Saving Santa's Hat";
                let buy = "buySavingHat";
                return Some(Self::offer(ctx, title, HAT_ICON, &HAT_PRICE, buy));
            }
            "buyTree" => Self::trade(ctx, &TREE_ITEMS, TREE),
            "buySpecialTree" => Self::trade(ctx, &TEN_TREES, SPECIAL_TREE_ITEM),
            "buyHat" => Self::trade(ctx, &TEN_TREES, SANTAS_HAT),
            "buySavingHat" => {
                ctx.play_sound("ItemSound.quest_middle");
                if pay(ctx, SAVING_SANTA_HAT_PRICE) {
                    ctx.give_items(SAVING_SANTA_HAT, 1);
                } else {
                    ctx.send_sm(sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA);
                }
            }
            "HolidayFestival" => {
                if !ctx.world.saving_santa.santa_free {
                    return Some("savingsanta-nobuff.htm".to_string());
                }
                ctx.cast_visual_at(ctx.npc, ctx.player, HOLIDAY_FESTIVAL, 1, 2000, 1);
                ctx.apply_skill_effects(HOLIDAY_FESTIVAL, 1, ctx.player, ctx.player);
            }
            "getWeapon" => {
                let page = if ctx.owns_at_least_one_item(&[WEAPON_TICKET, JACKPOT_WEAPON_TICKET]) {
                    "savingsanta-weapon.htm"
                } else {
                    "savingsanta-noweapon.htm"
                };
                return Some(page.to_string());
            }
            _ => return Self::weapon(ctx, event.strip_prefix("weapon_")?),
        }
        None
    }
}
