//! `smooth-nitro-helper --serve <SID>` answers one user's Smooth. It is meant to be started by Windows as SYSTEM.
//! `smooth-nitro-helper --status` prints one reading; needs administrator rights as well.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use smooth_core::nitro::{Ask, PIPE};
use smooth_nitro_helper::{acer, answer, pipe};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let fail = |why: &str| -> ! {
        eprintln!("{why}");
        std::process::exit(1)
    };
    if !acer::known_laptop() {
        fail("this is not a Nitro ANV15-51, and nothing else has been tried");
    }
    let mut f = acer::Acer::default();
    match args.iter().map(|s| s.as_str()).collect::<Vec<_>>()[..] {
        ["--serve", sid] => {
            if let Err(e) = pipe::serve(PIPE, sid, &mut f) {
                fail(&format!("cannot listen: {e}"));
            }
        }
        ["--status"] => match answer(&mut f, Ask::Status) {
            Some(r) => println!("{}", r.text()),
            None => fail("the firmware does not answer; is this running as administrator?"),
        },
        _ => fail("smooth-nitro-helper --serve <SID> | --status"),
    }
}
