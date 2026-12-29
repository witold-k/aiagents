// SPDX-License-Identifier: Apache-2.0

//! A reference compiled exclusively from the original and a reviewed reading
//! guide. Neither the projection nor a generated package is an input.

use super::{
    fixtures::{Result, read, sha, write},
    source_atlas::{Atlas, Span, Table, inventory, union},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

#[derive(Deserialize)]
struct Profile {
    source_sha256: String,
    selector_width: Option<usize>,
    branch_keys: Vec<String>,
    declaration_tables: Vec<(usize, String)>,
    disputed: BTreeSet<usize>,
    other_occurrences: Vec<(usize, usize, String, String, String)>,
    dictionary_tables: Vec<(usize, String, String, String)>,
    sections: Vec<(usize, String)>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Candidate {
    pub span: Span,
    pub physical_rows: Option<Span>,
    pub token: String,
    pub role: String,
    pub direction: String,
}

#[derive(Clone, Debug, Ord, PartialOrd, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Subject {
    pub owner: String,
    pub branch: String,
    pub binding: String,
    pub property: String,
    pub expected: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Property {
    #[serde(flatten)]
    pub subject: Subject,
    pub witnesses: Vec<Span>,
    pub declaration: Option<Span>,
    pub direction: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub equivalent_wording: Vec<String>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Reference {
    pub source_sha256: String,
    pub source_bytes: usize,
    pub candidates: Vec<Candidate>,
    pub properties: Vec<Property>,
    pub section_bytes: Vec<(Span, String)>,
    pub physical_counts: BTreeMap<String, usize>,
    pub witness_union: Vec<Span>,
    pub branch_occurrences: Vec<(Span, String, String)>,
}

type Claims = BTreeMap<Subject, BTreeSet<Span>>;

fn add(
    claims: &mut Claims,
    owner: &str,
    branch: &str,
    binding: &str,
    facet: (&str, &str),
    witness: Span,
) {
    claims
        .entry(Subject {
            owner: owner.into(),
            branch: branch.into(),
            binding: binding.into(),
            property: facet.0.into(),
            expected: facet.1.into(),
        })
        .or_default()
        .insert(witness);
}

fn table_at(atlas: &Atlas, start: usize) -> Result<&Table> {
    atlas
        .tables
        .iter()
        .find(|table| table.span[0] == start)
        .ok_or_else(|| format!("No original table starts at {start}").into())
}

fn original(source: &str, span: Span) -> Result<&str> {
    source
        .get(span[0]..span[1])
        .ok_or_else(|| format!("Invalid UTF-8 byte range {span:?}").into())
}

fn declarations(
    source: &str,
    atlas: &Atlas,
    profile: &Profile,
    claims: &mut Claims,
) -> Result<Vec<Candidate>> {
    let mut candidates = Vec::new();
    for (offset, direction) in &profile.declaration_tables {
        let table = table_at(atlas, *offset)?;
        for cell in &table.cells {
            if cell.column != 0 {
                continue;
            }
            let raw = original(source, cell.span)?;
            let token = raw.split_whitespace().next().unwrap_or("");
            // The profile designates selector tables. A combined first column
            // may also be an ordinary prose continuation. Classify that case
            // as unresolved unless the row actually carries a printed count.
            if cell.row == 0
                || token.is_empty()
                || profile
                    .selector_width
                    .is_some_and(|width| token.chars().count() != width)
                || !token.chars().all(char::is_alphanumeric)
            {
                continue;
            }
            let peers: Vec<_> = table.cells.iter().filter(|p| p.row == cell.row).collect();
            let reservation = |label: &str| {
                let label = label.trim().trim_end_matches('.');
                label.eq_ignore_ascii_case("reserved")
                    || label.eq_ignore_ascii_case("reserved for future use")
            };
            let reserved = raw.strip_prefix(token).is_some_and(reservation)
                || peers
                    .iter()
                    .any(|p| p.column == 1 && original(source, p.span).is_ok_and(reservation));
            let count = peers
                .iter()
                .find(|p| p.column == 2 || (raw != token && p.column == 1))
                .and_then(|p| {
                    let raw = original(source, p.span).ok()?;
                    let digits = raw
                        .trim_start()
                        .split(|c: char| !c.is_ascii_digit())
                        .next()?;
                    (!digits.is_empty()).then_some((p.span, digits, raw.contains("minimum")))
                });
            let role = if reserved {
                "reserved"
            } else if profile.disputed.contains(&cell.span[0]) {
                "disputed"
            } else if raw == token || count.is_some() {
                "declaration"
            } else {
                "possible continuation"
            };
            let span = [cell.span[0], cell.span[0] + token.len()];
            candidates.push(Candidate {
                span,
                physical_rows: Some([
                    table.rows[cell.row][0],
                    table.rows[(cell.row + cell.extent[0]).min(table.rows.len()) - 1][1],
                ]),
                token: token.into(),
                role: role.into(),
                direction: direction.clone(),
            });
            if role == "declaration" {
                add(claims, token, "-", "@", ("operative", "true"), span);
                add(claims, token, "-", "@", ("direction", direction), span);
            }
            if matches!(role, "declaration" | "disputed")
                && let Some((witness, digits, minimum)) = count
            {
                add(
                    claims,
                    token,
                    "-",
                    "@",
                    (
                        if minimum {
                            "printed_minimum"
                        } else {
                            "printed_count"
                        },
                        digits,
                    ),
                    witness,
                );
            }
        }
    }
    for (a, b, token, role, direction) in &profile.other_occurrences {
        if original(source, [*a, *b])? != token {
            return Err(format!("Incorrect {} occurrence at {}", token, a).into());
        }
        candidates.push(Candidate {
            span: [*a, *b],
            physical_rows: None,
            token: token.clone(),
            role: role.clone(),
            direction: direction.clone(),
        });
    }
    for passage in &atlas.passages {
        let raw = original(source, passage.span)?;
        let text = raw.trim_start_matches('*');
        let frame = text
            .strip_prefix('[')
            .and_then(|s| s.split_once("] "))
            .map_or(text, |(_, frame)| frame);
        let token = frame.split_whitespace().next().unwrap_or("");
        if token.len() == 1
            && token.as_bytes()[0].is_ascii_alphabetic()
            && (passage.role == "literal_line" || raw.contains(" #") || frame != text)
        {
            let start = passage.span[0] + (frame.as_ptr().addr() - raw.as_ptr().addr());
            candidates.push(Candidate {
                span: [start, start + 1],
                physical_rows: None,
                token: token.into(),
                role: "worked frame".into(),
                direction: "from example context".into(),
            });
        }
    }
    candidates.sort_by_key(|c| c.span);
    Ok(candidates)
}

fn dictionaries(source: &str, atlas: &Atlas, profile: &Profile, claims: &mut Claims) -> Result<()> {
    for (start, owner, branch, role) in &profile.dictionary_tables {
        let table = table_at(atlas, *start)?;
        for row in 2..table.rows.len() {
            let cols: Vec<_> = table.cells.iter().filter(|cell| cell.row == row).collect();
            if cols.len() < 2 {
                return Err(format!("Incomplete dictionary row {row} in {start}").into());
            }
            let key = original(source, cols[0].span)?;
            add(
                claims,
                owner,
                branch,
                key,
                ("dictionary_role", role),
                cols[0].span,
            );
            for (p, facet) in cols[1..].iter().zip(["description_at", "domain_at"]) {
                // Compact source pointers avoid redistributing long dictionary
                // descriptions. They are source assertions, not IR matches.
                let address = format!("{}..{}", p.span[0], p.span[1]);
                add(claims, owner, branch, key, (facet, &address), p.span);
            }
        }
    }
    Ok(())
}

fn read_facets(source: &str, atlas: &Atlas, input: &str, claims: &mut Claims) -> Result<()> {
    let spans: BTreeMap<_, _> = atlas
        .tables
        .iter()
        .flat_map(|t| t.cells.iter().map(|c| c.span))
        .chain(atlas.passages.iter().map(|p| p.span))
        .map(|span| (span[0], span))
        .collect();
    let mut errors = Vec::new();
    for (i, line) in input
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.starts_with('#') && !l.is_empty())
    {
        let cols: Vec<_> = line.split('|').collect();
        let [owner, branch, binding, start, needle, facets] = cols.as_slice() else {
            return Err(format!("Malformed reference line {}", i + 1).into());
        };
        let span = *spans
            .get(&start.parse::<usize>()?)
            .ok_or_else(|| format!("Unknown source start {start} at line {}", i + 1))?;
        let witness = if *needle == "*" {
            span
        } else {
            let raw = original(source, span)?;
            let mut offsets = raw.match_indices(needle);
            match (offsets.next(), offsets.next()) {
                (Some((begin, matched)), None) => {
                    [span[0] + begin, span[0] + begin + matched.len()]
                }
                _ => {
                    errors.push(format!(
                        "line {}: anchor {needle:?} not unique in {span:?}",
                        i + 1
                    ));
                    continue;
                }
            }
        };
        for facet in facets.split(';') {
            let pair = facet.split_once('=').ok_or("Expected property=value")?;
            add(claims, owner, branch, binding, pair, witness);
        }
    }
    if !errors.is_empty() {
        return Err(errors.join("\n").into());
    }
    Ok(())
}

fn compile(source: &str, atlas: &Atlas, profile: &Profile, facets: &str) -> Result<Reference> {
    if profile.source_sha256 != atlas.source_sha256 {
        return Err("Reference and source hashes differ".into());
    }
    let mut claims = Claims::new();
    let candidates = declarations(source, atlas, profile, &mut claims)?;
    dictionaries(source, atlas, profile, &mut claims)?;
    read_facets(source, atlas, facets, &mut claims)?;
    for s in claims.keys() {
        if s.owner != "shared"
            && !candidates.iter().any(|c| {
                c.token == s.owner && matches!(c.role.as_str(), "declaration" | "disputed")
            })
        {
            return Err(format!("Property lacks an independent declaration: {s:?}").into());
        }
    }
    let mut section_bytes = Vec::new();
    for (i, (start, title)) in profile.sections.iter().enumerate() {
        let end = profile.sections.get(i + 1).map_or(source.len(), |s| s.0);
        if (i == 0 && *start != 0) || *start >= end {
            return Err("Invalid section partition".into());
        }
        original(source, [*start, end])?;
        section_bytes.push(([*start, end], title.clone()));
    }
    let witness_union = union(claims.values().flatten().copied().collect());
    let properties = claims
        .into_iter()
        .map(|(mut subject, ws)| {
            let mut equivalents = subject.expected.split('~');
            let expected = equivalents.next().unwrap_or_default().to_owned();
            let equivalent_wording = equivalents.map(str::to_owned).collect();
            subject.expected = expected;
            let mut owners = candidates.iter().filter(|c| {
                c.token == subject.owner && matches!(c.role.as_str(), "declaration" | "disputed")
            });
            let owner = owners.next();
            if owners.next().is_some() {
                return Err(format!("Ambiguous declaration join for {subject:?}").into());
            }
            Ok(Property {
                equivalent_wording,
                declaration: owner.map(|c| c.span),
                direction: owner
                    .map_or("document", |c| c.direction.as_str())
                    .to_owned(),
                subject,
                witnesses: ws.into_iter().collect(),
            })
        })
        .collect::<Result<_>>()?;
    let mut branch_occurrences = Vec::new();
    for key in &profile.branch_keys {
        let prefix = format!("{key}=");
        for (start, _) in source.match_indices(&prefix) {
            let value = &source[start + prefix.len()..];
            // Some converted cells run directly into the next key. Preserve
            // the printed token, including that ambiguity, without correcting it.
            let n = value
                .bytes()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == b'_')
                .count();
            branch_occurrences.push((
                [start, start + prefix.len() + n],
                key.clone(),
                value[..n].to_owned(),
            ));
        }
    }
    branch_occurrences.sort();
    Ok(Reference {
        source_sha256: atlas.source_sha256.clone(),
        source_bytes: source.len(),
        candidates,
        properties,
        section_bytes,
        witness_union,
        branch_occurrences,
        physical_counts: BTreeMap::from([
            ("tables".into(), atlas.tables.len()),
            (
                "physical_rows".into(),
                atlas.tables.iter().map(|t| t.rows.len()).sum(),
            ),
            (
                "cells_including_empty".into(),
                atlas.tables.iter().map(|t| t.cells.len()).sum(),
            ),
            ("passages".into(), atlas.passages.len()),
            (
                "cell_and_passage_union_bytes".into(),
                atlas.substantive_union.iter().map(|[a, b]| b - a).sum(),
            ),
        ]),
    })
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [source, guide, output, options @ ..] = args else {
        return Err("Usage: loss-reference SOURCE GUIDE_DIR OUTPUT".into());
    };
    let path = Path::new(source);
    let guide = Path::new(guide);
    let source = fs::read_to_string(path)?;
    let atlas = inventory(&source, sha(path)?);
    let profile = serde_json::from_value(read(&guide.join("source.json"))?)?;
    let mut facets = fs::read_to_string(guide.join("fields.tsv"))?;
    match options {
        [] => (),
        [flag, file] if flag == "--additional" => {
            facets.push('\n');
            facets.push_str(&fs::read_to_string(file)?);
        }
        _ => return Err("Expected optional --additional FACETS".into()),
    }
    let reference = compile(&source, &atlas, &profile, &facets)?;
    write(Path::new(output), &serde_json::to_value(reference)?)
}
