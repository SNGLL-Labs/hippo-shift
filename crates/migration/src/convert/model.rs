use std::collections::BTreeSet;

use forge_core::Result;
use forge_laravel::extract::{MigrationInfo, ModelInfo};

use crate::{
    convert::{ConversionDraft, GeneratedFile},
    profile::TargetProfile,
    util,
};

const RESERVED_FIELDS: &[&str] = &[
    "query",
    "find",
    "create",
    "update",
    "delete",
    "all",
    "first",
    "insert",
    "increment",
    "decrement",
];

pub fn convert(
    profile: &TargetProfile,
    model: &ModelInfo,
    migration: Option<&MigrationInfo>,
) -> Result<ConversionDraft> {
    let Some(migration) = migration else {
        return Ok(ConversionDraft::needs_review(
            model.file.clone(),
            vec![format!(
                "no migration found for model {} (table {})",
                model.class,
                model.table.as_deref().unwrap_or("unknown")
            )],
        ));
    };

    let mut reasons = Vec::new();
    let mut notes = Vec::new();
    let mut fields = Vec::new();
    let mut imports: BTreeSet<&'static str> = BTreeSet::new();
    let mut model_imports: BTreeSet<String> = BTreeSet::new();
    let mut uses_belongs_to = false;

    imports.insert("model");

    for column in &migration.columns {
        let cast = model.casts.get(&column.name).map(String::as_str);
        let (rust_type, import_key) = map_type(
            profile,
            &column.kind,
            cast,
            &column.name,
            &mut reasons,
            &mut notes,
        );
        if let Some(key) = import_key {
            imports.insert(key);
        }

        let mut field_name = column.name.clone();
        let mut attribute = String::new();
        if RESERVED_FIELDS.contains(&field_name.as_str()) {
            attribute = format!("    #[column(\"{}\")]\n", column.name);
            field_name.push_str("_column");
            notes.push(format!(
                "column `{}` was renamed to `{}` because `#[model]` generates that method",
                column.name, field_name
            ));
        }

        let field_type = if column.nullable && !rust_type.starts_with("Option<") {
            format!("Option<{rust_type}>")
        } else {
            rust_type
        };

        fields.push(format!("{attribute}    pub {field_name}: {field_type},"));
    }

    for relation in &model.relations {
        if relation.kind != "belongsTo" {
            reasons.push(format!(
                "relation `{}` of kind `{}` has no deterministic mapping in the 0.2.0 profile",
                relation.method, relation.kind
            ));
            continue;
        }
        if relation.target.is_empty() {
            reasons.push(format!(
                "relation `{}` does not name a target class",
                relation.method
            ));
            continue;
        }

        let target = util::struct_name(&relation.target);
        fields.push(format!(
            "    #[belongs_to]\n    pub {}: BelongsTo<{}>,",
            util::snake_case(&relation.method),
            target
        ));
        uses_belongs_to = true;
        if target != model.class {
            model_imports.insert(target);
        }
    }

    if fields.is_empty() {
        return Ok(ConversionDraft::needs_review(
            model.file.clone(),
            vec!["no columns could be mapped for this model".to_string()],
        ));
    }

    let mut contents = String::new();
    if uses_belongs_to {
        contents.push_str("use laravel::model::{BelongsTo, model};\n");
    } else {
        contents.push_str("use laravel::model::model;\n");
    }
    if imports.contains("time") {
        contents.push_str("use laravel::time::Timestamp;\n");
    }
    if imports.contains("decimal") {
        contents.push_str("use laravel::numeric::Decimal;\n");
    }
    if imports.contains("uuid") {
        contents.push_str("use laravel::str::Uuid;\n");
    }
    if imports.contains("ulid") {
        contents.push_str("use laravel::str::Ulid;\n");
    }
    for target in &model_imports {
        contents.push_str(&format!("use crate::models::{target};\n"));
    }

    contents.push_str("\n#[model]\n");
    contents.push_str(&format!("pub struct {} {{\n", model.class));
    for field in &fields {
        contents.push_str(field);
        contents.push('\n');
    }
    contents.push_str("}\n");

    let path = format!("src/models/{}.rs", util::snake_case(&model.class));
    let draft = ConversionDraft::generated(
        model.file.clone(),
        vec![GeneratedFile { path, contents }],
        notes,
        reasons,
    );
    draft.check(profile)?;
    Ok(draft)
}

fn map_type(
    profile: &TargetProfile,
    kind: &str,
    cast: Option<&str>,
    column: &str,
    reasons: &mut Vec<String>,
    notes: &mut Vec<String>,
) -> (String, Option<&'static str>) {
    if let Some(cast) = cast {
        if let Some(mapped) = cast_type(cast, column, reasons, notes) {
            return mapped;
        }
    }

    match profile.type_for(kind) {
        Some("Timestamp") => ("Timestamp".to_string(), Some("time")),
        Some("Decimal") => ("Decimal".to_string(), Some("decimal")),
        Some("Uuid") => ("Uuid".to_string(), Some("uuid")),
        Some("Ulid") => ("Ulid".to_string(), Some("ulid")),
        Some("serde_json::Value") => ("serde_json::Value".to_string(), None),
        Some("std::net::IpAddr") => ("std::net::IpAddr".to_string(), None),
        Some(other) => (other.to_string(), None),
        None => {
            reasons.push(format!(
                "unknown column kind `{kind}` for `{column}`; defaulted to String"
            ));
            ("String".to_string(), None)
        }
    }
}

fn cast_type(
    cast: &str,
    column: &str,
    reasons: &mut Vec<String>,
    notes: &mut Vec<String>,
) -> Option<(String, Option<&'static str>)> {
    let base = cast.split(':').next().unwrap_or(cast).trim();
    match base {
        "boolean" | "bool" => Some(("bool".to_string(), None)),
        "integer" | "int" => Some(("i64".to_string(), None)),
        "float" | "double" => Some(("f64".to_string(), None)),
        "decimal" => Some(("Decimal".to_string(), Some("decimal"))),
        "datetime" | "immutable_datetime" | "timestamp" | "date" => {
            Some(("Timestamp".to_string(), Some("time")))
        }
        "array" | "json" | "object" | "collection" => Some(("serde_json::Value".to_string(), None)),
        "encrypted" => {
            reasons.push(format!(
                "column `{column}` is encrypted in PHP; it is generated as a plain String and needs an explicit encryption decision"
            ));
            Some(("String".to_string(), None))
        }
        other if other.contains("::") => {
            notes.push(format!(
                "custom cast `{cast}` on `{column}` was flattened to String"
            ));
            reasons.push(format!(
                "custom cast `{cast}` on `{column}` requires a manual mapping"
            ));
            Some(("String".to_string(), None))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_laravel::extract::{ColumnInfo, RelationInfo};
    use std::collections::BTreeMap;

    fn model() -> ModelInfo {
        ModelInfo {
            class: "Post".into(),
            file: "app/Models/Post.php".into(),
            table: Some("blog_posts".into()),
            fillable: vec!["title".into(), "body".into()],
            casts: BTreeMap::from([("published_at".to_string(), "datetime".to_string())]),
            relations: vec![RelationInfo {
                method: "user".into(),
                kind: "belongsTo".into(),
                target: "User".into(),
            }],
            line: 3,
        }
    }

    fn migration() -> MigrationInfo {
        MigrationInfo {
            table: "blog_posts".into(),
            file: "database/migrations/create_blog_posts.php".into(),
            columns: vec![
                ColumnInfo {
                    name: "id".into(),
                    kind: "id".into(),
                    nullable: false,
                    default: None,
                },
                ColumnInfo {
                    name: "title".into(),
                    kind: "string".into(),
                    nullable: false,
                    default: None,
                },
                ColumnInfo {
                    name: "body".into(),
                    kind: "text".into(),
                    nullable: true,
                    default: None,
                },
                ColumnInfo {
                    name: "published_at".into(),
                    kind: "timestamp".into(),
                    nullable: true,
                    default: None,
                },
            ],
            line: 2,
        }
    }

    #[test]
    fn generates_a_model_with_types_and_a_relationship() {
        let profile = TargetProfile::embedded().expect("profile");
        let draft = convert(&profile, &model(), Some(&migration())).expect("draft");
        let file = &draft.target_files[0];
        assert_eq!(file.path, "src/models/post.rs");
        assert!(file.contents.contains("pub id: i64"));
        assert!(file.contents.contains("pub title: String"));
        assert!(file.contents.contains("pub body: Option<String>"));
        assert!(
            file.contents
                .contains("pub published_at: Option<Timestamp>")
        );
        assert!(file.contents.contains("#[belongs_to]"));
        assert!(file.contents.contains("pub user: BelongsTo<User>"));
        assert!(file.contents.contains("use crate::models::User;"));
        assert_eq!(draft.status, "generated");
    }

    #[test]
    fn missing_migration_needs_review() {
        let profile = TargetProfile::embedded().expect("profile");
        let draft = convert(&profile, &model(), None).expect("draft");
        assert!(draft.is_review());
        assert!(draft.target_files.is_empty());
    }

    #[test]
    fn unknown_columns_are_flagged_but_still_deterministic() {
        let profile = TargetProfile::embedded().expect("profile");
        let mut migration = migration();
        migration.columns.push(ColumnInfo {
            name: "geometry".into(),
            kind: "geometry".into(),
            nullable: true,
            default: None,
        });
        let draft = convert(&profile, &model(), Some(&migration)).expect("draft");
        assert!(draft.is_review());
        assert!(
            draft
                .reasons
                .iter()
                .any(|reason| reason.contains("geometry"))
        );
    }

    #[test]
    fn reserved_field_names_get_a_column_annotation() {
        let profile = TargetProfile::embedded().expect("profile");
        let mut migration = migration();
        migration.columns.push(ColumnInfo {
            name: "query".into(),
            kind: "string".into(),
            nullable: true,
            default: None,
        });
        let draft = convert(&profile, &model(), Some(&migration)).expect("draft");
        let contents = &draft.target_files[0].contents;
        assert!(contents.contains("#[column(\"query\")]"));
        assert!(contents.contains("pub query_column: Option<String>"));
    }
}
