use std::{
    env, fs,
    io::Write,
    path::Path,
    process::{Command, ExitCode, Stdio},
};

const HELP:&str="FluxLang 0.1.0\n  flux check FILE\n  flux ir FILE\n  flux run FILE\n  flux build FILE -o OUTPUT";

fn native(ir: &str, out: &Path) -> Result<(), String> {
    let mut child = Command::new(env::var_os("FLUX_CLANG").unwrap_or_else(|| "clang".into()))
        .args(["-O2", "-Wno-override-module", "-x", "ir", "-", "-o"])
        .arg(out)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start Clang: {e}. Set FLUX_CLANG to the compiler path"))?;
    let written = child.stdin.take().unwrap().write_all(ir.as_bytes());
    let status = child.wait().map_err(|e| e.to_string())?;
    written.map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("Clang failed ({status})"))
    }
}

fn cli() -> Result<u8, String> {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.is_empty() || args[0] == "--help" {
        println!("{HELP}");
        return Ok(0);
    }
    if args[0] == "--version" {
        println!("flux {}", env!("CARGO_PKG_VERSION"));
        return Ok(0);
    }
    match args[0].as_str() {
        "check" | "ir" | "run" if args.len() == 2 => {}
        "build" if args.len() == 4 && args[2] == "-o" => {}
        _ => return Err(HELP.into()),
    }
    let path = &args[1];
    let source = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let ir = fluxlang::compile(&source).map_err(|msg| format!("{path}:{msg}"))?;
    match args[0].as_str() {
        "check" => println!("OK {path}"),
        "ir" => print!("{ir}"),
        "build" => {
            let out = Path::new(&args[3]);
            if out.try_exists().map_err(|e| e.to_string())? || out.is_symlink() {
                return Err("output already exists, choose a new path".into());
            }
            native(&ir, out)?;
        }
        _ => {
            let root = env::temp_dir().join(format!(
                "flux-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos()
            ));
            let mut dir = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                dir.mode(0o700);
            }
            dir.create(&root).map_err(|e| e.to_string())?;
            let exe = root.join(format!("program{}", env::consts::EXE_SUFFIX));
            let result = native(&ir, &exe)
                .and_then(|_| Command::new(&exe).status().map_err(|e| e.to_string()));
            let _ = fs::remove_file(exe);
            let _ = fs::remove_dir(root);
            return Ok(result?.code().unwrap_or(1) as u8);
        }
    }
    Ok(0)
}
fn main() -> ExitCode {
    match cli() {
        Ok(code) => ExitCode::from(code),
        Err(msg) => {
            eprintln!("{msg}");
            ExitCode::FAILURE
        }
    }
}
