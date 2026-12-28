/* The lab's Bluetooth profile.
 *
 * No pairing: the protocol carries its own proof.
 */
#pragma once

#include <furi_ble/profile_interface.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef enum {
    /* These two come from the radio's own events. The firmware's `BtStatusConnected`
     * waits for pairing to complete (`gap.c` in unlshd-098), which never happens here. */
    LabProfileEventConnected,
    LabProfileEventDisconnected,
    /* The phone asked to be notified of challenges, so it is ready for one. */
    LabProfileEventSubscribed,
    /* It wants no more of them, so it is done with this reader. */
    LabProfileEventUnsubscribed,
    LabProfileEventResponse,
} LabProfileEventType;

typedef void (*LabProfileCallback)(LabProfileEventType type, const uint8_t *data, size_t size,
                                   void *context);

/* Pass to bt_profile_start(). */
extern const FuriHalBleProfileTemplate *const lab_profile;

void lab_profile_set_callback(FuriHalBleProfileBase *profile, LabProfileCallback callback,
                              void *context);

/* The challenge is LAB_CHALLENGE_LEN bytes long. */
bool lab_profile_send_challenge(FuriHalBleProfileBase *profile, const uint8_t *challenge);

bool lab_profile_send_verdict(FuriHalBleProfileBase *profile, uint8_t verdict);
