/*
 * Copyright (c) 2026 openphone contributors
 * SPDX-License-Identifier: Apache-2.0
 *
 * OPBN/OPEM verified A/B boot logic byte-compatible with software/ab/ab_image.py.
 */

#include "ec_boot.h"

#include <string.h>

static uint32_t rd_le32(const uint8_t *p) {
    return (uint32_t)p[0] | ((uint32_t)p[1] << 8U) |
           ((uint32_t)p[2] << 16U) | ((uint32_t)p[3] << 24U);
}

static void wr_le32(uint8_t *p, uint32_t v) {
    p[0] = (uint8_t)(v & 0xFFU);
    p[1] = (uint8_t)((v >> 8U) & 0xFFU);
    p[2] = (uint8_t)((v >> 16U) & 0xFFU);
    p[3] = (uint8_t)((v >> 24U) & 0xFFU);
}

int ec_opem_decode(const uint8_t raw[EC_OPEM_RECORD_SIZE], ec_opem_record_t *out) {
    if (raw == NULL || out == NULL) {
        return EC_RC_ERR_ARG;
    }
    ec_opem_record_t r;
    r.magic = rd_le32(&raw[0]);
    r.sequence = rd_le32(&raw[4]);
    r.active_slot = rd_le32(&raw[8]);
    r.tries_remaining = rd_le32(&raw[12]);
    r.boot_ok = rd_le32(&raw[16]);
    r.min_rollback_counter = rd_le32(&raw[20]);
    r.last_good_slot = rd_le32(&raw[24]);
    r.header_crc32 = rd_le32(&raw[28]);
    memcpy(r.record_sha256, &raw[32], 32U);

    if (r.magic != EC_OPEM_MAGIC || r.active_slot > 1U || r.last_good_slot > 1U ||
        r.tries_remaining > EC_OPEM_MAX_TRIES || r.boot_ok > 1U ||
        r.min_rollback_counter == 0U) {
        return EC_RC_ERR_FORMAT;
    }
    if (ec_crc32_ieee(raw, 28U) != r.header_crc32) {
        return EC_RC_ERR_CRC;
    }
    uint8_t sha[32];
    ec_sha256(raw, 32U, sha);
    if (!ec_ct_equal(sha, r.record_sha256, 32U)) {
        return EC_RC_ERR_HASH;
    }
    *out = r;
    return EC_RC_OK;
}

void ec_opem_encode(const ec_opem_record_t *rec, uint8_t out[EC_OPEM_RECORD_SIZE]) {
    wr_le32(&out[0], EC_OPEM_MAGIC);
    wr_le32(&out[4], rec->sequence);
    wr_le32(&out[8], rec->active_slot);
    wr_le32(&out[12], rec->tries_remaining);
    wr_le32(&out[16], rec->boot_ok);
    wr_le32(&out[20], rec->min_rollback_counter);
    wr_le32(&out[24], rec->last_good_slot);
    wr_le32(&out[28], ec_crc32_ieee(out, 28U));
    ec_sha256(out, 32U, &out[32]);
}

int ec_tropic_rem_to_floor(uint32_t max_count, uint32_t remaining, uint32_t *out_floor) {
    if (out_floor == NULL || max_count == 0U || remaining > max_count) {
        return EC_RC_ERR_ARG;
    }
    uint32_t used = max_count - remaining;
    if (used == UINT32_MAX) {
        return EC_RC_ERR_ROLLBACK;
    }
    *out_floor = used + 1U;
    return EC_RC_OK;
}

static void mock_tropic_sign(const uint8_t key[32], const uint8_t hdr56[56], uint8_t sig[64]) {
    uint8_t buf0[88];
    uint8_t buf1[89];
    memcpy(buf0, key, 32U);
    memcpy(&buf0[32], hdr56, 56U);
    ec_sha256(buf0, sizeof(buf0), &sig[0]);

    memcpy(buf1, key, 32U);
    buf1[32] = 0x01U;
    memcpy(&buf1[33], hdr56, 56U);
    ec_sha256(buf1, sizeof(buf1), &sig[32]);
}

int ec_boot_verify_opbn(const uint8_t *region,
                        size_t region_len,
                        uint32_t expected_slot,
                        uint32_t expected_flag,
                        uint32_t floor,
                        const uint8_t key[32]) {
    if (region == NULL || key == NULL || region_len < EC_OPBN_HEADER_SIZE) {
        return EC_RC_ERR_ARG;
    }
    uint32_t magic = rd_le32(&region[0]);
    uint32_t ver = rd_le32(&region[4]);
    uint32_t slot = rd_le32(&region[8]);
    uint32_t rbc = rd_le32(&region[12]);
    uint32_t psz = rd_le32(&region[16]);
    uint32_t flags = rd_le32(&region[20]);
    if (magic != EC_OPBN_MAGIC || ver != 1U || slot != expected_slot || flags != expected_flag) {
        return EC_RC_ERR_FORMAT;
    }
    if (rbc < floor || floor == 0U) {
        return EC_RC_ERR_ROLLBACK;
    }
    if ((size_t)psz > region_len - EC_OPBN_HEADER_SIZE || psz == 0U) {
        return EC_RC_ERR_FORMAT;
    }
    /* Reserved header bytes 120..127 must be zero so no unauthenticated bytes ride through. */
    for (size_t i = 120U; i < EC_OPBN_HEADER_SIZE; i++) {
        if (region[i] != 0U) {
            return EC_RC_ERR_FORMAT;
        }
    }
    uint8_t calc_sha[32];
    ec_sha256(&region[EC_OPBN_HEADER_SIZE], psz, calc_sha);
    if (!ec_ct_equal(calc_sha, &region[24], 32U)) {
        return EC_RC_ERR_HASH;
    }
#ifdef CONFIG_OPENPHONE_EC_BRINGUP_MOCK_ROT
    uint8_t expected_sig[64];
    mock_tropic_sign(key, region, expected_sig);
    if (!ec_ct_equal(expected_sig, &region[56], 64U)) {
        return EC_RC_ERR_SIG;
    }
    return EC_RC_OK;
#else
    (void)mock_tropic_sign;
    return EC_RC_ERR_SIG; /* Production requires live TROPIC01 signature verification */
#endif
}

int ec_boot_relock_nor_and_wp(const ec_hal_t *hal) {
    if (hal == NULL || hal->nor_set_bp_and_wp == NULL) {
        return EC_RC_ERR_ARG;
    }
    /* W25Q256JWEIM (-IM, QE=0): TB=1 bottom 512 KiB (boot_idb) + BP=0100b + SRP=1 before /WP LOW.
     * Confirm exact TB/BP table against Winbond Rev K during G1 HIL. */
    if (hal->nor_set_bp_and_wp(hal->ctx, EC_NOR_BP_LOCK_0100B, true, true, true) != 0) {
        return EC_RC_ERR_IO;
    }
    return EC_RC_OK;
}

int ec_boot_watchdog_tick(ec_opem_record_t *rec,
                          uint32_t now_ms,
                          uint32_t *window_start_ms,
                          bool *fallback_out) {
    if (rec == NULL || window_start_ms == NULL || fallback_out == NULL) {
        return EC_RC_ERR_ARG;
    }
    *fallback_out = false;
    if (rec->boot_ok != 0U || (uint32_t)(now_ms - *window_start_ms) < EC_BOOT_WDOG_TIMEOUT_MS) {
        return EC_RC_OK;
    }
    *window_start_ms = now_ms;
    if (rec->sequence == UINT32_MAX) {
        return EC_RC_ERR_ROLLBACK;
    }
    rec->sequence++;
    if (rec->tries_remaining > 0U) {
        rec->tries_remaining--;
    }
    if (rec->tries_remaining == 0U) {
        uint32_t target = (rec->last_good_slot <= 1U && rec->last_good_slot != rec->active_slot)
                              ? rec->last_good_slot
                              : (1U - rec->active_slot);
        rec->active_slot = target;
        rec->tries_remaining = EC_OPEM_MAX_TRIES;
        *fallback_out = true;
    }
    return EC_RC_OK;
}
