/* The wireless lab's radio bridge.
 *
 * The reader's decisions are made by the harness on the development machine. This app only
 * has the radios: it advertises the lab's Bluetooth service and relays what a phone writes,
 * and it exchanges NFC command frames with a card on request. The harness starts it over USB
 * and talks to it in the frames lab_ids.h lists.
 */
#include "lab_ids.h"
#include "lab_profile.h"

#include <bt/bt_service/bt.h>
#include <furi.h>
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
/* How long the card's side of the NFC loop waits for the harness before checking that the
 * card is still there. */
#define NFC_TURN_MS 100

typedef enum {
    FailedUnknownFrame = 1,
    FailedBluetooth = 2,
    FailedNfcExchange = 3,
    FailedNoCard = 4,
} Failed;

typedef enum {
    EventFromHarness,
    EventBluetoothStatus,
    EventOk,
    EventExit,
} EventType;

typedef struct {
    EventType type;
    BtStatus status;
    uint8_t frame[FRAME_MAX];
    size_t size;
} Event;

typedef struct {
    size_t size;
    uint8_t bytes[FRAME_MAX];
} Command;

typedef struct {
    RpcAppSystem *rpc;
    FuriMessageQueue *events;

    Gui *gui;
    ViewPort *view;
    FuriMutex *lock;
    char line_bluetooth[32];
    char line_nfc[32];

    Bt *bt;
    FuriHalBleProfileBase *profile;
    bool advertising;
    bool connected;

    Nfc *nfc;
    NfcPoller *poller;
    FuriMessageQueue *commands;
    bool card_reported;
} App;

/* ---- To the harness ---------------------------------------------------- */

static void report(App *app, uint8_t tag, const uint8_t *payload, size_t size) {
    if (!app->rpc || size > FRAME_MAX - 1)
        return;
    uint8_t frame[FRAME_MAX];
    frame[0] = tag;
    if (size)
        memcpy(&frame[1], payload, size);
    rpc_system_app_exchange_data(app->rpc, frame, size + 1);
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
    if (type == LabProfileEventSubscribed) {
        report(app, LAB_FROM_BLE_SUBSCRIBED, NULL, 0);
    } else if (type == LabProfileEventResponse) {
        report(app, LAB_FROM_BLE_RESPONSE, data, size);
    }
}

static void on_bluetooth_status(BtStatus status, void *context) {
    App *app = context;
    Event event = {.type = EventBluetoothStatus, .status = status};
    furi_message_queue_put(app->events, &event, 0);
}

static void bluetooth_start(App *app) {
    if (app->advertising)
        return;
    bt_disconnect(app->bt);
    /* The radio needs a moment to let go of whoever was connected. */
    furi_delay_ms(200);
    app->profile = bt_profile_start(app->bt, lab_profile, NULL);
    if (!app->profile) {
        report_failed(app, FailedBluetooth);
        return;
    }
    lab_profile_set_callback(app->profile, on_profile_event, app);
    bt_set_status_changed_callback(app->bt, on_bluetooth_status, app);
    app->advertising = true;
    show(app, app->line_bluetooth, "BT: advertising");
}

static void bluetooth_stop(App *app) {
    if (!app->advertising)
        return;
    bt_set_status_changed_callback(app->bt, NULL, NULL);
    bt_disconnect(app->bt);
    furi_delay_ms(200);
    /* Hands the radio back to the device's own profile. */
    furi_check(bt_profile_restore_default(app->bt));
    app->profile = NULL;
    app->advertising = false;
    app->connected = false;
    show(app, app->line_bluetooth, "BT: off");
}

static void bluetooth_status(App *app, BtStatus status) {
    bool connected = status == BtStatusConnected;
    if (connected == app->connected)
        return;
    app->connected = connected;
    report(app, connected ? LAB_FROM_BLE_CONNECTED : LAB_FROM_BLE_DISCONNECTED, NULL, 0);
    show(app, app->line_bluetooth, connected ? "BT: phone connected" : "BT: advertising");
}

/* ---- NFC --------------------------------------------------------------- */

/* Runs on the poller's own thread, again and again for as long as a card is in the field. */
static NfcCommand on_card(NfcGenericEvent event, void *context) {
    App *app = context;
    const Iso14443_4aPollerEvent *card_event = event.event_data;
    if (card_event->type != Iso14443_4aPollerEventTypeReady) {
        if (app->card_reported) {
            app->card_reported = false;
            report(app, LAB_FROM_NFC_CARD_LOST, NULL, 0);
            show(app, app->line_nfc, "NFC: polling");
        }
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

    Command command;
    if (furi_message_queue_get(app->commands, &command, NFC_TURN_MS) != FuriStatusOk) {
        return NfcCommandContinue;
    }

    BitBuffer *tx = bit_buffer_alloc(FRAME_MAX);
    BitBuffer *rx = bit_buffer_alloc(FRAME_MAX);
    bit_buffer_copy_bytes(tx, command.bytes, command.size);
    Iso14443_4aError error = iso14443_4a_poller_send_block(event.instance, tx, rx);
    NfcCommand next = NfcCommandContinue;
    if (error == Iso14443_4aErrorNone) {
        report(app, LAB_FROM_NFC_ANSWER, bit_buffer_get_data(rx), bit_buffer_get_size_bytes(rx));
    } else {
        FURI_LOG_W(TAG, "exchange failed: %d", error);
        app->card_reported = false;
        report(app, LAB_FROM_NFC_CARD_LOST, NULL, 0);
        show(app, app->line_nfc, "NFC: polling");
        next = NfcCommandReset;
    }
    bit_buffer_free(tx);
    bit_buffer_free(rx);
    return next;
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
        bt_disconnect(app->bt);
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

/* Runs on the remote-control service's thread: hand the work to the app's own. */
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
        event.type = EventExit;
        furi_message_queue_put(app->events, &event, FuriWaitForever);
        rpc_system_app_confirm(app->rpc, true);
        break;
    case RpcAppEventTypeSessionClose:
        /* The harness is gone; so is the pointer it lent. */
        rpc_system_app_set_callback(app->rpc, NULL, NULL);
        app->rpc = NULL;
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
    canvas_draw_str(canvas, 2, 26, app->rpc ? "Harness: connected" : "Start me from the harness");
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
    strlcpy(app->line_bluetooth, "BT: off", sizeof(app->line_bluetooth));
    strlcpy(app->line_nfc, "NFC: off", sizeof(app->line_nfc));

    app->bt = furi_record_open(RECORD_BT);
    app->nfc = nfc_alloc();

    app->view = view_port_alloc();
    view_port_draw_callback_set(app->view, on_draw, app);
    view_port_input_callback_set(app->view, on_input, app);
    app->gui = furi_record_open(RECORD_GUI);
    gui_add_view_port(app->gui, app->view, GuiLayerFullscreen);

    /* Started over USB, the device passes a pointer to its remote-control session this way. */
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
        if (furi_message_queue_get(app->events, &event, FuriWaitForever) != FuriStatusOk)
            continue;
        switch (event.type) {
        case EventFromHarness:
            on_frame(app, event.frame, event.size);
            break;
        case EventBluetoothStatus:
            bluetooth_status(app, event.status);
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
    if (app->rpc) {
        rpc_system_app_set_callback(app->rpc, NULL, NULL);
        rpc_system_app_send_exited(app->rpc);
        app->rpc = NULL;
    }

    gui_remove_view_port(app->gui, app->view);
    furi_record_close(RECORD_GUI);
    view_port_free(app->view);
    nfc_free(app->nfc);
    furi_record_close(RECORD_BT);
    furi_mutex_free(app->lock);
    furi_message_queue_free(app->commands);
    furi_message_queue_free(app->events);
    free(app);
    return 0;
}
