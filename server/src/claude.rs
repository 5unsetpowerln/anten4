//! Runs the `claude` CLI non-interactively and turns its stream-json output
//! into text and tool events.

use std::path::Path;
use std::process::Stdio;

use anyhow::{Context, bail};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

use crate::config::ClaudeConfig;
use crate::usage::{Meter, PlanWindow, Tokens};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaudeEvent {
    Text(String),
    Tool { name: String, input: String },
    /// The tokens of the run so far, updated as each API request starts and ends.
    /// The run's record comes from its result, as before.
    Usage(Tokens),
}

pub struct Outcome {
    /// Every text block of the main conversation as streamed, messages separated by a blank line.
    pub streamed: String,
    /// The final answer reported by the CLI.
    pub result: String,
}

const MAX_TOOL_INPUT_CHARS: usize = 200;

pub async fn run(
    config: &ClaudeConfig,
    cwd: &Path,
    args: &[&str],
    env: &[(&str, &str)],
    prompt: &str,
    meter: &Meter<'_>,
    mut on_event: impl FnMut(ClaudeEvent),
) -> anyhow::Result<Outcome> {
    let mut child = Command::new(&config.bin)
        .current_dir(cwd)
        .args(["-p", "--output-format", "stream-json", "--verbose", "--include-partial-messages"])
        .args(args)
        // Without an API key the CLI uses the logged-in subscription, never the paid API.
        .env_remove("ANTHROPIC_API_KEY")
        .envs(env.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .with_context(|| format!("starting {}", config.bin.display()))?;

    let mut stdin = child.stdin.take().expect("stdin is piped");
    let prompt = prompt.to_owned();
    // Written concurrently so a large prompt cannot deadlock against unread stdout.
    let writer = tokio::spawn(async move {
        stdin.write_all(prompt.as_bytes()).await?;
        stdin.shutdown().await
    });
    let mut stderr = child.stderr.take().expect("stderr is piped");
    let stderr_reader = tokio::spawn(async move {
        let mut buf = String::new();
        let _ = stderr.read_to_string(&mut buf).await;
        buf
    });
    let mut lines = BufReader::new(child.stdout.take().expect("stdout is piped")).lines();

    let mut streamed = String::new();
    let mut requests = Requests::default();
    let mut result: Option<Result<String, String>> = None;
    let read_all = async {
        while let Some(line) = lines.next_line().await? {
            let Ok(event) = serde_json::from_str::<Value>(&line) else { continue };
            // Events of subagents carry the id of the tool call that started them.
            if !event["parent_tool_use_id"].is_null() {
                continue;
            }
            match event["type"].as_str() {
                Some("stream_event") => {
                    handle_stream_event(&event["event"], &mut streamed, &mut requests, &mut on_event)
                }
                Some("assistant") => {
                    for block in event["message"]["content"].as_array().into_iter().flatten() {
                        if block["type"] == "tool_use" {
                            on_event(ClaudeEvent::Tool {
                                name: block["name"].as_str().unwrap_or_default().to_owned(),
                                input: summarize_tool_input(&block["input"]),
                            });
                        }
                    }
                }
                Some("rate_limit_event") => meter.plan_observed(&plan_windows(&event["rate_limit_info"])),
                Some("result") => {
                    // A failed run reports what it used too.
                    meter.run_finished(&model_usage(&event["modelUsage"]));
                    let text = event["result"].as_str().unwrap_or_default().to_owned();
                    result = Some(if event["is_error"].as_bool() == Some(true) {
                        Err(if text.is_empty() { event["subtype"].to_string() } else { text })
                    } else {
                        Ok(text)
                    });
                }
                _ => {}
            }
        }
        anyhow::Ok(())
    };
    if tokio::time::timeout(config.timeout(), read_all).await.is_err() {
        child.kill().await?;
        bail!("claude did not finish within {} minutes", config.timeout_minutes);
    }
    let status = child.wait().await?;
    writer.await?.context("writing the prompt to claude")?;
    let stderr = stderr_reader.await?;
    match result {
        Some(Ok(result)) => Ok(Outcome { streamed, result }),
        Some(Err(message)) => bail!("claude reported an error: {message}"),
        None => bail!("claude exited ({status}) without a result: {}", stderr.trim()),
    }
}

/// Tokens per model from a result's `modelUsage`.
fn model_usage(model_usage: &Value) -> Vec<(String, Tokens)> {
    let count = |usage: &Value, key: &str| usage[key].as_i64().unwrap_or(0);
    model_usage
        .as_object()
        .into_iter()
        .flatten()
        .map(|(model, usage)| {
            let tokens = Tokens {
                input: count(usage, "inputTokens"),
                output: count(usage, "outputTokens"),
                cache_creation: count(usage, "cacheCreationInputTokens"),
                cache_read: count(usage, "cacheReadInputTokens"),
            };
            (model.clone(), tokens)
        })
        .collect()
}

/// The plan's usage windows from a `rate_limit_event`'s `rate_limit_info`; windows it cannot read are skipped.
fn plan_windows(info: &Value) -> Vec<PlanWindow> {
    let observed_at = chrono::Utc::now();
    info["unifiedWindows"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(name, window)| {
            Some(PlanWindow {
                name: name.clone(),
                utilization: window["utilization"].as_f64()?,
                resets_at: chrono::DateTime::from_timestamp(window["resetsAt"].as_i64()?, 0)?,
                status: window["status"].as_str()?.to_owned(),
                observed_at,
            })
        })
        .collect()
}

/// The tokens of the API requests of a run: each request reports its usage when it starts
/// (`message_start`) and its final usage when it ends (`message_delta`).
#[derive(Default)]
struct Requests {
    finished: Tokens,
    current: Tokens,
}

impl Requests {
    fn update(&mut self, usage: &Value, on_event: &mut impl FnMut(ClaudeEvent)) {
        let count = |key: &str| usage[key].as_i64().unwrap_or(0);
        self.current = Tokens {
            input: count("input_tokens"),
            output: count("output_tokens"),
            cache_creation: count("cache_creation_input_tokens"),
            cache_read: count("cache_read_input_tokens"),
        };
        let mut total = self.finished.clone();
        total.add(&self.current);
        on_event(ClaudeEvent::Usage(total));
    }

    fn finish(&mut self) {
        let current = std::mem::take(&mut self.current);
        self.finished.add(&current);
    }
}

fn handle_stream_event(
    event: &Value,
    streamed: &mut String,
    requests: &mut Requests,
    on_event: &mut impl FnMut(ClaudeEvent),
) {
    match event["type"].as_str() {
        Some("message_start") => {
            if !streamed.is_empty() {
                streamed.push_str("\n\n");
                on_event(ClaudeEvent::Text("\n\n".into()));
            }
            requests.update(&event["message"]["usage"], on_event);
        }
        Some("message_delta") => requests.update(&event["usage"], on_event),
        Some("message_stop") => requests.finish(),
        Some("content_block_delta") if event["delta"]["type"] == "text_delta" => {
            let text = event["delta"]["text"].as_str().unwrap_or_default();
            streamed.push_str(text);
            on_event(ClaudeEvent::Text(text.to_owned()));
        }
        _ => {}
    }
}

/// Picks the most telling argument of a tool call, e.g. the command of Bash or the query of WebSearch.
fn summarize_tool_input(input: &Value) -> String {
    let text = ["command", "query", "url", "file_path", "pattern", "description", "prompt"]
        .iter()
        .find_map(|key| input[key].as_str())
        .map(str::to_owned)
        .unwrap_or_else(|| input.to_string());
    match text.char_indices().nth(MAX_TOOL_INPUT_CHARS) {
        Some((end, _)) => format!("{}...", &text[..end]),
        None => text,
    }
}
