//! `AdminFence`, ported against Java: `//addfence`, `//setfencestate`,
//! `//removefence`, `//listfence` and `//gofence` ([`admin_fence`]).
//!
//! Java's quirks, kept as written:
//!
//! - **`//setfencestate`'s format line says "mustr"**.
//! - **`//removefence` always ends on the list's first page**, whatever
//!   happened.
//! - **`//listfence` parses its page outside any `try`**: a bad one is the
//!   handler's `NumberFormatException` line.
//! - **`//gofence` goes to any object**, not only a fence, and says nothing
//!   for an id that is not in the world.
//! - A fence placed by `//addfence` has no name: the list shows its id and
//!   `//setfencestate` names it "null".

use crate::game_loop::helpers::{instance_of, send_sys_message};
use crate::game_loop::space::fences;
use crate::game_loop::space::position::maybe_position;
use crate::model::fence::{Fence, FenceState};
use crate::world::World;

/// `PageBuilder.newBuilder(…, 10, …)`.
const PAGE_LIMIT: usize = 10;

/// `AdminFence.onCommand`.
pub(super) fn admin_fence(world: &mut World, client_id: u32, gm: i32, full: &str) {
    // `StringTokenizer(command, " ")`.
    let mut st = full.split(' ').filter(|t| !t.is_empty());
    let cmd = st.next().unwrap_or("");
    let mut int = || st.next().and_then(|t| t.parse::<i32>().ok());
    match cmd {
        "admin_addfence" => {
            let (Some(width), Some(length), Some(height)) = (int(), int(), int()) else {
                send_sys_message(
                    world,
                    client_id,
                    "Format must be: //addfence <width> <length> <height>",
                );
                return;
            };
            if width < 1 || length < 1 {
                send_sys_message(
                    world,
                    client_id,
                    "Width and length values must be positive numbers.",
                );
                return;
            }
            if !(1..=3).contains(&height) {
                send_sys_message(world, client_id, "The range for height can only be 1-3.");
                return;
            }
            let Some(p) = maybe_position(world, gm) else {
                return;
            };
            let instance = instance_of(world, gm);
            fences::spawn_fence(
                world,
                (p.x, p.y, p.z),
                None,
                (width, length, height),
                instance,
                FenceState::Closed,
            );
            send_sys_message(world, client_id, "Fence added successfully.");
        }
        "admin_setfencestate" => {
            let (Some(object_id), Some(ordinal)) = (int(), int()) else {
                send_sys_message(
                    world,
                    client_id,
                    "Format mustr be: //setfencestate <fenceObjectId> <fenceState>",
                );
                return;
            };
            let Some(&state) = usize::try_from(ordinal)
                .ok()
                .and_then(|i| FenceState::ALL.get(i))
            else {
                send_sys_message(
                    world,
                    client_id,
                    &format!(
                        "Specified FenceType is out of range. Only 0-{} are permitted.",
                        FenceState::ALL.len() - 1
                    ),
                );
                return;
            };
            if fences::is_fence(world, object_id) {
                fences::set_state(world, object_id, state);
                let name = world
                    .objects
                    .get_component::<Fence>(&object_id)
                    .and_then(|f| f.name.clone())
                    .unwrap_or_else(|| "null".into());
                send_sys_message(
                    world,
                    client_id,
                    &format!(
                        "Fence {name}[{object_id}]'s state has been changed to {}",
                        state.name()
                    ),
                );
            } else {
                send_sys_message(world, client_id, "Target is not a fence.");
            }
        }
        "admin_removefence" => {
            match int() {
                Some(object_id) if fences::is_fence(world, object_id) => {
                    fences::delete_me(world, object_id);
                    send_sys_message(world, client_id, "Fence removed successfully.");
                }
                Some(_) => send_sys_message(world, client_id, "Target is not a fence."),
                None => send_sys_message(
                    world,
                    client_id,
                    "Invalid object ID or target was not found.",
                ),
            }
            send_html(world, client_id, 0);
        }
        "admin_listfence" => {
            let page = match st.next() {
                None => 0,
                Some(t) => match t.parse::<i32>() {
                    Ok(p) => p,
                    Err(_) => return super::handler_nfe(world, client_id, full, t),
                },
            };
            send_html(world, client_id, page);
        }
        "admin_gofence" => match int() {
            Some(object_id) => {
                if let Some(p) = maybe_position(world, object_id) {
                    crate::game_loop::combat::death::teleport_player(world, gm, p.x, p.y, p.z);
                }
            }
            None => send_sys_message(
                world,
                client_id,
                "Invalid object ID or target was not found.",
            ),
        },
        _ => {}
    }
}

/// `AdminFence.sendHtml`: `fences.htm`, ten fences a page.
fn send_html(world: &World, client_id: u32, page: i32) {
    let ids: Vec<i32> = world.fences.iter().copied().collect();
    let (range, pager, pages) =
        super::skills::page_of(&ids, page, "bypass -h admin_listfence", PAGE_LIMIT);
    let button = |value: &str, action: String| {
        format!(
            "<button value=\"{value}\" action=\"bypass -h {action}\" width=30 height=21 \
             back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\">"
        )
    };
    let mut sb = String::new();
    for &id in &ids[range] {
        let name = world
            .objects
            .get_component::<Fence>(&id)
            .and_then(|f| f.name.clone())
            .unwrap_or_else(|| id.to_string());
        sb.push_str(&format!(
            "<tr><td>{name}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            button("Go", format!("admin_gofence {id}")),
            button("Hide", format!("admin_setfencestate {id} 0")),
            button("Off", format!("admin_setfencestate {id} 1")),
            button("On", format!("admin_setfencestate {id} 2")),
            button("X", format!("admin_removefence {id}")),
        ));
    }
    let pages_html = if pages > 1 {
        format!("<table width=280 cellspacing=0><tr>{pager}</tr></table>")
    } else {
        String::new()
    };
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "fences.htm",
        &[("pages", pages_html), ("fences", sb)],
    );
}
