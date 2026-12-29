//! Talks to the helper that may ask an Acer Nitro's firmware. Without it there is simply nothing to show.
use crate::Post;
use smooth_core::nitro::{Ask, Reading, LONGEST_ANSWER, PIPE};
use std::sync::mpsc::{channel, Sender};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Pipes::*;

/// How long to wait for a turn. The helper shows out whoever is silent for a second.
const PATIENCE: Duration = Duration::from_secs(3);

/// One question, one answer.
pub fn ask(pipe: &str, what: Ask) -> Option<Reading> {
    let name = HSTRING::from(pipe);
    unsafe {
        let open = || {
            // Whoever is at the other end may see who we are, but not act as us.
            let how = SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION;
            CreateFileW(&name, (GENERIC_READ | GENERIC_WRITE).0, FILE_SHARE_NONE, None, OPEN_EXISTING, how, None)
        };
        let since = Instant::now();
        let h = loop {
            match open() {
                Ok(h) => break h,
                // The helper has one caller at a time, and another may be faster again.
                Err(e) if e.code() == ERROR_PIPE_BUSY.to_hresult() && since.elapsed() < PATIENCE => drop(WaitNamedPipeW(&name, 200)),
                Err(_) => return None,
            }
        };
        let (mut b, mut n, text) = ([0u8; LONGEST_ANSWER], 0, what.text());
        let done = SetNamedPipeHandleState(h, Some(&PIPE_READMODE_MESSAGE), None, None)
            .and_then(|_| TransactNamedPipe(h, Some(text.as_ptr() as _), text.len() as u32, Some(b.as_mut_ptr() as _), b.len() as u32, &mut n, None));
        let _ = CloseHandle(h);
        done.ok()?;
        Reading::parse(&b[..n as usize])
    }
}

/// Asks away from the interface and tells what came of it; `None` when there is no helper.
pub fn start(post: Post<Option<Reading>>) -> Sender<Ask> {
    let (tx, rx) = channel::<Ask>();
    crate::util::thread("nitro", move || {
        while let Ok(first) = rx.recv() {
            // Of several choices the last one counts, and it comes before looking again.
            let choice = std::iter::once(first).chain(rx.try_iter()).filter(|a| *a != Ask::Status).last();
            let now = choice.and_then(|a| ask(PIPE, a)).or_else(|| ask(PIPE, Ask::Status));
            post(now);
        }
    });
    tx
}
