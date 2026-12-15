use std::env;
use std::process::Command;

fn get_icon_script_part() -> String {
    if let Ok(exe_path) = env::current_exe() {
        if let Some(mut path) = exe_path.parent().map(|p| p.to_path_buf()) {
            if path.ends_with("Contents/MacOS") {
                path.pop();
                path.pop();
                path.push("Contents/Resources/Messauto.icns");

                if path.exists() {
                    return format!(
                        r#"with icon (POSIX file "{}")"#,
                        escape_applescript(&path.to_string_lossy())
                    );
                }
            }
        }
    }

    // Fallback: If not in a bundle or icon not found, return an empty string.
    // The system will then use the icon of the calling process (e.g., Terminal), which is a sensible default.
    "".to_string()
}

/// Escape backslashes and double quotes so interpolated text cannot break
/// out of the AppleScript string literals.
fn escape_applescript(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

pub fn dialog(title: &str, content: &str, true_button: &str, false_button: &str) -> bool {
    let icon_part = get_icon_script_part();

    let script = format!(
        r#"display dialog "{content}" with title "{title}" {icon_part} buttons {{"{false_button}", "{true_button}"}} default button "{true_button}" cancel button "{false_button}""#,
        title = escape_applescript(title),
        content = escape_applescript(content),
        true_button = escape_applescript(true_button),
        false_button = escape_applescript(false_button),
        icon_part = icon_part
    );

    let output = match Command::new("osascript").arg("-e").arg(&script).output() {
        Ok(output) => output,
        Err(e) => {
            log::error!("Failed to execute osascript: {}", e);
            return false;
        }
    };

    if output.status.success() {
        let button_pressed = String::from_utf8_lossy(&output.stdout);
        let button_text = button_pressed.trim();

        button_text.contains(true_button)
    } else {
        false
    }
}
