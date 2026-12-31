//! Embryo's avengers: every monster a player on the quest kills calls up one
//! of Embryo's creatures to avenge it, and the quest counts those.

use super::kills;
use super::kills::count_kill;
use crate::game_loop::quests::QuestCtx;
use network::server_packets::quest_sounds;

/// "You dare interfere with Embryo? Surely you wish for death!"
const YOU_DARE_INTERFERE_WITH_EMBRYO: i32 = 1_802_372;

/// The kill count of [`EmbryoHunt`].
const KILL_COUNT: &str = "KillCount";
/// How many embryos [`EmbryoHunt`] wants.
const EMBRYOS_NEEDED: i32 = 300;

/// Embryo in the Swamp of Screams (10410) and Embryo in the Forest of the
/// Dead (10413): three hundred of one embryo, which every other monster on
/// the kill list calls up.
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

/// The kill list of an [`EmbryoHunt`]: the zone's `monsters`, then the embryo.
/// `M` is one more than `N`.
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

/// How many of each backup [`DarkSecret`] wants.
const BACKUPS_NEEDED: i32 = 100;

/// The Dark Secret of Varka Silenos (10522) and The Dark Secret of the Ketra
/// Orcs (10526): a hundred each of Embryo's backup shooters and wizards; a
/// caster killed calls up a wizard, a soldier a shooter, and they keep coming
/// after the count is full.
pub(in crate::scripts) struct DarkSecret {
    pub backup_shooter: i32,
    pub backup_wizard: i32,
    pub soldiers: &'static [i32],
    pub casters: &'static [i32],
}

/// The kill count of one backup.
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
