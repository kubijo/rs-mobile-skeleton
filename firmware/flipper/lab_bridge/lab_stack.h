/* What this app needs of the radio stack's own definitions.
 *
 * The SDK leaves out the stack's header with its event layouts
 * and flag values, which only the firmware's own services include.
 *
 * The names differ from the originals,
 * so that nothing clashes should the SDK start shipping them.
 */
#pragma once

#include <stdint.h>

/* As the Bluetooth specification numbers them. */
#define LAB_CHAR_PROP_READ 0x02
#define LAB_CHAR_PROP_WRITE_WITHOUT_RESP 0x04
#define LAB_CHAR_PROP_WRITE 0x08
#define LAB_CHAR_PROP_NOTIFY 0x10
#define LAB_AD_COMPLETE_NAME "\x09"
#define LAB_ADVERTISEMENT_MAX 31

#define LAB_ATTR_PERMISSION_NONE 0x00

/* Whether the stack tells the app when a phone writes the attribute. */
#define LAB_GATT_DONT_NOTIFY_EVENTS 0x00
#define LAB_GATT_NOTIFY_ATTRIBUTE_WRITE 0x01

#define LAB_CHAR_VALUE_LEN_CONSTANT 0x00
#define LAB_CHAR_VALUE_LEN_VARIABLE 0x01

#define LAB_UUID_TYPE_128 0x02
#define LAB_PRIMARY_SERVICE 0x01

/* Also numbered by the Bluetooth specification.
 * A new connection is one kind of Low Energy event, told by its first byte. */
#define LAB_HCI_DISCONNECTED 0x05
#define LAB_HCI_LOW_ENERGY 0x3E
#define LAB_HCI_LOW_ENERGY_CONNECTED 0x01
#define LAB_HCI_SUCCESS 0x00

/* The stack reports everything of its own under the first code;
 * the second, inside it, means that a phone wrote an attribute. */
#define LAB_HCI_VENDOR_EVENT 0xFF
#define LAB_GATT_ATTRIBUTE_MODIFIED 0x0C01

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
    uint8_t status;
} LabDisconnected;

typedef struct __attribute__((packed)) {
    uint8_t kind;
    uint8_t status;
} LabLowEnergyConnected;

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
