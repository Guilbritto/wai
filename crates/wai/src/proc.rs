//! Child processes with a deadline: output captured, optional stdin, killed when the time is up.

use std::io::{self, Read, Write as _};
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

/// Sends what comes through the pipe, part by part. Its end is not to be waited for: what the
/// child started may keep the pipe open, and on macOS so may any process wai started in the same
/// instant (a pipe is inherited until it is marked).
fn capture(pipe: Option<impl Read + Send + 'static>, limit: u64) -> mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let Some(pipe) = pipe else { return };
        let (mut pipe, mut part) = (pipe.take(limit), vec![0; 32 * 1024]);
        loop {
            match pipe.read(&mut part) {
                Ok(n @ 1..) if tx.send(part[..n].to_vec()).is_ok() => {}
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                // A read error leaves what came so far.
                _ => return,
            }
        }
    });
    rx
}

/// What an exited child printed: it is in the pipe already.
fn captured(parts: mpsc::Receiver<Vec<u8>>) -> Vec<u8> {
    let end = Instant::now() + CAPTURE_WAIT;
    let mut bytes = Vec::new();
    while let Ok(part) = parts.recv_timeout(end.saturating_duration_since(Instant::now())) {
        bytes.extend(part);
    }
    bytes
}

/// `Command::output` that ends with the child, whoever else holds its pipes.
pub(crate) fn output(cmd: &mut Command) -> io::Result<Output> {
    let Running {
        mut child,
        stdout,
        stderr,
        ..
    } = Running::start(cmd)?;
    Ok(Output {
        status: child.wait()?,
        stdout: captured(stdout),
        stderr: captured(stderr),
    })
}

/// A running child's stdout, read as it comes. Like `output`, it ends with the child.
pub(crate) struct Running {
    child: Child,
    stdout: mpsc::Receiver<Vec<u8>>,
    stderr: mpsc::Receiver<Vec<u8>>,
    part: io::Cursor<Vec<u8>>,
}

impl Running {
    pub(crate) fn start(cmd: &mut Command) -> io::Result<Self> {
        let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        Ok(Self {
            stdout: capture(child.stdout.take(), u64::MAX),
            stderr: capture(child.stderr.take(), u64::MAX),
            child,
            part: Default::default(),
        })
    }

    /// Once read to its end: how it ended, and its stderr.
    pub(crate) fn finish(mut self) -> io::Result<(std::process::ExitStatus, Vec<u8>)> {
        Ok((self.child.wait()?, captured(self.stderr)))
    }
}

impl Read for Running {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            let read = self.part.read(buf)?;
            if read > 0 || buf.is_empty() {
                return Ok(read);
            }
            // Asked before the wait, which then finds all that an exited child printed.
            let ended = self.child.try_wait()?.is_some();
            match self.stdout.recv_timeout(Duration::from_millis(200)) {
                Ok(part) => self.part = io::Cursor::new(part),
                Err(mpsc::RecvTimeoutError::Timeout) if !ended => {}
                Err(_) => return Ok(0),
            }
        }
    }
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
    let stdout = capture(child.stdout.take(), CAPTURE_BYTES);
    let stderr = capture(child.stderr.take(), CAPTURE_BYTES);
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
                let (out, err) = (captured(stdout), captured(stderr));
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
        stdout: captured(stdout),
        stderr: captured(stderr),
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

    /// What it printed is not lost, and the read ends long before the pipe does: here with what
    /// the child left running, as with a process that inherited the pipe by accident.
    #[test]
    fn a_pipe_someone_else_holds_does_not_hold_the_read() {
        let leaves_one = || {
            let mut cmd = Command::new("sh");
            cmd.args(["-c", "sleep 20 & echo one; echo two >&2"]);
            cmd
        };
        let start = Instant::now();
        let out = output(&mut leaves_one()).unwrap();
        assert_eq!((&*out.stdout, &*out.stderr), (&b"one\n"[..], &b"two\n"[..]));
        let out = run(leaves_one(), Duration::from_secs(10), None).unwrap();
        assert_eq!((&*out.stdout, &*out.stderr), (&b"one\n"[..], &b"two\n"[..]));
        let mut running = Running::start(&mut leaves_one()).unwrap();
        let mut text = String::new();
        running.read_to_string(&mut text).unwrap();
        assert_eq!(text, "one\n");
        let (status, stderr) = running.finish().unwrap();
        assert!(status.success());
        assert_eq!(stderr, b"two\n");
        assert!(start.elapsed() < Duration::from_secs(18), "{start:?}");
    }

    /// More than a pipe holds, with pauses: read to its end, in order.
    #[test]
    fn a_long_output_comes_whole() {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "seq 1 40000; sleep 0.5; seq 40001 80000; exit 4"]);
        let whole: String = (1..=80000).map(|n| format!("{n}\n")).collect();
        let out = output(&mut cmd).unwrap();
        assert_eq!(out.status.code(), Some(4));
        assert!(out.stdout == whole.as_bytes());
        let mut running = Running::start(&mut cmd).unwrap();
        let mut text = String::new();
        running.read_to_string(&mut text).unwrap();
        assert!(text == whole);
        assert_eq!(running.finish().unwrap().0.code(), Some(4));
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
