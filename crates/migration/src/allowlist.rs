use std::collections::BTreeSet;

use forge_core::{CoreError, Result};
use syn::{
    Path, UseTree,
    visit::{self, Visit},
};

use crate::profile::TargetProfile;

/// Parses generated Rust and returns every path it references.
pub fn collect_paths(source: &str) -> Result<BTreeSet<String>> {
    let file = syn::parse_file(source)
        .map_err(|error| CoreError::Invalid(format!("generated Rust does not parse: {error}")))?;
    let mut collector = Collector {
        paths: BTreeSet::new(),
    };
    collector.visit_file(&file);
    Ok(collector.paths)
}

struct Collector {
    paths: BTreeSet<String>,
}

impl<'ast> Visit<'ast> for Collector {
    fn visit_path(&mut self, path: &'ast Path) {
        if let Some(text) = path_text(path) {
            self.paths.insert(text);
        }
        visit::visit_path(self, path);
    }

    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        let mut prefix = Vec::new();
        walk_use(&item.tree, &mut prefix, &mut self.paths);
    }
}

fn path_text(path: &Path) -> Option<String> {
    let parts: Vec<String> = path
        .segments
        .iter()
        .map(|segment| segment.ident.to_string())
        .collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("::"))
    }
}

fn walk_use(tree: &UseTree, prefix: &mut Vec<String>, out: &mut BTreeSet<String>) {
    match tree {
        UseTree::Path(path) => {
            prefix.push(path.ident.to_string());
            walk_use(&path.tree, prefix, out);
            prefix.pop();
        }
        UseTree::Name(name) => {
            let mut full = prefix.clone();
            full.push(name.ident.to_string());
            out.insert(full.join("::"));
        }
        UseTree::Rename(rename) => {
            let mut full = prefix.clone();
            full.push(rename.ident.to_string());
            out.insert(full.join("::"));
        }
        UseTree::Glob(_) => {
            if !prefix.is_empty() {
                out.insert(prefix.join("::"));
            }
        }
        UseTree::Group(group) => {
            for item in &group.items {
                walk_use(item, prefix, out);
            }
        }
    }
}

/// Fails when generated code references a `laravel::*` path that the pinned
/// profile does not document.
pub fn validate_paths(profile: &TargetProfile, paths: &BTreeSet<String>) -> Result<()> {
    let unknown: Vec<&str> = paths
        .iter()
        .filter(|path| path.starts_with("laravel::"))
        .filter(|path| !profile.allows(path))
        .map(String::as_str)
        .collect();

    if unknown.is_empty() {
        Ok(())
    } else {
        Err(CoreError::Unsupported(format!(
            "generated code uses APIs outside the {} {} profile: {}",
            profile.crate_name,
            profile.version,
            unknown.join(", ")
        )))
    }
}

pub fn check_source(profile: &TargetProfile, source: &str) -> Result<BTreeSet<String>> {
    let paths = collect_paths(source)?;
    validate_paths(profile, &paths)?;
    Ok(paths)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_grouped_use_trees() {
        let paths = collect_paths(
            "use laravel::model::{model, BelongsTo};\n#[model] pub struct P { pub id: i64 }",
        )
        .expect("parse");
        assert!(paths.contains("laravel::model::model"));
        assert!(paths.contains("laravel::model::BelongsTo"));
    }

    #[test]
    fn accepts_documented_apis() {
        let profile = TargetProfile::embedded().expect("profile");
        let source = r#"
use laravel::model::model;
use laravel::time::Timestamp;
use laravel::prelude::*;

#[model]
pub struct Post {
    pub id: i64,
    pub created_at: Timestamp,
}
"#;
        assert!(check_source(&profile, source).is_ok());
    }

    #[test]
    fn rejects_invented_apis() {
        let profile = TargetProfile::embedded().expect("profile");
        let source = r#"
use laravel::wizard::spell;
pub struct Post { pub id: i64 }
"#;
        let error = check_source(&profile, source).expect_err("invented api");
        assert!(error.to_string().contains("laravel::wizard::spell"));
    }

    #[test]
    fn ignores_non_laravel_paths() {
        let profile = TargetProfile::embedded().expect("profile");
        let source = "use std::collections::BTreeMap;\npub fn f() { let _ = std::process::id(); }";
        assert!(check_source(&profile, source).is_ok());
    }

    #[test]
    fn reports_unparseable_rust() {
        assert!(collect_paths("pub struct {").is_err());
    }
}
