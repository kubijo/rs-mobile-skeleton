/* What this app needs of the radio stack's own definitions.
 *
 * The firmware's SDK ships the headers for adding a service and for hearing the stack's events,
 * but not the stack's header that names the event layouts and the flag values those take. The
 * firmware's own services include it; an app built outside the firmware tree cannot. These are
 * the few it needs, under names of their own so that they clash with nothing should the SDK
 * start shipping the originals.
 */
#pragma once

#include <stdint.h>

/* Characteristic properties, as the Bluetooth specification numbers them. */
#define LAB_CHAR_PROP_READ 0x02
#define LAB_CHAR_PROP_WRITE_WITHOUT_RESP 0x04
#define LAB_CHAR_PROP_WRITE 0x08
#define LAB_CHAR_PROP_NOTIFY 0x10

/* No encryption or authentication needed to read or write. */
#define LAB_ATTR_PERMISSION_NONE 0x00

/* Whether the stack tells the app when a phone writes the attribute. */
#define LAB_GATT_DONT_NOTIFY_EVENTS 0x00
#define LAB_GATT_NOTIFY_ATTRIBUTE_WRITE 0x01

#define LAB_CHAR_VALUE_LEN_CONSTANT 0x00
#define LAB_CHAR_VALUE_LEN_VARIABLE 0x01

#define LAB_UUID_TYPE_128 0x02
#define LAB_PRIMARY_SERVICE 0x01

/* The event code under which the stack reports everything of its own, and the one inside it for
 * "a phone wrote an attribute". */
#define LAB_HCI_VENDOR_EVENT 0xFF
#define LAB_GATT_ATTRIBUTE_MODIFIED 0x0C01

/* An event as the stack hands it over: a transport byte, then the event. */
typedef struct __attribute__((packed)) {
    uint8_t type;
    uint8_t data[1];
} LabHciPacket;

typedef struct __attribute__((packed)) {
    uint8_t code;
    uint8_t length;
    uint8_t data[1];
} LabHciEvent;

typedef struct __attribute__((packed)) {
    uint16_t code;
    uint8_t data[1];
} LabVendorEvent;

typedef struct __attribute__((packed)) {
    uint16_t connection;
    uint16_t attribute;
    uint16_t offset;
    uint16_t length;
    uint8_t data[1];
} LabAttributeModified;
