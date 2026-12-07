use forge_core::Result;
use forge_laravel::extract::PolicyInfo;

use crate::{
    convert::{ConversionDraft, GeneratedFile},
    profile::TargetProfile,
    util,
};

pub fn convert(profile: &TargetProfile, policies: &[PolicyInfo]) -> Result<ConversionDraft> {
    if policies.is_empty() {
        return Ok(ConversionDraft::needs_review(
            "app/Policies",
            vec!["no policies found".into()],
        ));
    }
    let mut code = String::from(
        "// Generated policy structs. Add ability methods before approval.\nuse laravel::auth::policy;\n",
    );
    for policy in policies {
        let name = util::pascal_case(&policy.class);
        code.push_str(&format!(
            "\npub struct {name};\n\n#[policy]\nimpl {name} {{}}\n"
        ));
    }
    let draft = ConversionDraft::generated(
        "app/Policies",
        vec![GeneratedFile {
            path: "src/policies/generated.rs".into(),
            contents: code,
        }],
        vec![format!("generated {} policy structs", policies.len())],
        policies
            .iter()
            .map(|policy| format!("{} ability methods need manual conversion", policy.class))
            .collect(),
    );
    draft.check(profile)?;
    Ok(draft)
}
