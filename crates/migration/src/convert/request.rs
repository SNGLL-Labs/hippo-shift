use forge_core::Result;
use forge_laravel::extract::{FormRequestInfo, MigrationInfo, ModelInfo};

use crate::{
    convert::{ConversionDraft, GeneratedFile},
    profile::TargetProfile,
    util,
};

pub fn convert(
    profile: &TargetProfile,
    request: &FormRequestInfo,
    model: Option<&ModelInfo>,
    migration: Option<&MigrationInfo>,
) -> Result<ConversionDraft> {
    let mut reasons = Vec::new();
    let mut notes = Vec::new();
    let mut fields = Vec::new();
    let mut uses_date = false;

    for (field, raw) in &request.rules {
        if field.contains('.') || field.contains('*') {
            reasons.push(format!(
                "nested field `{field}` needs a nested input struct; it was not generated"
            ));
            continue;
        }

        let mut rust_type = migration
            .and_then(|migration| {
                migration
                    .columns
                    .iter()
                    .find(|column| column.name == *field)
            })
            .and_then(|column| profile.type_for(&column.kind))
            .map(str::to_string)
            .unwrap_or_else(|| "String".to_string());
        let mut attributes: Vec<String> = Vec::new();
        let mut optional = true;

        for rule in raw.split('|') {
            let rule = rule.trim();
            if rule.is_empty() {
                continue;
            }
            let (name, argument) = match rule.split_once(':') {
                Some((name, argument)) => (name, Some(argument)),
                None => (rule, None),
            };

            match name {
                "required" => {
                    optional = false;
                    attributes.push("required".to_string());
                }
                "nullable" => optional = true,
                "string" => {}
                "integer" | "int" => rust_type = "i64".to_string(),
                "numeric" | "float" | "double" => rust_type = "f64".to_string(),
                "boolean" | "bool" => rust_type = "bool".to_string(),
                "date" => {
                    rust_type = "Date".to_string();
                    uses_date = true;
                }
                "max" => {
                    let value = argument.unwrap_or("0");
                    attributes.push(format!("max_length({value})"));
                }
                "min" => {
                    let value = argument.unwrap_or("0");
                    if rust_type == "i64" || rust_type == "f64" {
                        attributes.push(format!("min_value({value})"));
                    } else {
                        attributes.push(format!("min_length({value})"));
                    }
                }
                "email" => attributes.push("email".to_string()),
                "in" => {
                    let values = argument.unwrap_or_default();
                    if values.trim().is_empty() {
                        reasons.push(format!("rule `in` on `{field}` has no values"));
                        continue;
                    }
                    let quoted = values
                        .split(',')
                        .map(|value| format!("\"{}\"", value.trim()))
                        .collect::<Vec<_>>()
                        .join(", ");
                    attributes.push(format!("one_of({quoted})"));
                }
                "exists" | "unique" => reasons.push(format!(
                    "rule `{rule}` on `{field}` needs a database check; it was not generated"
                )),
                "confirmed" | "array" | "sometimes" | "bail" => {
                    reasons.push(format!("rule `{rule}` on `{field}` is not generated"))
                }
                other => reasons.push(format!("unknown rule `{other}` on `{field}`")),
            }
        }

        let field_type = if optional {
            format!("Option<{rust_type}>")
        } else {
            rust_type
        };

        let attribute_line = if attributes.is_empty() {
            String::new()
        } else {
            format!("    #[validate({})]\n", attributes.join(", "))
        };
        fields.push(format!(
            "{attribute_line}    pub {}: {field_type},",
            util::snake_case(field)
        ));
    }

    if fields.is_empty() {
        return Ok(ConversionDraft::needs_review(
            request.file.clone(),
            vec!["no rules could be mapped for this form request".to_string()],
        ));
    }

    let fills = model.filter(|model| {
        !model.fillable.is_empty()
            && request
                .rules
                .keys()
                .all(|field| model.fillable.contains(field))
    });

    if model.is_some() && fills.is_none() {
        notes.push(
            "the request does not fill the model because its fields are not all mass-assignable; add `fills` only after reviewing fillable"
                .to_string(),
        );
    }

    let mut contents = String::from("use laravel::prelude::*;\n");
    if uses_date {
        contents.push_str("use laravel::time::civil::Date;\n");
    }
    if let Some(model) = fills {
        contents.push_str(&format!("use crate::models::{};\n", model.class));
    }
    contents.push('\n');

    match fills {
        Some(model) => contents.push_str(&format!("#[laravel::input(fills = {})]\n", model.class)),
        None => contents.push_str("#[laravel::input]\n"),
    }
    contents.push_str("#[validate(anyone)]\n");
    contents.push_str(&format!("pub struct {} {{\n", request.class));
    for field in &fields {
        contents.push_str(field);
        contents.push('\n');
    }
    contents.push_str("}\n");

    let path = format!("src/http/requests/{}.rs", util::snake_case(&request.class));

    let draft = ConversionDraft::generated(
        request.file.clone(),
        vec![GeneratedFile { path, contents }],
        notes,
        reasons,
    );
    draft.check(profile)?;
    Ok(draft)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn model() -> ModelInfo {
        ModelInfo {
            class: "Post".into(),
            file: "app/Models/Post.php".into(),
            table: Some("posts".into()),
            fillable: vec!["title".into(), "body".into(), "published_at".into()],
            casts: BTreeMap::new(),
            relations: vec![],
            line: 1,
        }
    }

    fn request() -> FormRequestInfo {
        FormRequestInfo {
            class: "StorePostRequest".into(),
            file: "app/Http/Requests/StorePostRequest.php".into(),
            rules: BTreeMap::from([
                ("title".to_string(), "required|string|max:255".to_string()),
                ("body".to_string(), "required|string".to_string()),
                ("published_at".to_string(), "nullable|date".to_string()),
            ]),
            line: 3,
        }
    }

    #[test]
    fn generates_a_fill_input_with_mapped_rules() {
        let profile = TargetProfile::embedded().expect("profile");
        let draft = convert(&profile, &request(), Some(&model()), None).expect("draft");
        let contents = &draft.target_files[0].contents;
        assert_eq!(
            draft.target_files[0].path,
            "src/http/requests/store_post_request.rs"
        );
        assert!(contents.contains("#[laravel::input(fills = Post)]"));
        assert!(contents.contains("#[validate(anyone)]"));
        assert!(
            contents.contains("#[validate(max_length(255), required)]")
                || contents.contains("#[validate(required, max_length(255))]")
        );
        assert!(contents.contains("pub title: String"));
        assert!(contents.contains("pub published_at: Option<Date>"));
        assert!(contents.contains("use laravel::time::civil::Date;"));
        assert!(!draft.is_review());
    }

    #[test]
    fn database_rules_are_flagged() {
        let profile = TargetProfile::embedded().expect("profile");
        let mut request = request();
        request
            .rules
            .insert("user_id".into(), "required|exists:users,id".into());
        let draft = convert(&profile, &request, None, None).expect("draft");
        assert!(draft.is_review());
        assert!(draft.reasons.iter().any(|reason| reason.contains("exists")));
        assert!(
            draft.target_files[0]
                .contents
                .contains("pub user_id: String")
        );
    }

    #[test]
    fn infers_request_types_from_the_migration() {
        let profile = TargetProfile::embedded().expect("profile");
        let mut request = request();
        request
            .rules
            .insert("user_id".into(), "required|exists:users,id".into());
        let migration = MigrationInfo {
            table: "posts".into(),
            file: "create_posts.php".into(),
            columns: vec![forge_laravel::extract::ColumnInfo {
                name: "user_id".into(),
                kind: "bigInteger".into(),
                nullable: false,
                default: None,
            }],
            line: 1,
        };
        let draft = convert(&profile, &request, None, Some(&migration)).expect("draft");
        assert!(draft.target_files[0].contents.contains("pub user_id: i64"));
    }
    #[test]
    fn omits_fills_when_fields_are_not_mass_assignable() {
        let profile = TargetProfile::embedded().expect("profile");
        let mut model = model();
        model.fillable = vec!["title".into()];
        let draft = convert(&profile, &request(), Some(&model), None).expect("draft");
        assert!(draft.target_files[0].contents.contains("#[laravel::input]"));
        assert!(!draft.target_files[0].contents.contains("fills ="));
        assert!(!draft.notes.is_empty());
    }
}
