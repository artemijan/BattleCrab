//! Quests whose pages in the datapack still carry another quest's buttons:
//! Energy Supply Cutoff Plan (10539), Exalted, Reaching Another Level (10873).

use crate::game_loop::quests::QuestCtx;

/// The page `answer` names, with the buttons of quest `other` turned to
/// `own`. An answer that is html already (one of the server's own pages) stays.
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
