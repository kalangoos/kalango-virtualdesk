// callbacks of the windows are boxed closures with long types; naming each one adds nothing
#![allow(clippy::type_complexity)]

mod agent;
mod caller;
mod catalog;
mod gpu;
mod guard;
mod netconf;
mod guest;
mod gui;
mod i18n;
mod integrated;
mod library;
mod model;
mod oslogo;
mod perf;
mod qemu;
mod qmp;
mod selftest;
mod settings;
mod taint;
mod tools;
mod vnc;

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().collect();
    // run by an agent around kalangod (inside the agents' slice): only reading; machines change through kalangod's
    // vm.* tools, with their approvals (see caller.rs)
    if caller::in_agents_slice() {
        let rest = args.get(2..).unwrap_or_default();
        if args.get(1).map(String::as_str) == Some("ferramenta") && caller::read_only_call(rest) {
            return tools::cli(rest);
        }
        let why = i18n::tr("Agents use virtual machines through kalangod's vm.* tools (with their approvals), not by running Kalango VirtualDesk.");
        if args.get(1).map(String::as_str) == Some("ferramenta") {
            println!("{}", serde_json::json!({ "erro": why }));
        } else {
            eprintln!("{why}");
        }
        return std::process::ExitCode::FAILURE;
    }
    if args.get(1).map(String::as_str) == Some("ferramenta") {
        return tools::cli(&args[2..]);
    }
    if args.get(1).map(String::as_str) == Some("--testar-integrado") {
        let (Some(dir), Some(iso)) = (args.get(2), args.get(3)) else {
            eprintln!("uso: kalango-virtualdesk --testar-integrado <pasta> <imagem.iso>");
            return std::process::ExitCode::FAILURE;
        };
        return match selftest::integrated(std::path::Path::new(dir), std::path::Path::new(iso)) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(_) => std::process::ExitCode::FAILURE,
        };
    }
    // test helper: logs in on a live Alpine machine of the library and starts its guest agent (and the network)
    if args.get(1).map(String::as_str) == Some("--preparar-alpine") {
        let Some(id) = args.get(2) else { return std::process::ExitCode::FAILURE };
        let lib = library::Library::open_default();
        return match selftest::alpine_agent(&lib, id) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                std::process::ExitCode::FAILURE
            }
        };
    }
    // where the machines and the agents' rules live (from the passwd home; for checks and support)
    if args.get(1).map(String::as_str) == Some("--pastas") {
        println!(
            "{}",
            serde_json::json!({
                "maquinas": library::Library::open_default().root,
                "configuracao": library::kalango_config_dir().join("virtualdesk"),
            })
        );
        return std::process::ExitCode::SUCCESS;
    }
    if args.get(1).map(String::as_str) == Some("--testar-copias") {
        let (Some(dir), Some(iso)) = (args.get(2), args.get(3)) else {
            eprintln!("uso: kalango-virtualdesk --testar-copias <pasta> <imagem.iso>");
            return std::process::ExitCode::FAILURE;
        };
        return match selftest::copies(std::path::Path::new(dir), std::path::Path::new(iso)) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(_) => std::process::ExitCode::FAILURE,
        };
    }
    if args.get(1).map(String::as_str) == Some("--preparar-modelo") {
        let (Some(dir), Some(id)) = (args.get(2), args.get(3)) else {
            eprintln!("uso: kalango-virtualdesk --preparar-modelo <pasta-das-maquinas> <id>");
            return std::process::ExitCode::FAILURE;
        };
        return match selftest::prepare_template(std::path::Path::new(dir), id) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                std::process::ExitCode::FAILURE
            }
        };
    }
    if args.get(1).map(String::as_str) == Some("--testar-gpu") {
        let (Some(dir), Some(iso)) = (args.get(2), args.get(3)) else {
            eprintln!("uso: kalango-virtualdesk --testar-gpu <pasta> <imagem.iso>");
            return std::process::ExitCode::FAILURE;
        };
        return match selftest::gpu(std::path::Path::new(dir), std::path::Path::new(iso)) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(_) => std::process::ExitCode::FAILURE,
        };
    }
    if args.get(1).map(String::as_str) == Some("--testar-ajustes") {
        let (Some(dir), Some(iso)) = (args.get(2), args.get(3)) else {
            eprintln!("uso: kalango-virtualdesk --testar-ajustes <pasta> <imagem.iso>");
            return std::process::ExitCode::FAILURE;
        };
        return match selftest::settings(std::path::Path::new(dir), std::path::Path::new(iso)) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(_) => std::process::ExitCode::FAILURE,
        };
    }
    if args.get(1).map(String::as_str) == Some("--testar-baixar") {
        let Some(dir) = args.get(2) else {
            eprintln!("uso: kalango-virtualdesk --testar-baixar <pasta>");
            return std::process::ExitCode::FAILURE;
        };
        return match selftest::downloads(std::path::Path::new(dir)) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(e) => {
                println!("FAIL {e}");
                std::process::ExitCode::FAILURE
            }
        };
    }
    if args.get(1).map(String::as_str) == Some("--testar-rede") {
        let (Some(dir), Some(iso)) = (args.get(2), args.get(3)) else {
            eprintln!("uso: kalango-virtualdesk --testar-rede <pasta> <imagem.iso>");
            return std::process::ExitCode::FAILURE;
        };
        return match selftest::network(std::path::Path::new(dir), std::path::Path::new(iso)) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(_) => std::process::ExitCode::FAILURE,
        };
    }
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
    // a system's mark as PNG at a size (the design file takes the same pictures the app draws)
    if args.get(1).map(String::as_str) == Some("--logo-png") {
        if let (Some(i), Some(o), Some(px)) = (args.get(2), args.get(3), args.get(4).and_then(|p| p.parse::<u32>().ok())) {
            let svg =
                std::fs::read_to_string(i).unwrap_or_default().replacen("width=\"24\" height=\"24\"", &format!("width=\"{px}\" height=\"{px}\""), 1);
            match gtk::gdk::Texture::from_bytes(&gtk::glib::Bytes::from_owned(svg.into_bytes())) {
                Ok(t) => {
                    let _ = gtk::prelude::TextureExt::save_to_png(&t, o);
                    return std::process::ExitCode::SUCCESS;
                }
                Err(e) => eprintln!("{e}"),
            }
        }
        return std::process::ExitCode::FAILURE;
    }
    if args.get(1).map(String::as_str) == Some("--version") {
        println!("kalango-virtualdesk {}", env!("CARGO_PKG_VERSION"));
        return std::process::ExitCode::SUCCESS;
    }
    // from a launcher in the dock: --maquina <id> opens a machine, --abrir-app <id> <app> opens a program in it
    let open = args.iter().position(|a| a == "--maquina").and_then(|i| args.get(i + 1).cloned());
    let open_app = args.iter().position(|a| a == "--abrir-app").and_then(|i| Some((args.get(i + 1)?.clone(), args.get(i + 2)?.clone())));
    if gui::run(open, open_app) == gtk::glib::ExitCode::SUCCESS {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::FAILURE
    }
}
