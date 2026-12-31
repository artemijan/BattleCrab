//! `AdminFence` — put up a fence where the GM stands, open, close, hide or
//! remove it, list them all and go to one.
//!
//! Java bugs fixed here (**F267**): the list links
//! every page but the last, so the eleventh fence cannot be reached. After a
//! removal it is empty when that page has gone. A fence without a name is
//! called "null". `//gofence` goes to any object.

use crate::game_loop::helpers::{instance_of, nth_arg, send_message};
use crate::game_loop::space::fences::{self, Fence};
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::fence_data::{FenceState, FenceTemplate};
use std::fmt::Write as _;

const PER_PAGE: usize = 10;

pub(super) fn admin_fence(
    world: &mut World,
    client_id: u32,
    gm: i32,
    command: &str,
    args: &[&str],
) {
    let arg = |i| nth_arg::<i32>(args, i);
    let fence = arg(0).filter(|oid| world.objects.has_component::<Fence>(oid));
    match command {
        "admin_addfence" => {
            let (Some(width), Some(length), Some(height)) = (arg(0), arg(1), arg(2)) else {
                send_message(
                    world,
                    client_id,
                    "Format must be: //addfence <width> <length> <height>",
                );
                return;
            };
            if width < 1 || length < 1 {
                send_message(
                    world,
                    client_id,
                    "Width and length values must be positive numbers.",
                );
                return;
            }
            if !(1..=3).contains(&height) {
                send_message(world, client_id, "The range for height can only be 1-3.");
                return;
            }
            let Some(at) = maybe_position(world, gm) else {
                return;
            };
            let instance = instance_of(world, gm);
            let template = FenceTemplate {
                x: at.x,
                y: at.y,
                z: at.z,
                width,
                length,
                height,
                ..Default::default()
            };
            fences::spawn(world, template, instance);
            send_message(world, client_id, "Fence added successfully.");
        }
        "admin_setfencestate" => {
            let (Some(_), Some(number)) = (arg(0), arg(1)) else {
                send_message(
                    world,
                    client_id,
                    "Format must be: //setfencestate <fenceObjectId> <fenceState>",
                );
                return;
            };
            let state = usize::try_from(number)
                .ok()
                .and_then(|n| FenceState::ALL.get(n).copied());
            match (state, fence) {
                (None, _) => send_message(
                    world,
                    client_id,
                    "Specified FenceType is out of range. Only 0-3 are permitted.",
                ),
                (_, None) => send_message(world, client_id, "Target is not a fence."),
                (Some(state), Some(fence)) => {
                    fences::set_state(world, fence, state);
                    let text = format!(
                        "Fence {}'s state has been changed to {}",
                        label(world, fence),
                        state.into_str()
                    );
                    send_message(world, client_id, &text);
                }
            }
        }
        // Java's catch: an id that does not parse (or is missing).
        "admin_removefence" | "admin_gofence" if arg(0).is_none() => {
            send_message(
                world,
                client_id,
                "Invalid object ID or target was not found.",
            );
            if command == "admin_removefence" {
                list(world, client_id, 0);
            }
        }
        "admin_removefence" => {
            match fence {
                Some(fence) => {
                    fences::remove(world, fence);
                    send_message(world, client_id, "Fence removed successfully.");
                }
                None => send_message(world, client_id, "Target is not a fence."),
            }
            list(world, client_id, 0);
        }
        "admin_gofence" => match fence.and_then(|f| maybe_position(world, f)) {
            Some(at) => super::death::teleport_player(world, gm, at.x, at.y, at.z),
            None => send_message(world, client_id, "Target is not a fence."),
        },
        _ => list(world, client_id, arg(0).unwrap_or(0).to_usize()),
    }
}

fn label(world: &World, fence: i32) -> String {
    world
        .objects
        .get_component::<Fence>(&fence)
        .filter(|f| !f.name.is_empty())
        .map_or_else(|| fence.to_string(), |f| format!("{}[{fence}]", f.name))
}

fn list(world: &World, client_id: u32, page: usize) {
    let pages = world.fences.len().div_ceil(PER_PAGE);
    let page = page.min(pages.saturating_sub(1));
    let mut rows = String::new();
    for &fence in world.fences.iter().skip(page * PER_PAGE).take(PER_PAGE) {
        let _ = write!(rows, "<tr><td>{}</td>", label(world, fence));
        for (name, action) in [
            ("Go", format!("admin_gofence {fence}")),
            ("Hide", format!("admin_setfencestate {fence} 0")),
            ("Off", format!("admin_setfencestate {fence} 1")),
            ("On", format!("admin_setfencestate {fence} 2")),
            ("X", format!("admin_removefence {fence}")),
        ] {
            let _ = write!(
                rows,
                "<td><button value=\"{name}\" action=\"bypass -h {action}\" width=30 height=21 \
                 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td>"
            );
        }
        rows.push_str("</tr>");
    }
    let page_links = if pages > 1 {
        let links =
            super::spawn::default_pager("bypass -h admin_listfence", page.to_i32(), pages.to_i32());
        format!("<table width=280 cellspacing=0><tr>{links}</tr></table>")
    } else {
        String::new()
    };
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "fences.htm",
        &[("fences", rows), ("pages", page_links)],
    );
}
