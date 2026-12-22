//! One run of a backend: the process, its output lines, its limits and its stop.
//!
//! The process gets its own process group, so a stop reaches everything it started. Stop
//! order: SIGINT (the backend ends its turn), then SIGKILL to the group after a grace time. A run
//! whose owner goes away (the [`Run`] is dropped, the runtime ends) kills the group too.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use serde_json::Value;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, Command};
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep_until, timeout};
use tokio_util::sync::{CancellationToken, DropGuard};

use crate::backend::{AiBackend, valid_model};
use crate::command::Program;
use crate::env::Env;
use crate::error::{AiError, FailKind};
use crate::task::{Answer, MAX_PROMPT_BYTES, Task};

/// What a run reports while it works. The last event is always [`Event::Finished`].
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The backend process started.
    Started,
    /// A piece of the answer as the model writes it. For a task with a schema it is a piece of
    /// JSON; Codex sends its answer in one piece at the end.
    Delta(String),
    /// The backend did something that is not answer text (it thinks, it starts a step).
    Activity,
    /// The tool calls one of its tools (a task with a workspace): its name and what it does
    /// ("curl -L … -o logo.png", an address), shortened.
    Tool {
        name: String,
        detail: String,
    },
    /// A tool call ended: whether it worked, and the start of its output, shortened.
    ToolDone {
        ok: bool,
        output: String,
    },
    /// The provider refused a request for a time and the backend waits, then tries again.
    Retrying {
        attempt: u32,
        max_attempts: Option<u32>,
        delay: Option<Duration>,
        reason: RetryReason,
    },
    Finished(Result<Answer, AiError>),
}

/// Why the backend tries again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetryReason {
    RateLimit,
    Overloaded,
    /// The connection to the provider broke or got no answer.
    Network,
    /// The provider had an error of its own.
    Server,
    Other,
}

/// A run in progress. Read its events with [`Run::next`], or wait for the answer with
/// [`Run::finish`]. Dropping it stops the run.
pub struct Run {
    events: mpsc::Receiver<Event>,
    stop: CancellationToken,
    _stop_on_drop: DropGuard,
    finished: bool,
}

/// Stops a run from another place (the UI's Stop button) while its owner waits on it.
#[derive(Debug, Clone)]
pub struct StopHandle(CancellationToken);

impl StopHandle {
    pub fn stop(&self) {
        self.0.cancel();
    }
}

impl Run {
    /// Starts `work` on the Tokio runtime. Must be called inside a runtime.
    pub(crate) fn start<F, Fut>(work: F) -> Run
    where
        F: FnOnce(CancellationToken, mpsc::Sender<Event>) -> Fut,
        Fut: Future<Output = Result<Answer, AiError>> + Send + 'static,
    {
        let (tx, rx) = mpsc::channel(256);
        let stop = CancellationToken::new();
        let work = work(stop.clone(), tx.clone());
        tokio::spawn(async move {
            let result = work.await;
            let _ = tx.send(Event::Finished(result)).await;
        });
        Run {
            events: rx,
            _stop_on_drop: stop.clone().drop_guard(),
            stop,
            finished: false,
        }
    }

    pub fn stop(&self) {
        self.stop.cancel();
    }

    pub fn stop_handle(&self) -> StopHandle {
        StopHandle(self.stop.clone())
    }

    /// The next event; `None` after [`Event::Finished`].
    pub async fn next(&mut self) -> Option<Event> {
        if self.finished {
            return None;
        }
        let event = self
            .events
            .recv()
            .await
            .unwrap_or(Event::Finished(Err(AiError::Failed(FailKind::ToolError))));
        if matches!(event, Event::Finished(_)) {
            self.finished = true;
        }
        Some(event)
    }

    /// Waits for the answer and skips the progress events.
    pub async fn finish(mut self) -> Result<Answer, AiError> {
        while let Some(event) = self.next().await {
            if let Event::Finished(result) = event {
                return result;
            }
        }
        Err(AiError::Failed(FailKind::ToolError))
    }
}

/// Sends a progress event without waiting: a slow reader loses progress, never the answer, and
/// a full channel never holds the process.
pub(crate) fn progress(events: &mpsc::Sender<Event>, event: Event) {
    let _ = events.try_send(event);
}

/// What a backend needs before it starts the process.
pub(crate) struct Prepared {
    pub program: Program,
    pub cwd: PathBuf,
    pub vars: Vec<(OsString, OsString)>,
    pub schema: String,
}

/// Checks the task and finds the backend.
pub(crate) fn prepare(env: &Env, backend: AiBackend, task: &Task) -> Result<Prepared, AiError> {
    if !task.schema.is_object()
        || task.prompt.len() > MAX_PROMPT_BYTES
        || task.model.as_deref().is_some_and(|m| !valid_model(m))
    {
        return Err(AiError::Failed(FailKind::BadTask));
    }
    let program = env.program(backend).map_err(|_| AiError::NotInstalled)?;
    let cwd = match &task.workspace {
        Some(folder) => folder.clone(),
        None => env.work_dir(backend).map_err(|e| {
            log::warn!("ai: {}: no working folder: {}", backend.id(), e.kind());
            AiError::Failed(FailKind::CouldNotStart)
        })?,
    };
    let schema =
        serde_json::to_string(&task.schema).map_err(|_| AiError::Failed(FailKind::BadTask))?;
    Ok(Prepared {
        vars: env.vars_for(&program),
        program,
        cwd,
        schema,
    })
}

/// One line of at most 300 characters.
pub(crate) fn shorten(text: &str) -> String {
    let line: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() > 300 {
        line.chars().take(299).chain(['…']).collect()
    } else {
        line
    }
}

/// One process start.
pub(crate) struct Launch {
    pub backend: AiBackend,
    pub program: Program,
    pub args: Vec<OsString>,
    pub stdin: Vec<u8>,
    pub cwd: PathBuf,
    pub vars: Vec<(OsString, OsString)>,
}

/// How a run ended for the backend's dialect.
pub(crate) struct End<'a> {
    pub exit: Option<ExitStatus>,
    pub stderr: &'a str,
}

/// What a dialect asks for when the run gave no answer.
#[derive(Debug, PartialEq)]
pub(crate) enum Finish {
    Error(AiError),
    /// Claude Code refused `--strict-mcp-config` because an administrator's MCP file exists:
    /// run again with every MCP tool denied instead.
    RetryWithoutStrictMcp,
}

impl From<AiError> for Finish {
    fn from(error: AiError) -> Finish {
        Finish::Error(error)
    }
}

/// A backend's output language: one JSON object per line.
pub(crate) trait Dialect: Send {
    /// Reads one line and adds the events it means.
    fn line(&mut self, value: Value, events: &mut Vec<Event>);
    /// After a line that announced a retry: how much longer the idle limit waits.
    fn take_idle_extension(&mut self) -> Option<Duration> {
        None
    }
    /// The answer JSON and the model, or why there is none.
    fn finish(self: Box<Self>, end: End<'_>) -> Result<(Value, Option<String>), Finish>;
}

pub(crate) const STDERR_TAIL: usize = 16 * 1024;
const STDERR_LOG: usize = 2000;
pub(crate) const EXIT_WAIT: Duration = Duration::from_secs(5);

/// Runs one process to its end and reads its lines through `dialect`.
pub(crate) async fn drive(
    launch: Launch,
    mut dialect: Box<dyn Dialect>,
    task: &Task,
    deadline: Instant,
    stop: &CancellationToken,
    events: &mpsc::Sender<Event>,
) -> Result<(Value, Option<String>), Finish> {
    let limits = task.limits;
    let backend = launch.backend;
    let mut child = spawn(&launch).await?;
    let mut group = Group::new(&child);

    // stdin is written beside the reads: a large prompt must not wait for a full stdout pipe.
    if let Some(mut stdin) = child.stdin.take() {
        let bytes = launch.stdin;
        tokio::spawn(async move {
            let _ = stdin.write_all(&bytes).await;
            let _ = stdin.shutdown().await;
        });
    }
    let stderr = child
        .stderr
        .take()
        .map(|err| tokio::spawn(read_tail(err, STDERR_TAIL)));
    let Some(stdout) = child.stdout.take() else {
        group.stop(&mut child, limits.stop_grace).await;
        return Err(AiError::Failed(FailKind::CouldNotStart).into());
    };

    let mut lines = Lines::new(stdout, limits.max_line, limits.max_output);
    let mut idle_deadline = Instant::now() + limits.idle;
    let mut pending = Vec::new();
    let mut skipped = 0usize;
    let read: Result<(), AiError> = loop {
        let next = tokio::select! {
            biased;
            _ = stop.cancelled() => break Err(AiError::Cancelled),
            _ = sleep_until(deadline) => break Err(AiError::Timeout { idle: false }),
            _ = sleep_until(idle_deadline) => break Err(AiError::Timeout { idle: true }),
            line = lines.next() => line,
        };
        let line = match next {
            Ok(Some(line)) => line,
            Ok(None) => break Ok(()),
            Err(LineError::TooLong) => break Err(AiError::Failed(FailKind::OutputTooLarge)),
            Err(LineError::Io) => break Err(AiError::Failed(FailKind::BadOutput)),
        };
        idle_deadline = Instant::now() + limits.idle;
        let line = line.trim_ascii();
        if line.is_empty() {
            continue;
        }
        // A line that is not an object is a notice of the backend, not part of the protocol.
        if line[0] != b'{' {
            skipped += 1;
            continue;
        }
        let Ok(value) = serde_json::from_slice::<Value>(line) else {
            break Err(AiError::Failed(FailKind::BadOutput));
        };
        dialect.line(value, &mut pending);
        for event in pending.drain(..) {
            progress(events, event);
        }
        if let Some(extra) = dialect.take_idle_extension() {
            idle_deadline = Instant::now() + limits.idle + extra;
        }
    };
    if skipped > 0 {
        log::debug!(
            "ai: {}: skipped {skipped} lines that are not JSON",
            backend.id()
        );
    }

    let exit = match read {
        Ok(()) => {
            let wait = EXIT_WAIT.min(deadline.saturating_duration_since(Instant::now()));
            match timeout(wait, child.wait()).await {
                Ok(Ok(status)) => {
                    group.kill_rest();
                    Some(status)
                }
                _ => {
                    group.stop(&mut child, limits.stop_grace).await;
                    None
                }
            }
        }
        Err(error) => {
            group.stop(&mut child, limits.stop_grace).await;
            log_stderr(backend, stderr).await;
            return Err(error.into());
        }
    };
    let stderr = log_stderr(backend, stderr).await;
    dialect.finish(End {
        exit,
        stderr: &stderr,
    })
}

pub(crate) async fn log_stderr(
    backend: AiBackend,
    task: Option<tokio::task::JoinHandle<String>>,
) -> String {
    let Some(mut task) = task else {
        return String::new();
    };
    // A child that the backend left behind can hold stderr open; the tail so far is enough.
    let text = match timeout(Duration::from_secs(1), &mut task).await {
        Ok(Ok(text)) => text,
        _ => {
            task.abort();
            String::new()
        }
    };
    if !text.trim().is_empty() {
        let start = text
            .char_indices()
            .rev()
            .nth(STDERR_LOG)
            .map_or(0, |(at, _)| at);
        log::debug!(
            "ai: {} stderr (end): {}",
            backend.id(),
            text[start..].trim()
        );
    }
    text
}

pub(crate) async fn spawn(launch: &Launch) -> Result<Child, AiError> {
    let mut command = Command::new(&launch.program.path);
    command
        .args(&launch.program.args)
        .args(&launch.args)
        .current_dir(&launch.cwd)
        .env_clear()
        .envs(launch.vars.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    own_group(&mut command);
    spawn_command(&mut command, launch.backend).await
}

async fn spawn_command(command: &mut Command, backend: AiBackend) -> Result<Child, AiError> {
    let mut tries = 0;
    loop {
        match command.spawn() {
            Ok(child) => return Ok(child),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(AiError::NotInstalled);
            }
            // A program file that another thread just wrote can be "busy" for a moment.
            Err(e) if e.raw_os_error() == Some(BUSY) && tries < 5 => {
                tries += 1;
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            Err(e) => {
                log::warn!("ai: {} did not start: {}", backend.id(), e.kind());
                return Err(AiError::Failed(FailKind::CouldNotStart));
            }
        }
    }
}

/// Runs a short command (`--version`, a sign-in check) and returns its exit code and stdout.
/// `None` when it did not start or did not end in time.
pub(crate) async fn run_short(
    backend: AiBackend,
    program: &Program,
    args: &[&str],
    cwd: &std::path::Path,
    vars: &[(OsString, OsString)],
    limit: Duration,
) -> Option<(Option<i32>, String)> {
    const MAX: usize = 64 * 1024;
    let mut command = Command::new(&program.path);
    command
        .args(&program.args)
        .args(args)
        .current_dir(cwd)
        .env_clear()
        .envs(vars.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    own_group(&mut command);
    let mut child = spawn_command(&mut command, backend).await.ok()?;
    let mut group = Group::new(&child);
    let mut stdout = child.stdout.take()?;
    let work = async {
        let mut out = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            let n = stdout.read(&mut chunk).await.ok()?;
            if n == 0 {
                break;
            }
            if out.len() < MAX {
                out.extend_from_slice(&chunk[..n.min(MAX - out.len())]);
            }
        }
        let status = child.wait().await.ok()?;
        Some((status.code(), String::from_utf8_lossy(&out).into_owned()))
    };
    match timeout(limit, work).await {
        Ok(result) => {
            group.kill_rest();
            result
        }
        Err(_) => {
            group.stop(&mut child, Duration::from_millis(500)).await;
            None
        }
    }
}

/// The error of a program file that is still open for writing.
#[cfg(unix)]
const BUSY: i32 = libc::ETXTBSY;
#[cfg(windows)]
const BUSY: i32 = windows_sys::Win32::Foundation::ERROR_SHARING_VIOLATION as i32;

/// Starts the backend in a process group of its own, so [`Group`] can end all it starts.
#[cfg(unix)]
fn own_group(command: &mut Command) {
    command.process_group(0);
}

/// Starts the backend with no console window: Hyperbox has none, and Windows would open one
/// for each command. [`Group`] puts it in a job.
#[cfg(windows)]
fn own_group(command: &mut Command) {
    command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
}

/// The backend's process group. Dropped while armed, it kills the whole group.
#[cfg(unix)]
pub(crate) struct Group {
    pgid: Option<libc::pid_t>,
}

#[cfg(unix)]
impl Group {
    pub(crate) fn new(child: &Child) -> Group {
        Group {
            pgid: child.id().and_then(|id| libc::pid_t::try_from(id).ok()),
        }
    }

    fn signal(&self, signal: libc::c_int) {
        if let Some(pgid) = self.pgid {
            // SAFETY: killpg only sends a signal; the group is the one this run made.
            unsafe {
                libc::killpg(pgid, signal);
            }
        }
    }

    /// SIGINT, the grace time, then SIGKILL for whatever is left.
    pub(crate) async fn stop(&mut self, child: &mut Child, grace: Duration) {
        self.signal(libc::SIGINT);
        let _ = timeout(grace, child.wait()).await;
        self.signal(libc::SIGKILL);
        let _ = timeout(Duration::from_secs(2), child.wait()).await;
        self.pgid = None;
    }

    /// After a normal exit: whatever the backend left running goes too.
    pub(crate) fn kill_rest(&mut self) {
        self.signal(libc::SIGKILL);
        self.pgid = None;
    }
}

#[cfg(unix)]
impl Drop for Group {
    fn drop(&mut self) {
        self.signal(libc::SIGKILL);
    }
}

/// The backend's job: the backend and every process it starts. Closing the job's last handle
/// ends them all (`KILL_ON_JOB_CLOSE`), so a dropped group kills the tree as on Unix. A
/// process that the backend starts before it joins the job (the first moments after spawn)
/// stays outside.
#[cfg(windows)]
pub(crate) struct Group {
    job: Option<windows_sys::Win32::Foundation::HANDLE>,
}

#[cfg(windows)]
impl Group {
    pub(crate) fn new(child: &Child) -> Group {
        use windows_sys::Win32::System::JobObjects::*;
        let Some(process) = child.raw_handle() else {
            return Group { job: None };
        };
        // SAFETY: plain Win32 calls on a new job and the live child's handle; the limit struct
        // is zeroed, then given with its size.
        let job = unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Group { job: None };
            }
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let set = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                std::mem::size_of_val(&limits) as u32,
            );
            if set == 0 || AssignProcessToJobObject(job, process.cast()) == 0 {
                windows_sys::Win32::Foundation::CloseHandle(job);
                return Group { job: None };
            }
            job
        };
        Group { job: Some(job) }
    }

    fn end(&mut self) {
        if let Some(job) = self.job.take() {
            // SAFETY: the job is this group's own handle, closed once.
            unsafe {
                windows_sys::Win32::System::JobObjects::TerminateJobObject(job, 1);
                windows_sys::Win32::Foundation::CloseHandle(job);
            }
        }
    }

    /// Windows has no interrupt for a process with no console, so no grace: the job ends now.
    pub(crate) async fn stop(&mut self, child: &mut Child, _grace: Duration) {
        self.end();
        let _ = timeout(Duration::from_secs(2), child.wait()).await;
    }

    /// After a normal exit: whatever the backend left running goes too.
    pub(crate) fn kill_rest(&mut self) {
        self.end();
    }
}

#[cfg(windows)]
impl Drop for Group {
    fn drop(&mut self) {
        self.end();
    }
}

// SAFETY: a job handle can be used and closed from any thread.
#[cfg(windows)]
unsafe impl Send for Group {}

pub(crate) async fn read_tail<R: AsyncRead + Unpin>(mut reader: R, keep: usize) -> String {
    let mut tail: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 8192];
    while let Ok(n) = reader.read(&mut chunk).await {
        if n == 0 {
            break;
        }
        tail.extend_from_slice(&chunk[..n]);
        if tail.len() > keep * 2 {
            tail.drain(..tail.len() - keep);
        }
    }
    if tail.len() > keep {
        tail.drain(..tail.len() - keep);
    }
    String::from_utf8_lossy(&tail).into_owned()
}

#[derive(Debug, PartialEq)]
pub(crate) enum LineError {
    TooLong,
    Io,
}

/// Splits a byte stream into lines, with a cap on one line and on the whole stream. Lines may
/// arrive in any pieces; a last line with no newline counts.
pub(crate) struct Lines<R> {
    reader: R,
    buf: Vec<u8>,
    scanned: usize,
    max_line: usize,
    max_total: usize,
    total: usize,
    eof: bool,
}

impl<R: AsyncRead + Unpin> Lines<R> {
    pub(crate) fn new(reader: R, max_line: usize, max_total: usize) -> Lines<R> {
        Lines {
            reader,
            buf: Vec::new(),
            scanned: 0,
            max_line,
            max_total,
            total: 0,
            eof: false,
        }
    }

    /// The next line without its newline, `None` at the end. Cancel safe: no data is lost
    /// when the future is dropped.
    pub(crate) async fn next(&mut self) -> Result<Option<Vec<u8>>, LineError> {
        loop {
            if let Some(at) = self.buf[self.scanned..].iter().position(|b| *b == b'\n') {
                let end = self.scanned + at;
                let mut line: Vec<u8> = self.buf.drain(..=end).collect();
                line.pop();
                self.scanned = 0;
                if line.len() > self.max_line {
                    return Err(LineError::TooLong);
                }
                return Ok(Some(line));
            }
            self.scanned = self.buf.len();
            if self.buf.len() > self.max_line {
                return Err(LineError::TooLong);
            }
            if self.eof {
                if self.buf.is_empty() {
                    return Ok(None);
                }
                self.scanned = 0;
                return Ok(Some(std::mem::take(&mut self.buf)));
            }
            let mut chunk = [0u8; 16 * 1024];
            let n = self
                .reader
                .read(&mut chunk)
                .await
                .map_err(|_| LineError::Io)?;
            if n == 0 {
                self.eof = true;
                continue;
            }
            self.total += n;
            if self.total > self.max_total {
                return Err(LineError::TooLong);
            }
            self.buf.extend_from_slice(&chunk[..n]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::pin::Pin;
    use std::task::{Context, Poll};

    /// Gives its data in the pieces it was made with.
    struct Pieces(Vec<Vec<u8>>);

    impl AsyncRead for Pieces {
        fn poll_read(
            mut self: Pin<&mut Self>,
            _: &mut Context<'_>,
            buf: &mut tokio::io::ReadBuf<'_>,
        ) -> Poll<std::io::Result<()>> {
            if !self.0.is_empty() {
                let piece = self.0.remove(0);
                buf.put_slice(&piece);
            }
            Poll::Ready(Ok(()))
        }
    }

    fn pieces(parts: &[&str]) -> Pieces {
        Pieces(parts.iter().map(|p| p.as_bytes().to_vec()).collect())
    }

    async fn all(mut lines: Lines<Pieces>) -> Result<Vec<String>, LineError> {
        let mut out = Vec::new();
        while let Some(line) = lines.next().await? {
            out.push(String::from_utf8(line).unwrap());
        }
        Ok(out)
    }

    #[tokio::test]
    async fn joins_split_lines() {
        let lines = Lines::new(
            pieces(&["{\"a\":", "1}\n{\"b\"", ":2}\n\n{\"c\":3}"]),
            100,
            1000,
        );
        assert_eq!(
            all(lines).await.unwrap(),
            vec!["{\"a\":1}", "{\"b\":2}", "", "{\"c\":3}"]
        );
    }

    #[tokio::test]
    async fn caps_one_line() {
        let long = "x".repeat(50);
        let lines = Lines::new(pieces(&["ok\n", &long, &long, "\n"]), 64, 1000);
        let mut lines = lines;
        assert_eq!(lines.next().await, Ok(Some(b"ok".to_vec())));
        assert_eq!(lines.next().await, Err(LineError::TooLong));
    }

    #[tokio::test]
    async fn caps_a_long_line_with_its_newline_in_the_same_piece() {
        let line = format!("{}\nok\n", "y".repeat(80));
        let mut lines = Lines::new(pieces(&[&line]), 64, 1000);
        assert_eq!(lines.next().await, Err(LineError::TooLong));
    }

    #[tokio::test]
    async fn caps_the_whole_stream() {
        let many: Vec<String> = (0..20).map(|_| "0123456789\n".to_string()).collect();
        let parts: Vec<&str> = many.iter().map(String::as_str).collect();
        assert_eq!(
            all(Lines::new(pieces(&parts), 64, 100)).await,
            Err(LineError::TooLong)
        );
    }
}
