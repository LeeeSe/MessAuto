use log::{debug, error, info, warn};
use notify::{EventKind, RecursiveMode};
use rust_i18n::t;
use std::env;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use super::watcher::FileProcessor;
use crate::config::Config;
use crate::delivery;
use crate::parser;
use crate::permissions;

static LAST_PROCESSED_ROWID: Mutex<i64> = Mutex::new(0);

#[derive(serde::Deserialize)]
struct MessageRow {
    rowid: i64,
    text: Option<String>,
}

#[derive(Clone)]
pub struct MessageProcessor {
    config: Arc<Mutex<Config>>,
}

impl MessageProcessor {
    pub fn new(config: Arc<Mutex<Config>>) -> Self {
        if let Ok(rowid) = Self::get_latest_message_rowid() {
            let mut last_processed = LAST_PROCESSED_ROWID.lock().unwrap();
            *last_processed = rowid;
            info!("Initialized last processed ROWID to {}", rowid);
        }

        Self { config }
    }

    // 获取数据库中最新的消息ROWID
    fn get_latest_message_rowid() -> Result<i64, Box<dyn std::error::Error + Send + Sync>> {
        let home_dir = env::var("HOME")?;
        let db_path = PathBuf::from(&home_dir).join("Library/Messages/chat.db");

        let output = std::process::Command::new("sqlite3")
            .arg(db_path.to_str().unwrap())
            .arg("SELECT MAX(ROWID) FROM message;")
            .output()?;

        if output.status.success() {
            let output_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !output_str.is_empty() {
                return Ok(output_str.parse()?);
            }
        }

        Ok(0)
    }
}

impl FileProcessor for MessageProcessor {
    fn get_watch_path(&self) -> PathBuf {
        let home_dir = env::var("HOME").expect("Failed to get HOME directory");
        PathBuf::from(&home_dir).join("Library/Messages/NickNameCache")
    }

    fn get_file_pattern(&self) -> &str {
        ".db"
    }

    fn get_recursive_mode(&self) -> RecursiveMode {
        RecursiveMode::Recursive
    }

    fn process_file(
        &self,
        _path: &Path,
        event_kind: &EventKind,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        debug!("process_file_event_kind: {:?}", event_kind);
        if event_kind
            != &EventKind::Modify(notify::event::ModifyKind::Metadata(
                notify::event::MetadataKind::Any,
            ))
        {
            return Ok(());
        }

        debug!("NickNameCache file change detected, possible new message");

        let home_dir = env::var("HOME")?;
        let db_path = PathBuf::from(&home_dir).join("Library/Messages/chat.db");
        debug!("Using database: {:?}", db_path);

        let last_rowid;
        {
            let last_processed = LAST_PROCESSED_ROWID.lock().unwrap();
            last_rowid = *last_processed;
            debug!("Last processed ROWID: {}", last_rowid);
        }

        // Read oldest-first so a burst of more than LIMIT new messages is
        // drained across successive events instead of being skipped: the
        // ROWID only advances to the last row actually processed.
        let sql = format!(
            "SELECT m.ROWID AS rowid, m.text AS text
             FROM message m
             WHERE m.ROWID > {}
             ORDER BY m.ROWID ASC
             LIMIT 10;",
            last_rowid
        );
        debug!("SQL query: {}", sql);

        // -json keeps message text (which may contain '|' or newlines) intact
        let output = std::process::Command::new("sqlite3")
            .arg("-json")
            .arg(db_path.to_str().unwrap())
            .arg(sql)
            .output()?;

        if output.status.success() {
            let output_str = String::from_utf8_lossy(&output.stdout);
            debug!("SQLite output: {}", output_str);

            let trimmed = output_str.trim();
            if trimmed.is_empty() {
                debug!("No new messages found");
                return Ok(());
            }

            let rows: Vec<MessageRow> = match serde_json::from_str(trimmed) {
                Ok(rows) => rows,
                Err(e) => {
                    error!("Failed to parse sqlite JSON output: {}", e);
                    return Ok(());
                }
            };
            debug!("Parsed {} messages", rows.len());

            Config::reload_if_changed(&self.config);
            let max_rowid = rows.iter().map(|row| row.rowid).max();

            for row in &rows {
                let Some(text) = row.text.as_deref() else {
                    continue;
                };
                debug!("Processing message {}: {}", row.rowid, text);

                let config = self.config.lock().unwrap().clone();

                if let Some(code) = parser::extract_verification_code(
                    text,
                    &config.verification_keywords,
                    &config.verification_regex,
                ) {
                    info!("{}", t!("monitor.found_verification_code_message", code = code));
                    delivery::deliver_code(&code, "iMessage", &config);
                } else {
                    debug!("No verification code found in message {}", row.rowid);
                }
            }

            if let Some(max_rowid) = max_rowid {
                debug!("Updating last processed ROWID to {}", max_rowid);
                let mut last_processed = LAST_PROCESSED_ROWID.lock().unwrap();
                *last_processed = max_rowid;
            }
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr);
            error!("Error executing SQLite query: {}", stderr);
            debug!("Command status: {:?}", output.status);

            // Check if this is a permission error and show permission dialog if needed
            if stderr.contains("attempt to write a readonly database")
                || stderr.contains("permission denied")
                || stderr.contains("unable to open database")
            {
                warn!("Permission error detected when accessing Messages database");
                if !permissions::check_full_disk_access() {
                    permissions::show_permission_dialog();
                }
            }
        }

        Ok(())
    }
}
