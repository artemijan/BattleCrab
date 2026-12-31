use crate::game_loop::npc::bosses::frintezza::{
    self, CUBE, GUIDE, SCARLET1, SCARLET2, TEMPLATE_ID,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const DEWDROP_ITEM: i32 = 8556;
const FRINTEZZA_ROOM: (i32, i32, i32) = (-87773, -151_624, -9168);
const DEWDROP_SKILL: i32 = 2276;

const PORTRAITS: [i32; 2] = [29048, 29049];
const DEMONS: [i32; 2] = [29050, 29051];
const HALL_ALARM: i32 = 18328;
const SUICIDAL_SOLDIER: i32 = 18333;
const SPAWN_NPCS: &[i32] = &[HALL_ALARM, 29052, 29053];

const KILL_NPCS: &[i32] = &[
    18328, 18333, 18329, 18330, 18331, 18332, 18334, 18335, 18336, 18337, 18338, 18339, SCARLET2,
    29050, 29051, 29048, 29049,
];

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
    fn spell_finished_npcs(&self) -> &[i32] {
        &[SCARLET1, SCARLET2, SUICIDAL_SOLDIER]
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.npc_id == GUIDE {
            ctx.enter_instance(TEMPLATE_ID);
        } else if ctx.npc_id == CUBE && ctx.player_instance() != 0 {
            let player = ctx.player;
            crate::game_loop::space::instances::exit(ctx.world, player);
        }
        None
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32, first_enter: bool) {
        if first_enter {
            ctx.take_items(DEWDROP_ITEM, -1);
        } else if ctx.instance_status(instance_id) > 3 {
            ctx.teleport_to(FRINTEZZA_ROOM.0, FRINTEZZA_ROOM.1, FRINTEZZA_ROOM.2);
        }
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        ctx.npc_set_immobilized(npc, true);
        if ctx.npc_id == HALL_ALARM {
            ctx.npc_disable_core_ai(npc);
        } else {
            ctx.npc_set_invul(npc, true);
        }
    }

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
            // reports its death.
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
