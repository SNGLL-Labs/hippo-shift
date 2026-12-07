use forge_core::Result;
use forge_laravel::extract::{FormRequestInfo, ModelInfo, RouteInfo};

use crate::{
    convert::{ConversionDraft, GeneratedFile},
    profile::TargetProfile,
    util,
};

pub fn convert(
    profile: &TargetProfile,
    module: &str,
    controller: &str,
    actions: &[RouteInfo],
    models: &[ModelInfo],
    requests: &[FormRequestInfo],
) -> Result<ConversionDraft> {
    let base = util::struct_name(controller);
    let base = base.trim_end_matches("Controller");
    let model = models.iter().find(|candidate| candidate.class == base);

    let mut functions = Vec::new();
    let mut reasons = Vec::new();
    let mut notes = Vec::new();
    let mut needs_create = false;
    let mut request_import: Option<String> = None;

    for action in actions {
        let Some(handler) = &action.handler else {
            continue;
        };
        let Some((_, method)) = handler.split_once('@') else {
            continue;
        };

        match (action.method.as_str(), method) {
            ("GET", "show") => {
                let Some(model) = model else {
                    reasons.push(format!(
                        "cannot generate `show` because model `{base}` was not found"
                    ));
                    continue;
                };
                let parameter = first_parameter(&action.path).unwrap_or_else(|| "id".to_string());
                functions.push(format!(
                    "pub async fn show(Params({parameter}): Params<i64>) -> laravel::Result<Json<{class}>> {{\n    let record = {class}::find_or_fail({parameter}).await?;\n    Ok(Json(record))\n}}",
                    class = model.class,
                ));
            }
            ("POST", "store") => {
                let Some(model) = model else {
                    reasons.push(format!(
                        "cannot generate `store` because model `{base}` was not found"
                    ));
                    continue;
                };
                let request = requests.iter().find(|candidate| {
                    candidate.class.ends_with("Request")
                        && candidate.class.contains(base)
                        && (candidate.class.starts_with("Store")
                            || candidate.class.contains("Create"))
                });
                let Some(request) = request else {
                    reasons.push(format!(
                        "cannot generate `store` because no Store{base}Request was found"
                    ));
                    continue;
                };
                functions.push(format!(
                    "pub async fn store(Valid(form): Valid<{request}>) -> laravel::Result<Json<{class}>> {{\n    let record = create!({class} {{ ..form }}).await?;\n    Ok(Json(record))\n}}",
                    request = request.class,
                    class = model.class,
                ));
                needs_create = true;
                request_import = Some(request.class.clone());
            }
            (verb, action_name) => reasons.push(format!(
                "`{action_name}` on {verb} {} has no deterministic handler mapping",
                action.path
            )),
        }
    }

    if functions.is_empty() {
        return Ok(ConversionDraft::needs_review(
            format!("{controller}@{module}"),
            reasons,
        ));
    }

    if let Some(model) = model {
        if model.fillable.is_empty() {
            notes.push(
                "the model has no fillable fields; `create!` must be reviewed before it can write"
                    .to_string(),
            );
        }
    }

    let mut contents = String::from("use laravel::prelude::*;\n");
    if needs_create {
        contents.push_str("use laravel::model::create;\n");
    }
    if let Some(model) = model {
        contents.push_str(&format!("use crate::models::{};\n", model.class));
    }
    if let Some(request) = &request_import {
        contents.push_str(&format!(
            "use crate::http::requests::{};\n",
            util::snake_case(request)
        ));
    }
    contents.push('\n');

    for (index, function) in functions.iter().enumerate() {
        if index > 0 {
            contents.push('\n');
        }
        contents.push_str(function);
        contents.push('\n');
    }

    let path = format!("src/http/handlers/{module}.rs");
    let draft = ConversionDraft::generated(
        format!("app/Http/Controllers/{controller}.php"),
        vec![GeneratedFile { path, contents }],
        notes,
        reasons,
    );
    draft.check(profile)?;
    Ok(draft)
}

fn first_parameter(path: &str) -> Option<String> {
    let start = path.find('{')?;
    let end = path[start..].find('}')? + start;
    let name = path[start + 1..end].trim_end_matches('?').trim();
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn route(method: &str, path: &str, action: &str) -> RouteInfo {
        RouteInfo {
            method: method.into(),
            path: path.into(),
            handler: Some(format!("PostController@{action}")),
            middleware: vec![],
            source: "routes/api.php".into(),
            line: 1,
            confidence: 0.9,
        }
    }

    fn models() -> Vec<ModelInfo> {
        vec![ModelInfo {
            class: "Post".into(),
            file: "app/Models/Post.php".into(),
            table: Some("posts".into()),
            fillable: vec!["title".into()],
            casts: BTreeMap::new(),
            relations: vec![],
            line: 1,
        }]
    }

    fn requests() -> Vec<FormRequestInfo> {
        vec![FormRequestInfo {
            class: "StorePostRequest".into(),
            file: "app/Http/Requests/StorePostRequest.php".into(),
            rules: BTreeMap::new(),
            line: 1,
        }]
    }

    #[test]
    fn generates_show_and_store_handlers() {
        let profile = TargetProfile::embedded().expect("profile");
        let actions = vec![
            route("GET", "/api/posts/{post}", "show"),
            route("POST", "/api/posts", "store"),
        ];
        let draft = convert(
            &profile,
            "post",
            "PostController",
            &actions,
            &models(),
            &requests(),
        )
        .expect("draft");

        let contents = &draft.target_files[0].contents;
        assert_eq!(draft.target_files[0].path, "src/http/handlers/post.rs");
        assert!(contents.contains(
            "pub async fn show(Params(post): Params<i64>) -> laravel::Result<Json<Post>>"
        ));
        assert!(contents.contains("Post::find_or_fail(post).await?"));
        assert!(contents.contains("pub async fn store(Valid(form): Valid<StorePostRequest>)"));
        assert!(contents.contains("create!(Post { ..form })"));
        assert!(contents.contains("use laravel::model::create;"));
        assert!(!draft.is_review());
    }

    #[test]
    fn unsupported_actions_need_review() {
        let profile = TargetProfile::embedded().expect("profile");
        let actions = vec![route("GET", "/api/posts", "index")];
        let draft = convert(
            &profile,
            "post",
            "PostController",
            &actions,
            &models(),
            &requests(),
        )
        .expect("draft");
        assert!(draft.is_review());
        assert!(draft.reasons.iter().any(|reason| reason.contains("index")));
    }

    #[test]
    fn extracts_the_first_path_parameter() {
        assert_eq!(first_parameter("/posts/{post}"), Some("post".into()));
        assert_eq!(first_parameter("/posts"), None);
        assert_eq!(first_parameter("/archive/{year?}"), Some("year".into()));
    }
}
