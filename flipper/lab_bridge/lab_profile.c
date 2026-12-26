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

static const BleGattCharacteristicParams lab_chars[LabCharCount] = {
    [LabCharChallenge] = {.name = "Challenge",
                          .data_prop_type = FlipperGattCharacteristicDataFixed,
                          .data.fixed.length = LAB_CHALLENGE_LEN,
                          .uuid.Char_UUID_128 = LAB_CHALLENGE_UUID,
                          .uuid_type = LAB_UUID_TYPE_128,
                          .char_properties = LAB_CHAR_PROP_READ | LAB_CHAR_PROP_NOTIFY,
                          .security_permissions = LAB_ATTR_PERMISSION_NONE,
                          /* The stack reports the phone switching notifications on, which is a
                           * write to the descriptor that follows the value. */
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

/* A characteristic's value sits one handle after its declaration, and the descriptor a phone
 * writes to switch notifications on sits one after that. */
#define VALUE_OF(instance) ((instance).handle + 1)
#define DESCRIPTOR_OF(instance) ((instance).handle + 2)

static BleEventAckStatus lab_profile_on_event(void *event, void *context) {
    LabProfile *lab = context;
    LabHciEvent *packet = (LabHciEvent *)(((LabHciPacket *)event)->data);
    if (packet->code != LAB_HCI_VENDOR_EVENT)
        return BleEventNotAck;

    LabVendorEvent *vendor = (LabVendorEvent *)packet->data;
    if (vendor->code != LAB_GATT_ATTRIBUTE_MODIFIED)
        return BleEventNotAck;

    LabAttributeModified *modified = (LabAttributeModified *)vendor->data;
    if (modified->attribute == DESCRIPTOR_OF(lab->chars[LabCharChallenge])) {
        /* Two bytes; the low bit of the first says notifications are on. */
        bool on = modified->length > 0 && (modified->data[0] & 0x01);
        if (on && lab->callback) {
            lab->callback(LabProfileEventSubscribed, NULL, 0, lab->context);
        }
        return BleEventAckFlowEnable;
    }
    if (modified->attribute == VALUE_OF(lab->chars[LabCharResponse])) {
        if (lab->callback) {
            lab->callback(LabProfileEventResponse, modified->data, modified->length, lab->context);
        }
        return BleEventAckFlowEnable;
    }
    return BleEventNotAck;
}

static FuriHalBleProfileBase *lab_profile_start(FuriHalBleProfileParams params) {
    UNUSED(params);

    LabProfile *lab = malloc(sizeof(LabProfile));
    lab->base.config = lab_profile;
    lab->handler = ble_event_dispatcher_register_svc_handler(lab_profile_on_event, lab);

    /* One attribute for the service, two for each characteristic's declaration and value, and
     * one for the descriptor of each of the two that notify. */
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
    strlcpy(config->adv_name, furi_hal_version_get_ble_local_device_name_ptr(),
            FURI_HAL_VERSION_DEVICE_NAME_LENGTH);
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

bool lab_profile_send_challenge(FuriHalBleProfileBase *profile, const uint8_t *challenge) {
    furi_check(profile && profile->config == lab_profile);

    LabProfile *lab = (LabProfile *)profile;
    return ble_gatt_characteristic_update(lab->service, &lab->chars[LabCharChallenge], challenge);
}

bool lab_profile_send_verdict(FuriHalBleProfileBase *profile, uint8_t verdict) {
    furi_check(profile && profile->config == lab_profile);

    LabProfile *lab = (LabProfile *)profile;
    return ble_gatt_characteristic_update(lab->service, &lab->chars[LabCharVerdict], &verdict);
}
