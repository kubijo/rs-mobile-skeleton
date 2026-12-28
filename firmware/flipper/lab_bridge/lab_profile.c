#include "lab_profile.h"
#include "lab_ids.h"
#include "lab_stack.h"

#include <furi.h>
#include <furi_ble/event_dispatcher.h>
#include <furi_ble/gatt.h>
#include <furi_hal_version.h>
#include <gap.h>

typedef enum {
    LabCharChallenge = 0,
    LabCharResponse,
    LabCharVerdict,
    LabCharCount,
} LabChar;

static const Service_UUID_t lab_service_uuid = {.Service_UUID_128 = LAB_SERVICE_UUID};

/* The Flipper's own name does not fit beside a 16-byte identifier.
 * The radio refuses what does not fit, and the firmware only logs that. */
static const char lab_name[] = LAB_AD_COMPLETE_NAME "Lab";

/* A length byte, a type byte, then the value. The radio's stack adds
 * the flags and its transmit power itself, as `aci_gap_set_discoverable` says. */
#define AD_FIELD(value_size) (2 + (value_size))
_Static_assert(AD_FIELD(1) + AD_FIELD(1) + AD_FIELD(16) + AD_FIELD(sizeof(lab_name) - 2) <=
                   LAB_ADVERTISEMENT_MAX,
               "The flags, the power, the service and the name must fit in one advertisement");

/* The tag goes in the scan response, after the company: its identifier
 * least significant byte first, then the tag most significant byte first. */
#define TAG_DATA_SIZE 4

/* The device's unique identifier, folded as `ReaderTag::folded`
 * folds one: two bytes at a time, the first as the high one.
 * Unlike the address, it is the same whatever the app advertises from. */
static uint16_t lab_tag(void) {
    const uint8_t *uid = furi_hal_version_uid();
    size_t size = furi_hal_version_uid_size();
    uint16_t bits = 0;
    for (size_t i = 0; i < size; i += 2) {
        uint8_t low = i + 1 < size ? uid[i + 1] : 0;
        bits ^= (uint16_t)((uid[i] << 8) | low);
    }
    return bits;
}

static const BleGattCharacteristicParams lab_chars[LabCharCount] = {
    [LabCharChallenge] = {.name = "Challenge",
                          .data_prop_type = FlipperGattCharacteristicDataFixed,
                          .data.fixed.length = LAB_CHALLENGE_LEN,
                          .uuid.Char_UUID_128 = LAB_CHALLENGE_UUID,
                          .uuid_type = LAB_UUID_TYPE_128,
                          .char_properties = LAB_CHAR_PROP_READ | LAB_CHAR_PROP_NOTIFY,
                          .security_permissions = LAB_ATTR_PERMISSION_NONE,
                          /* To hear of the phone switching notifications on,
                           * which is a write to the descriptor. */
                          .gatt_evt_mask = LAB_GATT_NOTIFY_ATTRIBUTE_WRITE,
                          .is_variable = LAB_CHAR_VALUE_LEN_CONSTANT},
    [LabCharResponse] = {.name = "Response",
                         .data_prop_type = FlipperGattCharacteristicDataFixed,
                         .data.fixed.length = LAB_RESPONSE_LEN,
                         .uuid.Char_UUID_128 = LAB_RESPONSE_UUID,
                         .uuid_type = LAB_UUID_TYPE_128,
                         .char_properties = LAB_CHAR_PROP_WRITE | LAB_CHAR_PROP_WRITE_WITHOUT_RESP,
                         .security_permissions = LAB_ATTR_PERMISSION_NONE,
                         .gatt_evt_mask = LAB_GATT_NOTIFY_ATTRIBUTE_WRITE,
                         .is_variable = LAB_CHAR_VALUE_LEN_VARIABLE},
    [LabCharVerdict] = {.name = "Verdict",
                        .data_prop_type = FlipperGattCharacteristicDataFixed,
                        .data.fixed.length = 1,
                        .uuid.Char_UUID_128 = LAB_VERDICT_UUID,
                        .uuid_type = LAB_UUID_TYPE_128,
                        .char_properties = LAB_CHAR_PROP_READ | LAB_CHAR_PROP_NOTIFY,
                        .security_permissions = LAB_ATTR_PERMISSION_NONE,
                        .gatt_evt_mask = LAB_GATT_DONT_NOTIFY_EVENTS,
                        .is_variable = LAB_CHAR_VALUE_LEN_CONSTANT},
};

typedef struct {
    FuriHalBleProfileBase base;

    uint16_t service;
    BleGattCharacteristicInstance chars[LabCharCount];
    GapSvcEventHandler *handler;
    LabProfileCallback callback;
    void *context;
} LabProfile;
_Static_assert(offsetof(LabProfile, base) == 0, "Wrong layout");

/* A characteristic takes consecutive handles: its declaration, its value,
 * and the descriptor a phone writes to switch notifications on. */
#define VALUE_OF(instance) ((instance).handle + 1)
#define DESCRIPTOR_OF(instance) ((instance).handle + 2)

static void lab_profile_tell(LabProfile *lab, LabProfileEventType type, const uint8_t *data,
                             size_t size) {
    if (lab->callback)
        lab->callback(type, data, size, lab->context);
}

/* Connections are left unacknowledged, because the firmware acts on them too. */
static BleEventAckStatus lab_profile_on_event(void *event, void *context) {
    LabProfile *lab = context;
    LabHciEvent *packet = (LabHciEvent *)(((LabHciPacket *)event)->data);
    if (packet->code == LAB_HCI_LOW_ENERGY) {
        LabLowEnergyConnected *made = (LabLowEnergyConnected *)packet->data;
        if (made->kind == LAB_HCI_LOW_ENERGY_CONNECTED && made->status == LAB_HCI_SUCCESS)
            lab_profile_tell(lab, LabProfileEventConnected, NULL, 0);
        return BleEventNotAck;
    }
    if (packet->code == LAB_HCI_DISCONNECTED) {
        LabDisconnected *ended = (LabDisconnected *)packet->data;
        if (ended->status == LAB_HCI_SUCCESS)
            lab_profile_tell(lab, LabProfileEventDisconnected, NULL, 0);
        return BleEventNotAck;
    }
    if (packet->code != LAB_HCI_VENDOR_EVENT)
        return BleEventNotAck;

    LabVendorEvent *vendor = (LabVendorEvent *)packet->data;
    if (vendor->code != LAB_GATT_ATTRIBUTE_MODIFIED)
        return BleEventNotAck;

    LabAttributeModified *modified = (LabAttributeModified *)vendor->data;
    if (modified->attribute == DESCRIPTOR_OF(lab->chars[LabCharChallenge])) {
        /* The low bit says notifications are on. */
        bool on = modified->length > 0 && (modified->data[0] & 0x01);
        lab_profile_tell(lab, on ? LabProfileEventSubscribed : LabProfileEventUnsubscribed, NULL,
                         0);
        return BleEventAckFlowEnable;
    }
    if (modified->attribute == VALUE_OF(lab->chars[LabCharResponse])) {
        lab_profile_tell(lab, LabProfileEventResponse, modified->data, modified->length);
        return BleEventAckFlowEnable;
    }
    return BleEventNotAck;
}

static FuriHalBleProfileBase *lab_profile_start(FuriHalBleProfileParams params) {
    UNUSED(params);

    LabProfile *lab = malloc(sizeof(LabProfile));
    lab->base.config = lab_profile;
    lab->handler = ble_event_dispatcher_register_svc_handler(lab_profile_on_event, lab);

    /* Nine attributes: the service, two for each characteristic,
     * and a descriptor for each of the two that notify. */
    furi_check(ble_gatt_service_add(LAB_UUID_TYPE_128, &lab_service_uuid, LAB_PRIMARY_SERVICE, 9,
                                    &lab->service));
    for (size_t i = 0; i < LabCharCount; i++) {
        ble_gatt_characteristic_init(lab->service, &lab_chars[i], &lab->chars[i]);
    }
    return &lab->base;
}

static void lab_profile_stop(FuriHalBleProfileBase *profile) {
    furi_check(profile);
    furi_check(profile->config == lab_profile);

    LabProfile *lab = (LabProfile *)profile;
    ble_event_dispatcher_unregister_svc_handler(lab->handler);
    for (size_t i = 0; i < LabCharCount; i++) {
        ble_gatt_characteristic_delete(lab->service, &lab->chars[i]);
    }
    ble_gatt_service_delete(lab->service);
}

static void lab_profile_get_config(GapConfig *config, FuriHalBleProfileParams params) {
    UNUSED(params);
    furi_check(config);

    static const uint8_t service[] = LAB_SERVICE_UUID;
    memset(config, 0, sizeof(GapConfig));
    config->adv_service.UUID_Type = LAB_UUID_TYPE_128;
    memcpy(config->adv_service.Service_UUID_128, service, sizeof(service));
    config->bonding_mode = false;
    config->pairing_method = GapPairingNone;
    /* 7.5 ms to 45 ms, as the device's own profiles ask for. */
    config->conn_param.conn_int_min = 0x06;
    config->conn_param.conn_int_max = 0x24;
    memcpy(config->mac_address, furi_hal_version_get_ble_mac(), sizeof(config->mac_address));
    /* An address of its own, as the firmware's HID profile takes one,
     * and two on rather than one so that it is not the HID profile's either.
     * On the device's own address a phone takes the lab for the Flipper it knows:
     * it reuses what it remembers of that one's services, and once the app has quit,
     * connecting finds the Flipper's own profile, which asks to pair. */
    config->mac_address[2] += 2;
    strlcpy(config->adv_name, lab_name, sizeof(config->adv_name));

    _Static_assert(TAG_DATA_SIZE <= sizeof(config->mfg_data), "The tag must fit");
    uint16_t tag = lab_tag();
    const uint8_t data[TAG_DATA_SIZE] = {LAB_COMPANY & 0xFF, LAB_COMPANY >> 8, tag >> 8,
                                         tag & 0xFF};
    memcpy(config->mfg_data, data, sizeof(data));
    config->mfg_data_len = sizeof(data);
}

static const FuriHalBleProfileTemplate lab_profile_template = {
    .start = lab_profile_start,
    .stop = lab_profile_stop,
    .get_gap_config = lab_profile_get_config,
};

const FuriHalBleProfileTemplate *const lab_profile = &lab_profile_template;

void lab_profile_set_callback(FuriHalBleProfileBase *profile, LabProfileCallback callback,
                              void *context) {
    furi_check(profile && profile->config == lab_profile);

    LabProfile *lab = (LabProfile *)profile;
    lab->callback = callback;
    lab->context = context;
}

static bool lab_profile_send(FuriHalBleProfileBase *profile, LabChar index, const uint8_t *value) {
    furi_check(profile && profile->config == lab_profile);

    LabProfile *lab = (LabProfile *)profile;
    /* True means failure here: the firmware's furi_ble/gatt.c
     * returns `result != BLE_STATUS_SUCCESS`. */
    bool failed = ble_gatt_characteristic_update(lab->service, &lab->chars[index], value);
    return !failed;
}

bool lab_profile_send_challenge(FuriHalBleProfileBase *profile, const uint8_t *challenge) {
    return lab_profile_send(profile, LabCharChallenge, challenge);
}

bool lab_profile_send_verdict(FuriHalBleProfileBase *profile, uint8_t verdict) {
    return lab_profile_send(profile, LabCharVerdict, &verdict);
}
