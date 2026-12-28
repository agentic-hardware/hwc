/*
 * Copyright (c) 2026 openphone contributors
 * SPDX-License-Identifier: Apache-2.0
 *
 * Platform HAL vtable for the STM32U585VIT6 Embedded Controller.
 */

#ifndef OPENPHONE_EC_HAL_H_
#define OPENPHONE_EC_HAL_H_

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define EC_RC_OK                 0
#define EC_RC_ERR_ARG           (-1)
#define EC_RC_ERR_IO            (-2)
#define EC_RC_ERR_FORMAT        (-3)
#define EC_RC_ERR_CRC           (-4)
#define EC_RC_ERR_HASH          (-5)
#define EC_RC_ERR_SIG           (-6)
#define EC_RC_ERR_ROLLBACK      (-7)
#define EC_RC_ERR_MUX_BBM       (-8)
#define EC_RC_ERR_NO_VALID_SLOT (-9)
#define EC_RC_ERR_I2C_HOLD      (-10)
#define EC_RC_ERR_I2C_RANGE     (-11)
#define EC_RC_ERR_BAD_STATE     (-12)

typedef struct ec_hal {
    void *ctx;
    int (*nor_read)(void *ctx, uint32_t offset, uint8_t *buf, size_t len);
    int (*nor_write)(void *ctx, uint32_t offset, const uint8_t *buf, size_t len);
    int (*nor_set_bp_and_wp)(void *ctx, uint8_t bp_bits, bool tb_bottom, bool srp_lock, bool wp_low);
    int (*mux_set_nor)(void *ctx, bool en_n, bool sel_ap);
    int (*rot_set_grants)(void *ctx, bool ec_grant, bool ap_grant);
    int (*rot_get_counter)(void *ctx, uint8_t slot, uint32_t *remaining_out);
    int (*rot_dec_counter)(void *ctx, uint8_t slot);
    int (*ap_clock_rst_latch)(void *ctx);
    int (*ap_set_npor_release)(void *ctx, bool release);
    /*
     * Polarity: inhibit=true drives PC3 LOW (Q11 OFF -> U6.CE_N pulled HIGH by RN10,
     * charging inhibited); inhibit=false drives PC3 HIGH (Q11 ON, charging allowed
     * when Q13/NTC permits).
     */
    int (*charger_set_ce_n)(void *ctx, bool inhibit);
    int (*charger_write_reg)(void *ctx, uint8_t reg, uint8_t val);
    int (*charger_read_reg)(void *ctx, uint8_t reg, uint8_t *val_out);
    int (*modem_set_dpr_n)(void *ctx, bool reduced_power);
    int (*modem_set_u9_en)(void *ctx, bool enabled);
    int (*i2c_iso_set_en)(void *ctx, bool enabled);
    int (*usb_set_data_gate)(void *ctx, bool enabled);
    int (*i2c1_read_timingr)(void *ctx, uint32_t *timingr_out);
    int (*iwdg_kick)(void *ctx);
    void (*delay_us)(void *ctx, uint32_t us);
} ec_hal_t;

#endif /* OPENPHONE_EC_HAL_H_ */
