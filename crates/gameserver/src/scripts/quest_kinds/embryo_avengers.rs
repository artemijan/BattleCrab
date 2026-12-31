use super::kills;
use super::kills::count_kill;
use crate::game_loop::quests::QuestCtx;
use network::server_packets::quest_sounds;

const YOU_DARE_INTERFERE_WITH_EMBRYO: i32 = 1_802_372;

const KILL_COUNT: &str = "KillCount";
const EMBRYOS_NEEDED: i32 = 300;

pub(in crate::scripts) struct EmbryoHunt {
    pub embryo: i32,
}

impl EmbryoHunt {
    pub(in crate::scripts) fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return;
        }
        if ctx.npc_id == self.embryo {
            count_kill(ctx, KILL_COUNT, EMBRYOS_NEEDED, 2);
            return;
        }
        let Some(at) = ctx.npc_location(ctx.npc) else {
            return;
        };
        let player = ctx.player;
        if let Some(embryo) = ctx.add_spawn(self.embryo, at, false, 60_000, 0) {
            ctx.npc_attack_player_desire(embryo, player);
            ctx.npc_say_of(embryo, YOU_DARE_INTERFERE_WITH_EMBRYO);
        }
    }

    pub(in crate::scripts) fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log(ctx, 1, (self.embryo, false), KILL_COUNT)
    }
}

/// The zone's `monsters`, then the embryo: `M` is `N + 1`.
pub(in crate::scripts) const fn kill_list<const N: usize, const M: usize>(
    monsters: &[i32; N],
    embryo: i32,
) -> [i32; M] {
    let mut ids = [embryo; M];
    let mut i = 0;
    while i < N {
        ids[i] = monsters[i];
        i += 1;
    }
    ids
}

const BACKUPS_NEEDED: i32 = 100;

/// The backups keep coming after the count is full.
pub(in crate::scripts) struct DarkSecret {
    pub backup_shooter: i32,
    pub backup_wizard: i32,
    pub soldiers: &'static [i32],
    pub casters: &'static [i32],
}

fn killed(embryo: i32) -> String {
    format!("killed_{embryo}")
}

impl DarkSecret {
    pub(in crate::scripts) fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return;
        }
        let npc_id = ctx.npc_id;
        if npc_id == self.backup_shooter || npc_id == self.backup_wizard {
            let key = killed(npc_id);
            let count = ctx.get_int(&key);
            if count < BACKUPS_NEEDED {
                ctx.set_var(&key, (count + 1).to_string());
                ctx.play_sound(quest_sounds::ITEMGET);
            }
        } else {
            let embryo = if self.soldiers.contains(&npc_id) {
                self.backup_shooter
            } else if self.casters.contains(&npc_id) {
                self.backup_wizard
            } else {
                return;
            };
            if let Some(at) = ctx.npc_location(ctx.npc) {
                let player = ctx.player;
                if let Some(spawned) = ctx.add_spawn(embryo, at, false, 60_000, 0) {
                    ctx.npc_say_of(spawned, YOU_DARE_INTERFERE_WITH_EMBRYO);
                    ctx.npc_attack_player_desire(spawned, player);
                }
            }
        }
        if ctx.get_int(&killed(self.backup_shooter)) >= BACKUPS_NEEDED
            && ctx.get_int(&killed(self.backup_wizard)) >= BACKUPS_NEEDED
        {
            ctx.set_cond(2, true);
        }
    }

    pub(in crate::scripts) fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        let monsters = [self.backup_shooter, self.backup_wizard];
        kills::log_counted(ctx, 1, "killed_", &monsters)
    }
}
