//! kin.exe: the engine that runs machine code. The compiler (folder `compiler`) and everything
//! that the command `kin` does (folder `commands`) are written in Kinetica.

mod engine;
mod inside;
mod jit;
mod kir;
mod link;
mod llvm;
mod names;

fn main() {
    kinrt::set_args(std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect());
    let r = engine::commands().and_then(|t| if t.is_empty() { Ok(()) } else { engine::run(&t) });
    if let Err(e) = r {
        let _ = crossterm::terminal::disable_raw_mode();
        kinrt::flush();
        eprintln!("kin stopped: {e}\nplease keep what you did, it shows a mistake in Kinetica");
        std::process::exit(3);
    }
}
