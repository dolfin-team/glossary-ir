use sha2::{Digest, Sha256};

/// Hex SHA-256 identifying an import artifact. Hashed fields, in order:
/// `ontology_iri`, `version`, `turtle`, `interface_json`, `closure_turtle`.
/// Each string is written as its byte length (u64 big-endian) then its bytes,
/// so `("ab","c")` and `("a","bc")` differ. `version` is first tagged
/// `0` (None) or `1` (Some), so `None` and `Some("")` differ.
/// splash-meta's `put_artifact` stores under `urn:import-artifact:<this>`;
/// `dolfin-locks` compares it with `lock.json`'s `artifact_hash`.
pub fn artifact_hash(
    ontology_iri: &str,
    version: Option<&str>,
    turtle: &str,
    interface_json: &str,
    closure_turtle: &str,
) -> String {
    let mut h = Sha256::new();
    let mut field = |s: &str| {
        h.update((s.len() as u64).to_be_bytes());
        h.update(s.as_bytes());
    };
    field(ontology_iri);
    match version {
        None => field("\0"),
        Some(v) => {
            field("\u{1}");
            field(v);
        }
    }
    field(turtle);
    field(interface_json);
    field(closure_turtle);
    hex::encode(h.finalize())
}

#[cfg(test)]
mod tests {
    use super::artifact_hash;

    #[test]
    fn hash_fields_are_unambiguous() {
        assert_ne!(artifact_hash("ab", None, "c", "", ""), artifact_hash("a", None, "bc", "", ""));
        assert_ne!(artifact_hash("a", None, "", "", ""), artifact_hash("a", Some(""), "", "", ""));
    }

    /// Pins the on-disk lock format: this digest must never change.
    #[test]
    fn artifact_hash_is_pinned() {
        assert_eq!(
            artifact_hash("http://ex.org/o", Some("1"), "ttl", "{}", ""),
            "49ee9274999c44e771b8696fe43fbb81138e553017a0b6b79d9d76c0ee2362d9"
        );
    }
}
