/// Generates a sortable, collision-resistant identifier.
pub fn new_id() -> String {
    ulid::Ulid::new().to_string()
}
