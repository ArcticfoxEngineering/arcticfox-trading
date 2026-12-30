// C++ wrapper over study.h. Header only. Build as a DLL: cl /LD /EHsc /std:c++17 /I<sdk>/include my_study.cpp
#ifndef ARCTICFOX_STUDY_HPP
#define ARCTICFOX_STUDY_HPP
#include "study.h"
#include <cassert>
#include <cstdio>
#include <cstring>
#include <exception>

namespace af {

// The common draw styles; any other style of the Draw Style list goes through Ctx::subgraph_style with its number.
enum class Draw : uint32_t { Line = 0, Histogram = 1, Points = 2, Dash = 3, Hidden = 4, Ignore = 5, StairStep = 6, Square = 7, MarkerUp = 10, MarkerDown = 11,
                             ColorBar = 18, LineSkipZeros = 26, FillTop = 27, FillBottom = 28, Text = 29, Diamond = 37, FillToZero = 47, Background = 75 };

constexpr uint32_t rgb(uint8_t r, uint8_t g, uint8_t b) { return (uint32_t(r) << 16) | (uint32_t(g) << 8) | b; }

// What the study sees. Counterpart of ACSIL's `sc`.
class Ctx {
public:
    explicit Ctx(AfStudyCtx* c) : c_(c) {}

    // First call after the study is added: declare inputs and subgraphs, then return. No calculation.
    bool set_defaults() const { return (c_->flags & AF_FLAG_SET_DEFAULTS) != 0; }
    bool is_full_recalc() const { return (c_->flags & AF_FLAG_FULL_RECALC) != 0; }
    bool is_last_bar() const { return (c_->flags & AF_FLAG_LAST_BAR) != 0; }
    int index() const { return c_->index; }
    int size() const { return c_->array_size; }
    double tick_size() const { return c_->tick_size; }

    // Base data. Reading a bar after index() is a bug; debug builds assert on it.
    double open(int i) const { return at(c_->open, i); }
    double high(int i) const { return at(c_->high, i); }
    double low(int i) const { return at(c_->low, i); }
    double close(int i) const { return at(c_->close, i); }
    double volume(int i) const { return at(c_->volume, i); }
    double num_trades(int i) const { return at(c_->num_trades, i); }
    double bid_volume(int i) const { return at(c_->bid_volume, i); }
    double ask_volume(int i) const { return at(c_->ask_volume, i); }
    int64_t datetime(int i) const { assert(i <= c_->index); return c_->datetime[i]; }

    // Declares input `slot` (only effective in set_defaults) and returns its current value.
    int input_int(int slot, const char* name, int def, int lo, int hi) { return (int)decl(slot, name, AF_INPUT_INT, def, lo, hi); }
    double input_float(int slot, const char* name, double def, double lo, double hi) { return decl(slot, name, AF_INPUT_FLOAT, def, lo, hi); }
    bool input_bool(int slot, const char* name, bool def) { return decl(slot, name, AF_INPUT_BOOL, def ? 1 : 0, 0, 1) != 0; }
    uint32_t input_color(int slot, const char* name, uint32_t def) { return (uint32_t)decl(slot, name, AF_INPUT_COLOR, def, 0, 16777215); }
    // choices: "First;Second;Third"; the value is the index
    int input_list(int slot, const char* name, int def, const char* choices) {
        int v = (int)decl(slot, name, AF_INPUT_LIST, def, 0, 999);
        if (set_defaults()) c_->inputs[slot].choices = choices;
        return v;
    }
    int input_time(int slot, const char* name, int seconds) { return (int)decl(slot, name, AF_INPUT_TIME, seconds, 0, 86399); }
    // days since 1970-01-01, 0 = none
    int input_date(int slot, const char* name) { return (int)decl(slot, name, AF_INPUT_DATE, 0, 0, 100000); }
    // Another study on the chart (id, 0 = none); its subgraph (1-based) is the input in the next slot, read with input(slot + 1).
    int input_study(int slot, const char* name) {
        int id = (int)decl(slot, name, AF_INPUT_STUDY, 0, 0, 10000);
        char sub[AF_NAME_LEN];
        std::snprintf(sub, sizeof sub, "%s Subgraph", name);
        decl(slot + 1, sub, AF_INPUT_SUBGRAPH, 1, 1, AF_MAX_SUBGRAPHS);
        return id;
    }
    // One half of a study setting in a slot of its own: kind is AF_INPUT_STUDY or AF_INPUT_SUBGRAPH.
    int input_part(int slot, const char* name, uint32_t kind, int def) {
        bool sub = kind == AF_INPUT_SUBGRAPH;
        return (int)decl(slot, name, kind, def, sub ? 1 : 0, sub ? AF_MAX_SUBGRAPHS : 10000);
    }
    // chart number, 0 = this chart
    int input_chart(int slot, const char* name, int def) { return (int)decl(slot, name, AF_INPUT_CHART, def, 0, 10000); }
    // A text. `def` must outlive the study (a string literal); read the current text with input_str.
    void input_text(int slot, const char* name, const char* def) {
        decl(slot, name, AF_INPUT_TEXT, 0, 0, 0);
        if (set_defaults()) c_->inputs[slot].choices = def;
    }
    const char* input_str(int slot) const { const char* p = c_->inputs[slot].choices; return p ? p : ""; }
    double input(int slot) const { return c_->inputs[slot].value; }
    int day(int i) const { return c_->day[i]; }
    int time_of_day(int i) const { return c_->time[i]; }
    // Colours bar i of a subgraph.
    void color(int slot, int i, uint32_t rgb) {
        paint(slot, i, 0xFF000000u | rgb);
    }
    // Shows bar i of a subgraph in its second colour (on) or its first.
    void second(int slot, int i, bool on) {
        paint(slot, i, on ? 1u : 0u);
    }
    // Colours and width the user chose for a subgraph.
    uint32_t color1(int slot) const { return c_->subgraphs[slot].color; }
    uint32_t color2(int slot) const { return c_->subgraphs[slot].color2; }
    uint32_t width(int slot) const { return c_->subgraphs[slot].width; }
    uint32_t style(int slot) const { return c_->subgraphs[slot].style; }
    // Set in set_defaults: colours by themselves from the two colours (0 none, 1 slope, 2 above or below 0, 3 as the bars, 4 angle, 5 as the closes).
    void auto_color(int slot, uint32_t mode) { if (set_defaults()) c_->subgraphs[slot].auto_color = mode; }
    // Line style: 0 solid, 1 dash, 2 dot, 3 dash-dot, 4 dash-dot-dot.
    void pattern(int slot, uint32_t style) { if (set_defaults()) c_->subgraphs[slot].line_style = style; }
    // Left out of the header line and the values window until the user wants it there.
    void quiet(int slot) { if (set_defaults()) c_->subgraphs[slot].quiet = 1; }
    // Draws the subgraph a number of bars further right.
    void shift(int slot, int bars) { c_->subgraphs[slot].shift = bars; }
    void set_style(int slot, uint32_t style) { c_->subgraphs[slot].style = style; }
    // Copies style, colours and width of subgraph `from` to `slot`.
    void set_look(int slot, int from) {
        AfSubgraph& a = c_->subgraphs[slot]; const AfSubgraph& b = c_->subgraphs[from];
        a.style = b.style; a.color = b.color; a.color2 = b.color2; a.width = b.width;
    }
    // Declares a subgraph with the number of its draw style in the Draw Style list.
    void subgraph_style(int slot, const char* name, uint32_t style, uint32_t color, uint32_t color2, uint32_t width) {
        subgraph(slot, name, Draw::Line, color, width);
        if (set_defaults()) { AfSubgraph& s = c_->subgraphs[slot]; s.style = style; s.color2 = color2; s.plain = 1; }
    }
    // Places after the last bar for bars to come: `bars` of them count and are drawn. Returns the array.
    double* ahead(int slot, int bars) {
        AfSubgraph& s = c_->subgraphs[slot];
        s.ahead = bars < AF_AHEAD ? bars : AF_AHEAD;
        return s.data + c_->array_size;
    }
    // The eight last persist numbers also outlast a full calculation.
    double* keep() { return c_->persist + (AF_MAX_PERSIST - 8); }

    int update_start() const { return c_->update_start; }
    double point_value() const { return c_->point_value; }
    int bar_seconds() const { return c_->bar_seconds; }  // 0 for other bar types
    int chart_number() const { return c_->chart_number; }
    int based_on() const { return c_->based_on; }        // study whose values stand in open to close, 0 = the price graph
    int last_day() const { return c_->day[c_->array_size - 1]; }
    int64_t now() const { return c_->now; }               // clock of the data service, unix ns
    int bar_type() const { return c_->bar_type; }         // 0 time, 1 volume, 2 trades, 3 range, ...
    double bar_param(int k) const { return c_->bar_param[k]; }
    int session_start() const { return c_->session[0]; }  // day session, seconds of the day
    int session_end() const { return c_->session[1]; }
    bool has_evening() const { return c_->session[2] >= 0; }
    int evening_start() const { return c_->session[2]; }
    int evening_end() const { return c_->session[3]; }
    int event() const { return c_->event; }               // entry of the study's shortcut menu that was chosen, else 0
    double event_price() const { return c_->event_price; }

    void subgraph(int slot, const char* name, Draw d, uint32_t color, uint32_t width) {
        if (!set_defaults()) return;
        AfSubgraph& s = c_->subgraphs[slot];
        copy(s.name, sizeof s.name, name);
        s.style = (uint32_t)d; s.color = color; s.width = width;
        if ((uint32_t)slot + 1 > c_->num_subgraphs) c_->num_subgraphs = (uint32_t)slot + 1;
    }
    // Output array of a subgraph, size() long. Undefined bars hold NaN.
    double* sg(int slot) { return c_->subgraphs[slot].data; }
    // Scratch arrays of a subgraph: kept between calls, zero at start.
    double* extra(int slot, int k) {
        double* p = c_->subgraphs[slot].extra[k];
        return p ? p : static_cast<double*>(c_->host->array(c_, slot, k));
    }

    double persist(int slot) const { return c_->persist[slot]; }
    void set_persist(int slot, double v) { c_->persist[slot] = v; }

    void declare(uint32_t flags) { if (set_defaults()) c_->decl_flags |= flags; }
    void alert(const char* msg, int priority = 0) { c_->host->alert(c_, msg, priority); }
    void log(const char* msg) { c_->host->log(msg); }
    void fail(const char* msg) { c_->failed = 1; copy(c_->error, sizeof c_->error, msg); }

    // End of bar i: the next bar's open, or one bar length after the last bar's open.
    int64_t bar_end(int i) const {
        if (i + 1 < c_->array_size) return c_->datetime[i + 1];
        if (i > 0) return c_->datetime[i] + (c_->datetime[i] - c_->datetime[i - 1]);
        return c_->datetime[i] + 60000000000LL;
    }
    // Liquidity summary of bar i. False when the host has no depth data for it.
    bool heat_bar(int i, int levels, AfHeatBar* out) {
        if (!c_->host || c_->host->size < sizeof(AfHost)) return false;
        return c_->host->heat_bar(c_, c_->datetime[i], bar_end(i), levels, out) != 0;
    }

    // Host functions. Arrays they return stay valid until the call of the study returns; null or 0 = nothing.
    // Output of subgraph sg (1-based) of study id on this chart, array_size long.
    const double* study(int id, int sg) const { return c_->host->study(c_, id, sg - 1); }
    // Array `what` (0 open, 1 high, 2 low, 3 close, 4 volume, 5 trades, 6 bid volume, 7 ask volume, ... see AfHost::chart) of another chart, matched to these bars.
    const double* chart(int chart, int what) const { return c_->host->chart(c_, chart, 0, what); }
    // Subgraph sg (1-based) of study id on another chart.
    const double* chart_study(int chart, int id, int sg) const { return c_->host->chart(c_, chart, id, 99 + sg); }
    // Volume at price of bar i, lowest price first.
    int vap(int i, const AfLevel** out) const { return c_->host->vap(c_, i, out); }
    bool quote(AfQuote* out) const { return c_->host->quote(c_, out) != 0; }
    int depth(bool asks, const AfDepth** out) const { return c_->host->depth(c_, asks ? 1 : 0, out); }  // best price first
    int trades(const AfTrade** out) const { return c_->host->trades(c_, out); }                          // newest last
    bool position(AfPosition* out) const { return c_->host->position(c_, out) != 0; }
    int fills(const AfFill** out) const { return c_->host->fills(c_, out); }
    int charts(const int32_t** out) const { return c_->host->charts(c_, out); }
    // Symbol of a chart (id 0), name of a study (sg -1) or of its subgraph (0-based); chart 0 = this one. Null = none.
    const char* name(int chart, int id, int sg) const { return c_->host->name(c_, chart, id, sg); }
    void ask(int what, double arg = 0) const { c_->host->ask(c_, what, arg); }  // AF_ASK_*
    // Sends an order in the symbol of the chart. Carried out only while automatic trading is on, always simulated. False when it is not.
    bool order(const AfOrder& o) const { return c_->host->order(c_, &o) != 0; }
    void menu(int id, const char* text) const { c_->host->menu(c_, id, text); }
    // Alert condition the user gave this study at bar i: 1 true, 0 false, -1 there is none.
    int condition(int i) const { return c_->host->condition(c_, i); }
    void draw(const AfDraw& d) const { c_->host->draw(c_, &d); }
    // align: 0 left, 1 centre, 2 right; +4 below the price, +8 above it.
    void text(int id, int bar, double y, const char* t, uint32_t color, uint32_t size, uint32_t align = 0) const { put(AF_TEXT, id, bar, 0, y, t, color, size, align); }
    // Fixed place: x and y are percent of the region from the left and the bottom.
    void text_fixed(int id, int x, double y, const char* t, uint32_t color, uint32_t size) const { put(AF_TEXT_FIXED, id, x, 0, y, t, color, size, 0); }
    // At a bar, y percent of the region from the bottom.
    void text_bar(int id, int bar, double y, const char* t, uint32_t color, uint32_t size, uint32_t align = 0) const { put(AF_TEXT_BAR, id, bar, 0, y, t, color, size, align); }
    // Line from (bar a, price ya) to (bar b, price yb); extend = ray to the right edge.
    void line(int id, int a, double ya, int b, double yb, uint32_t color, uint32_t width, bool extend = false) const {
        AfDraw d = {}; d.id = id; d.kind = extend ? AF_RAY : AF_LINE; d.bar1 = a; d.bar2 = b; d.y1 = ya; d.y2 = yb;
        d.color = color; d.background = 0xFFFFFFFFu; d.width = width; d.text = ""; draw(d);
    }

private:
    void put(uint32_t kind, int id, int bar, int bar2, double y, const char* t, uint32_t color, uint32_t size, uint32_t align) const {
        AfDraw d = {}; d.id = id; d.kind = kind; d.bar1 = bar; d.bar2 = bar2; d.y1 = y; d.color = color;
        d.background = 0xFFFFFFFFu; d.width = size; d.align = align; d.text = t; draw(d);
    }
    double at(const double* p, int i) const { assert(i <= c_->index && i < c_->array_size); return p[i]; }
    double decl(int slot, const char* name, uint32_t kind, double def, double lo, double hi) {
        if (!set_defaults()) return c_->inputs[slot].value;
        AfInput& in = c_->inputs[slot];
        copy(in.name, sizeof in.name, name);
        in.kind = kind; in.value = def; in.min = lo; in.max = hi;
        if ((uint32_t)slot + 1 > c_->num_inputs) c_->num_inputs = (uint32_t)slot + 1;
        return def;
    }
    void paint(int slot, int i, uint32_t v) {
        if (i < 0 || i >= c_->array_size) return;
        uint32_t* p = c_->subgraphs[slot].colors;
        if (!p && !v) return; // no colours yet: all bars have the first one anyway
        if (!p) p = static_cast<uint32_t*>(c_->host->array(c_, slot, -1));
        if (p) p[i] = v;
    }
    static void copy(char* dst, size_t n, const char* s) { std::strncpy(dst, s, n - 1); dst[n - 1] = 0; }
    AfStudyCtx* c_;
};

// Exceptions must not cross the C boundary: turn them into a failed study.
template <void (*F)(Ctx&)>
void tramp(AfStudyCtx* c) {
    Ctx ctx(c);
    try {
        F(ctx);
        ctx.declare(AF_DECL_ASKS);
    } catch (const std::exception& e) {
        ctx.fail(e.what());
    } catch (...) {
        ctx.fail("unknown exception");
    }
}

}  // namespace af

#define AF_STUDY(fn) static void fn(af::Ctx& sc)
#define AF_ENTRY(id, name, ver, fn) { id, name, ver, reinterpret_cast<void (*)(AfStudyCtx*)>(&af::tramp<fn>) }
// AF_EXPORT_STUDIES(AF_ENTRY("acme.my_ma", "My MA", 1, my_ma), ...)
#define AF_EXPORT_STUDIES(...)                                                                 \
    static const AfStudyDef af_defs[] = {__VA_ARGS__};                                          \
    extern "C" __declspec(dllexport) uint32_t af_abi_version(void) { return AF_ABI_VERSION; }   \
    extern "C" __declspec(dllexport) const AfStudyDef* af_studies(uint32_t* n) {                \
        *n = (uint32_t)(sizeof af_defs / sizeof af_defs[0]);                                    \
        return af_defs;                                                                         \
    }                                                                                           \
    extern "C" __declspec(dllexport) void af_plugin_init(const AfHost*) {}

#endif
