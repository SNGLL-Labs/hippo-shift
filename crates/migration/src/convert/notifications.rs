use forge_core::Result;
use forge_laravel::extract::NotificationInfo;

use crate::{
    convert::{ConversionDraft, GeneratedFile},
    profile::TargetProfile,
    util,
};

pub fn convert(
    profile: &TargetProfile,
    notifications: &[NotificationInfo],
) -> Result<ConversionDraft> {
    if notifications.is_empty() {
        return Ok(ConversionDraft::needs_review(
            "app/Notifications",
            vec!["no notifications found".into()],
        ));
    }
    let mut code = String::from(
        "// Generated notification structs. Add channels and message methods before approval.\n",
    );
    for notification in notifications {
        let name = util::pascal_case(&notification.class);
        code.push_str(&format!("\npub struct {name};\n"));
    }
    let draft = ConversionDraft::generated(
        "app/Notifications",
        vec![GeneratedFile {
            path: "src/notifications/generated.rs".into(),
            contents: code,
        }],
        vec![format!(
            "generated {} notification structs",
            notifications.len()
        )],
        notifications
            .iter()
            .map(|item| format!("{} channels and body need manual conversion", item.class))
            .collect(),
    );
    draft.check(profile)?;
    Ok(draft)
}
