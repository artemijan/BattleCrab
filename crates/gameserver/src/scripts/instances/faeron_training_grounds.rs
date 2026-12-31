//! Faeron Training Grounds (instance templates 251 and 252) — port of
//! `dist/game/data/scripts/instances/FaeronTrainingGrounds1/` (wizards,
//! Ayanthe, [`crate::scripts::quests::q10735_a_special_power::Q10735`]) and
//! `FaeronTrainingGrounds2/` (fighters, Katalin, `Q10736`), two copies that
//! differ in NPC, quest and shots.
//!
//! The teacher's double spawns two Floatos (cond 2), then hands out shots
//! and spawns two more Floatos (cond 4), then two Ratels (cond 6). Two kills
//! move each stage on. A skill hit on a Ratel takes half its HP more.
//!
//! F84: the stage's monsters spawn only as the stage begins, so a player
//! who leaves at cond 2, 4 or 6 (or whose empty instance closes) comes back
//! to a new instance with nothing to kill, and the quest is stuck. Here
//! talking to the teacher at such a stage respawns its pair when none of it
//! is alive.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10735_a_special_power::KILL_COUNT;
use network::server_packets::quest_sounds;

const FLOATO: i32 = 27526;
const FLOATO2: i32 = 27531;
const RATEL: i32 = 27527;

const EXP_REWARD: i64 = 1716;
const TOP_CENTER: i32 = 2;
const FIGHT_USING_SKILLS: i32 = 1_802_516;
const ATTACK_THE_MONSTER: i32 = 1_802_514;
const AUTOMATE_SOULSHOT_AS_SHOWN_IN_THE_TUTORIAL: i32 = 1_032_350;

pub struct FaeronTrainingGrounds {
    name: &'static str,
    html_dir: &'static str,
    /// The teacher's double inside.
    teacher: [i32; 1],
    template_id: [i32; 1],
    quest: &'static str,
    shots: i32,
    /// "Talk to Ayanthe/Katalin to leave the training grounds."
    leave_msg: i32,
}

pub const FAERON_TRAINING_GROUNDS_1: FaeronTrainingGrounds = FaeronTrainingGrounds {
    name: "FaeronTrainingGrounds1",
    html_dir: "instances/FaeronTrainingGrounds1",
    teacher: [33944],
    template_id: [251],
    quest: "Q10735_ASpecialPower",
    shots: 2509,
    leave_msg: 1_802_619,
};

pub const FAERON_TRAINING_GROUNDS_2: FaeronTrainingGrounds = FaeronTrainingGrounds {
    name: "FaeronTrainingGrounds2",
    html_dir: "instances/FaeronTrainingGrounds2",
    teacher: [33945],
    template_id: [252],
    quest: "Q10736_ASpecialPower",
    shots: 1835,
    leave_msg: 1_802_618,
};

/// Each stage's cond, monster and spawn group.
const STAGES: [(i32, i32, &str); 3] = [
    (2, FLOATO, "Floato"),
    (4, FLOATO2, "Floato2"),
    (6, RATEL, "Ratel"),
];

impl FaeronTrainingGrounds {
    fn page(&self, suffix: &str) -> String {
        format!("{}-{suffix}", self.teacher[0])
    }

    /// The player's quest cond, `None` without a quest state.
    fn cond(&self, ctx: &mut QuestCtx) -> Option<i32> {
        ctx.with_other_quest(self.quest, |qs| qs.has_qs().then(|| qs.cond()))
            .flatten()
    }

    /// `onKillStateChange`.
    fn kill_counted(&self, ctx: &mut QuestCtx) {
        ctx.with_other_quest(self.quest, |qs| {
            let mut kills = qs.memo_state_ex(KILL_COUNT) + 1;
            if kills >= 2 {
                let next = qs.cond() + 1;
                qs.set_cond(next, true);
                qs.play_sound(quest_sounds::MIDDLE);
                kills = 0;
            }
            qs.play_sound(quest_sounds::ITEMGET);
            qs.set_memo_state_ex(KILL_COUNT, kills);
            qs.send_npc_log_list();
        });
    }
}

impl QuestScript for FaeronTrainingGrounds {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        self.name
    }
    fn html_dir(&self) -> &'static str {
        self.html_dir
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &self.teacher
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &self.teacher
    }
    fn kill_npcs(&self) -> &[i32] {
        &[FLOATO, FLOATO2, RATEL]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[RATEL]
    }
    fn instance_templates(&self) -> &[i32] {
        &self.template_id
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let cond = self.cond(ctx)?;
        let world = ctx.player_instance();
        match event {
            "enter_instance" => {
                ctx.enter_instance(self.template_id[0]);
                None
            }
            "exit_instance" => {
                if world != 0 {
                    ctx.finish_instance(world, 0);
                }
                None
            }
            e if e == self.page("03.html") => {
                let msg = if cond == 6 {
                    FIGHT_USING_SKILLS
                } else {
                    ATTACK_THE_MONSTER
                };
                ctx.send_screen_message_npc_string(msg, TOP_CENTER, 10000);
                Some(event.to_string())
            }
            e if e == self.page("07.html") && cond == 5 => {
                ctx.with_other_quest(self.quest, |qs| qs.set_cond(6, true));
                ctx.send_screen_message_npc_string(FIGHT_USING_SKILLS, TOP_CENTER, 10000);
                ctx.spawn_instance_group(world, "Ratel");
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let Some(cond) = self.cond(ctx) else {
            return Some(ctx.no_quest_html());
        };
        let started = ctx
            .with_other_quest(self.quest, |qs| qs.is_started())
            .unwrap_or(false);
        if !started {
            return Some(ctx.no_quest_html());
        }
        let world = ctx.player_instance();
        let html = match cond {
            1 => {
                ctx.with_other_quest(self.quest, |qs| qs.set_cond(2, true));
                ctx.spawn_instance_group(world, "Floato");
                self.page("01.html")
            }
            2 | 4 | 6 => {
                // F84: a stage whose pair is gone comes back.
                if let Some(&(_, mob, group)) = STAGES.iter().find(|s| s.0 == cond)
                    && world != 0
                    && ctx.instance_alive_npcs(world, mob).is_empty()
                {
                    ctx.spawn_instance_group(world, group);
                }
                self.page("02.html")
            }
            3 => {
                let shots_given = ctx
                    .with_other_quest(self.quest, |qs| qs.get_int("shots"))
                    .unwrap_or(0);
                if shots_given == 1 {
                    ctx.with_other_quest(self.quest, |qs| qs.set_cond(4, true));
                    ctx.spawn_instance_group(world, "Floato2");
                    self.page("05.html")
                } else {
                    ctx.with_other_quest(self.quest, |qs| qs.set_var("shots", "1"));
                    ctx.give_items(self.shots, 150);
                    ctx.send_screen_message_npc_string(
                        AUTOMATE_SOULSHOT_AS_SHOWN_IN_THE_TUTORIAL,
                        TOP_CENTER,
                        10000,
                    );
                    ctx.tutorial_show_id(14);
                    if ctx.player_level() < 5 {
                        ctx.add_exp_and_sp(EXP_REWARD, 0);
                    }
                    self.page("04.html")
                }
            }
            5 => {
                ctx.tutorial_show_id(15);
                self.page("06.html")
            }
            7 => self.page("08.html"),
            _ => ctx.no_quest_html(),
        };
        Some(html)
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        // The port's `onAttack` comes after the hit lands, so a Ratel the
        // hit itself killed (0 HP, not yet dead) is left alone too.
        if ctx.attack_skill_id().is_some()
            && ctx.npc_id == RATEL
            && !ctx.is_oid_dead(npc)
            && ctx.npc_hp_ratio() > 0.0
        {
            let damage = ctx.npc_max_hp(npc) * 0.5;
            let player = ctx.player;
            ctx.npc_reduce_current_hp(npc, damage, player);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.npc_instance() == 0 || self.cond(ctx).is_none() {
            return;
        }
        self.kill_counted(ctx);
        if ctx.npc_id == RATEL {
            ctx.send_screen_message_npc_string(self.leave_msg, TOP_CENTER, 10000);
        }
    }
}
