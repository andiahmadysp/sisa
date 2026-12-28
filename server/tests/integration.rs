use std::path::PathBuf;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use sisa_core::models::{AuthSession, Entry, SyncPayload, SyncResponse};
use sisa_server::auth::hash_token;
use sisa_server::db::{connect_and_migrate, create_user, import_history_sql, reset_password};
use sisa_server::routes::{AppState, build_router};
use tower::ServiceExt;

async fn setup_app() -> (axum::Router, sqlx::SqlitePool) {
    let pool = connect_and_migrate("sqlite::memory:").await.unwrap();
    let app = build_router(AppState::new(pool.clone()));
    (app, pool)
}

async fn login_token(app: &axum::Router, username: &str, password: &str) -> AuthSession {
    let req = Request::builder()
        .method("POST")
        .uri("/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            serde_json::json!({ "username": username, "password": password }).to_string(),
        ))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&body).unwrap()
}

#[tokio::test]
async fn auth_lockout_expired_token_and_sliding_expiry() {
    let (app, pool) = setup_app().await;
    create_user(&pool, "u1", "alice", "correct-horse-battery")
        .await
        .unwrap();

    // 5 failed logins block the account (429 on 6th attempt even with right password).
    for _ in 0..5 {
        let req = Request::builder()
            .method("POST")
            .uri("/auth/login")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::json!({ "username": "alice", "password": "wrong" }).to_string(),
            ))
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }

    let blocked_req = Request::builder()
        .method("POST")
        .uri("/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            serde_json::json!({ "username": "alice", "password": "correct-horse-battery" })
                .to_string(),
        ))
        .unwrap();
    let blocked_resp = app.clone().oneshot(blocked_req).await.unwrap();
    assert_eq!(blocked_resp.status(), StatusCode::TOO_MANY_REQUESTS);

    // Password reset clears lockout and allows login.
    reset_password(&pool, "alice", "new-strong-password")
        .await
        .unwrap();
    let session = login_token(&app, "alice", "new-strong-password").await;
    // Case-insensitive username lookup must work consistently with login_attempts.
    let _upper = login_token(&app, "Alice", "new-strong-password").await;

    // Case-insensitive duplicate usernames are rejected on create_user.
    assert!(
        create_user(&pool, "u1-dup", "Alice", "another-pass-123")
            .await
            .is_err()
    );

    // Security headers are present and auth responses disable caching.
    let login_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({ "username": "alice", "password": "new-strong-password" })
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(login_resp.status(), StatusCode::OK);
    assert_eq!(
        login_resp
            .headers()
            .get(header::X_CONTENT_TYPE_OPTIONS)
            .and_then(|v| v.to_str().ok()),
        Some("nosniff")
    );
    assert_eq!(
        login_resp
            .headers()
            .get(header::X_FRAME_OPTIONS)
            .and_then(|v| v.to_str().ok()),
        Some("DENY")
    );
    assert_eq!(
        login_resp
            .headers()
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some("no-store")
    );

    // Health check works.
    let health = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(health.status(), StatusCode::OK);

    // Force token expiry and verify rejection.
    let thash = hash_token(&session.token);
    sqlx::query(
        "UPDATE sessions SET expires_at = '2020-01-01T00:00:00.000Z' WHERE token_hash = ?1",
    )
    .bind(&thash)
    .execute(&pool)
    .await
    .unwrap();

    let expired_req = Request::builder()
        .method("POST")
        .uri("/sync")
        .header(header::AUTHORIZATION, format!("Bearer {}", session.token))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            serde_json::to_string(&SyncPayload {
                since_seq: 0,
                settings: None,
                period_settings: vec![],
                category_rules: vec![],
                entries: vec![],
                recurring_rules: vec![],
                no_spend_days: vec![],
            })
            .unwrap(),
        ))
        .unwrap();
    let expired_resp = app.clone().oneshot(expired_req).await.unwrap();
    assert_eq!(expired_resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn offline_sync_is_idempotent_lww_and_user_isolated() {
    let (app, pool) = setup_app().await;
    create_user(&pool, "u1", "alice", "pass-one-123")
        .await
        .unwrap();
    create_user(&pool, "u2", "bob", "pass-two-123")
        .await
        .unwrap();

    let alice = login_token(&app, "alice", "pass-one-123").await;
    let bob = login_token(&app, "bob", "pass-two-123").await;

    let entry = Entry {
        id: "entry-shared-id-check".to_string(),
        user_id: "u1".to_string(),
        name: "Kopi susu".to_string(),
        amount: 18_000,
        category_id: Some("coffee".to_string()),
        spent_on: "2026-12-17".to_string(),
        recurring_id: None,
        is_estimate: false,
        source: "text".to_string(),
        created_at: "2026-12-17T08:00:00.000Z".to_string(),
        updated_at: "2026-12-17T08:00:00.000Z".to_string(),
        deleted_at: None,
        excluded_from_stats: false,
    };

    let push = SyncPayload {
        since_seq: 0,
        settings: None,
        period_settings: vec![],
        category_rules: vec![],
        entries: vec![entry.clone()],
        recurring_rules: vec![],
        no_spend_days: vec![],
    };

    // Push twice (simulating network retry) -> entry arrives exactly once.
    for _ in 0..2 {
        let req = Request::builder()
            .method("POST")
            .uri("/sync")
            .header(header::AUTHORIZATION, format!("Bearer {}", alice.token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(serde_json::to_string(&push).unwrap()))
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM entries WHERE id = ?1")
        .bind(&entry.id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);

    // Bob cannot see Alice's entry or overwrite it.
    let mut hijack = entry.clone();
    hijack.user_id = "u2".to_string();
    hijack.amount = 999_999;
    hijack.updated_at = "2027-01-01T00:00:00.000Z".to_string();
    let bob_push = SyncPayload {
        since_seq: 0,
        settings: None,
        period_settings: vec![],
        category_rules: vec![],
        entries: vec![hijack],
        recurring_rules: vec![],
        no_spend_days: vec![],
    };
    let bob_req = Request::builder()
        .method("POST")
        .uri("/sync")
        .header(header::AUTHORIZATION, format!("Bearer {}", bob.token))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(serde_json::to_string(&bob_push).unwrap()))
        .unwrap();
    let bob_resp = app.clone().oneshot(bob_req).await.unwrap();
    assert_eq!(bob_resp.status(), StatusCode::OK);
    let bob_body: SyncResponse =
        serde_json::from_slice(&bob_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(bob_body.entries.is_empty());

    let amount: i64 = sqlx::query_scalar("SELECT amount FROM entries WHERE id = ?1")
        .bind(&entry.id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(amount, 18_000);

    // Older edit loses (LWW), newer soft delete wins.
    let mut older = entry.clone();
    older.amount = 50_000;
    older.updated_at = "2026-12-17T07:00:00.000Z".to_string();
    let mut newer_del = entry.clone();
    newer_del.updated_at = "2026-12-17T09:00:00.000Z".to_string();
    newer_del.deleted_at = Some("2026-12-17T09:00:00.000Z".to_string());

    let req = Request::builder()
        .method("POST")
        .uri("/sync")
        .header(header::AUTHORIZATION, format!("Bearer {}", alice.token))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            serde_json::to_string(&SyncPayload {
                since_seq: 0,
                settings: None,
                period_settings: vec![],
                category_rules: vec![],
                entries: vec![older, newer_del],
                recurring_rules: vec![],
                no_spend_days: vec![],
            })
            .unwrap(),
        ))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body: SyncResponse =
        serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let synced = body.entries.iter().find(|e| e.id == entry.id).unwrap();
    assert_eq!(synced.amount, 18_000);
    assert!(synced.deleted_at.is_some());

    // CSV export excludes deleted entry and includes header.
    let csv_req = Request::builder()
        .uri("/export.csv")
        .header(header::AUTHORIZATION, format!("Bearer {}", alice.token))
        .body(Body::empty())
        .unwrap();
    let csv_resp = app.clone().oneshot(csv_req).await.unwrap();
    assert_eq!(csv_resp.status(), StatusCode::OK);
    let csv_text = String::from_utf8(
        csv_resp
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(csv_text.starts_with("id,spent_on,name,amount"));
    assert!(!csv_text.contains("Kopi susu"));

    // Invalid category_id in a category_rule must NOT poison the sync batch with HTTP 500.
    let bad_rule_push = SyncPayload {
        since_seq: 0,
        settings: None,
        period_settings: vec![],
        category_rules: vec![sisa_core::models::CategoryRule {
            user_id: "u1".to_string(),
            keyword: "weird".to_string(),
            category_id: "nonexistent_category".to_string(),
            updated_at: "2026-12-27T10:00:00.000Z".to_string(),
        }],
        entries: vec![Entry {
            id: "formula-entry".to_string(),
            user_id: "u1".to_string(),
            name: "=SUM(1,2)".to_string(),
            amount: 10_000,
            category_id: Some("meal".to_string()),
            spent_on: "2026-12-27".to_string(),
            recurring_id: None,
            is_estimate: false,
            source: "text".to_string(),
            created_at: "2026-12-27T10:00:00.500Z".to_string(),
            updated_at: "2026-12-27T10:00:00.500Z".to_string(),
            deleted_at: None,
            excluded_from_stats: false,
        }],
        recurring_rules: vec![],
        no_spend_days: vec![],
    };
    let bad_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/sync")
                .header(header::AUTHORIZATION, format!("Bearer {}", alice.token))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(serde_json::to_string(&bad_rule_push).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_resp.status(), StatusCode::OK);

    // Whole-second older timestamp ("Z") must lose against newer millisecond timestamp (".500Z").
    let stale_z_push = SyncPayload {
        since_seq: 0,
        settings: None,
        period_settings: vec![],
        category_rules: vec![],
        entries: vec![Entry {
            id: "formula-entry".to_string(),
            user_id: "u1".to_string(),
            name: "Should lose".to_string(),
            amount: 99_000,
            category_id: Some("meal".to_string()),
            spent_on: "2026-12-27".to_string(),
            recurring_id: None,
            is_estimate: false,
            source: "text".to_string(),
            created_at: "2026-12-27T10:00:00Z".to_string(),
            updated_at: "2026-12-27T10:00:00Z".to_string(),
            deleted_at: None,
            excluded_from_stats: false,
        }],
        recurring_rules: vec![],
        no_spend_days: vec![],
    };
    let stale_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/sync")
                .header(header::AUTHORIZATION, format!("Bearer {}", alice.token))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(serde_json::to_string(&stale_z_push).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(stale_resp.status(), StatusCode::OK);
    let saved_amt: i64 =
        sqlx::query_scalar("SELECT amount FROM entries WHERE id = 'formula-entry'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(saved_amt, 10_000);

    // Export neutralizes spreadsheet formula injection.
    let csv_resp2 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/export.csv")
                .header(header::AUTHORIZATION, format!("Bearer {}", alice.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let csv_text2 = String::from_utf8(
        csv_resp2
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(csv_text2.contains("\"'=SUM(1,2)\""));
}

#[tokio::test]
async fn import_history_matches_prd_f12_counts() {
    let sql_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../docs/expense_history.sql");
    if !sql_path.exists() {
        eprintln!("Skipping F12 history import test: docs/expense_history.sql absent");
        return;
    }

    let (app, pool) = setup_app().await;
    let summary = import_history_sql(&pool, &sql_path).await.unwrap();
    assert_eq!(summary.entries, 504);
    assert_eq!(summary.total_amount, 62_129_575);
    assert_eq!(summary.bank_transactions, 822);
    assert_eq!(summary.category_rules, 19);
    assert_eq!(summary.excluded_entries, 16);

    // The dump is local and never committed, so take its owner from the data.
    let (user_id, username): (String, String) = sqlx::query_as(
        "SELECT id, username FROM users WHERE id = (SELECT user_id FROM entries LIMIT 1)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    reset_password(&pool, &username, "temp-test-password")
        .await
        .unwrap();
    let session = login_token(&app, &username, "temp-test-password").await;
    assert_eq!(session.user_id, user_id);
}
