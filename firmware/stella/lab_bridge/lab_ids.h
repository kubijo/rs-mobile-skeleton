/* A copy of what `crates/lab-protocol` defines,
 * where a test fails when the two disagree.
 */
#pragma once

#define LAB_SERVICE_UUID "7b1e0001-5c3a-4f0e-9d2b-6a8c4e1f0a01"
#define LAB_CHALLENGE_UUID "7b1e0002-5c3a-4f0e-9d2b-6a8c4e1f0a01"
#define LAB_RESPONSE_UUID "7b1e0003-5c3a-4f0e-9d2b-6a8c4e1f0a01"
#define LAB_VERDICT_UUID "7b1e0004-5c3a-4f0e-9d2b-6a8c4e1f0a01"
#define LAB_SIGNAL_UUID "7b1e0005-5c3a-4f0e-9d2b-6a8c4e1f0a01"

#define LAB_CHALLENGE_LEN 16
#define LAB_RESPONSE_LEN 24

/* A frame is one tag byte, then the payload.
 * On the serial port it is a line: the mark, then the frame in hexadecimal. */
#define LAB_FRAMING_VERSION 1
#define LAB_LINE_MARK '@'

#define LAB_TO_HELLO 0x01
#define LAB_TO_BLE_ADVERTISE 0x10
#define LAB_TO_BLE_CHALLENGE 0x11
#define LAB_TO_BLE_VERDICT 0x12
#define LAB_TO_BLE_DISCONNECT 0x13

#define LAB_FROM_HELLO 0x01
#define LAB_FROM_BLE_CONNECTED 0x90
#define LAB_FROM_BLE_SUBSCRIBED 0x91
#define LAB_FROM_BLE_RESPONSE 0x92
#define LAB_FROM_BLE_DISCONNECTED 0x93
#define LAB_FROM_RANGED 0x94
#define LAB_FROM_RANGING_ENDED 0x95
#define LAB_FROM_SIGNAL_AT_READER 0x96
#define LAB_FROM_SIGNAL_AT_PHONE 0x97
#define LAB_FROM_FAILED 0xEE

/* What follows LAB_FROM_FAILED. */
#define LAB_FAILED_UNKNOWN 1
#define LAB_FAILED_NO_PHONE 2
#define LAB_FAILED_BAD_LENGTH 3
