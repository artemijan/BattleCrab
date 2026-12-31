//! `rust-embed` fails to compile without `web/dashboard/dist`, so it is created
//! here. Bun is deliberately not run: a machine without it must still build.

use std::path::PathBuf;

fn main() {
    let manifest_dir =
        std::env::var("CARGO_MANIFEST_DIR").expect("cargo always sets CARGO_MANIFEST_DIR");
    let dist = PathBuf::from(manifest_dir).join("../../web/dashboard/dist");

    if let Err(e) = std::fs::create_dir_all(&dist) {
        panic!("cannot create {} for the embedded SPA: {e}", dist.display());
    }

    println!("cargo:rerun-if-changed={}", dist.display());

    let is_empty = std::fs::read_dir(&dist).map_or(true, |mut entries| entries.next().is_none());

    if is_empty {
        println!(
            "cargo:warning=web/dashboard/dist is empty — dashboard_api will serve a \
             'frontend not built' placeholder. Run `bun install && bun run build` in \
             web/dashboard to build the SPA."
        );
    }
}
