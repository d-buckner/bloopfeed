use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use bloopfeed_core::auth::hash_password;
use bloopfeed_core::config::Config;
use bloopfeed_server::runtime::{RuntimeFeedFetcher, RuntimeIoFactory};
use bloopfeed_server::catalog::{
    CachedCatalog, ItunesCatalog, PodcastCatalog, CATALOG_CACHE_TTL_SECS,
    CATALOG_DISCOVER_REFRESH_SECS, DISCOVER_CACHE_KEY,
};
use bloopfeed_server::models::OpenAiModelLister;
use bloopfeed_server::{build_router, cli, mcp, service, AppState, Clock, SystemClock, Worker};
use bloopfeed_store::Store;
use tokio::net::TcpListener;
use tracing::{error, info, warn};

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = args.first().map(String::as_str).unwrap_or("serve");
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    if command == "serve" {
        tracing_subscriber::fmt().with_env_filter(filter).init();
    } else {
        // MCP stdio and CLI commands write protocol data or JSON to stdout;
        // logs must not mix with it.
        tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_writer(std::io::stderr)
            .init();
    }
    if let Err(err) = dispatch(args).await {
        error!("fatal: {err}");
        std::process::exit(1);
    }
}

async fn dispatch(args: Vec<String>) -> Result<(), Box<dyn std::error::Error>> {
    let command = args.first().map(String::as_str).unwrap_or("serve");
    let rest: &[String] = args.get(1..).unwrap_or(&[]);
    match command {
        "serve" => run_serve().await,
        "migrate" => {
            let data_dir = cli::resolve_data_dir(None);
            tokio::fs::create_dir_all(&data_dir).await?;
            let _store = Store::connect(&data_dir.join("bloopfeed.db")).await?;
            info!("database migrations applied at {}", data_dir.display());
            Ok(())
        }
        "mcp" => mcp::run(rest).await,
        "help" => match rest.first() {
            Some(name) => cli::print_method(name)
                .map_err(|e| -> Box<dyn std::error::Error> { e.into() }),
            None => {
                cli::print_help();
                Ok(())
            }
        },
        name if service::find_method(name).is_some() => cli::run_method(name, rest).await,
        other => Err(format!("unknown command: {other}").into()),
    }
}

async fn run_serve() -> Result<(), Box<dyn std::error::Error>> {
    let env = cli::env_vars();
    let data_dir = cli::resolve_data_dir(None);
    tokio::fs::create_dir_all(&data_dir).await?;
    let store = Store::connect(&data_dir.join("bloopfeed.db")).await?;

    let stored_patch = store.get_setting("config").await?;
    let (config, locked) = Config::load(stored_patch.as_deref(), &env)?;
    if !locked.is_empty() {
        info!("environment-locked config fields: {}", locked.join(", "));
    }
    let config = Arc::new(RwLock::new(config));

    let auth_config = config.read().unwrap().clone();
    bootstrap_admin(&store, &env, &auth_config).await?;

    let fetch_timeout = config.read().unwrap().llm.timeout_secs.clamp(10, 120);
    let feed_fetcher = Arc::new(RuntimeFeedFetcher::new(fetch_timeout)?);
    let model_lister = Arc::new(
        OpenAiModelLister::new(10).map_err(|e| format!("model lister client: {e}"))?,
    );
    let web_dir = std::path::PathBuf::from(
        env.get("BLOOPFEED_WEB_DIR")
            .cloned()
            .unwrap_or_else(|| "web/build".to_string()),
    );
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);
    let catalog = Arc::new(CachedCatalog::new(
        Arc::new(
            ItunesCatalog::new(10).map_err(|e| format!("catalog client: {e}"))?,
        ),
        store.clone(),
        clock.clone(),
        chrono::Duration::seconds(CATALOG_CACHE_TTL_SECS),
    ));
    let needs_catalog_refresh = match store
        .catalog_search_fetched_at(DISCOVER_CACHE_KEY)
        .await?
    {
        Some(fetched_at) => {
            clock.now() - fetched_at > chrono::Duration::seconds(CATALOG_DISCOVER_REFRESH_SECS)
        }
        None => true,
    };
    if needs_catalog_refresh {
        match catalog.refresh_discover().await {
            Ok(items) => info!("refreshed discover catalog with {} shows", items.len()),
            Err(err) => warn!("discover catalog refresh failed: {err}"),
        }
    }
    {
        let catalog = catalog.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(
                    CATALOG_DISCOVER_REFRESH_SECS as u64,
                ))
                .await;
                match catalog.refresh_discover().await {
                    Ok(items) => info!("refreshed discover catalog with {} shows", items.len()),
                    Err(err) => warn!("discover catalog refresh failed: {err}"),
                }
            }
        });
    }
    let state = AppState {
        store: store.clone(),
        config: config.clone(),
        env,
        feed_fetcher,
        catalog,
        model_lister,
        web_dir: Some(web_dir),
        clock,
    };

    let io_factory = Arc::new(RuntimeIoFactory {
        store: store.clone(),
        config: config.clone(),
        data_dir: data_dir.clone(),
    });
    let worker = Arc::new(Worker::new(
        store.clone(),
        config.clone(),
        io_factory,
    ));
    {
        let worker = worker.clone();
        tokio::spawn(async move {
            loop {
                match worker.run_once(chrono::Utc::now()).await {
                    Ok(true) => continue,
                    Ok(false) => tokio::time::sleep(Duration::from_secs(2)).await,
                    Err(err) => {
                        error!("worker error: {err}");
                        tokio::time::sleep(Duration::from_secs(5)).await;
                    }
                }
            }
        });
    }

    {
        let state = state.clone();
        tokio::spawn(async move {
            loop {
                refresh_all_feeds(&state).await;
                let minutes = state
                    .config
                    .read()
                    .unwrap()
                    .processing
                    .feed_refresh_minutes
                    .max(1);
                tokio::time::sleep(Duration::from_secs(minutes as u64 * 60)).await;
            }
        });
    }

    let bind = config.read().unwrap().bind.clone();
    let listener = TcpListener::bind(&bind).await?;
    info!("bloopfeed listening on {bind}");
    let app = build_router(state);
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

async fn bootstrap_admin(
    store: &Store,
    env: &BTreeMap<String, String>,
    config: &Config,
) -> Result<(), Box<dyn std::error::Error>> {
    if store.get_admin().await?.is_some() {
        return Ok(());
    }
    let Some(password) = env.get("BLOOPFEED_ADMIN_PASSWORD").filter(|p| !p.is_empty()) else {
        if config.auth.required {
            warn!(
                "auth is required but no admin account exists; set BLOOPFEED_ADMIN_PASSWORD or configure SSO"
            );
        }
        return Ok(());
    };
    let hash = hash_password(password)?;
    store.set_admin(&config.auth.admin_username, &hash).await?;
    info!("created admin account {}", config.auth.admin_username);
    Ok(())
}

async fn refresh_all_feeds(state: &AppState) {
    let feeds = match state.store.list_feeds().await {
        Ok(feeds) => feeds,
        Err(err) => {
            error!("feed refresh list error: {err}");
            return;
        }
    };
    for feed in feeds {
        if let Err(err) = state.service().refresh_feed(feed.id).await {
            warn!("feed {} refresh failed: {err}", feed.id);
        }
    }
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
}
