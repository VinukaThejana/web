use askama::Template;

#[derive(Debug, Template, Default)]
#[template(path = "status/429.html")]
pub struct Tmpl {
    wait_time: u64,
}
impl Tmpl {
    pub fn new(wait_time: u64) -> Self {
        Self { wait_time }
    }
}
