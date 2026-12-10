//! Every challenge in the built-in pack loads and validates cleanly.

use std::path::Path;

#[test]
fn built_in_pack_is_valid() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/core");
    let pack = skillsarena_core::challenge::load_pack_dir("core", &dir).unwrap();
    assert!(pack.errors.is_empty(), "load errors: {:#?}", pack.errors);
    assert!(
        pack.challenges.len() >= 10,
        "only {} challenges",
        pack.challenges.len()
    );
    let mut problems = Vec::new();
    for c in &pack.challenges {
        let r = skillsarena_core::challenge::validate(c);
        for e in &r.errors {
            problems.push(format!("{} {}: {}", r.id, e.at, e.message));
        }
        for w in &r.warnings {
            eprintln!("warning: {} {}: {}", r.id, w.at, w.message);
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
