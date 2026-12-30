use af_sdk_sys::*;
use std::mem::{offset_of, size_of};
use std::process::Command;

#[test]
fn c_header_matches_rust_layout() {
    let Some(vw) = std::env::var_os("ProgramFiles(x86)").map(|p| std::path::PathBuf::from(p).join("Microsoft Visual Studio/Installer/vswhere.exe")) else { return };
    let Ok(o) = Command::new(vw).args(["-latest", "-products", "*", "-property", "installationPath"]).output() else { return };
    let vc = std::path::PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()).join("VC/Auxiliary/Build/vcvars64.bat");
    if !vc.exists() {
        eprintln!("MSVC not found, skipping");
        return;
    }
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let inc = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sdk/include/arcticfox");
    let src = dir.join("layout.cpp");
    std::fs::write(&src, r#"#include <study.hpp>
#include <cstdio>
#include <cstddef>
#define P(n, v) std::printf("%s=%zu\n", n, (size_t)(v));
int main() {
 P("AfInput", sizeof(AfInput)) P("AfSubgraph", sizeof(AfSubgraph)) P("AfHeatBar", sizeof(AfHeatBar)) P("AfHost", sizeof(AfHost))
 P("AfQuote", sizeof(AfQuote)) P("AfDepth", sizeof(AfDepth)) P("AfTrade", sizeof(AfTrade)) P("AfPosition", sizeof(AfPosition)) P("AfFill", sizeof(AfFill)) P("AfOrder", sizeof(AfOrder)) P("host.order", offsetof(AfHost, order)) P("host.condition", offsetof(AfHost, condition)) P("ctx.event_price", offsetof(AfStudyCtx, event_price)) P("AfDraw", sizeof(AfDraw))
 P("trade.side", offsetof(AfTrade, side)) P("ctx.session", offsetof(AfStudyCtx, session)) P("ctx.now", offsetof(AfStudyCtx, now)) P("host.ask", offsetof(AfHost, ask))
 P("AfStudyCtx", sizeof(AfStudyCtx)) P("AfStudyDef", sizeof(AfStudyDef))
 P("ctx.tick_size", offsetof(AfStudyCtx, tick_size)) P("ctx.inputs", offsetof(AfStudyCtx, inputs)) P("ctx.subgraphs", offsetof(AfStudyCtx, subgraphs))
 P("ctx.persist", offsetof(AfStudyCtx, persist)) P("ctx.host", offsetof(AfStudyCtx, host)) P("ctx.error", offsetof(AfStudyCtx, error)) P("ctx.decl_flags", offsetof(AfStudyCtx, decl_flags))
 P("host.heat_bar", offsetof(AfHost, heat_bar)) P("sg.data", offsetof(AfSubgraph, data)) P("ctx.based_on", offsetof(AfStudyCtx, based_on)) P("ctx.brick", offsetof(AfStudyCtx, brick))
}"#).unwrap();
    let exe = dir.join("layout.exe");
    let cl = format!("call \"{}\" >nul && cl /nologo /EHsc /std:c++17 /I\"{}\" \"{}\" /Fo\"{}\\\\\" /Fe\"{}\" >nul && \"{}\"", vc.display(), inc.display(), src.display(), dir.display(), exe.display(), exe.display());
    use std::os::windows::process::CommandExt;
    let out = Command::new("cmd").raw_arg(format!("/S /C \"{cl}\"")).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
    let want: Vec<(&str, usize)> = vec![
        ("AfInput", size_of::<AfInput>()), ("AfSubgraph", size_of::<AfSubgraph>()), ("AfHeatBar", size_of::<AfHeatBar>()), ("AfHost", size_of::<AfHost>()),
        ("AfQuote", size_of::<AfQuote>()), ("AfDepth", size_of::<AfDepth>()), ("AfTrade", size_of::<AfTrade>()), ("AfPosition", size_of::<AfPosition>()), ("AfFill", size_of::<AfFill>()), ("AfOrder", size_of::<AfOrder>()), ("host.order", offset_of!(AfHost, order)), ("host.condition", offset_of!(AfHost, condition)), ("ctx.event_price", offset_of!(AfStudyCtx, event_price)), ("AfDraw", size_of::<AfDraw>()),
        ("trade.side", offset_of!(AfTrade, side)), ("ctx.session", offset_of!(AfStudyCtx, session)), ("ctx.now", offset_of!(AfStudyCtx, now)), ("host.ask", offset_of!(AfHost, ask)),
        ("AfStudyCtx", size_of::<AfStudyCtx>()), ("AfStudyDef", size_of::<AfStudyDef>()),
        ("ctx.tick_size", offset_of!(AfStudyCtx, tick_size)), ("ctx.inputs", offset_of!(AfStudyCtx, inputs)), ("ctx.subgraphs", offset_of!(AfStudyCtx, subgraphs)),
        ("ctx.persist", offset_of!(AfStudyCtx, persist)), ("ctx.host", offset_of!(AfStudyCtx, host)), ("ctx.error", offset_of!(AfStudyCtx, error)), ("ctx.decl_flags", offset_of!(AfStudyCtx, decl_flags)),
        ("host.heat_bar", offset_of!(AfHost, heat_bar)), ("sg.data", offset_of!(AfSubgraph, data)), ("ctx.based_on", offset_of!(AfStudyCtx, based_on)), ("ctx.brick", offset_of!(AfStudyCtx, brick)),
    ];
    let got = String::from_utf8_lossy(&out.stdout);
    for (k, v) in want {
        assert!(got.lines().any(|l| l == format!("{k}={v}")), "{k}: Rust says {v}, C header says: {}", got.lines().find(|l| l.starts_with(&format!("{k}="))).unwrap_or("missing"));
    }
}
