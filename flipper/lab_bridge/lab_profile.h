/* The lab's Bluetooth profile: one service a phone scans for, connects to, and exchanges a
 * challenge, a response and a verdict through. No pairing: the protocol carries its own proof.
 */
#pragma once

#include <furi_ble/profile_interface.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef enum {
    /* The phone asked to be notified of challenges: it is ready for one. */
    LabProfileEventSubscribed,
    /* The phone wrote a response. */
    LabProfileEventResponse,
} LabProfileEventType;

typedef void (*LabProfileCallback)(LabProfileEventType type, const uint8_t *data, size_t size,
                                   void *context);

/* Pass to bt_profile_start(). */
extern const FuriHalBleProfileTemplate *const lab_profile;

void lab_profile_set_callback(FuriHalBleProfileBase *profile, LabProfileCallback callback,
                              void *context);

/* Notify the connected phone of a challenge of LAB_CHALLENGE_LEN bytes. */
bool lab_profile_send_challenge(FuriHalBleProfileBase *profile, const uint8_t *challenge);

/* Notify the connected phone of a verdict byte. */
bool lab_profile_send_verdict(FuriHalBleProfileBase *profile, uint8_t verdict);
