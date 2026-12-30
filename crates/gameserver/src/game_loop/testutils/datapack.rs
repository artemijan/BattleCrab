//! A throwaway datapack, for a loader or a made-up skill.

/// The same with `xml` as the only file of the folder `dir`.
pub(crate) fn with_datapack_file<T>(dir: &str, xml: &str, load: impl FnOnce(&str) -> T) -> T {
    with_datapack_files(&[(&format!("{dir}/test.xml"), xml)], load)
}

/// The skills of one made-up `<list>`, through the real loader.
pub(crate) fn skills_from_xml(xml: &str) -> data::skill_data::SkillData {
    with_datapack_file(
        data::skill_data::SKILLS_DIR,
        xml,
        data::skill_data::SkillData::load_from,
    )
}

/// Run `load` on a throwaway datapack root (ending in `/`, as the loaders
/// expect) that holds just `files`, each a path below the root and its text.
pub(crate) fn with_datapack_files<T>(files: &[(&str, &str)], load: impl FnOnce(&str) -> T) -> T {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let root = std::env::temp_dir().join(format!(
        "l2r_datapack_{}_{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    for (path, text) in files {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    let out = load(&format!("{}/", root.display()));
    let _ = std::fs::remove_dir_all(root);
    out
}
