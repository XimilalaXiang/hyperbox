//! `hyperbox mcp --key <key>`: the command an agent runs. It speaks MCP on its standard input and
//! output and relays both ways to the running Hyperbox's agent socket. When no Hyperbox runs,
//! it starts one in the background and waits for it. The key goes only to the socket: never to
//! a log or an error text.

use std::io::Write;
#[cfg(unix)]
use std::io::{BufRead, BufReader, Read};
/// The connection to Hyperbox on Unix: a local stream socket.
#[cfg(unix)]
type Stream = std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[cfg(unix)]
use hyperbox_core::ipc::SocketPath;

use crate::server::{BAD_KEY, HELLO, OFF, OK, SOCKET};

/// How long the relay waits for a Hyperbox it started.
const START_WAIT: Duration = Duration::from_secs(60);

/// The key from `mcp --key <key>` (or `--key=<key>`) in the arguments after the binary.
pub fn key_argument(args: &[String]) -> Option<String> {
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "--key" {
            return args.next().cloned();
        }
        if let Some(key) = arg.strip_prefix("--key=") {
            return Some(key.to_owned());
        }
    }
    None
}

/// Runs the relay; the exit code. `start`: the command that starts Hyperbox in the background.
pub fn run(home: &Path, key: &str, start: Command) -> i32 {
    match relay(home, key, start) {
        Ok(()) => 0,
        Err(text) => {
            eprintln!("hyperbox mcp: {text}");
            1
        }
    }
}

fn check_hello_answer(answer: &str) -> Result<(), String> {
    match answer.trim_end() {
        OK => Ok(()),
        OFF => Err(
            "agent access is off. Turn on “Allow agents to connect” in Hyperbox › \
             Settings › AI, then start the agent again."
                .into(),
        ),
        BAD_KEY => Err(
            "Hyperbox does not know this key: it is wrong, or the agent was \
             removed or got a new key. Make a new command in Hyperbox › Settings › AI."
                .into(),
        ),
        _ => Err("Hyperbox did not answer as expected.".into()),
    }
}

#[cfg(unix)]
fn relay(home: &Path, key: &str, start: Command) -> Result<(), String> {
    let stream = connect(home, start)?;
    let mut hello = stream
        .try_clone()
        .map_err(|e| format!("Hyperbox did not answer: {e}"))?;
    hello
        .write_all(format!("{HELLO} {key}\n").as_bytes())
        .map_err(|e| format!("Hyperbox did not answer: {e}"))?;
    let mut answer = String::new();
    BufReader::new(
        stream
            .try_clone()
            .map_err(|e| format!("Hyperbox did not answer: {e}"))?,
    )
    .take(64)
    .read_line(&mut answer)
    .map_err(|e| format!("Hyperbox did not answer: {e}"))?;
    check_hello_answer(&answer)?;
    forward(stream)
}

/// On Windows, open the local named pipe with overlapped I/O (`NamedPipeClient`) so reads and
/// writes progress concurrently on the same handle. Opening the pipe as a synchronous
/// `std::fs::File` and cloning the handle serialized `ReadFile` and `WriteFile` on one kernel
/// file object, deadlocking before `initialize` reached Hyperbox.
#[cfg(windows)]
fn relay(home: &Path, key: &str, start: Command) -> Result<(), String> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .build()
        .map_err(|e| format!("Hyperbox did not answer: {e}"))?;
    rt.block_on(async move {
        let stream = connect_pipe(home, start).await?;
        let (read, write) = hello_async(stream, key).await?;
        let stdin_rx = spawn_stdin_reader();
        forward_async(read, write, stdin_rx, std::io::stdout().lock()).await
    })
}

/// Reads lines from standard input on a detached OS thread so dropping the Tokio runtime when
/// Hyperbox closes the pipe never blocks waiting for an idle stdin read to return.
#[cfg(windows)]
fn spawn_stdin_reader() -> tokio::sync::mpsc::Receiver<Vec<u8>> {
    use std::io::BufRead;

    let (tx, rx) = tokio::sync::mpsc::channel(64);
    std::thread::spawn(move || {
        let mut input = std::io::stdin().lock();
        let mut line = Vec::new();
        loop {
            line.clear();
            match input.read_until(b'\n', &mut line) {
                Ok(0) => break,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
                Ok(_) => {
                    if tx.blocking_send(std::mem::take(&mut line)).is_err() {
                        break;
                    }
                }
            }
        }
    });
    rx
}

#[cfg(any(windows, test))]
async fn hello_async<S>(
    stream: S,
    key: &str,
) -> Result<
    (
        tokio::io::BufReader<tokio::io::ReadHalf<S>>,
        tokio::io::WriteHalf<S>,
    ),
    String,
>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Send + 'static,
{
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};

    let (read, mut write) = tokio::io::split(stream);
    write
        .write_all(format!("{HELLO} {key}\n").as_bytes())
        .await
        .map_err(|e| format!("Hyperbox did not answer: {e}"))?;
    write
        .flush()
        .await
        .map_err(|e| format!("Hyperbox did not answer: {e}"))?;
    let mut read = tokio::io::BufReader::new(read);
    let mut answer = String::new();
    (&mut read)
        .take(64)
        .read_line(&mut answer)
        .await
        .map_err(|e| format!("Hyperbox did not answer: {e}"))?;
    check_hello_answer(&answer)?;
    Ok((read, write))
}

/// The agent's input to Hyperbox, and Hyperbox's output to the agent, until Hyperbox ends the
/// session. When the agent closes its input, the relay closes its direction of the socket, and
/// Hyperbox answers what it has, then ends.
#[cfg(unix)]
fn forward(stream: Stream) -> Result<(), String> {
    let mut to_hyperbox = stream
        .try_clone()
        .map_err(|e| format!("Hyperbox did not answer: {e}"))?;
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut std::io::stdin().lock(), &mut to_hyperbox);
        let _ = to_hyperbox.shutdown(std::net::Shutdown::Write);
    });
    let mut from_hyperbox = stream;
    let mut out = std::io::stdout().lock();
    let mut buffer = [0u8; 16 * 1024];
    loop {
        match from_hyperbox.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(n) => {
                if out
                    .write_all(&buffer[..n])
                    .and_then(|()| out.flush())
                    .is_err()
                {
                    return Ok(());
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(format!("the connection to Hyperbox ended: {e}")),
        }
    }
}

/// Bidirectional line-counted forwarding over an async stream (used on Windows, where a named
/// pipe cannot shut down one direction). MCP runs as one JSON-RPC message per line, so the relay
/// counts the agent's requests and Hyperbox's answers; once the agent's input is closed and every
/// request has its answer, the relay ends cleanly and closes its end of the pipe.
#[cfg(any(windows, test))]
async fn forward_async<S, O>(
    mut read: tokio::io::BufReader<tokio::io::ReadHalf<S>>,
    mut write: tokio::io::WriteHalf<S>,
    mut stdin_rx: tokio::sync::mpsc::Receiver<Vec<u8>>,
    mut out: O,
) -> Result<(), String>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Send + 'static,
    O: Write,
{
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    use tokio::sync::Notify;

    let pending = Arc::new(AtomicI64::new(0));
    let closed = Arc::new(AtomicBool::new(false));
    let closed_notify = Arc::new(Notify::new());

    let writer = {
        let pending = Arc::clone(&pending);
        let closed = Arc::clone(&closed);
        let closed_notify = Arc::clone(&closed_notify);
        tokio::spawn(async move {
            while let Some(line) = stdin_rx.recv().await {
                pending.fetch_add(requests(&line), Ordering::AcqRel);
                if write.write_all(&line).await.is_err() || write.flush().await.is_err() {
                    return;
                }
            }
            closed.store(true, Ordering::Release);
            closed_notify.notify_one();
        })
    };

    let result = {
        let mut line = Vec::new();
        loop {
            if closed.load(Ordering::Acquire) && pending.load(Ordering::Acquire) <= 0 {
                break Ok(());
            }
            // Keep `line` across `closed_notify` wakeups so partial bytes already read by
            // `read_until` are never lost if stdin closes mid-frame.
            let step = tokio::select! {
                res = read.read_until(b'\n', &mut line) => res,
                () = closed_notify.notified() => continue,
            };
            match step {
                Ok(0) => {
                    if !line.is_empty() {
                        let _ = out.write_all(&line).and_then(|()| out.flush());
                    }
                    break Ok(());
                }
                Ok(_) => {
                    let write_ok = out.write_all(&line).and_then(|()| out.flush()).is_ok();
                    pending.fetch_sub(answers(&line), Ordering::AcqRel);
                    line.clear();
                    if !write_ok {
                        break Ok(());
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => break Err(format!("the connection to Hyperbox ended: {e}")),
            }
        }
    };

    writer.abort();
    result
}

/// The JSON-RPC messages of one line (one message, or a batch).
#[cfg(any(windows, test))]
fn messages(line: &[u8]) -> Vec<serde_json::Value> {
    match serde_json::from_slice(line) {
        Ok(serde_json::Value::Array(batch)) => batch,
        Ok(message) => vec![message],
        Err(_) => Vec::new(),
    }
}

/// How many requests a line holds: messages with a method and an id (a notification has none).
#[cfg(any(windows, test))]
fn requests(line: &[u8]) -> i64 {
    messages(line)
        .iter()
        .filter(|m| m.get("method").is_some() && m.get("id").is_some())
        .count() as i64
}

/// How many answers a line holds: messages with an id and no method.
#[cfg(any(windows, test))]
fn answers(line: &[u8]) -> i64 {
    messages(line)
        .iter()
        .filter(|m| m.get("method").is_none() && m.get("id").is_some())
        .count() as i64
}

#[cfg(unix)]
fn open(home: &Path) -> Result<impl FnMut() -> Option<Stream>, String> {
    let endpoint =
        SocketPath::new(home, SOCKET).map_err(|e| format!("the profile's folder: {e}"))?;
    Ok(move || Stream::connect(&endpoint.path).ok())
}

/// Connects to Hyperbox's local named pipe with overlapped I/O (`FILE_FLAG_OVERLAPPED`). A pipe
/// whose instances are momentarily busy (`ERROR_PIPE_BUSY`) retries without starting a second
/// Hyperbox; a missing pipe starts Hyperbox in the background and waits up to [`START_WAIT`].
#[cfg(windows)]
async fn connect_pipe(
    home: &Path,
    mut start: Command,
) -> Result<tokio::net::windows::named_pipe::NamedPipeClient, String> {
    use tokio::net::windows::named_pipe::ClientOptions;
    const ERROR_PIPE_BUSY: i32 = 231;

    std::fs::create_dir_all(home).map_err(|e| format!("the profile's folder: {e}"))?;
    let name = hyperbox_core::ipc::pipe_name(home, SOCKET);
    let mut started = false;
    let deadline = Instant::now() + START_WAIT;
    loop {
        match ClientOptions::new().open(&name) {
            Ok(stream) => return Ok(stream),
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) => {
                if Instant::now() > deadline {
                    return Err(
                        "Hyperbox did not start in time. Open Hyperbox, then start the agent \
                         again."
                            .into(),
                    );
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            Err(_) => {
                if !started {
                    start
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                        .map_err(|e| {
                            format!("Hyperbox is not running, and it did not start: {e}")
                        })?;
                    started = true;
                } else if Instant::now() > deadline {
                    return Err(
                        "Hyperbox did not start in time. Open Hyperbox, then start the agent \
                         again."
                            .into(),
                    );
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    }
}

#[cfg(unix)]
fn connect(home: &Path, mut start: Command) -> Result<Stream, String> {
    std::fs::create_dir_all(home).map_err(|e| format!("the profile's folder: {e}"))?;
    let mut open = open(home)?;
    if let Some(stream) = open() {
        return Ok(stream);
    }
    start
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Hyperbox is not running, and it did not start: {e}"))?;
    let deadline = Instant::now() + START_WAIT;
    loop {
        if let Some(stream) = open() {
            return Ok(stream);
        }
        if Instant::now() > deadline {
            return Err(
                "Hyperbox did not start in time. Open Hyperbox, then start the agent \
                 again."
                    .into(),
            );
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_relay_counts_requests_and_answers() {
        let request = br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
        let notice = br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
        let answer = br#"{"jsonrpc":"2.0","id":1,"result":{}}"#;
        let error = br#"{"jsonrpc":"2.0","id":2,"error":{"code":-1,"message":"x"}}"#;
        let batch =
            br#"[{"jsonrpc":"2.0","id":3,"method":"a"},{"jsonrpc":"2.0","id":4,"method":"b"}]"#;
        assert_eq!((requests(request), answers(request)), (1, 0));
        assert_eq!((requests(notice), answers(notice)), (0, 0));
        assert_eq!((requests(answer), answers(answer)), (0, 1));
        assert_eq!((requests(error), answers(error)), (0, 1));
        assert_eq!(requests(batch), 2);
        assert_eq!((requests(b"not json\n"), answers(b"not json\n")), (0, 0));
    }

    #[test]
    fn the_key_comes_from_either_spelling() {
        let args = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            key_argument(&args(&["mcp", "--key", "hbk_a"])),
            Some("hbk_a".into())
        );
        assert_eq!(
            key_argument(&args(&["mcp", "--key=hbk_b"])),
            Some("hbk_b".into())
        );
        assert_eq!(key_argument(&args(&["mcp"])), None);
    }

    #[tokio::test]
    async fn async_relay_forwards_initialize_and_drains_answer_after_stdin_eof() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt};

        let (client, server) = tokio::io::duplex(4096);
        let server_task = tokio::spawn(async move {
            let (s_read, mut s_write) = tokio::io::split(server);
            let mut s_read = tokio::io::BufReader::new(s_read);
            let mut line = String::new();
            s_read.read_line(&mut line).await.unwrap();
            assert_eq!(line, format!("{HELLO} hbk_test\n"));
            s_write
                .write_all(format!("{OK}\n").as_bytes())
                .await
                .unwrap();
            s_write.flush().await.unwrap();

            // Wait for initialize before writing anything back (the exact sequence that
            // deadlocked on Windows with a cloned synchronous named-pipe File).
            line.clear();
            s_read.read_line(&mut line).await.unwrap();
            let req: serde_json::Value = serde_json::from_str(&line).unwrap();
            assert_eq!(req["method"], "initialize");
            assert_eq!(req["id"], 1);
            // Delay the answer so stdin EOF arrives first, proving the relay waits for pending
            // answers instead of exiting immediately on EOF.
            tokio::time::sleep(Duration::from_millis(40)).await;
            s_write
                .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"serverInfo\":{\"name\":\"hyperbox\"}}}\n")
                .await
                .unwrap();
            s_write.flush().await.unwrap();
        });

        let (read, write) = hello_async(client, "hbk_test").await.unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(8);
        tx.send(
            b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}\n".to_vec(),
        )
        .await
        .unwrap();
        // Close stdin immediately after piping the request, as PowerShell's pipeline does.
        drop(tx);

        let mut out = Vec::new();
        tokio::time::timeout(
            Duration::from_secs(5),
            forward_async(read, write, rx, &mut out),
        )
        .await
        .expect("relay must not deadlock or hang")
        .unwrap();
        server_task.await.unwrap();

        let answer: serde_json::Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(answer["id"], 1);
        assert_eq!(answer["result"]["serverInfo"]["name"], "hyperbox");
    }

    #[tokio::test]
    async fn async_relay_exits_when_stdin_closes_with_only_notifications() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt};

        let (client, server) = tokio::io::duplex(4096);
        let server_task = tokio::spawn(async move {
            let (s_read, mut s_write) = tokio::io::split(server);
            let mut s_read = tokio::io::BufReader::new(s_read);
            let mut line = String::new();
            s_read.read_line(&mut line).await.unwrap();
            s_write
                .write_all(format!("{OK}\n").as_bytes())
                .await
                .unwrap();
            s_write.flush().await.unwrap();

            line.clear();
            s_read.read_line(&mut line).await.unwrap();
            assert!(line.contains("notifications/initialized"), "{line:?}");
            // Keep server end open to prove the relay exits on stdin EOF when pending == 0.
            tokio::time::sleep(Duration::from_secs(5)).await;
        });

        let (read, write) = hello_async(client, "hbk_test").await.unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(8);
        tx.send(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n".to_vec())
            .await
            .unwrap();
        drop(tx);

        let mut out = Vec::new();
        tokio::time::timeout(
            Duration::from_secs(2),
            forward_async(read, write, rx, &mut out),
        )
        .await
        .expect("relay should exit once notification is flushed and stdin closes")
        .unwrap();
        assert!(out.is_empty());
        server_task.abort();
    }

    #[tokio::test]
    async fn async_relay_preserves_partial_frame_when_stdin_closes_mid_answer() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt};

        let (client, server) = tokio::io::duplex(4096);
        let (half_sent_tx, half_sent_rx) = tokio::sync::oneshot::channel();
        let (close_done_tx, close_done_rx) = tokio::sync::oneshot::channel();

        let server_task = tokio::spawn(async move {
            let (s_read, mut s_write) = tokio::io::split(server);
            let mut s_read = tokio::io::BufReader::new(s_read);
            let mut line = String::new();
            s_read.read_line(&mut line).await.unwrap();
            s_write
                .write_all(format!("{OK}\n").as_bytes())
                .await
                .unwrap();
            s_write.flush().await.unwrap();

            line.clear();
            s_read.read_line(&mut line).await.unwrap();
            // Send first half of the answer (no newline yet).
            s_write
                .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":7,")
                .await
                .unwrap();
            s_write.flush().await.unwrap();
            let _ = half_sent_tx.send(());

            // Wait until stdin closes and wakes `closed_notify`, then send the rest.
            let _ = close_done_rx.await;
            s_write
                .write_all(b"\"result\":{\"ok\":true}}\n")
                .await
                .unwrap();
            s_write.flush().await.unwrap();
        });

        let (read, write) = hello_async(client, "hbk_test").await.unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(8);
        tx.send(b"{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"tools/list\"}\n".to_vec())
            .await
            .unwrap();

        let closer = tokio::spawn(async move {
            let _ = half_sent_rx.await;
            // Let the reader poll and buffer the partial frame before closing stdin.
            tokio::time::sleep(Duration::from_millis(30)).await;
            drop(tx);
            tokio::time::sleep(Duration::from_millis(30)).await;
            let _ = close_done_tx.send(());
        });

        let mut out = Vec::new();
        tokio::time::timeout(
            Duration::from_secs(5),
            forward_async(read, write, rx, &mut out),
        )
        .await
        .expect("relay should complete partial frame after stdin EOF")
        .unwrap();
        closer.await.unwrap();
        server_task.await.unwrap();

        let answer: serde_json::Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(answer["id"], 7);
        assert_eq!(answer["result"]["ok"], true);
    }

    #[tokio::test]
    async fn async_hello_maps_off_and_bad_key_answers() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt};

        for (reply, expected) in [
            (OFF, "agent access is off"),
            (BAD_KEY, "does not know this key"),
        ] {
            let (client, server) = tokio::io::duplex(256);
            tokio::spawn(async move {
                let (s_read, mut s_write) = tokio::io::split(server);
                let mut s_read = tokio::io::BufReader::new(s_read);
                let mut line = String::new();
                s_read.read_line(&mut line).await.unwrap();
                s_write
                    .write_all(format!("{reply}\n").as_bytes())
                    .await
                    .unwrap();
            });
            let err = hello_async(client, "hbk_x").await.unwrap_err();
            assert!(err.contains(expected), "reply={reply}: {err}");
        }
    }

    #[tokio::test]
    async fn async_relay_stops_when_server_closes_connection() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt};

        let (client, server) = tokio::io::duplex(256);
        tokio::spawn(async move {
            let (s_read, mut s_write) = tokio::io::split(server);
            let mut s_read = tokio::io::BufReader::new(s_read);
            let mut line = String::new();
            s_read.read_line(&mut line).await.unwrap();
            s_write
                .write_all(format!("{OK}\n").as_bytes())
                .await
                .unwrap();
            s_write.flush().await.unwrap();
            // Drop server end immediately (simulates revoked key or Hyperbox exit).
        });

        let (read, write) = hello_async(client, "hbk_x").await.unwrap();
        let (_tx, rx) = tokio::sync::mpsc::channel(8); // stdin stays open
        let mut out = Vec::new();
        tokio::time::timeout(
            Duration::from_secs(2),
            forward_async(read, write, rx, &mut out),
        )
        .await
        .expect("relay should exit when server closes pipe")
        .unwrap();
    }
}
