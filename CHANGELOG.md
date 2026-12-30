# Changelog

Versioning: SemVer `MAJOR.MINOR.PATCH` (PATCH = bug fixes only). Build metadata `+b<commit count>.<git8>` is shown by `arcticfox --version`.
The study ABI has its own version (`af_abi_version`, `(major<<16)|minor`); a plugin loads when the major matches and its minor is not newer than the host.

## 0.4.1 (2026-12-31)

- The program looks for a new version at its start and every few hours, shows what changes, and offers "Update Now" or "Ask me later". Help > Check for Updates looks at once.
- "Update Now" downloads the setup from GitHub and checks its signature. "Save and Restart" then saves the chartbooks, installs and opens the program again.
- Version 0.4.0 and older have no updater: install 0.4.1 by hand once.

## 0.4.0 (2026-12-30)

- No account is needed: the program opens at once. The sign-in page at start and File > Sign Out are gone.
- Past market depth and options of the Arcticfox server are free for everyone. Trade recordings are not handed out. A PC fetches the newest files, at most 1 GB.
- The program makes a random token for itself, taken from nothing on the PC. The server counts requests by it and can bar it. The name of the PC is not sent any more.
- Your Rithmic login is kept on your PC only. It goes to Rithmic when you connect and never to the Arcticfox server.
- Usage data is sent with that random token. A notice says all of this once.

## 0.3.0 (2026-12-29)

- Market Heatmap: scrolling to the left loads earlier recorded hours, up to 120 hours back or until about 7 million changes of the order book are loaded.
- The recorder engine starts with ten products: 6J, RTY, ZN and SI join 6B, 6E, ES, NQ, GC and CL. Where the service gives no volume, silver and the Treasury futures are left before their first notice day.
- Market depth files of packed days open as they are. Such a file has version 2 inside; 0.2.1 and older refuse it.
- Option files are written compressed (`.txt.zst`); the `.txt` files already there still open.
- The option indicators and option pages of a future work without Rithmic when `Data/Options` holds a recorded chain (`chain-*.txt.zst`) of the last four days with open interest. The newest file is used, and its date is in the source line.
- Rithmic: a login refused with code 13 (permission denied) is explained and not repeated by itself. Data/Trade Service Settings has a new page, Rithmic Connection Helper, with a checklist, the active network adapters (physical, virtual, VPN, Bluetooth) and the one Rithmic likely uses. The program remembers the adapter of the last successful login, on this computer only, and says at the next connection when it changed. Make Primary asks Windows to list one adapter first by its interface metric, Undo sets the old metric again; a MAC address is never changed. The handbook has a chapter on it in all ten languages.

## 0.2.1 (2026-12-29)

- The drawing tools at the left edge are there in every display again, not only in Menus And Control Bars, also beside charts in windows of their own. Window > Control Bars > Drawing Tools at the Left hides them as before.
- Two buttons at the lower end of the drawing tools: one lists all displays, with those of the Terminal, the one below it all colour templates, with your own. What is in use is marked. In a low window tools are left out first, the two buttons stay.
- Chart Settings: Footprint When Zoomed In shows the footprint once the bars are as wide as Footprint From Bar Spacing says, and the bars of the chart again when zoomed out.
- Market Heatmap: the order book column at the right keeps its numbers when zoomed out. Neighbouring prices share a row of a round number of ticks, just high enough for the number, which is the sum of their sizes; the head of the column names the ticks, such as x10. Bids and asks are never added together. Chart Settings > Order Book Column: Ticks Per Row sets a fixed number, or 1 for the column as before.
- The order-book indicators of `af-indicators` run on the heatmap with their own code, in the Heatmap indicators menu: Filter 1, Filter 2, stops and icebergs, order flow and chart add-ons, Consolidated Trades, Price Lines From File, Session VWAP, DOM Ladder, Arb Monitor, Price Overlay and Multibook.
- A filter or indicator that is switched on also shows the past: the heatmap keeps what was there and is filtered back to where the single orders began to be followed (marked "filtered from here"). Single orders are now followed for every heatmap.
- Engine thresholds are settings (name=value). Gold (GC, MGC) has its own numbers, measured on its recording; 150 for stops and icebergs is the published figure. Line indicators start with the tape history, run on 60 s bars and hold their last value.
- CVD By Order Size has lines for stop orders and icebergs. Bars can mark stacked imbalances.
- Price files (Price Levels) with colour and line style columns.
- Rithmic: the connection parameters of R | Trader Pro 17.106 are built into the program, so the listed systems and gateways connect through R | API+ without a servers file. "Default" of Paper Trading is its Chicago Area. If Rithmic's list of gateways does not answer, Rithmic 01 and Paper Trading still know their R | Protocol gateways.

## 0.2.0 (2026-12-28)

- Clean build. The function tests passed with live data: charts and bar types, indicators, DOM, heatmap, options, NDX strikes, EURSEK, GEX, simulated target and stop. Release histories of EIA and BEA need eia_key and bea_key in config.toml and were not tried with them.

## 0.1.27 (2026-12-28)

- GEX and the option indicators with an index such as NDX on a future of it move the strikes to the price of the future on intraday charts too: the daily prices of the two contracts needed for that are now asked for.

## 0.1.26 (2026-12-27)

- RELEASE with a part of a name, such as RELEASE CPI, shows the American release, also when only another country has such a release this week.

## 0.1.25 (2026-12-27)

New in the Terminal
- A release page (RELEASE, and the Release Desk and Economy displays that show it) now lists Past Results: up to twelve earlier results of that release, newest first, with their average and its count. The numbers come from the official series, not from the calendar, so a release is shown even in a week it is not scheduled (RELEASE CPI works any day).
  - From the Bureau of Labor Statistics (no key needed): CPI, Core CPI, PPI, Core PPI (month and year), Non-Farm Employment Change, Unemployment Rate, Average Hourly Earnings, JOLTS.
  - From the EIA (needs `eia_key` in config.toml): Crude Oil Inventories, as the change between neighbouring weeks.
  - From the BEA (needs `bea_key` in config.toml): Personal Income, Personal Spending (month on month), and GDP (quarter, annual rate). A monthly Trade Balance is not in the BEA series, and the page says so.
- A month the source did not publish is shown as a dash and left out of the average, which names how many results it is over (for example "Average of 11" around the 2025 release gap). The rows are reference periods, not release days, and the values are as revised today.
- When a release needs a key that is missing, the page says which key to put in config.toml instead of looking like empty data.

## 0.1.24 (2026-12-27)

New in the Terminal
- SCENARIO now opens with three whole-market scenarios (Risk-off, Base case, Risk-on): each moves the named products as given and everything else by its beta to the S&P move, and shows the result for what you hold. Click one to work it out in full.

## 0.1.23 (2026-12-27)

Security and bug check of the whole program

Security
- An indicator DLL is allowed by its SHA-256 now; the old check could be deceived with a prepared file. The list has a new place, `trusted-indicators.txt` in the program folder. DLLs you allowed before have to be allowed once more: `arcticfox indicator trust some.dll`.
- A copy of a DLL in `.loaded` runs only when it is the same file as the one that was allowed.
- `arcticfox indicator list` no longer loads DLLs that are not allowed; it names them.
- Write Bar Data To File and Write Bar and Study Data To File write only .txt, .csv, .tsv and .dat files on a drive of this computer, and never over a file with something else in it. Before, a chartbook of somebody else could overwrite any file.
- The table for Excel does not answer questions that a web page asks.
- Addresses with line breaks or blanks are refused, and a Rithmic login goes over an encrypted connection only.
- A mistake in config.toml is told without the line it is in, which could be the one with the password.
- The public build carries no Rithmic material at all: it links neither R|API+ nor the certificate, and its source uses a stub in place of the connection, so the endpoints and protocol are absent too. `tools/public.ps1 -Build` builds it and proves it. The two indicator DLLs that are shipped never held any. Obfuscation is not used: the material is left out, not hidden.
- The certificate of Rithmic is no longer part of the source. `tools/public.ps1` makes a copy of the source that may be published: without the Rithmic connection, the history and private files.
- The release has no folder names of the computer it was built on, and the package is searched for private text.

Fixed
- Reversing a position kept neither Trading Locked, nor the daily loss limit, nor Require Stop Loss. Now the position stays as it is and the reason is shown. The Positions window reverses with the targets and stops of the chart.
- A simulated order could fill at price 0 when a DTC server sent a quote with one side only.
- A damaged data file could ask for so much memory that the program ended.
- A recording went on behind half a block when the disk was full, and what came after it could not be read.
- An order with a quantity above two billion passed the limits.
- The GEX line where Put Wall and Zero Gamma meet was called Call Wall.
- A DTC server that sends a message without an end is disconnected.

## 0.1.22 (2026-12-27)

Changed, after another comparison with Sierra Chart
- Every trade now keeps the best bid and ask of its moment, from the live feeds and from .scid files. Bid & Ask Prices shows the real spread; for older trades of our own files it still assumes one tick. Versions before this one cannot read files with trades recorded from now on.
- Kagi Chart and Three Line Break Chart make the same lines and boxes as Sierra Chart, with high, low and the last price of the bars in them. The bars after the last box show as one that is not finished. The reversal of a Kagi chart in percent is that part of the first price.
- Woodies Panel gives its numbers to spreadsheets and other indicators.
- Numbers Bars Calculated Values 2 takes the median of the prices with volume only.
- The first trade of a chart counts as up or down by its side.
- The VWAP of Volume by Price goes along with the bars of its profile when other indicators read it.

## 0.1.21 (2026-12-27)

Changed
- The handbook has two new chapters in all ten languages: the displays, and companies, portfolio and own accounts in the Terminal.

## 0.1.20 (2026-12-27)

New in the Terminal: pages for your own accounts
- ACCOUNTS lists the accounts and keys the program can use and what is there. Keys stand in config.toml, are never shown, and go to nobody but the one they belong to. The program signs up for nothing and orders nothing.
- STOCKS shows indexes, countries and sectors, ACTIVE the stocks with the largest gains, losses and volume, at highs and lows or halted, OPTIONFLOW the options that are traded most: through Tradier or Interactive Brokers.
- WIRE shows headlines and ANALYSTS what analysts say, BONDLIST bonds of companies by yield: through Interactive Brokers. TRACE shows what was traded in bonds, through an access at FINRA.
- ASK sends a question to an AI (Claude of Anthropic, with a key of your own), and a page of the Terminal with it if you name one.
- Without an account each page tells what it needs; SAMPLE behind the command shows it with made-up numbers. These pages have been tested with made-up answers, not yet with real accounts.

## 0.1.19 (2026-12-27)

New in the Terminal: portfolios and Excel
- PORTFOLIO shows what you hold with worth and profit: typed in, taken from the clipboard, or the simulated account. Prices of stocks are typed by hand, as no source here has them.
- PERFORMANCE shows what it would have earned in the past, EXPOSURE where the risk is and what a bad day costs, SCENARIO what happens when markets move and on the worst days of the past, MIX other shares with less swing, HOLDINGNEWS the news of what you hold.
- EXCEL ON lets Excel and other programs of this computer read prices and pages. It is off at first, answers only this computer, and nothing can be ordered or changed through it. EXCEL BOOK writes a workbook with the formulas for the portfolio.
- EXPORT saves the page in use as a workbook.

## 0.1.18 (2026-12-27)

New in the Terminal: companies of the United States
- COMPANY shows business, numbers and pages of a company; FINANCIALS its reports by year or quarter, EARNINGS the results and about when the next ones come, DIVIDENDS dividends, splits and purchases of own shares.
- FILINGS lists the documents a company has filed, OWNERS large holders and insiders, IPO companies that go public, MERGERS mergers and offers. A line opens the document in the browser.
- SHORT shows the shares sold short, DEBT when debts are due and what they weigh, RISK the cost of capital and the danger of failing.
- COMPARE puts companies side by side, SCREEN chooses among all of them by their numbers.
- The data are those of the SEC and of FINRA. About 2700 companies are found by ticker or name, others by their number at the SEC.
- Tables with many columns get more room.

## 0.1.17 (2026-12-27)

New in the Terminal: yields, options and countries
- YIELDS shows the government curves of the United States, the euro area and Japan, one curve against a month and a year before, or one maturity over a year. BREAKEVEN shows the inflation that bonds imply.
- Calculators: BOND (price, yield, duration, convexity), SWAP (fair rate, worth, rates of later years; an estimate out of the government curve) and CREDIT (chance of failing that a spread implies).
- OPTIONS shows calls and puts by strike, VOLATILITY what a market moved and what its options expect, SKEW the volatility by strike and day, CHANCE the chance that a price is reached, VOLS several products side by side. The options are those of the option indicators: futures of the CME through Rithmic, and coins.
- PRICER works out one option, STRATEGY several together with their result at the end, their risk and their limits.
- COUNTRY and COUNTRIES show growth, prices, jobs, debt and trade of 24 countries. PRESS finds news of the whole world by words.
- The pages Rates of the two large displays show the yield curve.
- Sources: U.S. Department of the Treasury, European Central Bank, Ministry of Finance Japan, World Bank, The GDELT Project.

## 0.1.16 (2026-12-27)

New: display with a map (Global Settings, Display, Map: Every Chart Has A Place)
- All charts of the chartbook stand on one plane, together with those of the same market. Drag the ground to move, turn the wheel to come nearer or go away; over the chart in use the wheel works in the chart.
- What is large enough is a chart; what is small is a card with the price, the change of the day as a color, and the way of the price. The keys 1 to 4 go to the whole desk, the area, the chart, and its details.
- A chart is moved by its name and keeps its place in the chartbook. The small map at the lower right shows where you are; click it to go there.
- The right button on the ground opens a pad: a direction chooses a group of functions.
- Detail shows the indicators of the chart as cards, with the settings of the open one between them.

## 0.1.15 (2026-12-27)

New: display with boxes and wires (Global Settings, Display, Boxes And Wires)
- Everything is a box: symbols give bars, bars go into the indicators, the indicators go into the chart, and the chart leads to rules, order and position. Each indicator shows its last value and the way of its line.
- Pull a wire from one indicator to another and it reads that one instead of the price; pull it back from the bars and it reads the price again. A circle is refused.
- Pull a wire to an empty place and only the indicators that can read it are listed.
- Pull an indicator to the bars of another chart and it is added there with its settings. The plug at its right side takes it out of the chart and puts it back.
- Quantity, target and stop of the next order stand in the Order box.

## 0.1.14 (2026-12-26)

New: display with a journal (Global Settings, Display, Journal: A Page For Every Day)
- Every day has a page: your plan stands above the charts, your trades and notes below them with the time. The pages are files in the folder Journal.
- A price in the plan is drawn on every chart it fits, with the words before it as its name.
- What you write at the end of the page is a note; a / at the beginning finds a chart, an indicator or any function.
- The days at the left show their trades and result, before commissions. A click opens the page and moves the bar charts to the end of that day. Words can be searched in all pages.
- The settings of an indicator are written as sentences. A click on a value changes it; what differs from the default is underlined. The list with colors, lines and alerts is one click away.

## 0.1.13 (2026-12-26)

New: display with tracks (Global Settings, Display, Tracks On One Time Axis)
- Every chart of the chartbook is a track on one shared time axis. When one is moved or zoomed the others follow, also with bars of another length: a 5 minute bar stands over its five 1 minute bars. TPO charts and heatmaps keep a time axis of their own.
- The line of the mouse goes through all tracks, and the head of each track shows its value at that moment. Solo, Hide and Indicators stand in the head.
- News and your orders have a track below the charts, from the moment an order was placed until it was filled. The overview at the bottom shows more of the session: drag its window to move all tracks.
- Replay for all tracks at once with one clock: back, a bar back, play, a bar on, live and the speed.
- At the right is what is now: the order book, the buttons for simulated orders and the trades. The settings of an indicator open below its track.

## 0.1.12 (2026-12-26)

New: display as a table (Global Settings, Display, Table: Symbols And Views)
- Every symbol of the chartbook has a row and every kind of chart a column. An empty place shows a plus: a click makes the missing chart from the one in its column.
- The row in use is higher and has the price, the buttons for simulated orders, the quantity and the position. Enter makes all rows alike, Shift and an arrow go to the next chart. When there are more rows or columns than have room, those around the chart in use are shown.
- An indicator that is added goes to the whole column, and so does a change of its settings; only what was changed is taken over. "This symbol only" gives one symbol a value of its own. The values that differ stand in a table below the charts, "Same for all" makes them equal again.
- All functions stand in four parts by how far they reach: the whole program, one symbol, one view, one chart.

## 0.1.11 (2026-12-26)

New: display with one price axis (Global Settings, Display, One Price Axis For All Lanes)
- Letters of the time profile, the chart, the footprint, the waiting orders, the volume and the trades stand side by side and share the rows of one price scale. Moving or stretching the chart moves all of them.
- Orders, the position and the last price go through every lane. A click in the depth places a simulated order there.
- The lower line has the functions of the lane that was clicked last; Tab goes to the next lane. A lane can be hidden, the letters take 5, 15, 30 or 60 minutes, the footprint shows bid and ask, delta or total, the volume that of today or of the bars in view, and small trades can be left out of the list.
- The charts of the chartbook stand at the left. Indicators, their settings and the Terminal open inside the window, with the axis still in view beside the settings.

## 0.1.10 (2026-12-26)

New: two displays of the Terminal
- Front Page: sections at the top, each with its colour. The front has the last release in large figures with its forecast and ES around it, the news, what comes next, ten markets and the large traders. Economy shows the week in columns. Futures, Currencies, Rates and Energy put the functions that belong together on one page.
- Release Desk: the time until the next release and the last result always stand on top, the releases of the day at the left with a line for now. A click shows what ES, ZN, 6E and GC did from 15 minutes before to 45 minutes after it. Headlines have the ticks ES moved in the five minutes after them.
- A command that is typed takes the room of the page. Back, Home or a section leads back.
- Global Settings, Terminal Display chooses between the four displays.
- CALENDAR NEXT lists what is still to come.

Changed
- CORR takes a product once when it is named twice.

## 0.1.9 (2026-12-26)

New: a display for the events of all charts
- A wall at the top has a box for every chart. The newer the last event of a chart, the brighter its box. A click brings the chart to the front.
- The program looks at every finished bar of all charts, also of those nobody sees: value area and point of control, strong delta and delta divergence, VWAP and the average of 21 bars, new highs and lows. It adds large trades and waiting orders, releases of the calendar, own fills and own alerts.
- The list has the newest event first, with its weight, symbol, price and the last bars. J goes on, K goes back.
- An event opens its chart at that moment, with a mark at time and price, the footprint of the bars around it, the order book and the last trades.
- Enter shows the whole chart, Escape goes back. A kind of event can be left out of the list.
- Functions, indicators and the Terminal are pages of the same three columns. The settings of an indicator open between the list and the chart.
- Charts with the same symbol and period tell an event once.

## 0.1.8 (2026-12-26)

New: a display with one chart
- One chart fills the window. Symbol, price, result of today and the last trades stand above it in large figures.
- Volume of today with its value area and the waiting orders stand beside the price scale, each at its price.
- Holding Space opens the four edges with every function: drawing at the left, chart and symbol at the top, indicators, files and windows at the bottom, orders at the right. A short press keeps them open. A letter opens the command line.
- The other charts wait in the row at the lower edge with their change and last 60 bars. Holding Tab shows all of them side by side, 1 to 9 goes to one.
- The settings of an indicator open at the right edge. The indicator that is edited keeps its colour, the rest of the chart turns grey.
- The Terminal opens over the chart, and the lower row changes to its pages.
- Global Settings, Display chooses between the displays. Each keeps its own arrangement of the charts.
- Eleven more colour templates: Graphite Amber, Snow Blue, Tundra, Sea And Yellow, Stone, Aurora, Paper, Slate, Moss, Print and Forest.

## 0.1.7 (2026-12-26)

Fixed: indicators whose values differed from Sierra Chart
- Values are added up and kept in 32 bit numbers where Sierra Chart does so. Now equal: Accumulation/Distribution Flow, Advance Decline Line, Arms Ease of Movement, Bill Williams AC, Chaikin Oscillator, Covariance, Cumulative Adjusted Value, Klinger Volume Oscillator, MACD-Volume Weighted, McClellan Oscillator, McClellan Summation Index, MESA Adaptive Moving Average, Price Open Interest Volume, Rahul Mohindar Oscillator, RAVI, Relative Vigor Index 1 and 2, Stochastic Crossover System and Summation. The same holds for all simple averages.
- Percent Change Since Open and Percent Change Since Previous Close hold the part of one, as in Sierra Chart. The number format Percent shows it as percent.
- Time Line has the values 100 and -100 on its bar.
- A study that is shown as the main price graph now gives its bars to the other studies, as in Sierra Chart (Mutual Fund Bars, 1 Divided by Price, Round Price Bars To Tick Size and others). With several of them the last one counts. Combination Symbol Chart keeps reading the price bars of a chart that is named by its number.
- Woodies Panel: projected high and low on bars other than range bars.

## 0.1.6 (2026-12-26)

New: a display with one command line
- The line at the top finds symbols, commands, indicators, settings and Terminal commands. Space opens it, letters typed on a chart begin a symbol, and the empty line lists all menus and what was used last. Each hit shows its place in the menus, its shortcut and its present value.
- All charts of a chartbook stand side by side without gaps. Titles have a number, the indicators and the last price; the title of the chart in use has the colour of its link number. Charts change places by their title and size by the gaps between them or Shift with an arrow. Enter or a double click shows one chart alone.
- When there is no room for all charts, those around the chart in use are shown. F9 goes on to the next.
- The keys used most stand at the lower edge.
- This is now the first display. Menus and control bars come back with General Settings, GUI, Display. Both keep their own arrangement of the charts, and all commands and settings are the same.
- Glass effect with two check boxes, both off at first: one for windows and the command line, one for the ground of charts. Bars and numbers stay sharp. The effect gives way when pictures take longer than 17 ms for three seconds, charts first. The setting stays as it is.
- The handbook has a chapter about this display in all ten languages.

Notes
- Menus that open with the right mouse button are drawn by Windows and stay solid. The Market Heatmap has no glass ground.
- The processor draws the glass, the graphics card has no more to do: about 7 ms for a whole screen of 2560 x 1400 against 2 ms without it, on the computer it was made on. With 100 charts and recorded prices of 10 symbols the time for a picture, the load of the processor and the memory were the same with and without glass. The soft pictures take less than 2 MB.

## 0.1.5 (2026-12-26)

New: Arcticfox Terminal (File > Arcticfox Terminal, Ctrl-T)
- One command line for plain words and short codes. Each answer opens to the right of the last one. The first design with four fixed panels stays as a choice: General Settings, Terminal Display.
- Instruments, prices and trade lists, contract lists with their expiry, charts and indicators by command, back test, alerts, favourites, history, pictures of the window and help.
- Economic calendar with forecasts and official results, official news with alerts by word, pages of the Federal Reserve, the European Central Bank and the Bank of Japan, chances of the next decisions from Fed Funds futures, inflation and the Taylor rule.
- Commitments of Traders, boards for world futures, energy, metals, agriculture and currencies, movers, contract curve, forward rates, correlation, average months, spreads and the fair value of index futures.
- The indicator Economic Calendar shows a card at the lower right of the chart in use: five minutes before a release with forecast, previous value and countdown, then the official result, its difference and up to three headlines. It is off during a replay and a back test.
- The handbook has a chapter about the Terminal in all ten languages.

Notes
- Forecasts of the calendar come from the weekly file of Forex Factory. Its written permission is needed before this program is given to others. Texts of the Bank of Japan seem to need permission for commercial use.
- Results of ISM, ADP and S&P surveys are not shown because their terms were not checked. The calendar shows a dash.
- Oil stocks need a free key of the EIA and the PCE index one of the BEA: `eia_key` and `bea_key` in config.toml. Both are untested without a key. The estimates of the Cleveland Fed are only a link. The release schedule of the BLS refuses programs, so later weeks lack its dates.
- Pages with market prices need a connected service. Eurex and CFE need rights of the data service.

## 0.1.4 (2026-12-26)

New
- Help > Getting Started opens a handbook of 14 chapters in the browser, in English, Indonesian, Japanese, Chinese, Korean, Spanish, Portuguese, German, French and Vietnamese. It has a search, needs no network and can be read without WebGL.
- Help > What's New, in the place of Table of Contents, shows this list of changes.
- The same page lists every command of the menus with its shortcut, also the shortcuts you changed.

## 0.1.3 (2026-12-26)

Changed: menus and settings windows follow Sierra Chart
- Chart Settings : Symbol, Data Limiting, Bar Period, Session Times, Display, Grid, Trading, Linking, Scale, Regions, Market Depth, Chart Drawings, Chart Data and Alert, and one of its own for the Market Heatmap. General Settings and General Trade Settings are divided the same way.
- These windows have a search that finds a setting on every page. More pages than fit in one row take a second one.
- New menus Quote and TS. A quote board can save and load its list of symbols as text, clear it, roll its futures over, take an alert for a symbol and stay on top.
- A maximised chart has Minimize, Restore and Close at the end of the menu bar. The title bar of a chart has a button for the menu of the chart.
- New commands: Reconnect, Copy Main Window Image To Clipboard, Cancel Daily, Intraday and All Downloads, Copy and Paste Chart Drawing, Master Mode, Reset Constant Range, Show Time Scale, Show Values Scale, Maximum and Minimum Chart Bar Spacing, Make Backup (settings, chartbooks and spreadsheets, no market data), Activate Main Window, Reset Settings Windows.
- Marker, Reward / Risk, Swing Marker, Date Marker, OHLC Ray and Angled Ellipse stand in the Tools menu itself.

New
- Draw Anchored VWAP: a drawing from the bar that is clicked on. It weighs the average of high, low and last of each bar with its volume. The program of 2994 does not tell its bands without a connection, so there are none.
- General Trade Settings: Require Stop Loss, and Do Not Allow Adding to a Losing Position.
- Two columns for the trading DOM: traded, and recent, ask volume minus bid volume.

## 0.1.2 (2026-12-26)

Changed: indicators follow Sierra Chart
- True Strength Index has a "Moving Average Type". Exponential gives the values of before.
- Horizontal Lines at Increment can start from the value of an indicator, draw above and below it, and limits lines and bars.
- Text Display For Study and the one from another chart: bold, background, colours above and below a value, a text behind the value.
- New settings: Bar Numbering (reset at each session), Bid & Ask Prices (current prices for the last bar), CountDown Timer (bold), Horizontal Line at Time (days to calculate), Relative Volume (log, date of the earliest day), Study Subgraph Above/Below Bar as Text (vertical, top of the region), Time Range Highlight (session times of the chart), Trade Management by Study (adjust at once), Volume At Price Threshold Alert V2 (least volume for ratios).
- Stochastic Momentum Indicator keeps its last value while there is no range.
- All names, choices, limits and 1,749 defaults of the settings were compared with 2994 by a program: equal.
- Left out: "Set Line Values into Subgraph Names" and the setting for the anchored VWAP tool, which does not exist here. "Maximum Ask Volume Bid Volume Difference Highlight" is new in 2994 but calculates nothing there.

New: indicators over several charts, compared with Sierra Chart
- The indicators that join two or more charts (Difference, Sum, Spread, Ratio, Multiply, Overlay, Combination and others) were compared for the first time: all values are equal, but for Difference (Bid and Ask Prices), where Sierra has no bid and ask of the other chart.
- As in Sierra Chart, a chart whose bars are joined with those of another one takes over the bar period, days to load and session times of that chart. Indicators that take in all charts of the chartbook do not change the others here.
- Of the 447 studies in the list of Sierra 337 now have equal values. 37 differ, nearly all by 32 bit rounding or by the unfinished last bar. The others need live data, orders or an account, or only draw.
- Bid & Ask Prices and Difference (Bid and Ask Prices) use the side of the last trade of each bar. The other side is taken to be one tick away, since quotes are not stored: 85% of the bars are equal to Sierra, 45% before.
- Moving Average Crossover is the study with two averages and arrows that stands in the list of Sierra. The one from its examples is now called "Moving Average Crossover - Buy/Sell"; saved charts keep it.
- Average - Continuous and Daily Range Bands had no values when the indicator they refer to begins later than the chart.

New: the examples for programmers
- 91 of the studies that Sierra Chart gives with their source to show one function each: 42 drawing tools (lines, fans, pitchforks, price levels, text and others), averages, arrays, messages, alerts and 13 trading examples. The trading examples do nothing until switched on and place simulated orders only. Step, trailing and break-even stops of two of them are plain stops here.
- They follow the source of 2994. There are no values of Sierra Chart to compare them with; tests check the trading examples and that every study calculates the same bar by bar as at once.
- 4 examples that change a drawing of their own show nothing, as in the original. 54 further studies of the list are not offered here: they change the chart, open files or web pages, use keyboard, buttons or spreadsheets, need an outside account service, or show nothing at all.

Fixed: values of indicators made equal like Sierra Chart
- Compared on 23,412 one-minute bars of ES exported by Sierra. Of about 205 indicators that can be compared, 177 are equal (161 before). The others differ by the 32 bit rounding of Sierra, or use data that the export does not have.
- A new comparison builds the bars from Sierra's own trades through a chart of Arcticfox: 23,660 of 23,660 one-minute bars are equal. Of 116 further indicators, 105 are equal. Of the group before, 179 of 201.
- Ties of the Point of Control choose the price Sierra chooses, and the share of the Value Area is rounded to 32 bits. This holds for all volume profiles and TPO.
- CCI, Woodies CCI Trend, Cumulative Sum, Cumulative Delta Bars, Daily Range Bands, Square of 9, Horizontal Line at Time and Bar End Time use the rules of Sierra.
- Bill Williams Fractals marks the bars that the program of Sierra marks, not those of the formula in its source.
- Klinger Volume Oscillator starts again after a bar without a range.
- Exponential averages are kept in 32 bits. This makes Schaff Trend Cycle exactly equal.
- Relative Volume looks for the days to compare with by the rules of Sierra, including days with too little data.
- Crossings of lines (MACD Crossover, Stochastic Crossover, Vigor, Mohindar) pass over bars with equal values.
- VWAP Rolling and Rolling High Accuracy begin the window of a Saturday on Friday.
- RSI without a fall is 100 (Connie Brown). OBV with average, Cumulative Adjusted Value, Balance of Power, the labels of Market Structure, Previous Close Line and the line names of Kiwi are corrected too.
- TPO Value Area Lines, Volume Distribution Paint Bar, Bar Time Duration, Bars in Ticks, Renko Visual Open/Close and Point and Figure Box Count are corrected.
- TPO Value Area Lines counts letters from the start of the session, and prices that were jumped over inside a letter. Equal on 25 of 25 days.

Fixed: all bar types made equal like Sierra Chart
- Compared over 9.8 million trades of ES. Volume, Trades, Range True, Reversal, Delta Volume, Price Changes and Point and Figure: 100% of the bars are equal. Other range bars, Renko, Aligned Renko, Flex Renko and Flex Renko Inverse: 99.9 to 100%. Before, almost no bar was equal.
- A new bar begins at the start of the day session and also of the evening session.
- Renko and Point and Figure bars keep the real prices of the trades. Bricks and boxes are kept beside them and are used by the Renko and Point and Figure draw types.
- The rule for new Renko bars that is used at first is the one of Sierra ("New Bar When Open Crossed"). Saved charts keep their own rule.
- Not equal yet: the Renko rules "Allow Change of Direction" and "First Trend Bar Same Length", and Flex Renko with the rule "After Range Met".
- SDK 3.2: indicators can read the brick of a bar with `brick`.

New: ICE
- Futures of ICE US and ICE Europe through an Interactive Brokers account of your own (Connection, ICE Futures). TWS or IB Gateway must run on the same computer. Live if the account subscribes to the data of ICE, otherwise 15 to 20 minutes late. Data only, no orders. Tested against an imitated server only, not against the real TWS yet.
- USDX-ECB: the US Dollar Index by day since 1999, calculated with its official formula from the reference rates of the European Central Bank. USDX and USD-X from the futures of CME have not changed.

New: options on CME futures use live prices
- Volatility comes from the live bid and ask of the strikes around the price, for the 14 nearest expirations. Those without a quote keep the settlement. The text of the indicator says what is live, of the day, or the last quote. Not tested in an open market yet.
- "Open Contracts": as published once a day, or with the volume of today added (an estimate).
- The option volume of today is updated. Before, it stayed at the first number.

Fixed
- Strikes of an index (such as NDX) on a futures chart are moved by the fair difference between index and future, calculated from the settlements of the two nearest contracts.
- Live prices of currency pairs (such as EURSEK) no longer use the middle of a wide bid and ask in a quiet market, which could be about 1% off.
- Texts of option indicators can be read on a dark chart in a light theme.
- Sum All Charts, Sum All Charts (Bar) and Multiply All Charts read only the new bars of other charts. With 100 charts and 800 indicators (made up data) the time between pictures fell from 183 ms to 17 ms and memory from 1,459 MB to 980 MB.
- Sum All Charts is calculated again after a resting chart has come back, so that its old bars are counted.
- The package has ten alert sounds.

Known
- The bars of ESZ6 from 14 to 18 December are empty. Rithmic deletes contracts that are over, and the front month series had already moved to ESH7 on those days.

## 0.1.1 (2026-12-26)

Changed: less memory
- The prices of the bars are shared by all indicators of a chart. Before, each indicator had a copy.
- Arrays for colours and help values of an indicator are made when they are used. The plugin interface is 3.1; plugins for 3.0 still run.
- Volume at price is only kept in charts whose indicators read it.
- A chart that has not been seen for 20 seconds rests: its bars are packed, the results of its indicators and the picture of its window are let go. All is calculated again when it is opened. These stay awake: charts with alerts, automatic orders, a replay, indicators of your own, or that are read by other charts. Indicators that follow the live market go on in hidden charts.
- Memory that is no longer used is given back to Windows.
- Measured with 101 charts, 10 symbols and simulated data (private memory, before and after): no indicators 268 to 187 MB, 100 indicators 695 to 283 MB, 300 indicators 1669 to 370 MB, 500 indicators about 2300 to 506 MB. The time between pictures is still 17 ms (99% below 21 ms).

Changed: speed
- ADX, ADXR, Zig Zag, Average Daily Range, Pivot Points, Pivot Range and Prior Day High Low Close no longer slow down with the square of the length of a chart.
- The values of 819 indicators were compared before and after on 14,000 bars: none changed.

Fixed
- Auto Harmonic Pattern stopped with an error on a chart that had only one bar.
- Reverse gives the new position the target and stop of the trade window if attached orders are on.

Still missing
- The hope for less than 100 MB is not reached. The program with 101 charts and no indicators uses 187 MB.
- Charts that take more than 50 ms to calculate do not rest, so that opening them does not stutter.

## 0.1.0, work since 2026-12-21

Program
- The user interface is Arcticfox's own now: Win32 windows, a GDI canvas and OpenGL for the heatmap. iced is gone. Free panning and zooming, buttons for automatic and logarithmic scale, a status cell with service, delay and downloads, the version in the title.
- Charts can sit in windows of their own with the menus of a chart, the control bars and the drawing tools; the place of the window is kept with the chartbook.
- Colour templates: 14 themes with a window to choose, change and keep your own. The first is deep blue with neon green and violet. Drawing tools stand at the left edge, switches for the indicators beside the chart tabs.
- The names of the indicators of a chart stand one below the other, with buttons to hide, set up and remove each one under the mouse.
- Chart Settings: fifty more settings with their function, scale window and forward curve.
- Own file formats: .aft (ticks and minute bars), .afd (daily bars), .afm (market depth of a day), .afr (which times are complete), .afc (chartbook), .afs (spreadsheet), .afi (script indicator).

Connections
- Rithmic through R|API+: Demo logs in on Rithmic Paper Trading. Market data and history only. Needs the R|API+ package of Rithmic in `Rithmic`, which is not part of this program.
- Free connections: live trades, order book and history of 18 exchanges without an account. Symbols end with the exchange, as in BTCUSDT-BINANCE. Joined search, volumes in coins, joined price levels of several exchanges as one symbol, no lost volume in spread minute bars.
- DTC client for a DTC server such as the one Sierra Chart runs.
- Continuous charts from the front month series of Rithmic back to 2011 (minutes too), oldest contracts before that. Charts fetch whatever is missing; trades of earlier days come as one-tick bars where hours lack them.
- Quotes show the last and prior close before the first trade; replay hides today's market.

Market Heatmap
- Every change of the order book is kept on a tape. A live view drawn by the graphics card shows dots for trades, the book, a profile and a colour scale; a per-pixel version can sit behind the bars. Heatmap charts open with 5 second bars.
- Heatmap of the whole book with one price line of balls. Drawn in step with the screen: about a third less load for four heatmaps.
- 27 indicators for the heatmap, combined symbols, options surface and closed positions of the futures exchanges.

Indicators
- 517 table studies with every input at its own number, second colours, text inputs and lines until a later touch, plus Ehlers' cycles, breadth of two charts, coloured volumes and touched orders. Candlestick patterns, point and figure and renko charts as studies.
- 27 indicators has built into its program: numbers bars values, value area lines, large volume trades, depth bars, overlays of other charts and symbols, forward curve, formulas, Kagi, three line break, colours on alert conditions, ten values of the simulated account.
- Spreadsheet Study, Spreadsheet System/Alert and Spreadsheet System for Trading: formulas for the columns K to Z, alerts and simulated orders.
- Numbers Bars: the footprint with all settings of the original.
- Auto Elliott Wave, Auto Harmonic Pattern, Auto Divergence Detector, Big Trades, Anchored Profile.
- Option indicators: GEX/DEX Profile for coins, currencies, metals, energy, stocks and indices (Rithmic login, Deribit, Binance, Bybit, OKX, or open interest from the OCC); Gamma Heatmap, Big Orders Option, Hedging Profile, Put/Call Levels, Gamma Levels, Options Volume, Total GEX Summary.
- Volume by Price and TPO Profile Chart with Sierra-style inputs.

Your own indicators
- Indicator Editor (Analysis menu, Ctrl-F6): write indicators inside the program in a script language that runs as soon as it is saved, or as DLL projects in Rust and C++ that are built from there. Scripts are kept as .afi files in `Indicators`.
- Scripts can use series inside of texts; labels keep a distance.
- The plugin interface is version 3 now: text inputs, second colour of bars, session times, bar type, clock, order book, trades, position, fills, drawings, shortcut menu entries, orders, alert conditions. `sdk\includercticfox\study.hpp` covers all of it.
- Command line: `arcticfox indicator new|build|check|list|trust` (`study` still works).

Simulated trading
- Orders from the chart as in Sierra Chart: 49 entries for the trade menu, 50 commands for the keyboard, eight order types, three pairs of attached orders with trailing and break even. All orders are simulated; nothing can reach a broker. Stop orders and icebergs are told from the exchange's order numbers.
- Back tests run the trading indicators of a chart over its bars or its single trades, with an account of their own: summary, curve, list of trades.

Fixes
- Rows of profiles far from price 0 are drawn right; the program stays alive after an internal error and writes `arcticfox-errors.log`.
- Alerts apply on OK and Apply; the Message Log shows local times.

## 0.1.0, first build (2026-12-21)

Added
- Sierra-style frame: menu bar with all 12 menus (File..Help, CB, CW) as dropdowns copied from Sierra Chart 2308 (labels, shortcuts, checked/disabled, submenus). Working items: Find Symbol/Connect/Close, Studies, Recalculate, Bar Periods, Graph Draw Types (candles, OHLC, line), grid, log scale, bid/ask lines, bar width, scroll, Hide/Unhide Studies, DOM and Time and Sales panels, Chart Settings (F5), About, Message Log, positions/orders/quote windows. All other items say "not implemented yet" in the status line.
- Volume by Price (POC, value area 70%) and TPO letter profile per UTC-day session (VbP and TPO toolbar buttons, Tools > Draw Volume Profile). Volume is spread evenly across each bar's low-high range because bars carry no tick distribution.
- Fix: 5 indicator ids collided with the built-ins (rsi, macd, atr, bollinger, volume), which made the host reject the whole indicators DLL; they are now arcticfox.<name>.ind.
- Child chart #2 (Dup Chart button): own timeframe, stack or side-by-side, own drawings; no indicators on it.
- Drawing tools: horizontal/vertical line and ray, line, ray, extended line, rectangle, ellipse, triangle, parallel lines, pitchfork, Fibonacci retracement, arrow. Text, Gann/Fibonacci fans, regression channels and cycles map to the nearest shape.
- Date-time axis, Sierra header line, flat Sierra chrome; software renderer by default (`--gpu` for the GPU path).
- DTC JSON client (`af-dtc`), tested against a scripted server only.
- Indicators total 194 (11 candlestick pattern studies added); File > Save/Open Chartbook stores chart options and drawings in Chartbook1.cht (this batch: Pivot Points x3, Murrey Math, Zig Zag, Connors RSI, Squeeze, Traders Dynamic Index and more).
- 113 more indicators in `arcticfox_indicators_64.dll` (moving averages, oscillators, bands, trend and stops, volume and delta, DMI/ADX, bar patterns, Ichimoku lines, TPO levels). Names, inputs and defaults follow the Sierra Chart ACSIL catalogue; maths written independently from public formulas.
- `ta` math layer in the SDK (`af_sdk::ta`), incremental per-bar functions like `sc.SimpleMovAvg`.
- Start window with Connect and symbol list; flat dark theme; Indicator picker with search.
- Chart: candles, zoom/pan, crosshair, 1m/5m/15m/1h/1D, volume pane, last-price line.
- Study SDK (C ABI 1.1) for plugin DLLs in C++ or Rust: `export_studies!` / `AF_EXPORT_STUDIES`, per-bar calc with incremental update, panics and C++ exceptions contained, hot reload, trust list.
- 18 built-in studies in `arcticfox_studies_64.dll` (SMA, EMA, WMA, VWAP, Bollinger, RSI, MACD, ATR, Stochastic, Volume, Pivots, Cum Delta, Opening Range, Liquidity Heatmap, Trade Bubbles, Wall Tracker, Depth Imbalance, Wall Events).
- Heatmap (Bookmap-style) with wall tracker; `.aft` tick files.
- DOM ladder, Time & Sales, order entry with RiskGuard, kill switch (Ctrl+Shift+K), audit log.
- `arcticfox study new|build|check|list|trust`.
- Mock feed and mock gateway for offline use.

Not done at the time
- Rithmic connection. It exists now, see the section above.
