//! Registry-driven CLI. Every service method becomes a command with no extra
//! code: `bloopfeed <method> --key value`. Arguments are parsed into one JSON
//! object and dispatched through the same registry the MCP server uses.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use crate::service;

/// Collects BLOOPFEED_* environment variables, the same way the server does.
pub fn env_vars() -> BTreeMap<String, String> {
    std::env::vars()
        .filter(|(key, _)| key.starts_with("BLOOPFEED_"))
        .collect()
}

/// Parses `--key value` pairs into a JSON object. Values that parse as JSON
/// (numbers, booleans, null, arrays, objects) are kept as JSON; everything
/// else becomes a string. `--json '<object>'` merges a whole object in.
/// Keys accept dashes or underscores (`--rss-url` and `--rss_url` match).
pub fn parse_args(args: &[String]) -> Result<Value, String> {
    let mut result = json!({});
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let Some(key) = arg.strip_prefix("--") else {
            return Err(format!("unexpected argument: {arg}"));
        };
        if key.is_empty() {
            return Err("empty argument name".to_string());
        }
        let key = key.replace('-', "_");
        let value = iter
            .next()
            .ok_or_else(|| format!("missing value for --{key}"))?;
        if key == "json" {
            let parsed: Value =
                serde_json::from_str(value).map_err(|e| format!("--json: {e}"))?;
            let Some(object) = parsed.as_object() else {
                return Err("--json expects an object".to_string());
            };
            let target = result
                .as_object_mut()
                .ok_or_else(|| "--json requires --json or --key arguments".to_string())?;
            for (k, v) in object {
                target.insert(k.replace('-', "_"), v.clone());
            }
            continue;
        }
        let parsed = serde_json::from_str::<Value>(value).unwrap_or_else(|_| json!(value));
        result
            .as_object_mut()
            .unwrap()
            .insert(key, parsed);
    }
    Ok(result)
}

/// Splits `--data-dir <path>` out of the argument list.
pub fn split_data_dir(args: &[String]) -> (Option<String>, Vec<String>) {
    let mut rest = Vec::new();
    let mut data_dir = None;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--data-dir" {
            if let Some(value) = iter.next() {
                data_dir = Some(value.clone());
                continue;
            }
        }
        rest.push(arg.clone());
    }
    (data_dir, rest)
}

pub fn print_help() {
    println!("usage: bloopfeed <command> [options]");
    println!();
    println!("commands:");
    println!("  serve             run the API, worker, and feed scheduler");
    println!("  migrate           apply database migrations and exit");
    println!("  mcp               run an MCP server on stdio");
    println!("  help [method]     list methods or show one method");
    println!();
    println!("service methods (the same code the HTTP API and MCP use):");
    for method in service::method_registry() {
        println!("  {:<24} {}", method.name, method.description);
    }
    println!();
    println!("method arguments: --key value pairs or --json '<object>'.");
    println!("JSON values are parsed (numbers, booleans); other values are strings.");
    println!("--data-dir <path> selects the database directory (default: BLOOPFEED_DATA_DIR or ./data).");
}

pub fn print_method(name: &str) -> Result<(), String> {
    let Some(method) = service::find_method(name) else {
        return Err(format!("unknown method: {name}"));
    };
    println!("{} — {}", method.name, method.description);
    println!("{}", serde_json::to_string_pretty(&method.input_schema).unwrap());
    Ok(())
}

/// Resolves the data directory: explicit override, then BLOOPFEED_DATA_DIR,
/// then ./data.
pub fn resolve_data_dir(override_dir: Option<String>) -> std::path::PathBuf {
    let default = std::env::var("BLOOPFEED_DATA_DIR").unwrap_or_else(|_| "./data".to_string());
    std::path::PathBuf::from(override_dir.unwrap_or(default))
}

pub async fn run_method(
    name: &str,
    args: &[String],
) -> Result<(), Box<dyn std::error::Error>> {
    let (data_dir, rest) = split_data_dir(args);
    let args = parse_args(&rest)?;
    let env = env_vars();
    let data_dir = resolve_data_dir(data_dir);
    let (_store, _config, service) = service::connect(&data_dir, &env).await?;
    let result = service::call_method(&service, name, args).await?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(pairs: &[&str]) -> Vec<String> {
        pairs.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parse_args_reads_typed_values() {
        let parsed = parse_args(&args(&[
            "--rss_url", "https://up/rss",
            "--id", "3",
            "--whitelisted", "true",
            "--limit", "5",
        ]))
        .unwrap();
        assert_eq!(parsed["rss_url"], "https://up/rss");
        assert_eq!(parsed["id"], 3);
        assert_eq!(parsed["whitelisted"], true);
        assert_eq!(parsed["limit"], 5);
    }

    #[test]
    fn parse_args_accepts_dashes_and_json_blob() {
        let parsed = parse_args(&args(&[
            "--feed-id", "2",
            "--json", r#"{"label": "lab", "nested": {"a": 1}}"#,
        ]))
        .unwrap();
        assert_eq!(parsed["feed_id"], 2);
        assert_eq!(parsed["label"], "lab");
        assert_eq!(parsed["nested"]["a"], 1);
    }

    #[test]
    fn parse_args_rejects_bad_input() {
        assert!(parse_args(&args(&["positionals not allowed"])).is_err());
        assert!(parse_args(&args(&["--id"])).is_err());
        assert!(parse_args(&args(&["--json", "not json"])).is_err());
        assert!(parse_args(&args(&["--json", "[1,2]"])).is_err());
    }

    #[test]
    fn split_data_dir_pulls_the_flag() {
        let (dir, rest) = split_data_dir(&args(&["--data-dir", "/tmp/x", "--id", "1"]));
        assert_eq!(dir.as_deref(), Some("/tmp/x"));
        assert_eq!(rest, args(&["--id", "1"]));
    }

    #[test]
    fn help_lists_every_method() {
        for method in service::method_registry() {
            assert!(print_method(method.name).is_ok());
        }
        assert!(print_method("nope").is_err());
    }
}