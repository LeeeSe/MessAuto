use crate::clipboard;
use crate::config::Config;
use crate::ipc;
use log::{error, info};
use rust_i18n::t;

/// Deliver an extracted verification code according to the user's config:
/// floating window takes precedence, then direct input (no clipboard),
/// otherwise clipboard copy with optional auto paste / auto enter.
pub fn deliver_code(code: &str, source: &str, config: &Config) {
    if config.floating_window {
        match ipc::spawn_floating_window(code, source) {
            Ok(_) => info!("{}", t!("monitor.floating_window_spawned")),
            Err(e) => {
                error!("{}", t!("monitor.failed_to_spawn_floating_window", error = e));
            }
        }
        return;
    }

    if config.direct_input {
        if let Err(e) = clipboard::auto_paste(true, code) {
            error!("{}", t!("monitor.failed_to_direct_input", error = e));
            return;
        }
        info!("{}", t!("monitor.direct_input_verification_code", code = code));
        press_enter_if_enabled(config);
        return;
    }

    if let Err(e) = clipboard::copy_to_clipboard(code) {
        error!("{}", t!("monitor.failed_to_copy_to_clipboard", error = e));
        return;
    }
    info!("{}", t!("monitor.auto_copied_to_clipboard", code = code));

    if config.auto_paste {
        if let Err(e) = clipboard::auto_paste(false, code) {
            error!("{}", t!("monitor.failed_to_auto_paste", error = e));
            return;
        }
        info!("{}", t!("monitor.auto_pasted_verification_code", code = code));
    }

    press_enter_if_enabled(config);
}

fn press_enter_if_enabled(config: &Config) {
    if !config.auto_enter {
        return;
    }

    if let Err(e) = clipboard::press_enter() {
        error!("{}", t!("monitor.failed_to_press_enter", error = e));
    } else {
        info!("{}", t!("monitor.auto_pressed_enter"));
    }
}
