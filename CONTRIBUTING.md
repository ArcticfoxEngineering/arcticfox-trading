# Contributing to Arcticfox Trading

Thank you for helping. The app is a beta, so reports from people who use it are worth as much as code.

## Report a bug or suggest something

Use the [issue forms](../../issues/new/choose). For a bug, the data source, the symbol and the bar type usually matter most, because many problems happen with one source only.

Before you post a screenshot or a log, remove your user name, account number and anything from `config.toml` or `arcticfox-settings.json`. Report security problems as described in [SECURITY.md](SECURITY.md), not in an issue.

## Send code

1. For anything bigger than a small fix, open an issue first. That way nobody builds something that won't be merged.
2. Keep a pull request to one topic.
3. Build and test it:

   ```powershell
   cargo build -p af-app -p af-indicators -p af-studies
   cargo test -p af-core -p af-chart -p af-indicators -p af-studies -p af-app
   ```

4. In the pull request, say what changes for the user and how you checked it. Add a screenshot if it can be seen.

Leave the version number and `CHANGELOG.md` alone. The maintainer updates both for each release.

You are responsible for what you send, so run it and read it first.

## Where things are

| Folder | What is in it |
|---|---|
| `crates/af-app` | The app: windows, charts, heatmap, Terminal |
| `crates/af-chart` | Bars, profiles and the heatmap engine |
| `crates/af-indicators` | Built-in indicators |
| `crates/af-core` | Data types, data files and simulated trading |
| `crates/af-free`, `crates/af-dtc` | Connections to free sources and to DTC servers |
| `crates/af-rithmic` | The stand-in for the Rithmic connection |
| `sdk` | What you need to write your own indicators |
| `web` | The handbook |
| `.github/stats` | The script that draws the project activity pictures in the README |

## What can't be merged

- Code, artwork or text taken from another trading program, including anything decompiled. Write it yourself from public documentation or a published formula.
- Files from a data provider's SDK, such as Rithmic's: libraries, headers, certificates, message definitions or server settings.
- Logins, API keys or recorded exchange data.
- Anything that sends a live order. That needs a design discussion first.

## License of your work

By sending a pull request you agree that your contribution is licensed under [Apache-2.0](LICENSE), as section 5 of that license describes.
