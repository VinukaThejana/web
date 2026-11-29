use askama::Template;

#[derive(Debug, Template, Default)]
#[template(path = "status/500.html")]
pub struct Tmpl {}
