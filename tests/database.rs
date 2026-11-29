//! Queries with non-trivial SQL, run against a fresh, migrated database per
//! test. Ignored by default; see `tests/test.env` for how to run them.

use portfolio::{
    database::{
        admin::{self, Change, Removal},
        experience, post, project, short,
    },
    error::{AppError, ErrorKind},
    model::{admin::Role, experience::ExperienceModel, post::PostModel, project::ProjectModel},
    util::POST_LIMIT,
};
use sqlx::PgPool;
use std::num::NonZeroU64;
use uuid::Uuid;
use webauthn_rs::prelude::Passkey;

/// A post with the given slug, tags and publish date (Unix seconds).
fn new_post(slug: &str, tags: &str, date: i32) -> PostModel {
    PostModel {
        id: 0,
        title: format!("title {slug}"),
        seo_title: format!("seo title {slug}"),
        slug: slug.to_string(),
        summary: "summary".to_string(),
        photo_url: String::new(),
        tags: tags.to_string(),
        content: "content".to_string(),
        date,
    }
}

/// Inserts a published post with the given slug, tags and publish date.
async fn add_post(db: &PgPool, slug: &str, tags: &str, date: i32) {
    post::add(db, &new_post(slug, tags, date), true)
        .await
        .unwrap();
}

fn slugs<'a>(
    posts: impl IntoIterator<Item = &'a portfolio::model::post::PartialPost>,
) -> Vec<String> {
    posts.into_iter().map(|p| p.slug.clone()).collect()
}

/// The home page plus "load more", and `/blog/{page}`, each list every post
/// exactly once, newest first, with ties on `date` broken by the newer id.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres: see tests/test.env"]
async fn pages_list_each_post_once_newest_first(db: PgPool) {
    let total = 2 * POST_LIMIT + 5;
    // Three posts share each date; ids grow with `i`.
    for i in 0..total {
        add_post(&db, &format!("post-{i}"), "", 1_000 + (i / 3) as i32).await;
    }
    let mut expected: Vec<usize> = (0..total).collect();
    expected.sort_by_key(|&i| std::cmp::Reverse((i / 3, i)));
    let expected: Vec<String> = expected.iter().map(|i| format!("post-{i}")).collect();

    let page = |n| NonZeroU64::new(n).unwrap();

    // Home page (it fetches one extra row), then "load more" from page 1.
    let home = post::get(&db).await.unwrap();
    assert_eq!(home.len(), POST_LIMIT + 1);
    let mut listed = slugs(&home[..POST_LIMIT]);
    let mut n = 1;
    loop {
        let more = post::get_by_page(&db, page(n), true).await.unwrap();
        listed.extend(slugs(&more.posts));
        if !more.has_more {
            break;
        }
        n += 1;
    }
    assert_eq!(listed, expected);

    // `/blog/{page}`: three pages, only the last without a successor.
    let mut listed = Vec::new();
    for n in 1..=3 {
        let blog = post::get_by_page(&db, page(n), false).await.unwrap();
        assert_eq!(blog.has_more, n < 3, "page {n}");
        listed.extend(slugs(&blog.posts));
    }
    assert_eq!(listed, expected);

    let past_end = post::get_by_page(&db, page(4), false).await.unwrap();
    assert!(past_end.posts.is_empty() && !past_end.has_more);
}

#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres: see tests/test.env"]
async fn tags_match_whole_and_ignore_case(db: PgPool) {
    add_post(&db, "rust-axum", "Rust, Axum", 1).await;
    add_post(&db, "tls", "rustls", 2).await;
    add_post(&db, "web", "web,RUST", 3).await;
    add_post(&db, "trust", "trust", 4).await;

    let tagged = post::get_by_tag(&db, "rust").await.unwrap();
    assert_eq!(slugs(&tagged), ["web", "rust-axum"]);

    let tagged = post::get_by_tag(&db, "rustls").await.unwrap();
    assert_eq!(slugs(&tagged), ["tls"]);
}

#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres: see tests/test.env"]
async fn neighbours_stop_at_both_ends(db: PgPool) {
    add_post(&db, "oldest", "", 1).await;
    add_post(&db, "middle", "", 2).await;
    add_post(&db, "newest", "", 3).await;

    assert_neighbours(&db, "newest", None, Some("middle")).await;
    assert_neighbours(&db, "middle", Some("newest"), Some("oldest")).await;
    assert_neighbours(&db, "oldest", Some("middle"), None).await;
}

/// Asserts the slugs of the newer and older neighbours of the post at `slug`.
async fn assert_neighbours(db: &PgPool, slug: &str, newer: Option<&str>, older: Option<&str>) {
    let p = post::get_published(db, slug).await.unwrap().post;
    let (n, o) = post::get_neighbours(db, p.date, p.id).await.unwrap();
    let slugs = (n.map(|l| l.slug), o.map(|l| l.slug));
    assert_eq!(
        (slugs.0.as_deref(), slugs.1.as_deref()),
        (newer, older),
        "{slug}"
    );
}

#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres: see tests/test.env"]
async fn short_keys_are_unique_and_count_views(db: PgPool) {
    short::add(&db, "https://example.com", "docs", "Docs")
        .await
        .unwrap();

    let duplicate = short::add(&db, "https://example.org", "docs", "Again")
        .await
        .unwrap_err();
    assert_eq!(AppError::from(duplicate).kind(), Some(ErrorKind::Conflict));

    short::increase_views(&db, "docs").await.unwrap();
    short::increase_views(&db, "docs").await.unwrap();
    let link = short::get(&db, "docs").await.unwrap();
    assert_eq!(
        (link.long_url.as_str(), link.views),
        ("https://example.com", 2)
    );
}

#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres: see tests/test.env"]
async fn editing_a_post_moves_updated_at(db: PgPool) {
    add_post(&db, "edited", "", 1).await;
    let before = post::get_published(&db, "edited").await.unwrap();

    let mut edited = before.post.clone();
    edited.title = "a new title".to_string();
    assert!(post::update(&db, &edited, None).await.unwrap());

    let after = post::get_published(&db, "edited").await.unwrap();
    assert_eq!(after.post.title, "a new title");
    assert_eq!(after.post.date, before.post.date);
    assert!(after.updated_at > before.updated_at);
}

/// Slugs of the posts on the home page, `/blog/1`, a tag page, the sitemap
/// and the feed, in that order.
async fn public_listings(db: &PgPool) -> [Vec<String>; 5] {
    let page = NonZeroU64::MIN;
    [
        slugs(&post::get(db).await.unwrap()),
        slugs(&post::get_by_page(db, page, false).await.unwrap().posts),
        slugs(&post::get_by_tag(db, "rust").await.unwrap()),
        post::get_sitemap(db)
            .await
            .unwrap()
            .into_iter()
            .map(|p| p.slug)
            .collect(),
        post::get_feed(db, 10)
            .await
            .unwrap()
            .into_iter()
            .map(|p| p.slug)
            .collect(),
    ]
}

/// A draft is on no public listing, page, count or neighbour link until it is
/// published, while the admin list shows it; saving without a state keeps it.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres: see tests/test.env"]
async fn drafts_are_hidden_from_every_public_query(db: PgPool) {
    add_post(&db, "older", "rust", 1).await;
    let draft = post::add(&db, &new_post("draft", "rust", 2), false)
        .await
        .unwrap();
    add_post(&db, "newer", "rust", 3).await;

    let public = ["newer", "older"].map(String::from).to_vec();
    assert_eq!(
        public_listings(&db).await,
        std::array::from_fn(|_| public.clone())
    );
    assert_eq!(post::get_total_posts(&db).await.unwrap(), 2);
    assert_neighbours(&db, "older", Some("newer"), None).await;
    assert_neighbours(&db, "newer", None, Some("older")).await;
    assert!(matches!(
        post::get_published(&db, "draft").await,
        Err(sqlx::Error::RowNotFound)
    ));
    let stats = admin::stats(&db).await.unwrap();
    assert_eq!((stats.posts, stats.drafts), (2, 1));

    let listed = post::admin_list(&db, "", NonZeroU64::MIN).await.unwrap();
    let titles: Vec<_> = listed.posts.iter().map(|p| p.slug.as_str()).collect();
    assert_eq!(titles, ["newer", "draft", "older"]);
    let found = post::admin_list(&db, "DRA", NonZeroU64::MIN).await.unwrap();
    assert_eq!(found.posts.len(), 1);
    assert!(!found.posts[0].published);

    // Saving without a state keeps the draft hidden; publishing shows it.
    let mut edited = post::admin_get(&db, draft).await.unwrap().post;
    edited.title = "still unpublished".to_string();
    assert!(post::update(&db, &edited, None).await.unwrap());
    // The admin search matches slugs too: old `/posts/{slug}/edit` links land on it.
    let found = post::admin_list(&db, "draft", NonZeroU64::MIN)
        .await
        .unwrap();
    assert_eq!(found.posts.len(), 1);
    assert_eq!(post::get_total_posts(&db).await.unwrap(), 2);
    assert!(post::update(&db, &edited, Some(true)).await.unwrap());
    let public = ["newer", "draft", "older"].map(String::from).to_vec();
    assert_eq!(
        public_listings(&db).await,
        std::array::from_fn(|_| public.clone())
    );
    assert_neighbours(&db, "older", Some("draft"), None).await;

    assert!(post::delete(&db, draft).await.unwrap());
    assert!(!post::delete(&db, draft).await.unwrap());
}

/// The admin home's log: posts, links and people newest first, capped at
/// the limit; without `everything` (editors) only posts.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres: see tests/test.env"]
async fn the_log_merges_changes_newest_first(db: PgPool) {
    add_post(&db, "old-post", "", 1).await;
    sqlx::query("UPDATE post SET updated_at = now() - interval '2 days'")
        .execute(&db)
        .await
        .unwrap();
    short::add(&db, "https://example.com/a", "docs", "Docs")
        .await
        .unwrap();
    sqlx::query("UPDATE short SET created_at = (now() AT TIME ZONE 'UTC') - interval '1 day'")
        .execute(&db)
        .await
        .unwrap();
    admin::create_user(
        &db,
        Uuid::new_v4(),
        "Writer",
        Role::Editor,
        &passkey(),
        "Laptop",
    )
    .await
    .unwrap();

    let kinds = |log: &[admin::LogEntry]| -> Vec<&'static str> {
        log.iter()
            .map(|e| match e.change {
                Change::Post { .. } => "post",
                Change::Link { .. } => "link",
                Change::Person { .. } => "person",
            })
            .collect()
    };
    let log = admin::log(&db, 30, true).await.unwrap();
    assert_eq!(kinds(&log), ["person", "link", "post"]);
    assert!(log.windows(2).all(|w| w[0].at >= w[1].at));
    assert_eq!(
        log[1].change,
        Change::Link {
            key: "docs".to_owned(),
            target: "https://example.com/a".to_owned(),
            views: 0,
        }
    );

    assert_eq!(
        kinds(&admin::log(&db, 2, true).await.unwrap()),
        ["person", "link"]
    );
    assert_eq!(kinds(&admin::log(&db, 30, false).await.unwrap()), ["post"]);
}

/// A link's target can change, and links are found by key, target or description.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres: see tests/test.env"]
async fn links_change_target_and_are_searchable(db: PgPool) {
    short::add(&db, "https://example.com/a", "docs", "Project docs")
        .await
        .unwrap();
    short::add(&db, "https://example.org/b", "talk", "Conference 100% talk")
        .await
        .unwrap();

    assert!(
        short::update_target(&db, "docs", "https://example.net/new")
            .await
            .unwrap()
    );
    assert_eq!(
        short::get(&db, "docs").await.unwrap().long_url,
        "https://example.net/new"
    );
    assert!(
        !short::update_target(&db, "missing", "https://x.dev")
            .await
            .unwrap()
    );

    let keys = |links: Vec<portfolio::model::short::ShortModel>| {
        links.into_iter().map(|l| l.key).collect::<Vec<_>>()
    };
    assert_eq!(keys(short::list(&db, "").await.unwrap()), ["talk", "docs"]);
    assert_eq!(
        keys(short::list(&db, "EXAMPLE.NET").await.unwrap()),
        ["docs"]
    );
    assert_eq!(keys(short::list(&db, "100%").await.unwrap()), ["talk"]);
    assert!(short::list(&db, "0%t").await.unwrap().is_empty());

    assert!(short::delete(&db, "docs").await.unwrap());
    assert!(!short::delete(&db, "docs").await.unwrap());
}

/// Projects and experience entries are listed newest first (the about page's
/// order), and updates and deletes report whether the row existed.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres: see tests/test.env"]
async fn projects_and_experience_round_trip(db: PgPool) {
    let project = |title: &str| ProjectModel {
        id: 0,
        title: title.to_string(),
        description: "<b>built</b> it".to_string(),
        tags: "Rust, Axum".to_string(),
        url: "https://example.com".to_string(),
        date: "2025".to_string(),
    };
    let first = project::add(&db, &project("first")).await.unwrap();
    let second = project::add(&db, &project("second")).await.unwrap();
    let titles = |rows: Vec<ProjectModel>| rows.into_iter().map(|p| p.title).collect::<Vec<_>>();
    assert_eq!(
        titles(project::get(&db).await.unwrap()),
        ["second", "first"]
    );

    let mut edited = project::get_by_id(&db, first).await.unwrap();
    edited.title = "renamed".to_string();
    assert!(project::update(&db, &edited).await.unwrap());
    assert_eq!(
        project::get_by_id(&db, first).await.unwrap().title,
        "renamed"
    );
    edited.id = second + 100;
    assert!(!project::update(&db, &edited).await.unwrap());

    let entry = ExperienceModel {
        id: 0,
        title: "Engineer".to_string(),
        company: "Acme".to_string(),
        description: "Did things".to_string(),
        tags: "Distributed Systems".to_string(),
        date: "2024 - Present".to_string(),
    };
    let id = experience::add(&db, &entry).await.unwrap();
    let mut edited = experience::get_by_id(&db, id).await.unwrap();
    assert_eq!(edited.company, "Acme");
    edited.company = "Initech".to_string();
    assert!(experience::update(&db, &edited).await.unwrap());
    assert_eq!(experience::get(&db).await.unwrap()[0].company, "Initech");

    let stats = admin::stats(&db).await.unwrap();
    assert_eq!((stats.projects, stats.experiences), (2, 1));

    assert!(project::delete(&db, first).await.unwrap());
    assert!(!project::delete(&db, first).await.unwrap());
    assert!(matches!(
        project::get_by_id(&db, first).await,
        Err(sqlx::Error::RowNotFound)
    ));
    assert!(experience::delete(&db, id).await.unwrap());
    assert!(experience::get(&db).await.unwrap().is_empty());
}

/// A passkey registered by a Chrome virtual authenticator (public key only).
const PASSKEY: &str = r#"{"cred": {"cred": {"key": {"EC_EC2": {"x": "oFA-GR7nx9HSjileU8TlE0c7y_j_rtP28z3mbK9moEI", "y": "oJTeSxTTuF-2uaXFRP0ur3J2CLrUlQ4tw4Rrm2p58_s", "curve": "SECP256R1"}}, "type_": "ES256"}, "counter": 1, "cred_id": "X8G0qnAMd3M9Ds60dmqAUp00pIaI-UAh6EdVnHjPJTs", "extensions": {"appid": "NotRequested", "cred_props": {"Unsigned": {"rk": true}}, "cred_protect": "Ignored", "hmac_create_secret": "NotRequested"}, "transports": null, "attestation": {"data": "None", "metadata": "None"}, "backup_state": false, "user_verified": true, "backup_eligible": false, "attestation_format": "none", "registration_policy": "required"}}"#;

fn passkey() -> Passkey {
    serde_json::from_str(PASSKEY).unwrap()
}

/// Setup creates the first owner only: once any admin user exists it writes nothing.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres: see tests/test.env"]
async fn setup_creates_only_the_first_owner(db: PgPool) {
    assert!(!admin::any_user(&db).await.unwrap());
    let owner = Uuid::new_v4();
    let key = passkey();
    let created = admin::create_first_owner(&db, owner, "Owner", &key, "Laptop");
    assert!(created.await.unwrap());

    let again = admin::create_first_owner(&db, Uuid::new_v4(), "Other", &key, "Laptop");
    assert!(!again.await.unwrap());

    let users = admin::list_users(&db).await.unwrap();
    assert_eq!(users.len(), 1);
    assert_eq!((users[0].id, users[0].role), (owner, Role::Owner));
    assert_eq!(admin::credentials(&db, owner).await.unwrap().len(), 1);
}

/// Users manage only their own passkeys, and never remove their last one.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres: see tests/test.env"]
async fn passkeys_are_per_user_and_never_drop_to_zero(db: PgPool) {
    let (user, other) = (Uuid::new_v4(), Uuid::new_v4());
    for id in [user, other] {
        admin::create_user(&db, id, "Writer", Role::Editor, &passkey(), "Laptop")
            .await
            .unwrap();
    }
    let first = admin::list_passkeys(&db, user).await.unwrap()[0].id;

    assert_eq!(
        admin::remove_passkey(&db, user, first).await.unwrap(),
        Removal::LastPasskey
    );
    assert_eq!(
        admin::remove_passkey(&db, other, first).await.unwrap(),
        Removal::NotFound
    );
    assert!(
        !admin::rename_passkey(&db, other, first, "Mine now")
            .await
            .unwrap()
    );

    admin::add_passkey(&db, user, &passkey(), "Phone")
        .await
        .unwrap();
    assert!(
        admin::rename_passkey(&db, user, first, "Old laptop")
            .await
            .unwrap()
    );
    assert_eq!(
        admin::remove_passkey(&db, user, first).await.unwrap(),
        Removal::Removed
    );

    let left = admin::list_passkeys(&db, user).await.unwrap();
    assert_eq!(
        left.iter().map(|p| p.label.as_str()).collect::<Vec<_>>(),
        ["Phone"]
    );
    assert!(left[0].last_used_at.is_none());

    admin::record_use(&db, left[0].id, None).await.unwrap();
    let used = admin::list_passkeys(&db, user).await.unwrap();
    assert!(used[0].last_used_at.is_some());
    let stored = admin::credentials(&db, user).await.unwrap();
    assert_eq!(stored[0].credential.cred_id(), passkey().cred_id());
}

/// Disabling keeps the first `disabled_at`; enabling clears it.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs Postgres: see tests/test.env"]
async fn disabling_a_user_is_reversible(db: PgPool) {
    let id = Uuid::new_v4();
    admin::create_user(&db, id, "Writer", Role::Editor, &passkey(), "Laptop")
        .await
        .unwrap();

    assert!(admin::set_disabled(&db, id, true).await.unwrap());
    let disabled_at = admin::get_user(&db, id).await.unwrap().unwrap().disabled_at;
    assert!(disabled_at.is_some());
    assert!(admin::set_disabled(&db, id, true).await.unwrap());
    let user = admin::get_user(&db, id).await.unwrap().unwrap();
    assert_eq!(user.disabled_at, disabled_at);

    assert!(admin::set_disabled(&db, id, false).await.unwrap());
    assert!(
        !admin::get_user(&db, id)
            .await
            .unwrap()
            .unwrap()
            .is_disabled()
    );
    assert!(
        !admin::set_disabled(&db, Uuid::new_v4(), true)
            .await
            .unwrap()
    );
}
