use std::str::FromStr;

pub(crate) fn parse_tuples_separated_by_semicolon<C, A, B>(raw: &str) -> C
where
    C: FromIterator<(A, B)>,
    A: FromStr,
    B: FromStr,
{
    parse_pairs(raw, ',')
}

#[must_use]
pub fn parse_pairs<C, A, B>(raw: &str, separator: char) -> C
where
    C: FromIterator<(A, B)>,
    A: FromStr,
    B: FromStr,
{
    commons::util::parse_pairs_with(raw, separator, |a| a.parse().ok(), |b| b.parse().ok())
}
