/// Converts `PostController`, `App\Models\Post` or `blog_posts` into
/// `post_controller`, `app_models_post` and `blog_posts`.
pub fn snake_case(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 4);
    let characters: Vec<char> = input.chars().collect();

    for (index, character) in characters.iter().copied().enumerate() {
        if character.is_ascii_alphanumeric() {
            if character.is_ascii_uppercase() && !out.is_empty() && !out.ends_with('_') {
                let previous = index
                    .checked_sub(1)
                    .and_then(|previous| characters.get(previous))
                    .copied();
                let next = characters.get(index + 1).copied();

                let after_lower_or_digit = previous
                    .map(|value| value.is_ascii_lowercase() || value.is_ascii_digit())
                    .unwrap_or(false);
                let acronym_end = previous
                    .map(|value| value.is_ascii_uppercase())
                    .unwrap_or(false)
                    && next
                        .map(|value| value.is_ascii_lowercase())
                        .unwrap_or(false);

                if after_lower_or_digit || acronym_end {
                    out.push('_');
                }
            }
            out.push(character.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }

    out.trim_matches('_').to_string()
}

/// `App\Http\Controllers\PostController` -> `post`.
pub fn handler_module(controller: &str) -> String {
    let short = controller
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(controller)
        .trim_end_matches("Controller");
    snake_case(short)
}

/// `Post` -> `Post`, used where the generated struct keeps the PHP class name.
pub fn struct_name(class: &str) -> String {
    class
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(class)
        .to_string()
}

/// `post` -> `Post`, used for generated struct names.
pub fn pascal_case(input: &str) -> String {
    let mut out = String::new();
    let mut uppercase_next = true;
    for character in input.chars() {
        if character.is_ascii_alphanumeric() {
            if uppercase_next {
                out.push(character.to_ascii_uppercase());
                uppercase_next = false;
            } else {
                out.push(character);
            }
        } else {
            uppercase_next = true;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snake_cases_class_names() {
        assert_eq!(snake_case("PostController"), "post_controller");
        assert_eq!(snake_case("App\\Models\\BlogPost"), "app_models_blog_post");
        assert_eq!(snake_case("blog_posts"), "blog_posts");
        assert_eq!(snake_case("APIKey"), "api_key");
    }

    #[test]
    fn derives_the_handler_module_from_a_controller() {
        assert_eq!(
            handler_module("App\\Http\\Controllers\\PostController"),
            "post"
        );
        assert_eq!(handler_module("CommentController"), "comment");
    }

    #[test]
    fn pascal_cases_snake_case() {
        assert_eq!(pascal_case("blog_post"), "BlogPost");
        assert_eq!(pascal_case("post"), "Post");
    }
}
