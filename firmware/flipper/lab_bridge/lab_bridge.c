/* The wireless lab's radio bridge.
 *
 * The harness on the development machine decides everything;
 * this app only has the radios. The harness starts it over USB
 * and talks to it in the frames lab_ids.h lists.
 */
#include "lab_ids.h"
#include "lab_profile.h"

#include <bt/bt_service/bt.h>
#include <furi.h>
#include <furi_hal_bt.h>
#include <gui/gui.h>
#include <gui/view_port.h>
#include <input/input.h>
#include <nfc/nfc.h>
#include <nfc/nfc_poller.h>
#include <nfc/protocols/iso14443_3a/iso14443_3a.h>
#include <nfc/protocols/iso14443_4a/iso14443_4a.h>
#include <nfc/protocols/iso14443_4a/iso14443_4a_poller.h>
#include <rpc/rpc_app.h>
#include <toolbox/bit_buffer.h>

#define TAG "LabBridge"

#define FRAME_MAX 96
/* How long the NFC loop waits for the harness
 * before it checks that the card is still there. */
#define NFC_TURN_MS 100
/* How long the app says where to start it from, when it was started by hand.
 * It must not stay open, because then the harness could not start it. */
#define NOTICE_MS 2000
/* The firmware advertises every 80 to 100 ms for a minute, then only every
 * 1 to 2.5 s (`gap.c` in unlshd-098). A phone that has scanned for a while
 * listens in short windows, which miss most of those.
 * Starting again within the minute keeps to the fast rate. */
#define ADVERTISE_AGAIN_MS 50000

typedef enum {
    FailedUnknownFrame = 1,
    FailedBluetooth = 2,
    FailedNfcExchange = 3,
    FailedNoCard = 4,
} Failed;

typedef enum {
    EventFromHarness,
    EventAdvertiseAgain,
    EventPhoneDone,
    EventOk,
    EventExit,
} EventType;

typedef struct {
    EventType type;
    uint8_t frame[FRAME_MAX];
    size_t size;
} Event;

typedef struct {
    size_t size;
    uint8_t bytes[FRAME_MAX];
} Command;

typedef struct {
    /* Reports come from the Bluetooth and NFC threads as well as this one,
     * and the session can end on the remote-control thread at any moment,
     * after which the device frees it. So `rpc` is read and cleared under `rpc_lock`. */
    RpcAppSystem *rpc;
    FuriMutex *rpc_lock;
    FuriMessageQueue *events;

    Gui *gui;
    ViewPort *view;
    FuriMutex *lock;
    char line_bluetooth[32];
    char line_nfc[32];

    Bt *bt;
    FuriHalBleProfileBase *profile;
    bool advertising;
    /* Both are set on the Bluetooth thread. */
    volatile bool phone_connected;
    volatile bool phone_done;
    FuriTimer *advertise_again;

    Nfc *nfc;
    NfcPoller *poller;
    FuriMessageQueue *commands;
    bool card_reported;
} App;

/* ---- To the harness ---------------------------------------------------- */

static void report(App *app, uint8_t tag, const uint8_t *payload, size_t size) {
    if (size > FRAME_MAX - 1)
        return;
    uint8_t frame[FRAME_MAX];
    frame[0] = tag;
    if (size)
        memcpy(&frame[1], payload, size);
    furi_mutex_acquire(app->rpc_lock, FuriWaitForever);
    if (app->rpc)
        rpc_system_app_exchange_data(app->rpc, frame, size + 1);
    furi_mutex_release(app->rpc_lock);
}

static bool harness_connected(App *app) {
    furi_mutex_acquire(app->rpc_lock, FuriWaitForever);
    bool connected = app->rpc != NULL;
    furi_mutex_release(app->rpc_lock);
    return connected;
}

/* Lets go of the session: its pointer is not to be used after this. */
static void harness_forget(App *app) {
    furi_mutex_acquire(app->rpc_lock, FuriWaitForever);
    if (app->rpc)
        rpc_system_app_set_callback(app->rpc, NULL, NULL);
    app->rpc = NULL;
    furi_mutex_release(app->rpc_lock);
}

static void report_failed(App *app, Failed code) {
    uint8_t byte = code;
    report(app, LAB_FROM_FAILED, &byte, 1);
}

static void show(App *app, char *line, const char *text) {
    furi_mutex_acquire(app->lock, FuriWaitForever);
    strlcpy(line, text, sizeof(app->line_bluetooth));
    furi_mutex_release(app->lock);
    view_port_update(app->view);
}

/* ---- Bluetooth --------------------------------------------------------- */

static void on_profile_event(LabProfileEventType type, const uint8_t *data, size_t size,
                             void *context) {
    App *app = context;
    switch (type) {
    case LabProfileEventConnected:
        app->phone_connected = true;
        app->phone_done = false;
        report(app, LAB_FROM_BLE_CONNECTED, NULL, 0);
        show(app, app->line_bluetooth, "BT: phone connected");
        break;
    case LabProfileEventDisconnected:
        app->phone_connected = false;
        report(app, LAB_FROM_BLE_DISCONNECTED, NULL, 0);
        show(app, app->line_bluetooth, "BT: advertising");
        break;
    case LabProfileEventSubscribed:
        report(app, LAB_FROM_BLE_SUBSCRIBED, NULL, 0);
        break;
    case LabProfileEventUnsubscribed: {
        /* Closing the connection waits for the radio, which this thread serves. */
        Event event = {.type = EventPhoneDone};
        app->phone_done = true;
        furi_message_queue_put(app->events, &event, 0);
        break;
    }
    case LabProfileEventResponse:
        report(app, LAB_FROM_BLE_RESPONSE, data, size);
        break;
    }
}

/* Also stops advertising. */
static void bluetooth_drop(App *app) {
    bt_disconnect(app->bt);
    /* The radio needs a moment to let go of whoever was connected. */
    furi_delay_ms(200);
}

static void bluetooth_start(App *app) {
    if (app->advertising)
        return;
    bluetooth_drop(app);
    app->profile = bt_profile_start(app->bt, lab_profile, NULL);
    if (!app->profile) {
        report_failed(app, FailedBluetooth);
        return;
    }
    app->phone_connected = false;
    lab_profile_set_callback(app->profile, on_profile_event, app);
    /* With Bluetooth off in the Flipper's settings,
     * a profile does not advertise by itself. */
    furi_hal_bt_start_advertising();
    app->advertising = true;
    furi_timer_start(app->advertise_again, ADVERTISE_AGAIN_MS);
    show(app, app->line_bluetooth, "BT: advertising");
}

/* Runs on the timer thread, which must not wait for the radio. */
static void on_advertise_again(void *context) {
    App *app = context;
    Event event = {.type = EventAdvertiseAgain};
    furi_message_queue_put(app->events, &event, 0);
}

static void bluetooth_advertise_again(App *app) {
    if (!app->advertising || app->phone_connected)
        return;
    furi_hal_bt_stop_advertising();
    furi_hal_bt_start_advertising();
}

static void bluetooth_hang_up(App *app) {
    if (!app->advertising)
        return;
    bluetooth_drop(app);
    furi_hal_bt_start_advertising();
}

/* Android tells its app at once that the connection is closed, but may keep it open for
 * seconds, and no other phone gets in meanwhile. So the phone says when it is done. */
static void bluetooth_phone_done(App *app) {
    /* By now it may have left, and another may have come. */
    if (app->phone_connected && app->phone_done)
        bluetooth_hang_up(app);
}

static void bluetooth_stop(App *app) {
    if (!app->advertising)
        return;
    furi_timer_stop(app->advertise_again);
    bluetooth_drop(app);
    furi_check(bt_profile_restore_default(app->bt));
    app->profile = NULL;
    app->advertising = false;
    show(app, app->line_bluetooth, "BT: off");
}

/* ---- NFC --------------------------------------------------------------- */

static void card_lost(App *app) {
    if (!app->card_reported)
        return;
    app->card_reported = false;
    furi_message_queue_reset(app->commands);
    report(app, LAB_FROM_NFC_CARD_LOST, NULL, 0);
    show(app, app->line_nfc, "NFC: polling");
}

/* Runs on the poller's own thread, over and over while a card is in the field. */
static NfcCommand on_card(NfcGenericEvent event, void *context) {
    App *app = context;
    const Iso14443_4aPollerEvent *card_event = event.event_data;
    if (card_event->type != Iso14443_4aPollerEventTypeReady) {
        card_lost(app);
        return NfcCommandReset;
    }

    if (!app->card_reported) {
        const Iso14443_4aData *data = nfc_poller_get_data(app->poller);
        size_t uid_size = 0;
        const uint8_t *uid = iso14443_3a_get_uid(iso14443_4a_get_base_data(data), &uid_size);
        app->card_reported = true;
        report(app, LAB_FROM_NFC_CARD_FOUND, uid, uid_size);
        show(app, app->line_nfc, "NFC: card in field");
    }

    BitBuffer *tx = bit_buffer_alloc(FRAME_MAX);
    BitBuffer *rx = bit_buffer_alloc(FRAME_MAX);
    Iso14443_4aError error;
    Command command;
    if (furi_message_queue_get(app->commands, &command, NFC_TURN_MS) == FuriStatusOk) {
        bit_buffer_copy_bytes(tx, command.bytes, command.size);
        error = iso14443_4a_poller_send_block(event.instance, tx, rx);
        if (error == Iso14443_4aErrorNone) {
            report(app, LAB_FROM_NFC_ANSWER, bit_buffer_get_data(rx),
                   bit_buffer_get_size_bytes(rx));
        }
    } else {
        /* A card answers an empty NAK for as long as it is there.
         * The poller itself never looks again once a card is ready. */
        error = iso14443_4a_poller_send_receive_ready_block(event.instance, false, tx, rx);
    }
    bit_buffer_free(tx);
    bit_buffer_free(rx);
    if (error == Iso14443_4aErrorNone)
        return NfcCommandContinue;

    FURI_LOG_I(TAG, "card gone: %d", error);
    /* Without this the poller takes the next card for this one,
     * and does not greet it. */
    iso14443_4a_poller_halt(event.instance);
    card_lost(app);
    return NfcCommandReset;
}

static void card_poll_start(App *app) {
    if (app->poller)
        return;
    furi_message_queue_reset(app->commands);
    app->card_reported = false;
    app->poller = nfc_poller_alloc(app->nfc, NfcProtocolIso14443_4a);
    nfc_poller_start(app->poller, on_card, app);
    show(app, app->line_nfc, "NFC: polling");
}

static void card_poll_stop(App *app) {
    if (!app->poller)
        return;
    nfc_poller_stop(app->poller);
    nfc_poller_free(app->poller);
    app->poller = NULL;
    show(app, app->line_nfc, "NFC: off");
}

/* ---- From the harness -------------------------------------------------- */

static void on_frame(App *app, const uint8_t *frame, size_t size) {
    if (size == 0)
        return;
    const uint8_t *payload = &frame[1];
    size_t length = size - 1;

    switch (frame[0]) {
    case LAB_TO_HELLO: {
        uint8_t version = LAB_FRAMING_VERSION;
        report(app, LAB_FROM_HELLO, &version, 1);
        break;
    }
    case LAB_TO_BLE_ADVERTISE:
        if (length == 1 && payload[0]) {
            bluetooth_start(app);
        } else {
            bluetooth_stop(app);
        }
        break;
    case LAB_TO_BLE_CHALLENGE:
        if (!app->profile || length != LAB_CHALLENGE_LEN ||
            !lab_profile_send_challenge(app->profile, payload)) {
            report_failed(app, FailedBluetooth);
        }
        break;
    case LAB_TO_BLE_VERDICT:
        if (!app->profile || length != 1 || !lab_profile_send_verdict(app->profile, payload[0])) {
            report_failed(app, FailedBluetooth);
        }
        break;
    case LAB_TO_BLE_DISCONNECT:
        bluetooth_hang_up(app);
        break;
    case LAB_TO_NFC_POLL:
        if (length == 1 && payload[0]) {
            card_poll_start(app);
        } else {
            card_poll_stop(app);
        }
        break;
    case LAB_TO_NFC_EXCHANGE: {
        if (!app->poller || !app->card_reported) {
            report_failed(app, FailedNoCard);
            break;
        }
        Command command = {.size = length};
        memcpy(command.bytes, payload, length);
        if (furi_message_queue_put(app->commands, &command, 0) != FuriStatusOk) {
            report_failed(app, FailedNfcExchange);
        }
        break;
    }
    default:
        report_failed(app, FailedUnknownFrame);
        break;
    }
}

/* Runs on the remote-control service's thread. */
static void on_rpc(const RpcAppSystemEvent *rpc_event, void *context) {
    App *app = context;
    Event event = {0};
    switch (rpc_event->type) {
    case RpcAppEventTypeDataExchange:
        if (rpc_event->data.type == RpcAppSystemEventDataTypeBytes &&
            rpc_event->data.bytes.size <= FRAME_MAX) {
            event.type = EventFromHarness;
            event.size = rpc_event->data.bytes.size;
            memcpy(event.frame, rpc_event->data.bytes.ptr, event.size);
            furi_message_queue_put(app->events, &event, FuriWaitForever);
            rpc_system_app_confirm(app->rpc, true);
        } else {
            rpc_system_app_confirm(app->rpc, false);
        }
        break;
    case RpcAppEventTypeAppExit:
        /* Confirmed first: once the exit is queued, the app may let go of `rpc` and free itself. */
        rpc_system_app_confirm(app->rpc, true);
        event.type = EventExit;
        furi_message_queue_put(app->events, &event, FuriWaitForever);
        break;
    case RpcAppEventTypeSessionClose:
        /* The device frees the session as soon as this returns. */
        harness_forget(app);
        event.type = EventExit;
        furi_message_queue_put(app->events, &event, FuriWaitForever);
        break;
    default:
        rpc_system_app_confirm(app->rpc, false);
        break;
    }
}

/* ---- Screen and buttons ------------------------------------------------ */

static void on_draw(Canvas *canvas, void *context) {
    App *app = context;
    furi_mutex_acquire(app->lock, FuriWaitForever);
    canvas_clear(canvas);
    canvas_set_font(canvas, FontPrimary);
    canvas_draw_str(canvas, 2, 12, "Lab Bridge");
    canvas_set_font(canvas, FontSecondary);
    canvas_draw_str(canvas, 2, 26,
                    harness_connected(app) ? "Harness: connected" : "Start me from the harness");
    canvas_draw_str(canvas, 2, 38, app->line_bluetooth);
    canvas_draw_str(canvas, 2, 50, app->line_nfc);
    canvas_draw_str(canvas, 2, 62, "OK: touch   Back: exit");
    furi_mutex_release(app->lock);
}

static void on_input(InputEvent *input, void *context) {
    App *app = context;
    if (input->type != InputTypeShort)
        return;
    Event event = {0};
    if (input->key == InputKeyOk) {
        event.type = EventOk;
    } else if (input->key == InputKeyBack) {
        event.type = EventExit;
    } else {
        return;
    }
    furi_message_queue_put(app->events, &event, 0);
}

/* ---- The app ----------------------------------------------------------- */

int32_t lab_bridge_app(void *arguments) {
    App *app = malloc(sizeof(App));
    app->events = furi_message_queue_alloc(8, sizeof(Event));
    app->commands = furi_message_queue_alloc(2, sizeof(Command));
    app->lock = furi_mutex_alloc(FuriMutexTypeNormal);
    app->rpc_lock = furi_mutex_alloc(FuriMutexTypeNormal);
    app->advertise_again = furi_timer_alloc(on_advertise_again, FuriTimerTypePeriodic, app);
    strlcpy(app->line_bluetooth, "BT: off", sizeof(app->line_bluetooth));
    strlcpy(app->line_nfc, "NFC: off", sizeof(app->line_nfc));

    app->bt = furi_record_open(RECORD_BT);
    app->nfc = nfc_alloc();

    app->view = view_port_alloc();
    view_port_draw_callback_set(app->view, on_draw, app);
    view_port_input_callback_set(app->view, on_input, app);
    app->gui = furi_record_open(RECORD_GUI);
    gui_add_view_port(app->gui, app->view, GuiLayerFullscreen);

    /* How the device passes its remote-control session to an app started over USB. */
    uint32_t rpc = 0;
    if (arguments && sscanf((const char *)arguments, "RPC %lX", &rpc) == 1) {
        app->rpc = (RpcAppSystem *)rpc;
        rpc_system_app_set_callback(app->rpc, on_rpc, app);
        rpc_system_app_send_started(app->rpc);
    }
    view_port_update(app->view);

    Event event;
    bool running = true;
    while (running) {
        uint32_t wait = harness_connected(app) ? FuriWaitForever : NOTICE_MS;
        if (furi_message_queue_get(app->events, &event, wait) != FuriStatusOk) {
            running = harness_connected(app);
            continue;
        }
        switch (event.type) {
        case EventFromHarness:
            on_frame(app, event.frame, event.size);
            break;
        case EventAdvertiseAgain:
            bluetooth_advertise_again(app);
            break;
        case EventPhoneDone:
            bluetooth_phone_done(app);
            break;
        case EventOk:
            report(app, LAB_FROM_TOUCHED, NULL, 0);
            break;
        case EventExit:
            running = false;
            break;
        }
    }

    card_poll_stop(app);
    bluetooth_stop(app);
    /* Said under the lock, so that the session cannot end in between. */
    furi_mutex_acquire(app->rpc_lock, FuriWaitForever);
    RpcAppSystem *session = app->rpc;
    if (session) {
        rpc_system_app_set_callback(session, NULL, NULL);
        app->rpc = NULL;
        rpc_system_app_send_exited(session);
    }
    furi_mutex_release(app->rpc_lock);

    gui_remove_view_port(app->gui, app->view);
    furi_record_close(RECORD_GUI);
    view_port_free(app->view);
    nfc_free(app->nfc);
    furi_record_close(RECORD_BT);
    furi_timer_free(app->advertise_again);
    furi_mutex_free(app->rpc_lock);
    furi_mutex_free(app->lock);
    furi_message_queue_free(app->commands);
    furi_message_queue_free(app->events);
    free(app);
    return 0;
}
