#![forbid(unsafe_code)]

//! SigmaOS-kernelstub — thin CLI entry point.
//!
//! Usage:
//!   sigmaos-kernelstub sync [--modules DIR] [--esp DIR]
//!       [--cmdline "..."] [--prefix sigmaos] [--dry-run]
//!   sigmaos-kernelstub entries [--esp DIR]   list boot entries
//!   sigmaos-kernelstub prune [--esp DIR] [--keep ID ...]
//!
//! Defaults: --modules /lib/modules, --esp /boot/efi (or /
//! when the ESP is the root), --cmdline from /proc/cmdline,
//! --prefix sigmaos.

use sigmaos_kernelstub_lib::stub::{self, Fs};
use sigmaos_kernelstub_lib::{Component, ComponentLifecycle};

const USAGE: &str = "\
sigmaos-kernelstub — atomic ESP kernel/initrd sync + boot entries

Usage:
  sigmaos-kernelstub sync [--modules DIR] [--esp DIR]
      [--cmdline STR] [--prefix STR] [--dry-run]
  sigmaos-kernelstub entries [--esp DIR]
  sigmaos-kernelstub prune [--esp DIR] [--keep ID]...

Options:
  --modules DIR   kernel modules dir (default /lib/modules)
  --esp DIR       ESP root (default /boot/efi, falls back to /)
  --cmdline STR   kernel command line (default: /proc/cmdline)
  --prefix STR    entry id prefix (default sigmaos)
  --keep ID       entry id to preserve (repeatable)
  --dry-run       plan only, write nothing
  --json          machine-readable output
  --help          this text
  --version       version
";

struct Cli {
    modules: String,
    esp: Option<String>,
    cmdline: Option<String>,
    prefix: String,
    keep: Vec<String>,
    dry_run: bool,
    json: bool,
    positional: Vec<String>,
}

fn parse_cli(args: &[String]) -> Result<Cli, String> {
    let mut c = Cli {
        modules: "/lib/modules".into(),
        esp: None,
        cmdline: None,
        prefix: "sigmaos".into(),
        keep: Vec::new(),
        dry_run: false,
        json: false,
        positional: Vec::new(),
    };
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let val = |i: &mut usize| -> Result<String, String> {
            *i += 1;
            args.get(*i)
                .cloned()
                .ok_or_else(|| format!("{a} requires a value"))
        };
        match a {
            "--modules" => c.modules = val(&mut i)?,
            "--esp" => c.esp = Some(val(&mut i)?),
            "--cmdline" => c.cmdline = Some(val(&mut i)?),
            "--prefix" => c.prefix = val(&mut i)?,
            "--keep" => c.keep.push(val(&mut i)?),
            "--dry-run" => c.dry_run = true,
            "--json" => c.json = true,
            "--help" | "-h" => return Err("__help".into()),
            "--version" | "-V" => return Err("__version".into()),
            s if s.starts_with('-') => return Err(format!("unknown option: {s}")),
            s => c.positional.push(s.to_string()),
        }
        i += 1;
    }
    Ok(c)
}

fn esp_root(cli: &Cli) -> String {
    cli.esp.clone().unwrap_or_else(|| {
        // Prefer /boot/efi when it exists, else treat / as ESP root.
        if std::path::Path::new("/boot/efi").is_dir() {
            "/boot/efi".into()
        } else {
            "/".into()
        }
    })
}

fn cmdline_or_default(cli: &Cli) -> String {
    cli.cmdline.clone().unwrap_or_else(|| {
        std::fs::read_to_string("/proc/cmdline")
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| "root=/dev/sda1".into())
    })
}

fn main() {
    let mut component = Component::new();
    if let Err(e) = component.init() {
        eprintln!("sigmaos-kernelstub: {e}");
        std::process::exit(1);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cli = match parse_cli(&args) {
        Ok(c) => c,
        Err(e) => {
            match e.as_str() {
                "__help" => print!("{USAGE}"),
                "__version" => println!("sigmaos-kernelstub {}", env!("CARGO_PKG_VERSION")),
                _ => {
                    eprintln!("sigmaos-kernelstub: {e}");
                    eprint!("{USAGE}");
                    std::process::exit(2);
                }
            }
            return;
        }
    };
    let cmd = cli.positional.first().map(String::as_str).unwrap_or("sync");
    let esp = esp_root(&cli);
    let fs = Fs::at(&esp);
    let code = match cmd {
        "sync" => {
            let modules = std::path::PathBuf::from(&cli.modules);
            match stub::discover_kernels(&modules) {
                Ok(kernels) => {
                    let cmdline = cmdline_or_default(&cli);
                    match stub::sync_all(&fs, &kernels, &cmdline, &cli.prefix, cli.dry_run) {
                        Ok(plans) => {
                            if cli.json {
                                let arr: Vec<String> = plans
                                    .iter()
                                    .map(|p| {
                                        format!(
                                            "{{\"kernel\":\"{}\",\"initrd\":{},\"entry\":\"{}\"}}",
                                            p.kernel_dest,
                                            p.initrd_dest
                                                .as_ref()
                                                .map(|d| format!("\"{d}\""))
                                                .unwrap_or("null".into()),
                                            p.entry_dest
                                        )
                                    })
                                    .collect();
                                println!("[{}]", arr.join(","));
                            } else if cli.dry_run {
                                print!("{}", stub::plans_text(&plans));
                                eprintln!("(dry-run: nothing written)");
                            } else {
                                println!("synced {} kernel(s) to {esp}", plans.len());
                                print!("{}", stub::plans_text(&plans));
                            }
                            0
                        }
                        Err(e) => {
                            eprintln!("sigmaos-kernelstub: {e}");
                            1
                        }
                    }
                }
                Err(e) => {
                    eprintln!("sigmaos-kernelstub: cannot scan {}: {e}", cli.modules);
                    1
                }
            }
        }
        "entries" => {
            let mut names = fs.list("loader/entries");
            names.sort();
            for n in names {
                if n.ends_with(".conf") {
                    println!("{n}");
                }
            }
            0
        }
        "prune" => {
            let keep = cli.keep.clone();
            match stub::prune_entries(&fs, &keep) {
                Ok(removed) => {
                    for id in &removed {
                        println!("removed {id}");
                    }
                    if cli.json {
                        println!("{{\"removed\":{}}}", removed.len());
                    }
                    0
                }
                Err(e) => {
                    eprintln!("sigmaos-kernelstub: {e}");
                    1
                }
            }
        }
        other => {
            eprintln!("sigmaos-kernelstub: unknown command '{other}'");
            eprint!("{USAGE}");
            2
        }
    };
    std::process::exit(code);
}
