/*
 * Copyright (c) 2026 openphone contributors
 * SPDX-License-Identifier: Apache-2.0
 *
 * STM32U585 I2C1 TIMINGR verification enforcing SDADEL hold >= 100 ns.
 */

#include "ec_safety.h"

int ec_i2c1_verify_timingr(ec_safety_state_t *st, uint32_t timingr, uint32_t pclk_hz) {
    if (st == NULL || pclk_hz == 0U) {
        return EC_RC_ERR_ARG;
    }
    uint32_t presc = ((timingr >> 28U) & 0x0FU) + 1U;
    uint32_t sdadel = (timingr >> 16U) & 0x0FU;
    uint64_t hold_ns = ((uint64_t)sdadel * (uint64_t)presc * 1000000000ULL) / (uint64_t)pclk_hz;
    if (hold_ns < EC_I2C1_MIN_SDA_HOLD_NS) {
        st->sda_hold_ns = (uint32_t)hold_ns;
        return EC_RC_ERR_I2C_HOLD;
    }
    st->sda_hold_ns = (uint32_t)hold_ns;
    return EC_RC_OK;
}
