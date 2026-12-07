use forge_core::Result;
use forge_laravel::extract::ServiceInfo;

use crate::{
    convert::{ConversionDraft, GeneratedFile},
    profile::TargetProfile,
    util,
};

pub fn convert(profile: &TargetProfile, services: &[ServiceInfo]) -> Result<ConversionDraft> {
    if services.is_empty() {
        return Ok(ConversionDraft::needs_review(
            "app/Services",
            vec!["no services found".into()],
        ));
    }
    let mut code =
        String::from("// Generated service structs. Port method bodies before approval.\n");
    for service in services {
        let name = util::pascal_case(&service.class);
        let methods = if service.methods.is_empty() {
            "none".to_string()
        } else {
            service.methods.join(", ")
        };
        code.push_str(&format!(
            "\npub struct {name};\n\nimpl {name} {{\n    // Laravel methods to port: {methods}\n}}\n"
        ));
    }
    let draft = ConversionDraft::generated(
        "app/Services",
        vec![GeneratedFile {
            path: "src/services/generated.rs".into(),
            contents: code,
        }],
        vec![format!("generated {} service structs", services.len())],
        services
            .iter()
            .map(|service| format!("{} method bodies need manual conversion", service.class))
            .collect(),
    );
    draft.check(profile)?;
    Ok(draft)
}
