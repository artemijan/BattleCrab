//! Sanctum of the Lords of Dawn (instance template 111) — port of
//! `dist/game/data/scripts/instances/SSQSanctumOftheLordsOfDawn/`: past the
//! Guards of the Dawn in their own likeness, to Shunaiman's contract on the
//! shelf ([`crate::scripts::quests::q00195_seven_signs_secret_ritual_of_the_priests`]). A guard
//! who notices the player sends them back to the last safe place.
//!
//! F246: no guard ever noticed anybody. Java listens for their aggression, and
//! none of them has any in the data; here they look about them as far as their
//! `aggroRange` goes, as long as nothing stands between, and forget whom they
//! have sent back. Nothing called the six priests of the ritual to their
//! places; they come when its film is over. The Light of Dawn's page said
//! "confirmed" to those the instance refused.

use crate::game_loop::npc::ai::notices_target;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q00195_seven_signs_secret_ritual_of_the_priests as q00195;
use commons::unsigned::ToUnsigned;
use network::server_packets::sm_ids;

pub const TEMPLATE_ID: i32 = 111;

const GUARDS_OF_THE_DAWN: i32 = 18834;
const GUARDS_OF_THE_DAWN_2: i32 = 18835;
const GUARDS_OF_THE_DAWN_3: i32 = 27351;
const LIGHT_OF_DAWN: i32 = 32575;
const PASSWORD_ENTRY_DEVICE: i32 = 32577;
const IDENTITY_CONFIRM_DEVICE: i32 = 32578;
const DARKNESS_OF_DAWN: i32 = 32579;
const SHELF: i32 = 32580;

const IDENTITY_CARD: i32 = 13822;
/// The look of a Guard of the Dawn.
const DISGUISED: i32 = 113;
const GUARD_SKILL: i32 = 5978;

const DOOR_ONE: i32 = 17_240_001;
const DOOR_TWO: i32 = 17_240_003;
const DOOR_THREE: i32 = 17_240_005;
pub const SAVE_POINT: [(i32, i32, i32); 4] = [
    (-75775, 213_415, -7120),
    (-74959, 209_240, -7472),
    (-77699, 208_905, -7640),
    (-79939, 205_857, -7888),
];
const WAY_OUT: (i32, i32, i32) = (-75925, 213_399, -7128);

/// `Movie.SSQ_RITUAL_OF_PRIEST`, and how long it runs.
const RITUAL_OF_PRIEST: i32 = 11;
const RITUAL_MS: u64 = 35_000;

const INTRUDER_PROTECT_THE_PRIESTS_OF_DAWN: i32 = 19514;
const HOW_DARE_YOU_INTRUDE_WITH_THAT_TRANSFORMATION: i32 = 19506;
const A_NEW_FACE_LIKE_YOU_CANT_APPROACH_THIS_PLACE: i32 = 19505;

pub struct SsqSanctumOfTheLordsOfDawn;

fn passes(ctx: &QuestCtx) -> bool {
    ctx.quest_items_count(IDENTITY_CARD) > 0 && ctx.transform_id() == DISGUISED
}

impl QuestScript for SsqSanctumOfTheLordsOfDawn {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "SSQSanctumOftheLordsOfDawn"
    }
    fn html_dir(&self) -> &'static str {
        "instances/SSQSanctumOftheLordsOfDawn"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LIGHT_OF_DAWN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[
            LIGHT_OF_DAWN,
            IDENTITY_CONFIRM_DEVICE,
            PASSWORD_ENTRY_DEVICE,
            DARKNESS_OF_DAWN,
            SHELF,
        ]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[
            GUARDS_OF_THE_DAWN,
            GUARDS_OF_THE_DAWN_2,
            GUARDS_OF_THE_DAWN_3,
        ]
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }

    /// `onInstanceCreated`: the guards, each with the safe place they send
    /// people back to.
    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32, _first_enter: bool) {
        if ctx.instance_param(instance_id, "guards") != 0 {
            return;
        }
        ctx.set_instance_param(instance_id, "guards", 1);
        for point in 0..SAVE_POINT.len() as i32 {
            for npc in ctx.spawn_instance_group(instance_id, &format!("save_point{}", point + 1)) {
                ctx.set_npc_script_value_of(npc, point);
            }
        }
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, creature: i32) {
        if creature != ctx.player || ctx.instance_template(ctx.npc_instance()) != TEMPLATE_ID {
            return;
        }
        let npc = ctx.npc;
        if !ctx.can_see(npc, creature) || !notices_target(ctx.world, npc, creature) {
            ctx.npc_forget_seen(npc, creature);
            return;
        }
        ctx.cast_visual_at(npc, creature, GUARD_SKILL, 1, 2000, 1);
        ctx.add_timer("teleportPlayer", 2000, npc, creature);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let world = ctx.player_instance();
        if ctx.instance_template(world) != TEMPLATE_ID {
            return;
        }
        match event {
            "spawn" => {
                ctx.spawn_instance_group(world, "high_priest_of_dawn");
                ctx.send_sm(
                    sm_ids::BY_USING_THE_INVISIBLE_SKILL_SNEAK_INTO_THE_DAWN_S_DOCUMENT_STORAGE,
                );
            }
            "teleportPlayer" => {
                let (npc, player) = (ctx.npc, ctx.player);
                ctx.npc_forget_seen(npc, player);
                if ctx.is_oid_dead(player) {
                    return;
                }
                ctx.npc_say(match ctx.npc_id {
                    GUARDS_OF_THE_DAWN => INTRUDER_PROTECT_THE_PRIESTS_OF_DAWN,
                    GUARDS_OF_THE_DAWN_2 => HOW_DARE_YOU_INTRUDE_WITH_THAT_TRANSFORMATION,
                    _ => A_NEW_FACE_LIKE_YOU_CANT_APPROACH_THIS_PLACE,
                });
                let (x, y, z) = SAVE_POINT[ctx.npc_script_value().clamp(0, 3).to_usize()];
                ctx.teleport_to(x, y, z);
            }
            _ => {}
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let world = ctx.player_instance();
        if ctx.npc_id == LIGHT_OF_DAWN {
            if ctx.other_quest_cond(q00195::QUEST_NAME) != 3 || !passes(ctx) {
                return Some("32575-02.html".to_string());
            }
            ctx.enter_instance(TEMPLATE_ID)?;
            return Some("32575-01.html".to_string());
        }
        if ctx.instance_template(world) != TEMPLATE_ID {
            return None;
        }
        let page = match ctx.npc_id {
            IDENTITY_CONFIRM_DEVICE if !passes(ctx) => "32578-02.html",
            IDENTITY_CONFIRM_DEVICE => {
                let status = ctx.instance_status(world);
                if status == 0 {
                    for line in [
                        sm_ids::BY_USING_THE_INVISIBLE_SKILL_SNEAK_INTO_THE_DAWN_S_DOCUMENT_STORAGE,
                        sm_ids::MALE_GUARDS_CAN_DETECT_THE_CONCEALMENT_BUT_THE_FEMALE_GUARDS_CANNOT,
                        sm_ids::FEMALE_GUARDS_NOTICE_THE_DISGUISES_FROM_FAR_AWAY_BETTER_THAN_THE_MALE_GUARDS_DO_SO_BEWARE,
                    ] {
                        ctx.send_sm(line);
                    }
                    ctx.open_close_instance_door(world, DOOR_ONE, true);
                } else {
                    let player = ctx.player;
                    ctx.open_close_instance_door(world, DOOR_TWO, true);
                    ctx.play_movie(player, RITUAL_OF_PRIEST);
                    ctx.add_timer("spawn", RITUAL_MS, 0, player);
                }
                ctx.set_instance_status(world, status + 1);
                ctx.delete_npc();
                "32578-01.html"
            }
            PASSWORD_ENTRY_DEVICE => {
                ctx.open_close_instance_door(world, DOOR_THREE, true);
                "32577-01.html"
            }
            DARKNESS_OF_DAWN => {
                ctx.finish_instance(world, 0);
                "32579-01.html"
            }
            SHELF => {
                let minutes = ctx.world.cfg.general.instance_finish_time_min;
                ctx.finish_instance(world, minutes);
                ctx.teleport_to(WAY_OUT.0, WAY_OUT.1, WAY_OUT.2);
                "32580-01.html"
            }
            _ => return None,
        };
        Some(page.to_string())
    }
}
