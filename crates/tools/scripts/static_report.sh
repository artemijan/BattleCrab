#!/usr/bin/env bash
# Local static-analysis report: duplication, strict lints, dependencies.
# Nothing here fails a build; it prints numbers to compare between runs.
#
#   crates/tools/scripts/static_report.sh
#
# Needs: bun (for jscpd), and once
#   cargo install similarity-rs cargo-machete cargo-deny --locked
# Full outputs land in target/static-report/.
set -uo pipefail
cd "$(git rev-parse --show-toplevel)"
out=target/static-report
mkdir -p "$out"

echo "== Cross-file clones (jscpd, .jscpd.json)"
bunx jscpd@4 crates >/dev/null 2>&1
python3 - "$out/jscpd/jscpd-report.json" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))
t = d["statistics"]["total"]
print(f'  {t["clones"]} clones, {t["duplicatedLines"]} duplicated lines ({t["percentage"]}%) in {t["sources"]} files')
def short(p): return p.split("crates/")[-1]
engine = [c for c in d["duplicates"] if "/scripts/" not in c["firstFile"]["name"] or "/scripts/" not in c["secondFile"]["name"]]
print(f"  outside scripts/: {len(engine)}")
for c in sorted(engine, key=lambda c: -c["lines"])[:20]:
    a, b = c["firstFile"], c["secondFile"]
    print(f'    {c["lines"]:4d}  {short(a["name"])}:{a["start"]}  <->  {short(b["name"])}:{b["start"]}')
PY

echo "== Near-duplicate functions in one file (similarity-rs, 95%, 15+ lines)"
similarity-rs crates -t 0.95 -m 15 --skip-test --exclude tests --exclude generated \
    --exclude migration >"$out/similarity.txt" 2>&1
echo "  $(grep -c 'Similarity:' "$out/similarity.txt") pairs (see $out/similarity.txt)"

echo "== Strict clippy, non-test code (warnings per lint)"
cargo clippy --workspace --lib --bins --message-format=json -- \
    -W clippy::unwrap_used -W clippy::expect_used -W clippy::panic \
    -W clippy::indexing_slicing -W clippy::string_slice \
    -W clippy::cast_possible_truncation -W clippy::cast_sign_loss -W clippy::cast_possible_wrap \
    -W clippy::too_many_lines -W clippy::cognitive_complexity \
    -W clippy::allow_attributes_without_reason -W clippy::needless_pass_by_value \
    -W clippy::redundant_clone -W unreachable_pub \
    >"$out/clippy-strict.json" 2>/dev/null
python3 - "$out/clippy-strict.json" <<'PY'
import collections, json, sys
by = collections.Counter()
for line in open(sys.argv[1]):
    try: m = json.loads(line)
    except ValueError: continue
    if m.get("reason") != "compiler-message": continue
    msg = m["message"]; code = (msg.get("code") or {}).get("code")
    spans = [s for s in msg["spans"] if s.get("is_primary")]
    if code and spans and "generated.rs" not in spans[0]["file_name"]:
        by[code] += 1
for code, n in by.most_common():
    print(f"  {n:6d}  {code}")
PY

echo "== Unused dependencies (cargo-machete)"
cargo machete 2>/dev/null | grep -E "^\S+ -- |^\s+\S+$" | sed 's/^/  /'

echo "== Advisories (cargo-deny)"
cargo deny check advisories 2>&1 | grep -E "^(error|warning)\[(vulnerability|unsound|unmaintained|yanked)" | sort | uniq -c | sed 's/^/  /'
