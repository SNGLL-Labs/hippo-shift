use serde::{Deserialize, Serialize};

use crate::{ddl::generate_schema, ir::DatabaseAnalysis};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeChange {
    pub path: String,
    pub line: Option<u32>,
    pub rule_id: String,
    pub title: String,
    pub original: Option<String>,
    pub proposed: String,
    pub confidence: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtifactBundle {
    pub schema_sql: String,
    pub baseline_migration: String,
    pub report_markdown: String,
    pub code_changes: Vec<CodeChange>,
    pub required_packages: usize,
    pub blockers: usize,
}

fn baseline_migration(analysis: &DatabaseAnalysis) -> String {
    format!(
        "<?php\n\nuse Illuminate\\Database\\Migrations\\Migration;\nuse Illuminate\\Support\\Facades\\DB;\n\nreturn new class extends Migration\n{{\n    public function up(): void\n    {{\n        $path = database_path('postgresql/schema.sql');\n        if (! is_file($path)) {{\n            throw new \\RuntimeException('Missing database/postgresql/schema.sql');\n        }}\n        DB::unprepared(file_get_contents($path));\n    }}\n\n    public function down(): void\n    {{\n        // The baseline is intentionally not reversed automatically.\n    }}\n}};\n// Generated for PostgreSQL {} from {}.\n",
        analysis.target_profile, analysis.source_fingerprint
    )
}

fn report(analysis: &DatabaseAnalysis) -> String {
    let mut text = String::new();
    text.push_str("# MySQL to PostgreSQL portability report\n\n");
    text.push_str(&format!("- Project: {}\n", analysis.project_name));
    text.push_str(&format!("- Source: {}\n", analysis.source_version));
    text.push_str(&format!(
        "- Target: PostgreSQL {}\n",
        analysis.target_profile
    ));
    text.push_str(&format!("- Generated: {}\n", analysis.generated_at));
    text.push_str(&format!(
        "- Fingerprint: `{}`\n",
        analysis.source_fingerprint
    ));
    text.push_str(&format!(
        "- Objects: {} tables, {} columns\n",
        analysis.summary.tables, analysis.summary.columns
    ));
    text.push_str(&format!(
        "- Findings: {} blockers, {} high, {} medium, {} low\n\n",
        analysis.summary.blockers,
        analysis.summary.high,
        analysis.summary.medium,
        analysis.summary.low
    ));

    if analysis.has_blockers() {
        text.push_str("> This plan has blockers. Cutover is not allowed until every blocker is resolved or explicitly converted to an approved deviation.\n\n");
    }

    text.push_str("## Objects\n\n");
    text.push_str("| Table | Status | Risk | Columns |\n|---|---|---|---|\n");
    for object in &analysis.objects {
        text.push_str(&format!(
            "| {} | {} | {} | {} |\n",
            object.name,
            object.status,
            object.risk,
            object.columns.len()
        ));
    }

    text.push_str("\n## Findings\n\n");
    if analysis.findings.is_empty() {
        text.push_str("No findings.\n");
    } else {
        text.push_str("| Severity | Rule | Object | File | Detail |\n|---|---|---|---|---|\n");
        for finding in &analysis.findings {
            text.push_str(&format!(
                "| {} | {} | {} | {} | {} |\n",
                finding.severity,
                finding.rule_id,
                finding.object_name.as_deref().unwrap_or("-"),
                finding
                    .file
                    .as_deref()
                    .map(|file| format!("{}:{}", file, finding.line.unwrap_or_default()))
                    .unwrap_or_else(|| "-".into()),
                finding.detail.replace('|', "\\|")
            ));
        }
    }

    if !analysis.required_extensions.is_empty() {
        text.push_str("\n## Required extensions\n\n");
        for extension in &analysis.required_extensions {
            text.push_str(&format!("- `{extension}`\n"));
        }
    }

    if !analysis.required_packages.is_empty() {
        text.push_str("\n## Package review\n\n");
        text.push_str(
            "| Package | Current | Proposed | Severity | Reason |\n|---|---|---|---|---|\n",
        );
        for package in &analysis.required_packages {
            text.push_str(&format!(
                "| {} | {} | {} | {} | {} |\n",
                package.package,
                package.current.as_deref().unwrap_or("-"),
                package.proposed.as_deref().unwrap_or("keep / verify"),
                package.severity,
                package.reason.replace('|', "\\|")
            ));
        }
    }

    text.push_str("\n## Cutover guardrails\n\n");
    text.push_str("- Source remains read-only and untouched.\n");
    text.push_str("- Target is isolated until the approved cutover.\n");
    text.push_str(
        "- Every table needs matching row counts and canonical hashes, or an approved deviation.\n",
    );
    text.push_str("- PostgreSQL 19 is preview until its integration matrix is verified.\n");
    text
}

pub fn build_artifacts(analysis: &DatabaseAnalysis) -> ArtifactBundle {
    let mut code_changes = Vec::new();
    for finding in &analysis.findings {
        if let Some(file) = &finding.file
            && let Some(proposed) = &finding.proposed_fix
        {
            code_changes.push(CodeChange {
                path: file.clone(),
                line: finding.line,
                rule_id: finding.rule_id.clone(),
                title: finding.title.clone(),
                original: None,
                proposed: proposed.clone(),
                confidence: if finding.severity == "low" {
                    "medium".into()
                } else {
                    "review".into()
                },
            });
        }
    }

    ArtifactBundle {
        schema_sql: generate_schema(analysis),
        baseline_migration: baseline_migration(analysis),
        report_markdown: report(analysis),
        code_changes,
        required_packages: analysis.required_packages.len(),
        blockers: analysis.summary.blockers,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{AnalysisSummary, DatabaseAnalysis};

    fn analysis() -> DatabaseAnalysis {
        DatabaseAnalysis {
            generated_at: "now".into(),
            project_name: "Acme".into(),
            source_version: "mysql".into(),
            target_version: "18".into(),
            source_fingerprint: "abc".into(),
            target_profile: "18".into(),
            objects: Vec::new(),
            findings: Vec::new(),
            required_extensions: Vec::new(),
            required_packages: Vec::new(),
            summary: AnalysisSummary::default(),
        }
    }

    #[test]
    fn produces_a_baseline_and_report() {
        let bundle = build_artifacts(&analysis());
        assert!(bundle.schema_sql.contains("Generated by Hippo Shift"));
        assert!(
            bundle
                .baseline_migration
                .contains("database/postgresql/schema.sql")
        );
        assert!(bundle.report_markdown.contains("MySQL to PostgreSQL"));
    }
}
