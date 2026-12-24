#![cfg_attr(windows, windows_subsystem = "windows")]
// (& before |, << before +: the tables of bits read better without the parentheses)
#![allow(clippy::precedence, clippy::too_many_arguments, clippy::type_complexity)]
mod aea; mod amp; mod apfs; mod bootimg; mod camera; mod codec; mod emu; mod engine; mod ext4; mod firmware; mod identity; mod jobs; mod keys; mod kit; mod languages;
mod mkapfs; mod num; mod pac; mod plist; mod pool; mod small; mod source; mod stop; mod sysimage; mod usf; mod userdata; mod zip;
mod cli; mod fastboot; mod gui; mod texts;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(windows)] // (a program with a window has no console of its own: take the one it was started from)
    if !args.is_empty() {
        unsafe { windows_sys::Win32::System::Console::AttachConsole(windows_sys::Win32::System::Console::ATTACH_PARENT_PROCESS) };
    }
    std::process::exit(cli::run(&args));
}
