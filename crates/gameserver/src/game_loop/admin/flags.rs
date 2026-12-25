//! GM flag toggles — `AdminInvul`/`AdminUndying`/`AdminHide`. Each flips a bit
//! in [`AdminFlags`](AdminFlags) on the GM or the
//! targeted player.

use crate::game_loop::combat::target;
use crate::game_loop::helpers;
use crate::game_loop::helpers::send_sm_bare_to_client;
use crate::game_loop::helpers::send_to_client;
use crate::model::Player;
use crate::model::components::player::AdminFlags;
use crate::network::server_packets;
use crate::world::World;
/// The GM flags togglable via `AdminFlags`.
#[derive(Clone, Copy)]
pub(super) enum GmFlag {
    Invul,
    Undying,
}

impl GmFlag {
    /// The word Java's `toggleInvul`/`toggleUndying` put after "now"/"made X".
    fn state(self, on: bool) -> &'static str {
        match (self, on) {
            (_, false) => "mortal.",
            (GmFlag::Invul, true) => "invulnerable.",
            (GmFlag::Undying, true) => "undying.",
        }
    }
}

/// Flip a GM flag on `target`, returning its new state.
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

/// Send `ExUserInfoAbnormalVisualEffect` to the GM's own client so the
/// invisible state is actually rendered on the character (the STEALTH glow),
/// or cleared when visible again (Java sends it on every invis toggle).
fn send_invisible_visual(world: &World, client_id: u32, object_id: i32, invisible: bool) {
    // Keep the current transform id in the packet so toggling invisibility on a
    // transformed GM doesn't drop the transform model.
    let transform = world
        .objects
        .get_component::<Player>(&object_id)
        .map_or(0, |p| p.transform_id);
    // Carry the buff-driven visuals through too, so toggling invisibility on a
    // stunned/poisoned GM doesn't wipe those from their own view.
    let visuals = crate::game_loop::skills::abnormal::visual_effects(world, object_id);
    send_to_client(
        world,
        client_id,
        crate::network::user_info::ex_user_info_abnormal_visual_effect(
            object_id, invisible, transform, &visuals,
        ),
    );
}

/// `AdminHide`'s `//hide on|off` — Java `Player.setHiding`: silence,
/// invulnerability and invisibility move together. The argument is required
/// ("//hide [on|off]" otherwise), and asking for the state already held is
/// "Currently, you cannot be seen." / "Currently, you can be seen.".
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
    // `setSilenceMode` redraws the chat-block icon.
    helpers::send_etc_status_update(world, client_id, object_id);
    set_hidden(world, client_id, object_id, hide);
}

/// The gm_menu "Invis" button (`admin_invis_menu`): Java toggles invisibility
/// alone (not `setHiding`'s silence and invulnerability) on the current state
/// and re-serves `gm_menu.htm` so the panel stays up.
pub(super) fn admin_invis_menu(world: &mut World, client_id: u32, object_id: i32) {
    let hidden = world
        .objects
        .get_component::<AdminFlags>(&object_id)
        .is_some_and(|f| f.hidden);
    set_hidden(world, client_id, object_id, !hidden);
    super::menu::show_admin_html(world, client_id, "gm_menu.htm");
}

/// `admin_setinvis` — toggle invisibility on the targeted creature: "You've
/// made NAME invisible." / "visible." to the GM, nothing to the target; no
/// creature target is INVALID_TARGET. A player goes through the GM hide path
/// (`broadcastUserInfo` and the owner's visual update), a summon through
/// `Summon.setInvisible`, any other NPC through `WorldObject.setInvisible`
/// (shown to GMs only while hidden).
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
            .has_component::<crate::model::components::space::HiddenNpc>(&target);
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

/// Java `WorldObject.setInvisible` + the `admin_invis`/`admin_vis` packet
/// tail: on hide, every player targeting the GM drops the selection (with
/// `TargetUnselected`, same order as the visibility system's walk-away path)
/// before the `DeleteObject` lands; on unhide the visibility exchange
/// re-describes the GM to everyone (`broadcastInfo`). Either way the owner's
/// client gets the STEALTH abnormal-visual update. While hidden,
/// `visibility::send_char_info` and `player_info::broadcast_user_info` suppress
/// the CharInfo, and NPC aggro skips the GM (`notices_target`). Java also
/// aborts observers' in-flight attacks/casts and idles NPC AI on hide; the
/// port's mobs re-validate through `notices_target` instead.
///
/// Reached directly by `AdminEffects`' `admin_invis`/`admin_invisible`
/// (`hidden = true`) and `admin_vis`/`admin_visible` (`hidden = false`): Java
/// *sets* the state rather than toggling, so `//vis` while visible must stay
/// visible (the old toggle alias here hid you instead).
pub(super) fn set_hidden(world: &mut World, client_id: u32, object_id: i32, hidden: bool) {
    crate::game_loop::space::visibility::set_invisible(world, object_id, hidden);
    if hidden {
        helpers::send_message(world, client_id, "Now, you cannot be seen.");
    } else {
        helpers::send_message(world, client_id, "Now, you can be seen.");
    }
    send_invisible_visual(world, client_id, object_id, hidden);
}

/// `AdminAdmin`'s `//silence` — toggle message-refusal (chat block) mode on the
/// GM. Java `setSilenceMode` + the MESSAGE_REFUSAL/ACCEPTANCE_MODE system
/// message; the whisper handler refuses PMs to a silenced player.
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
    // Java `setSilenceMode` → `EtcStatusUpdate`: redraw the chat-block icon.
    helpers::send_etc_status_update(world, client_id, object_id);
    // Java re-shows the GM menu after toggling.
    super::menu::show_admin_html(world, client_id, "gm_menu.htm");
}

/// `//invul` / `//undying` — toggle the flag on the GM: "You are now
/// invulnerable." / "undying." / "mortal."; `//undying` re-serves
/// `gm_menu.htm`.
pub(super) fn toggle_flag(world: &mut World, client_id: u32, object_id: i32, flag: GmFlag) {
    let on = set_flag(world, object_id, flag);
    helpers::send_message(world, client_id, &format!("You are now {}", flag.state(on)));
    if matches!(flag, GmFlag::Undying) {
        super::menu::show_admin_html(world, client_id, "gm_menu.htm");
    }
}

/// Java `EnterWorld.runImpl`'s GM startup block (the `gmStartupProcess:`
/// label): apply the configured default GM state on login, each gated by the
/// matching `admin_*` access right — exactly as Java gates `admin_hide`,
/// `admin_invul`, `admin_invisible`, `admin_silence`, `admin_diet`. Runs once,
/// just before the enter-world visibility broadcast, so an invisible GM is
/// never described to nearby players in the first place (no `DeleteObject`
/// needed, unlike the runtime `//hide`).
///
/// The caller has already confirmed the player is a GM.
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

    // `GMStartupBuilderHide`: hide + the three retail "…is default for builder"
    // notices, then **break** — Java deliberately skips the rest so the custom
    // L2J invul/invis/silence/diet flags aren't stacked on the builder default.
    if gm.startup_builder_hide && world.data.admin.has_access("admin_hide", access_level) {
        // `setHiding(true)`: silence, invulnerability, invisibility.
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
        // Redraw the chat-block icon for a GM that logs in silenced.
        helpers::send_etc_status_update(world, client_id, object_id);
    }
    // `Player.onPlayerEnter`: `if (isGM() && !GM_STARTUP_BUILDER_HIDE)`, a
    // line for each mode the GM came in with.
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

/// `EnterWorld`'s two `SkillTreeData.addSkills(player, …)` calls — the GM
/// convenience kits, granted after `addGm`.
///
/// **Session-only.** Java passes `false` for the save flag, and the port
/// enforces that at the flush (`is_gm_skill` is filtered out there) rather
/// than here, because a GM who logs in once must not keep Super Haste in
/// `character_skills` afterwards — least of all after the config is turned
/// back off. Same shape as the transform-skill filter that flush already has.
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
            .get_component_mut::<crate::model::components::skills::SkillBook>(&object_id)
        {
            for (id, level) in skills {
                book.0.insert(id, level);
            }
            granted = true;
        }
    }
    if granted {
        // The client needs the new rows or the skills are unusable.
        let _ = client_id;
        super::refresh_skill_list(world, object_id);
    }
}

/// Java `AdminData.addGm(player, hidden)`: register the live GM with a
/// hidden-from-`/gmlist` flag of
/// `!GMStartupAutoList || !hasAccess("admin_gmliston")`.
///
/// **This flag is observable, and an earlier note here said it was not.** That
/// note claimed every `getAllGms` call site passes `includeHidden = true`;
/// `AdminData.sendListToPlayer` passes `player.isGM()`, so a plain player's
/// `/gmlist` filters on it. The rest of the note holds: nothing ever clears the
/// flag (`showGm`/`hideGm` have no callers and `//gmliston` only prints), and
/// the *broadcast* paths do pass `true`.
///
/// On this dist `GMStartupAutoList = False`, so the left disjunct is already
/// true and **every GM is hidden** — which is why a normal player's `/gmlist`
/// always answers "no GMs currently visible". See
/// [`super::handle_request_gm_list`].
fn register_gm(world: &mut World, object_id: i32, access_level: i32) {
    let hidden = !world.data.gm.startup_auto_list
        || !world.data.admin.has_access("admin_gmliston", access_level);
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.gm_hidden = hidden;
    }
}

/// Java `isCreature()` for these commands: a player, an NPC or a door (Java's
/// `Door` is a `Creature`; the port's `npc::is_creature` leaves doors out).
fn is_creature_or_door(world: &World, oid: i32) -> bool {
    crate::game_loop::npc::is_creature(world, oid)
        || world
            .objects
            .has_component::<crate::model::door::Door>(&oid)
}

/// `//setinvul` / `//setundying` — toggle the flag on the target: `//setinvul`
/// takes a player ("You must target a player."), `//setundying` any creature,
/// an NPC or a summon too ("You must target a creature."; an NPC's flag is
/// the one `damage_message::is_undying` reads). A player target is told "You
/// are now …"; the GM gets "You made X …" when the target is not the GM.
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

/// Entries per page of the effect list — Java's `PageBuilder.newBuilder(…, 100,
/// …)`. The 206 effects page as 100/100/6, and a full page of Java's markup
/// renders to ~11k characters, clear of the ~17k a `NpcHtmlMessage` may not
/// exceed.
const AVE_PAGE_SIZE: usize = 100;

/// The `//ave_abnormal` menu — `data/html/admin/ave_abnormal.htm` filled with a
/// button per `AbnormalVisualEffect` (Java pages `AbnormalVisualEffect.values()`
/// through `PageBuilder` + `DefaultPageHandler`/`ButtonsStyle`). Each button
/// re-enters the command with the effect name, which toggles it.
///
/// `AdminEffects` never calls `PageBuilder.pageHandler()`, so the pager is the
/// builder's default — **numbered** page buttons, not the `<< < > >>` strip of
/// `NextPrevPageHandler`, which this page never uses.
fn show_ave_menu(world: &World, client_id: u32, page: i32) {
    let all = crate::model::skill::abnormal::ABNORMAL_VISUAL_EFFECTS;
    // Java `PageBuilder.build()`: pages = ceil(n / size), render the pager only
    // past a single page, then clamp the page.
    let pages =
        (all.len() / AVE_PAGE_SIZE + usize::from(!all.len().is_multiple_of(AVE_PAGE_SIZE))) as i32;
    let pager = if pages > 1 {
        super::spawn::default_pager("bypass -h admin_ave_abnormal", page, pages)
    } else {
        String::new()
    };
    // Faithful to Java's `if (_currentPage > pages) _currentPage = pages - 1`:
    // the clamp tests `>`, not `>=`, so a hand-typed page *equal* to the count
    // (`//ave_abnormal 3` of 3) runs off the end and lists nothing. No pager
    // button can reach it — they only ever link 0..pages-1.
    let current = if page > pages { pages - 1 } else { page.max(0) };
    let start = (AVE_PAGE_SIZE as i32 * current).max(0) as usize;

    // Java's body handler: one full-width button per effect, no table around
    // them — the htm's own `<center>` lays them out.
    let mut body = String::new();
    for (name, id) in all.iter().skip(start).take(AVE_PAGE_SIZE) {
        body.push_str(&format!(
            "<button action=\"bypass admin_ave_abnormal {name}\" align=left icon=teleport>\
             {name}({id})</button>"
        ));
    }
    // Java wraps the pager whenever the list is non-empty (`getPages() > 0`).
    let pages_html = if pages > 0 {
        format!("<table width=280 cellspacing=0><tr>{pager}</tr></table>")
    } else {
        String::new()
    };
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "ave_abnormal.htm",
        &[("abnormals", body), ("pages", pages_html)],
    );
    helpers::send_message(
        world,
        client_id,
        "Usage: //ave_abnormal <AbnormalVisualEffect> [radius]",
    );
}

/// Java `Creature.updateAbnormalVisualEffects()` for a GM-pinned effect: the
/// owner's own client needs `ExUserInfoAbnormalVisualEffect`, everyone else
/// picks the set up from the `CharInfo` half of the `UserInfo` broadcast.
///
/// A `UserInfo` on its own is **not** enough — the abnormal set rides its own
/// packet — which is why `//para` used to change nothing a player could see
/// (GitHub #10).
pub(crate) fn push_admin_visuals(world: &mut World, target: i32) {
    // A door keeps `Creature.updateAbnormalVisualEffects`' empty body: the
    // effect is on it, nothing is drawn.
    if world
        .objects
        .has_component::<crate::model::door::Door>(&target)
    {
        return;
    }
    // An NPC's `updateAbnormalVisualEffects`: `NpcInfoAbnormalVisualEffect`
    // to its viewers; a summon's redraws its `SummonInfo`.
    if !world.objects.has_component::<Player>(&target) {
        if crate::game_loop::servitor::owner_of(world, target).is_some() {
            crate::game_loop::servitor::broadcast_summon_info(world, target, false);
        } else {
            crate::game_loop::npc::object_info::update_abnormal_visual_effects(world, target);
        }
        return;
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
    let Some(cid) = helpers::client_for_player(world, target) else {
        return;
    };
    let visuals = crate::game_loop::skills::abnormal::visual_effects(world, target);
    let transform = world
        .objects
        .get_component::<Player>(&target)
        .map_or(0, |p| p.transform_id);
    let hidden = world
        .objects
        .get_component::<AdminFlags>(&target)
        .is_some_and(|f| f.hidden);
    send_to_client(
        world,
        cid,
        crate::network::user_info::ex_user_info_abnormal_visual_effect(
            target, hidden, transform, &visuals,
        ),
    );
}

/// `AdminEffects`' `//ave_abnormal <NAME> [radius]` — **toggle** an abnormal
/// visual effect on the current target (or self when untargeted), or on
/// everyone within `radius`. Java's `performAbnormalVisualEffect` starts the
/// effect when absent and stops it when present, which is what makes the
/// command a toggle.
///
/// Now that the visual runtime exists (G19), this is just a pinned entry in
/// `AdminVisuals` folded alongside the buff-derived ones.
pub(super) fn admin_ave_abnormal(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    use crate::model::components::player::AdminVisuals;

    // Java: `if ((param1 != null) && !Util.isDigit(param1))` applies the
    // effect; anything else — no argument at all, or a page number from the
    // pager — opens the menu. The port only ever printed a usage line, so the
    // Game panel's "Abnormal Visual Effects" button led to a dead end.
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
    // `AbnormalVisualEffect.valueOf(param1)`: exact (case-sensitive) enum
    // name; an unknown one returns false with no message.
    let Some(ave) = (name.bytes().all(|b| !b.is_ascii_lowercase()))
        .then(|| crate::model::skill::abnormal::abnormal_visual_client_id(name))
        .flatten()
    else {
        return;
    };
    // The radius is read only when exactly one more token follows and it is
    // all digits.
    let radius = if args.len() == 2 {
        args[1]
            .parse::<i32>()
            .ok()
            .filter(|_| args[1].bytes().all(|b| b.is_ascii_digit()))
    } else {
        None
    }
    .unwrap_or(0);

    // Target set: every creature in radius (Java: every visible
    // `WorldObject`, the GM excluded; `performAbnormalVisualEffect` passes
    // over what is no creature), else the target, else self.
    let single = radius <= 0;
    let targets: Vec<i32> = if !single {
        super::creatures_in_range(world, object_id, radius, true, true)
    } else {
        let target = target::current(world, object_id).unwrap_or(object_id);
        if !is_creature_or_door(world, target) {
            send_sm_bare_to_client(world, client_id, server_packets::sm_ids::NOTHING_HAPPENED);
            return;
        }
        vec![target]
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
