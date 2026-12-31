use std::str::FromStr;

/// Parse format `id,seconds;id,seconds;…`. Malformed pairs are
/// skipped rather than failing the boot, matching Java's lenient split.
pub(crate) fn parse_tuples_separated_by_semicolon<C, A, B>(raw: &str) -> C
where
    C: FromIterator<(A, B)>,
    A: FromStr,
    B: FromStr,
{
    parse_pairs(raw, ',')
}

/// `a,b;a,b;…` with any separator inside the pair; malformed pairs are skipped.
#[must_use]
pub fn parse_pairs<C, A, B>(raw: &str, separator: char) -> C
where
    C: FromIterator<(A, B)>,
    A: FromStr,
    B: FromStr,
{
    raw.split(';')
        .filter_map(|pair| {
            let (a, b) = pair.split_once(separator)?;
            Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
        })
        .collect()
}
