use std::process::Command;
fn git(args: &[&str]) -> Option<String> {
    let o = Command::new("git").args(args).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string()).filter(|s| !s.is_empty())
}
fn main() {
    let n = git(&["rev-list", "--count", "HEAD"]).unwrap_or_else(|| "0".into());
    let h = git(&["rev-parse", "--short=8", "HEAD"]).unwrap_or_else(|| "nogit".into());
    println!("cargo:rustc-env=AF_BUILD=b{n}.{h}");
    println!("cargo:rerun-if-changed=../../.git/HEAD");
}
