# Writing indicators as DLLs

An indicator can be a script (Analysis > Indicator Editor, no compiler needed) or a DLL written in Rust or C++ against the plugin interface, version 3 (`AF_ABI_VERSION` = 3.0). The Indicator Editor inside the program creates, builds and checks DLL projects with the same code as the command line below.

You need your own compiler: rustup (Rust) or "Build Tools for Visual Studio" with the MSVC x64 tools and a Windows SDK (C++). No other tool is needed; there is no CMake.

## Files

| path | content |
|---|---|
| `include/arcticfox/study.h` | C header of the interface, mirrors `crates/af-sdk-sys/src/lib.rs` |
| `include/arcticfox/study.hpp` | C++ wrapper `af::Ctx` over the header, header only |
| `crates/af-sdk` | Rust wrapper (`Ctx`, `export_studies!`, `af_sdk::ta` averages) |
| `crates/af-sdk-sys` | the C structs for Rust; `af-sdk` depends on it |
| `templates/` | what `indicator new` copies: `lib.rs.tmpl`, `Cargo.toml.tmpl`, `study.cpp.tmpl` |

## Command line

    arcticfox indicator new --lang rust MyIndicator
    arcticfox indicator new --lang cpp MyIndicator
    arcticfox indicator build MyIndicator          (add --release for Rust)
    arcticfox indicator check Indicators\MyIndicator_64.dll
    arcticfox indicator list
    arcticfox indicator trust some.dll

`build` compiles, loads the result once to check the interface, trusts it and copies it to `Indicators\` beside `arcticfox.exe` as `<name>_64.dll`. A running program picks it up within a moment and calculates it again; no restart. `AF_STUDIES_DIR` changes the target folder, `AF_SDK` the folder of this SDK. `study` works as a name for `indicator`.

A DLL that you did not build here loads only after `indicator trust`. That is a consent check, not a sandbox: a DLL runs inside the program with your rights, and a crash in it ends the program.

## Shape of an indicator

Rust:

    use af_sdk::*;
    fn simple_ma(sc: &mut Ctx) {
        let n = sc.input_int(0, "Length", 20, 1..=5000) as usize;
        sc.subgraph(0, "MA", Draw::Line, rgb(255, 170, 0), 2);
        if sc.set_defaults() { return; }
        let i = sc.index();
        if i + 1 < n { return; }
        sc.sg(0)[i] = (0..n).map(|k| sc.close(i - k)).sum::<f64>() / n as f64;
    }
    export_studies! { ("user.my_ma", "My MA", 1, simple_ma), }

C++ (`#include <arcticfox/study.hpp>`; build with `cl /LD /EHsc /std:c++17 /I<sdk>\include`):

    AF_STUDY(simple_ma) { ... same calls on `sc` ... }
    AF_EXPORT_STUDIES(AF_ENTRY("user.my_ma", "My MA", 1, simple_ma))

Rules:
- The first call after the indicator is added has `set_defaults()` true: declare inputs and subgraphs, then return. Later calls calculate bar `index()`; a full recalculation goes from bar 0, an update from `update_start`. Read only bars up to `index()`.
- Inputs and subgraphs are numbered from 0. Ids (`"user.my_ma"`) are saved in chartbooks and must stay the same; do not start them with `arcticfox.`.
- Undefined values are NaN. Subgraph `extra` arrays keep values between calls.
- A Rust panic or C++ exception is caught and shown as a failed indicator with its text.
- Orders sent from an indicator go to the simulated account, and only while automatic trading is on. Nothing reaches a broker.

## Interface

The interface is frozen per major version. `AfHost` only grows at its end and has `size` first; check `host->size` before you use a newer function. The host loads a DLL whose major equals its own and whose minor is not newer. If you change `crates/af-sdk-sys/src/lib.rs`, change `study.h` and `study.hpp` too; `crates/af-cli/tests/abi_layout.rs` compares sizes and offsets of the header with the Rust structs.

Host functions (Rust name in `Ctx`, C++ method of the same name in `af::Ctx`): `alert`, `log`, `heat_bar`, `study`, `chart`, `chart_study`, `vap`, `quote`, `depth`, `trades`, `fills`, `charts`, `position`, `name`, `ask`, `order`, `menu`, `condition`, `draw`, `text`, `text_fixed`, `text_bar`, `line`. Context: `session`, `bar_type`, `now`, `based_on`, `event`, `point_value`, `bar_seconds`, `chart_number`. Differences: in Rust `Ctx::chart(chart, what)` returns a slice, in C++ a pointer to `array_size` values; Rust `input_study` returns the study and its subgraph, C++ returns the study and the subgraph is the input in the next slot.
