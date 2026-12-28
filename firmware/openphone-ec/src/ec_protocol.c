/*
 * Copyright (c) 2026 openphone contributors
 * SPDX-License-Identifier: Apache-2.0
 *
 * AP_EC_I2C (0x38 on I2C3 STOP2) strict 8-opcode host-command handler.
 * Unknown opcodes (e.g. 0xFE) fail cleanly with ZERO state mutation.
 */

#include "ec_protocol.h"

#include <string.h>

#include "ec_board_pins.h"
#include "ec_boot.h"
#include "ec_safety.h"

static void put_le16(uint8_t *dst, uint16_t v) {
    dst[0] = (uint8_t)(v & 0xFFU);
    dst[1] = (uint8_t)((v >> 8U) & 0xFFU);
}

static void put_le32(uint8_t *dst, uint32_t v) {
    dst[0] = (uint8_t)(v & 0xFFU);
    dst[1] = (uint8_t)((v >> 8U) & 0xFFU);
    dst[2] = (uint8_t)((v >> 16U) & 0xFFU);
    dst[3] = (uint8_t)((v >> 24U) & 0xFFU);
}

static uint16_t get_le16(const uint8_t *src) {
    return (uint16_t)src[0] | ((uint16_t)src[1] << 8U);
}

static uint32_t get_le32(const uint8_t *src) {
    return (uint32_t)src[0] | ((uint32_t)src[1] << 8U) |
           ((uint32_t)src[2] << 16U) | ((uint32_t)src[3] << 24U);
}

uint8_t ec_protocol_handle_cmd(ec_safety_state_t *st,
                               uint8_t opcode,
                               const uint8_t *req,
                               size_t req_len,
                               uint8_t *resp,
                               size_t resp_cap,
                               size_t *resp_len_out) {
    if (st == NULL || resp == NULL || resp_len_out == NULL) {
        return EC_ERR_INVALID_ARG;
    }
    *resp_len_out = 0U;

    switch (opcode) {
    case EC_OP_GET_SWITCH_STATE:
        if (resp_cap < 4U) { return EC_ERR_BAD_LEN; }
        resp[0] = st->kill_sw_mask;
        resp[1] = st->tamper_latched ? 1U : 0U;
        resp[2] = st->dpr_reduced_power ? 1U : 0U;
        resp[3] = st->usb_data_enabled ? 1U : 0U;
        *resp_len_out = 4U;
        return EC_STATUS_OK;

    case EC_OP_GET_RAIL_TELEMETRY:
        if (resp_cap < 4U) { return EC_ERR_BAD_LEN; }
        put_le32(resp, st->chg_faults);
        *resp_len_out = 4U;
        return EC_STATUS_OK;

    case EC_OP_GET_BATTERY_PD:
        if (resp_cap < 4U) { return EC_ERR_BAD_LEN; }
        put_le16(&resp[0], st->charge_cap_mv);
        put_le16(&resp[2], st->charge_cap_ma);
        *resp_len_out = 4U;
        return EC_STATUS_OK;

    case EC_OP_GET_BOOT_STATUS:
        if (resp_cap < 8U) { return EC_ERR_BAD_LEN; }
        put_le32(&resp[0], st->boot_slot_active);
        resp[4] = st->ap_npor_released ? 1U : 0U;
        resp[5] = st->ap_pb9_clocked ? 1U : 0U;
        resp[6] = st->chg_regs_verified ? 1U : 0U;
        resp[7] = st->chg_ce_n ? 1U : 0U;
        *resp_len_out = 8U;
        return EC_STATUS_OK;

    case EC_OP_ACK_BOOT_OK:
        if (!st->ap_npor_released || st->opem == NULL) {
            return EC_ERR_BAD_STATE;
        }
        /* Idempotent: bump OPEM sequence only on the first 0 -> 1 transition. */
        if (st->opem->boot_ok == 0U) {
            if (st->opem->sequence == UINT32_MAX) {
                return EC_ERR_BAD_STATE;
            }
            st->opem->sequence++;
            st->opem->boot_ok = 1U;
            st->opem->last_good_slot = st->opem->active_slot;
        }
        st->boot_ok = true;
        st->boot_ack_count++;
        if (resp_cap >= 4U) {
            put_le32(resp, st->boot_ack_count);
            *resp_len_out = 4U;
        }
        return EC_STATUS_OK;

    case EC_OP_GET_WAKE_REASON:
        if (resp_cap < 2U) { return EC_ERR_BAD_LEN; }
        put_le16(resp, st->wake_mask);
        *resp_len_out = 2U;
        return EC_STATUS_OK;

    case EC_OP_SET_RTC_ALARM: {
        if (req == NULL || req_len != 4U) { return EC_ERR_BAD_LEN; }
        uint32_t alarm_s = get_le32(req);
        if (alarm_s > 31536000U) { return EC_ERR_INVALID_ARG; }
        st->rtc_alarm_s = alarm_s;
        return EC_STATUS_OK;
    }

    case EC_OP_SET_CHARGE_LIMIT_CONSERVATIVE: {
        if (req == NULL || req_len != 4U) { return EC_ERR_BAD_LEN; }
        uint16_t mv = get_le16(&req[0]);
        uint16_t ma = get_le16(&req[2]);
        /* AP may only request limits AT OR BELOW hardware-locked 4.160 V ceiling. */
        if (mv < 3840U || mv > EC_CHARGER_VREG_MV || ma < 64U || ma > 2048U) {
            return EC_ERR_INVALID_ARG;
        }
        if (ec_charger_apply_conservative_limit(st, mv, ma) != EC_RC_OK) {
            return EC_ERR_BAD_STATE;
        }
        return EC_STATUS_OK;
    }

    default:
        /* Reject unknown opcodes with zero state mutation. */
        return EC_ERR_UNSUPPORTED;
    }
}
