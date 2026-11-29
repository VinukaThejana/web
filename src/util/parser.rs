use ammonia::Builder;
use lol_html::{HtmlRewriter, Settings, element, html_content::ContentType, text};
use pulldown_cmark::{Options, Parser, html};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::LazyLock,
};

#[derive(Default)]
struct TableState {
    headers: Vec<String>,
    current_column_index: usize,
}

/// A rendered post body, plus which of the post page's optional scripts it needs.
#[derive(Debug)]
pub struct Rendered {
    pub html: String,
    /// Has a `pre code` block, which highlight.js highlights.
    pub has_code: bool,
    /// Has a `span.math` element, which KaTeX renders.
    pub has_math: bool,
}

/// Renders a post's markdown to HTML: markdown -> sanitized HTML -> our own
/// rewrites (external links open in a new tab, tables are wrapped in a
/// `div.table-scroll` and their cells get `data-label`, images after the
/// first load lazily, all decode asynchronously).
/// Fails only if the rewriter rejects the HTML.
pub fn cmark(input: &str) -> anyhow::Result<Rendered> {
    rewrite(&SANITIZER.clean(&markdown_to_html(input)).to_string())
}

/// Raw HTML in posts passes through pulldown-cmark untouched, so the output is
/// sanitized. On top of ammonia's defaults this keeps what the renderer and the
/// post page rely on: `class` (`language-*` code blocks for highlight.js,
/// `math` spans for KaTeX, footnotes, GFM alerts), `id` (footnote and heading
/// anchors), table alignment and task-list checkboxes. Our own `rel`/`target`
/// are added afterwards by [`rewrite`].
static SANITIZER: LazyLock<Builder<'static>> = LazyLock::new(|| {
    let mut builder = Builder::default();
    builder
        .link_rel(None)
        .add_generic_attributes(["class", "id"])
        .add_tags(["input"])
        .add_tag_attributes("input", ["type", "checked", "disabled"])
        .add_tag_attributes("th", ["style"])
        .add_tag_attributes("td", ["style"])
        .attribute_filter(|element, attribute, value| match (element, attribute) {
            ("th" | "td", "style") => is_text_align(value).then_some(value.into()),
            ("input", "type") => (value == "checkbox").then_some(value.into()),
            _ => Some(value.into()),
        });
    builder
});

/// The only inline style pulldown-cmark emits: table column alignment.
fn is_text_align(style: &str) -> bool {
    matches!(
        style,
        "text-align: left" | "text-align: center" | "text-align: right"
    )
}

fn markdown_to_html(input: &str) -> String {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_MATH);
    options.insert(Options::ENABLE_FOOTNOTES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_SMART_PUNCTUATION);
    options.insert(Options::ENABLE_GFM);
    options.insert(Options::ENABLE_WIKILINKS);

    let parser = Parser::new_ext(input, options);
    let mut html_output = String::new();
    html::push_html(&mut html_output, parser);
    html_output
}

fn rewrite(html: &str) -> anyhow::Result<Rendered> {
    let state = Rc::new(RefCell::new(TableState::default()));
    let has_code = Cell::new(false);
    let has_math = Cell::new(false);
    let images = Cell::new(0_usize);
    let mut output = Vec::new();

    let mut rewriter = HtmlRewriter::new(
        Settings {
            element_content_handlers: vec![
                // Open links in a new tab if they are external links
                element!("a[href]", |el| {
                    let href = match el.get_attribute("href") {
                        Some(href) => href,
                        None => return Ok(()),
                    };
                    if href.starts_with("http://")
                        || href.starts_with("https://")
                        || href.starts_with("//")
                    {
                        el.set_attribute("target", "_blank")?;
                        el.set_attribute("rel", "noopener noreferrer")?;
                    }
                    Ok(())
                }),
                element!("pre code", |_| {
                    has_code.set(true);
                    Ok(())
                }),
                element!("span.math", |_| {
                    has_math.set(true);
                    Ok(())
                }),
                // The first image is likely above the fold, so only later ones
                // are lazy-loaded.
                element!("img", |el| {
                    if images.get() > 0 {
                        el.set_attribute("loading", "lazy")?;
                    }
                    el.set_attribute("decoding", "async")?;
                    images.set(images.get() + 1);
                    Ok(())
                }),
                // Wrap each table in a scroll container (post.min.css scrolls
                // it on narrow screens), and reset the header state.
                element!("table", |el| {
                    el.before(r#"<div class="table-scroll">"#, ContentType::Html);
                    el.after("</div>", ContentType::Html);
                    let mut state = state.borrow_mut();
                    state.headers.clear();
                    state.current_column_index = 0;
                    Ok(())
                }),
                // Capture the text content of each header cell `<th>`.
                // We must handle cases where text comes in multiple chunks.
                element!("thead > tr > th", |_| {
                    state.borrow_mut().headers.push(String::new());
                    Ok(())
                }),
                text!("thead > tr > th", |chunk| {
                    if let Some(last_header) = state.borrow_mut().headers.last_mut() {
                        last_header.push_str(chunk.as_str());
                    }
                    Ok(())
                }),
                element!("tbody > tr", |_| {
                    state.borrow_mut().current_column_index = 0;
                    Ok(())
                }),
                element!("tbody > tr > td", |el| {
                    let mut state = state.borrow_mut();
                    let header_txt = state
                        .headers
                        .get(state.current_column_index)
                        .cloned()
                        .unwrap_or_default();
                    el.set_attribute("data-label", &header_txt)?;
                    state.current_column_index += 1;
                    Ok(())
                }),
            ],
            ..Settings::default()
        },
        |c: &[u8]| output.extend_from_slice(c),
    );

    rewriter.write(html.as_bytes())?;
    rewriter.end()?;

    Ok(Rendered {
        html: String::from_utf8(output)?,
        has_code: has_code.get(),
        has_math: has_math.get(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use scraper::Html;

    /// Markdown using every construct the post page styles or scripts rely on.
    const POST: &str = r#"# Title

Intro with **bold**, *em*, ~~struck~~, `code`, a [local link](/blog/1), an
[external link](https://example.com "Example") and a footnote.[^1]

![diagram](https://res.cloudinary.com/demo/image/upload/sample.png "Diagram")

## Section

```rust
fn main() {}
```

| Left | Center | Right |
| :--- | :----: | ----: |
| a    | b      | c     |

- [x] done
- [ ] todo

> [!NOTE]
> An alert.

Inline math $a^2 + b^2$ and display math:

$$
E = mc^2
$$

<details><summary>More</summary>

Hidden *text*.

</details>

H<sub>2</sub>O, <kbd>Ctrl</kbd>, line<br>break.

[^1]: The footnote.
"#;

    fn normalized(html: &str) -> String {
        Html::parse_fragment(html).html()
    }

    #[test]
    fn sanitizing_keeps_normal_posts_unchanged() {
        let unsanitized = rewrite(&markdown_to_html(POST)).unwrap().html;
        assert_eq!(
            normalized(&cmark(POST).unwrap().html),
            normalized(&unsanitized)
        );
    }

    #[test]
    fn sanitizing_removes_scripts_and_handlers() {
        let html = cmark(concat!(
            "<script>alert(1)</script>\n\n",
            "<img src=\"x\" onerror=\"alert(1)\">\n\n",
            "[click](javascript:alert(1))\n\n",
            "<iframe src=\"https://evil.example\"></iframe>\n\n",
            "<input type=\"text\" value=\"x\">\n\n",
            "<table><tr><td style=\"background: url(https://evil.example)\">x</td></tr></table>",
        ))
        .unwrap()
        .html;
        for needle in [
            "<script",
            "onerror",
            "javascript:",
            "<iframe",
            "type=\"text\"",
            "evil",
        ] {
            assert!(!html.contains(needle), "{needle} survived: {html}");
        }
    }

    #[test]
    fn reports_code_and_math() {
        let post = cmark(POST).unwrap();
        assert!(post.has_code && post.has_math);

        let plain = cmark("Text with `inline code` and a $ sign.").unwrap();
        assert!(!plain.has_code && !plain.has_math, "{plain:?}");
    }

    #[test]
    fn wraps_tables_in_a_scroll_container() {
        let html = cmark("| a | b |\n|---|---|\n| 1 | 2 |").unwrap().html;
        assert!(
            html.starts_with(r#"<div class="table-scroll"><table>"#)
                && html.trim_end().ends_with("</table></div>"),
            "{html}"
        );
    }

    #[test]
    fn lazy_loads_images_after_the_first() {
        let html = cmark("![a](/a.png)\n\n![b](/b.png)").unwrap().html;
        let first = &html[html.find("<img").unwrap()..html.rfind("<img").unwrap()];
        let second = &html[html.rfind("<img").unwrap()..];
        assert!(first.contains(r#"decoding="async""#) && !first.contains("loading="));
        assert!(second.contains(r#"loading="lazy""#) && second.contains(r#"decoding="async""#));
    }
}
