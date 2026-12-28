/*
 * Copyright (c) 2026 openphone contributors
 * SPDX-License-Identifier: Apache-2.0
 *
 * OPBN/OPEM verified A/B boot, FIPS 180-4 SHA-256, IEEE CRC-32,
 * independent MC0/MC1 monotonic floors, and W25Q256JWEIM QE=0 BP[3:0]=0100b relock.
 */

#ifndef OPENPHONE_EC_BOOT_H_
#define OPENPHONE_EC_BOOT_H_

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "ec_hal.h"

#define EC_OPBN_MAGIC              0x4E42504FU /* "OPBN" LE */
#define EC_OPEM_MAGIC              0x4D45504FU /* "OPEM" LE */
#define EC_OPBN_HEADER_SIZE        128U
#define EC_OPEM_RECORD_SIZE        64U
#define EC_OPEM_MAX_TRIES          3U
#define EC_BOOT_WDOG_TIMEOUT_MS    60000U
#define EC_NOR_BP_LOCK_0100B       0x04U
#define EC_FLAG_NORMAL             0U
#define EC_FLAG_RECOVERY           1U
#define EC_FLAG_IDB                2U

typedef struct ec_opem_record {
    uint32_t magic;
    uint32_t sequence;
    uint32_t active_slot;
    uint32_t tries_remaining;
    uint32_t boot_ok;
    uint32_t min_rollback_counter;
    uint32_t last_good_slot;
    uint32_t header_crc32;
    uint8_t  record_sha256[32];
} ec_opem_record_t;

void ec_sha256(const uint8_t *data, size_t len, uint8_t out[32]);
uint32_t ec_crc32_ieee(const uint8_t *data, size_t len);
bool ec_ct_equal(const uint8_t *a, const uint8_t *b, size_t len);

int ec_opem_decode(const uint8_t raw[EC_OPEM_RECORD_SIZE], ec_opem_record_t *out);
void ec_opem_encode(const ec_opem_record_t *rec, uint8_t out[EC_OPEM_RECORD_SIZE]);
int ec_tropic_rem_to_floor(uint32_t max_count, uint32_t remaining, uint32_t *out_floor);
int ec_boot_verify_opbn(const uint8_t *region,
                        size_t region_len,
                        uint32_t expected_slot,
                        uint32_t expected_flag,
                        uint32_t floor,
                        const uint8_t key[32]);
int ec_boot_relock_nor_and_wp(const ec_hal_t *hal);
int ec_boot_watchdog_tick(ec_opem_record_t *rec,
                          uint32_t now_ms,
                          uint32_t *window_start_ms,
                          bool *fallback_out);

#endif /* OPENPHONE_EC_BOOT_H_ */
