//! Which browser origins may call this API with credentials.
//!
//! The rule is "`battlecrab.com` and its subdomains, nothing else". That is a
//! suffix match, and a naive suffix match is a security hole: `ends_with(
//! "battlecrab.com")` also accepts `evilbattlecrab.com`, which an attacker can
//! register. Every comparison below is therefore explicit about label
//! boundaries, scheme, and ports, and the tests are written adversarially.
//!
//! Getting this wrong is not a cosmetic bug — an accepted origin can drive a
//! logged-in user's account, because CORS here is credentialed.

/// One entry from `AllowedOrigins`.
#[derive(Debug, Clone, PartialEq)]
pub enum OriginRule {
    /// A full origin, matched exactly (`http://localhost:3000`).
    Exact(String),
    /// A registrable domain: matches the domain itself and any subdomain,
    /// over HTTPS only (`battlecrab.com`).
    Domain(String),
}

#[derive(Debug, Clone, Default)]
pub struct OriginPolicy {
    rules: Vec<OriginRule>,
}

impl OriginPolicy {
    /// Parses a comma-separated list.
    ///
    /// An entry containing `://` is an exact origin; anything else is a domain
    /// (a leading `*.` is accepted and ignored, since `*.battlecrab.com` is the
    /// obvious way to write it).
    pub fn parse(raw: &str) -> Self {
        let rules = raw
            .split(',')
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
            .map(|entry| {
                let entry = entry.trim_end_matches('/').to_ascii_lowercase();
                if entry.contains("://") {
                    OriginRule::Exact(entry)
                } else {
                    OriginRule::Domain(entry.trim_start_matches("*.").to_string())
                }
            })
            .collect();
        Self { rules }
    }

    /// Adds one exact origin to the policy. Exact rules never widen to
    /// subdomains or other ports, which is what makes this safe to call for
    /// dev-only origins.
    pub fn push_exact(&mut self, origin: &str) {
        self.rules.push(OriginRule::Exact(
            origin.trim_end_matches('/').to_ascii_lowercase(),
        ));
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    #[must_use]
    pub fn rules(&self) -> &[OriginRule] {
        &self.rules
    }

    /// Whether an `Origin` header value is allowed.
    #[must_use]
    pub fn allows(&self, origin: &str) -> bool {
        let origin = origin.trim();
        // "null" is what a sandboxed iframe or a file:// page sends. Never trust it.
        if origin.is_empty() || origin.eq_ignore_ascii_case("null") {
            return false;
        }
        let origin = origin.to_ascii_lowercase();

        self.rules.iter().any(|rule| match rule {
            OriginRule::Exact(allowed) => *allowed == origin,
            OriginRule::Domain(domain) => matches_domain(&origin, domain),
        })
    }
}

/// `https://<domain>` or `https://<label>.<domain>`, with an optional port.
///
/// HTTPS only: allowing `http://battlecrab.com` would let anyone who can
/// intercept plaintext present themselves as a trusted origin.
fn matches_domain(origin: &str, domain: &str) -> bool {
    let Some(host_port) = origin.strip_prefix("https://") else {
        return false;
    };

    // An Origin is scheme + host + port and nothing else. Anything with a path,
    // query, fragment, or credentials is malformed — reject rather than parse.
    if host_port.is_empty()
        || host_port.contains('/')
        || host_port.contains('?')
        || host_port.contains('#')
        || host_port.contains('@')
    {
        return false;
    }

    // Strip a port, but only when it really is one: `:` followed by digits.
    // (An IPv6 literal would contain brackets; those never match a domain, and
    // the bracket check below rejects them outright.)
    if host_port.contains('[') || host_port.contains(']') {
        return false;
    }
    let host = match host_port.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => host,
        Some(_) => return false, // a colon that isn't a valid port
        None => host_port,
    };

    // Every DNS label must be non-empty. One check covers a leading dot
    // (".battlecrab.com"), a trailing dot ("battlecrab.com.", a distinct FQDN
    // browsers never send) and doubled dots ("..battlecrab.com") — the last of
    // which slipped past an earlier "prefix is longer than one char" version of
    // this function.
    if host.is_empty() || host.split('.').any(str::is_empty) {
        return false;
    }

    if host == domain {
        return true;
    }

    // Subdomain: must end with ".<domain>". The leading dot is what keeps
    // `evilbattlecrab.com` out — it ends with `battlecrab.com` but not with
    // `.battlecrab.com`.
    host.ends_with(&format!(".{domain}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> OriginPolicy {
        OriginPolicy::parse("battlecrab.com")
    }

    #[test]
    fn a_domain_rule_allows_the_domain_and_its_subdomains_over_https() {
        let p = policy();
        for (origin, allowed, why) in [
            ("https://battlecrab.com", true, "the domain"),
            ("https://www.battlecrab.com", true, "a subdomain"),
            ("https://api.battlecrab.com", true, "a subdomain"),
            ("https://static.battlecrab.com", true, "a subdomain"),
            (
                "https://deep.nested.battlecrab.com",
                true,
                "a nested subdomain",
            ),
            ("HTTPS://API.BattleCrab.COM", true, "case does not matter"),
            ("https://battlecrab.com:8443", true, "a port"),
            ("https://api.battlecrab.com:8443", true, "a port"),
            ("https://battlecrab.com:notaport", false, "not a port"),
            ("https://battlecrab.com:", false, "not a port"),
            // The whole point: a plain ends_with() would accept these.
            ("https://evilbattlecrab.com", false, "a lookalike"),
            ("https://notbattlecrab.com", false, "a lookalike"),
            ("https://xbattlecrab.com", false, "a lookalike"),
            ("https://battlecrab.com.evil.example", false, "a prefix"),
            ("https://battlecrab.company", false, "a prefix"),
            ("http://battlecrab.com", false, "plain http"),
            ("http://www.battlecrab.com", false, "plain http"),
            ("null", false, "junk"),
            ("", false, "junk"),
            ("   ", false, "junk"),
            ("battlecrab.com", false, "no scheme"),
            ("file://battlecrab.com", false, "another scheme"),
            ("ftp://battlecrab.com", false, "another scheme"),
            ("https://", false, "no host"),
            (
                "https://evil.example/https://battlecrab.com",
                false,
                "a path",
            ),
            ("https://battlecrab.com/path", false, "a path"),
            ("https://battlecrab.com?x=1", false, "a query"),
            ("https://battlecrab.com#f", false, "a fragment"),
            ("https://user@battlecrab.com", false, "a user"),
            ("https://evil.example@battlecrab.com", false, "a user"),
            ("https://.battlecrab.com", false, "an empty label"),
            ("https://..battlecrab.com", false, "an empty label"),
            ("https://battlecrab.com.", false, "a trailing dot"),
            ("https://[::1]", false, "IPv6"),
            ("https://[::1]:8443", false, "IPv6"),
        ] {
            assert_eq!(p.allows(origin), allowed, "{origin:?}: {why}");
        }
    }

    #[test]
    fn exact_entries_match_only_themselves() {
        let p = OriginPolicy::parse("http://localhost:3000");
        assert!(p.allows("http://localhost:3000"));
        assert!(!p.allows("http://localhost:3001"));
        assert!(!p.allows("https://localhost:3000"));
        assert!(!p.allows("http://evil.example"));
    }

    #[test]
    fn parses_mixed_entries_and_wildcard_syntax() {
        let p = OriginPolicy::parse(" *.battlecrab.com , http://localhost:3000/ ,, ");
        assert_eq!(
            p.rules(),
            &[
                OriginRule::Domain("battlecrab.com".into()),
                OriginRule::Exact("http://localhost:3000".into()),
            ]
        );
        assert!(p.allows("https://api.battlecrab.com"));
        assert!(p.allows("http://localhost:3000"));
        assert!(!p.allows("https://evil.example"));
    }

    #[test]
    fn push_exact_adds_only_that_origin() {
        let mut p = policy();
        p.push_exact("http://localhost:3000/");
        assert!(p.allows("http://localhost:3000"));
        assert!(p.allows("HTTP://LOCALHOST:3000"));
        // Still exact: no other port, scheme, or lookalike host rides along.
        assert!(!p.allows("http://localhost:3001"));
        assert!(!p.allows("https://localhost:3000"));
        assert!(!p.allows("http://localhost.evil.example:3000"));
        // And the configured rules are untouched.
        assert!(p.allows("https://battlecrab.com"));
        assert!(!p.allows("https://evilbattlecrab.com"));
    }

    #[test]
    fn an_empty_policy_allows_nothing() {
        let p = OriginPolicy::parse("");
        assert!(p.is_empty());
        assert!(!p.allows("https://battlecrab.com"));
    }
}
