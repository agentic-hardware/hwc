/*
 * Copyright (c) 2026 openphone contributors
 * SPDX-License-Identifier: Apache-2.0
 *
 * Host C11 ASan/UBSan test suite covering every Track B EC safety & boot invariant.
 */

#include <assert.h>
#include <stdio.h>
#include <string.h>

#include "ec_board_pins.h"
#include "ec_boot.h"
#include "ec_protocol.h"
#include "ec_safety.h"

typedef struct mock_ctx {
    int seq[16];
    size_t seq_len;
    uint8_t regs[32];
    bool ce_n;
    bool dpr_n;
    bool u9_en;
    bool iso_en;
    bool usb_en;
    bool nor_wp_low;
    bool nor_tb_bottom;
    bool nor_srp_lock;
    bool fail_clk;
    bool fail_ce;
    bool fail_reg04;
    bool fail_reg06;
    bool npor_released;
    uint8_t nor_bp;
    uint32_t deadtime_us;
    uint32_t chg_wr_calls;
    uint32_t chg_rd_calls;
    uint32_t iwdg_kicks;
} mock_ctx_t;

static void push_evt(mock_ctx_t *m, int evt) {
    if (m->seq_len < 16U) { m->seq[m->seq_len++] = evt; }
}
static int m_chg_ce(void *c, bool inh) {
    mock_ctx_t *m = c;
    if (m->fail_ce) { return -1; }
    m->ce_n = inh;
    return 0;
}
static int m_chg_wr(void *c, uint8_t r, uint8_t v) {
    mock_ctx_t *m = c;
    m->chg_wr_calls++;
    if (m->fail_reg04 && r == EC_BQ25890_REG04_ICHG) { return -1; }
    if (m->fail_reg06 && r == EC_BQ25890_REG06_VREG) { return -1; }
    m->regs[r] = v;
    return 0;
}
static int m_chg_rd(void *c, uint8_t r, uint8_t *v) {
    mock_ctx_t *m = c;
    m->chg_rd_calls++;
    *v = m->regs[r];
    return 0;
}
static int m_dpr(void *c, bool red) { mock_ctx_t *m = c; m->dpr_n = red; push_evt(m, 1); return 0; }
static int m_u9(void *c, bool en) { mock_ctx_t *m = c; m->u9_en = en; push_evt(m, 2); return 0; }
static int m_rot(void *c, bool ec, bool ap) { (void)ec; (void)ap; push_evt(c, 3); return 0; }
static int m_iso(void *c, bool en) { ((mock_ctx_t *)c)->iso_en = en; return 0; }
static int m_usb(void *c, bool en) { ((mock_ctx_t *)c)->usb_en = en; return 0; }
static int m_clk(void *c) {
    mock_ctx_t *m = c;
    if (m->fail_clk) { return -1; }
    push_evt(m, 10);
    return 0;
}
static int m_rel(void *c, bool r) {
    mock_ctx_t *m = c;
    m->npor_released = r;
    if (r) { push_evt(m, 11); }
    return 0;
}
static int m_nor_wp(void *c, uint8_t bp, bool tb_bottom, bool srp_lock, bool wp) {
    mock_ctx_t *m = c;
    m->nor_bp = bp;
    m->nor_tb_bottom = tb_bottom;
    m->nor_srp_lock = srp_lock;
    m->nor_wp_low = wp;
    return 0;
}
static int m_iwdg(void *c) { ((mock_ctx_t *)c)->iwdg_kicks++; return 0; }
static void m_delay(void *c, uint32_t us) { ((mock_ctx_t *)c)->deadtime_us = us; }

/* A CE_N drive that fails must be reported, never recorded as a successful inhibit. */
static void assert_ce_fault(const ec_safety_state_t *st, int rc) {
    assert(rc == EC_RC_ERR_IO);
    assert(!st->chg_regs_verified && !st->chg_ce_n);
    assert((st->chg_faults & EC_CHG_FAULT_CE_ACTUATOR) != 0U);
}

/* After a failed inhibit the AP cannot raise the limit until the charger is configured again. */
static void test_stuck_ce_blocks_limit_raise(ec_safety_state_t *st, mock_ctx_t *m) {
    const uint8_t raise[4] = {0x40U, 0x10U, 0x00U, 0x08U}; /* 4160 mV, 2048 mA */
    uint8_t resp[4];
    size_t rlen = 0U;
    st->charge_cap_mv = EC_CHARGER_VREG_MV;
    st->charge_cap_ma = 2048U;
    assert(ec_charger_configure_4160_and_nowdog(st) == EC_RC_OK);
    assert(m->regs[EC_BQ25890_REG06_VREG] == 0x52U && m->regs[EC_BQ25890_REG04_ICHG] == 0x20U);
    assert(ec_charger_apply_conservative_limit(st, 4000U, 1024U) == EC_RC_OK);
    assert(ec_charger_configure_4160_and_nowdog(st) == EC_RC_OK);
    assert(ec_charger_eval(st, true, 250, false, 9000U, false) == EC_RC_OK && !m->ce_n);

    m->fail_ce = true;
    assert_ce_fault(st, ec_charger_eval(st, false, 250, false, 9000U, false));
    m->chg_wr_calls = 0U;
    m->chg_rd_calls = 0U;
    /* 0: CE_N still stuck; 1: CE_N works again; 2: one more eval tick, but no recovery yet. */
    for (int step = 0; step < 3; step++) {
        if (step == 1) { m->fail_ce = false; }
        if (step == 2) {
            assert(ec_charger_eval(st, true, 250, false, 9000U, false) == EC_RC_OK);
            assert(st->chg_ce_n && m->ce_n);
        }
        assert(ec_protocol_handle_cmd(st, EC_OP_SET_CHARGE_LIMIT_CONSERVATIVE, raise, 4U,
                                      resp, sizeof(resp), &rlen) == EC_ERR_BAD_STATE);
        assert(m->chg_wr_calls == 0U && m->chg_rd_calls == 0U);
        assert(m->regs[EC_BQ25890_REG06_VREG] == 0x2AU &&
               m->regs[EC_BQ25890_REG04_ICHG] == 0x10U);
        assert(st->charge_cap_mv == 4000U && st->charge_cap_ma == 1024U);
        assert((st->chg_faults & EC_CHG_FAULT_CE_ACTUATOR) != 0U && !st->chg_regs_verified);
    }
    /* A confirmed inhibit alone is not a recovery: the registers must verify as well. */
    m->fail_reg04 = true;
    assert(ec_charger_configure_4160_and_nowdog(st) == EC_RC_ERR_IO);
    assert((st->chg_faults & EC_CHG_FAULT_CE_ACTUATOR) != 0U);
    m->fail_reg04 = false;
    assert(ec_charger_configure_4160_and_nowdog(st) == EC_RC_OK);
    assert((st->chg_faults & EC_CHG_FAULT_CE_ACTUATOR) == 0U && st->charge_cap_mv == 4000U);
    assert(ec_charger_apply_conservative_limit(st, 4160U, 2048U) == EC_RC_OK && m->ce_n);
    assert(ec_charger_eval(st, true, 250, false, 9000U, false) == EC_RC_OK && !m->ce_n);

    /* Without a CE_N driver no limit may change. */
    ec_hal_t no_ce = *st->hal;
    const ec_hal_t *saved = st->hal;
    no_ce.charger_set_ce_n = NULL;
    st->hal = &no_ce;
    assert(ec_charger_apply_conservative_limit(st, 4000U, 1024U) == EC_RC_ERR_ARG);
    st->hal = saved;
}

static void test_ce_actuator_failure(const ec_hal_t *base, mock_ctx_t *m) {
    ec_hal_t hal = *base;
    hal.iwdg_kick = m_iwdg;
    ec_safety_state_t st;
    ec_safety_init(&st, &hal);
    uint8_t before[sizeof(m->regs)];

    /* configure: no charger register is written while CE_N is unconfirmed. */
    m->fail_ce = true;
    m->chg_wr_calls = 0U;
    memcpy(before, m->regs, sizeof(before));
    assert_ce_fault(&st, ec_charger_configure_4160_and_nowdog(&st));
    assert(m->chg_wr_calls == 0U && memcmp(before, m->regs, sizeof(before)) == 0);

    /* Recovery: a working actuator clears the fault and allows charging again. */
    m->fail_ce = false;
    assert(ec_charger_configure_4160_and_nowdog(&st) == EC_RC_OK);
    assert(st.chg_ce_n && st.chg_regs_verified);
    assert((st.chg_faults & EC_CHG_FAULT_CE_ACTUATOR) == 0U);
    assert(ec_charger_eval(&st, true, 250, false, 9000U, false) == EC_RC_OK);
    assert(!st.chg_ce_n && st.chg_faults == 0U && m->iwdg_kicks == 1U);

    /* eval: failing to inhibit keeps the cause, adds the actuator fault, skips the watchdog. */
    m->fail_ce = true;
    assert_ce_fault(&st, ec_charger_eval(&st, true, 450, false, 9000U, false));
    assert((st.chg_faults & EC_CHG_FAULT_OVERTEMP) != 0U && m->iwdg_kicks == 1U);

    /* eval: failing to enable is reported the same way. */
    m->fail_ce = false;
    assert(ec_charger_configure_4160_and_nowdog(&st) == EC_RC_OK);
    m->fail_ce = true;
    assert_ce_fault(&st, ec_charger_eval(&st, true, 250, false, 9000U, false));

    /* limit update: CE_N fails before any register is touched. */
    m->fail_ce = false;
    assert(ec_charger_configure_4160_and_nowdog(&st) == EC_RC_OK);
    m->fail_ce = true;
    m->chg_wr_calls = 0U;
    assert_ce_fault(&st, ec_charger_apply_conservative_limit(&st, 4000U, 1024U));
    assert(m->chg_wr_calls == 0U);
    m->fail_ce = false;
    test_stuck_ce_blocks_limit_raise(&st, m);
}

int main(void) {
    /* Verify single-source generated pin header binding. */
    assert(strlen(EC_DESIGN_SHA256) == 64U);
    assert(EC_CHARGER_VREG_MV == 4160U);
    assert(EC_SIGNAL_COUNT == 52U);
    assert(EC_EXTI_COUNT == 13U);
    assert(strcmp(EC_HOST_I2C_BUS, "i2c3") == 0);
    assert(EC_HOST_I2C_ADDR_7BIT == 0x38U);

    mock_ctx_t m;
    memset(&m, 0, sizeof(m));
    ec_hal_t hal = {
        .ctx = &m,
        .charger_set_ce_n = m_chg_ce,
        .charger_write_reg = m_chg_wr,
        .charger_read_reg = m_chg_rd,
        .modem_set_dpr_n = m_dpr,
        .modem_set_u9_en = m_u9,
        .rot_set_grants = m_rot,
        .i2c_iso_set_en = m_iso,
        .usb_set_data_gate = m_usb,
        .ap_clock_rst_latch = m_clk,
        .ap_set_npor_release = m_rel,
        .nor_set_bp_and_wp = m_nor_wp,
        .delay_us = m_delay,
    };

    /* Seed BQ25890 POR defaults (REG06=0x5E, REG07=0x9D) so RMW preservation is proved. */
    m.regs[EC_BQ25890_REG06_VREG] = 0x5EU;
    m.regs[EC_BQ25890_REG07_WDOG] = 0x9DU;

    ec_safety_state_t st;
    ec_safety_init(&st, &hal);
    assert(st.chg_ce_n && st.dpr_reduced_power && !st.usb_data_enabled);

    /* 1. I2C1 TIMINGR SDA hold >= 100 ns check. */
    assert(EC_I2C1_KERNEL_HZ == 160000000U);
    assert(ec_i2c1_verify_timingr(&st, EC_I2C1_TIMINGR, EC_I2C1_KERNEL_HZ) == EC_RC_OK);
    assert(st.sda_hold_ns == 150U && st.sda_hold_ns >= EC_I2C1_MIN_SDA_HOLD_NS);
    assert(ec_i2c1_verify_timingr(&st, 0x00000000U, EC_I2C1_KERNEL_HZ) == EC_RC_ERR_I2C_HOLD);

    /* 2. Charger 4.160 V + WATCHDOG=00 preserving EN_TERM/EN_TIMER/BATLOWV + 45 C cutoff. */
    assert(ec_charger_eval(&st, true, 250, false, 9000U, false) == EC_RC_OK);
    assert(st.chg_ce_n); /* Unverified regs must stay inhibited */
    assert(ec_charger_configure_4160_and_nowdog(&st) == EC_RC_OK);
    assert(m.regs[EC_BQ25890_REG06_VREG] == 0x52U);
    assert(m.regs[EC_BQ25890_REG07_WDOG] == 0x8DU);
    assert(ec_charger_eval(&st, true, 250, false, 9000U, false) == EC_RC_OK);
    assert(!st.chg_ce_n);
    assert(ec_charger_eval(&st, true, 450, false, 9000U, false) == EC_RC_OK);
    assert(st.chg_ce_n && (st.chg_faults & EC_CHG_FAULT_OVERTEMP));
    assert(ec_charger_eval(&st, true, 250, false, 9000U, true) == EC_RC_OK);
    assert(st.chg_ce_n && (st.chg_faults & EC_CHG_FAULT_POR_UNVERIF));

    test_ce_actuator_failure(&hal, &m);

    /* 3. Modem U84 SW1 AND PD5 + DPR* < 3.70 V throttling. */
    m.seq_len = 0;
    assert(ec_modem_eval(&st, true, true, 3600U, false, false) == EC_RC_OK);
    assert(st.u9_enabled && st.dpr_reduced_power && m.seq[0] == 1 && m.seq[1] == 2);
    assert(ec_modem_eval(&st, false, true, 3900U, false, false) == EC_RC_OK);
    assert(!st.u9_enabled && st.dpr_reduced_power);

    /* 4. RoT mutex rejects dual-grant (1,1), fails closed if delay_us==NULL, inserts >= 100 us. */
    ec_hal_t hal_nodelay = hal;
    hal_nodelay.delay_us = NULL;
    st.hal = &hal_nodelay;
    assert(ec_rot_switch_grant(&st, true, false) == EC_RC_ERR_ARG);
    st.hal = &hal;
    assert(ec_rot_switch_grant(&st, true, true) == EC_RC_ERR_MUX_BBM);
    assert(ec_rot_switch_grant(&st, true, false) == EC_RC_OK);
    assert(m.deadtime_us >= 100U && st.rot_ec_grant && !st.rot_ap_grant);

    /* 5. ACK_BOOT_OK rejected pre-NPOR; PB9 latch failure drops NPOR; success updates OPEM & seq. */
    ec_opem_record_t rec = {
        .sequence = 1U, .active_slot = 0U, .tries_remaining = 3U,
        .boot_ok = 0U, .min_rollback_counter = 2U, .last_good_slot = 1U,
    };
    ec_safety_bind_opem(&st, &rec);
    uint8_t resp[16];
    size_t rlen = 0;
    assert(ec_protocol_handle_cmd(&st, EC_OP_ACK_BOOT_OK, NULL, 0U, resp, sizeof(resp), &rlen) == EC_ERR_BAD_STATE);
    assert(!st.boot_ok && rec.boot_ok == 0U && rec.sequence == 1U);

    m.fail_clk = true;
    m.npor_released = true;
    assert(ec_ap_release_boot(&st, true) == EC_RC_ERR_IO && !m.npor_released && !st.ap_npor_released);
    m.fail_clk = false;
    m.seq_len = 0;
    assert(ec_ap_release_boot(&st, false) == EC_RC_ERR_BAD_STATE);
    assert(ec_ap_release_boot(&st, true) == EC_RC_OK);
    assert(m.seq_len == 2U && m.seq[0] == 10 && m.seq[1] == 11);
    assert(ec_protocol_handle_cmd(&st, EC_OP_ACK_BOOT_OK, NULL, 0U, resp, sizeof(resp), &rlen) == EC_STATUS_OK);
    assert(st.boot_ok && rec.boot_ok == 1U && rec.last_good_slot == 0U && rec.sequence == 2U);
    /* Repeated ACK_BOOT_OK is idempotent (no extra sequence bump); unbound OPEM fails closed. */
    assert(ec_protocol_handle_cmd(&st, EC_OP_ACK_BOOT_OK, NULL, 0U, resp, sizeof(resp), &rlen) == EC_STATUS_OK);
    assert(rec.sequence == 2U);
    ec_safety_bind_opem(&st, NULL);
    assert(ec_protocol_handle_cmd(&st, EC_OP_ACK_BOOT_OK, NULL, 0U, resp, sizeof(resp), &rlen) == EC_ERR_BAD_STATE);
    ec_safety_bind_opem(&st, &rec);

    /* 6. USB data gate default-open & S0-gated I2C isolator & PC13 tamper. */
    assert(ec_usb_gate_eval(&st, true, true) == EC_RC_OK && !st.usb_data_enabled);
    assert(ec_i2c_iso_eval(&st, false, true) == EC_RC_OK && !st.i2c_iso_enabled);
    ec_tamper_on_rising_edge(&st);
    assert(st.tamper_latched);

    /* 7. Protocol rejects unknown opcode 0xFE, blocks > 4.160 V, writes conservative limit via HAL. */
    assert(ec_charger_configure_4160_and_nowdog(&st) == EC_RC_OK);
    assert(ec_protocol_handle_cmd(&st, 0xFEU, NULL, 0U, resp, sizeof(resp), &rlen) == EC_ERR_UNSUPPORTED);
    uint8_t bad_mv[4] = {0x70U, 0x10U, 0x00U, 0x04U}; /* 4208 mV > 4160 mV */
    assert(ec_protocol_handle_cmd(&st, EC_OP_SET_CHARGE_LIMIT_CONSERVATIVE, bad_mv, 4U, resp, sizeof(resp), &rlen) == EC_ERR_INVALID_ARG);
    uint8_t good_lim[4] = {0xA0U, 0x0FU, 0x00U, 0x04U}; /* 4000 mV, 1024 mA */
    assert(ec_protocol_handle_cmd(&st, EC_OP_SET_CHARGE_LIMIT_CONSERVATIVE, good_lim, 4U, resp, sizeof(resp), &rlen) == EC_STATUS_OK);
    assert(m.regs[EC_BQ25890_REG06_VREG] == 0x2AU && m.regs[EC_BQ25890_REG04_ICHG] == 0x10U);
    assert(st.charge_cap_mv == 4000U && st.charge_cap_ma == 1024U);
    /* POR recovery repairs cleared BATLOWV AND preserves active conservative 4000 mV / 1024 mA limit. */
    m.regs[EC_BQ25890_REG04_ICHG] = 0x20U;
    m.regs[EC_BQ25890_REG06_VREG] = 0x5CU; /* BATLOWV cleared */
    m.regs[EC_BQ25890_REG07_WDOG] = 0x9DU;
    assert(ec_charger_configure_4160_and_nowdog(&st) == EC_RC_OK);
    assert(m.regs[EC_BQ25890_REG06_VREG] == 0x2AU && m.regs[EC_BQ25890_REG04_ICHG] == 0x10U);
    assert(m.regs[EC_BQ25890_REG07_WDOG] == 0x8DU);
    /* Partial failure during limit update (REG06 written, REG04 fails) must fail closed. */
    m.fail_reg04 = true;
    m.ce_n = false;
    assert(ec_charger_apply_conservative_limit(&st, 4160U, 2048U) == EC_RC_ERR_IO);
    assert(!st.chg_regs_verified && st.chg_ce_n && m.ce_n);
    m.fail_reg04 = false;
    /* P3-3: REG06 write failure must also fail closed and inhibit charging. */
    assert(ec_charger_configure_4160_and_nowdog(&st) == EC_RC_OK);
    st.chg_ce_n = false;
    m.fail_reg06 = true;
    m.ce_n = false;
    assert(ec_charger_apply_conservative_limit(&st, 4160U, 2048U) == EC_RC_ERR_IO);
    assert(!st.chg_regs_verified && st.chg_ce_n && m.ce_n);
    m.fail_reg06 = false;

    /* 8. OPEM encode/decode + interval/late watchdog (1 try / 60s) + last_good_slot + NOR relock. */
    ec_opem_record_t wd = {
        .sequence = 1U, .active_slot = 0U, .tries_remaining = 3U,
        .boot_ok = 0U, .min_rollback_counter = 2U, .last_good_slot = 1U,
    };
    uint8_t raw[EC_OPEM_RECORD_SIZE];
    ec_opem_encode(&wd, raw);
    ec_opem_record_t dec;
    assert(ec_opem_decode(raw, &dec) == EC_RC_OK && dec.min_rollback_counter == 2U);
    raw[4] ^= 0x01U;
    assert(ec_opem_decode(raw, &dec) != EC_RC_OK);
    bool fb = false;
    uint32_t win = 0U;
    /* Late tick at 600s + rapid polls consume ONLY 1 try total! */
    assert(ec_boot_watchdog_tick(&wd, 600000U, &win, &fb) == EC_RC_OK && !fb && wd.tries_remaining == 2U && wd.sequence == 2U);
    assert(ec_boot_watchdog_tick(&wd, 600001U, &win, &fb) == EC_RC_OK && !fb && wd.tries_remaining == 2U && wd.sequence == 2U);
    assert(ec_boot_watchdog_tick(&wd, 600002U, &win, &fb) == EC_RC_OK && !fb && wd.tries_remaining == 2U && wd.sequence == 2U);
    assert(ec_boot_watchdog_tick(&wd, 660002U, &win, &fb) == EC_RC_OK && !fb && wd.tries_remaining == 1U && wd.sequence == 3U);
    assert(ec_boot_watchdog_tick(&wd, 720002U, &win, &fb) == EC_RC_OK && fb && wd.active_slot == 1U && wd.sequence == 4U);
    uint32_t floor = 0;
    assert(ec_tropic_rem_to_floor(100U, 98U, &floor) == EC_RC_OK && floor == 3U);
    assert(ec_boot_relock_nor_and_wp(&hal) == EC_RC_OK &&
           m.nor_bp == 0x04U && m.nor_tb_bottom && m.nor_srp_lock && m.nor_wp_low);

    /* 9. OPBN pack/verify + tamper + bad sig + wrong slot + rollback floor. */
    uint8_t key[32];
    ec_sha256((const uint8_t *)"op-test-rot-key", 15U, key);
    const uint8_t payload[] = "bootloader-slot-a";
    const size_t psz = sizeof(payload) - 1U;
    uint8_t region[EC_OPBN_HEADER_SIZE + sizeof(payload)];
    memset(region, 0, sizeof(region));
    /* Header LE fields: magic, version=1, slot=0, rbc=5, psz, flags=0, sha256, sig */
    region[0] = 0x4FU; region[1] = 0x50U; region[2] = 0x42U; region[3] = 0x4EU;
    region[4] = 1U; /* version */
    region[8] = 0U; /* slot */
    region[12] = 5U; /* rollback counter */
    region[16] = (uint8_t)psz; /* payload_size */
    region[20] = EC_FLAG_NORMAL; /* flags */
    ec_sha256(payload, psz, &region[24]);
    uint8_t sig_in0[88], sig_in1[89];
    memcpy(sig_in0, key, 32U);
    memcpy(&sig_in0[32], region, 56U);
    ec_sha256(sig_in0, sizeof(sig_in0), &region[56]);
    memcpy(sig_in1, key, 32U);
    sig_in1[32] = 0x01U;
    memcpy(&sig_in1[33], region, 56U);
    ec_sha256(sig_in1, sizeof(sig_in1), &region[88]);
    memcpy(&region[EC_OPBN_HEADER_SIZE], payload, psz);

    size_t rsz = EC_OPBN_HEADER_SIZE + psz;
#ifdef CONFIG_OPENPHONE_EC_BRINGUP_MOCK_ROT
    assert(ec_boot_verify_opbn(region, rsz, 0U, EC_FLAG_NORMAL, 5U, key) == EC_RC_OK);
    assert(ec_boot_verify_opbn(region, rsz, 1U, EC_FLAG_NORMAL, 5U, key) == EC_RC_ERR_FORMAT);
    assert(ec_boot_verify_opbn(region, rsz, 0U, EC_FLAG_NORMAL, 6U, key) == EC_RC_ERR_ROLLBACK);
    region[120] = 0xAAU;
    assert(ec_boot_verify_opbn(region, rsz, 0U, EC_FLAG_NORMAL, 5U, key) == EC_RC_ERR_FORMAT);
    region[120] = 0x00U;
    region[EC_OPBN_HEADER_SIZE] ^= 0x01U;
    assert(ec_boot_verify_opbn(region, rsz, 0U, EC_FLAG_NORMAL, 5U, key) == EC_RC_ERR_HASH);
    region[EC_OPBN_HEADER_SIZE] ^= 0x01U;
    region[56] ^= 0x01U;
    assert(ec_boot_verify_opbn(region, rsz, 0U, EC_FLAG_NORMAL, 5U, key) == EC_RC_ERR_SIG);
    printf("[PASS] test_ec (mock-rot): all safety, protocol, boot, and sha256 checks passed\n");
#else
    assert(ec_boot_verify_opbn(region, rsz, 0U, EC_FLAG_NORMAL, 5U, key) == EC_RC_ERR_SIG);
    printf("[PASS] test_ec (prod fail-closed): mock-signed image rejected with EC_RC_ERR_SIG\n");
#endif
    return 0;
}
