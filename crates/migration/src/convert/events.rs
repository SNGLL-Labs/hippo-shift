use forge_core::Result;
use forge_laravel::extract::{EventInfo, ListenerInfo};

use crate::{
    convert::{ConversionDraft, GeneratedFile},
    profile::TargetProfile,
    util,
};

pub fn convert_events(profile: &TargetProfile, events: &[EventInfo]) -> Result<ConversionDraft> {
    let mut code = String::from(
        "// Generated event structs. Add the Laravel payload fields before approval.\nuse laravel::event::Event;\n",
    );
    for event in events {
        let name = util::pascal_case(&event.class);
        code.push_str(&format!("\n#[derive(Event)]\npub struct {name} {{}}\n"));
    }
    let draft = ConversionDraft::generated(
        "app/Events",
        vec![GeneratedFile {
            path: "src/events/generated.rs".into(),
            contents: code,
        }],
        vec![format!("generated {} event structs", events.len())],
        events
            .iter()
            .map(|event| format!("{} payload fields need manual conversion", event.class))
            .collect(),
    );
    draft.check(profile)?;
    Ok(draft)
}

pub fn convert_listeners(
    profile: &TargetProfile,
    listeners: &[ListenerInfo],
) -> Result<ConversionDraft> {
    let mut code = String::from(
        "// Generated listeners. Port each Laravel handle() body before approval.\nuse laravel::event::{listener, Event};\n",
    );
    let mut reasons = Vec::new();
    for listener in listeners {
        let Some(event) = &listener.event else {
            reasons.push(format!("{} has no typed handle() event", listener.class));
            continue;
        };
        let event_name = util::pascal_case(event);
        let function = util::snake_case(&listener.class);
        code.push_str(&format!("\n#[listener]\npub async fn {function}(event: Event<{event_name}>) -> laravel::Result<()> {{\n    let _ = event;\n    Ok(())\n}}\n"));
        reasons.push(format!("{} body needs manual conversion", listener.class));
    }
    if code.lines().count() <= 2 {
        return Ok(ConversionDraft::needs_review("app/Listeners", reasons));
    }
    let draft = ConversionDraft::generated(
        "app/Listeners",
        vec![GeneratedFile {
            path: "src/listeners/generated.rs".into(),
            contents: format!("use crate::events::generated::*;\n{code}"),
        }],
        vec![format!("generated {} listeners", listeners.len())],
        reasons,
    );
    draft.check(profile)?;
    Ok(draft)
}
