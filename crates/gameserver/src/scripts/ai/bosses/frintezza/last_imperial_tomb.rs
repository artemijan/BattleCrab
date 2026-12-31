//! The Frintezza instance's player-facing hooks — the Guide (32011) who lets a
//! command channel in and the Teleport Cube (29061) that sends winners out —
//! plus the crawl kill notifications, all wired to `frintezza`.
//! Port of `ai/bosses/Frintezza/LastImperialTomb`'s `onTalk`/`onKill`.

use crate::game_loop::npc::bosses::frintezza::{
    self, CUBE, GUIDE, SCARLET1, SCARLET2, TEMPLATE_ID,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

/// The Dewdrop of Destruction, taken from whoever comes in for the first time.
const DEWDROP_ITEM: i32 = 8556;
/// `ENTER_TELEPORT_FRINTEZZA_ROOM`: where someone coming back after the halls
/// are cleared (status above 3) is put.
const FRINTEZZA_ROOM: (i32, i32, i32) = (-87773, -151_624, -9168);
/// `DEWDROP_OF_DESTRUCTION_SKILL_ID`: a portrait that sees it cast dies.
const DEWDROP_SKILL: i32 = 2276;

/// The portrait pillars (their Dewdrop suicide + demon bookkeeping) and the
/// demons they emit.
const PORTRAITS: [i32; 2] = [29048, 29049];
const DEMONS: [i32; 2] = [29050, 29051];
/// `addSpawnId(HALL_ALARM, DUMMY, DUMMY2)`.
const HALL_ALARM: i32 = 18328;
/// `HALL_KEEPER_SUICIDAL_SOLDIER`.
const SUICIDAL_SOLDIER: i32 = 18333;
const SPAWN_NPCS: &[i32] = &[HALL_ALARM, 29052, 29053];

/// Every NPC whose death this script reacts to: the crawl monsters (advance the
/// rooms), Scarlet's final form (end the fight), and the fight's demons +
/// portraits (spawn-cap + demon-source bookkeeping).
const KILL_NPCS: &[i32] = &[
    18328, 18333, // HALL_ALARM, HALL_KEEPER_SUICIDAL_SOLDIER
    18329, 18330, 18331, 18332, 18334, 18335, 18336, 18337, 18338, 18339, // room trash
    SCARLET2, 29050, 29051, // demons
    29048, 29049, // portraits
];

/// Registered for `on_attack`: both Scarlet forms (morphs + skill AI).
const ATTACK_NPCS: &[i32] = &[SCARLET1, SCARLET2];

pub struct LastImperialTomb;

impl QuestScript for LastImperialTomb {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "LastImperialTomb"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Frintezza"
    }
    fn start_npcs(&self) -> &[i32] {
        &[GUIDE, CUBE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[GUIDE, CUBE]
    }
    fn kill_npcs(&self) -> &[i32] {
        KILL_NPCS
    }
    fn attack_npcs(&self) -> &[i32] {
        ATTACK_NPCS
    }
    fn spawn_npcs(&self) -> &[i32] {
        SPAWN_NPCS
    }
    fn skill_see_npcs(&self) -> &[i32] {
        &PORTRAITS
    }
    /// `ScarletVanHalisha.addSpellFinishedId`: her next move follows each cast;
    /// and `addSpellFinishedId(HALL_KEEPER_SUICIDAL_SOLDIER)`.
    fn spell_finished_npcs(&self) -> &[i32] {
        &[SCARLET1, SCARLET2, SUICIDAL_SOLDIER]
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }

    /// Java registers no first-talk: the Guide shows `html/default/32011.htm`
    /// and the cube `html/teleporter/29061.htm`, whose buttons
    /// (`Script LastImperialTomb`) land here.
    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.npc_id == GUIDE {
            // `enterInstance(player, npc, 136)`: the template's conditions
            // (command channel, its leader, 8073 taken, 21-35, level 80,
            // re-entry) and the whole channel moved in.
            ctx.enter_instance(TEMPLATE_ID);
        } else if ctx.npc_id == CUBE && ctx.player_instance() != 0 {
            let player = ctx.player;
            crate::game_loop::space::instances::exit(ctx.world, player);
        }
        None
    }

    /// `onEnter`: a first entry gives up every Dewdrop carried in; coming
    /// back once the halls are cleared puts the player at Frintezza's room.
    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32, first_enter: bool) {
        if first_enter {
            ctx.take_items(DEWDROP_ITEM, -1);
        } else if ctx.instance_status(instance_id) > 3 {
            ctx.teleport_to(FRINTEZZA_ROOM.0, FRINTEZZA_ROOM.1, FRINTEZZA_ROOM.2);
        }
    }

    /// `onSpawn`: the alarm and the two camera dummies stand still; the alarm
    /// does not fight, the dummies cannot be hurt.
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        ctx.npc_set_immobilized(npc, true);
        if ctx.npc_id == HALL_ALARM {
            ctx.npc_disable_core_ai(npc);
        } else {
            ctx.npc_set_invul(npc, true);
        }
    }

    /// `onSkillSee`: a portrait that sees the Dewdrop cast dies.
    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, _level: i32, _targets: &[i32]) {
        if skill_id == DEWDROP_SKILL {
            let (portrait, caster) = (ctx.npc, ctx.player);
            crate::game_loop::npc::death::npc_do_die(ctx.world, portrait, caster);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let (killer, npc, npc_id) = (ctx.player, ctx.npc, ctx.npc_id);
        if npc_id == SCARLET2 {
            frintezza::fight::on_scarlet_killed(ctx.world, killer);
        } else if DEMONS.contains(&npc_id) {
            frintezza::fight::on_demon_killed(ctx.world, killer);
        } else if PORTRAITS.contains(&npc_id) {
            frintezza::fight::on_portrait_killed(ctx.world, killer, npc);
        } else {
            frintezza::on_monster_killed(ctx.world, killer, npc, npc_id);
        }
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, skill_id: i32) {
        let npc = ctx.npc;
        if ctx.npc_id == SUICIDAL_SOLDIER {
            // A soldier that blew itself up counts as felled: no player's kill
            // reports its death. Java calls `onKill(npc, null, false)` here,
            // whose first line reads the killer's instance and throws (J,
            // fixed): the soldier's own instance is the one.
            let suicide = ctx
                .world
                .data
                .skill_data
                .get(skill_id, 1)
                .is_some_and(|s| s.is_suicide_attack);
            let instance = crate::game_loop::helpers::instance_of(ctx.world, npc);
            let in_tomb = ctx
                .world
                .instances
                .get(instance)
                .is_some_and(|i| i.template_id == TEMPLATE_ID);
            if suicide && in_tomb {
                frintezza::on_monster_killed(ctx.world, npc, npc, SUICIDAL_SOLDIER);
            }
            return;
        }
        frintezza::scarlet_ai::on_scarlet_spell_finished(ctx.world, npc);
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let (npc, npc_id) = (ctx.npc, ctx.npc_id);
        frintezza::fight::on_scarlet_attack(ctx.world, npc, npc_id);
    }
}
