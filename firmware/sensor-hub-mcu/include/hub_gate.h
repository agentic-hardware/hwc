/*
 * Copyright (c) 2026 openphone contributors
 * SPDX-License-Identifier: Apache-2.0
 *
 * Fail-closed gating for the hardware-switched isolated sensor bus
 * (kill switch -> load switch -> I_off I2C isolator).
 */

#ifndef HUB_GATE_H_
#define HUB_GATE_H_

#include <stdbool.h>
#include <stddef.h>

typedef struct hub_gate_inputs {
    bool kill_sw_on;   /* Physical switch is in the ON position. */
    bool mcu_enable;   /* Firmware requests sensor power. */
    bool port_powered; /* Isolated rail is sensed as up. */
} hub_gate_inputs_t;

typedef struct hub_gate_outputs {
    bool port_power_on; /* Load switch conducts. */
    bool i2c_iso_on;    /* Isolator connects the sensor bus; false = open. */
} hub_gate_outputs_t;

/* The all-zero result (port off, isolator open) is the default for any bad input. */
static inline hub_gate_outputs_t hub_gate_eval(const hub_gate_inputs_t *in) {
    hub_gate_outputs_t out = { .port_power_on = false, .i2c_iso_on = false };
    if (in == NULL) {
        return out;
    }
    out.port_power_on = in->kill_sw_on && in->mcu_enable;
    out.i2c_iso_on = out.port_power_on && in->port_powered;
    return out;
}

#endif /* HUB_GATE_H_ */
