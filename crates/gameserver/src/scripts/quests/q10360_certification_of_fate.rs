use crate::game_loop::quests::tables::{
    Cond::{Finished, MinLevel, NotRace},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use data::model::class_names;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10360_CertificationOfFate";

const RAYMOND: i32 = 30289;
const RAINS: i32 = 30288;
const TOBIAS: i32 = 30297;
const DRIKUS: i32 = 30505;
const MENDIO: i32 = 30504;
const GERSHWIN: i32 = 32196;
const ESRANDELL: i32 = 30158;
const ELLENIA: i32 = 30155;
const RENFAD: i32 = 33524;
const JOEL: i32 = 33516;
const SCHUAZEN: i32 = 33517;
const SELON: i32 = 33518;
const REGENERATED_KANILOV: i32 = 27459;
const REGENERATED_POSLOF: i32 = 27460;
const SAKUM: i32 = 27453;

const MASTERS: [i32; 8] = [
    RAYMOND, RAINS, TOBIAS, DRIKUS, MENDIO, GERSHWIN, ESRANDELL, ELLENIA,
];

const SHINE_STONE: i32 = 17587;
const MAJOR_HEALING_POTION: i32 = 1061;
const SOULSHOT: i32 = 1464;
const SPIRITSHOT: i32 = 3949;
const PAULINA_EQUIPMENT_SET: i32 = 46850;

const WASTELANDS_TELEPORT: (i32, i32, i32) = (-24795, 188_754, -3960);

const MIN_LEVEL: i32 = 38;
const USM_SECOND_TRANSFER_QUEST: i32 = 4;
const TRANSFER_MULTISELL: i32 = 718;

const HUMAN: i32 = 0;
const ELF: i32 = 1;
const DARK_ELF: i32 = 2;
const ORC: i32 = 3;
const DWARF: i32 = 4;
const KAMAEL: i32 = 5;
const ERTHEIA: i32 = 6;

const START: &[StartRule] = &[
    (NotRace(ERTHEIA), ""),
    (MinLevel(MIN_LEVEL), ""),
    (
        Finished(super::q10331_start_of_fate::QUEST_NAME),
        "restriction.html",
    ),
];

const TALK_NPCS: &[i32] = &[
    RAYMOND, RAINS, TOBIAS, DRIKUS, MENDIO, GERSHWIN, ESRANDELL, ELLENIA, RENFAD, JOEL, SCHUAZEN,
    SELON,
];

pub struct Q10360CertificationOfFate;

impl Q10360CertificationOfFate {
    fn may_see_mark(ctx: &QuestCtx) -> bool {
        ctx.player_race() != ERTHEIA && ctx.is_in_category("SECOND_CLASS_GROUP")
    }

    fn is_right_master(ctx: &QuestCtx) -> bool {
        if ctx.npc_race() != Some(ctx.player_race()) {
            return false;
        }
        match ctx.npc_id {
            RAYMOND | ESRANDELL => ctx.is_mage_class(),
            RAINS | ELLENIA => !ctx.is_mage_class(),
            TOBIAS | DRIKUS | MENDIO | GERSHWIN => true,
            _ => false,
        }
    }

    fn class_file_name(ctx: &QuestCtx) -> String {
        class_names::class_name(ctx.player_class_id())
            .unwrap_or_default()
            .to_lowercase()
    }

    /// Offered at cond 7 only, so a sent bypass cannot skip the captains. An
    /// Ertheia gets neither cond nor page.
    fn selon_race_cond(ctx: &mut QuestCtx) -> Option<String> {
        if !ctx.is_started() || !ctx.is_cond(7) {
            return None;
        }
        let mage = ctx.is_mage_class();
        let (cond, html) = match ctx.player_race() {
            HUMAN if mage => (9, "33518-06.htm"),
            HUMAN => (8, "33518-07.htm"),
            DARK_ELF => (12, "33518-08.htm"),
            ORC => (13, "33518-09.htm"),
            DWARF => (14, "33518-10.htm"),
            KAMAEL => (15, "33518-11.htm"),
            ELF if mage => (11, "33518-12.htm"),
            ELF => (10, "33518-13.htm"),
            _ => {
                ctx.play_sound(quest_sounds::MIDDLE);
                return None;
            }
        };
        ctx.set_cond(cond, true);
        Some(html.to_string())
    }

    fn class_change(ctx: &mut QuestCtx, arg: &str) -> Option<String> {
        if ctx.is_subclass_active() {
            return None;
        }
        let new_class = arg.parse::<i32>().ok()?;
        ctx.world.data.player_templates.get(new_class)?;
        let current = ctx.player_class_id();
        // A typed `classChange;<id>` must not take any class: only a
        // second-transfer class whose parent is the current class.
        let direct_child = data::model::class_names::class_parent(new_class) == Some(current)
            && ctx
                .world
                .data
                .categories
                .contains("THIRD_CLASS_GROUP", new_class);
        if !direct_child || ctx.cond() < 8 {
            let message = format!(
                "Player {} tried to cheat the 2nd class transfer!",
                ctx.player_name()
            );
            ctx.punish_illegal_action(&message);
            return None;
        }
        ctx.set_class_id(new_class);
        ctx.give_adena(461_880, true);
        ctx.give_items(MAJOR_HEALING_POTION, 50);
        ctx.give_items(SOULSHOT, 3000);
        ctx.give_items(SPIRITSHOT, 3000);
        ctx.give_items(PAULINA_EQUIPMENT_SET, 1);
        ctx.add_exp_and_sp(2_700_000, 648);
        ctx.show_multisell(TRANSFER_MULTISELL);
        ctx.exit_quest(false, true);
        Some(format!(
            "transfer_complete_{}.html",
            Self::class_file_name(ctx)
        ))
    }

    fn master_talk(ctx: &QuestCtx) -> String {
        let npc = ctx.npc_id;
        if ctx.is_created() {
            return if Self::is_right_master(ctx) {
                format!("{npc}-02.htm")
            } else {
                format!("{npc}-01.html")
            };
        }
        if ctx.is_completed() {
            return format!("{npc}-07.html");
        }
        if ctx.is_cond(1) && Self::is_right_master(ctx) {
            return format!("{npc}-05.htm");
        }
        if (8..=15).contains(&ctx.cond()) {
            return if Self::is_right_master(ctx) {
                format!("class_select_{}.html", Self::class_file_name(ctx))
            } else {
                format!("{npc}-06.html")
            };
        }
        ctx.no_quest_html()
    }

    fn step_talk(ctx: &QuestCtx, cond: i32, first: &str, second: &str) -> String {
        if !ctx.is_started() {
            return ctx.no_quest_html();
        }
        if ctx.is_cond(cond) {
            first.to_string()
        } else if ctx.is_cond(cond + 1) {
            second.to_string()
        } else {
            ctx.no_quest_html()
        }
    }

    fn step_event(ctx: &mut QuestCtx, event: &str, cond: i32) -> Option<String> {
        if !ctx.is_cond(cond) {
            return None;
        }
        ctx.set_cond(cond + 1, true);
        Some(event.to_string())
    }
}

impl QuestScript for Q10360CertificationOfFate {
    fn id(&self) -> i32 {
        10360
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10360_CertificationOfFate"
    }
    fn start_npcs(&self) -> &[i32] {
        &MASTERS
    }
    fn talk_npcs(&self) -> &[i32] {
        TALK_NPCS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[JOEL, SCHUAZEN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[REGENERATED_KANILOV, REGENERATED_POSLOF, SAKUM]
    }
    fn quest_items(&self) -> &[i32] {
        &[SHINE_STONE]
    }
    fn handles_global_events(&self) -> bool {
        true
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30155-03.htm" | "30158-03.htm" | "32196-03.htm" | "30504-03.htm" | "30505-03.htm"
            | "30297-03.htm" | "30288-03.htm" | "30289-03.htm" | "33524-02.htm"
            | "33516-02.htm" | "33517-02.htm" | "33518-03.htm" | "33518-04.htm"
            | "33518-05.htm" => Some(event.to_string()),
            "30155-04.htm" | "30158-04.htm" | "32196-04.htm" | "30504-04.htm" | "30505-04.htm"
            | "30297-04.htm" | "30288-04.htm" | "30289-04.htm" => {
                if ctx.is_subclass_active() {
                    return None;
                }
                ctx.accept_quest()?;
                Some(event.to_string())
            }
            "teleport" => {
                let (x, y, z) = WASTELANDS_TELEPORT;
                ctx.teleport_to(x, y, z);
                None
            }
            "33524-03.htm" => Self::step_event(ctx, event, 1),
            "33516-03.htm" => Self::step_event(ctx, event, 3),
            "33517-03.htm" => {
                let html = Self::step_event(ctx, event, 5);
                if html.is_some() {
                    ctx.show_usm(USM_SECOND_TRANSFER_QUEST);
                }
                html
            }
            "33518-06.htm" => Self::selon_race_cond(ctx),
            _ if event.starts_with("class_preview_") => Some(event.to_string()),
            _ => event
                .strip_prefix("classChange;")
                .and_then(|arg| Self::class_change(ctx, arg)),
        }
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let html = if ctx.is_completed() {
            None
        } else if ctx.npc_id == JOEL && ctx.cond() < 3 {
            Some("33516.html".to_string())
        } else if ctx.npc_id == SCHUAZEN && ctx.cond() < 5 {
            Some("33517.html".to_string())
        } else {
            None
        };
        if html.is_none() {
            ctx.show_npc_chat_window();
        }
        html
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.player_race() == ERTHEIA || ctx.player_level() < MIN_LEVEL {
            return Some(ctx.no_quest_html());
        }
        Some(match ctx.npc_id {
            npc if MASTERS.contains(&npc) => Self::master_talk(ctx),
            RENFAD => Self::step_talk(ctx, 1, "33524-01.htm", "33524-04.htm"),
            JOEL => Self::step_talk(ctx, 3, "33516-01.htm", "33516-04.htm"),
            SCHUAZEN => Self::step_talk(ctx, 5, "33517-01.htm", "33517-04.htm"),
            SELON => Self::step_talk(ctx, 6, "33518-01.htm", "33518-02.htm"),
            _ => ctx.no_quest_html(),
        })
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() {
            return;
        }
        match ctx.npc_id {
            REGENERATED_KANILOV if ctx.is_cond(2) => {
                ctx.play_sound(quest_sounds::MIDDLE);
                ctx.set_cond(0, false);
                ctx.set_cond(3, false);
            }
            REGENERATED_POSLOF if ctx.is_cond(4) => {
                ctx.set_cond(5, true);
            }
            SAKUM if ctx.is_cond(6) => {
                ctx.give_items(SHINE_STONE, 1);
                ctx.set_cond(7, true);
            }
            _ => {}
        }
    }

    fn on_tutorial_mark(&self, ctx: &mut QuestCtx, mark_id: i32) {
        if mark_id != self.id() {
            return;
        }
        let side = if ctx.is_mage_class() { "m" } else { "f" };
        let file = match ctx.player_race() {
            DARK_ELF => "popup-dark_elf.htm".to_string(),
            DWARF => "popup-dwarf.htm".to_string(),
            KAMAEL => "popup-kamael.htm".to_string(),
            ORC => "popup-orc.htm".to_string(),
            ELF => format!("popup-elf-{side}.htm"),
            HUMAN => format!("popup-human-{side}.htm"),
            _ => String::new(),
        };
        ctx.tutorial_show_html_file(&file);
    }

    fn on_level_changed(&self, ctx: &mut QuestCtx, old_level: i32, new_level: i32) {
        if old_level < new_level && new_level == MIN_LEVEL && Self::may_see_mark(ctx) {
            ctx.tutorial_show_question_mark(self.id(), 1);
        }
    }

    fn on_login(&self, ctx: &mut QuestCtx) {
        if ctx.player_level() >= MIN_LEVEL
            && Self::may_see_mark(ctx)
            && (!ctx.has_qs() || ctx.is_created())
        {
            ctx.tutorial_show_question_mark(self.id(), 1);
        }
    }
}
