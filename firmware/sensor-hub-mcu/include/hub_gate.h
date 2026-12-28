/*
 * Copyright (c) 2026 openphone contributors
 * SPDX-License-Identifier: Apache-2.0
 *
 * Model of the hardware gate on the isolated sensor port.
 *
 *   SENS_PORT_EN = SW1 (kill switch) AND HUB_SENSOR_PWR_EN (MCU), formed by AND gate U13.
 *   SENS_PORT_EN drives two parts at once: load switch U10.ON and I2C isolator U11.EN.
 *
 * No hardware net delays U11.EN until the sensor rail is up. U11 (TCA9803) does that itself:
 * its B side is supplied from VDD_3V3_SENS (VCCB), and its I_off circuit holds both bus sides
 * at high impedance until VCCB is valid. So the bus connects only when SENS_PORT_EN is high
 * and VCCB is up, and it opens again when either one is lost.
 */

#ifndef HUB_GATE_H_
#define HUB_GATE_H_

#include <stdbool.h>
#include <stddef.h>

typedef struct hub_gate_inputs {
    bool kill_sw_on;   /* SW1 is in the ON position. */
    bool mcu_enable;   /* Firmware drives HUB_SENSOR_PWR_EN high. */
    bool vccb_sens_ok; /* VDD_3V3_SENS, the U11 VCCB supply, is above the U11 threshold. */
} hub_gate_inputs_t;

typedef struct hub_gate_outputs {
    bool sens_port_en; /* U13 output: U10.ON and U11.EN are both high. */
    bool i2c_iso_on;   /* U11 connects the sensor bus; false = high impedance (I_off). */
} hub_gate_outputs_t;

/* The all-zero result (port off, isolator open) is the default for any bad input. */
static inline hub_gate_outputs_t hub_gate_eval(const hub_gate_inputs_t *in) {
    hub_gate_outputs_t out = { .sens_port_en = false, .i2c_iso_on = false };
    if (in == NULL) {
        return out;
    }
    out.sens_port_en = in->kill_sw_on && in->mcu_enable;
    out.i2c_iso_on = out.sens_port_en && in->vccb_sens_ok;
    return out;
}

#endif /* HUB_GATE_H_ */
