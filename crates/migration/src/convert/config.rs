use forge_core::Result;
use forge_laravel::extract::ConfigInfo;

use crate::{
    convert::{ConversionDraft, GeneratedFile},
    profile::TargetProfile,
    util,
};

fn rust_default(raw: &str) -> (String, String) {
    let raw = raw.trim();
    if raw == "true" || raw == "false" {
        return ("bool".into(), raw.to_string());
    }
    if raw.parse::<i64>().is_ok() {
        return ("i64".into(), raw.to_string());
    }
    if (raw.starts_with('\'') && raw.ends_with('\''))
        || (raw.starts_with('"') && raw.ends_with('"'))
    {
        return ("String".into(), raw.to_string());
    }
    ("String".into(), "String::new()".into())
}

pub fn convert(profile: &TargetProfile, configs: &[ConfigInfo]) -> Result<ConversionDraft> {
    let mut code = String::from(
        "// Generated from Laravel config/*.php. Review every field before approval.\nuse laravel::config::Section;\n",
    );
    let mut reasons = Vec::new();
    let mut fields = 0usize;
    for config in configs {
        let name = format!("{}Config", util::pascal_case(&config.section));
        code.push_str(&format!(
            "\n#[derive(Clone, Section)]\npub struct {name} {{\n"
        ));
        for field in &config.fields {
            let field_name = util::snake_case(&field.key);
            if field_name.is_empty() {
                reasons.push(format!("config key `{}` has no valid Rust name", field.key));
                continue;
            }
            let env = field.env.clone().unwrap_or_default();
            let (type_name, default) = field
                .default
                .as_deref()
                .map(rust_default)
                .unwrap_or_else(|| ("Option<String>".into(), String::new()));
            if default.is_empty() {
                code.push_str(&format!(
                    "    #[env(\"{env}\")]\n    pub {field_name}: {type_name},\n"
                ));
            } else {
                code.push_str(&format!(
                    "    #[env(\"{env}\", default = {default})]\n    pub {field_name}: {type_name},\n"
                ));
            }
            fields += 1;
        }
        code.push_str("}\n");
    }
    if fields == 0 {
        return Ok(ConversionDraft::needs_review(
            "config/",
            vec!["no env-backed config fields were found".into()],
        ));
    }
    code.push('\n');
    let draft = ConversionDraft::generated(
        "config/",
        vec![GeneratedFile {
            path: "src/config/generated.rs".into(),
            contents: code,
        }],
        vec![format!("generated {fields} config fields")],
        reasons,
    );
    draft.check(profile)?;
    Ok(draft)
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_laravel::extract::ConfigField;

    #[test]
    fn generates_a_documented_section() {
        let profile = TargetProfile::embedded().expect("profile");
        let configs = vec![ConfigInfo {
            section: "app".into(),
            file: "config/app.php".into(),
            fields: vec![
                ConfigField {
                    key: "name".into(),
                    env: Some("APP_NAME".into()),
                    default: Some("\"Laravel\"".into()),
                },
                ConfigField {
                    key: "debug".into(),
                    env: Some("APP_DEBUG".into()),
                    default: Some("false".into()),
                },
            ],
            line: 1,
        }];
        let draft = convert(&profile, &configs).expect("convert");
        let code = &draft.target_files[0].contents;
        println!("{code}");
        assert!(code.contains("pub struct AppConfig"));
        assert!(code.contains("#[env(\"APP_NAME\", default = \"Laravel\")]"));
        assert!(code.contains("pub debug: bool"));
    }
}
