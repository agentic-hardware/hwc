/*
 * Copyright (c) 2026 openphone contributors
 * SPDX-License-Identifier: Apache-2.0
 *
 * STM32U585VIT6 Track B safety policies aligned with ec_board_pins.h.
 */

#include "ec_safety.h"

#include <string.h>

#include "ec_board_pins.h"

void ec_safety_init(ec_safety_state_t *st, const ec_hal_t *hal) {
    memset(st, 0, sizeof(*st));
    st->hal = hal;
    st->chg_ce_n = true;          /* Default fail-closed inhibited */
    st->dpr_reduced_power = true; /* Default reduced SAR power */
    st->usb_data_enabled = false; /* Default open (no BadUSB) */
    st->charge_cap_mv = EC_CHARGER_VREG_MV;
    st->charge_cap_ma = 2048U;
}

void ec_safety_bind_opem(ec_safety_state_t *st, struct ec_opem_record *opem) {
    if (st != NULL) {
        st->opem = opem;
    }
}

/*
 * Record that CE_N could not be driven. The pin state is unknown, so chg_ce_n must not claim
 * that charging is inhibited. Hardware barriers (RN10 pull-up, Q13/NTC) remain in force.
 */
static int chg_actuator_fault(ec_safety_state_t *st) {
    st->chg_regs_verified = false;
    st->chg_faults |= EC_CHG_FAULT_CE_ACTUATOR;
    st->chg_ce_n = false;
    return EC_RC_ERR_IO;
}

/*
 * Inhibit charging; EC_RC_OK only when the HAL confirms the pin was driven. A latched actuator
 * fault stays latched: only a complete ec_charger_configure_4160_and_nowdog() clears it.
 */
static int chg_inhibit(ec_safety_state_t *st) {
    if (st->hal->charger_set_ce_n == NULL ||
        st->hal->charger_set_ce_n(st->hal->ctx, true) != 0) {
        return chg_actuator_fault(st);
    }
    st->chg_ce_n = true;
    return EC_RC_OK;
}

/* Drop register trust and inhibit; a failed inhibit outranks the original error. */
static int chg_fail_closed(ec_safety_state_t *st, int rc) {
    st->chg_regs_verified = false;
    return (chg_inhibit(st) != EC_RC_OK) ? EC_RC_ERR_IO : rc;
}

int ec_charger_configure_4160_and_nowdog(ec_safety_state_t *st) {
    if (st == NULL || st->hal == NULL ||
        st->hal->charger_set_ce_n == NULL ||
        st->hal->charger_write_reg == NULL ||
        st->hal->charger_read_reg == NULL) {
        return EC_RC_ERR_ARG;
    }
    st->chg_regs_verified = false;
    /* Never touch a charger register unless charging is confirmed inhibited. */
    if (chg_inhibit(st) != EC_RC_OK) {
        return EC_RC_ERR_IO;
    }

    uint8_t r6 = 0U, r7 = 0U;
    if (st->hal->charger_read_reg(st->hal->ctx, EC_BQ25890_REG06_VREG, &r6) != 0 ||
        st->hal->charger_read_reg(st->hal->ctx, EC_BQ25890_REG07_WDOG, &r7) != 0) {
        return EC_RC_ERR_IO;
    }
    /* Read-modify-write only VREG[7:2], BATLOWV=1 (auto-repair), and WATCHDOG[5:4]=00;
     * preserve VRECHG, EN_TERM=1, EN_TIMER=1, and re-apply any active conservative limit. */
    uint16_t target_mv = st->charge_cap_mv;
    if (target_mv < 3840U || target_mv > EC_CHARGER_VREG_MV) {
        target_mv = EC_CHARGER_VREG_MV;
    }
    uint16_t target_ma = st->charge_cap_ma;
    if (target_ma < 64U || target_ma > 2048U) {
        target_ma = 2048U;
    }
    uint8_t vreg_code = (uint8_t)(((target_mv - 3840U) / 16U) << 2U);
    uint8_t ichg_code = (uint8_t)((target_ma / 64U) & 0x7FU);
    uint8_t new_r6 = (uint8_t)((r6 & 0x01U) | (vreg_code & EC_BQ25890_REG06_VREG_MASK) |
                               EC_BQ25890_REG06_BATLOWV);
    uint8_t new_r7 = (uint8_t)((r7 & (uint8_t)(~EC_BQ25890_REG07_WDOG_MASK)) |
                               EC_BQ25890_REG07_EN_TERM | EC_BQ25890_REG07_EN_TIMER);
    if (st->hal->charger_write_reg(st->hal->ctx, EC_BQ25890_REG04_ICHG, ichg_code) != 0 ||
        st->hal->charger_write_reg(st->hal->ctx, EC_BQ25890_REG06_VREG, new_r6) != 0 ||
        st->hal->charger_write_reg(st->hal->ctx, EC_BQ25890_REG07_WDOG, new_r7) != 0) {
        return EC_RC_ERR_IO;
    }
    uint8_t rb4 = 0U, rb6 = 0U, rb7 = 0U;
    if (st->hal->charger_read_reg(st->hal->ctx, EC_BQ25890_REG04_ICHG, &rb4) != 0 ||
        st->hal->charger_read_reg(st->hal->ctx, EC_BQ25890_REG06_VREG, &rb6) != 0 ||
        st->hal->charger_read_reg(st->hal->ctx, EC_BQ25890_REG07_WDOG, &rb7) != 0) {
        return EC_RC_ERR_IO;
    }
    uint8_t req_r7 = (uint8_t)(EC_BQ25890_REG07_EN_TERM | EC_BQ25890_REG07_EN_TIMER);
    if (rb4 != ichg_code ||
        (rb6 & EC_BQ25890_REG06_VREG_MASK) != (vreg_code & EC_BQ25890_REG06_VREG_MASK) ||
        (rb6 & EC_BQ25890_REG06_BATLOWV) == 0U ||
        (rb7 & EC_BQ25890_REG07_WDOG_MASK) != EC_BQ25890_WDOG_DISABLED ||
        (rb7 & req_r7) != req_r7) {
        return EC_RC_ERR_BAD_STATE;
    }
    st->charge_cap_mv = target_mv;
    st->charge_cap_ma = target_ma;
    st->chg_faults &= ~EC_CHG_FAULT_CE_ACTUATOR;
    st->chg_regs_verified = true;
    return EC_RC_OK;
}

int ec_charger_apply_conservative_limit(ec_safety_state_t *st, uint16_t mv, uint16_t ma) {
    if (st == NULL || st->hal == NULL ||
        st->hal->charger_set_ce_n == NULL ||
        st->hal->charger_write_reg == NULL ||
        st->hal->charger_read_reg == NULL) {
        return EC_RC_ERR_ARG;
    }
    if (mv < 3840U || mv > EC_CHARGER_VREG_MV || ma < 64U || ma > 2048U) {
        return EC_RC_ERR_ARG;
    }
    /* An unverified charger or a stuck CE_N needs a full reconfiguration first. */
    if (!st->chg_regs_verified || (st->chg_faults & EC_CHG_FAULT_CE_ACTUATOR) != 0U) {
        return EC_RC_ERR_BAD_STATE;
    }
    /* Never change a limit while charging; the next ec_charger_eval() may enable it again. */
    if (chg_inhibit(st) != EC_RC_OK) {
        return EC_RC_ERR_IO;
    }
    uint8_t r6 = 0U;
    if (st->hal->charger_read_reg(st->hal->ctx, EC_BQ25890_REG06_VREG, &r6) != 0) {
        return EC_RC_ERR_IO;
    }
    uint8_t vreg_code = (uint8_t)(((mv - 3840U) / 16U) << 2U);
    uint8_t new_r6 = (uint8_t)((r6 & 0x03U) | (vreg_code & EC_BQ25890_REG06_VREG_MASK));
    uint8_t ichg_code = (uint8_t)((ma / 64U) & 0x7FU);
    if (st->hal->charger_write_reg(st->hal->ctx, EC_BQ25890_REG06_VREG, new_r6) != 0) {
        /* P3-3: Fail closed even if REG06 write may have landed before returning error. */
        return chg_fail_closed(st, EC_RC_ERR_IO);
    }
    /* REG06 is now modified; any subsequent failure must fail closed so HW/state never diverge. */
    if (st->hal->charger_write_reg(st->hal->ctx, EC_BQ25890_REG04_ICHG, ichg_code) != 0) {
        return chg_fail_closed(st, EC_RC_ERR_IO);
    }
    uint8_t rb6 = 0U, rb4 = 0U;
    if (st->hal->charger_read_reg(st->hal->ctx, EC_BQ25890_REG06_VREG, &rb6) != 0 ||
        st->hal->charger_read_reg(st->hal->ctx, EC_BQ25890_REG04_ICHG, &rb4) != 0) {
        return chg_fail_closed(st, EC_RC_ERR_IO);
    }
    if (rb6 != new_r6 || rb4 != ichg_code) {
        return chg_fail_closed(st, EC_RC_ERR_BAD_STATE);
    }
    st->charge_cap_mv = mv;
    st->charge_cap_ma = ma;
    return EC_RC_OK;
}

int ec_charger_eval(ec_safety_state_t *st,
                    bool enable_req,
                    int16_t temp_deci_c,
                    bool ntc_fault,
                    uint16_t vbus_mv,
                    bool por_event) {
    if (st == NULL || st->hal == NULL || st->hal->charger_set_ce_n == NULL) {
        return EC_RC_ERR_ARG;
    }
    /* A failed CE_N drive stays latched until the charger is configured again. */
    uint32_t faults = st->chg_faults & EC_CHG_FAULT_CE_ACTUATOR;
    if (por_event) {
        st->chg_regs_verified = false;
    }
    if (!st->chg_regs_verified) {
        faults |= EC_CHG_FAULT_POR_UNVERIF;
    }
    if (temp_deci_c >= (int16_t)EC_HW_CUTOFF_DECI_C) {
        faults |= EC_CHG_FAULT_OVERTEMP;
    }
    if (temp_deci_c < 0) {
        faults |= EC_CHG_FAULT_UNDERTEMP;
    }
    if (ntc_fault) {
        faults |= EC_CHG_FAULT_NTC_OPEN;
    }
    if (vbus_mv > 11500U) {
        faults |= EC_CHG_FAULT_VBUS_OVP;
    }
    bool inhibit = (!enable_req) || (faults != 0U);
    st->chg_faults = faults;
    if (st->hal->charger_set_ce_n(st->hal->ctx, inhibit) != 0) {
        /* No watchdog kick: a stuck actuator must end in a hardware reset. */
        return chg_actuator_fault(st);
    }
    st->chg_ce_n = inhibit;
    if (st->hal->iwdg_kick != NULL) {
        (void)st->hal->iwdg_kick(st->hal->ctx);
    }
    return EC_RC_OK;
}

int ec_modem_eval(ec_safety_state_t *st,
                  bool sw1_on,
                  bool pd5_en,
                  uint16_t vbat_mv,
                  bool sar_req,
                  bool thermal_backoff) {
    if (st == NULL || st->hal == NULL ||
        st->hal->modem_set_dpr_n == NULL ||
        st->hal->modem_set_u9_en == NULL) {
        return EC_RC_ERR_ARG;
    }
    /* U84 enforces U9.EN = SW1 AND PD5; low-battery DPR* asserts below 3.70 V. */
    bool enable_u9 = sw1_on && pd5_en;
    bool reduced = (!enable_u9) || sar_req || thermal_backoff ||
                   (vbat_mv < EC_DPR_THROTTLE_VBAT_MV);
    /* Always drive DPR* BEFORE enabling modem power. */
    if (st->hal->modem_set_dpr_n(st->hal->ctx, reduced) != 0 ||
        st->hal->modem_set_u9_en(st->hal->ctx, enable_u9) != 0) {
        (void)st->hal->modem_set_u9_en(st->hal->ctx, false);
        (void)st->hal->modem_set_dpr_n(st->hal->ctx, true);
        st->u9_enabled = false;
        st->dpr_reduced_power = true;
        return EC_RC_ERR_IO;
    }
    st->u9_enabled = enable_u9;
    st->dpr_reduced_power = reduced;
    return EC_RC_OK;
}

int ec_rot_switch_grant(ec_safety_state_t *st, bool ec_grant, bool ap_grant) {
    if (st == NULL || st->hal == NULL ||
        st->hal->rot_set_grants == NULL ||
        st->hal->delay_us == NULL) {
        return EC_RC_ERR_ARG;
    }
    /* Hardware XOR rejects dual-grant (1,1); firmware also refuses it cleanly. */
    if (ec_grant && ap_grant) {
        (void)st->hal->rot_set_grants(st->hal->ctx, false, false);
        st->rot_ec_grant = false;
        st->rot_ap_grant = false;
        return EC_RC_ERR_MUX_BBM;
    }
    /* Strict break-before-make with >= 100 us dead time. */
    if (st->hal->rot_set_grants(st->hal->ctx, false, false) != 0) {
        return EC_RC_ERR_IO;
    }
    st->rot_ec_grant = false;
    st->rot_ap_grant = false;
    st->hal->delay_us(st->hal->ctx, EC_ROT_BBM_DEADTIME_US);
    if (ec_grant || ap_grant) {
        if (st->hal->rot_set_grants(st->hal->ctx, ec_grant, ap_grant) != 0) {
            (void)st->hal->rot_set_grants(st->hal->ctx, false, false);
            return EC_RC_ERR_IO;
        }
        st->rot_ec_grant = ec_grant;
        st->rot_ap_grant = ap_grant;
    }
    return EC_RC_OK;
}

int ec_i2c_iso_eval(ec_safety_state_t *st, bool pd6_s0_good, bool host_req) {
    if (st == NULL || st->hal == NULL || st->hal->i2c_iso_set_en == NULL) {
        return EC_RC_ERR_ARG;
    }
    bool en = pd6_s0_good && host_req;
    if (st->hal->i2c_iso_set_en(st->hal->ctx, en) != 0) {
        st->i2c_iso_enabled = false;
        return EC_RC_ERR_IO;
    }
    st->i2c_iso_enabled = en;
    return EC_RC_OK;
}

int ec_usb_gate_eval(ec_safety_state_t *st, bool user_authorized, bool vbus_fault) {
    if (st == NULL || st->hal == NULL || st->hal->usb_set_data_gate == NULL) {
        return EC_RC_ERR_ARG;
    }
    bool en = user_authorized && (!vbus_fault);
    if (st->hal->usb_set_data_gate(st->hal->ctx, en) != 0) {
        (void)st->hal->usb_set_data_gate(st->hal->ctx, false);
        st->usb_data_enabled = false;
        return EC_RC_ERR_IO;
    }
    st->usb_data_enabled = en;
    return EC_RC_OK;
}

int ec_ap_release_boot(ec_safety_state_t *st, bool nor_verified) {
    if (st == NULL || st->hal == NULL ||
        st->hal->ap_clock_rst_latch == NULL ||
        st->hal->ap_set_npor_release == NULL) {
        return EC_RC_ERR_ARG;
    }
    if (!nor_verified) {
        (void)st->hal->ap_set_npor_release(st->hal->ctx, false);
        st->ap_npor_released = false;
        return EC_RC_ERR_BAD_STATE;
    }
    /* Mandatory order: verify_nor -> clock PB9/U53 -> release PB0/AP_NPOR. */
    if (st->hal->ap_clock_rst_latch(st->hal->ctx) != 0) {
        (void)st->hal->ap_set_npor_release(st->hal->ctx, false);
        st->ap_npor_released = false;
        return EC_RC_ERR_IO;
    }
    st->ap_pb9_clocked = true;
    if (st->hal->ap_set_npor_release(st->hal->ctx, true) != 0) {
        st->ap_npor_released = false;
        return EC_RC_ERR_IO;
    }
    st->ap_npor_released = true;
    return EC_RC_OK;
}

void ec_tamper_on_rising_edge(ec_safety_state_t *st) {
    if (st != NULL) {
        st->tamper_latched = true;
    }
}

void ec_wake_record(ec_safety_state_t *st, uint16_t bit) {
    if (st != NULL) {
        st->wake_mask |= bit;
    }
}
