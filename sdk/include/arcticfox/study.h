#ifndef ARCTICFOX_STUDY_H
#define ARCTICFOX_STUDY_H
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define AF_ABI_MAJOR 3u
#define AF_ABI_MINOR 2u
#define AF_ABI_VERSION ((AF_ABI_MAJOR << 16) | AF_ABI_MINOR)

#define AF_MAX_INPUTS 64
#define AF_MAX_SUBGRAPHS 68
#define AF_MAX_EXTRA 6
#define AF_AHEAD 200
#define AF_MAX_PERSIST 32
#define AF_NAME_LEN 80
#define AF_ERR_LEN 128

#define AF_FLAG_SET_DEFAULTS 1u
#define AF_FLAG_FULL_RECALC 2u
#define AF_FLAG_LAST_BAR 4u

#define AF_INPUT_INT 1u
#define AF_INPUT_FLOAT 2u
#define AF_INPUT_BOOL 3u
#define AF_INPUT_COLOR 4u
#define AF_INPUT_LIST 5u
#define AF_INPUT_TIME 6u
#define AF_INPUT_DATE 7u
#define AF_INPUT_STUDY 8u
#define AF_INPUT_SUBGRAPH 9u
#define AF_INPUT_CHART 10u
#define AF_INPUT_TEXT 11u

#define AF_DRAW_LINE 0u
#define AF_DRAW_BAR 1u
#define AF_DRAW_POINT 2u
#define AF_DRAW_DASH 3u
#define AF_DRAW_HIDDEN 4u
#define AF_DRAW_IGNORE 5u
#define AF_DRAW_STAIR 6u
#define AF_DRAW_ARROW_UP 10u
#define AF_DRAW_ARROW_DOWN 11u
#define AF_DRAW_COLOR_BAR 18u
#define AF_DRAW_LINE_SKIP_ZEROS 26u
#define AF_DRAW_FILL_TOP 27u
#define AF_DRAW_FILL_BOTTOM 28u
#define AF_DRAW_BACKGROUND 75u

#define AF_DECL_HEATMAP_LAYER 1u
#define AF_DECL_BUBBLE_LAYER 2u
#define AF_DECL_SEPARATE_PANE 4u
#define AF_DECL_UNDERNEATH 8u
#define AF_DECL_MAIN_PRICE 16u
#define AF_DECL_BARS 32u
#define AF_DECL_CLOCK 64u
#define AF_DECL_ASKS 128u
#define AF_ASK_RECALC 1
#define AF_ASK_CLOSE_CHART 2
#define AF_ASK_CLOSE_BOOK 3
#define AF_ASK_SCALE_AUTO 4
#define AF_ASK_EVENING 5
#define AF_ASK_PROFILE_NOW 6

#define AF_ORDER_ENTER 0
#define AF_ORDER_FLATTEN 1
#define AF_ORDER_CANCEL 2
#define AF_ORDER_MOVE 3

#define AF_CLEAR 0u
#define AF_TEXT 1u
#define AF_LINE 2u
#define AF_RAY 3u
#define AF_RECT 4u
#define AF_TEXT_FIXED 5u
#define AF_TEXT_BAR 6u
#define AF_TRIANGLE 7u

typedef struct AfInput {
    char name[AF_NAME_LEN];
    uint32_t kind;
    double value;
    double min;
    double max;
    const char* choices;
} AfInput;

typedef struct AfSubgraph {
    char name[AF_NAME_LEN];
    uint32_t style;
    uint32_t color;
    uint32_t color2;
    uint32_t width;
    uint32_t line_style;
    int32_t shift;
    uint32_t plain;
    uint32_t quiet;
    uint32_t auto_color;
    int32_t ahead;
    double* data;
    uint32_t* colors;
    double* extra[AF_MAX_EXTRA];
} AfSubgraph;

typedef struct AfLevel {
    int32_t px;
    uint32_t bid, ask, trades;
} AfLevel;

typedef struct AfQuote {
    double bid, ask, bid_size, ask_size, last, last_size;
    int64_t time;
    double open, high, low, prev_close, volume;
    double bid_total, ask_total;
} AfQuote;
typedef struct AfDepth {
    double price, size;
    double change;
} AfDepth;
typedef struct AfTrade {
    int64_t time;
    double price, qty, bid, ask, bid_size, ask_size, bid_total, ask_total;
    int32_t side;
} AfTrade;
typedef struct AfPosition {
    double qty;
    double price, open_pl, closed_pl;
    int32_t working;
    double order_qty;
    double account_pl;
} AfPosition;
typedef struct AfFill {
    int64_t time;
    double price;
    double qty;
} AfFill;

typedef struct AfDraw {
    int32_t id;
    uint32_t kind;
    int32_t bar1, bar2;
    double y1, y2;
    uint32_t color, background, width, align;
    const char* text;
    int32_t bar3;
    double y3;
} AfDraw;

typedef struct AfHeatBar {
    double bid_wall_px, bid_wall_qty, bid_wall_age_ms;
    double ask_wall_px, ask_wall_qty, ask_wall_age_ms;
    double imbalance;
    uint32_t appeared_bid, appeared_ask;
    uint32_t pulled_bid, pulled_ask;
    uint32_t filled_bid, filled_ask;
    uint32_t absorbed_bid, absorbed_ask;
    double bid_max, ask_max;
} AfHeatBar;

typedef struct AfOrder {
    int32_t action;
    int32_t kind;
    double qty;
    double price, limit;
    double target, stop;
} AfOrder;
struct AfStudyCtx;

typedef struct AfHost {
    uint32_t size;
    uint32_t abi_version;
    void (*alert)(struct AfStudyCtx* ctx, const char* msg, int32_t priority);
    void (*log)(const char* msg);
    int32_t (*heat_bar)(struct AfStudyCtx* ctx, int64_t t0, int64_t t1, int32_t levels, AfHeatBar* out);
    const double* (*study)(struct AfStudyCtx* ctx, int32_t id, int32_t sg);
    const double* (*chart)(struct AfStudyCtx* ctx, int32_t chart, int32_t id, int32_t what);
    int32_t (*vap)(struct AfStudyCtx* ctx, int32_t bar, const AfLevel** out);
    int32_t (*quote)(struct AfStudyCtx* ctx, AfQuote* out);
    void (*draw)(struct AfStudyCtx* ctx, const AfDraw* d);
    int32_t (*depth)(struct AfStudyCtx* ctx, int32_t side, const AfDepth** out);
    int32_t (*trades)(struct AfStudyCtx* ctx, const AfTrade** out);
    int32_t (*position)(struct AfStudyCtx* ctx, AfPosition* out);
    int32_t (*fills)(struct AfStudyCtx* ctx, const AfFill** out);
    int32_t (*charts)(struct AfStudyCtx* ctx, const int32_t** out);
    const char* (*name)(struct AfStudyCtx* ctx, int32_t chart, int32_t id, int32_t sg);
    void (*ask)(struct AfStudyCtx* ctx, int32_t what, double arg);
    int32_t (*order)(struct AfStudyCtx* ctx, const AfOrder* o);
    void (*menu)(struct AfStudyCtx* ctx, int32_t id, const char* text);
    int32_t (*condition)(struct AfStudyCtx* ctx, int32_t bar);
    void* (*array)(struct AfStudyCtx* ctx, int32_t slot, int32_t k);
} AfHost;

typedef struct AfStudyCtx {
    uint32_t size;
    uint32_t flags;
    int32_t index;
    int32_t array_size;
    int32_t update_start;
    double tick_size;
    const double* open;
    const double* high;
    const double* low;
    const double* close;
    const double* volume;
    const double* num_trades;
    const double* bid_volume;
    const double* ask_volume;
    const int64_t* datetime;
    const int32_t* day;
    const int32_t* time;
    double point_value;
    int32_t bar_seconds;
    int32_t chart_number;
    uint32_t num_inputs;
    uint32_t num_subgraphs;
    AfInput inputs[AF_MAX_INPUTS];
    AfSubgraph subgraphs[AF_MAX_SUBGRAPHS];
    double persist[AF_MAX_PERSIST];
    void* persist_ptr[AF_MAX_PERSIST];
    const AfHost* host;
    void* host_private;
    uint32_t failed;
    char error[AF_ERR_LEN];
    uint32_t decl_flags;
    int32_t session[4];
    int32_t bar_type;
    double bar_param[4];
    int64_t now;
    int32_t based_on;
    int32_t event;
    double event_price;
    const int64_t* brick;
} AfStudyCtx;

typedef struct AfStudyDef {
    const char* id;
    const char* name;
    uint32_t version;
    void (*run)(AfStudyCtx* sc);
} AfStudyDef;

#ifdef __cplusplus
}
#endif
#endif
