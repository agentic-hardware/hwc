/*
 * Copyright (c) 2026 openphone contributors
 * SPDX-License-Identifier: Apache-2.0
 *
 * Host C11 ASan/UBSan checks for the sensor hub pin contract and sensor-bus gating.
 * Depends only on contract-level macros so a regenerated header keeps compiling.
 */

#include <assert.h>
#include <stdio.h>
#include <string.h>

#include "hub_board_pins.h"
#include "hub_gate.h"

static unsigned popcount32(unsigned long v) {
    unsigned n = 0U;
    for (; v != 0UL; v >>= 1U) {
        n += (unsigned)(v & 1UL);
    }
    return n;
}

int main(void) {
    assert(strcmp(HUB_MCU_MPN, "STM32U575RIT6") == 0);
    assert(strcmp(HUB_HOST_I2C_BUS, "i2c3") == 0);
    assert(strcmp(HUB_LOW_POWER_MODE, "STOP2") == 0);
    assert(HUB_IWDG_TIMEOUT_MS > 0U && HUB_IWDG_TIMEOUT_MS <= 2000U);
    assert(strlen(HUB_DESIGN_SHA256) == 64U);
    /* SDA hold = (PRESC + 1) * SDADEL kernel clock periods, at least 100 ns. */
    assert(HUB_I2C1_KERNEL_HZ == 160000000U);
    assert((((HUB_I2C1_TIMINGR >> 28U) & 0xFU) + 1U) * ((HUB_I2C1_TIMINGR >> 16U) & 0xFU) *
               1000ULL / (HUB_I2C1_KERNEL_HZ / 1000000ULL) >= 100ULL);
    assert(HUB_SIGNAL_COUNT > 0U);
    assert(HUB_EXTI_COUNT > 0U && HUB_EXTI_COUNT <= HUB_SIGNAL_COUNT);
    /* Each EXTI signal needs its own STM32 EXTI line. */
    assert(popcount32(HUB_EXTI_MASK) == HUB_EXTI_COUNT);

    hub_gate_outputs_t out = hub_gate_eval(NULL);
    assert(!out.sens_port_en && !out.i2c_iso_on);

    /* Exhaustive truth table: switch x MCU enable x U11 VCCB supply. */
    for (unsigned bits = 0U; bits < 8U; bits++) {
        hub_gate_inputs_t in = {
            .kill_sw_on = (bits & 1U) != 0U,
            .mcu_enable = (bits & 2U) != 0U,
            .vccb_sens_ok = (bits & 4U) != 0U,
        };
        out = hub_gate_eval(&in);
        /* U13 drives U10.ON and U11.EN only with switch AND enable (bits 0 and 1). */
        assert(out.sens_port_en == ((bits & 3U) == 3U));
        /* U11 connects the bus only once its VCCB supply is also up (I_off otherwise). */
        assert(out.i2c_iso_on == (bits == 7U));
    }

    printf("[PASS] test_hub_pins: pin contract and fail-closed sensor gating\n");
    return 0;
}
