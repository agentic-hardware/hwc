/*
 * Copyright (c) 2026 openphone contributors
 * SPDX-License-Identifier: Apache-2.0
 *
 * STM32U585VIT6 Track B safety state machine (zero dynamic allocation).
 */

#ifndef OPENPHONE_EC_SAFETY_H_
#define OPENPHONE_EC_SAFETY_H_

#include <stdbool.h>
#include <stdint.h>

#include "ec_hal.h"

#define EC_BQ25890_REG04_ICHG      0x04U
#define EC_BQ25890_REG06_VREG      0x06U
#define EC_BQ25890_REG07_WDOG      0x07U
#define EC_BQ25890_REG06_VREG_MASK 0xFCU
#define EC_BQ25890_REG06_BATLOWV   0x02U
#define EC_BQ25890_REG07_EN_TERM   0x80U
#define EC_BQ25890_REG07_WDOG_MASK 0x30U
#define EC_BQ25890_REG07_EN_TIMER  0x08U
#define EC_BQ25890_VREG_4160MV     0x50U /* REG06[7:2] = 010100b (4.160 V) */
#define EC_BQ25890_WDOG_DISABLED   0x00U /* REG07[5:4] = 00b */
#define EC_ROT_BBM_DEADTIME_US     100U
#define EC_I2C1_MIN_SDA_HOLD_NS    100U

#define EC_CHG_FAULT_OVERTEMP      (1U << 0)
#define EC_CHG_FAULT_UNDERTEMP     (1U << 1)
#define EC_CHG_FAULT_NTC_OPEN      (1U << 2)
#define EC_CHG_FAULT_VBUS_OVP      (1U << 3)
#define EC_CHG_FAULT_POR_UNVERIF   (1U << 4)
#define EC_CHG_FAULT_CE_ACTUATOR   (1U << 5) /* CE_N drive failed; physical state unknown */

struct ec_opem_record;

typedef struct ec_safety_state {
    const ec_hal_t *hal;
    struct ec_opem_record *opem;
    bool chg_ce_n; /* true only when the HAL confirmed that charging is inhibited */
    bool chg_regs_verified;
    bool dpr_reduced_power;
    bool u9_enabled;
    bool usb_data_enabled;
    bool i2c_iso_enabled;
    bool ap_pb9_clocked;
    bool ap_npor_released;
    bool boot_ok;
    bool tamper_latched;
    bool rot_ec_grant;
    bool rot_ap_grant;
    uint8_t kill_sw_mask;
    uint16_t wake_mask;
    uint32_t chg_faults;
    uint32_t boot_slot_active;
    uint32_t boot_ack_count;
    uint32_t rtc_alarm_s;
    uint16_t charge_cap_mv;
    uint16_t charge_cap_ma;
    uint32_t sda_hold_ns;
} ec_safety_state_t;

void ec_safety_init(ec_safety_state_t *st, const ec_hal_t *hal);
void ec_safety_bind_opem(ec_safety_state_t *st, struct ec_opem_record *opem);
int ec_i2c1_verify_timingr(ec_safety_state_t *st, uint32_t timingr, uint32_t pclk_hz);
int ec_charger_configure_4160_and_nowdog(ec_safety_state_t *st);
int ec_charger_apply_conservative_limit(ec_safety_state_t *st, uint16_t mv, uint16_t ma);
int ec_charger_eval(ec_safety_state_t *st,
                    bool enable_req,
                    int16_t temp_deci_c,
                    bool ntc_fault,
                    uint16_t vbus_mv,
                    bool por_event);
int ec_modem_eval(ec_safety_state_t *st,
                  bool sw1_on,
                  bool pd5_en,
                  uint16_t vbat_mv,
                  bool sar_req,
                  bool thermal_backoff);
int ec_rot_switch_grant(ec_safety_state_t *st, bool ec_grant, bool ap_grant);
int ec_i2c_iso_eval(ec_safety_state_t *st, bool pd6_s0_good, bool host_req);
int ec_usb_gate_eval(ec_safety_state_t *st, bool user_authorized, bool vbus_fault);
int ec_ap_release_boot(ec_safety_state_t *st, bool nor_verified);
void ec_tamper_on_rising_edge(ec_safety_state_t *st);
void ec_wake_record(ec_safety_state_t *st, uint16_t bit);

#endif /* OPENPHONE_EC_SAFETY_H_ */
