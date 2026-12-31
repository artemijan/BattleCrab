use crate::game_loop::combat::target;
use crate::game_loop::helpers;
use crate::game_loop::helpers::send_sm_bare_to_client;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::Player;
use data::model::components::player::AdminFlags;
use network::server_packets;
use std::fmt::Write as _;
#[derive(Clone, Copy)]
pub(super) enum GmFlag {
    Invul,
    Undying,
}

impl GmFlag {
    fn state(self, on: bool) -> &'static str {
        match (self, on) {
            (_, false) => "mortal.",
            (GmFlag::Invul, true) => "invulnerable.",
            (GmFlag::Undying, true) => "undying.",
        }
    }
}

fn set_flag(world: &mut World, target: i32, flag: GmFlag) -> bool {
    let mut now = false;
    helpers::update_admin_flags(world, target, |flags| {
        let bit = match flag {
            GmFlag::Invul => &mut flags.invul,
            GmFlag::Undying => &mut flags.undying,
        };
        *bit = !*bit;
        now = *bit;
    });
    now
}

fn send_invisible_visual(world: &World, client_id: u32, object_id: i32, invisible: bool) {
    // Keep the transform id, or toggling invisibility drops the transform
    // model.
    let transform = world
        .objects
        .get_component::<Player>(&object_id)
        .map_or(0, |p| p.transform_id);
    // Keep the buff visuals, or the toggle wipes them from the GM's own view.
    let visuals = crate::game_loop::skills::abnormal::visual_effects(world, object_id);
    send_to_client(
        world,
        client_id,
        network::user_info::ex_user_info_abnormal_visual_effect(
            object_id, invisible, transform, &visuals,
        ),
    );
}

pub(super) fn admin_hide(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let hide = match args.first().copied() {
        Some("on") => true,
        Some("off") => false,
        _ => {
            helpers::send_message(world, client_id, "//hide [on|off]");
            return;
        }
    };
    let hidden = world
        .objects
        .get_component::<AdminFlags>(&object_id)
        .is_some_and(|f| f.hidden);
    if hidden == hide {
        helpers::send_message(
            world,
            client_id,
            if hide {
                "Currently, you cannot be seen."
            } else {
                "Currently, you can be seen."
            },
        );
        return;
    }
    helpers::update_admin_flags(world, object_id, |f| {
        f.silence = hide;
        f.invul = hide;
    });
    helpers::send_etc_status_update(world, object_id);
    set_hidden(world, client_id, object_id, hide);
}

pub(super) fn admin_invis_menu(world: &mut World, client_id: u32, object_id: i32) {
    let hidden = world
        .objects
        .get_component::<AdminFlags>(&object_id)
        .is_some_and(|f| f.hidden);
    set_hidden(world, client_id, object_id, !hidden);
    super::menu::show_admin_html(world, client_id, "gm_menu.htm");
}

pub(super) fn admin_setinvis(world: &mut World, client_id: u32, object_id: i32) {
    let Some(target) = target::current(world, object_id).filter(|&t| is_creature_or_door(world, t))
    else {
        send_sm_bare_to_client(world, client_id, server_packets::sm_ids::INVALID_TARGET);
        return;
    };
    let hidden = if world.objects.has_component::<Player>(&target) {
        let hidden = !world
            .objects
            .get_component::<AdminFlags>(&target)
            .is_some_and(|f| f.hidden);
        crate::game_loop::space::visibility::set_invisible(world, target, hidden);
        if let Some(target_client) = helpers::client_for_player(world, target) {
            send_invisible_visual(world, target_client, target, hidden);
        }
        hidden
    } else {
        let hidden = !world
            .objects
            .has_component::<data::model::components::space::HiddenNpc>(&target);
        if crate::game_loop::servitor::owner_of(world, target).is_some() {
            crate::game_loop::space::visibility::set_summon_invisible(world, target, hidden);
        } else {
            crate::game_loop::space::visibility::set_npc_invisible(world, target, hidden);
        }
        hidden
    };
    let name = helpers::object_name(world, target);
    helpers::send_message(
        world,
        client_id,
        &format!(
            "You've made {name} {}.",
            if hidden { "invisible" } else { "visible" }
        ),
    );
}

/// `//invis` and `//vis` set the state, they do not toggle.
pub(super) fn set_hidden(world: &mut World, client_id: u32, object_id: i32, hidden: bool) {
    crate::game_loop::space::visibility::set_invisible(world, object_id, hidden);
    if hidden {
        helpers::send_message(world, client_id, "Now, you cannot be seen.");
    } else {
        helpers::send_message(world, client_id, "Now, you can be seen.");
    }
    send_invisible_visual(world, client_id, object_id, hidden);
}

pub(super) fn admin_silence(world: &mut World, client_id: u32, object_id: i32) {
    let mut flags = world
        .objects
        .get_component::<AdminFlags>(&object_id)
        .copied()
        .unwrap_or_default();
    flags.silence = !flags.silence;
    let on = flags.silence;
    world.objects.add_components(&object_id, flags);
    send_sm_bare_to_client(
        world,
        client_id,
        if on {
            server_packets::sm_ids::MESSAGE_REFUSAL_MODE
        } else {
            server_packets::sm_ids::MESSAGE_ACCEPTANCE_MODE
        },
    );
    helpers::send_etc_status_update(world, object_id);
    super::menu::show_admin_html(world, client_id, "gm_menu.htm");
}

pub(super) fn toggle_flag(world: &mut World, client_id: u32, object_id: i32, flag: GmFlag) {
    let on = set_flag(world, object_id, flag);
    helpers::send_message(world, client_id, &format!("You are now {}", flag.state(on)));
    if matches!(flag, GmFlag::Undying) {
        super::menu::show_admin_html(world, client_id, "gm_menu.htm");
    }
}

/// Runs before the enter-world visibility broadcast, so an invisible GM is
/// never described to nearby players.
pub(crate) fn apply_gm_startup(world: &mut World, client_id: u32, object_id: i32) {
    let gm = world.data.gm;
    let Some(access_level) = world
        .objects
        .get_component::<Player>(&object_id)
        .map(|p| p.access_level)
    else {
        return;
    };
    let mut flags = world
        .objects
        .get_component::<AdminFlags>(&object_id)
        .copied()
        .unwrap_or_default();

    // The builder default stops here: the invul, invis, silence and diet flags
    // are not stacked on it.
    if gm.startup_builder_hide && world.data.admin.has_access("admin_hide", access_level) {
        flags.silence = true;
        flags.invul = true;
        flags.hidden = true;
        world.objects.add_components(&object_id, flags);
        helpers::send_message(world, client_id, "hide is default for builder.");
        helpers::send_message(world, client_id, "FriendAddOff is default for builder.");
        helpers::send_message(world, client_id, "whisperoff is default for builder.");
        send_invisible_visual(world, client_id, object_id, true);
        register_gm(world, object_id, access_level);
        return;
    }

    if gm.startup_invulnerable && world.data.admin.has_access("admin_invul", access_level) {
        flags.invul = true;
    }
    if gm.startup_invisible && world.data.admin.has_access("admin_invisible", access_level) {
        flags.hidden = true;
    }
    if gm.startup_silence && world.data.admin.has_access("admin_silence", access_level) {
        flags.silence = true;
    }
    if gm.startup_diet_mode && world.data.admin.has_access("admin_diet", access_level) {
        flags.diet = true;
    }
    world.objects.add_components(&object_id, flags);
    if flags.hidden {
        send_invisible_visual(world, client_id, object_id, true);
    }
    if flags.silence {
        helpers::send_etc_status_update(world, object_id);
    }
    if !gm.startup_builder_hide {
        for (on, text) in [
            (flags.invul, "Entering world in Invulnerable mode."),
            (flags.hidden, "Entering world in Invisible mode."),
            (flags.silence, "Entering world in Silence mode."),
        ] {
            if on {
                helpers::send_message(world, client_id, text);
            }
        }
    }
    register_gm(world, object_id, access_level);
    grant_special_skills(world, client_id, object_id);
}

/// These skills are session-only: they are filtered out at the flush and must
/// never be saved.
fn grant_special_skills(world: &mut World, client_id: u32, object_id: i32) {
    let gm = &world.data.gm;
    let mut granted = false;
    for aura in [false, true] {
        if !(if aura {
            gm.give_special_aura_skills
        } else {
            gm.give_special_skills
        }) {
            continue;
        }
        let skills: Vec<(i32, i32)> = world.data.skill_trees.gm_skills(aura).to_vec();
        if skills.is_empty() {
            continue;
        }
        if let Some(book) = world
            .objects
            .get_component_mut::<data::model::components::skills::SkillBook>(&object_id)
        {
            for (id, level) in skills {
                book.0.insert(id, level);
            }
            granted = true;
        }
    }
    if granted {
        let _ = client_id;
        super::refresh_skill_list(world, object_id);
    }
}

/// Every GM is registered hidden from `/gmlist` when auto-list is off or it
/// lacks `admin_gmliston`.
fn register_gm(world: &mut World, object_id: i32, access_level: i32) {
    let hidden = !world.data.gm.startup_auto_list
        || !world.data.admin.has_access("admin_gmliston", access_level);
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.gm_hidden = hidden;
    }
}

fn is_creature_or_door(world: &World, oid: i32) -> bool {
    crate::game_loop::npc::is_creature(world, oid)
        || world.objects.has_component::<data::model::door::Door>(&oid)
}

pub(super) fn toggle_flag_on_target(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    flag: GmFlag,
) {
    let target = match flag {
        GmFlag::Invul => target::current_player(world, object_id),
        GmFlag::Undying => {
            target::current(world, object_id).filter(|&t| is_creature_or_door(world, t))
        }
    };
    let Some(target) = target else {
        helpers::send_message(
            world,
            client_id,
            match flag {
                GmFlag::Invul => "You must target a player.",
                GmFlag::Undying => "You must target a creature.",
            },
        );
        return;
    };
    let on = set_flag(world, target, flag);
    if world.objects.has_component::<Player>(&target) {
        let line = format!("You are now {}", flag.state(on));
        helpers::send_text(world, target, &line);
    }
    if target != object_id {
        let name = helpers::object_name(world, target);
        helpers::send_message(
            world,
            client_id,
            &format!("You made {name} {}", flag.state(on)),
        );
    }
}

/// A full page stays under the roughly 17k characters an `NpcHtmlMessage` may
/// hold.
const AVE_PAGE_SIZE: usize = 100;

fn show_ave_menu(world: &World, client_id: u32, page: i32) {
    let all = data::model::skill::abnormal::ABNORMAL_VISUAL_EFFECTS;
    let pages = (all.len() / AVE_PAGE_SIZE + usize::from(!all.len().is_multiple_of(AVE_PAGE_SIZE)))
        .to_i32();
    let page_links = if pages > 1 {
        super::spawn::default_pager("bypass -h admin_ave_abnormal", page, pages)
    } else {
        String::new()
    };
    // A page equal to the count runs off the end and lists nothing.
    let current = if page > pages { pages - 1 } else { page.max(0) };
    let start = (AVE_PAGE_SIZE.to_i32() * current).to_usize();

    let mut body = String::new();
    for (name, id) in all.iter().skip(start).take(AVE_PAGE_SIZE) {
        let _ = write!(
            body,
            "<button action=\"bypass admin_ave_abnormal {name}\" align=left icon=teleport>\
             {name}({id})</button>"
        );
    }
    let pages_html = (pages > 0)
        .then(|| format!("<table width=280 cellspacing=0><tr>{page_links}</tr></table>"));
    super::menu::show_paged_list(
        world,
        client_id,
        "ave_abnormal.htm",
        ("abnormals", body),
        pages_html,
    );
    helpers::send_message(
        world,
        client_id,
        "Usage: //ave_abnormal <AbnormalVisualEffect> [radius]",
    );
}

pub(crate) fn push_admin_visuals(world: &mut World, target: i32) {
    if world
        .objects
        .has_component::<data::model::door::Door>(&target)
    {
        return;
    }
    if !world.objects.has_component::<Player>(&target) {
        if crate::game_loop::servitor::owner_of(world, target).is_some() {
            crate::game_loop::servitor::broadcast_summon_info(world, target, false);
        } else {
            crate::game_loop::npc::object_info::update_abnormal_visual_effects(world, target);
        }
        return;
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
    crate::game_loop::skills::effects::refresh_abnormal_visuals(world, target);
}

pub(super) fn admin_ave_abnormal(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    use data::model::components::player::AdminVisuals;

    let first = args.first().copied();
    let page = match first {
        None => Some(0),
        Some(a) => a.parse::<i32>().ok(),
    };
    if let Some(page) = page {
        show_ave_menu(world, client_id, page);
        return;
    }
    let name = first.unwrap_or_default();
    let Some(ave) = name
        .bytes()
        .all(|b| !b.is_ascii_lowercase())
        .then(|| data::model::skill::abnormal::abnormal_visual_client_id(name))
        .flatten()
    else {
        return;
    };
    let radius = if args.len() == 2 {
        args[1]
            .parse::<i32>()
            .ok()
            .filter(|_| args[1].bytes().all(|b| b.is_ascii_digit()))
    } else {
        None
    }
    .unwrap_or(0);

    let single = radius <= 0;
    let targets: Vec<i32> = if single {
        let target = target::current(world, object_id).unwrap_or(object_id);
        if !is_creature_or_door(world, target) {
            send_sm_bare_to_client(world, client_id, server_packets::sm_ids::NOTHING_HAPPENED);
            return;
        }
        vec![target]
    } else {
        super::lookup::creatures_in_range(world, object_id, radius, true, true)
    };

    for target in &targets {
        match world.objects.get_component_mut::<AdminVisuals>(target) {
            Some(v) => {
                if let Some(pos) = v.0.iter().position(|&x| x == ave) {
                    v.0.remove(pos);
                } else {
                    v.0.push(ave);
                }
            }
            None => {
                world
                    .objects
                    .add_components(target, AdminVisuals(vec![ave]));
            }
        }
        push_admin_visuals(world, *target);
    }
    let line = if single {
        format!(
            "{} affected by {name} abnormal visual effect.",
            helpers::object_name(world, targets[0])
        )
    } else {
        format!(
            "Affected all characters in radius {} by {name} abnormal visual effect.",
            args[1]
        )
    };
    helpers::send_message(world, client_id, &line);
}
