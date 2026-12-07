use forge_core::Result;
use forge_laravel::extract::MiddlewareInfo;

use crate::{
    convert::{ConversionDraft, GeneratedFile},
    profile::TargetProfile,
    util,
};

pub fn convert(profile: &TargetProfile, middleware: &[MiddlewareInfo]) -> Result<ConversionDraft> {
    if middleware.is_empty() {
        return Ok(ConversionDraft::needs_review(
            "app/Http/Middleware",
            vec!["no middleware classes found".into()],
        ));
    }
    let mut code = String::from(
        "// Generated middleware pass-throughs. Port each Laravel handle() body before approval.\nuse laravel::http::{middleware, Next, Request, Response};\n",
    );
    for item in middleware {
        let name = util::snake_case(&item.class);
        code.push_str(&format!(
            "\n#[middleware]\npub async fn {name}(request: Request, next: Next) -> laravel::Result<Response> {{\n    // TODO: port {}::handle; currently a pass-through.\n    Ok(next.run(request).await)\n}}\n",
            item.class
        ));
    }
    let draft = ConversionDraft::generated(
        "app/Http/Middleware",
        vec![GeneratedFile {
            path: "src/http/middleware/generated.rs".into(),
            contents: code,
        }],
        vec![format!(
            "generated {} middleware pass-throughs",
            middleware.len()
        )],
        middleware
            .iter()
            .map(|item| format!("{}::handle body needs manual conversion", item.class))
            .collect(),
    );
    draft.check(profile)?;
    Ok(draft)
}
