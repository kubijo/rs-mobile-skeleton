/* A copy of what `crates/lab-protocol` defines,
 * where a test fails when the two disagree.
 *
 * The radio stack wants an identifier's bytes in reverse order.
 */
#pragma once

/* 7b1e0001-5c3a-4f0e-9d2b-6a8c4e1f0a01 */
#define LAB_SERVICE_UUID                                                                           \
    {0x01, 0x0a, 0x1f, 0x4e, 0x8c, 0x6a, 0x2b, 0x9d, 0x0e, 0x4f, 0x3a, 0x5c, 0x01, 0x00, 0x1e, 0x7b}
/* 7b1e0002-5c3a-4f0e-9d2b-6a8c4e1f0a01 */
#define LAB_CHALLENGE_UUID                                                                         \
    {0x01, 0x0a, 0x1f, 0x4e, 0x8c, 0x6a, 0x2b, 0x9d, 0x0e, 0x4f, 0x3a, 0x5c, 0x02, 0x00, 0x1e, 0x7b}
/* 7b1e0003-5c3a-4f0e-9d2b-6a8c4e1f0a01 */
#define LAB_RESPONSE_UUID                                                                          \
    {0x01, 0x0a, 0x1f, 0x4e, 0x8c, 0x6a, 0x2b, 0x9d, 0x0e, 0x4f, 0x3a, 0x5c, 0x03, 0x00, 0x1e, 0x7b}
/* 7b1e0004-5c3a-4f0e-9d2b-6a8c4e1f0a01 */
#define LAB_VERDICT_UUID                                                                           \
    {0x01, 0x0a, 0x1f, 0x4e, 0x8c, 0x6a, 0x2b, 0x9d, 0x0e, 0x4f, 0x3a, 0x5c, 0x04, 0x00, 0x1e, 0x7b}

/* The company a reader's tag is advertised under, in its scan response:
 * the one the Bluetooth SIG keeps for testing. */
#define LAB_COMPANY 0xFFFF

#define LAB_CHALLENGE_LEN 16
#define LAB_RESPONSE_LEN 24

/* A frame is one tag byte, then the payload. */
#define LAB_FRAMING_VERSION 1

#define LAB_TO_HELLO 0x01
#define LAB_TO_BLE_ADVERTISE 0x10
#define LAB_TO_BLE_CHALLENGE 0x11
#define LAB_TO_BLE_VERDICT 0x12
#define LAB_TO_BLE_DISCONNECT 0x13
#define LAB_TO_NFC_POLL 0x20
#define LAB_TO_NFC_EXCHANGE 0x21

#define LAB_FROM_HELLO 0x01
#define LAB_FROM_BLE_CONNECTED 0x90
#define LAB_FROM_BLE_SUBSCRIBED 0x91
#define LAB_FROM_BLE_RESPONSE 0x92
#define LAB_FROM_BLE_DISCONNECTED 0x93
#define LAB_FROM_NFC_CARD_FOUND 0xA0
#define LAB_FROM_NFC_ANSWER 0xA1
#define LAB_FROM_NFC_CARD_LOST 0xA2
#define LAB_FROM_TOUCHED 0xB0
#define LAB_FROM_FAILED 0xEE
