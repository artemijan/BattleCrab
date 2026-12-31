use crate::game_loop::quests::QuestCtx;

/// The datapack's pages still carry quest `other`'s buttons, turned here to
/// `own`; an answer that is already html stays.
#[expect(
    clippy::case_sensitive_file_extension_comparisons,
    reason = "our own page names are lower case"
)]
pub(in crate::scripts) fn own_links(
    ctx: &QuestCtx,
    answer: Option<String>,
    [other, own]: [&str; 2],
) -> Option<String> {
    let page = answer?;
    if !page.ends_with(".htm") && !page.ends_with(".html") {
        return Some(page);
    }
    Some(ctx.get_htm(&page).replace(other, own))
}
