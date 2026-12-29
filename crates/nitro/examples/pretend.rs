//! A made-up laptop on the real pipe, to work on the panel without administrator rights: `pretend <your SID>`.
fn main() {
    let sid = std::env::args().nth(1).expect("the SID of your account; `whoami /user` prints it");
    if let Err(e) = smooth_nitro_helper::pipe::serve(smooth_core::nitro::PIPE, &sid, &mut smooth_nitro_helper::Pretend::default()) {
        eprintln!("{e}");
    }
}
