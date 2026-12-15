use chrono::Local;
use rust_i18n::t;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub const DEFAULT_VERIFICATION_REGEX: &str = r"(?=[a-zA-Z0-9-]*[0-9])[a-zA-Z0-9-]{4,8}";

static CONFIG_MTIME_MS: AtomicU64 = AtomicU64::new(0);

pub struct LogTarget {
    file: Mutex<std::fs::File>,
}

impl LogTarget {
    pub fn new(file: std::fs::File) -> Self {
        Self {
            file: Mutex::new(file),
        }
    }
}

impl Write for LogTarget {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let stdout_result = io::stdout().write(buf);

        let file_result = {
            let mut file = self.file.lock().unwrap();
            file.write(buf)
        };

        stdout_result.or(file_result)
    }

    fn flush(&mut self) -> io::Result<()> {
        let stdout_result = io::stdout().flush();

        let file_result = {
            let mut file = self.file.lock().unwrap();
            file.flush()
        };

        stdout_result.or(file_result)
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Config {
    pub auto_paste: bool,
    pub auto_enter: bool,
    pub direct_input: bool,
    pub launch_at_login: bool,
    pub listen_email: bool,
    pub listen_message: bool,
    pub floating_window: bool,
    pub verification_keywords: Vec<String>,
    pub verification_regex: String,

    #[serde(default)]
    version: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            auto_paste: false,
            auto_enter: false,
            direct_input: false,
            launch_at_login: false,
            listen_email: true,
            listen_message: true,
            floating_window: true,
            verification_keywords: vec![
                "验证码".to_string(),
                "动态密码".to_string(),
                "验证".to_string(),
                "代码".to_string(),
                "verification code".to_string(),
                "captcha code".to_string(),
                "verification".to_string(),
                "captcha".to_string(),
                "code".to_string(),
                "인증".to_string(),
            ],
            verification_regex: DEFAULT_VERIFICATION_REGEX.to_string(),
            version: 1,
        }
    }
}

impl Config {
    pub fn get_config_path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_default()
            .join("messauto")
            .join("config.toml")
    }

    pub fn get_log_file_path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_default()
            .join("messauto")
            .join("logs")
            .join("app.log")
    }

    pub fn load() -> Result<Self, Box<dyn std::error::Error>> {
        let path = Self::get_config_path();

        if !path.exists() {
            let config = Self::default();
            config.save()?;
            log::info!("{}", t!("logging.created_initial_config"));
            return Ok(config);
        }

        let content = fs::read_to_string(&path)?;

        match toml::from_str::<Self>(&content) {
            Ok(mut config) => {
                // Only write the file back when a migration actually changed
                // something; unconditional re-saves here could clobber a
                // concurrent save from the tray.
                let needs_save = config.version < 1;
                config = Self::migrate_config(config);
                if needs_save {
                    config.save()?;
                }
                Ok(config)
            }
            Err(_) => {
                log::warn!("{}", t!("logging.migrating_legacy_config"));
                let config = Self::migrate_legacy_config(&content)?;
                config.save()?;
                Ok(config)
            }
        }
    }

    /// Reload config.toml into the shared instance when the file changed on
    /// disk (e.g. the user edited it via the Config menu). Cheap mtime check;
    /// full parse only when it actually changed.
    pub fn reload_if_changed(shared: &Arc<Mutex<Self>>) {
        let path = Self::get_config_path();
        let Ok(meta) = fs::metadata(&path) else {
            return;
        };
        let Ok(mtime) = meta.modified() else {
            return;
        };
        let stamp = mtime
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        if CONFIG_MTIME_MS.swap(stamp, Ordering::SeqCst) == stamp {
            return;
        }

        match Self::load() {
            Ok(loaded) => {
                *shared.lock().unwrap() = loaded;
                log::info!("{}", t!("logging.config_reloaded"));
            }
            Err(e) => {
                log::warn!("{}", t!("logging.failed_to_reload_config", error = e));
            }
        }
    }

    pub fn save(&self) -> Result<(), Box<dyn std::error::Error>> {
        let path = Self::get_config_path();
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, toml::to_string_pretty(self)?)?;
        Ok(())
    }

    fn migrate_config(mut config: Self) -> Self {
        if config.version < 1 {
            config.version = 1;
        }
        config
    }

    fn migrate_legacy_config(content: &str) -> Result<Self, Box<dyn std::error::Error>> {
        #[derive(Deserialize)]
        struct LegacyConfig {
            auto_paste: Option<bool>,
            auto_enter: Option<bool>,
            restore_clipboard: Option<bool>,
            launch_at_login: Option<bool>,
            listen_email: Option<bool>,
            listen_message: Option<bool>,
            floating_window: Option<bool>,
            verification_keywords: Option<Vec<String>>,
            verification_regex: Option<String>,
        }

        let legacy: LegacyConfig = toml::from_str(content)?;
        Ok(Self {
            auto_paste: legacy.auto_paste.unwrap_or_default(),
            auto_enter: legacy.auto_enter.unwrap_or_default(),
            direct_input: legacy.restore_clipboard.unwrap_or_default(),
            launch_at_login: legacy.launch_at_login.unwrap_or_default(),
            listen_email: legacy.listen_email.unwrap_or(true),
            listen_message: legacy.listen_message.unwrap_or(true),
            floating_window: legacy.floating_window.unwrap_or(true),
            verification_keywords: legacy.verification_keywords.unwrap_or_else(|| {
                vec![
                    "验证码".to_string(),
                    "动态密码".to_string(),
                    "验证".to_string(),
                    "代码".to_string(),
                    "verification code".to_string(),
                    "captcha code".to_string(),
                    "verification".to_string(),
                    "captcha".to_string(),
                    "code".to_string(),
                    "인증".to_string(),
                ]
            }),
            verification_regex: legacy
                .verification_regex
                .unwrap_or_else(|| DEFAULT_VERIFICATION_REGEX.to_string()),
            version: 1,
        })
    }

    pub fn init_logging() -> Result<(), Box<dyn std::error::Error>> {
        let log_dir = dirs::config_dir()
            .unwrap_or_default()
            .join("messauto")
            .join("logs");

        fs::create_dir_all(&log_dir)?;

        // Simple size-based rotation: keep one backup file when app.log grows too large.
        const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;
        let log_path = log_dir.join("app.log");
        if let Ok(meta) = fs::metadata(&log_path) {
            if meta.len() > MAX_LOG_BYTES {
                let _ = fs::rename(&log_path, log_dir.join("app.log.1"));
            }
        }

        let log_file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)?;

        env_logger::Builder::from_default_env()
            .filter_level(log::LevelFilter::Info)
            .target(env_logger::Target::Pipe(Box::new(LogTarget::new(log_file))))
            .format(|buf, record| {
                let local_time = Local::now();
                writeln!(
                    buf,
                    "[{} {} {}] {}",
                    local_time.format("%Y-%m-%d %H:%M:%S%.3f"),
                    record.level(),
                    record.target(),
                    record.args()
                )
            })
            .init();

        log::info!("{}", t!("logging.initialized"));
        Ok(())
    }
}
