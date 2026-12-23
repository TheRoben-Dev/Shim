// Hide the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    shim_lib::attach_console();
    let args = shim_lib::Args::parse(std::env::args().skip(1));
    if args.help {
        println!("{}", shim_lib::HELP);
        return;
    }
    shim_lib::run(args)
}
