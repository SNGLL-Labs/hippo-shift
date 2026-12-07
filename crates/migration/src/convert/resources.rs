use forge_core::Result;
use forge_laravel::extract::ResourceInfo;

use crate::{
    convert::{ConversionDraft, GeneratedFile},
    profile::TargetProfile,
    util,
};

pub fn convert(profile: &TargetProfile, resources: &[ResourceInfo]) -> Result<ConversionDraft> {
    if resources.is_empty() {
        return Ok(ConversionDraft::needs_review(
            "app/Http/Resources",
            vec!["no resources found".into()],
        ));
    }
    let mut code =
        String::from("// Generated resource structs. Add serialization fields before approval.\n");
    for resource in resources {
        let name = util::pascal_case(&resource.class);
        code.push_str(&format!("\npub struct {name};\n"));
    }
    let draft = ConversionDraft::generated(
        "app/Http/Resources",
        vec![GeneratedFile {
            path: "src/resources/generated.rs".into(),
            contents: code,
        }],
        vec![format!("generated {} resource structs", resources.len())],
        resources
            .iter()
            .map(|item| {
                format!(
                    "{} fields and serialization need manual conversion",
                    item.class
                )
            })
            .collect(),
    );
    draft.check(profile)?;
    Ok(draft)
}
