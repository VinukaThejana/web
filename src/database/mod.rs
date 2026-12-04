pub mod admin;
pub mod api_token;
pub mod experience;
pub mod post;
pub mod project;
pub mod short;

/// An `ILIKE` pattern matching text that contains `search` literally: the
/// pattern characters `%`, `_` and the escape `\` in it are escaped.
pub fn contains_pattern(search: &str) -> String {
    let mut pattern = String::with_capacity(search.len() + 2);
    pattern.push('%');
    for c in search.chars() {
        if matches!(c, '%' | '_' | '\\') {
            pattern.push('\\');
        }
        pattern.push(c);
    }
    pattern.push('%');
    pattern
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_patterns_match_literally() {
        assert_eq!(contains_pattern(""), "%%");
        assert_eq!(contains_pattern("Rust"), "%Rust%");
        assert_eq!(contains_pattern(r"50%_a\b"), r"%50\%\_a\\b%");
    }
}
