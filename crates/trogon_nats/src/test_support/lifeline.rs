//! Ties a helper process to the life of the test process.
//!
//! The helper is `sh` with a piped stdin that the test process holds the write end of. The kernel
//! closes that pipe when the test process goes, for any reason including SIGKILL, and the script
//! reads that as its cue to clean up.

use std::ffi::OsStr;
use std::io;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// How long a lifeline may take to clean up once released.
const RELEASE_TIMEOUT: Duration = Duration::from_secs(10);

pub(super) struct Lifeline {
    child: Option<Child>,
}

impl Lifeline {
    /// Runs `script` under `sh -c` with `args` as `$1`, `$2`, and so on, and a stdin pipe held open.
    pub(super) fn spawn<I, S>(script: &str, args: I) -> io::Result<Self>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let child = Command::new("sh")
            .arg("-c")
            .arg(script)
            .arg("sh")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        Ok(Self { child: Some(child) })
    }

    /// Whether the helper has already exited.
    pub(super) fn exited(&mut self) -> bool {
        self.child
            .as_mut()
            .is_none_or(|child| !matches!(child.try_wait(), Ok(None)))
    }
}

impl Drop for Lifeline {
    fn drop(&mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };
        drop(child.stdin.take());
        let deadline = Instant::now() + RELEASE_TIMEOUT;
        while matches!(child.try_wait(), Ok(None)) {
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}
