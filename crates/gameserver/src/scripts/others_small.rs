//! Small `ai/others` scripts (E12.4c1).
//!
//! - `SeeThroughSilentMove`: seven monsters notice silent-moving players.
//! - `TrainingDummy`: the three Training Dummies never fight or move.
//! - `DivineBeast`: a Divine Beast servitor stays out only while its owner
//!   wears transformation 258.
//! - `FirstLoginBuffs`: the buffs of a new character's first login.
//!
//! Not ported, because they can never fire on this dist:
//! - `Incarnation` (13302-13305, 13455-13457) and `Servitors/TreeOfLife`
//!   (14933, 14943, 15010, 15011, 15154): none of those NPCs has a
//!   template, so nothing can spawn or summon them.
//!
//! Java quirks kept (`DivineBeast`):
//! - No transformation 258 exists, and skill 710, the one that summons the
//!   beast, is on no skill tree. A GM-given 710 summons a beast that is sent
//!   back within two seconds.
//! - The check runs on the owner, not on the beast: with any servitor out
//!   and no transformation 258, every servitor is sent back.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::model::components::combat::{CoreAiDisabled, Immobilized, SeesThroughSilentMove};

pub struct SeeThroughSilentMove;

const SEE_THROUGH_MONSTERS: [i32; 7] = [20142, 18002, 29009, 29010, 29011, 29012, 29013];

impl QuestScript for SeeThroughSilentMove {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "SeeThroughSilentMove"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn spawn_npcs(&self) -> &[i32] {
        &SEE_THROUGH_MONSTERS
    }
    /// `if (npc.isAttackable())`: all seven are monsters.
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.world
            .objects
            .add_components(&ctx.npc, SeesThroughSilentMove);
    }
}

pub struct TrainingDummy;

const TRAINING_DUMMIES: [i32; 3] = [22183, 22324, 23130];

impl QuestScript for TrainingDummy {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "TrainingDummy"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn spawn_npcs(&self) -> &[i32] {
        &TRAINING_DUMMIES
    }
    /// `disableCoreAI(true)` and `setImmobilized(true)`.
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.world
            .objects
            .add_components(&ctx.npc, (CoreAiDisabled, Immobilized));
    }
}

pub struct DivineBeast;

const DIVINE_BEAST: i32 = 14870;
const TRANSFORMATION_ID: i32 = 258;
const CHECK_TIME_MS: u64 = 2000;
const VALIDATE: &str = "VALIDATE_TRANSFORMATION";

impl QuestScript for DivineBeast {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "DivineBeast"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn summon_spawn_npcs(&self) -> &[i32] {
        &[DIVINE_BEAST]
    }
    /// `startQuestTimer("VALIDATE_TRANSFORMATION", 2000, null, owner, true)`.
    fn on_summon_spawn(&self, ctx: &mut QuestCtx) {
        let player = ctx.player;
        if !ctx.has_timer(VALIDATE, 0, player) {
            ctx.add_repeating_timer(VALIDATE, CHECK_TIME_MS, 0, player);
        }
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event != VALIDATE {
            return;
        }
        let player = ctx.player;
        let servitors = crate::game_loop::servitor::all_servitors(ctx.world, player);
        if player == 0 || servitors.is_empty() {
            ctx.cancel_timer(event, 0, player);
            return;
        }
        let transform_id = ctx
            .world
            .objects
            .get_component::<crate::model::Player>(&player)
            .map_or(0, |p| p.transform_id);
        if transform_id != TRANSFORMATION_ID {
            ctx.cancel_timer(event, 0, player);
            for oid in servitors {
                if crate::game_loop::servitor::servitor_of(ctx.world, player) == Some(oid) {
                    crate::game_loop::servitor::unsummon_servitor(ctx.world, player);
                } else {
                    crate::game_loop::servitor::unsummon_extra_servitor(ctx.world, player, oid);
                }
            }
        }
    }
}

/// `PlayerVariables.FIRST_LOGIN_BUFF`, set at creation while
/// `EnableFirstLoginBuffs` is on.
pub(crate) const FIRST_LOGIN_BUFF: &str = "FIRST_LOGIN_BUFF";

/// `FirstLoginBuffs`: a new character's first login applies Might, Shield,
/// Wind Walk, Haste and Acumen (an Ashigaru gets the four samurai stances
/// instead). Java's `WARG_0`/`BLOOD_ROSE_0` arm is the default's.
pub struct FirstLoginBuffs;

const ASHIGARU: i32 = 260;
const SAMURAI_BUFFS: [(i32, i32); 4] = [(89117, 1), (89118, 1), (89119, 1), (89120, 1)];
const GENERAL_BUFFS: [(i32, i32); 5] = [(1068, 1), (1040, 1), (1204, 1), (1086, 1), (1085, 1)];

impl QuestScript for FirstLoginBuffs {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "FirstLoginBuffs"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn handles_global_events(&self) -> bool {
        true
    }
    fn on_login(&self, ctx: &mut QuestCtx) {
        if !ctx.world.cfg.character.enable_first_login_buffs {
            return;
        }
        let player = ctx.player;
        if crate::game_loop::helpers::player_var(ctx.world, player, FIRST_LOGIN_BUFF).is_none() {
            return;
        }
        crate::game_loop::helpers::unset_player_var(ctx.world, player, FIRST_LOGIN_BUFF);
        let buffs: &[(i32, i32)] = if ctx.player_class_id() == ASHIGARU {
            &SAMURAI_BUFFS
        } else {
            &GENERAL_BUFFS
        };
        for &(skill_id, level) in buffs {
            ctx.apply_skill_effects(skill_id, level, player, player);
        }
    }
}
