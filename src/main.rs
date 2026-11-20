mod catalog;
mod guest;
mod i18n;
mod library;
mod model;
mod perf;
mod qemu;
mod qmp;
mod selftest;
mod vnc;

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--selftest") {
        let (Some(dir), Some(iso)) = (args.get(2), args.get(3)) else {
            eprintln!("uso: kalango-virtualdesk --selftest <pasta> <imagem.iso>");
            return std::process::ExitCode::FAILURE;
        };
        return match selftest::run(std::path::Path::new(dir), std::path::Path::new(iso)) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(_) => std::process::ExitCode::FAILURE,
        };
    }
    eprintln!("kalango-virtualdesk {}", env!("CARGO_PKG_VERSION"));
    std::process::ExitCode::SUCCESS
}
