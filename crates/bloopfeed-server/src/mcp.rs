//! MCP server on stdio. Tools are generated from the service method
//! registry, so every service method is an MCP tool with no extra code.
//! The server runs locally against the local database; there is no auth.


use rmcp::handler::server::ServerHandler;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ErrorCode,
    ListToolsResult, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::RoleServer;
use serde_json::Value;

use crate::cli;
use crate::service::{self, Service};

pub struct BloopfeedMcp {
    service: Service,
}

impl BloopfeedMcp {
    pub fn new(service: Service) -> Self {
        Self { service }
    }
}

/// Builds MCP tool definitions from the registry.
pub fn tool_definitions() -> Vec<Tool> {
    service::method_registry()
        .iter()
        .map(|method| {
            Tool::new(
                method.name,
                method.description,
                method
                    .input_schema
                    .as_object()
                    .cloned()
                    .unwrap_or_default(),
            )
        })
        .collect()
}

/// Dispatches one tool call. Tool-level failures come back as `is_error`
/// results so the client can read the message; only protocol-level problems
/// return `Err`.
pub async fn invoke_tool(service: &Service, name: &str, arguments: Value) -> CallToolResult {
    match service::call_method(service, name, arguments).await {
        Ok(result) => match serde_json::to_string_pretty(&result) {
            Ok(text) => CallToolResult::success(vec![ContentBlock::text(text)]),
            Err(err) => CallToolResult::error(vec![ContentBlock::text(format!(
                "result serialization failed: {err}"
            ))]),
        },
        Err(err) => CallToolResult::error(vec![ContentBlock::text(err.to_string())]),
    }
}

impl ServerHandler for BloopfeedMcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::default()
    }

    async fn list_tools(
        &self,
        _request: Option<rmcp::model::PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, rmcp::ErrorData> {
        Ok(ListToolsResult {
            tools: tool_definitions(),
            ..Default::default()
        })
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, rmcp::ErrorData> {
        if service::find_method(&request.name).is_none() {
            return Err(rmcp::ErrorData::new(
                ErrorCode::METHOD_NOT_FOUND,
                format!("unknown tool: {}", request.name),
                None,
            ));
        }
        let arguments = request
            .arguments
            .map(Value::Object)
            .unwrap_or_else(|| serde_json::json!({}));
        Ok(invoke_tool(&self.service, &request.name, arguments).await.into())
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        tool_definitions().into_iter().find(|tool| tool.name == name)
    }
}

/// Runs the MCP server on stdio until the client disconnects.
pub async fn run(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let (data_dir, _rest) = cli::split_data_dir(args);
    let env = cli::env_vars();
    let data_dir = cli::resolve_data_dir(data_dir);
    let (_store, _config, service) = service::connect(&data_dir, &env).await?;
    let server = BloopfeedMcp::new(service);
    let transport = rmcp::transport::io::stdio();
    let running = rmcp::service::serve_server(server, transport).await?;
    running.waiting().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

    use async_trait::async_trait;
    use bloopfeed_core::config::Config;
    use bloopfeed_core::feed::EpisodeInput;
    use bloopfeed_core::rss::ParsedFeed;
    use crate::{Clock, FeedFetcher, FetchedFeed};
    use bloopfeed_store::Store;
    use chrono::{DateTime, TimeZone, Utc};

    #[derive(Clone)]
    struct FixedClock;

    impl Clock for FixedClock {
        fn now(&self) -> DateTime<Utc> {
            Utc.timestamp_opt(1_700_000_000, 0).unwrap()
        }
    }

    #[derive(Default)]
    struct OneFeedFetcher;

    #[async_trait]
    impl FeedFetcher for OneFeedFetcher {
        async fn fetch(
            &self,
            _url: &str,
            _etag: Option<&str>,
            _last_modified: Option<&str>,
        ) -> Result<FetchedFeed, String> {
            Ok(FetchedFeed {
                not_modified: false,
                feed: Some(ParsedFeed {
                    title: "MCP Show".to_string(),
                    description: None,
                    author: None,
                    image_url: None,
                    language: None,
                    episodes: vec![EpisodeInput {
                        guid: "g1".to_string(),
                        download_url: "https://cdn/g1.mp3".to_string(),
                        title: "One".to_string(),
                        description: None,
                        release_date: Some(
                            Utc.with_ymd_and_hms(2024, 1, 1, 12, 0, 0).unwrap(),
                        ),
                        duration_secs: Some(60.0),
                        image_url: None,
                        season: None,
                        episode_number: None,
                    }],
                }),
                etag: None,
                last_modified: None,
            })
        }
    }

    async fn test_service() -> Service {
        Service::new(
            Store::connect_in_memory().await.unwrap(),
            Arc::new(RwLock::new(Config::default())),
            BTreeMap::new(),
            Arc::new(OneFeedFetcher),
            Arc::new(FixedClock),
        )
    }

    #[tokio::test]
    async fn tools_mirror_the_registry() {
        let tools = tool_definitions();
        let registry = service::method_registry();
        assert_eq!(tools.len(), registry.len());
        for (tool, method) in tools.iter().zip(registry) {
            assert_eq!(tool.name, method.name);
            assert_eq!(tool.description.as_deref(), Some(method.description));
            assert_eq!(tool.input_schema["type"], "object");
        }
    }

    #[tokio::test]
    async fn invoke_tool_returns_json_results() {
        let service = test_service().await;
        let added = invoke_tool(&service, "add_feed", serde_json::json!({"rss_url": "https://up/rss"})).await;
        assert!(!added.is_error.unwrap_or(false));
        let text = added.content[0].as_text().unwrap().text.clone();
        let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed["created"], true);
        assert_eq!(parsed["feed"]["title"], "MCP Show");

        let listed = invoke_tool(&service, "list_feeds", serde_json::json!({})).await;
        assert!(!listed.is_error.unwrap_or(false));
        let text = listed.content[0].as_text().unwrap().text.clone();
        let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed["feeds"].as_array().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn invoke_tool_reports_failures_as_results() {
        let service = test_service().await;
        let failed = invoke_tool(&service, "refresh_feed", serde_json::json!({"id": 99})).await;
        assert!(failed.is_error.unwrap_or(false));
        let bad_args = invoke_tool(&service, "add_feed", serde_json::json!({})).await;
        assert!(bad_args.is_error.unwrap_or(false));
    }
}