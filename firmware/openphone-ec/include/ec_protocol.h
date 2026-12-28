/*
 * Copyright (c) 2026 openphone contributors
 * SPDX-License-Identifier: Apache-2.0
 *
 * AP_EC_I2C (1.8 V, I2C3 STOP2 target 0x38) strict 8-opcode allowlist.
 * Zero kill-switch or safety override opcodes permitted.
 */

#ifndef OPENPHONE_EC_PROTOCOL_H_
#define OPENPHONE_EC_PROTOCOL_H_

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define EC_OP_GET_SWITCH_STATE              0x01U
#define EC_OP_GET_RAIL_TELEMETRY            0x02U
#define EC_OP_GET_BATTERY_PD                0x03U
#define EC_OP_GET_BOOT_STATUS               0x04U
#define EC_OP_ACK_BOOT_OK                   0x05U
#define EC_OP_GET_WAKE_REASON               0x06U
#define EC_OP_SET_RTC_ALARM                 0x07U
#define EC_OP_SET_CHARGE_LIMIT_CONSERVATIVE 0x08U

#define EC_STATUS_OK                        0x00U
#define EC_ERR_BAD_LEN                      0xFAU
#define EC_ERR_INVALID_ARG                  0xFBU
#define EC_ERR_BAD_STATE                    0xFCU
#define EC_ERR_UNSUPPORTED                  0xFEU

struct ec_safety_state;

uint8_t ec_protocol_handle_cmd(struct ec_safety_state *st,
                               uint8_t opcode,
                               const uint8_t *req,
                               size_t req_len,
                               uint8_t *resp,
                               size_t resp_cap,
                               size_t *resp_len_out);

#endif /* OPENPHONE_EC_PROTOCOL_H_ */
