//! What goes wrong inside the app (a panic: a bug, or data the code did not expect) said, and kept to the part it
//! happened in, rather than the app failing as a whole or, worse, silently:
//!
//! - [`install`]: every panic written to the app's log (where, what, the stack) and told (`tell`: the windows show
//!   it), whatever thread it happens on;
//! - [`command`]: a Tauri command whose panic is the error its page is answered with (without it an async command
//!   never answers, and one run on the main thread ends the app);
//! - [`isolated`]: one item of many (a project of the bar, a file of a list) that fails left out, the others shown.
//!
//! A panic stays a bug to fix: this only makes it seen and its harm small.

use std::any::Any;
use std::fmt::Display;
use std::future::Future;
use std::io::Write;
use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Mutex, OnceLock};
use std::task::{Context, Poll};
use std::time::{SystemTime, UNIX_EPOCH};

pub use papers_guard_macros::command;

/// What a panic is told to (the app's windows), once the app has them.
type Tell = Box<dyn Fn(String) + Send + Sync>;

static LOG: OnceLock<PathBuf> = OnceLock::new();
static TELL: OnceLock<Tell> = OnceLock::new();
/// the panics' log written one at a time
static WRITING: Mutex<()> = Mutex::new(());

/// Every panic from now on written to the log `log` (appended; its folder made), as well as said on stderr as
/// before. To be called first thing, before any thread starts.
pub fn install(log: PathBuf) {
    let _ = LOG.set(log);
    let before = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        before(info);
        let message = message_of(info.payload());
        let place = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
        let stack = std::backtrace::Backtrace::force_capture();
        write(&format!("panic on thread {thread} at {place}: {message}\n{stack}"));
        // told from a thread of its own: the panic may have happened holding what telling needs
        if TELL.get().is_some() {
            let said = format!("{message} ({place})");
            std::thread::spawn(move || {
                if let Some(tell) = TELL.get() {
                    tell(said);
                }
            });
        }
    }));
}

/// How a panic is told from now on (the windows of the app, once it has them): its message and where.
pub fn tell_with(tell: impl Fn(String) + Send + Sync + 'static) {
    let _ = TELL.set(Box::new(tell));
}

/// The log of the panics, if [`install`] was given one.
pub fn log() -> Option<&'static PathBuf> {
    LOG.get()
}

fn write(entry: &str) {
    let Some(log) = LOG.get() else { return };
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(dir) = log.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(log) {
        let _ = writeln!(file, "[{secs}] {entry}");
    }
}

fn message_of(payload: &(dyn Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a panic".into())
}

/// What a command answers when it panicked.
fn failed(what: &str, payload: Box<dyn Any + Send>) -> String {
    let log = LOG.get().map(|l| format!("; see {}", l.display())).unwrap_or_default();
    format!("Internal error in {what}: {}{log}", message_of(payload.as_ref()))
}

/// `f`, its panic made the error `Err` (logged and told by the hook).
pub fn sync<T>(what: &str, f: impl FnOnce() -> T) -> Result<T, String> {
    panic::catch_unwind(AssertUnwindSafe(f)).map_err(|p| failed(what, p))
}

/// `f`, a `Result` already, its panic one more of its errors.
pub fn sync_result<T, E: From<String>>(what: &str, f: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
    sync(what, f).unwrap_or_else(|e| Err(E::from(e)))
}

/// `f` awaited, its panic made the error `Err`.
pub async fn run<T>(what: &str, f: impl Future<Output = T>) -> Result<T, String> {
    CatchUnwind(Box::pin(f)).await.map_err(|p| failed(what, p))
}

/// `f` awaited, a `Result` already, its panic one more of its errors.
pub async fn run_result<T, E: From<String>>(what: &str, f: impl Future<Output = Result<T, E>>) -> Result<T, E> {
    run(what, f).await.unwrap_or_else(|e| Err(E::from(e)))
}

/// One item of many: `f`, or none when it panicked (logged and told by the hook, `what` saying which item), the
/// others going on without it.
pub fn isolated<T>(what: impl Display, f: impl FnOnce() -> T) -> Option<T> {
    panic::catch_unwind(AssertUnwindSafe(f))
        .map_err(|p| write(&format!("{what}: left out ({})", message_of(p.as_ref()))))
        .ok()
}

/// A future whose panic, at any of its polls, is its output (`Err`), not the end of its task.
struct CatchUnwind<F>(Pin<Box<F>>);

impl<F: Future> Future for CatchUnwind<F> {
    type Output = Result<F::Output, Box<dyn Any + Send>>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let inner = self.0.as_mut();
        match panic::catch_unwind(AssertUnwindSafe(|| inner.poll(cx))) {
            Ok(Poll::Pending) => Poll::Pending,
            Ok(Poll::Ready(v)) => Poll::Ready(Ok(v)),
            Err(p) => Poll::Ready(Err(p)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_is_the_error() {
        assert_eq!(sync("ok", || 3), Ok(3));
        let e = sync("broken", || -> u8 { panic!("byte range starts at 8 but ends at 2") }).unwrap_err();
        assert!(e.starts_with("Internal error in broken: byte range starts at 8"), "{e}");
        let r: Result<u8, String> = sync_result("r", || Err("its own".into()));
        assert_eq!(r, Err("its own".into()));
        let r: Result<u8, String> = sync_result("r", || panic!("boom"));
        assert!(r.unwrap_err().contains("boom"));
    }

    #[test]
    fn a_panic_of_a_future_is_its_error() {
        let waker = std::task::Waker::noop();
        let mut cx = Context::from_waker(waker);
        let mut f = Box::pin(run("later", async { panic!("in a task") }));
        let Poll::Ready(out) = f.as_mut().poll(&mut cx) else { panic!("not ready") };
        let out: Result<(), String> = out;
        assert!(out.unwrap_err().contains("in a task"));
    }

    #[test]
    fn a_panic_of_any_thread_is_logged_and_told() {
        let log = std::env::temp_dir().join(format!("papers-guard-{}/panics.log", std::process::id()));
        install(log.clone());
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = Mutex::new(tx);
        tell_with(move |what| {
            let _ = tx.lock().unwrap().send(what);
        });
        let _ = std::thread::spawn(|| panic!("byte range starts at 8 but ends at 2")).join();
        // the other tests' panics told too (the hook is the process's): this one among them
        let told = std::iter::from_fn(|| rx.recv_timeout(std::time::Duration::from_secs(5)).ok())
            .find(|t| t.contains("8 but ends at 2"));
        assert!(told.is_some_and(|t| t.starts_with("byte range starts at 8 but ends at 2 (")));
        let written = std::fs::read_to_string(&log).unwrap();
        assert!(written.contains("byte range starts at 8 but ends at 2"), "{written}");
        let _ = std::fs::remove_dir_all(log.parent().unwrap());
    }

    #[test]
    fn one_item_left_out_the_others_kept() {
        let items: Vec<u8> = [1u8, 0, 4].iter().filter_map(|&n| isolated(format!("item {n}"), || 8 / n)).collect();
        assert_eq!(items, [8, 2]);
    }
}
