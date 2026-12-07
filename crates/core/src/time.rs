use time::{OffsetDateTime, format_description::well_known::Rfc3339};

/// RFC 3339 timestamp in UTC, the only timestamp format stored in SQLite.
pub fn now_iso() -> String {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".to_string())
}
