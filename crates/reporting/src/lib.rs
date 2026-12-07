//! Report rendering. Markdown, JSON and HTML are generated from one structured
//! report; PDF is produced by printing the HTML view in the desktop webview.

#![forbid(unsafe_code)]

use forge_core::{CoreError, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyValue {
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportSection {
    pub title: String,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub title: String,
    pub generated_at: String,
    pub metadata: Vec<KeyValue>,
    pub sections: Vec<ReportSection>,
}

impl Report {
    pub fn render(&self, format: &str) -> Result<String> {
        match format.to_ascii_lowercase().as_str() {
            "md" | "markdown" => Ok(self.render_markdown()),
            "html" => Ok(self.render_html()),
            "json" => self.render_json(),
            other => Err(CoreError::Unsupported(format!(
                "unsupported report format: {other}"
            ))),
        }
    }

    pub fn render_markdown(&self) -> String {
        let mut output = format!("# {}\n\nGenerated at {}\n\n", self.title, self.generated_at);

        if !self.metadata.is_empty() {
            output.push_str("| Field | Value |\n|---|---|\n");
            for item in &self.metadata {
                output.push_str(&format!(
                    "| {} | {} |\n",
                    item.label,
                    escape_markdown(&item.value)
                ));
            }
            output.push('\n');
        }

        for section in &self.sections {
            output.push_str(&format!("## {}\n\n", section.title));
            for line in &section.lines {
                output.push_str(&format!("- {line}\n"));
            }
            output.push('\n');
        }

        output
    }

    pub fn render_json(&self) -> Result<String> {
        serde_json::to_string_pretty(self)
            .map_err(|error| CoreError::Other(format!("serializing report: {error}")))
    }

    pub fn render_html(&self) -> String {
        let mut output = String::from(
            "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">",
        );
        output.push_str(&format!("<title>{}</title>", escape_html(&self.title)));
        output.push_str(
            "<style>body{font-family:ui-sans-serif,system-ui,sans-serif;max-width:880px;\
             margin:2rem auto;padding:0 1rem;line-height:1.6;color:#111827;background:#fff}\
             h1{border-bottom:1px solid #e5e7eb;padding-bottom:.5rem}\
             table{border-collapse:collapse;width:100%;margin:1rem 0}\
             th,td{border:1px solid #e5e7eb;padding:.4rem .6rem;text-align:left;vertical-align:top}\
             th{background:#f9fafb}code{background:#f3f4f6;padding:.1rem .25rem;border-radius:4px}\
             ul{padding-left:1.2rem}</style></head><body>",
        );
        output.push_str(&format!("<h1>{}</h1>", escape_html(&self.title)));
        output.push_str(&format!(
            "<p>Generated at <code>{}</code></p>",
            escape_html(&self.generated_at)
        ));

        if !self.metadata.is_empty() {
            output.push_str("<table><tbody>");
            for item in &self.metadata {
                output.push_str(&format!(
                    "<tr><th>{}</th><td>{}</td></tr>",
                    escape_html(&item.label),
                    escape_html(&item.value)
                ));
            }
            output.push_str("</tbody></table>");
        }

        for section in &self.sections {
            output.push_str(&format!("<h2>{}</h2><ul>", escape_html(&section.title)));
            for line in &section.lines {
                output.push_str(&format!("<li>{}</li>", escape_html(line)));
            }
            output.push_str("</ul>");
        }

        output.push_str("</body></html>");
        output
    }
}

pub fn escape_html(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\'' => output.push_str("&#39;"),
            other => output.push(other),
        }
    }
    output
}

fn escape_markdown(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

impl Report {
    /// Native, dependency-free PDF writer for the structured report. The
    /// built-in Helvetica font is used, so non-ASCII characters are
    /// transliterated to ASCII rather than silently corrupted.
    pub fn render_pdf(&self) -> Result<Vec<u8>> {
        let mut lines = Vec::new();
        lines.push(self.title.clone());
        lines.push(format!("Generated at {}", self.generated_at));
        lines.push(String::new());
        for item in &self.metadata {
            lines.push(format!("{}: {}", item.label, item.value));
        }
        lines.push(String::new());
        for section in &self.sections {
            lines.push(section.title.clone());
            for line in &section.lines {
                lines.push(format!("- {line}"));
            }
            lines.push(String::new());
        }

        let wrapped: Vec<String> = lines
            .into_iter()
            .flat_map(|line| wrap_pdf_line(&line, 90))
            .collect();
        let per_page = 50usize;
        let pages: Vec<&[String]> = if wrapped.is_empty() {
            vec![&[][..]]
        } else {
            wrapped.chunks(per_page).collect()
        };

        let mut objects: Vec<Vec<u8>> = Vec::new();
        objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
        let kids = pages
            .iter()
            .enumerate()
            .map(|(index, _)| format!("{} 0 R", 4 + index * 2))
            .collect::<Vec<_>>()
            .join(" ");
        objects.push(
            format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids, pages.len()).into_bytes(),
        );
        objects.push(
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
                .to_vec(),
        );

        for page_lines in &pages {
            let page_id = 4 + objects.len().saturating_sub(3);
            let content_id = page_id + 1;
            objects.push(
                format!(
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R >> >> /Contents {content_id} 0 R >>"
                )
                .into_bytes(),
            );
            let mut stream = String::from("BT\n/F1 10 Tf\n50 792 Td\n14 TL\n");
            for line in *page_lines {
                stream.push('(');
                stream.push_str(&pdf_escape(line));
                stream.push_str(") Tj\nT*\n");
            }
            stream.push_str("ET\n");
            objects.push(
                format!(
                    "<< /Length {} >>\nstream\n{}endstream",
                    stream.len(),
                    stream
                )
                .into_bytes(),
            );
        }

        let mut output = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut offsets = Vec::with_capacity(objects.len());
        for (index, object) in objects.iter().enumerate() {
            offsets.push(output.len());
            output.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
            output.extend_from_slice(object);
            output.extend_from_slice(b"\nendobj\n");
        }

        let xref = output.len();
        output.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
        output.extend_from_slice(b"0000000000 65535 f \n");
        for offset in offsets {
            output.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        output.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                objects.len() + 1
            )
            .as_bytes(),
        );
        Ok(output)
    }
}

fn wrap_pdf_line(line: &str, width: usize) -> Vec<String> {
    if line.chars().count() <= width {
        return vec![line.to_string()];
    }
    let mut result = Vec::new();
    let mut current = String::new();
    for word in line.split_whitespace() {
        if !current.is_empty() && current.chars().count() + 1 + word.chars().count() > width {
            result.push(current);
            current = String::new();
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
    }
    if !current.is_empty() {
        result.push(current);
    }
    if result.is_empty() {
        result.push(String::new());
    }
    result
}

fn pdf_escape(line: &str) -> String {
    line.chars()
        .map(|character| match character {
            '\\' => "\\\\".to_string(),
            '(' => "\\(".to_string(),
            ')' => "\\)".to_string(),
            '\n' | '\r' | '\t' => " ".to_string(),
            '\u{e1}' | '\u{e0}' | '\u{e4}' | '\u{e2}' => "a".to_string(),
            '\u{e9}' | '\u{e8}' | '\u{eb}' | '\u{ea}' => "e".to_string(),
            '\u{ed}' | '\u{ec}' | '\u{ef}' | '\u{ee}' => "i".to_string(),
            '\u{f3}' | '\u{f2}' | '\u{f6}' | '\u{f4}' => "o".to_string(),
            '\u{fa}' | '\u{f9}' | '\u{fc}' | '\u{fb}' => "u".to_string(),
            '\u{f1}' => "n".to_string(),
            '\u{c1}' | '\u{c0}' | '\u{c4}' | '\u{c2}' => "A".to_string(),
            '\u{c9}' | '\u{c8}' | '\u{cb}' | '\u{ca}' => "E".to_string(),
            '\u{cd}' | '\u{cc}' | '\u{cf}' | '\u{ce}' => "I".to_string(),
            '\u{d3}' | '\u{d2}' | '\u{d6}' | '\u{d4}' => "O".to_string(),
            '\u{da}' | '\u{d9}' | '\u{dc}' | '\u{db}' => "U".to_string(),
            '\u{d1}' => "N".to_string(),
            other if other.is_ascii() => other.to_string(),
            _ => "?".to_string(),
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;

    fn report() -> Report {
        Report {
            title: "Migration report".into(),
            generated_at: "2026-12-04T00:00:00Z".into(),
            metadata: vec![KeyValue {
                label: "Project".into(),
                value: "acme/blog".into(),
            }],
            sections: vec![ReportSection {
                title: "Findings".into(),
                lines: vec!["Models: 3".into()],
            }],
        }
    }

    #[test]
    fn renders_markdown_with_metadata_and_sections() {
        let markdown = report().render("md").expect("markdown");
        assert!(markdown.starts_with("# Migration report"));
        assert!(markdown.contains("| Project | acme/blog |"));
        assert!(markdown.contains("- Models: 3"));
    }

    #[test]
    fn renders_escaped_html() {
        let mut report = report();
        report.sections[0]
            .lines
            .push("<script>alert(1)</script>".into());
        let html = report.render("html").expect("html");
        assert!(!html.contains("<script>alert(1)</script>"));
        assert!(html.contains("&lt;script&gt;"));
    }

    #[test]
    fn rejects_unknown_formats() {
        assert!(report().render("pdf-native").is_err());
    }

    #[test]
    fn renders_a_native_pdf_with_pages_and_xref() {
        let bytes = report().render_pdf().expect("pdf");
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.starts_with("%PDF-1.4"));
        assert!(text.contains("/Type /Catalog"));
        assert!(text.contains("/Type /Page"));
        assert!(text.contains("startxref"));
        assert!(text.trim_end().ends_with("%%EOF"));
    }

    #[test]
    fn pdf_escapes_parentheses_and_splits_long_reports() {
        let mut report = report();
        report.sections[0]
            .lines
            .push("value (with) \\ characters".into());
        report.sections[0]
            .lines
            .extend((0..120).map(|index| format!("line {index}")));
        let bytes = report.render_pdf().expect("pdf");
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("value \\(with\\) \\\\ characters"));
        assert!(text.matches("/Type /Page ").count() >= 2);
    }
}
