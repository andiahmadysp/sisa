use std::net::SocketAddr;
use std::path::PathBuf;

use sisa_server::db;
use sisa_server::routes::{AppState, build_router};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let database_url =
        std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite://data/sisa.db".to_string());

    if let Some(path) = database_url.strip_prefix("sqlite://")
        && let Some(parent) = PathBuf::from(path).parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = std::fs::create_dir_all(parent);
    }

    let args: Vec<String> = std::env::args().skip(1).collect();
    let pool = db::connect_and_migrate(&database_url)
        .await
        .expect("connect and migrate database");

    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["migrate"] => {
            println!("Migrations applied.");
        }
        ["admin", "create-user", username, password] => {
            let trimmed = username.trim();
            db::create_user(&pool, trimmed, trimmed, password)
                .await
                .expect("create user");
            println!("User created.");
        }
        ["admin", "reset-password", username, password] => {
            db::reset_password(&pool, username, password)
                .await
                .expect("reset password");
            println!("Password updated.");
        }
        ["admin", "import-history", sql_path] => {
            let summary = db::import_history_sql(&pool, &PathBuf::from(sql_path))
                .await
                .expect("import history");
            println!(
                "Imported: {} entries (total Rp{}), {} bank rows, {} category rules, {} excluded.",
                summary.entries,
                summary.total_amount,
                summary.bank_transactions,
                summary.category_rules,
                summary.excluded_entries
            );
        }
        [] | ["serve"] => {
            let bind = std::env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".to_string());
            let addr: SocketAddr = bind.parse().expect("valid BIND_ADDR");
            let app = build_router(AppState::new(pool));
            let listener = tokio::net::TcpListener::bind(addr)
                .await
                .expect("bind listener");
            tracing::info!("sisa server listening on {addr}");
            axum::serve(listener, app)
                .with_graceful_shutdown(shutdown_signal())
                .await
                .expect("serve");
        }
        _ => {
            eprintln!(
                "Usage:\n  sisa_server [serve]\n  sisa_server migrate\n  sisa_server admin create-user <username> <password>\n  sisa_server admin reset-password <username> <password>\n  sisa_server admin import-history <path.sql>"
            );
            std::process::exit(2);
        }
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut sig) => {
                sig.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}
