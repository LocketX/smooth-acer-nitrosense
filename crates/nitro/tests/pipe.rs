//! The helper and Smooth's side of the pipe together, with a made-up laptop.
use smooth_core::nitro::{Ask, Profile};
use smooth_nitro_helper::{pipe, Pretend};
use smooth_platform::nitro::ask;
use std::io::Write;
use std::time::{Duration, Instant};

fn me() -> String {
    let out = std::process::Command::new("whoami").args(["/user", "/fo", "csv", "/nh"]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().rsplit(',').next().unwrap().trim_matches('"').to_string()
}
/// Starts a helper and waits until it listens.
fn helper(what: &str, sid: &str) -> String {
    let name = format!(r"\\.\pipe\smooth-nitro-test-{}-{what}", std::process::id());
    let (n, sid) = (name.clone(), sid.to_string());
    std::thread::spawn(move || pipe::serve(&n, &sid, &mut Pretend::default()));
    let since = Instant::now();
    while !std::fs::read_dir(r"\\.\pipe\").unwrap().flatten().any(|e| name.ends_with(&*e.file_name().to_string_lossy())) {
        assert!(since.elapsed() < Duration::from_secs(5), "it does not listen");
        std::thread::sleep(Duration::from_millis(5));
    }
    name
}

#[test]
fn asks_and_chooses() {
    let p = helper("ask", &me());
    let r = ask(&p, Ask::Status).unwrap();
    assert_eq!((r.profile, r.cpu, r.gpu_fan), (Some(Profile::Balanced), Some(72), Some(4015)));
    for x in Profile::ALL {
        assert_eq!(ask(&p, Ask::Set(x)).unwrap().profile, Some(x));
    }
    // Many in a row, from several threads at once.
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| (0..25).for_each(|_| assert!(ask(&p, Ask::Status).is_some())));
        }
    });
}
#[test]
fn survives_nonsense() {
    let p = helper("nonsense", &me());
    let open = || {
        let since = Instant::now();
        loop {
            match std::fs::OpenOptions::new().read(true).write(true).open(&p) {
                Ok(f) => return f,
                Err(e) => assert!(since.elapsed() < Duration::from_secs(5), "{e}"),
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    for bad in [&b"fan max"[..], &[0xFF; 32], &[b'x'; 5000]] {
        let _ = open().write_all(bad);
    }
    drop(open());
    assert_eq!(ask(&p, Ask::Status).unwrap().profile, Some(Profile::Balanced));
    // Somebody who comes and says nothing is shown out.
    let silent = open();
    let since = Instant::now();
    while ask(&p, Ask::Status).is_none() {
        assert!(since.elapsed() < Duration::from_secs(5), "one silent caller blocks the others");
    }
    drop(silent);
}
#[test]
fn others_stay_outside() {
    let p = helper("others", "S-1-5-21-1111111111-222222222-3333333333-1001");
    assert_eq!(std::fs::OpenOptions::new().read(true).write(true).open(&p).unwrap_err().kind(), std::io::ErrorKind::PermissionDenied);
    assert_eq!(ask(&p, Ask::Status), None);
    // Nor can a second helper take a name that is in use, or let a group in.
    assert!(pipe::serve(&p, &me(), &mut Pretend::default()).is_err());
    assert!(pipe::serve(r"\\.\pipe\smooth-nitro-test-group", "S-1-5-32-545", &mut Pretend::default()).is_err());
}
