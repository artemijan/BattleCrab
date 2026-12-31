//! Copied statements: the same few lines pasted into several functions.
//!
//! `cargo dupes` compares whole functions and closures, so a lookup or a guard
//! that is copied between functions which otherwise differ is invisible to it,
//! whatever its settings. This reads every statement, every run of statements
//! and every expression of the workspace, and counts the ones that occur more
//! than once.
//!
//! Two places are copies when they differ only in the names of their variables
//! and in their literals: the functions, fields, types and constants they name
//! are the same. A name counts as the same with its path written out or
//! imported (`combat::Intent` and `Intent`), but not under two different
//! modules (`heroes::Entity` and `pets::Entity`).
//!
//! ```sh
//! cargo nextest run -p copied_code                 # the copies in files you changed
//! ALL_COPIES=1 cargo nextest run -p copied_code    # every copy, once a limit is crossed
//! ```

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use quote::ToTokens;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};

/// How many places hold a copy, in the server's code and in its tests. Places,
/// not groups: one more paste of what is already copied counts too.
/// **They only go down**: give a new copy one owner, and lower the number when
/// a group is gone.
const LIMIT_CODE: usize = 0;
const LIMIT_TESTS: usize = 0;

/// Shorter pieces than this are how the language is written, not copies.
const MIN_LINES: usize = 5;
const MIN_TOKENS: usize = 40;
/// What stands in this many places is a copy when it is shorter too.
const MANY: usize = 5;
const MIN_TOKENS_OF_MANY: usize = 30;
/// The longest run of statements looked at in one piece.
const MAX_RUN: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Place {
    file: String,
    first: usize,
    last: usize,
}

impl Place {
    fn meets(&self, other: &Place) -> bool {
        self.file == other.file && self.first <= other.last && other.first <= self.last
    }

    fn is_inside(&self, other: &Place) -> bool {
        self.file == other.file && other.first <= self.first && self.last <= other.last
    }
}

/// The module written before a name, by the name's position; a name written
/// without one is left out.
type Modules = Vec<(usize, String)>;

/// Under the words they share, the places that are copies of each other.
type Copies = HashMap<Vec<String>, Vec<Vec<(Place, Modules)>>>;

fn flatten(tokens: TokenStream, out: &mut Vec<String>) {
    for token in tokens {
        match token {
            TokenTree::Group(group) => {
                let (open, close) = match group.delimiter() {
                    Delimiter::Parenthesis => ("(", ")"),
                    Delimiter::Brace => ("{", "}"),
                    Delimiter::Bracket => ("[", "]"),
                    Delimiter::None => ("", ""),
                };
                out.push(open.to_string());
                flatten(group.stream(), out);
                out.push(close.to_string());
            }
            // rustfmt adds and drops trailing commas.
            TokenTree::Punct(punct) if punct.as_char() == ',' => {}
            TokenTree::Punct(punct) => out.push(punct.as_char().to_string()),
            TokenTree::Ident(ident) => out.push(ident.to_string()),
            TokenTree::Literal(_) => out.push("#".to_string()),
        }
    }
}

/// The words with each variable replaced by the order it first appears in.
fn with_variables_numbered(words: &[String]) -> Vec<String> {
    const KEYWORDS: &[&str] = &[
        "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "false",
        "fn", "for", "if", "impl", "in", "let", "loop", "match", "move", "mut", "ref", "return",
        "self", "static", "super", "true", "unsafe", "use", "where", "while",
    ];
    let word = |i: Option<usize>| i.and_then(|i| words.get(i)).map_or("", String::as_str);
    let mut variables: HashMap<&str, usize> = HashMap::new();
    let mut out = Vec::with_capacity(words.len());
    for (i, this) in words.iter().enumerate() {
        let (before, before_that) = (word(i.checked_sub(1)), word(i.checked_sub(2)));
        let (after, after_that) = (word(Some(i + 1)), word(Some(i + 2)));
        let is_name = this.starts_with(|c: char| c.is_ascii_lowercase() || c == '_')
            && !KEYWORDS.contains(&this.as_str());
        let is_field = before == "." && before_that != ".";
        let in_path = (before == ":" && before_that == ":") || (after == ":" && after_that == ":");
        if is_name && !is_field && !in_path && after != "(" && after != "!" {
            let next = variables.len();
            let number = *variables.entry(this).or_insert(next);
            out.push(format!("${number}"));
        } else {
            out.push(this.clone());
        }
    }
    out
}

/// The words without the modules before each name, and those modules apart:
/// whether a path is written out or imported is no difference.
fn without_modules(words: Vec<String>) -> (Vec<String>, Modules) {
    let mut names = Vec::with_capacity(words.len());
    let mut modules = Modules::new();
    let mut words = words.into_iter().peekable();
    let mut module: Option<String> = None;
    while let Some(word) = words.next() {
        let is_lower = word.starts_with(|c: char| c.is_ascii_lowercase());
        if is_lower && words.peek().is_some_and(|next| next == ":") {
            words.next();
            if words.next_if(|next| next == ":").is_none() {
                names.extend([word, ":".to_string()]);
            } else if words.peek().is_some_and(|next| next == "<") {
                // `parse::<i32>`: a name, not a module.
                names.extend([word, ":".to_string(), ":".to_string()]);
            } else {
                module = Some(word);
            }
            continue;
        }
        if let Some(module) = module.take()
            && !["crate", "self", "super"].contains(&module.as_str())
        {
            modules.push((names.len(), module));
        }
        names.push(word);
    }
    (names, modules)
}

/// Whether no name stands in two different modules.
fn agree(a: &Modules, b: &Modules) -> bool {
    a.iter().all(|(at, module)| {
        let other = b.binary_search_by_key(at, |(at, _)| *at);
        other.is_err() || other.is_ok_and(|i| b[i].1 == *module)
    })
}

struct Reader<'a> {
    file: String,
    copies: &'a mut Copies,
}

impl Reader<'_> {
    fn add(&mut self, words: &[String], first: usize, last: usize) {
        if last + 1 - first < MIN_LINES {
            return;
        }
        let (names, modules) = without_modules(with_variables_numbered(words));
        if names.len() < MIN_TOKENS_OF_MANY {
            return;
        }
        let place = Place {
            file: self.file.clone(),
            first,
            last,
        };
        let alike = self.copies.entry(names).or_default();
        let same = |places: &&mut Vec<(Place, Modules)>| {
            places.iter().all(|(_, others)| agree(others, &modules))
        };
        match alike.iter_mut().find(same) {
            // A list of like lines overlaps itself one line further on.
            Some(places) if places.iter().any(|(other, _)| other.meets(&place)) => {}
            Some(places) => places.push((place, modules)),
            None => alike.push(vec![(place, modules)]),
        }
    }
}

impl<'ast> Visit<'ast> for Reader<'_> {
    fn visit_block(&mut self, block: &'ast syn::Block) {
        for (i, start) in block.stmts.iter().enumerate() {
            let first = start.span().start().line;
            let mut words = Vec::new();
            for statement in block.stmts[i..].iter().take(MAX_RUN) {
                flatten(statement.to_token_stream(), &mut words);
                self.add(&words, first, statement.span().end().line);
            }
        }
        visit::visit_block(self, block);
    }

    fn visit_expr(&mut self, expr: &'ast syn::Expr) {
        // Tables: rows of data look alike.
        let data = |expr: &syn::Expr| {
            use syn::Expr::{Array, Macro, Struct, Tuple};
            matches!(expr, Array(_) | Macro(_) | Struct(_) | Tuple(_))
        };
        let is_table = data(expr) || matches!(expr, syn::Expr::Reference(r) if data(&r.expr));
        let span = expr.span();
        let (first, last) = (span.start().line, span.end().line);
        if !is_table && last + 1 - first >= MIN_LINES {
            let mut words = Vec::new();
            flatten(expr.to_token_stream(), &mut words);
            self.add(&words, first, last);
        }
        visit::visit_expr(self, expr);
    }
}

fn read(file: &str, source: &syn::File, copies: &mut Copies) {
    let file = file.to_string();
    Reader { file, copies }.visit_file(source);
}

/// What occurs more than once, the longest first; a piece of a longer copy is
/// left out unless it also occurs elsewhere.
fn groups(copies: Copies) -> Vec<Vec<Place>> {
    let mut found: Vec<(Vec<String>, Vec<Place>)> = Vec::new();
    for (words, alike) in copies {
        let enough = if words.len() < MIN_TOKENS { MANY } else { 2 };
        for places in alike.into_iter().filter(|places| places.len() >= enough) {
            let places = places.into_iter().map(|(place, _)| place).collect();
            found.push((words.clone(), places));
        }
    }
    found.sort_by(|(a, at), (b, bt)| b.len().cmp(&a.len()).then_with(|| at.cmp(bt)));
    let mut taken: HashMap<String, Vec<Place>> = HashMap::new();
    let mut groups = Vec::new();
    for (_, places) in found {
        let is_covered = |place: &Place| {
            let longer = taken.get(&place.file);
            longer.is_some_and(|longer| longer.iter().any(|l| place.is_inside(l)))
        };
        if places.iter().all(is_covered) {
            continue;
        }
        for place in &places {
            let in_file = taken.entry(place.file.clone()).or_default();
            in_file.push(place.clone());
        }
        groups.push(places);
    }
    groups
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if !["benches", "migration", "target"].contains(&name.as_str()) {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") && name != "generated.rs" {
            out.push(path);
        }
    }
}

/// The files changed since the last commit, to point at a new copy; empty
/// without git.
fn changed_files(crates: &Path) -> String {
    let git = |args: &[&str]| {
        let run = std::process::Command::new("git")
            .args(args)
            .current_dir(crates)
            .output();
        run.map_or_else(
            |_| String::new(),
            |o| String::from_utf8_lossy(&o.stdout).into_owned(),
        )
    };
    git(&["diff", "--name-only", "--relative", "HEAD"])
        + &git(&["ls-files", "--others", "--exclude-standard"])
}

fn check(what: &str, groups: &[Vec<Place>], limit: usize, changed: &str) {
    let copies: usize = groups.iter().map(Vec::len).sum();
    if copies == limit {
        return;
    }
    let is_new = |group: &&Vec<Place>| {
        let mut files = group.iter().map(|p| p.file.as_str());
        files.any(|file| changed.lines().any(|c| c == file))
    };
    let mut shown: Vec<_> = groups.iter().filter(is_new).collect();
    if shown.is_empty() || std::env::var_os("ALL_COPIES").is_some() {
        shown = groups.iter().collect();
    }
    let mut list = String::new();
    for group in shown {
        let _ = write!(list, "\n  {} copies", group.len());
        for p in group {
            let _ = write!(list, "\n    crates/{}:{}-{}", p.file, p.first, p.last);
        }
    }
    assert!(
        copies < limit,
        "{copies} copies in the {what}, {limit} allowed: give the new one's code one owner.{list}"
    );
    panic!("{copies} copies in the {what}, fewer than {limit}: lower the limit.");
}

/// Reads the server's code, or its tests, and compares with the limit.
fn count(what: &str, tests: bool, limit: usize) {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    rust_files(crates, &mut files);
    files.sort();
    let mut copies = Copies::new();
    for path in files {
        let file = path.strip_prefix(crates).unwrap().to_string_lossy();
        let is_test_file = file.contains("tests") || file.contains("testutils");
        if is_test_file && !tests {
            continue;
        }
        let mut source = syn::parse_file(&std::fs::read_to_string(&path).unwrap()).unwrap();
        if !is_test_file {
            let is_tests =
                |item: &syn::Item| matches!(item, syn::Item::Mod(m) if m.ident == "tests");
            source.items.retain(|item| is_tests(item) == tests);
        }
        read(&file, &source, &mut copies);
    }
    check(what, &groups(copies), limit, &changed_files(crates));
}

#[test]
fn copies_in_the_code_only_go_down() {
    count("code", false, LIMIT_CODE);
}

#[test]
fn copies_in_the_tests_only_go_down() {
    count("test code", true, LIMIT_TESTS);
}

type Lines = (String, usize, usize);

/// The groups two files, `a.rs` and `b.rs`, share.
fn shared_by(a: &str, b: &str) -> Vec<Vec<Lines>> {
    let mut copies = Copies::new();
    read("a.rs", &syn::parse_file(a).unwrap(), &mut copies);
    read("b.rs", &syn::parse_file(b).unwrap(), &mut copies);
    let place = |p: Place| (p.file, p.first, p.last);
    let group = |g: Vec<Place>| g.into_iter().map(place).collect::<Vec<_>>();
    groups(copies).into_iter().map(group).collect()
}

fn both(first: usize, last: usize) -> Vec<Vec<Lines>> {
    let at = |file: &str| (file.to_string(), first, last);
    vec![vec![at("a.rs"), at("b.rs")]]
}

/// A lookup pasted under other variable names is found, with where it stands;
/// the same shape over another function or field is not a copy.
#[test]
fn a_pasted_lookup_is_found_and_a_lookalike_is_not() {
    let lookup = |[world, id, level]: [&str; 3], method: &str| {
        format!(
            "fn f() {{
                let Some(skill) = {world}
                    .data
                    .skill_data
                    .{method}({id}, {level}, sub_level)
                    .or_else(|| {world}.data.skill_data.get({id}, {level}))
                    .cloned()
                else {{
                    return;
                }};
                skill.{id}();
            }}"
        )
    };
    let original = lookup(["world", "magic_id", "skill_level"], "get_enchanted");
    let pasted = lookup(["w", "id", "level"], "get_enchanted");
    let lookalike = lookup(["world", "magic_id", "skill_level"], "get_hidden");
    assert_eq!(shared_by(&original, &pasted), both(2, 10));
    assert_eq!(shared_by(&original, &lookalike), [[]; 0]);
}

/// A name with its path written out is the imported one; the same name in
/// another module is not.
#[test]
fn a_written_out_path_is_the_imported_name() {
    let guard = |[component, observing]: [&str; 2]| {
        format!(
            "fn f() {{
                if {observing}(world, object_id)
                    && world.objects.has_component::<{component}>(&object_id)
                {{
                    world.objects.remove_component::<{component}>(&object_id);
                    world.clients.remove(&client_id);
                    world.parties.remove(&object_id);
                }}
            }}"
        )
    };
    let imported = guard(["Intent", "is_observing"]);
    let written_out = guard(["data::combat::Intent", "crate::space::is_observing"]);
    let elsewhere = guard(["data::combat::Intent", "crate::olympiad::is_observing"]);
    assert_eq!(shared_by(&imported, &written_out), both(2, 8));
    assert_eq!(shared_by(&written_out, &elsewhere), [[]; 0]);
}

/// A short piece may stand in four places; the fifth makes it a copy.
#[test]
fn a_short_piece_is_a_copy_from_the_fifth_place_on() {
    let both_places = "let (Some(owner), Some(me)) = (
            maybe_position(world, owner_oid),
            maybe_position(world, summon_oid),
        ) else {
            return;
        };";
    let copies_in = |places: usize| {
        let functions = (0..places).map(|i| format!("fn f{i}() {{\n{both_places}\n}}\n"));
        shared_by(&functions.collect::<String>(), "").len()
    };
    assert_eq!([copies_in(MANY - 1), copies_in(MANY)], [0, 1]);
}
