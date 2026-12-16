//! The main thread watched (Linux): the windows, the menus and the pages' events all go through it, so when it is
//! held, the app is frozen. A thread asks it every second to note the time; when it has not for `HELD`, the log
//! says so, with the stack of every thread of the app (gdb, when installed), once per freeze; and again once it
//! answers. A freeze is then found in the log (`~/.cache/papers-write.log` from the desktop) where it was held.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use tauri::AppHandle;

/// How long the main thread may not answer before it is said to be held.
const HELD: Duration = Duration::from_secs(5);
/// How long gdb may hold the app stopped to read its stacks.
#[cfg(target_os = "linux")]
const GDB_TIME: Duration = Duration::from_secs(20);

pub fn start(app: &AppHandle) {
    if !cfg!(target_os = "linux") {
        return;
    }
    let app = app.clone();
    let start = Instant::now();
    // when the main thread last answered (ms since `start`)
    let answered = Arc::new(AtomicU64::new(0));
    std::thread::spawn(move || {
        let ms = move || start.elapsed().as_millis() as u64;
        // the time the freeze was said (none: not frozen)
        let mut held_since: Option<u64> = None;
        // one question at a time: a held thread is not sent one more each second
        let asked = Arc::new(std::sync::atomic::AtomicBool::new(false));
        loop {
            std::thread::sleep(Duration::from_secs(1));
            if !asked.swap(true, Ordering::SeqCst) {
                let (answered, asked) = (answered.clone(), asked.clone());
                let _ = app.run_on_main_thread(move || {
                    answered.store(start.elapsed().as_millis() as u64, Ordering::SeqCst);
                    asked.store(false, Ordering::SeqCst);
                });
            }
            let now = ms();
            let last = answered.load(Ordering::SeqCst);
            let late = now.saturating_sub(last);
            match held_since {
                None if late > HELD.as_millis() as u64 => {
                    held_since = Some(last);
                    eprintln!("[papers-write {}] the main thread has not answered for {} s: the app is frozen", papers_tabs::stamp(), late / 1000);
                    stacks();
                }
                Some(since) if last > since => {
                    eprintln!("[papers-write {}] the main thread answers again, after {:.1} s", papers_tabs::stamp(), (last - since) as f64 / 1000.0);
                    held_since = None;
                }
                _ => {}
            }
        }
    });
}

/// The stack of every thread of the app, into the log, by gdb (allowed to look at the app for that while: a
/// process may look only at its own children otherwise, as Ubuntu has it).
fn stacks() {
    #[cfg(target_os = "linux")]
    {
        let Ok(gdb) = which("gdb") else {
            eprintln!("[papers-write] (gdb not installed: no stacks)");
            return;
        };
        let me = std::process::id();
        // gdb's report into a file, not a pipe: gdb stops every thread of the app, this one too, so a pipe it filled
        // (64 KB: the stacks of some 70 threads, many tabs open) would never be read, and gdb, waiting to write the
        // rest, would hold the app stopped for good. gdb given `GDB_TIME` at most, then stopped (the app goes on)
        let report = std::env::temp_dir().join(format!("papers-write-stacks-{me}.txt"));
        let Ok(file) = std::fs::File::create(&report) else {
            eprintln!("[papers-write] no file for the stacks: {}", report.display());
            return;
        };
        unsafe { libc::prctl(libc::PR_SET_PTRACER, libc::PR_SET_PTRACER_ANY, 0, 0, 0) };
        // the limit kept by `timeout`, a process of its own: this thread, stopped by gdb with the others, cannot
        let mut command = match which("timeout") {
            Ok(timeout) => {
                let mut c = std::process::Command::new(timeout);
                c.args(["-s", "KILL", &GDB_TIME.as_secs().to_string()]).arg(gdb);
                c
            }
            Err(()) => std::process::Command::new(gdb),
        };
        let started = command
            .args(["-p", &me.to_string(), "-batch", "-nx", "-ex", "set pagination off", "-ex", "set debuginfod enabled off", "-ex", "thread apply all bt 40"])
            .stdin(std::process::Stdio::null())
            .stdout(file)
            .stderr(std::process::Stdio::null())
            .spawn();
        let finished = started.map(|mut gdb| {
            let until = Instant::now() + GDB_TIME + Duration::from_secs(1);
            loop {
                match gdb.try_wait() {
                    Ok(Some(_)) => return true,
                    Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(100)),
                    _ => {
                        let _ = gdb.kill();
                        let _ = gdb.wait();
                        return false;
                    }
                }
            }
        });
        unsafe { libc::prctl(libc::PR_SET_PTRACER, 0, 0, 0, 0) };
        match finished {
            Ok(finished) => {
                let text = std::fs::read_to_string(&report).unwrap_or_default();
                let _ = std::fs::remove_file(&report);
                // the threads' stacks, not gdb's chatter about symbols
                let stacks: Vec<&str> = text.lines().filter(|l| l.starts_with("Thread ") || l.starts_with('#') || l.is_empty()).collect();
                let cut = if finished { "" } else { " (gdb stopped after its time: some may be missing)" };
                eprintln!("[papers-write] stacks of the app's threads{cut}:\n{}\n[papers-write] (end of stacks)", stacks.join("\n"));
            }
            Err(e) => eprintln!("[papers-write] gdb did not run: {e}"),
        }
    }
}

#[cfg(target_os = "linux")]
fn which(name: &str) -> Result<std::path::PathBuf, ()> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).map(|d| d.join(name)).find(|p| p.is_file()).ok_or(())
}

/// A page says its own thread was held (`held.ts`): a step of it that took long, or a gap in its timer. Written in the
/// log with the page, for slow typing to be found there.
#[papers_guard::command]
pub fn page_held(window: tauri::Webview, what: String, ms: u64) {
    let what: String = what.chars().take(300).collect();
    eprintln!("[papers-write {}] page {}: {ms} ms {what}", papers_tabs::stamp(), window.label());
}

/// Started to be measured (`PW_MEASURE` set): the page types by itself with the preview shown, and the log tells what
/// held it (`held.ts`). What it is set to is which side to show: `preview`, `live` (Live Preview) or `none`.
#[papers_guard::command]
pub fn measuring() -> Option<String> {
    std::env::var("PW_MEASURE").ok()
}
