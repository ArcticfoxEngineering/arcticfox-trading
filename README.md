<h1 align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/hero-dark.svg"><img src="docs/images/hero-light.svg" alt="Arcticfox Trading" width="100%"></picture>
</h1>

<p align="center">
  <b>See the orders behind the price.</b> Arcticfox Trading is a free Windows app for reading order flow in futures and crypto. Footprint, order book heatmap, depth of market and options exposure sit next to your normal charts, in one program written in Rust.
</p>

<p align="center">
  <a href="../../releases"><picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/download-dark.svg">
    <img src="docs/images/download-light.svg" alt="Download for Windows" height="60">
  </picture></a>
</p>

<p align="center">
  <a href="../../releases"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/badges/version-dark.svg"><img src="docs/images/badges/version-light.svg" alt="Version 0.4.1 beta" height="32"></picture></a>
  <a href="#install"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/badges/windows-dark.svg"><img src="docs/images/badges/windows-light.svg" alt="Windows 10 and 11, 64-bit" height="32"></picture></a>
  <a href="LICENSE"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/badges/license-dark.svg"><img src="docs/images/badges/license-light.svg" alt="License: Apache-2.0" height="32"></picture></a>
  <a href="#current-limits"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/badges/orders-dark.svg"><img src="docs/images/badges/orders-light.svg" alt="Orders are simulated" height="32"></picture></a>
</p>

<p align="center">
  <a href="#install">Install</a> · <a href="#what-you-can-do-with-it">Features</a> · <a href="#regime">Regime</a> · <a href="#arcticfox-terminal">Terminal</a> · <a href="#data-sources">Data sources</a> · <a href="#build-from-source">Build from source</a> · <a href="CONTRIBUTING.md">Contributing</a>
</p>

> [!IMPORTANT]
> Version 0.4.1 is a beta. Orders are simulated on your own computer, and the app sends no order to any broker or exchange.

![The order book heatmap with trades drawn on top](docs/images/heatmap.gif)

<sub>Bitcoin on Binance, sped up: 41 seconds of the market in 9.</sub>

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/facts-dark.svg"><img src="docs/images/facts-light.svg" alt="More than 600 indicators, 18 free crypto feeds, 10 window layouts, handbook in 10 languages" width="100%"></picture>

More than 600 built-in indicators, 18 free crypto feeds, 10 window layouts and a handbook in 10 languages.

## What you can do with it

### <img src="docs/images/icons/heatmap.svg" width="32" align="top" alt=""> Read the heatmap

See where orders are waiting at every price, how that changes over time, and each trade drawn at its size.

![Order book heatmap of the E-mini S&P 500 future](docs/images/heatmap.png)

### <img src="docs/images/icons/footprint.svg" width="32" align="top" alt=""> Open the footprint

See bid and ask volume at each price inside a bar.

![Footprint chart](docs/images/footprint.png)

### <img src="docs/images/icons/profile.svg" width="32" align="top" alt=""> Find where volume sits

Put a volume profile or a TPO profile on the chart.

![Volume profile and TPO profile](docs/images/profiles.png)

### <img src="docs/images/icons/options.svg" width="32" align="top" alt=""> See options exposure

Gamma and delta exposure by strike, with the call wall, put wall and zero gamma marked on the chart.

![Options exposure by strike](docs/images/options.png)

<sub>E-mini S&P 500 future with SPX options. Strikes sit at their own price and are not shifted to the future.</sub>

### <img src="docs/images/icons/depth.svg" width="32" align="top" alt=""> Watch the book

Follow depth of market, and time and sales, beside your other charts.

![Six charts in one window, two of them with depth of market](docs/images/workspace.png)

<sub>The two charts with depth of market show Bitcoin.</sub>

<sub>Screenshots were taken with version 0.2.0.</sub>

<table>
  <tr>
    <td width="50%" valign="top"><img src="docs/images/icons/practice.svg" width="32" align="top" alt=""> <b>Practise</b><br>Place simulated orders with targets and stops, replay past sessions and run back tests.</td>
    <td width="50%" valign="top"><img src="docs/images/icons/script.svg" width="32" align="top" alt=""> <b>Make it yours</b><br>Choose from more than 600 built-in indicators, or write your own in the app's script editor, in Rust or in C++ (<a href="sdk/README.md">SDK</a>). Pick one of 25 colour templates, or change one and keep it.</td>
  </tr>
</table>

Charts come in time, tick, volume, range, reversal, delta, Renko and point and figure bars.

## Ten ways to lay out your screen

The same charts and commands can be arranged in ten ways. Switch whenever you like: each layout keeps its own arrangement.

| Layout | Layout |
|---|---|
| Command Line And Tiles | Table: Symbols And Views |
| Menus And Control Bars | Tracks On One Time Axis |
| One Chart, Functions At The Edges | Journal: A Page For Every Day |
| Events Of All Charts | Boxes And Wires |
| One Price Axis For All Lanes | Map: Every Chart Has A Place |

You find them under **Global Settings > Display**.

## Regime

<p>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/regime-plate-dark.svg">
    <img src="docs/images/regime-plate-light.svg" alt="Regime. Created by The Professor, as a special dedication to Arcticfox Trading." width="100%">
  </picture>
</p>

Regime is an indicator created by **The Professor**, as a special dedication to Arcticfox Trading.

It looks back over recent TPO profiles and keeps the value area high, point of control and value area low that price has not touched since. Each level stays on the chart with its price and its age, and goes away once price reaches it.

- **Market state:** a small panel says whether touches of old levels have lately turned back (fade) or gone through (breakout), and whether the market is trending or in a range.
- **Reading at each level:** blue for a fade, orange for a breakout, with buy or sell. Grey means it gives no reading there.

It was worked out on British pound futures, so test it before you rely on it in another market. It places no orders.

![The Regime indicator with its panel and levels on a candle chart](docs/images/regime.png)

<sub>British pound futures (6B), 2 hours per candle.</sub>

## Arcticfox Terminal

The Terminal is a second window. You type a short command and it answers with market data or public economic data.

![Arcticfox Terminal](docs/images/terminal.png)

| Type | What you get |
|---|---|
| `RELEASE CPI` | The last twelve US inflation results, from the Bureau of Labor Statistics |
| `CALENDAR TODAY` | Today's economic releases |
| `ES CHART 5M` | A 5-minute chart of the E-mini S&P 500 |
| `NQ OPTIONS 30` | The options of the Nasdaq future that expire closest to 30 days from now |

`HELP` lists every command. The last two examples need a futures connection.

## Install

You need 64-bit Windows 10 or later.

1. Download `ArcticfoxTrading-Setup-0.4.1.exe` from [Releases](../../releases).
2. Check the file. It isn't signed yet, so Windows may show a warning when you open it. Run this in PowerShell and compare the result with the SHA-256 on the release page:

   ```powershell
   Get-FileHash .\ArcticfoxTrading-Setup-0.4.1.exe
   ```

3. Install and start the app; it needs no account. Then open **Global Settings > Data/Trade Service Settings** and choose a data source.
4. Press **F11** to connect, and open a chart with **File > Find Symbol**.

**Rithmic login fails although your user name and password are right?** Ask your broker or prop firm to permit the application name `Arcticfox`. A good check is to log in with the same account in R | Trader Pro: if that works and Arcticfox doesn't, the permission is the likely cause.

The app includes a handbook in ten languages. For a sense of scale, 101 charts with 500 indicators used 506 MB of memory in our test on a two-core laptop (26 December 2026, shortly before 0.2.0).

## Data sources

| Source | What you need | What it gives |
|---|---|---|
| Free Exchanges | Nothing | Live trades, order book and history from 18 public crypto feeds, with no exchange account |
| Simulated Data | Nothing | A made-up market for trying the app |
| Rithmic | Your own Rithmic login | Futures data and history, in the installer version only |
| DTC Service | A program that runs a DTC server | Whatever data that program provides |

Options exposure uses CME options through Rithmic, options of crypto exchanges, and US stock and index options from the OCC. Open interest is published once a day.

## Your data

The app needs no account. It makes a random token for itself, taken from nothing on your PC, and uses it to fetch past market depth and options from the Arcticfox server, free of charge. The server counts requests by that token and can bar it. Recordings of single trades are not handed out. The server side of the free data is still being switched on; until then none arrives.

Your Rithmic login is kept on your PC only, with the password encrypted for your Windows account. It goes to Rithmic when you connect and never to the Arcticfox server.

Usage data is sent automatically, with no switch for it, to the Arcticfox server, and to a server of your own if you set its address and certificate fingerprint. It holds a random number of the install, version, country, hours of use, functions, indicators, chart types, symbols, kind of feed and your rating, and goes with the random token. Names, logins, passwords, trading accounts, orders, file paths and text of scripts are not in it. A notice says so once, and General Settings > Usage Data shows it at any time. If you answered No in an earlier version, nothing is sent.

The app asks GitHub for new versions at its start and every few hours. It installs one only after you choose **Update Now**, and only if the setup carries the signature of Arcticfox. **Help > Check for Updates** looks at once. Versions up to 0.4.0 have no updater: install 0.4.1 by hand once.

## Build from source

You need a current stable [Rust](https://www.rust-lang.org/tools/install) toolchain and the Visual Studio C++ build tools.

```powershell
cargo build --release -p af-app -p af-indicators -p af-studies
.\target\release\arcticfox.exe
```

Anyone may use this source code under [Apache-2.0](LICENSE). It doesn't include Rithmic's SDK: the libraries aren't ours to publish, so this repository contains a stand-in for that part, and a version you build from it can't log in to Rithmic. The other data sources don't depend on it.

To connect your own build to Rithmic, you need your own SDK access from Rithmic and you have to pass Rithmic's conformance test yourself, naming Arcticfox as the intermediary software.

## Current limits

- **Live orders:** there are none. Order entry is a simulation.
- **Rithmic:** Arcticfox has passed Rithmic's conformance test. The login has been tried with Rithmic Paper Trading and Rithmic Test; other systems haven't been tried.
- **Oil and US GDP figures in the Terminal:** these pages need your own free API keys from the EIA and the BEA, and haven't been tested with live figures yet.
- **Few computers so far:** if something breaks on yours, please [open an issue](../../issues).

## Project activity

<a href="../../pulse"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../raw/stats/stats-dark.svg">
  <img src="../../raw/stats/stats-light.svg" alt="Commits, latest release and other totals of this repository" width="100%">
</picture></a>

<a href="../../commits"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../raw/stats/calendar-dark.svg">
  <img src="../../raw/stats/calendar-light.svg" alt="Calendar of commits in the last 26 weeks" width="100%">
</picture></a>

<a href="../../graphs/contributors"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../raw/stats/contributors-dark.svg">
  <img src="../../raw/stats/contributors-light.svg" alt="Everyone who has contributed to this repository" width="100%">
</picture></a>

These pictures are redrawn from this repository's own data after every change and once a day.

## Contributing

Bug reports from real use help the most right now. Read [CONTRIBUTING.md](CONTRIBUTING.md) before you open a pull request, and [SECURITY.md](SECURITY.md) if you found a security problem.

## License and notices

Copyright 2026 The Professor and the Arcticfox Trading contributors. The code is licensed under [Apache-2.0](LICENSE): you can use, change and sell it, as long as you keep the license and the credits in [NOTICE](NOTICE). The Arcticfox name and fox logo aren't part of that license, and [NAME-POLICY.md](NAME-POLICY.md) says when to ask first.

Arcticfox Trading is an independent project. It is not made or endorsed by Rithmic, and it has no connection with the Arctic Fox browser or other products with a similar name. Trading futures can cost you more than you put in, and nothing here is financial advice.

<sub>
The R | API+™ software is Copyright © 2026 by Rithmic, LLC. All rights reserved.<br>
The R | Protocol API™ software is Copyright © 2026 by Rithmic, LLC. All rights reserved.<br>
Trading Platform by Rithmic™ is a trademark of Rithmic, LLC. All rights reserved.<br>
The OMNE™ software is Copyright © 2026 by Omnesys, LLC and Omnesys Technologies, Inc. All rights reserved.<br>
Powered by OMNE™ is a trademark of Omnesys, LLC and Omnesys Technologies, Inc. All rights reserved.
</sub>

## Note

Arcticfox Trading is only inspired by Sierra Chart and does not aim to copy it exactly. Its menus, functions and appearance will keep changing, so it will not stay as it is today. All Sierra Chart names remain the copyright of their respective owners.
