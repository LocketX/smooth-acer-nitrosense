//! One caller at a time, on this computer, and none may keep the others waiting.
use crate::{answer, Firmware};
use smooth_core::nitro::{Ask, LONGEST_ANSWER, LONGEST_ASK};
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::*;
use windows::Win32::Security::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Pipes::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::IO::*;

/// How long a caller may take to ask, and then to read the answer.
const PATIENCE: u32 = 1000;

/// Only the account of a person: `S-1-5-21-…`, or `S-1-12-1-…` for one of Microsoft Entra. No group and no “everyone”.
pub fn is_person(sid: &str) -> bool {
    let rest = sid.strip_prefix("S-1-5-21-").or(sid.strip_prefix("S-1-12-1-"));
    rest.is_some_and(|r| r.split('-').count() == 4 && r.split('-').all(|n| (1..=10).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit())))
}

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

struct Pipe {
    pipe: Handle,
    event: Handle,
}
impl Pipe {
    fn new(name: &str, sid: &str) -> Result<Pipe> {
        if !is_person(sid) {
            return Err(E_INVALIDARG.into());
        }
        unsafe {
            // Windows itself, administrators, and this one user.
            let who = HSTRING::from(format!("D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;{sid})"));
            let mut sd = PSECURITY_DESCRIPTOR::default();
            ConvertStringSecurityDescriptorToSecurityDescriptorW(&who, SDDL_REVISION_1, &mut sd, None)?;
            let sa = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd.0, bInheritHandle: false.into() };
            // The first of its name, or none: nobody else may have set up a pipe here before us.
            let pipe = CreateNamedPipeW(
                &HSTRING::from(name),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                LONGEST_ANSWER as u32,
                LONGEST_ASK as u32,
                0,
                Some(&sa),
            );
            let failed = Error::from_thread();
            let _ = LocalFree(Some(HLOCAL(sd.0)));
            if pipe.is_invalid() {
                return Err(failed);
            }
            let pipe = Handle(pipe);
            Ok(Pipe { pipe, event: Handle(CreateEventW(None, true, false, None)?) })
        }
    }
    /// Starts something and waits for its end; gives it up after `ms`.
    fn finish(&self, ms: u32, start: impl FnOnce(HANDLE, *mut OVERLAPPED) -> Result<()>) -> Result<usize> {
        let mut o = OVERLAPPED { hEvent: self.event.0, ..Default::default() };
        let mut n = 0;
        unsafe {
            if let Err(e) = start(self.pipe.0, &mut o) {
                if e.code() != ERROR_IO_PENDING.to_hresult() {
                    return Err(e);
                }
                if WaitForSingleObject(self.event.0, ms) != WAIT_OBJECT_0 {
                    let _ = CancelIoEx(self.pipe.0, Some(&o));
                }
            }
            // Always waits for the end, so nothing is written to `o` or a buffer after they are gone.
            GetOverlappedResult(self.pipe.0, &o, &mut n, true)?;
        }
        Ok(n as usize)
    }
    fn read(&self, b: &mut [u8]) -> Result<usize> {
        self.finish(PATIENCE, |h, o| unsafe { ReadFile(h, Some(b), None, Some(o)) })
    }
    fn serve_one(&self, f: &mut dyn Firmware) -> Result<()> {
        match self.finish(INFINITE, |h, o| unsafe { ConnectNamedPipe(h, Some(o)) }) {
            // Somebody was faster than we were.
            Err(e) if e.code() == ERROR_PIPE_CONNECTED.to_hresult() => {}
            r => drop(r?),
        }
        let mut b = [0u8; LONGEST_ASK];
        // A question that is too long is an error here.
        let n = self.read(&mut b)?;
        let text = Ask::parse(&b[..n]).and_then(|a| answer(f, a)).map_or("error".into(), |r| r.text());
        self.finish(PATIENCE, |h, o| unsafe { WriteFile(h, Some(text.as_bytes()), None, Some(o)) })?;
        // Hanging up now would take the answer away unread. The caller hangs up, or has had its time.
        let _ = self.read(&mut b);
        Ok(())
    }
}

/// Answers `sid`'s questions for as long as the program runs.
pub fn serve(name: &str, sid: &str, f: &mut dyn Firmware) -> Result<()> {
    let p = Pipe::new(name, sid)?;
    loop {
        if p.serve_one(f).is_err() {
            // Whatever it was, it must not turn into a loop that never rests.
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = unsafe { DisconnectNamedPipe(p.pipe.0) };
    }
}

#[test]
fn only_a_person_is_let_in() {
    assert!(is_person("S-1-5-21-1111111111-222222222-3333333333-1001"));
    assert!(is_person("S-1-12-1-1111111111-222222222-3333333333-4444444444"));
    for bad in ["", "S-1-1-0", "S-1-5-32-545", "S-1-5-21-1-2-3", "S-1-5-21-1-2-3-", "S-1-5-21-1-2-3-4)(A;;GA;;;WD", "WD"] {
        assert!(!is_person(bad), "{bad}");
    }
}
