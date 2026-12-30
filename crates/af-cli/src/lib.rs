use af_chart::study_host::{file_hash, Plugin};
use std::path::{Path, PathBuf};
use std::process::Command;

const CPP_TMPL: &str = include_str!("../../../sdk/templates/study.cpp.tmpl");
const CARGO_TMPL: &str = include_str!("../../../sdk/templates/Cargo.toml.tmpl");
const RS_TMPL: &str = include_str!("../../../sdk/templates/lib.rs.tmpl");

pub const HELP: &str = "arcticfox indicator <command>  (alias: study)
  new --lang cpp|rust <name>   create ./<name> from a template
  build [--release] [dir]      compile the indicator in dir (default .) and install it into Indicators/
  check <dll>                  load an indicator DLL and print its ABI, indicators, inputs and subgraphs
  list                         indicators installed in Indicators/
  trust <dll>                  allow the app to load a DLL you did not build here
environment: AF_STUDIES_DIR overrides the install folder, AF_SDK the SDK folder";

fn exe_dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default()
}
pub fn studies_dir() -> PathBuf {
    std::env::var_os("AF_STUDIES_DIR").map(PathBuf::from).unwrap_or_else(|| exe_dir().join("Indicators"))
}

fn sdk_root() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("AF_SDK") {
        return Some(PathBuf::from(p));
    }
    let mut d = exe_dir();
    for _ in 0..6 {
        if d.join("sdk/include/arcticfox/study.h").exists() {
            return Some(d.join("sdk"));
        }
        if !d.pop() {
            break;
        }
    }
    None
}
fn rust_sdk_crates(sdk: &Path) -> PathBuf {
    let bundled = sdk.join("crates");
    if bundled.join("af-sdk").exists() { bundled } else { sdk.parent().unwrap_or(sdk).join("crates") }
}

fn trust_list(dir: &Path) -> PathBuf {
    std::path::absolute(dir).ok().and_then(|d| Some(d.parent()?.join("trusted-indicators.txt"))).unwrap_or_else(|| "trusted-indicators.txt".into())
}
pub fn trusted(dir: &Path, hash: &str) -> bool {
    std::fs::read_to_string(trust_list(dir)).is_ok_and(|s| s.lines().any(|l| l.trim() == hash))
}
pub fn trust(dir: &Path, hash: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    if trusted(dir, hash) {
        return Ok(());
    }
    use std::io::Write;
    writeln!(std::fs::OpenOptions::new().create(true).append(true).open(trust_list(dir))?, "{hash}")
}

pub fn valid_name(n: &str) -> bool {
    !n.is_empty() && n.len() <= 40 && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !n.starts_with(|c: char| c.is_ascii_digit())
}

pub fn run(args: &[String]) -> i32 {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let r = match a.as_slice() {
        ["new", rest @ ..] => cmd_new(rest),
        ["build", rest @ ..] => cmd_build(rest),
        ["check", dll] => cmd_check(Path::new(dll)),
        ["list"] => cmd_list(),
        ["trust", dll] => file_hash(Path::new(dll)).map_err(|e| e.to_string()).and_then(|h| trust(&studies_dir(), &h).map_err(|e| e.to_string())).map(|_| println!("trusted {dll}")),
        _ => {
            println!("{HELP}");
            return if a.is_empty() { 0 } else { 2 };
        }
    };
    match r {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("error: {e}");
            1
        }
    }
}

fn cmd_new(a: &[&str]) -> Result<(), String> {
    let (lang, name) = match a {
        ["--lang", l, n] => (*l, *n),
        _ => return Err("usage: indicator new --lang cpp|rust <name>".into()),
    };
    create(lang, name, Path::new("."))?;
    println!("created {name}/  next: arcticfox indicator build {name}");
    Ok(())
}
pub fn create(lang: &str, name: &str, parent: &Path) -> Result<PathBuf, String> {
    if !valid_name(name) {
        return Err("name: letters, digits, underscore; must not start with a digit".into());
    }
    let dir = parent.join(name);
    if dir.exists() {
        return Err(format!("{name} already exists"));
    }
    let sdk = sdk_root().ok_or("SDK not found: set AF_SDK or run from the Arcticfox folder")?;
    let fill = |t: &str, sdk_path: &str| t.replace("{{NAME}}", name).replace("{{SDK_PATH}}", sdk_path);
    match lang {
        "cpp" => {
            std::fs::create_dir_all(dir.join("src")).map_err(|e| e.to_string())?;
            std::fs::write(dir.join("src").join(format!("{name}.cpp")), fill(CPP_TMPL, "")).map_err(|e| e.to_string())?;
            std::fs::write(dir.join("arcticfox.toml"), format!("lang = \"cpp\"\nsdk = {:?}\n", sdk.display().to_string())).map_err(|e| e.to_string())?;
        }
        "rust" => {
            std::fs::create_dir_all(dir.join("src")).map_err(|e| e.to_string())?;
            let crates = rust_sdk_crates(&sdk).display().to_string().replace('\\', "/");
            std::fs::write(dir.join("Cargo.toml"), fill(CARGO_TMPL, &crates)).map_err(|e| e.to_string())?;
            std::fs::write(dir.join("src/lib.rs"), fill(RS_TMPL, "")).map_err(|e| e.to_string())?;
            std::fs::write(dir.join("arcticfox.toml"), "lang = \"rust\"\n").map_err(|e| e.to_string())?;
        }
        _ => return Err("--lang must be cpp or rust".into()),
    }
    Ok(dir)
}

fn read_cfg(dir: &Path) -> Result<(String, Option<PathBuf>), String> {
    let t = std::fs::read_to_string(dir.join("arcticfox.toml")).map_err(|_| format!("{}: no arcticfox.toml, not a study folder", dir.display()))?;
    let get = |k: &str| t.lines().find_map(|l| l.strip_prefix(&format!("{k} = "))).map(|v| v.trim().trim_matches('"').to_string());
    Ok((get("lang").unwrap_or_default(), get("sdk").map(PathBuf::from)))
}

fn cmd_build(a: &[&str]) -> Result<(), String> {
    let dir = PathBuf::from(a.iter().find(|x| !x.starts_with("--")).copied().unwrap_or("."));
    build(&dir, a.contains(&"--release"), &studies_dir()).map(|s| println!("{s}"))
}
pub fn build(dir: &Path, release: bool, out: &Path) -> Result<String, String> {
    let (lang, sdk) = read_cfg(dir)?;
    let name = std::fs::canonicalize(dir).ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).ok_or("bad dir")?;
    let built = match lang.as_str() {
        "cpp" => build_cpp(dir, &name, sdk.or_else(sdk_root).ok_or("SDK not found")?)?,
        "rust" => build_rust(dir, &name, release)?,
        _ => return Err("arcticfox.toml: unknown lang".into()),
    };
    let info = Plugin::load(&built, None).map_err(|e| format!("built, but it does not load: {e}"))?;
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let dest = out.join(format!("{name}_64.dll"));
    trust(out, &file_hash(&built).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::copy(&built, &dest).map_err(|e| format!("copy to {}: {e}", dest.display()))?;
    Ok(format!("installed {}: {}", dest.display(), info.studies.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", ")))
}

const NO_WINDOW: u32 = 0x0800_0000;
fn find_vcvars() -> Option<PathBuf> {
    use std::os::windows::process::CommandExt;
    let vw = PathBuf::from(std::env::var_os("ProgramFiles(x86)")?).join("Microsoft Visual Studio/Installer/vswhere.exe");
    let out = Command::new(vw).creation_flags(NO_WINDOW).args(["-latest", "-products", "*", "-requires", "Microsoft.VisualStudio.Component.VC.Tools.x86.x64", "-property", "installationPath"]).output().ok()?;
    let p = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()).join("VC/Auxiliary/Build/vcvars64.bat");
    p.exists().then_some(p)
}

fn build_cpp(dir: &Path, name: &str, sdk: PathBuf) -> Result<PathBuf, String> {
    let vcvars = find_vcvars().ok_or("MSVC not found. Install 'Build Tools for Visual Studio' with the 'MSVC v143 x64/x86 build tools' and a Windows SDK: https://aka.ms/vs/17/release/vs_BuildTools.exe")?;
    let srcs: Vec<String> = std::fs::read_dir(dir.join("src")).map_err(|e| e.to_string())?.flatten()
        .map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "cpp")).map(|p| format!("\"{}\"", p.display())).collect();
    if srcs.is_empty() {
        return Err("no .cpp files in src/".into());
    }
    let obj = dir.join("build");
    std::fs::create_dir_all(&obj).map_err(|e| e.to_string())?;
    let dll = obj.join(format!("{name}.dll"));
    let cl = format!(
        "call \"{}\" >nul && cl /nologo /LD /O2 /EHsc /std:c++17 /I\"{}\" {} /Fo\"{}\\\\\" /Fe\"{}\" /link /nologo",
        vcvars.display(), sdk.join("include").display(), srcs.join(" "), obj.display(), dll.display()
    );
    use std::os::windows::process::CommandExt;
    let o = Command::new("cmd").raw_arg(format!("/S /C \"{cl}\"")).creation_flags(NO_WINDOW).output().map_err(|e| e.to_string())?;
    if !o.status.success() {
        return Err(format!("compile failed:\n{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)));
    }
    Ok(dll)
}

fn build_rust(dir: &Path, name: &str, release: bool) -> Result<PathBuf, String> {
    use std::os::windows::process::CommandExt;
    let home = std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".cargo/bin/cargo.exe")).filter(|p| p.exists());
    let mut c = Command::new(home.unwrap_or_else(|| "cargo".into()));
    c.arg("build").current_dir(dir).creation_flags(NO_WINDOW);
    if release {
        c.arg("--release");
    }
    let o = c.output().map_err(|e| format!("cargo not found ({e}). Install Rust from https://rustup.rs"))?;
    if !o.status.success() {
        return Err(format!("cargo build failed:\n{}", String::from_utf8_lossy(&o.stderr)));
    }
    let target = std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from).unwrap_or_else(|| dir.join("target"));
    let p = target.join(if release { "release" } else { "debug" }).join(format!("{}.dll", name.replace('-', "_")));
    p.exists().then_some(p).ok_or_else(|| "build ok but DLL not found".into())
}

fn cmd_check(dll: &Path) -> Result<(), String> {
    let p = Plugin::load(dll, None).map_err(|e| e.to_string())?;
    println!("{}: ABI ok (host {:#x})", dll.display(), af_sdk_sys::AF_ABI_VERSION);
    for s in &p.studies {
        let inst = af_chart::study_host::StudyInstance::new(s);
        println!("  {} \"{}\" v{}", s.id, s.name, s.version);
        for i in inst.inputs() {
            println!("    input   {:<28} default {} range {}..{}", i.name, i.value, i.min, i.max);
        }
        for g in inst.subgraphs() {
            println!("    output  {:<28} style {} color #{:06x}", g.name, g.style, g.color);
        }
        if let Some(e) = inst.failed {
            return Err(format!("{} failed in set_defaults: {e}", s.id));
        }
    }
    Ok(())
}

fn cmd_list() -> Result<(), String> {
    let dir = studies_dir();
    for e in std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?.flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("dll")) {
            if !file_hash(&p).is_ok_and(|h| trusted(&dir, &h)) { println!("{}: not trusted, not loaded", p.display()); continue; }
            match Plugin::load(&p, None) {
                Ok(pl) => println!("{}: {}", p.display(), pl.studies.iter().map(|s| s.id.as_str()).collect::<Vec<_>>().join(", ")),
                Err(e) => println!("{}: {e}", p.display()),
            }
        }
    }
    Ok(())
}
