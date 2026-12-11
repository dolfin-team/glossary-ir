//! Shared IR types for the Dolfin glossary pipeline.
//!
//! This crate contains only serde-serializable structs — no oxigraph, and rowl
//! only behind the optional `rowl` feature (`import`, for import interfaces);
//! `artifact-hash` adds sha2 and hex (pure hash, no I/O). On-disk import locks
//! live in the native `dolfin-locks` crate.
//! Both `irukame` (native) and `dolfin-glossary-web` (wasm32) depend on it.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

#[cfg(feature = "rowl")]
pub mod import;

/// Local name of member `variant` of `one of:` concept `concept`:
/// `{concept}_{variant}` (`Chemistry_NMC`). Pure concatenation, so a full
/// concept IRI gives the full member IRI (irukame-glossary relies on this).
/// The one place this rule is written; a `prefix:` stays at call sites.
pub fn enum_member_iri(concept: &str, variant: &str) -> String {
    format!("{concept}_{variant}")
}

/// The `Owner_Variant` naming rule of enum members, on local names: the
/// candidate member names of `variant` of enum `owner` (Dolfin's
/// `Owner_Variant` first, then the raw `Variant`).
pub fn member_local_candidates(owner: &str, variant: &str) -> [String; 2] {
    [enum_member_iri(owner, variant), variant.to_string()]
}

/// Inverse of [`member_local_candidates`]: the variant name of member
/// `member` of enum `owner` (`member` minus `"{owner}_"`, else `member`).
pub fn variant_short<'a>(owner: &str, member: &'a str) -> &'a str {
    member.strip_prefix(owner).and_then(|r| r.strip_prefix('_')).unwrap_or(member)
}
#[cfg(feature = "artifact-hash")]
mod artifact_hash;
#[cfg(feature = "artifact-hash")]
pub use artifact_hash::artifact_hash;

/// `{Name}` / `` `Name` `` concept-link rewriting shared by `irukame`
/// (Dolfin -> Turtle) and `mekarui` (Turtle -> Dolfin).
pub mod links {
    use super::HashSet;

    fn is_ident_char(c: char, first: bool) -> bool {
        if first {
            c.is_ascii_alphabetic() || c == '_'
        } else {
            c.is_ascii_alphanumeric() || c == '_'
        }
    }

    /// A link target: `[A-Za-z_][A-Za-z0-9_]*`, or, like a backticked Dolfin
    /// name (`rowl` lexer backtick token), an inner `-` when it starts with a
    /// letter and does not end with `-` (`family-name`).
    fn is_identifier(s: &str) -> bool {
        let Some(first) = s.chars().next() else { return false };
        if s.contains('-') && (!first.is_ascii_alphabetic() || s.ends_with('-')) {
            return false;
        }
        is_ident_char(first, true) && s.chars().skip(1).all(|c| c == '-' || is_ident_char(c, false))
    }

    /// Dolfin -> Turtle: every `{Name}` where `Name` is a bare identifier,
    /// possibly with inner dashes (`{family-name}`, see `is_identifier`),
    /// becomes `` `Name` ``. Unconditional — no lookup, the author already
    /// committed to "this is a link" by writing `{}`.
    pub fn braces_to_backticks(text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(open) = rest.find('{') {
            let (before, after_open) = rest.split_at(open);
            out.push_str(before);
            let after_open = &after_open[1..];
            match after_open.find('}') {
                Some(close) => {
                    let inner = &after_open[..close];
                    if is_identifier(inner) {
                        out.push('`');
                        out.push_str(inner);
                        out.push('`');
                    } else {
                        out.push('{');
                        out.push_str(inner);
                        out.push('}');
                    }
                    rest = &after_open[close + 1..];
                }
                None => {
                    out.push('{');
                    rest = after_open;
                }
            }
        }
        out.push_str(rest);
        out
    }

    /// Turtle -> Dolfin: `` `Name` `` becomes `{Name}` only if `Name`
    /// resolves unambiguously to a known concept/property local name in
    /// `known`. Otherwise left as plain backtick-code.
    pub fn backticks_to_braces(text: &str, known: &HashSet<String>) -> String {
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(open) = rest.find('`') {
            let (before, after_open) = rest.split_at(open);
            out.push_str(before);
            let after_open = &after_open[1..];
            match after_open.find('`') {
                Some(close) => {
                    let inner = &after_open[..close];
                    if is_identifier(inner) && known.contains(inner) {
                        out.push('{');
                        out.push_str(inner);
                        out.push('}');
                    } else {
                        out.push('`');
                        out.push_str(inner);
                        out.push('`');
                    }
                    rest = &after_open[close + 1..];
                }
                None => {
                    out.push('`');
                    rest = after_open;
                }
            }
        }
        out.push_str(rest);
        out
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct GlossaryDoc {
    pub package: String,
    pub base_iri: String,
    pub concepts: Vec<ConceptEntry>,
    pub properties: Vec<PropertyEntry>,
    #[serde(default)]
    pub rules: Vec<RuleEntry>,
    /// Named `query` declarations; same shape as rules (`concludes` empty).
    #[serde(default)]
    pub queries: Vec<RuleEntry>,
    /// `owl:NamedIndividual` subjects. Not rendered by the glossary UIs; part
    /// of the import interface (`imports-plan.md`).
    #[serde(default)]
    pub individuals: Vec<TermEntry>,
    /// `rdfs:Datatype` subjects. Same role as `individuals`.
    #[serde(default)]
    pub datatypes: Vec<TermEntry>,
}

/// A defined term with no glossary-specific detail (individual, datatype).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TermEntry {
    pub id: String,
    /// Module-qualified name (`recipes.Recipe`), the form Dolfin source and
    /// `draft_mapping` use. Read from the older `qualified` key too.
    #[serde(alias = "qualified")]
    pub qualified_name: String,
    pub iri: String,
    pub label: String,
    #[serde(default)]
    pub label_i18n: HashMap<String, String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ConceptEntry {
    pub id: String,
    /// Module-qualified name (`recipes.Recipe`), the form Dolfin source and
    /// `draft_mapping` use. Read from the older `qualified` key too.
    #[serde(alias = "qualified")]
    pub qualified_name: String,
    pub iri: String,
    pub label: String,
    pub definition: String,
    /// Per-language labels (rdfs:label / skos:prefLabel), keyed by BCP-47 tag.
    /// Empty when the source had no language-tagged labels beyond `label`.
    #[serde(default)]
    pub label_i18n: HashMap<String, String>,
    /// Per-language definitions (rdfs:comment / skos:definition), keyed by BCP-47 tag.
    #[serde(default)]
    pub definition_i18n: HashMap<String, String>,
    pub alt_labels: Vec<String>,
    pub scope_note: String,
    pub parents: Vec<Ref>,
    pub has_fields: Vec<FieldEntry>,
    /// Properties inherited from ancestor concepts, grouped by source.
    #[serde(default)]
    pub inherited_fields: Vec<InheritedGroup>,
    pub domain_of: Vec<Ref>,
    pub is_enum: bool,
    /// Enum variant names, in source order.
    pub variants: Vec<String>,
    /// Per-language descriptions of variants, keyed by variant name then
    /// BCP-47 tag (`""` for untagged). Variants without one are absent.
    #[serde(default)]
    pub variant_definitions_i18n: HashMap<String, HashMap<String, String>>,
    /// Per-language labels of variants, keyed by variant name then BCP-47
    /// tag (`""` for untagged). Variants without one are absent: show the name.
    #[serde(default)]
    pub variant_labels_i18n: HashMap<String, HashMap<String, String>>,
    #[serde(default)]
    pub source_file: String,
    #[serde(default)]
    pub line: Option<u32>,
    #[serde(default)]
    pub col: Option<u32>,
}

/// A group of properties inherited from a single ancestor concept.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct InheritedGroup {
    pub source: Ref,
    pub fields: Vec<FieldEntry>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PropertyEntry {
    pub id: String,
    /// Module-qualified name (`recipes.Recipe`), the form Dolfin source and
    /// `draft_mapping` use. Read from the older `qualified` key too.
    #[serde(alias = "qualified")]
    pub qualified_name: String,
    pub iri: String,
    pub label: String,
    pub definition: String,
    #[serde(default)]
    pub label_i18n: HashMap<String, String>,
    #[serde(default)]
    pub definition_i18n: HashMap<String, String>,
    /// First of `domains`, kept for readers that predate `domains`.
    pub domain: Option<Ref>,
    /// Every concept the property applies to: a union domain
    /// (`owl:unionOf`) or one `has` of the same name on several concepts.
    #[serde(default)]
    pub domains: Vec<Ref>,
    pub range: Option<Ref>,
    #[serde(default)]
    pub source_file: String,
    #[serde(default)]
    pub line: Option<u32>,
    #[serde(default)]
    pub col: Option<u32>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RuleEntry {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Per-language descriptions, keyed by BCP-47 tag (`""` for untagged).
    #[serde(default)]
    pub description_i18n: HashMap<String, String>,
    /// The declaration's Dolfin source, from its `rule`/`query` line on.
    #[serde(default)]
    pub body: String,
    /// Concepts named in the `match:` block (the whole body for a query).
    #[serde(default)]
    pub uses: Vec<Ref>,
    /// Concepts named in the `then:` block.
    #[serde(default)]
    pub concludes: Vec<Ref>,
    pub source_file: String,
    #[serde(default)]
    pub line: Option<u32>,
    #[serde(default)]
    pub col: Option<u32>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FieldEntry {
    pub name: String,
    pub label: String,
    pub definition: String,
    #[serde(default)]
    pub label_i18n: HashMap<String, String>,
    #[serde(default)]
    pub definition_i18n: HashMap<String, String>,
    pub type_ref: String,
    /// Human reading of the field's min..max: "exactly 1", "at least 1",
    /// "at most 2", "2 to 5", "any" (see [`cardinality_text`]).
    pub cardinality: String,
    /// `collection`, `element_type` and `bounds`, flattened into the JSON.
    /// Absent (defaults) in docs serialized before these fields.
    #[serde(flatten)]
    pub shape: FieldShape,
}

/// How a field holds its values. `list` is a `list of T` field: one
/// `rdf:List` value. `none` is every other field, `set of T` included: its
/// values hang directly off the subject (a set is a plain multi-valued
/// property), `bounds` says how many.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Collection {
    #[default]
    None,
    List,
}

/// `min..max` of a field; `max` `None` (JSON `null`) is unbounded.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Bounds {
    pub min: usize,
    pub max: Option<usize>,
}

/// A field's shape as both MCP tools report it (`get_glossary` through
/// [`FieldEntry`], `describe_concept` from the Agrafe IR), so they cannot
/// disagree. `bounds` are the field's own (`rowl::ast::HasDeclaration::bounds`: no
/// keyword is `1..*`, `optional` is `0..*`): a
/// `list of T` is `0..1` (one list node, `1..1` if a key), and
/// `element_type` is `T`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(default)]
pub struct FieldShape {
    pub collection: Collection,
    pub element_type: String,
    pub bounds: Bounds,
}

impl FieldShape {
    pub fn new(list: bool, element_type: String, min: usize, max: Option<usize>) -> Self {
        let collection = if list { Collection::List } else { Collection::None };
        Self { collection, element_type, bounds: Bounds { min, max } }
    }

    /// At least one value is needed (`min >= 1`).
    pub fn required(&self) -> bool {
        self.bounds.min >= 1
    }

    /// [`cardinality_text`] of the bounds.
    pub fn cardinality_text(&self) -> String {
        cardinality_text(self.bounds.min, self.bounds.max)
    }
}

/// Display text for a cardinality `min..max` (`None` = unbounded). Shared by
/// both glossary pipelines so a field reads the same whichever built it.
pub fn cardinality_text(min: usize, max: Option<usize>) -> String {
    match (min, max) {
        (0, None) => "any".to_string(),
        (n, None) => format!("at least {n}"),
        (0, Some(m)) => format!("at most {m}"),
        (n, Some(m)) if n == m => format!("exactly {n}"),
        (n, Some(m)) => format!("{n} to {m}"),
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Ref {
    pub id: String,
    pub label: String,
    /// Per-language labels for the referenced entity, keyed by BCP-47 tag.
    /// Empty when the source had no language-tagged labels beyond `label`.
    #[serde(default)]
    pub label_i18n: HashMap<String, String>,
}

/// Severity level for a diagnostic crossing the HTTP boundary.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum DiagnosticSeverity {
    #[default]
    Error,
    Warning,
    Hint,
    Info,
}

/// A single compiler diagnostic with optional source location.
/// Shared between Agrafe (server) and Pangloss (client) so structured
/// errors can be serialised over HTTP.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FileDiagnostic {
    /// Source file name; empty string when not tied to a specific file.
    pub file: String,
    /// 1-based line number, if known.
    pub line: Option<usize>,
    /// 1-based column number, if known.
    pub column: Option<usize>,
    pub message: String,
    pub help: Option<String>,
    /// Raw generated content (e.g. Turtle) that triggered this diagnostic,
    /// for debugging plugin errors where the source location is inside
    /// generated output rather than a .dlf source file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_content: Option<String>,
    /// Severity; defaults to `Error` when absent in JSON (backward compat).
    #[serde(default)]
    pub severity: DiagnosticSeverity,
}

/// Successful glossary response — includes the doc plus any lint diagnostics
/// (warnings/hints) from compilation.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct GlossaryResponse {
    pub doc: GlossaryDoc,
    #[serde(default)]
    pub diagnostics: Vec<FileDiagnostic>,
    /// True when splash-graph fully rendered the glossary without compilation
    /// failures. Absent (false) means the doc may be empty or partial.
    #[serde(default)]
    pub renders_fine: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum SearchKind {
    Concept,
    Property,
    Rule,
    Fact,
    Comment,
}

impl SearchKind {
    pub fn label(&self) -> &'static str {
        match self {
            SearchKind::Concept => "concept",
            SearchKind::Property => "property",
            SearchKind::Rule => "rule",
            SearchKind::Fact => "fact",
            SearchKind::Comment => "comment",
        }
    }

    pub fn color(&self) -> &'static str {
        match self {
            SearchKind::Concept => "var(--ctp-blue)",
            SearchKind::Property => "var(--ctp-green)",
            SearchKind::Rule => "var(--ctp-mauve)",
            SearchKind::Fact => "var(--ctp-peach)",
            SearchKind::Comment => "var(--ctp-subtext0)",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SearchHit {
    pub kind: SearchKind,
    pub name: String,
    pub context: String,
    pub source_file: String,
    pub line: Option<u32>,
    /// Matched char ranges `[start, end)` into `name`, for highlighting.
    #[serde(default)]
    pub ranges: Vec<(u32, u32)>,
    /// Uncapped number of hits in `source_file` (the list keeps at most 50
    /// per file; the UI can show "50+").
    #[serde(default)]
    pub file_total: u32,
}

/// JSON body returned by Agrafe on HTTP 422 (Dolfin compilation failure).
/// When some files parsed successfully, `partial_doc` contains the glossary
/// that could be extracted from those files.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CompilationReport {
    pub diagnostics: Vec<FileDiagnostic>,
    /// Glossary extracted from the files that compiled without errors.
    /// `None` when no files could be parsed (e.g. manifest failure).
    #[serde(default)]
    pub partial_doc: Option<GlossaryDoc>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_member_iri_joins_concept_and_variant() {
        assert_eq!(enum_member_iri("Chemistry", "NMC"), "Chemistry_NMC");
        assert_eq!(
            enum_member_iri("http://ex.org/s#Status", "LOW_PRIO"),
            "http://ex.org/s#Status_LOW_PRIO"
        );
        assert_eq!(
            member_local_candidates("Chemistry", "NMC"),
            ["Chemistry_NMC".to_string(), "NMC".to_string()]
        );
    }

    #[test]
    fn braces_to_backticks_dashed_names() {
        use links::braces_to_backticks;
        assert_eq!(braces_to_backticks("a {family-name} b"), "a `family-name` b");
        assert_eq!(braces_to_backticks("{Name}"), "`Name`");
        assert_eq!(braces_to_backticks("{a_b}"), "`a_b`");
        assert_eq!(braces_to_backticks("{_x}"), "`_x`");
        for s in ["{-x}", "{x-}", "{-}", "{a b}", "{}", "{_a-b}"] {
            assert_eq!(braces_to_backticks(s), s);
        }
    }

    #[test]
    fn backticks_to_braces_dashed_names() {
        use links::backticks_to_braces;
        let known: HashSet<String> = ["family-name".to_string()].into_iter().collect();
        assert_eq!(backticks_to_braces("see `family-name` here", &known), "see {family-name} here");
        // Invalid dashed shapes stay code, even when listed as known.
        let known2: HashSet<String> = ["x-".to_string(), "-x".to_string()].into_iter().collect();
        assert_eq!(backticks_to_braces("`x-` and `-x`", &known2), "`x-` and `-x`");
        // Valid shape, unknown name: unchanged.
        assert_eq!(backticks_to_braces("`family-name`", &HashSet::new()), "`family-name`");
    }

    #[test]
    fn doc_json_without_individuals_or_datatypes_deserializes() {
        let json = r#"{"package":"hr","base_iri":"http://ex.org/","concepts":[],"properties":[]}"#;
        let doc: GlossaryDoc = serde_json::from_str(json).unwrap();
        assert!(doc.individuals.is_empty() && doc.datatypes.is_empty() && doc.rules.is_empty());
    }

    #[test]
    fn cardinality_text_covers_every_shape() {
        let cases = [
            ((1, Some(1)), "exactly 1"),
            ((0, None), "any"), // `any` and `optional`
            ((1, None), "at least 1"), // bare field and `some`
            ((0, Some(1)), "at most 1"),
            ((3, Some(3)), "exactly 3"),
            ((2, Some(5)), "2 to 5"),
        ];
        for ((min, max), want) in cases {
            assert_eq!(cardinality_text(min, max), want);
        }
    }

    #[test]
    fn bare_field_text_is_at_least_1() {
        let src = "concept C:\n  has name: string\n  has nick: optional string\n";
        let f = rowl::parser::parse_result_strict(rowl::parser::parse_ontology(src)).unwrap();
        let rowl::ast::Declaration::Concept(c) = &f.declarations[0] else { unreachable!() };
        let shape = |i: usize| {
            let (min, max) = c.has_declarations[i].bounds();
            FieldShape::new(false, "string".into(), min, max)
        };
        assert_eq!(shape(0).cardinality_text(), "at least 1");
        assert!(shape(0).required());
        assert_eq!(shape(1).cardinality_text(), "any");
        assert!(!shape(1).required());
    }

    #[test]
    fn field_shape_json_and_required() {
        let list = FieldShape::new(true, "string".into(), 0, Some(1));
        assert_eq!(
            serde_json::to_value(&list).unwrap(),
            serde_json::json!({"collection": "list", "element_type": "string", "bounds": {"min": 0, "max": 1}})
        );
        assert!(!list.required());
        assert_eq!(list.cardinality_text(), "at most 1");
        let any = FieldShape::new(false, "int".into(), 0, None);
        assert_eq!(serde_json::to_value(any.bounds).unwrap(), serde_json::json!({"min": 0, "max": null}));
        assert!(!any.required());
        assert!(FieldShape::new(false, "int".into(), 1, None).required());
        // A field serialized before the shape existed still reads.
        let f: FieldEntry = serde_json::from_str(
            r#"{"name":"a","label":"a","definition":"","type_ref":"int","cardinality":"any"}"#,
        )
        .unwrap();
        assert_eq!(f.shape, FieldShape::default());
    }
}
