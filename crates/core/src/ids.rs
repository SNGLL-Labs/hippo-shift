/// Generates a sortable, collision-resistant identifier.
pub fn new_id() -> String {
    ulid::Ulid::generate().to_string()
}
