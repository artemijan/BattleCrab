//! Charge At Antharas (10555) — port of
//! `dist/game/data/scripts/quests/Q10555_ChargeAtAntharas/`: the Balthus
//! Knights' charge at Antharas in his nest, once after "Gift for You": gem
//! dragons first, then the dragon, with a weapon from the ten who fight beside
//! the player. F176 on the start button. F237: the weapons and the start of
//! the fight were there for the asking at any step. `AntharasNest` and its
//! Antharas carry the quest from step 3 to 16.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const STIG: i32 = 34361;
const STIG_MACH_FRIEND: i32 = 34366;
const ROIEN: i32 = 34373;
const BROME: i32 = 34374;
const MION: i32 = 34375;
const TAKHUN: i32 = 34376;
const TARIAH: i32 = 34377;
const ELIAS: i32 = 34378;
const ELENA: i32 = 34379;
const ULTRIAN: i32 = 34380;
const NARITA: i32 = 34381;
const KAYLEEN: i32 = 34382;
const GEM_DRAGON_ANTHARAS: i32 = 24091;
const USE_THE_ITEM_SKILL_ANTHARAS_BREATH_ON_ANTHARAS: i32 = 1718009;
const THIS_WEAPON_WILL_GIVE_YOU_STRENGTH: i32 = 1717928;
const EQUIP_AN_ANTHARAS_CUTTER: i32 = 1718005;
const EQUIP_AN_ANTHARAS_SLASHER: i32 = 1718002;
const EQUIP_AN_ANTHARAS_SHAPER: i32 = 1718001;
const EQUIP_AN_ANTHARAS_DUALSWORD: i32 = 1718008;
const EQUIP_AN_ANTHARAS_FIGHTER: i32 = 1718007;
const EQUIP_AN_ANTHARAS_BUSTER: i32 = 1718004;
const EQUIP_AN_ANTHARAS_STORMER: i32 = 1718006;
const EQUIP_AN_ANTHARAS_THROWER: i32 = 1718003;

const NEST: &str = "AntharasNest";
const GEM_DRAGONS: i32 = 5;
const LEAVE: &str = "despawn_me";
/// Who stands by the player, the step at which they call, the weapon they
/// give, their voice, and the words on the screen.
const FRIENDS: [(i32, i32, i32, &str, i32); 10] = [
    (
        ROIEN,
        4,
        48198,
        "Npcdialog1.roien_ep50_battle_5",
        EQUIP_AN_ANTHARAS_CUTTER,
    ),
    (
        BROME,
        5,
        48195,
        "Npcdialog1.brome_ep50_battle_5",
        EQUIP_AN_ANTHARAS_SLASHER,
    ),
    (
        MION,
        6,
        48194,
        "Npcdialog1.mion_ep50_battle_5",
        EQUIP_AN_ANTHARAS_SHAPER,
    ),
    (
        TAKHUN,
        9,
        48201,
        "Npcdialog1.takun_ep50_battle_5",
        EQUIP_AN_ANTHARAS_DUALSWORD,
    ),
    (
        TARIAH,
        12,
        48200,
        "Npcdialog1.taria_ep50_battle_5",
        EQUIP_AN_ANTHARAS_FIGHTER,
    ),
    (
        ELIAS,
        8,
        48197,
        "Npcdialog1.elias_ep50_battle_5",
        EQUIP_AN_ANTHARAS_BUSTER,
    ),
    (
        ELENA,
        10,
        48197,
        "Npcdialog1.elena_ep50_battle_5",
        EQUIP_AN_ANTHARAS_BUSTER,
    ),
    (
        ULTRIAN,
        11,
        48199,
        "Npcdialog1.oltrian_ep50_battle_5",
        EQUIP_AN_ANTHARAS_STORMER,
    ),
    (
        NARITA,
        13,
        48199,
        "Npcdialog1.narita_ep50_battle_5",
        EQUIP_AN_ANTHARAS_STORMER,
    ),
    (
        KAYLEEN,
        7,
        48196,
        "Npcdialog1.cairin2_ep50_battle_5",
        EQUIP_AN_ANTHARAS_THROWER,
    ),
];
pub struct Q10555ChargeAtAntharas;

impl QuestScript for Q10555ChargeAtAntharas {
    fn id(&self) -> i32 {
        10555
    }

    fn name(&self) -> &'static str {
        "Q10555_ChargeAtAntharas"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10555_ChargeAtAntharas"
    }

    fn start_npcs(&self) -> &[i32] {
        &[STIG]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[STIG]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[GEM_DRAGON_ANTHARAS]
    }

    fn menu_select_npcs(&self) -> &[i32] {
        &[
            STIG,
            STIG_MACH_FRIEND,
            ROIEN,
            BROME,
            MION,
            TAKHUN,
            TARIAH,
            ELIAS,
            ELENA,
            ULTRIAN,
            NARITA,
            KAYLEEN,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (!ctx.other_quest_completed("Q10554_GiftForYou")).then(|| "stig_q10555_02.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "quest_accept" => {
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                ctx.send_screen_message_npc_string(
                    USE_THE_ITEM_SKILL_ANTHARAS_BREATH_ON_ANTHARAS,
                    2,
                    10000,
                );
                Some("stig_q10555_05.htm".to_string())
            }
            _ => None,
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "stig_q10555_01.htm",
            (_, _) if ctx.is_started() && ctx.cond() < 16 => "stig_q10555_06.htm",
            (_, _) if ctx.is_started() => {
                ctx.exit_quest(false, true);
                ctx.add_exp_and_sp(860_081_566, 300_000);
                ctx.tutorial_show_id(18);
                "stig_q10555_07.htm"
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if !ctx.is_cond(2) {
            return;
        }
        let key = GEM_DRAGON_ANTHARAS.to_string();
        let killed = ctx.get_int(&key) + 1;
        ctx.set_var(&key, killed.to_string());
        ctx.send_npc_log_list();
        if killed >= GEM_DRAGONS {
            ctx.set_cond(3, false);
            ctx.forward_script_event(NEST, "startAntharasProgress");
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(2) {
            return Vec::new();
        }
        vec![(
            GEM_DRAGON_ANTHARAS,
            false,
            ctx.get_int(&GEM_DRAGON_ANTHARAS.to_string()),
        )]
    }

    fn on_menu_select(&self, ctx: &mut QuestCtx, ask: i32, reply: i32) {
        if ask != self.id() || !ctx.has_qs() {
            return;
        }
        let id = ctx.npc_id;
        match (id, reply) {
            (STIG, 1) => ctx.show_html_file("stig_q10555_03.htm"),
            (STIG, 2) => ctx.show_html_file("stig_q10555_04.htm"),
            (STIG, 3) if ctx.is_started() => ctx.forward_script_event(NEST, "enterInstance"),
            (STIG_MACH_FRIEND, 1) if ctx.is_cond(1) => {
                ctx.forward_script_event(NEST, "startGemDragonsAttack");
                ctx.set_cond(2, true);
                ctx.set_player_var_int("BALTHUS_PHASE", 3);
                ctx.show_html_file("stig_friend002.htm");
            }
            (_, 1) => {
                let Some(&(_, _, weapon, voice, words)) = FRIENDS
                    .iter()
                    .find(|(friend, step, ..)| *friend == id && ctx.is_cond(*step))
                else {
                    return;
                };
                ctx.set_cond(14, false);
                ctx.give_items(weapon, 1);
                ctx.play_voice(voice);
                ctx.npc_say(THIS_WEAPON_WILL_GIVE_YOU_STRENGTH);
                ctx.send_screen_message_npc_string(words, 2, 5000);
                ctx.start_quest_timer(LEAVE, 5000);
            }
            _ => {}
        }
    }

    fn on_timer(&self, ctx: &mut QuestCtx, name: &str) {
        if name == LEAVE {
            ctx.delete_npc();
            ctx.send_screen_message_npc_string(
                USE_THE_ITEM_SKILL_ANTHARAS_BREATH_ON_ANTHARAS,
                2,
                5000,
            );
        }
    }
}
