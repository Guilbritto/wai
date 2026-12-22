//! Child processes with a deadline: output captured, optional stdin, killed when the time is up.

use std::io::{Read as _, Write as _};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Longest wait for the captured text once the child has exited.
const CAPTURE_WAIT: Duration = Duration::from_secs(2);
const CAPTURE_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug)]
pub(crate) enum RunError {
    Spawn(String),
    /// The output collected until the kill: stdout, then stderr.
    TimedOut(String),
    Cancelled,
}

/// "Timed out after 120s".
pub(crate) fn timed_out(timeout: Duration) -> String {
    format!("Timed out after {}s", timeout.as_secs())
}

/// "Timed out after 10m".
pub(crate) fn timed_out_minutes(timeout: Duration) -> String {
    format!("Timed out after {}m", timeout.as_secs() / 60)
}

/// Sends what the pipe holds when it closes. The receiver waits a bounded time: a grandchild may
/// keep the pipe open after the child exits.
fn capture(pipe: Option<impl std::io::Read + Send + 'static>) -> mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(pipe) = pipe {
            // A read error leaves what came so far.
            pipe.take(CAPTURE_BYTES).read_to_end(&mut bytes).ok();
        }
        tx.send(bytes).ok();
    });
    rx
}

/// Kills the child and, on macOS, its group: ssh or a hook it started dies with it.
fn kill(child: &mut Child) {
    #[cfg(target_os = "macos")]
    {
        let pid = rustix::process::Pid::from_child(child);
        let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
    }
    child.kill().ok();
}

/// Runs `cmd` with both outputs captured and `stdin` fed (null without it); kills it at `timeout`.
pub(crate) fn run(
    cmd: Command,
    timeout: Duration,
    stdin: Option<&[u8]>,
) -> Result<Output, RunError> {
    run_until(cmd, timeout, stdin, &AtomicBool::new(false))
}

/// `run`, and kills the child when `cancel` is set: `Cancelled`.
pub(crate) fn run_until(
    mut cmd: Command,
    timeout: Duration,
    stdin: Option<&[u8]>,
    cancel: &AtomicBool,
) -> Result<Output, RunError> {
    // Its own group, so the deadline reaches the processes it starts.
    #[cfg(target_os = "macos")]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    let mut child = cmd
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| RunError::Spawn(e.to_string()))?;
    if let (Some(bytes), Some(mut pipe)) = (stdin, child.stdin.take()) {
        let bytes = bytes.to_vec();
        // A child that exits without reading closes the pipe: the write error is its business.
        std::thread::spawn(move || pipe.write_all(&bytes).ok());
    }
    let (stdout, stderr) = (capture(child.stdout.take()), capture(child.stderr.take()));
    let bytes = |rx: mpsc::Receiver<Vec<u8>>| rx.recv_timeout(CAPTURE_WAIT).unwrap_or_default();
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if cancel.load(Ordering::Relaxed) => {
                kill(&mut child);
                child.wait().ok();
                return Err(RunError::Cancelled);
            }
            Ok(None) if Instant::now() >= deadline => {
                kill(&mut child);
                child.wait().ok();
                let (out, err) = (bytes(stdout), bytes(stderr));
                return Err(RunError::TimedOut(format!(
                    "{}{}",
                    String::from_utf8_lossy(&out),
                    String::from_utf8_lossy(&err)
                )));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(e) => {
                kill(&mut child);
                return Err(RunError::Spawn(e.to_string()));
            }
        }
    };
    Ok(Output {
        status,
        stdout: bytes(stdout),
        stderr: bytes(stderr),
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn cpr_run_feeds_stdin_and_captures_output() {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "cat; echo err >&2; exit 3"]);
        let out = run(cmd, Duration::from_secs(10), Some(b"hello")).unwrap();
        assert_eq!(out.stdout, b"hello");
        assert_eq!(out.stderr, b"err\n");
        assert_eq!(out.status.code(), Some(3));
    }

    #[test]
    fn cpr_run_kills_a_child_past_its_deadline() {
        let mut cmd = Command::new("sleep");
        cmd.arg("30");
        let start = Instant::now();
        let got = run(cmd, Duration::from_millis(200), None);
        assert!(matches!(got, Err(RunError::TimedOut(_))), "{got:?}");
        assert!(start.elapsed() < Duration::from_secs(10));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn cpr_run_kills_what_the_child_started() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("pid");
        let mut cmd = Command::new("sh");
        cmd.arg("-c")
            .arg(format!("sleep 30 & echo $! > '{}'; wait", file.display()));
        let got = run(cmd, Duration::from_millis(300), None);
        assert!(matches!(got, Err(RunError::TimedOut(_))), "{got:?}");
        let pid = std::fs::read_to_string(&file).unwrap();
        let alive = || {
            Command::new("kill")
                .args(["-0", pid.trim()])
                .stderr(Stdio::null())
                .status()
                .unwrap()
                .success()
        };
        let deadline = Instant::now() + Duration::from_secs(2);
        while alive() {
            assert!(
                Instant::now() < deadline,
                "the grandchild {pid} outlived the deadline"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn cpr_timed_out_reads_the_seconds() {
        assert_eq!(timed_out(Duration::from_secs(120)), "Timed out after 120s");
        assert_eq!(timed_out(Duration::from_secs(60)), "Timed out after 60s");
    }

    #[test]
    fn wt_run_until_stops_on_cancel() {
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            flag.store(true, Ordering::Relaxed);
        });
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "sleep 30"]);
        let start = Instant::now();
        let got = run_until(cmd, Duration::from_secs(30), None, &cancel);
        assert!(matches!(got, Err(RunError::Cancelled)), "{got:?}");
        assert!(start.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn wt_timed_out_keeps_the_output_so_far() {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "echo one; echo two >&2; exec sleep 30"]);
        let got = run(cmd, Duration::from_millis(500), None);
        let Err(RunError::TimedOut(text)) = got else {
            panic!("{got:?}");
        };
        assert_eq!(text, "one\ntwo\n");
    }

    #[test]
    fn wt_timed_out_reads_minutes() {
        assert_eq!(
            timed_out_minutes(Duration::from_secs(600)),
            "Timed out after 10m"
        );
    }
}
