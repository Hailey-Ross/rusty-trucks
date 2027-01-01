//! The mod kit: an app when started plain, commands when given one (`skate-mod-kit help`).
mod app;
mod art;
mod check;
mod cli;
mod starter;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a != "--snapshot") {
        std::process::exit(cli::run(&args));
    }
    #[cfg(windows)]
    close_own_console();
    if let Err(e) = app::run(&args) {
        eprintln!("The window could not open: {e}");
        eprintln!("The same tools work as commands: skate-mod-kit help");
        std::process::exit(1);
    }
}

/// A double click gives a console program its own black window. In a terminal the console has other owners and stays.
#[cfg(windows)]
fn close_own_console() {
    use windows_sys::Win32::System::Console::{FreeConsole, GetConsoleProcessList};
    let mut owners = [0u32; 2];
    // SAFETY: the list is ours and its length is passed; freeing a console this process owns alone affects no other.
    unsafe {
        if GetConsoleProcessList(owners.as_mut_ptr(), owners.len() as u32) == 1 {
            FreeConsole();
        }
    }
}
