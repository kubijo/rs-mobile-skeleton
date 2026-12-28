/* The wireless lab's radio bridge, with ultra-wideband.
 *
 * The harness on the development machine decides everything;
 * this sketch only has the radios. The phone agrees a ranging session
 * with the board's own library, over that library's Bluetooth service.
 *
 * A serial line that starts with the mark is a frame, either way.
 * Any other line is the library logging.
 *
 * One phone at a time: the library would take several,
 * but the harness's frames do not say which phone they mean.
 */

#include <Arduino.h>
#include <ArduinoBLE.h>
#include <StellaUWB.h>

#include "lab_ids.h"

/* The longest frame either way is a tag and a response. */
#define FRAME_MAX (1 + LAB_RESPONSE_LEN)
/* Two characters a byte, the mark, and room for the line's end. */
#define LINE_MAX (2 * FRAME_MAX + 4)
/* How often advertising is switched off again while the harness wants none:
 * the library switches it on after each connection and disconnection. */
#define QUIET_EVERY_MS 500
/* What the library reports for a round without a distance. */
#define NO_DISTANCE 0xFFFF
#define SIGNAL_EVERY_MS 200
/* What the Bluetooth library reports when it could not measure. */
#define NO_SIGNAL 127

static BLEService labService(LAB_SERVICE_UUID);
static BLECharacteristic labChallenge(LAB_CHALLENGE_UUID, BLENotify, LAB_CHALLENGE_LEN);
static BLECharacteristic labResponse(LAB_RESPONSE_UUID, BLEWrite, LAB_RESPONSE_LEN);
static BLECharacteristic labVerdict(LAB_VERDICT_UUID, BLENotify, 1);
static BLECharacteristic labSignal(LAB_SIGNAL_UUID, BLEWrite, 1);

static BLEDevice phone;
static bool connected = false;
static bool phoneDone = false;
static bool uwbStarted = false;
static unsigned long signalAt = 0;

/* The library's first poll starts advertising,
 * so it gets none until the harness asks for that. */
static bool advertising = false;
static bool polling = false;
static unsigned long quietAt = 0;

/* The ranging callback runs on the library's own thread.
 * It leaves the distance here, so that only the loop writes frames. */
static volatile uint16_t lastDistance = NO_DISTANCE;
static volatile bool distanceReady = false;
static volatile bool rangingEnded = false;

static char line[LINE_MAX];
static size_t lineLength = 0;
static bool lineTooLong = false;

/* One call, so that a log line from another thread cannot land inside the frame.
 * It starts with a line end, in case such a line is half written. */
static void sendFrame(uint8_t tag, const uint8_t *payload, size_t length) {
    static const char digits[] = "0123456789abcdef";
    char out[LINE_MAX + 1];
    size_t at = 0;
    out[at++] = '\n';
    out[at++] = LAB_LINE_MARK;
    out[at++] = digits[tag >> 4];
    out[at++] = digits[tag & 0x0F];
    for (size_t i = 0; i < length && i < FRAME_MAX - 1; i++) {
        out[at++] = digits[payload[i] >> 4];
        out[at++] = digits[payload[i] & 0x0F];
    }
    out[at++] = '\n';
    Serial.write((const uint8_t *)out, at);
}

static void sendTag(uint8_t tag) { sendFrame(tag, nullptr, 0); }

static void sendByte(uint8_t tag, uint8_t value) { sendFrame(tag, &value, 1); }

static void rangingHandler(UWBRangingData &rangingData) {
    if (rangingData.measureType() != (uint8_t)uwb::MeasurementType::TWO_WAY) {
        return;
    }
    RangingMeasures measures = rangingData.twoWayRangingMeasure();
    for (int j = 0; j < rangingData.available(); j++) {
        if (measures[j].status == 0 && measures[j].distance != NO_DISTANCE) {
            lastDistance = measures[j].distance;
            distanceReady = true;
        }
    }
}

static void phoneConnected(BLEDevice device) {
    if (connected) {
        /* A second phone, which the library has already let in. */
        device.disconnect();
        return;
    }
    if (!uwbStarted) {
        UWB.begin(Serial, uwb::LogLevel::UWB_ERROR_LEVEL);
        uwbStarted = true;
    }
    phone = device;
    connected = true;
    phoneDone = false;
    sendTag(LAB_FROM_BLE_CONNECTED);
}

static void phoneDisconnected(BLEDevice device) {
    if (!connected || device.address() != phone.address()) {
        return;
    }
    connected = false;
    distanceReady = false;
    sendTag(LAB_FROM_BLE_DISCONNECTED);
}

static void sessionStopped(BLEDevice device) {
    if (connected && device.address() == phone.address()) {
        rangingEnded = true;
    }
}

static void challengeSubscribed(BLEDevice device, BLECharacteristic characteristic) {
    (void)characteristic;
    if (connected && device.address() == phone.address()) {
        sendTag(LAB_FROM_BLE_SUBSCRIBED);
    }
}

/* The library also reports this while it forgets a phone that has left.
 * Hanging up in here would then block for its whole timeout of 5 s. */
static void challengeUnsubscribed(BLEDevice device, BLECharacteristic characteristic) {
    (void)characteristic;
    if (connected && device.address() == phone.address()) {
        phoneDone = true;
    }
}

/* Android tells its app at once that the connection is closed, but may keep it open for
 * seconds, and no other phone gets in meanwhile. So the phone says when it is done. */
static void hangUpWhenDone() {
    if (connected && phoneDone) {
        phoneDone = false;
        phone.disconnect();
    }
}

static void responseWritten(BLEDevice device, BLECharacteristic characteristic) {
    if (connected && device.address() == phone.address()) {
        sendFrame(LAB_FROM_BLE_RESPONSE, characteristic.value(), characteristic.valueLength());
    }
}

static void signalWritten(BLEDevice device, BLECharacteristic characteristic) {
    if (connected && device.address() == phone.address()) {
        sendFrame(LAB_FROM_SIGNAL_AT_PHONE, characteristic.value(), characteristic.valueLength());
    }
}

static void measureSignal() {
    if (!connected || (long)(millis() - signalAt) < 0) {
        return;
    }
    signalAt = millis() + SIGNAL_EVERY_MS;
    int dbm = phone.rssi();
    /* The library handles other events while it waits for the radio,
     * so the phone may have left since. */
    if (connected && dbm != NO_SIGNAL) {
        sendByte(LAB_FROM_SIGNAL_AT_READER, (uint8_t)(int8_t)dbm);
    }
}

static void handleFrame(const uint8_t *frame, size_t length) {
    const uint8_t *payload = frame + 1;
    size_t payloadLength = length - 1;
    switch (frame[0]) {
    case LAB_TO_HELLO:
        sendByte(LAB_FROM_HELLO, LAB_FRAMING_VERSION);
        break;
    case LAB_TO_BLE_ADVERTISE:
        if (payloadLength != 1) {
            sendByte(LAB_FROM_FAILED, LAB_FAILED_BAD_LENGTH);
            break;
        }
        advertising = payload[0] != 0;
        if (advertising && polling && !connected) {
            BLE.advertise();
        }
        if (advertising) {
            polling = true;
        }
        /* The loop switches it off. */
        quietAt = millis();
        break;
    case LAB_TO_BLE_CHALLENGE:
        if (payloadLength != LAB_CHALLENGE_LEN) {
            sendByte(LAB_FROM_FAILED, LAB_FAILED_BAD_LENGTH);
        } else if (!connected) {
            sendByte(LAB_FROM_FAILED, LAB_FAILED_NO_PHONE);
        } else {
            labChallenge.writeValue(payload, LAB_CHALLENGE_LEN);
        }
        break;
    case LAB_TO_BLE_VERDICT:
        if (payloadLength != 1) {
            sendByte(LAB_FROM_FAILED, LAB_FAILED_BAD_LENGTH);
        } else if (!connected) {
            sendByte(LAB_FROM_FAILED, LAB_FAILED_NO_PHONE);
        } else {
            labVerdict.writeValue(payload, 1);
        }
        break;
    case LAB_TO_BLE_DISCONNECT:
        if (connected) {
            phone.disconnect();
        }
        break;
    default:
        sendByte(LAB_FROM_FAILED, LAB_FAILED_UNKNOWN);
        break;
    }
}

static int digit(char character) {
    if (character >= '0' && character <= '9') {
        return character - '0';
    }
    if (character >= 'a' && character <= 'f') {
        return character - 'a' + 10;
    }
    if (character >= 'A' && character <= 'F') {
        return character - 'A' + 10;
    }
    return -1;
}

static void handleLine() {
    uint8_t frame[FRAME_MAX];
    size_t length = 0;
    if (lineLength < 3 || line[0] != LAB_LINE_MARK || (lineLength - 1) % 2 != 0) {
        return;
    }
    for (size_t at = 1; at < lineLength; at += 2) {
        int high = digit(line[at]);
        int low = digit(line[at + 1]);
        if (high < 0 || low < 0 || length == FRAME_MAX) {
            return;
        }
        frame[length++] = (uint8_t)((high << 4) | low);
    }
    handleFrame(frame, length);
}

static void readSerial() {
    while (Serial.available() > 0) {
        char character = (char)Serial.read();
        if (character == '\n') {
            if (!lineTooLong) {
                handleLine();
            }
            lineLength = 0;
            lineTooLong = false;
        } else if (character == '\r') {
            /* Some terminals end a line with both. */
        } else if (lineLength < LINE_MAX - 1) {
            line[lineLength++] = character;
        } else {
            lineTooLong = true;
        }
    }
}

void setup() {
    Serial.begin(115200);

    UWB.registerRangingCallback(rangingHandler);
    UWBNearbySessionManager.onConnect(phoneConnected);
    UWBNearbySessionManager.onDisconnect(phoneDisconnected);
    UWBNearbySessionManager.onSessionStop(sessionStopped);

    /* Starts Bluetooth too, so the lab's service can only be added after it. */
    UWBNearbySessionManager.begin("Lab reader");

    labService.addCharacteristic(labChallenge);
    labService.addCharacteristic(labResponse);
    labService.addCharacteristic(labVerdict);
    labService.addCharacteristic(labSignal);
    BLE.addService(labService);
    labChallenge.setEventHandler(BLESubscribed, challengeSubscribed);
    labChallenge.setEventHandler(BLEUnsubscribed, challengeUnsubscribed);
    labResponse.setEventHandler(BLEWritten, responseWritten);
    labSignal.setEventHandler(BLEWritten, signalWritten);
    BLE.setAdvertisedService(labService);
}

void loop() {
    readSerial();

    if (polling) {
        UWBNearbySessionManager.poll();
    }
    hangUpWhenDone();
    if (polling && !advertising && (long)(millis() - quietAt) >= 0) {
        BLE.stopAdvertise();
        quietAt = millis() + QUIET_EVERY_MS;
    }

    if (distanceReady) {
        distanceReady = false;
        uint16_t centimetres = lastDistance;
        uint8_t payload[2] = {(uint8_t)(centimetres & 0xFF), (uint8_t)(centimetres >> 8)};
        if (connected) {
            sendFrame(LAB_FROM_RANGED, payload, sizeof(payload));
        }
    }
    if (rangingEnded) {
        rangingEnded = false;
        sendTag(LAB_FROM_RANGING_ENDED);
    }
    measureSignal();

    delay(5);
}
