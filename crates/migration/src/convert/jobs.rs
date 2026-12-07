use forge_core::Result;
use forge_laravel::extract::JobInfo;

use crate::{
    convert::{ConversionDraft, GeneratedFile},
    profile::TargetProfile,
    util,
};

pub fn convert(profile: &TargetProfile, jobs: &[JobInfo]) -> Result<ConversionDraft> {
    if jobs.is_empty() {
        return Ok(ConversionDraft::needs_review(
            "app/Jobs",
            vec!["no jobs found".into()],
        ));
    }
    let mut code =
        String::from("// Generated job structs. Port each handle() body before approval.\n");
    for job in jobs {
        let name = util::pascal_case(&job.class);
        code.push_str(&format!(
            "\npub struct {name};\n\nimpl {name} {{\n    pub async fn handle(&self) -> laravel::Result<()> {{\n        Ok(())\n    }}\n}}\n"
        ));
    }
    let draft = ConversionDraft::generated(
        "app/Jobs",
        vec![GeneratedFile {
            path: "src/jobs/generated.rs".into(),
            contents: code,
        }],
        vec![format!("generated {} jobs", jobs.len())],
        jobs.iter()
            .map(|job| format!("{}::handle body needs manual conversion", job.class))
            .collect(),
    );
    draft.check(profile)?;
    Ok(draft)
}
