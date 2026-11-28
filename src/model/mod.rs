pub mod admin;
pub mod aws_object;
pub mod cdn;
pub mod contact;
pub mod experience;
pub mod llm;
pub mod metadata;
pub mod newsletter;
pub mod post;
pub mod project;
pub mod r2;
pub mod short;

/// Splits a comma-separated tag list, removing all whitespace from each tag.
pub(crate) fn split_tags(tags: &str) -> Vec<String> {
    tags.split(',')
        .map(|s| s.chars().filter(|c| !c.is_whitespace()).collect())
        .collect()
}
