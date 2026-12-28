# Locked Specifications — Proof-of-Concept Products

## 1. Product 1 — OpenPhone (Greenfield Open Sub-6 5G Smartphone)

| Track | Path | Baseline | Trust Scope | PO Status |
| :--- | :--- | :--- | :--- | :---: |
| **Track A** | `designs/track-a-som.toml` | Radxa CM5 `V2.21` (`RM120-D16E128R26`), `RK3588S`, `16 GB` RAM, `128 GB` eMMC | `BSP_POWER_THERMAL_ONLY` | **ZERO POs PLACED** |
| **Track B** | `designs/openphone-track-b/` | `6L` conventional FR-4 (`150 × 100 × 1.5975 mm`, `S/G/S/P/G/S`, UL 94 V-0, `100/100 µm`, `0.25/0.50 mm` drills); `STM32U585VIT6` (`52` signals, `13` EXTI, `I2C3` STOP2), `MIKROE-6559` (`TROPIC01`), BBM RoT SPI mux, `W25Q256JWEIM` (`QE=0`), `5 V / 9 V` USB-PD (`SMBJ24A`, `TPS259470ARPWR` + `BZT52C5V1S-7-F` `5.1 V` Zener on `EN/UVLO`, `TPD6S300ARUKR`, `50 V` cap), `BQ25890` (`4.160 V`, `WATCHDOG=00`), `TLV1702AIDGKR` (`<= 45 °C`), `M.2 3052` Full Sub-6 5G (USB-only, `U84` `SW1 AND PD5 -> U9.EN`, `U86` `SW1 AND U9.PG -> BB_PWR_GOOD_SW` gating USB2 `U95` + USB3 `U47`), Option A1 `U9`/`U10` `TPS552882` (`33.2 kΩ / 6.8 nF / 390 pF` + `470 µF` upstream bulk + `U10` `0.1%` `100 kΩ / 42.2 kΩ` → `4.0436 V` nom), `ES8316` | `BSP_POWER_THERMAL_ONLY` | **ZERO POs PLACED** (cap `$12,050.68`; proj. `$4,268.74`) |
| **Pocket EVT1** | `designs/openphone-pocket-evt1/` | `74.0 × 154.0 × 11.00 mm` nom (`11.45 <= 11.50 mm` max), `10L 2+6+2` HDI (`0.90 mm`), `RK3588S` + `TROPIC01` + `STM32U585VIT6` + Sub-6 5G LGA (`RG520N-NA` / `FE990A` alt), `4,636 mAh` Li-Po (`19.5% >= 10%` swell), `<= 3.2 W` (`<= 43 °C` skin) | Full EC-verified boot (`FSPI` free) | **UNFUNDED OPTION** |

- **Locked Sub-6 5G targets:** `SA + NSA`, `4×4 MIMO`, `n71` (`617–652 MHz`), `n77/n78` (`3300–4200 MHz`), `GNSS L1` (`1575.42 MHz`); BOM **`$580` target / `$690` max** (`qty 100` dist., cert NRE `$150k–$400k+` separate); SAR `1.6 W/kg (1 g)` / `2.0 W/kg (10 g)`.
- **Openness:** `dom_ap`/`dom_ec`/`dom_rot` `<= O1` (`O0` preferred); `dom_baseband`/`dom_wifi`/`dom_gnss` `<= O2` behind hardware kill switches (`<= 50 µA` off-state leakage) and zero baseband DMA; `O3`/`O4` blocked.

## 2. Product 2 — Reference USB-PD Isolated Sensor Hub (`INV-3` Generality Proof)

- **Path:** `designs/reference-usb-pd-sensor-hub/` (`4L` FR-4, `80 × 60 × 1.60 mm`, industrial non-phone controller).
- **Baseline:** `USB4105-GF-A` USB-C `5 V / 9 V` PD sink (`SMBJ24A` TVS, `0466005.NRHF` 5 A fuse, `TPS259470ARPWR` `28 V` eFuse + `BZT52C5V1S-7-F` `5.1 V` Zener, `TPD6S300ARUKR` CC/SBU OVP, `FUSB302BMPX`, `TS3USB221ARSER` default-open data gate), `TPS63802DLAR` `3.3 V` buck-boost, `TPS7A2018PDBVR` `1.8 V` AON LDO, `STM32U575RIT6` LQFP64 controller (`I2C3` wake, `IWDG <= 2 s`), `INA232BIDDFR` power monitor, firmware-gated isolated sensor bus (`HUB_SENSOR_PWR_EN` -> `TPS22918DBVR` load switch + `TCA9803DGKR` `I_off` isolator, held off in controller reset by a `10 kΩ` pull-down).
- **Zero hardware kill switches:** Only OpenPhone has them (5: baseband, Wi-Fi, microphone, camera, GNSS), required by `required_kill_switch_domains` in its `budget.toml`.
- **No battery charger, no baseband, no RF chain:** Exercises `hwc`'s optional `power_safety.toml` / `rf_chains` / `controller_config` generality directly.
