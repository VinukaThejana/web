//! Requests through the real router, with a fresh, migrated database per test
//! and the Redis at `REDIS_URL`. Ignored by default; see `tests/test.env`.

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, Response, StatusCode, header},
};
use portfolio::{
    admin::{invite, session, token},
    app::router,
    cache,
    config::{ENV, state::AppState},
    database::{
        self,
        api_token::{self, NewToken},
        post,
    },
    model::{
        admin::{Role, Section},
        post::PostModel,
    },
    util::parser::cmark,
};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

/// Held by the tests that depend on, or bump, the cache generation. It is one
/// Redis key shared by every test, which run in parallel.
static CACHE_GENERATION: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// App state backed by the test's database; Redis comes from `REDIS_URL`.
fn state(db: PgPool) -> AppState {
    // Building the HTTP clients needs a rustls crypto provider, as in `main`.
    let _ = rustls::crypto::ring::default_provider().install_default();
    AppState::new().with_db(db)
}

/// `GET path`, returning the status and the body as text.
async fn get(app: &Router, path: &str) -> (StatusCode, String) {
    let request = Request::get(path)
        // The rate limiter keys requests by client IP.
        .header("cf-connecting-ip", "192.0.2.1")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

async fn add_post(db: &PgPool, slug: &str, content: &str) {
    let post = PostModel {
        id: 0,
        title: format!("title {slug}"),
        seo_title: format!("seo title {slug}"),
        slug: slug.to_string(),
        summary: "summary".to_string(),
        photo_url: String::new(),
        tags: "rust".to_string(),
        content: content.to_string(),
        date: 1,
    };
    post::add(db, &post, true).await.unwrap();
}

/// `GET path`, which must succeed, returning the body and `Server-Timing`.
async fn get_timed(app: &Router, path: &str) -> (String, String) {
    let response = send(app, Request::get(path)).await;
    assert_eq!(response.status(), StatusCode::OK);
    let timing = header_of(&response, "server-timing").to_string();
    (body_text(response).await, timing)
}

/// A post page is served from Redis (one script call, no Postgres time) until
/// a content write invalidates it; `Server-Timing` reports each outcome.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres and Redis: see tests/test.env"]
async fn post_page_is_cached_until_invalidated(db: PgPool) {
    let _generation = CACHE_GENERATION.lock().await;
    let state = state(db.clone());
    let app = router(state.clone());
    // Start from a fresh generation: Redis outlives the per-test database.
    cache::invalidate(&state).await;

    add_post(&db, "cached-post", "first-version").await;
    let (body, timing) = get_timed(&app, "/posts/cached-post").await;
    assert!(body.contains("first-version"));
    assert!(timing.contains("cache;desc=miss"), "{timing}");
    assert!(timing.contains("db;dur="), "{timing}");

    let mut edited = post::get_published(&db, "cached-post").await.unwrap().post;
    edited.content = "second-version".to_string();
    post::update(&db, &edited, None).await.unwrap();

    let (body, timing) = get_timed(&app, "/posts/cached-post").await;
    assert!(body.contains("first-version"), "expected the cached page");
    assert!(timing.contains("cache;desc=hit"), "{timing}");
    assert!(!timing.contains("db;dur="), "{timing}");

    cache::invalidate(&state).await;
    let (body, timing) = get_timed(&app, "/posts/cached-post").await;
    assert!(body.contains("second-version"), "expected the edited page");
    assert!(timing.contains("cache;desc=miss"), "{timing}");
}

/// With Redis unreachable, public pages still render from Postgres.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres: see tests/test.env"]
async fn public_pages_work_while_redis_is_down(db: PgPool) {
    let closed_port = redis::Client::open("redis://127.0.0.1:1").unwrap();
    let app = router(state(db.clone()).with_redis(closed_port));
    add_post(&db, "no-redis", "served-from-postgres").await;

    let (status, body) = get(&app, "/").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("/posts/no-redis"));

    let (status, body) = get(&app, "/posts/no-redis").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("served-from-postgres"));
}

/// Sends `request` (from a test client IP), returning the response.
async fn send(app: &Router, request: axum::http::request::Builder) -> Response<Body> {
    let request = request
        .header("cf-connecting-ip", "192.0.2.1")
        .body(Body::empty())
        .unwrap();
    app.clone().oneshot(request).await.unwrap()
}

fn header_of<'a>(response: &'a Response<Body>, name: &str) -> &'a str {
    response.headers()[name].to_str().unwrap()
}

/// Creates an admin user with `role` and a session for them, without a
/// passkey ceremony. Returns the user's id and the `Cookie` header value.
async fn signed_in(state: &AppState, db: &PgPool, role: &str) -> (Uuid, String) {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO admin_user (id, display_name, role) VALUES ($1, 'Tester', $2)")
        .bind(id)
        .bind(role)
        .execute(db)
        .await
        .unwrap();
    let user = database::admin::get_user(db, id).await.unwrap().unwrap();
    let set_cookie = session::start(state, &user).await.unwrap();
    let cookie = set_cookie.to_str().unwrap().split(';').next().unwrap();
    (id, cookie.to_owned())
}

/// Without a session, page loads are sent to the login page (keeping where
/// they were going) and htmx or form requests get 401 with `HX-Redirect`.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres and Redis: see tests/test.env"]
async fn signed_out_admin_requests_are_sent_to_login(db: PgPool) {
    let app = router(state(db));

    let response = send(&app, Request::get("/admin/users?tab=1")).await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        header_of(&response, "location"),
        "/admin/login?next=%2Fadmin%2Fusers%3Ftab%3D1"
    );

    let htmx = Request::get("/admin").header("hx-request", "true");
    let response = send(&app, htmx).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(header_of(&response, "hx-redirect"), "/admin/login");

    let form = Request::post("/admin/logout").header("sec-fetch-site", "same-origin");
    let response = send(&app, form).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    let stale = Request::get("/admin").header(header::COOKIE, format!("{}=x", session::COOKIE));
    assert_eq!(send(&app, stale).await.status(), StatusCode::SEE_OTHER);

    let (status, _) = get(&app, "/admin/login").await;
    assert_eq!(status, StatusCode::OK);
}

/// Editors reach the shared pages but not the owner-only ones, and a
/// disabled user's session stops working on their next request.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres and Redis: see tests/test.env"]
async fn admin_access_follows_role_and_disabling(db: PgPool) {
    let state = state(db.clone());
    let app = router(state.clone());
    let (editor, cookie) = signed_in(&state, &db, "editor").await;
    let as_editor = |request: axum::http::request::Builder| request.header(header::COOKIE, &cookie);

    assert_eq!(
        send(&app, as_editor(Request::get("/admin"))).await.status(),
        StatusCode::OK
    );
    let users = send(&app, as_editor(Request::get("/admin/users"))).await;
    assert_eq!(users.status(), StatusCode::FORBIDDEN);
    let purge =
        as_editor(Request::post("/admin/cache/purge")).header("sec-fetch-site", "same-origin");
    assert_eq!(send(&app, purge).await.status(), StatusCode::FORBIDDEN);

    let (_, owner) = signed_in(&state, &db, "owner").await;
    let users = Request::get("/admin/users").header(header::COOKIE, &owner);
    assert_eq!(send(&app, users).await.status(), StatusCode::OK);

    database::admin::set_disabled(&db, editor, true)
        .await
        .unwrap();
    let response = send(&app, as_editor(Request::get("/admin"))).await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert!(header_of(&response, "location").starts_with("/admin/login"));
}

/// State-changing admin requests must be same-origin, even with a valid session.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres and Redis: see tests/test.env"]
async fn cross_site_admin_posts_are_refused(db: PgPool) {
    let state = state(db.clone());
    let app = router(state.clone());
    let (_, cookie) = signed_in(&state, &db, "owner").await;
    let logout = || Request::post("/admin/logout").header(header::COOKIE, &cookie);

    for (name, value) in [
        ("sec-fetch-site", "cross-site"),
        ("sec-fetch-site", "same-site"),
        ("origin", "https://evil.example"),
    ] {
        let response = send(&app, logout().header(name, value)).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{name}: {value}");
    }
    let login = Request::post("/admin/login/start").header("sec-fetch-site", "cross-site");
    assert_eq!(send(&app, login).await.status(), StatusCode::FORBIDDEN);

    // `DOMAIN=localhost` in tests/test.env, so the origin is `https://localhost`.
    let response = send(&app, logout().header("origin", "https://localhost")).await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(header_of(&response, "location"), "/admin/login");
    assert!(header_of(&response, "set-cookie").contains("Max-Age=0"));
}

/// An invite opens its page until an owner revokes it.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres and Redis: see tests/test.env"]
async fn revoked_invites_stop_working(db: PgPool) {
    let state = state(db.clone());
    let app = router(state.clone());
    let (_, owner) = signed_in(&state, &db, "owner").await;
    let token = invite::create(&state, Role::Editor).await.unwrap();
    let page = format!("/admin/invite/{token}");

    let (status, body) = get(&app, &page).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("editor"));

    let revoke = Request::post(format!("/admin/users/invites/{token}/revoke"))
        .header(header::COOKIE, &owner)
        .header("sec-fetch-site", "same-origin");
    assert_eq!(send(&app, revoke).await.status(), StatusCode::SEE_OTHER);
    assert_eq!(get(&app, &page).await.0, StatusCode::NOT_FOUND);
}

/// A same-origin `POST path` from `cookie`'s user with `body` of `content_type`.
fn post_as(path: &str, cookie: &str, content_type: &str, body: String) -> Request<Body> {
    Request::post(path)
        .header("cf-connecting-ip", "192.0.2.1")
        .header("sec-fetch-site", "same-origin")
        .header(header::COOKIE, cookie)
        .header(header::CONTENT_TYPE, content_type)
        .body(Body::from(body))
        .unwrap()
}

/// A form `POST` from `cookie`'s user with the url-encoded `fields`.
fn form_as(path: &str, cookie: &str, fields: &[(&str, &str)]) -> Request<Body> {
    let body = fields
        .iter()
        .map(|(k, v)| format!("{k}={}", urlencoding::encode(v)))
        .collect::<Vec<_>>()
        .join("&");
    post_as(path, cookie, "application/x-www-form-urlencoded", body)
}

async fn body_text(response: Response<Body>) -> String {
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    String::from_utf8(body.to_vec()).unwrap()
}

/// Editors use posts and assets; links, projects, experience and deleting
/// assets are the owner's.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres and Redis: see tests/test.env"]
async fn editors_reach_posts_and_assets_but_not_owner_pages(db: PgPool) {
    let state = state(db.clone());
    let app = router(state.clone());
    let (_, editor) = signed_in(&state, &db, "editor").await;
    let (_, owner) = signed_in(&state, &db, "owner").await;
    let get_as = |path: &str, cookie: &str| Request::get(path).header(header::COOKIE, cookie);

    // The test bucket is unreachable: the assets page still renders, saying so.
    for path in ["/admin/posts", "/admin/posts/new", "/admin/assets"] {
        let response = send(&app, get_as(path, &editor)).await;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
    }
    for path in [
        "/admin/links",
        "/admin/links/docs",
        "/admin/assets/delete?key=a.png",
        "/admin/projects",
        "/admin/projects/new",
        "/admin/experience",
        "/admin/experience/new",
    ] {
        let response = send(&app, get_as(path, &editor)).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{path}");
    }
    let refused = [
        form_as("/admin/assets/delete", &editor, &[("key", "a.png")]),
        form_as("/admin/links", &editor, &[("key", "docs")]),
        form_as("/admin/projects", &editor, &[("title", "x")]),
        form_as("/admin/experience/1/delete", &editor, &[]),
    ];
    for request in refused {
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    for path in ["/admin/links", "/admin/projects", "/admin/experience/new"] {
        let response = send(&app, get_as(path, &owner)).await;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
    }
}

/// A changed link target is what the very next visit is redirected to.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres and Redis: see tests/test.env"]
async fn link_target_edits_apply_at_once(db: PgPool) {
    let state = state(db.clone());
    let app = router(state.clone());
    let (_, owner) = signed_in(&state, &db, "owner").await;
    let call = |request| app.clone().oneshot(request);

    let fields = [
        ("key", "docs"),
        ("long_url", "https://example.com/old"),
        ("description", "Docs"),
    ];
    let created = call(form_as("/admin/links", &owner, &fields))
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::SEE_OTHER);
    let taken = call(form_as("/admin/links", &owner, &fields))
        .await
        .unwrap();
    assert_eq!(taken.status(), StatusCode::CONFLICT);
    assert!(body_text(taken).await.contains("key is already in use"));

    let visit = send(&app, Request::get("/docs")).await;
    assert_eq!(visit.status(), StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(header_of(&visit, "location"), "https://example.com/old");

    let bad = call(form_as(
        "/admin/links/docs",
        &owner,
        &[("long_url", "not a url")],
    ));
    assert_eq!(
        bad.await.unwrap().status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let new_target = [("long_url", "https://example.com/new")];
    let saved = call(form_as("/admin/links/docs", &owner, &new_target))
        .await
        .unwrap();
    assert_eq!(
        header_of(&saved, "location"),
        "/admin/links/docs?saved=true"
    );

    let visit = send(&app, Request::get("/docs")).await;
    assert_eq!(header_of(&visit, "location"), "https://example.com/new");
    assert_eq!(header_of(&visit, "cache-control"), "no-store");
}

/// The editor's preview is the public renderer's output, sanitizer included.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres and Redis: see tests/test.env"]
async fn post_preview_matches_the_public_renderer(db: PgPool) {
    let state = state(db.clone());
    let app = router(state.clone());
    let (_, editor) = signed_in(&state, &db, "editor").await;

    let content = "# Hello\n\n<script>alert(1)</script>\n\n<img src=x onerror=alert(1)>\n\n[x](javascript:alert(1))";
    let request = form_as("/admin/posts/preview", &editor, &[("content", content)]);
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let html = body_text(response).await;
    assert_eq!(html, cmark(content).unwrap().html);
    assert!(html.contains("<h1>Hello</h1>"), "{html}");
    for needle in ["<script", "onerror", "javascript:"] {
        assert!(!html.contains(needle), "{needle} survived: {html}");
    }
}

/// A draft is only visible through the admin preview (never indexed or
/// stored) until it is published, which also refreshes the cached pages.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres and Redis: see tests/test.env"]
async fn drafts_stay_private_until_published(db: PgPool) {
    let _generation = CACHE_GENERATION.lock().await;
    let state = state(db.clone());
    let app = router(state.clone());
    cache::invalidate(&state).await;
    let (_, editor) = signed_in(&state, &db, "editor").await;

    let summary = "A summary that is long enough to pass the fifty character rule.";
    let mut fields = vec![
        ("title", "Draft post"),
        ("seo_title", "Draft post, in full"),
        ("slug", "Draft-Post"),
        ("summary", summary),
        ("photo_url", ""),
        ("tags", "rust"),
        ("content", "secret-draft-body"),
        ("date", "2026-01-02T03:04"),
        ("action", "draft"),
    ];
    let created = app
        .clone()
        .oneshot(form_as("/admin/posts", &editor, &fields))
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::SEE_OTHER);
    let location = header_of(&created, "location").to_owned();
    let id = location
        .strip_prefix("/admin/posts/")
        .and_then(|rest| rest.strip_suffix("?saved=draft"))
        .expect("redirect to the editor");

    // Cached before the draft is published: publishing must refresh it.
    let (_, home) = get(&app, "/").await;
    assert!(!home.contains("/posts/draft-post"));
    assert_eq!(
        get(&app, "/posts/draft-post").await.0,
        StatusCode::NOT_FOUND
    );
    let (_, sitemap) = get(&app, "/sitemap.xml").await;
    assert!(!sitemap.contains("draft-post"));

    let cookie = |r: axum::http::request::Builder| r.header(header::COOKIE, &editor);
    let preview = send(
        &app,
        cookie(Request::get(format!("/admin/posts/{id}/preview"))),
    )
    .await;
    assert_eq!(preview.status(), StatusCode::OK);
    assert_eq!(header_of(&preview, "x-robots-tag"), "noindex, nofollow");
    assert_eq!(header_of(&preview, "cache-control"), "no-store");
    let page = body_text(preview).await;
    assert!(page.contains("secret-draft-body"));
    assert!(page.contains(r#"<meta name="robots" content="noindex, nofollow">"#));

    *fields.last_mut().unwrap() = ("action", "publish");
    let published = app
        .clone()
        .oneshot(form_as(&format!("/admin/posts/{id}"), &editor, &fields))
        .await
        .unwrap();
    assert_eq!(published.status(), StatusCode::SEE_OTHER);
    let (status, page) = get(&app, "/posts/draft-post").await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains(r#"<meta name="robots" content="index, follow">"#));
    assert!(get(&app, "/").await.1.contains("/posts/draft-post"));
}

/// The uploader gets a presigned PUT URL that signs the overwrite guard, type
/// and size (presigning is local: nothing reaches the bucket).
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres and Redis: see tests/test.env"]
async fn presign_signs_the_overwrite_guard_type_and_size(db: PgPool) {
    let state = state(db.clone());
    let app = router(state.clone());
    let (_, editor) = signed_in(&state, &db, "editor").await;
    let presign = |body: serde_json::Value| {
        let request = post_as(
            "/admin/assets/presign",
            &editor,
            "application/json",
            body.to_string(),
        );
        app.clone().oneshot(request)
    };

    let body = serde_json::json!({
        "path": "posts/cover.png",
        "content_type": "image/png",
        "content_length": 1234,
    });
    let response = presign(body).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let json: serde_json::Value = serde_json::from_str(&body_text(response).await).unwrap();
    assert_eq!(
        json["public_url"],
        "https://blob.vinuka.dev/posts/cover.png"
    );
    let url = json["url"].as_str().unwrap();
    assert!(url.contains("/posts/cover.png?"), "{url}");
    assert!(
        url.contains("X-Amz-SignedHeaders=content-length%3Bcontent-type%3Bhost%3Bif-none-match"),
        "{url}"
    );

    let bad_path = presign(serde_json::json!({ "path": "../secret" }))
        .await
        .unwrap();
    assert_eq!(bad_path.status(), StatusCode::UNPROCESSABLE_ENTITY);
    // Cloudinary is not configured in tests/test.env.
    let cdn = presign(serde_json::json!({ "path": "a.png", "cdn": true }))
        .await
        .unwrap();
    assert_eq!(cdn.status(), StatusCode::SERVICE_UNAVAILABLE);
}

/// Project and experience writes in `/admin` show on the about page at once:
/// each write invalidates the cached lists.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres and Redis: see tests/test.env"]
async fn about_page_follows_project_and_experience_edits(db: PgPool) {
    let _generation = CACHE_GENERATION.lock().await;
    let state = state(db.clone());
    let app = router(state.clone());
    cache::invalidate(&state).await;
    let (_, owner) = signed_in(&state, &db, "owner").await;
    let submit =
        |path: &str, fields: &[(&str, &str)]| app.clone().oneshot(form_as(path, &owner, fields));

    // Cached before the first write.
    assert!(!get(&app, "/about").await.1.contains("First project"));

    let mut project = vec![
        ("title", "First project"),
        ("url", "https://example.com/first"),
        ("date", "2025"),
        ("tags", "Rust, Axum"),
        ("description", "Built <em>it</em>"),
    ];
    let created = submit("/admin/projects", &project).await.unwrap();
    assert_eq!(created.status(), StatusCode::SEE_OTHER);
    let editor = header_of(&created, "location").to_owned();
    let id = editor
        .strip_prefix("/admin/projects/")
        .and_then(|rest| rest.strip_suffix("?saved=true"))
        .expect("redirect to the editor");
    let (_, about) = get(&app, "/about").await;
    assert!(about.contains("First project") && about.contains("Built <em>it</em>"));

    project[0] = ("title", "Renamed project");
    let saved = submit(&format!("/admin/projects/{id}"), &project)
        .await
        .unwrap();
    assert_eq!(saved.status(), StatusCode::SEE_OTHER);
    let (_, about) = get(&app, "/about").await;
    assert!(about.contains("Renamed project") && !about.contains("First project"));

    // An invalid link is explained on the form and saves nothing.
    project[1] = ("url", "not a url");
    let refused = submit(&format!("/admin/projects/{id}"), &project)
        .await
        .unwrap();
    assert_eq!(refused.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body_text(refused).await.contains("url must be a valid URL"));

    let entry = [
        ("title", "Staff Engineer"),
        ("company", "Example Corp"),
        ("date", "2024 - Present"),
        ("tags", "Distributed Systems"),
        ("description", "Kept things running"),
    ];
    let created = submit("/admin/experience", &entry).await.unwrap();
    assert_eq!(created.status(), StatusCode::SEE_OTHER);
    let (_, about) = get(&app, "/about").await;
    assert!(about.contains("Staff Engineer") && about.contains("Distributed Systems"));

    let deleted = submit(&format!("/admin/projects/{id}/delete"), &[])
        .await
        .unwrap();
    assert_eq!(deleted.status(), StatusCode::SEE_OTHER);
    assert!(!get(&app, "/about").await.1.contains("Renamed project"));
}

/// The old admin pages permanently redirect to `/admin`. The old post editor
/// URL goes to a search, so it never reveals whether a slug exists.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres and Redis: see tests/test.env"]
async fn retired_admin_pages_redirect_to_admin(db: PgPool) {
    let app = router(state(db));
    for (from, to) in [
        ("/posts/add", "/admin/posts/new"),
        ("/posts/del", "/admin/posts"),
        ("/posts/My-Draft/edit", "/admin/posts?q=My-Draft"),
        ("/upload", "/admin/assets"),
        ("/upload/storage", "/admin/assets"),
        ("/upload/cdn", "/admin/assets"),
        ("/upload/list", "/admin/assets"),
        ("/upload/delete", "/admin/assets"),
        ("/short", "/admin/links"),
        ("/short/add", "/admin/links"),
        ("/short/del", "/admin/links"),
        ("/short/list", "/admin/links"),
    ] {
        let response = send(&app, Request::get(from)).await;
        assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT, "{from}");
        assert_eq!(header_of(&response, "location"), to, "{from}");
    }
}

/// The old admin forms' htmx endpoints are gone; the public fragments stay.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres and Redis: see tests/test.env"]
async fn retired_admin_form_endpoints_are_gone(db: PgPool) {
    let app = router(state(db));
    for path in [
        "/api/components/posts/add",
        "/api/components/posts/edit",
        "/api/components/posts/del",
        "/api/components/short/add",
        "/api/components/short/del",
        "/api/components/short/verify",
        "/api/components/upload/del",
    ] {
        let status = send(&app, Request::post(path)).await.status();
        assert!(
            matches!(
                status,
                StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED
            ),
            "{path}: {status}"
        );
    }
    let load_more = send(
        &app,
        Request::post("/api/components/posts/home/load-more")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded"),
    )
    .await;
    assert_ne!(load_more.status(), StatusCode::NOT_FOUND);
}

/// A JSON `POST` to the token API, with the API token when `token` is set.
fn api_request(path: &str, token: bool, body: serde_json::Value) -> Request<Body> {
    let mut request = Request::post(path)
        .header("cf-connecting-ip", "192.0.2.1")
        .header(header::CONTENT_TYPE, "application/json");
    if token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {}", &*ENV.api_token));
    }
    request.body(Body::from(body.to_string())).unwrap()
}

/// The script API needs the bearer token, nothing else; the `password` and
/// `cf-turnstile-response` fields older scripts send are accepted and ignored.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres and Redis: see tests/test.env"]
async fn api_needs_only_the_bearer_token(db: PgPool) {
    let app = router(state(db));
    let call = |path: &str, token: bool, body: serde_json::Value| {
        app.clone().oneshot(api_request(path, token, body))
    };
    let legacy = |mut body: serde_json::Value| {
        body["password"] = "anything".into();
        body["cf-turnstile-response"] = "anything".into();
        body
    };
    let short = serde_json::json!({
        "long_url": "https://example.com/docs",
        "key": "docs",
        "description": "Docs",
    });
    let upload = serde_json::json!({ "path": "posts/cover.png" });
    let cdn = serde_json::json!({ "path": "a.png", "url": "https://example.com/a.png" });
    let social = serde_json::json!({ "url": "https://www.youtube.com/watch?v=x" });

    for (path, body) in [
        ("/api/short/add", &short),
        ("/api/upload/storage", &upload),
        ("/api/upload/cdn", &cdn),
        ("/api/metadata/social", &social),
    ] {
        let response = call(path, false, legacy(body.clone())).await.unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{path}");
    }
    let wrong_token = Request::post("/api/short/add")
        .header("cf-connecting-ip", "192.0.2.1")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::AUTHORIZATION, "Bearer wrong")
        .body(Body::from(short.to_string()))
        .unwrap();
    let response = app.clone().oneshot(wrong_token).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    let response = call("/api/short/add", true, legacy(short)).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let json: serde_json::Value = serde_json::from_str(&body_text(response).await).unwrap();
    assert_eq!(json["status"], "success");

    for body in [legacy(upload.clone()), upload] {
        let response = call("/api/upload/storage", true, body).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let json: serde_json::Value = serde_json::from_str(&body_text(response).await).unwrap();
        assert!(json["url"].as_str().unwrap().contains("/posts/cover.png?"));
    }

    // Cloudinary and Gemini are not configured in tests/test.env.
    let response = call("/api/upload/cdn", true, legacy(cdn)).await.unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    let response = call("/api/metadata/social", true, social).await.unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
}

/// `GET /api/me` with `Authorization: authorization`, if given.
async fn me(app: &Router, authorization: Option<&str>) -> (StatusCode, serde_json::Value) {
    let mut request = Request::get("/api/me");
    if let Some(value) = authorization {
        request = request.header(header::AUTHORIZATION, value);
    }
    let response = send(app, request).await;
    let status = response.status();
    (status, json_of(response).await)
}

/// API tokens are shown once, act as their user within both the role and the
/// token's scopes, and stop working when their user is disabled, when they
/// expire and when they are revoked.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres and Redis: see tests/test.env"]
async fn api_tokens_act_as_their_user_within_their_scopes(db: PgPool) {
    let state = state(db.clone());
    let app = router(state.clone());
    let (owner_id, owner) = signed_in(&state, &db, "owner").await;
    let (_, editor) = signed_in(&state, &db, "editor").await;
    let create = |cookie: &str, fields: &[(&str, &str)]| {
        app.clone()
            .oneshot(form_as("/admin/account/tokens", cookie, fields))
    };

    // No section, a section no token may have, a section the role lacks.
    for (cookie, fields) in [
        (&owner, &[("lifetime", "30d")][..]),
        (&owner, &[("scopes", "users"), ("lifetime", "30d")]),
        (&editor, &[("scopes", "links"), ("lifetime", "30d")]),
    ] {
        let response = create(cookie, fields).await.unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{fields:?}");
    }

    let fields = [
        ("label", "laptop cli"),
        ("scopes", "links"),
        ("scopes", "posts"),
        ("lifetime", "never"),
    ];
    let response = create(&owner, &fields).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let page = body_text(response).await;
    let token = regex::Regex::new(r"vkt_[A-Za-z0-9_-]{43}")
        .unwrap()
        .find(&page)
        .expect("the new token is shown")
        .as_str()
        .to_owned();
    let bearer = format!("Bearer {token}");

    let account = send(
        &app,
        Request::get("/admin/account").header(header::COOKIE, &owner),
    )
    .await;
    let page = body_text(account).await;
    assert!(page.contains("laptop cli") && !page.contains(&token));

    let (status, json) = me(&app, Some(&bearer)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["role"], "owner");
    assert_eq!(json["sections"], serde_json::json!(["posts", "links"]));

    let set_role = |role: &'static str| {
        sqlx::query("UPDATE admin_user SET role = $2 WHERE id = $1")
            .bind(owner_id)
            .bind(role)
            .execute(&db)
    };
    // A demoted user's token keeps only what the new role allows.
    set_role("editor").await.unwrap();
    let (_, json) = me(&app, Some(&bearer)).await;
    assert_eq!(json["role"], "editor");
    assert_eq!(json["sections"], serde_json::json!(["posts"]));
    set_role("owner").await.unwrap();

    let unknown = format!("Bearer {}", portfolio::admin::token::generate().token);
    for refused in [None, Some("Bearer wrong"), Some(&unknown), Some(&token)] {
        let (status, _) = me(&app, refused).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{refused:?}");
    }

    database::admin::set_disabled(&db, owner_id, true)
        .await
        .unwrap();
    assert_eq!(me(&app, Some(&bearer)).await.0, StatusCode::UNAUTHORIZED);
    database::admin::set_disabled(&db, owner_id, false)
        .await
        .unwrap();

    let set_expiry = |sql: &'static str| sqlx::query(sql).execute(&db);
    set_expiry("UPDATE api_token SET expires_at = now() - interval '1 second'")
        .await
        .unwrap();
    assert_eq!(me(&app, Some(&bearer)).await.0, StatusCode::UNAUTHORIZED);
    set_expiry("UPDATE api_token SET expires_at = NULL")
        .await
        .unwrap();
    assert_eq!(me(&app, Some(&bearer)).await.0, StatusCode::OK);

    // Only the token's own user can revoke it.
    let id: i32 = sqlx::query_scalar("SELECT id FROM api_token")
        .fetch_one(&db)
        .await
        .unwrap();
    let revoke = format!("/admin/account/tokens/{id}/revoke");
    let response = app.clone().oneshot(form_as(&revoke, &editor, &[])).await;
    assert_eq!(response.unwrap().status(), StatusCode::NOT_FOUND);
    assert_eq!(me(&app, Some(&bearer)).await.0, StatusCode::OK);

    let response = app.clone().oneshot(form_as(&revoke, &owner, &[])).await;
    assert_eq!(response.unwrap().status(), StatusCode::SEE_OTHER);
    assert_eq!(me(&app, Some(&bearer)).await.0, StatusCode::UNAUTHORIZED);
}

/// An API token for a new `role` user, scoped to `scopes`; returns the
/// `Authorization` header value.
async fn token_for(db: &PgPool, role: &str, scopes: &[Section]) -> String {
    let user_id = Uuid::new_v4();
    sqlx::query("INSERT INTO admin_user (id, display_name, role) VALUES ($1, 'Agent', $2)")
        .bind(user_id)
        .bind(role)
        .execute(db)
        .await
        .unwrap();
    let generated = token::generate();
    let new = NewToken {
        user_id,
        label: "test",
        hash: &generated.hash,
        scopes,
        expires_at: None,
    };
    api_token::create(db, &new).await.unwrap();
    format!("Bearer {}", generated.token)
}

/// A JSON `POST path` with `Authorization: bearer`, as a script sends it:
/// no browser headers (the client IP stands in for the proxy's).
async fn post_with(
    app: &Router,
    path: &str,
    bearer: &str,
    body: serde_json::Value,
) -> (StatusCode, serde_json::Value) {
    let request = Request::post(path)
        .header("cf-connecting-ip", "192.0.2.1")
        .header(header::AUTHORIZATION, bearer)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    (status, json_of(response).await)
}

/// Tokens reach `/api/v1` only for the sections they are scoped to; links
/// get a key when none is given, secrets open with the existing endpoint,
/// and chat guest links are made for the token's room.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres and Redis: see tests/test.env"]
async fn token_api_follows_scopes(db: PgPool) {
    let app = router(state(db.clone()));
    let all = token_for(
        &db,
        "owner",
        &[
            Section::Links,
            Section::Assets,
            Section::Secrets,
            Section::Chat,
        ],
    )
    .await;
    let links_only = token_for(&db, "owner", &[Section::Links]).await;

    let link = serde_json::json!({ "url": "https://example.com/a", "key": "docs" });
    let (status, json) = post_with(&app, "/api/v1/links", &all, link.clone()).await;
    assert_eq!(
        (status, &json["path"]),
        (StatusCode::CREATED, &"/docs".into())
    );
    assert_eq!(
        post_with(&app, "/api/v1/links", &all, link).await.0,
        StatusCode::CONFLICT
    );
    let (status, json) = post_with(
        &app,
        "/api/v1/links",
        &links_only,
        serde_json::json!({ "url": "https://example.com/b" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let key = json["key"].as_str().unwrap();
    assert_eq!(
        database::short::get(&db, key).await.unwrap().long_url,
        "https://example.com/b"
    );

    let upload = serde_json::json!({
        "path": "files/a.txt", "content_type": "text/plain", "content_length": 3,
    });
    let secret = serde_json::json!({
        "ct": "AAAAAAAAAAAAAAAAAAAAAAA=", "iv": "AAAAAAAAAAAAAAAA",
        "salt": null, "ttl_secs": 3600, "reads": 1,
    });
    let room = "AAAAAAAAAAAAAAAAAAAAAA";
    let guests = "/api/v1/chat/AAAAAAAAAAAAAAAAAAAAAA/guests";
    for (path, body) in [
        ("/api/v1/assets/presign", &upload),
        ("/api/v1/secrets", &secret),
        (guests, &serde_json::json!({})),
    ] {
        let (status, json) = post_with(&app, path, &links_only, body.clone()).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}");
        assert_eq!(json["status"], "forbidden");
    }

    let (status, json) = post_with(&app, "/api/v1/assets/presign", &all, upload).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["public_url"], "https://blob.vinuka.dev/files/a.txt");

    let (status, json) = post_with(&app, "/api/v1/secrets", &all, secret).await;
    assert_eq!(status, StatusCode::CREATED);
    let id = json["id"].as_str().unwrap();
    assert_eq!(json["path"], format!("/s/{id}"));
    let open = post_json(&format!("/api/secrets/{id}/open"), serde_json::json!({}));
    assert_eq!(
        app.clone().oneshot(open).await.unwrap().status(),
        StatusCode::OK
    );

    let (status, json) = post_with(&app, guests, &all, serde_json::json!({})).await;
    assert_eq!(status, StatusCode::CREATED);
    let token = json["token"].as_str().unwrap();
    assert_eq!(json["path"], format!("/chat/{room}/join/{token}"));
    let (status, _) = post_with(
        &app,
        "/api/v1/chat/not-a-room/guests",
        &all,
        serde_json::json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = post_with(&app, "/api/v1/links", "Bearer wrong", serde_json::json!({})).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

/// A same-origin JSON `POST path` with no session.
fn post_json(path: &str, body: serde_json::Value) -> Request<Body> {
    Request::post(path)
        .header("cf-connecting-ip", "192.0.2.1")
        .header("sec-fetch-site", "same-origin")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

async fn json_of(response: Response<Body>) -> serde_json::Value {
    serde_json::from_str(&body_text(response).await).unwrap()
}

/// The payload of a chat ticket, after checking its signature with the
/// configured key.
fn ticket_payload(ticket: &str) -> serde_json::Value {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    use hmac::{Hmac, KeyInit, Mac};

    let (payload, signature) = ticket.split_once('.').unwrap();
    let key = ENV
        .chat_ticket_key
        .as_deref()
        .expect("CHAT_TICKET_KEY is set in tests/test.env");
    let mut mac = Hmac::<sha2::Sha256>::new_from_slice(key.as_bytes()).unwrap();
    mac.update(payload.as_bytes());
    mac.verify_slice(&URL_SAFE_NO_PAD.decode(signature).unwrap())
        .expect("ticket signature");
    serde_json::from_slice(&URL_SAFE_NO_PAD.decode(payload).unwrap()).unwrap()
}

/// Member tickets need a session; guest tickets need a live guest link for
/// that same room, which stops working once revoked. Nothing here is cached.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres and Redis: see tests/test.env"]
async fn chat_tickets_need_a_session_or_a_room_bound_guest_link(db: PgPool) {
    let state = state(db.clone());
    let app = router(state.clone());
    let room = "AAAAAAAAAAAAAAAAAAAAAA";
    let other = "BBBBBBBBBBBBBBBBBBBBBB";
    let ticket_path = format!("/admin/chat/{room}/ticket");

    let response = send(
        &app,
        Request::post(&ticket_path).header("sec-fetch-site", "same-origin"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    let (account, cookie) = signed_in(&state, &db, "editor").await;
    let response = app
        .clone()
        .oneshot(post_as(
            &ticket_path,
            &cookie,
            "application/json",
            String::new(),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(header_of(&response, "cache-control"), "no-store");
    let issued = json_of(response).await;
    assert_eq!(issued["account"], account.to_string());
    assert_eq!(issued["ws"], format!("/chat/ws/{room}"));
    let payload = ticket_payload(issued["ticket"].as_str().unwrap());
    assert_eq!(payload["room"], room);
    assert_eq!(payload["name"], "Tester");
    assert_eq!(payload["kind"], "member");
    let exp = payload["exp"].as_i64().unwrap() - chrono::Utc::now().timestamp();
    assert!((55..=60).contains(&exp), "{exp}");

    let bad_room = post_as(
        "/admin/chat/short/ticket",
        &cookie,
        "application/json",
        String::new(),
    );
    assert_eq!(
        app.clone().oneshot(bad_room).await.unwrap().status(),
        StatusCode::NOT_FOUND
    );

    let guests = post_as(
        &format!("/admin/chat/{room}/guests"),
        &cookie,
        "application/json",
        String::new(),
    );
    let response = app.clone().oneshot(guests).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let link = json_of(response).await;
    let join = link["path"].as_str().unwrap().to_owned();
    let token = link["token"].as_str().unwrap().to_owned();
    assert_eq!(join, format!("/chat/{room}/join/{token}"));

    let page = send(&app, Request::get(&join)).await;
    assert_eq!(page.status(), StatusCode::OK);
    assert_eq!(header_of(&page, "cache-control"), "no-store");
    assert!(body_text(page).await.contains("noindex"));

    let guest_ticket = |path: String, name: &str| {
        app.clone()
            .oneshot(post_json(&path, serde_json::json!({ "name": name })))
    };
    let response = guest_ticket(format!("{join}/ticket"), "  Amaya  ")
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let payload = ticket_payload(json_of(response).await["ticket"].as_str().unwrap());
    assert_eq!(
        (payload["name"].as_str(), payload["kind"].as_str()),
        (Some("Amaya"), Some("guest"))
    );

    let response = guest_ticket(format!("{join}/ticket"), &"x".repeat(41))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    // The token is bound to its room.
    let elsewhere = format!("/chat/{other}/join/{token}");
    let response = guest_ticket(format!("{elsewhere}/ticket"), "Amaya")
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        send(&app, Request::get(&elsewhere)).await.status(),
        StatusCode::NOT_FOUND
    );

    let revoke = post_as(
        &format!("/admin/chat/{room}/guests/{token}/revoke"),
        &cookie,
        "application/json",
        String::new(),
    );
    assert_eq!(
        app.clone().oneshot(revoke).await.unwrap().status(),
        StatusCode::NO_CONTENT
    );
    let response = guest_ticket(format!("{join}/ticket"), "Amaya")
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        send(&app, Request::get(&join)).await.status(),
        StatusCode::NOT_FOUND
    );
}

/// Creating a secret needs a session; each open uses one read and the last
/// one deletes it, while loading its page never uses a read.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres and Redis: see tests/test.env"]
async fn secret_opens_count_down_and_page_loads_do_not(db: PgPool) {
    use base64::{Engine, engine::general_purpose::STANDARD};

    let state = state(db.clone());
    let app = router(state.clone());
    let secret = |reads: u8| {
        serde_json::json!({
            "ct": STANDARD.encode([7u8; 40]),
            "iv": STANDARD.encode([1u8; 12]),
            "salt": STANDARD.encode([2u8; 16]),
            "ttl_secs": 3600,
            "reads": reads,
        })
    };

    let response = app
        .clone()
        .oneshot(post_json("/api/secrets", secret(2)))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    let (_, cookie) = signed_in(&state, &db, "editor").await;
    let create = |body: serde_json::Value| {
        app.clone().oneshot(post_as(
            "/api/secrets",
            &cookie,
            "application/json",
            body.to_string(),
        ))
    };
    assert_eq!(
        create(secret(11)).await.unwrap().status(),
        StatusCode::BAD_REQUEST
    );
    let response = create(secret(2)).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    assert_eq!(header_of(&response, "cache-control"), "no-store");
    let id = json_of(response).await["id"].as_str().unwrap().to_owned();
    let page = format!("/s/{id}");
    let open_path = format!("/api/secrets/{id}/open");

    for _ in 0..3 {
        let response = send(&app, Request::get(&page)).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(header_of(&response, "cache-control"), "no-store");
        let body = body_text(response).await;
        assert!(
            body.contains("2 more times") && body.contains("Passphrase"),
            "{body}"
        );
    }

    // The browser's own request; a cross-site one is refused.
    let cross_site = Request::post(&open_path).header("sec-fetch-site", "cross-site");
    assert_eq!(send(&app, cross_site).await.status(), StatusCode::FORBIDDEN);

    let open = || {
        app.clone()
            .oneshot(post_json(&open_path, serde_json::json!({})))
    };
    let response = open().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(header_of(&response, "cache-control"), "no-store");
    let opened = json_of(response).await;
    assert_eq!(opened["reads_left"], 1);
    assert_eq!(opened["ct"], STANDARD.encode([7u8; 40]));
    assert_eq!(opened["salt"], STANDARD.encode([2u8; 16]));
    assert!(
        body_text(send(&app, Request::get(&page)).await)
            .await
            .contains("once more")
    );

    assert_eq!(json_of(open().await.unwrap()).await["reads_left"], 0);
    assert_eq!(open().await.unwrap().status(), StatusCode::NOT_FOUND);
    let gone = send(&app, Request::get(&page)).await;
    assert_eq!(gone.status(), StatusCode::NOT_FOUND);
    assert_eq!(header_of(&gone, "cache-control"), "no-store");
}

/// A request as the iOS app sends it: `method path` with `Authorization:
/// bearer` when given and a JSON body when given. Empty bodies (204) come
/// back as `null`.
async fn api(
    app: &Router,
    method: &str,
    path: &str,
    bearer: Option<&str>,
    body: Option<serde_json::Value>,
) -> (StatusCode, serde_json::Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header("cf-connecting-ip", "192.0.2.1");
    if let Some(bearer) = bearer {
        request = request.header(header::AUTHORIZATION, bearer);
    }
    let body = match body {
        Some(json) => {
            request = request.header(header::CONTENT_TYPE, "application/json");
            Body::from(json.to_string())
        }
        None => Body::empty(),
    };
    let response = app
        .clone()
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let text = body_text(response).await;
    let json = if text.is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::from_str(&text).unwrap()
    };
    (status, json)
}

/// The iOS app signs in through the browser: a signed-in user allows it,
/// which redirects to the app with a code that, once and only with the
/// verifier of the app's challenge, becomes a token acting as that user
/// within their role. The token can revoke itself.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres and Redis: see tests/test.env"]
async fn the_app_trades_a_one_time_code_and_its_verifier_for_a_token(db: PgPool) {
    let state = state(db.clone());
    let app = router(state.clone());
    // RFC 7636, appendix B.
    let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
    let challenge = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
    let app_state = "c3RhdGVzdGF0ZXN0YXRlc3RhdGVzdGF0ZXN0YXRlc3Q";
    let page = format!("/admin/app/authorize?challenge={challenge}&state={app_state}");

    let response = send(&app, Request::get(&page)).await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let login = header_of(&response, "location");
    assert!(
        login.starts_with("/admin/login?next=%2Fadmin%2Fapp%2Fauthorize%3Fchallenge%3D"),
        "{login}"
    );

    let (user_id, cookie) = signed_in(&state, &db, "editor").await;
    let response = send(&app, Request::get(&page).header(header::COOKIE, &cookie)).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(body_text(response).await.contains(">Allow</button>"));
    let malformed = Request::get("/admin/app/authorize?challenge=short&state=short")
        .header(header::COOKIE, &cookie);
    assert_eq!(
        send(&app, malformed).await.status(),
        StatusCode::BAD_REQUEST
    );

    let allow = || async {
        let fields = [("challenge", challenge), ("state", app_state)];
        let request = form_as("/admin/app/authorize", &cookie, &fields);
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::SEE_OTHER);
        let location = header_of(&response, "location").to_owned();
        let query = location
            .strip_prefix("vkadmin://auth?code=")
            .expect(&location);
        let (code, returned_state) = query.split_once("&state=").unwrap();
        assert_eq!(returned_state, app_state);
        code.to_owned()
    };
    let exchange = |code: String, verifier: &str| {
        let body = serde_json::json!({ "code": code, "verifier": verifier, "device": "iPhone" });
        api(&app, "POST", "/api/v1/app/token", None, Some(body))
    };

    // A wrong verifier uses the code up.
    let code = allow().await;
    let other_verifier = "x".repeat(43);
    assert_eq!(
        exchange(code.clone(), &other_verifier).await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(exchange(code, verifier).await.0, StatusCode::BAD_REQUEST);

    let code = allow().await;
    let (status, json) = exchange(code.clone(), verifier).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(exchange(code, verifier).await.0, StatusCode::BAD_REQUEST);
    let bearer = format!("Bearer {}", json["token"].as_str().unwrap());

    let (status, caller) = me(&app, Some(&bearer)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(caller["role"], "editor");
    assert_eq!(
        caller["sections"],
        serde_json::json!(["posts", "assets", "chat", "secrets"])
    );
    let tokens = api_token::list(&db, user_id).await.unwrap();
    assert_eq!(tokens[0].label, "iOS app (iPhone)");
    assert!(tokens[0].expires_at.is_some());

    let (status, _) = api(&app, "DELETE", "/api/v1/token", Some(&bearer), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(me(&app, Some(&bearer)).await.0, StatusCode::UNAUTHORIZED);
}

/// Through `/api/v1` a token lists, reads, saves and deletes links, posts,
/// projects and experience, previews posts, purges the cache and runs chat
/// tickets and guest links, each within its user's role.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres and Redis: see tests/test.env"]
async fn the_token_api_manages_every_section(db: PgPool) {
    let _generation = CACHE_GENERATION.lock().await;
    let app = router(state(db.clone()));
    let all: Vec<Section> = Section::token_scopes().collect();
    let owner = token_for(&db, "owner", &all).await;
    let editor = token_for(&db, "editor", &all).await;
    let (owner, editor) = (Some(owner.as_str()), Some(editor.as_str()));
    let json = |value: serde_json::Value| Some(value);

    // Links: owners only.
    let link = serde_json::json!({ "url": "https://example.com/a", "key": "docs" });
    assert_eq!(
        api(&app, "POST", "/api/v1/links", owner, json(link))
            .await
            .0,
        StatusCode::CREATED
    );
    let (status, links) = api(&app, "GET", "/api/v1/links?q=doc", owner, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(links[0]["key"], "docs");
    assert_eq!(links[0]["views"], 0);
    assert!(links[0]["created_at"].as_str().unwrap().ends_with('Z'));
    let target = serde_json::json!({ "url": "https://example.com/b" });
    let (status, link) = api(
        &app,
        "PATCH",
        "/api/v1/links/docs",
        owner,
        json(target.clone()),
    )
    .await;
    assert_eq!(
        (status, &link["url"]),
        (StatusCode::OK, &"https://example.com/b".into())
    );
    let bad = serde_json::json!({ "url": "nope" });
    assert_eq!(
        api(&app, "PATCH", "/api/v1/links/docs", owner, json(bad))
            .await
            .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        api(&app, "PATCH", "/api/v1/links/missing", owner, json(target))
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        api(&app, "GET", "/api/v1/links", editor, None).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        api(&app, "DELETE", "/api/v1/links/docs", owner, None)
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        api(&app, "GET", "/api/v1/links/docs", owner, None).await.0,
        StatusCode::NOT_FOUND
    );

    // Posts: a draft stays off the site until it is published.
    let mut post = serde_json::json!({
        "title": "Hello world",
        "seo_title": "Hello world, at length",
        "slug": "Hello-World",
        "summary": "A summary that is long enough for the editor's fifty character rule.",
        "content": "# Hi",
        "date": 1_700_000_000,
        "published": false,
    });
    let (status, created) = api(&app, "POST", "/api/v1/posts", editor, json(post.clone())).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(
        (&created["slug"], &created["published"]),
        (&"hello-world".into(), &false.into())
    );
    assert_eq!(created["date"], 1_700_000_000);
    let id = created["id"].as_i64().unwrap();
    assert_eq!(
        get(&app, "/posts/hello-world").await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        api(&app, "POST", "/api/v1/posts", editor, json(post.clone()))
            .await
            .0,
        StatusCode::CONFLICT
    );

    post["published"] = true.into();
    let path = format!("/api/v1/posts/{id}");
    let (status, saved) = api(&app, "PUT", &path, editor, json(post.clone())).await;
    assert_eq!(
        (status, &saved["published"]),
        (StatusCode::OK, &true.into())
    );
    assert_eq!(get(&app, "/posts/hello-world").await.0, StatusCode::OK);
    let (_, page) = api(&app, "GET", "/api/v1/posts?q=hello", editor, None).await;
    assert_eq!(
        (page["posts"][0]["id"].as_i64(), &page["has_more"]),
        (Some(id), &false.into())
    );

    post["date"] = (-1).into();
    assert_eq!(
        api(&app, "PUT", &path, editor, json(post.clone())).await.0,
        StatusCode::BAD_REQUEST
    );
    post["summary"] = "too short".into();
    assert_eq!(
        api(&app, "PUT", &path, editor, json(post)).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    let content = "**b** <script>alert(1)</script>";
    let preview = serde_json::json!({ "content": content });
    let (status, rendered) =
        api(&app, "POST", "/api/v1/posts/preview", editor, json(preview)).await;
    assert_eq!(
        (status, rendered["html"].as_str().unwrap()),
        (StatusCode::OK, cmark(content).unwrap().html.as_str())
    );

    assert_eq!(
        api(&app, "DELETE", &path, editor, None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        api(&app, "GET", &path, editor, None).await.0,
        StatusCode::NOT_FOUND
    );

    // Projects and experience: owners only, and the about page follows.
    let project = serde_json::json!({
        "title": "  Relay  ", "url": "https://github.com/x/relay", "date": "2026",
        "tags": "rust", "description": "A relay.",
    });
    assert_eq!(
        api(
            &app,
            "POST",
            "/api/v1/projects",
            editor,
            json(project.clone())
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    let (status, created) = api(&app, "POST", "/api/v1/projects", owner, json(project)).await;
    assert_eq!(
        (status, &created["title"]),
        (StatusCode::CREATED, &"Relay".into())
    );
    let path = format!("/api/v1/projects/{}", created["id"]);
    let renamed = serde_json::json!({
        "title": "Relay two", "url": "https://github.com/x/relay", "date": "2026",
        "tags": "rust", "description": "A relay.",
    });
    assert_eq!(
        api(&app, "PUT", &path, owner, json(renamed)).await.0,
        StatusCode::OK
    );
    assert!(get(&app, "/about").await.1.contains("Relay two"));
    let (_, projects) = api(&app, "GET", "/api/v1/projects", owner, None).await;
    assert_eq!(projects.as_array().unwrap().len(), 1);
    assert_eq!(
        api(&app, "DELETE", &path, owner, None).await.0,
        StatusCode::NO_CONTENT
    );

    let entry = serde_json::json!({
        "title": "Engineer", "company": "Acme", "date": "2025 - now",
        "tags": "Distributed systems", "description": "Built things.",
    });
    let (status, created) = api(&app, "POST", "/api/v1/experience", owner, json(entry)).await;
    assert_eq!(status, StatusCode::CREATED);
    let path = format!("/api/v1/experience/{}", created["id"]);
    assert_eq!(
        api(&app, "GET", &path, owner, None).await.1["company"],
        "Acme"
    );
    assert_eq!(
        api(&app, "DELETE", &path, owner, None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        api(&app, "GET", &path, owner, None).await.0,
        StatusCode::NOT_FOUND
    );

    // Cache: owners only.
    assert_eq!(
        api(&app, "POST", "/api/v1/cache/purge", owner, None)
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        api(&app, "POST", "/api/v1/cache/purge", editor, None)
            .await
            .0,
        StatusCode::FORBIDDEN
    );

    // Analytics: owners only, and off until Cloudflare is configured.
    assert_eq!(
        api(&app, "GET", "/api/v1/analytics", owner, None).await.0,
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(
        api(&app, "GET", "/api/v1/analytics?range=30d", editor, None)
            .await
            .0,
        StatusCode::FORBIDDEN
    );

    // Assets: only owners delete; refused before R2 is called.
    assert_eq!(
        api(&app, "DELETE", "/api/v1/assets?key=a.png", editor, None)
            .await
            .0,
        StatusCode::FORBIDDEN
    );

    // Chat: member tickets, and guests joining with a link until it is revoked.
    let room = "AAAAAAAAAAAAAAAAAAAAAA";
    let (status, issued) = api(
        &app,
        "POST",
        &format!("/api/v1/chat/{room}/ticket"),
        editor,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let payload = ticket_payload(issued["ticket"].as_str().unwrap());
    assert_eq!(
        (&payload["kind"], &payload["name"]),
        (&"member".into(), &"Agent".into())
    );

    let (_, link) = api(
        &app,
        "POST",
        &format!("/api/v1/chat/{room}/guests"),
        editor,
        json(serde_json::json!({})),
    )
    .await;
    let token = link["token"].as_str().unwrap();
    let join = format!("/api/v1/chat/{room}/join/{token}/ticket");
    let guest = serde_json::json!({ "name": "Guest" });
    let (status, issued) = api(&app, "POST", &join, None, json(guest.clone())).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        ticket_payload(issued["ticket"].as_str().unwrap())["kind"],
        "guest"
    );
    let other_room = format!("/api/v1/chat/BBBBBBBBBBBBBBBBBBBBBB/join/{token}/ticket");
    assert_eq!(
        api(&app, "POST", &other_room, None, json(guest.clone()))
            .await
            .0,
        StatusCode::NOT_FOUND
    );

    let revoke = format!("/api/v1/chat/{room}/guests/{token}");
    assert_eq!(
        api(&app, "DELETE", &revoke, editor, None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        api(&app, "POST", &join, None, json(guest)).await.0,
        StatusCode::NOT_FOUND
    );
}
