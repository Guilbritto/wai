//! Child processes with a deadline: output captured, optional stdin, killed when the time is up.

use std::io::{Read as _, Write as _};
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Longest wait for the captured text once the child has exited.
const CAPTURE_WAIT: Duration = Duration::from_secs(2);
const CAPTURE_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug)]
pub(crate) enum RunError {
    Spawn(String),
    TimedOut,
}

/// "Timed out after 120s".
pub(crate) fn timed_out(timeout: Duration) -> String {
    format!("Timed out after {}s", timeout.as_secs())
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

/// Runs `cmd` with both outputs captured and `stdin` fed (null without it); kills it at `timeout`.
pub(crate) fn run(
    mut cmd: Command,
    timeout: Duration,
    stdin: Option<&[u8]>,
) -> Result<Output, RunError> {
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
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() >= deadline => {
                child.kill().ok();
                child.wait().ok();
                return Err(RunError::TimedOut);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => {
                child.kill().ok();
                return Err(RunError::Spawn(e.to_string()));
            }
        }
    };
    let bytes = |rx: mpsc::Receiver<Vec<u8>>| rx.recv_timeout(CAPTURE_WAIT).unwrap_or_default();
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
        assert!(matches!(got, Err(RunError::TimedOut)), "{got:?}");
        assert!(start.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn cpr_timed_out_reads_the_seconds() {
        assert_eq!(timed_out(Duration::from_secs(120)), "Timed out after 120s");
        assert_eq!(timed_out(Duration::from_secs(60)), "Timed out after 60s");
    }
}
