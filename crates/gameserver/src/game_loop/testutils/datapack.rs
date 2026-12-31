//! A throwaway datapack, for a loader or a made-up skill.

/// [`data::dist::with_datapack_files`] with `xml` as the only file of the
/// folder `dir`.
pub(crate) fn with_datapack_file<T>(dir: &str, xml: &str, load: impl FnOnce(&str) -> T) -> T {
    data::dist::with_datapack_files(&[(&format!("{dir}/test.xml"), xml)], load)
}

/// The skills of one made-up `<list>`, through the real loader.
pub(crate) fn skills_from_xml(xml: &str) -> data::skill_data::SkillData {
    with_datapack_file(
        data::skill_data::SKILLS_DIR,
        xml,
        data::skill_data::SkillData::load_from,
    )
}
