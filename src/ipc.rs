pub fn parse_args() -> Option<(String, String)> {
    let args: Vec<String> = std::env::args().collect();

    if args.len() >= 4 && args[1] == "--floating-window" {
        Some((args[2].clone(), args[3].clone()))
    } else {
        None
    }
}

fn spawn_and_reap(mut command: std::process::Command) -> std::io::Result<u32> {
    let mut child = command.spawn()?;
    let pid = child.id();

    let spawn_result = std::thread::Builder::new()
        .name(format!("reap-child-{}", pid))
        .spawn(move || match child.wait() {
            Ok(status) => log::debug!("Child process {} exited with status: {}", pid, status),
            Err(e) => log::warn!("Failed to wait for child process {}: {}", pid, e),
        });

    if let Err(e) = spawn_result {
        log::warn!(
            "Failed to spawn reaper thread for child process {}: {}",
            pid,
            e
        );
    }

    Ok(pid)
}

pub fn spawn_floating_window(code: &str, source: &str) -> std::io::Result<u32> {
    let mut command = std::process::Command::new(std::env::current_exe()?);
    command.arg("--floating-window").arg(code).arg(source);
    spawn_and_reap(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn test_spawn_and_reap_prevents_zombies() {
        use std::collections::HashSet;
        use std::time::{Duration, Instant};

        let my_pid = std::process::id();
        let mut spawned_pids = HashSet::new();

        for _ in 0..5 {
            let mut command = std::process::Command::new("sh");
            command.args(["-c", "exit 0"]);
            let pid = spawn_and_reap(command).expect("failed to spawn test child");
            spawned_pids.insert(pid);
        }

        let deadline = Instant::now() + Duration::from_secs(2);
        let mut remaining = Vec::new();

        loop {
            let output = std::process::Command::new("ps")
                .args(["-axo", "pid=,ppid=,stat="])
                .output()
                .expect("failed to run ps");
            assert!(output.status.success(), "ps exited with non-zero status");

            let stdout = String::from_utf8_lossy(&output.stdout);
            remaining.clear();

            for line in stdout.lines() {
                let mut parts = line.split_whitespace();
                let (Some(pid_s), Some(ppid_s), Some(stat)) =
                    (parts.next(), parts.next(), parts.next())
                else {
                    continue;
                };
                if let (Ok(pid), Ok(ppid)) = (pid_s.parse::<u32>(), ppid_s.parse::<u32>()) {
                    if ppid == my_pid && spawned_pids.contains(&pid) {
                        remaining.push(format!("pid={} ppid={} stat={}", pid, ppid, stat));
                    }
                }
            }

            if remaining.is_empty() || Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }

        assert!(
            remaining.is_empty(),
            "spawned child processes were not reaped: {:?}",
            remaining
        );
    }

    #[test]
    fn test_spawn_and_reap_propagates_spawn_error() {
        let command = std::process::Command::new("/nonexistent-messauto-test-binary");
        assert!(spawn_and_reap(command).is_err());
    }
}
