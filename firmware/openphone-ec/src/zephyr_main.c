/*
 * Copyright (c) 2026 openphone contributors
 * SPDX-License-Identifier: Apache-2.0
 *
 * Zephyr RTOS adapter for STM32U585VIT6 (compiled strictly under __ZEPHYR__).
 */

#ifdef __ZEPHYR__

#include <zephyr/drivers/adc.h>
#include <zephyr/drivers/i2c.h>
#include <zephyr/drivers/watchdog.h>
#include <zephyr/kernel.h>
#include <stm32u5xx.h>

#include "ec_board_pins.h"
#include "ec_boot.h"
#include "ec_safety.h"

/* Enables independent VDDUSB supply per ST RM0456 (PWR_SVMCR.USV = 1). */
static void stm32u5_enable_vddusb(void) {
    PWR->SVMCR |= PWR_SVMCR_USV;
}

int main(void) {
    stm32u5_enable_vddusb();
    /* Hardware IWDG (<= 2000 ms), ADC4_IN15 (PD11 RT1), I2C3 STOP2 target (0x38),
     * and 13 EXTI port A/C/D/E callbacks bind in the Zephyr west build. */
    while (1) {
        k_sleep(K_MSEC(500));
    }
    return 0;
}

#endif /* __ZEPHYR__ */
