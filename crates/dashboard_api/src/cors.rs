//! The CORS here is credentialed, so an accepted origin can drive a user's
//! account: a domain match must respect label boundaries
//! (`evilbattlecrab.com`), scheme and port.

#[derive(Debug, Clone, PartialEq)]
pub enum OriginRule {
    Exact(String),
    Domain(String),
}

#[derive(Debug, Clone, Default)]
pub struct OriginPolicy {
    rules: Vec<OriginRule>,
}

impl OriginPolicy {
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

    #[must_use]
    pub fn allows(&self, origin: &str) -> bool {
        let origin = origin.trim();
        // "null" comes from sandboxed iframes and file:// pages: never trust
        // it.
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

/// HTTPS only: a plaintext origin could be forged by an interceptor.
fn matches_domain(origin: &str, domain: &str) -> bool {
    let Some(host_port) = origin.strip_prefix("https://") else {
        return false;
    };

    if host_port.is_empty()
        || host_port.contains('/')
        || host_port.contains('?')
        || host_port.contains('#')
        || host_port.contains('@')
    {
        return false;
    }

    if host_port.contains('[') || host_port.contains(']') {
        return false;
    }
    let host = match host_port.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => host,
        Some(_) => return false,
        None => host_port,
    };

    // Every DNS label must be non-empty: rejects leading, trailing and doubled
    // dots.
    if host.is_empty() || host.split('.').any(str::is_empty) {
        return false;
    }

    if host == domain {
        return true;
    }

    // The leading dot keeps `evilbattlecrab.com` out.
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
        assert!(!p.allows("http://localhost:3001"));
        assert!(!p.allows("https://localhost:3000"));
        assert!(!p.allows("http://localhost.evil.example:3000"));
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
