//! Interface (`GlossaryDoc`) → `rowl::package::ImportedOntology`.
//!
//! Rules: `imports-plan.md`, "Decision: deriving `namespaces`". Names come from
//! the entry `iri`s, never from `GlossaryDoc.package` / `qualified` (those keep
//! only the last package segment).

use std::collections::{HashMap, HashSet};

use rowl::ast::QualifiedName;
use rowl::package::ImportedOntology;

use crate::GlossaryDoc;

/// Build the import model of ontology `iri` (locked at `version`) from its interface.
pub fn imported_ontology(iri: &str, version: Option<&str>, doc: &GlossaryDoc) -> ImportedOntology {
    let defined: HashSet<String> = doc
        .concepts
        .iter()
        .map(|e| &e.iri)
        .chain(doc.properties.iter().map(|e| &e.iri))
        .chain(doc.individuals.iter().map(|e| &e.iri))
        .chain(doc.datatypes.iter().map(|e| &e.iri))
        .cloned()
        .collect();
    let properties: HashSet<String> = doc.properties.iter().map(|e| e.iri.clone()).collect();
    let mut stems: Vec<&str> = defined.iter().filter_map(|i| stem(i)).collect();
    stems.sort_unstable();
    stems.dedup();
    let namespaces = stems
        .into_iter()
        .filter_map(|s| Some((namespace_name(&doc.base_iri, s)?, s.to_string())))
        .collect();
    // Refs name concepts by id; a ref to no concept of the doc is dropped.
    let concept_iri: HashMap<&str, &str> = doc.concepts.iter().map(|c| (c.id.as_str(), c.iri.as_str())).collect();
    let iris = |refs: &mut dyn Iterator<Item = &crate::Ref>| -> Vec<String> {
        refs.filter_map(|r| concept_iri.get(r.id.as_str()).map(|i| i.to_string())).collect()
    };
    let mut domains = HashMap::new();
    let mut ranges = HashMap::new();
    for p in &doc.properties {
        let d = iris(&mut p.domains.iter().chain(p.domain.iter()));
        if !d.is_empty() {
            domains.insert(p.iri.clone(), d);
        }
        let r = iris(&mut p.range.iter());
        if !r.is_empty() {
            ranges.insert(p.iri.clone(), r);
        }
    }
    // Enum members: only of a concept the interface marks `is_enum`, and only
    // a declared individual (never guessed from a `_` in a name).
    let individuals: HashSet<&str> = doc.individuals.iter().map(|e| e.iri.as_str()).collect();
    let mut variants: HashMap<String, Vec<(String, String)>> = HashMap::new();
    for c in doc.concepts.iter().filter(|c| c.is_enum) {
        let Some(stem) = stem(&c.iri) else { continue };
        for v in &c.variants {
            let member = crate::member_local_candidates(&c.iri[stem.len()..], v)
                .into_iter()
                .map(|local| format!("{stem}{local}"))
                .find(|m| individuals.contains(m.as_str()));
            if let Some(m) = member {
                variants.entry(v.clone()).or_default().push((c.iri.clone(), m));
            }
        }
    }
    ImportedOntology {
        iri: iri.to_string(),
        version: version.map(str::to_string),
        namespaces,
        defined,
        properties,
        domains,
        ranges,
        variants,
    }
}

/// URI scheme of a file of an imported package, as go-to-definition targets
/// it: `dolfin-import:///<iri>/<version>/<file>`, each part percent-encoded
/// (an empty version for an unversioned lock). Never a project file's URI.
pub const FILE_URI_SCHEME: &str = "dolfin-import:";

/// URI of `file` of the import `iri` locked at `version`.
pub fn file_uri(iri: &str, version: Option<&str>, file: &str) -> String {
    format!("{FILE_URI_SCHEME}///{}/{}/{}", encode(iri), encode(version.unwrap_or("")), encode(file))
}

/// `(iri, version, file)` of a [`file_uri`]; `None` for any other URI.
pub fn parse_file_uri(uri: &str) -> Option<(String, Option<String>, String)> {
    let rest = uri.strip_prefix(FILE_URI_SCHEME)?.strip_prefix("///")?;
    let mut parts = rest.split('/');
    let (iri, version, file) = (decode(parts.next()?)?, decode(parts.next()?)?, decode(parts.next()?)?);
    (parts.next().is_none()).then(|| (iri, (!version.is_empty()).then_some(version), file))
}

/// Every byte but `A-Za-z0-9-._~` as `%XX`, so the URI survives `Url::parse` unchanged.
fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            out.push(u8::from_str_radix(s.get(i + 1..i + 3)?, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The IRI up to and including its last `#`, else its last `/`.
fn stem(iri: &str) -> Option<&str> {
    let end = iri.rfind('#').or_else(|| iri.rfind('/'))?;
    Some(&iri[..=end])
}

/// Dolfin name of a stem; `None` for a non-http(s) IRI or nothing to name.
fn namespace_name(base_iri: &str, stem: &str) -> Option<QualifiedName> {
    let rule1 = format!("{}/", strip_terminator(base_iri));
    let parts: Vec<&str> = match stem.strip_prefix(&rule1).filter(|_| !base_iri.is_empty()) {
        // Rule 1: inverts `namespace_iri` for a dotted package.
        Some(rest) => strip_terminator(rest).split('/').collect(),
        // Rule 2: reversed host labels (minus a leading `www`), then the path.
        None => {
            let rest = stem.strip_prefix("http://").or_else(|| stem.strip_prefix("https://"))?;
            let (host, path) = strip_terminator(rest).split_once('/').unwrap_or((strip_terminator(rest), ""));
            let host = host.strip_prefix("www.").unwrap_or(host);
            host.rsplit('.').chain(path.split('/')).collect()
        }
    };
    let parts: Vec<String> = parts.into_iter().filter(|p| !p.is_empty()).map(sanitize).collect();
    (!parts.is_empty()).then(|| QualifiedName::new(parts, None))
}

/// To the `NAME` token `[a-zA-Z][a-zA-Z0-9_]*`: other chars → `_`, `v` prefix
/// if not starting with a letter (`0.1` → `v0_1`).
fn sanitize(part: &str) -> String {
    let s: String = part.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    if s.starts_with(|c: char| c.is_ascii_alphabetic()) { s } else { format!("v{s}") }
}

fn strip_terminator(s: &str) -> &str {
    s.strip_suffix(['#', '/']).unwrap_or(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TermEntry;

    fn doc(base_iri: &str, iris: &[&str]) -> GlossaryDoc {
        let datatypes = iris
            .iter()
            .map(|i| TermEntry {
                id: String::new(),
                qualified_name: String::new(),
                iri: i.to_string(),
                label: String::new(),
                label_i18n: Default::default(),
            })
            .collect();
        GlossaryDoc { base_iri: base_iri.into(), datatypes, ..Default::default() }
    }

    fn names(o: &ImportedOntology) -> Vec<(String, String)> {
        o.namespaces.iter().map(|(q, s)| (q.parts.join("."), s.clone())).collect()
    }

    fn pair(q: &str, s: &str) -> (String, String) {
        (q.to_string(), s.to_string())
    }

    fn concept(iri: &str, is_enum: bool, variants: &[&str]) -> crate::ConceptEntry {
        serde_json::from_value(serde_json::json!({
            "id": iri, "qualified_name": "", "iri": iri, "label": "", "definition": "",
            "alt_labels": [], "scope_note": "", "parents": [], "has_fields": [], "domain_of": [],
            "is_enum": is_enum, "variants": variants,
        }))
        .unwrap()
    }

    fn enum_doc(concepts: Vec<crate::ConceptEntry>, individuals: &[&str]) -> GlossaryDoc {
        let individuals = doc("", individuals).datatypes;
        GlossaryDoc { concepts, individuals, ..Default::default() }
    }

    #[test]
    fn enum_members_become_variants() {
        let d = enum_doc(vec![concept("http://x/n#Color", true, &["RED", "BLUE"])], &["http://x/n#Color_RED", "http://x/n#BLUE"]);
        let o = imported_ontology("http://x/n", None, &d);
        assert_eq!(o.variants["RED"], vec![pair("http://x/n#Color", "http://x/n#Color_RED")]);
        assert_eq!(o.variants["BLUE"], vec![pair("http://x/n#Color", "http://x/n#BLUE")]);
    }

    #[test]
    fn variants_need_an_enum_and_a_declared_individual() {
        // `A_B` is no member of `A`: `A` is no enum.
        let d = enum_doc(vec![concept("http://x/n#A", false, &["B"])], &["http://x/n#A_B"]);
        assert!(imported_ontology("http://x/n", None, &d).variants.is_empty());
        // A listed variant with no individual is skipped.
        let d = enum_doc(vec![concept("http://x/n#Color", true, &["RED"])], &[]);
        assert!(imported_ontology("http://x/n", None, &d).variants.is_empty());
    }

    #[test]
    fn member_name_rule_round_trips() {
        for member in ["Color_RED", "RED"] {
            let v = crate::variant_short("Color", member);
            assert!(crate::member_local_candidates("Color", v).iter().any(|c| c == member), "{member}");
        }
    }

    #[test]
    fn file_uri_round_trips() {
        let uri = file_uri("http://acme.com/hr#", Some("1.0"), "sub/person é.dlf");
        assert_eq!(uri, "dolfin-import:///http%3A%2F%2Facme.com%2Fhr%23/1.0/sub%2Fperson%20%C3%A9.dlf");
        let parsed = ("http://acme.com/hr#".into(), Some("1.0".into()), "sub/person é.dlf".into());
        assert_eq!(parse_file_uri(&uri), Some(parsed));
        assert_eq!(parse_file_uri(&file_uri("x", None, "a.dlf")), Some(("x".into(), None, "a.dlf".into())));
        assert_eq!(parse_file_uri("file:///a.dlf"), None);
        assert_eq!(parse_file_uri("dolfin-import:///a/b"), None);
    }

    #[test]
    fn foaf_web_ttl() {
        let d = doc("", &["http://xmlns.com/foaf/0.1/Person", "http://xmlns.com/foaf/0.1/name"]);
        let o = imported_ontology("http://xmlns.com/foaf/0.1/", Some("1"), &d);
        assert_eq!(names(&o), [pair("com.xmlns.foaf.v0_1", "http://xmlns.com/foaf/0.1/")]);
        assert_eq!(o.defined.len(), 2);
        assert_eq!(o.version.as_deref(), Some("1"));
    }

    #[test]
    fn dolfin_dotted_package_rule1() {
        let d = doc("http://acme.com/onto", &["http://acme.com/onto/com/acme/hr/person#Employee"]);
        let o = imported_ontology("http://acme.com/hr", None, &d);
        assert_eq!(names(&o), [pair("com.acme.hr.person", "http://acme.com/onto/com/acme/hr/person#")]);
    }

    #[test]
    fn dolfin_absolute_package_rule2() {
        let d = doc("http://acme.com/onto", &["http://acme.com/hr/person#Employee"]);
        let o = imported_ontology("http://acme.com/hr", None, &d);
        assert_eq!(names(&o), [pair("com.acme.hr.person", "http://acme.com/hr/person#")]);
    }

    #[test]
    fn drops_www_and_sanitizes() {
        let d = doc("", &["https://www.ex-ample.org/a.b/2/Thing"]);
        let o = imported_ontology("x", None, &d);
        assert_eq!(names(&o), [pair("org.ex_ample.a_b.v2", "https://www.ex-ample.org/a.b/2/")]);
    }

    #[test]
    fn urn_has_no_namespace_but_stays_defined() {
        let d = doc("", &["urn:x:Foo", "urn:x#Bar", "http://ex.org#Baz"]);
        let o = imported_ontology("x", None, &d);
        assert_eq!(names(&o), [pair("org.ex", "http://ex.org#")]);
        assert!(o.defined.contains("urn:x:Foo") && o.defined.contains("urn:x#Bar"));
    }

    #[test]
    fn one_entry_per_stem_across_kinds() {
        let mut d = doc("", &["http://ex.org/ns#A"]);
        d.individuals = d.datatypes.clone();
        d.individuals[0].iri = "http://ex.org/ns#b".into();
        let o = imported_ontology("x", None, &d);
        assert_eq!(names(&o), [pair("org.ex.ns", "http://ex.org/ns#")]);
        assert_eq!(o.defined.len(), 2);
    }
}
