.PHONY: all build test emit check spice cad ec-test sw-test oracle hygiene serve serve-pages pages pages-check

HWC := ./engine/target/debug/hwc
BLOOD := $(HOME)/.blood/bin/blood
# Make predefines CC, so `?=` would be ignored; override on the command line if needed.
CC := /usr/bin/cc
CFLAGS_HOST := -std=c11 -Wall -Wextra -Werror -fsanitize=address,undefined

EC_DIR := firmware/openphone-ec
HUB_DIR := firmware/sensor-hub-mcu
EC_SRCS := \
	$(EC_DIR)/src/ec_sha256.c \
	$(EC_DIR)/src/ec_i2c_timing.c \
	$(EC_DIR)/src/ec_protocol.c \
	$(EC_DIR)/src/ec_safety.c \
	$(EC_DIR)/src/ec_boot.c \
	$(EC_DIR)/tests/test_ec.c

all: build test emit check spice cad ec-test sw-test oracle hygiene

build:
	nix develop --command sh -c 'cargo fmt --manifest-path engine/Cargo.toml --check && cargo clippy --manifest-path engine/Cargo.toml --all-targets -- -D warnings && cargo build --manifest-path engine/Cargo.toml --offline'

test:
	nix develop --command cargo test --manifest-path engine/Cargo.toml --offline

emit: build
	$(HWC) emit designs/openphone-track-b --out build/openphone-track-b
	$(HWC) audit-kicad build/openphone-track-b/netlist.net
	for sch in build/openphone-track-b/schematic/*.kicad_sch; do $(HWC) audit-kicad "$$sch" || exit $$?; done
	$(HWC) emit designs/reference-usb-pd-sensor-hub --out build/reference-usb-pd-sensor-hub
	$(HWC) audit-kicad build/reference-usb-pd-sensor-hub/netlist.net
	for sch in build/reference-usb-pd-sensor-hub/schematic/*.kicad_sch; do $(HWC) audit-kicad "$$sch" || exit $$?; done

check: build
	$(HWC) check designs/openphone-track-b
	$(HWC) check designs/openphone-pocket-evt1
	$(HWC) check designs/reference-usb-pd-sensor-hub
	$(HWC) solve-pinmux designs/openphone-track-b
	$(HWC) solve-pinmux designs/reference-usb-pd-sensor-hub
	$(HWC) mutate designs/openphone-track-b --peer-design designs/reference-usb-pd-sensor-hub

spice: build
	$(HWC) spice designs/openphone-track-b --verify-controls
	$(HWC) spice designs/reference-usb-pd-sensor-hub --verify-controls

cad:
	sculta eval --scene --strict --critique --json designs/openphone-pocket-evt1/enclosure.sculta | python3 -c 'import json,re,sys,tomllib; d=json.load(sys.stdin); assert d["ok"] and not d["boolean_approximate"]; parts=d["parts"]; assert all(p["watertight"] and p["non_manifold_edges"]==0 for p in parts.values()); qs=re.findall(r"query:\s*clearance\(([^)]+)\):\s*(\S+)\s+min_dist=([0-9.-]+)", d["text"]); assert len(qs)>=9, len(qs); bad=[q for q in qs if q[1]!="CLEAR" or float(q[2])<0.15]; assert not bad, bad; m=tomllib.load(open("designs/openphone-pocket-evt1/mechanics.toml","rb")); mp={"U1":"ap_pmic_shield_can","U2":"rot_ec_block","U4":"baseband_lga_5g","CAM1":"rear_camera_module"}; [assert_ko for ko in m["keepouts_3d"] for pname in [mp[ko["refdes"]]] for bb in [parts[pname]["bbox_min"]+parts[pname]["bbox_max"]] for assert_ko in [None] if any(abs(a-b)>0.05 for a,b in zip(bb,ko["bbox_mm"])) and (_ for _ in ()).throw(AssertionError((ko,bb)))]; bz=parts["battery_pack"]["bbox_max"][2]-parts["battery_pack"]["bbox_min"][2]; assert abs(bz-m["battery_cavity"]["cell_nominal_z_mm"])<=0.05, bz; print("[PASS] cad:", len(parts), "parts WT=ok NM=0 approx=false clearances="+str(len(qs)), "keepouts=4/4")'

ec-test:
	mkdir -p build
	$(CC) $(CFLAGS_HOST) -DCONFIG_OPENPHONE_EC_BRINGUP_MOCK_ROT -I$(EC_DIR)/include $(EC_SRCS) -o build/test_ec_mock
	./build/test_ec_mock
	$(CC) $(CFLAGS_HOST) -I$(EC_DIR)/include $(EC_SRCS) -o build/test_ec_prod
	./build/test_ec_prod
	$(CC) $(CFLAGS_HOST) -I$(HUB_DIR)/include $(HUB_DIR)/tests/test_hub_pins.c -o build/test_hub_pins
	./build/test_hub_pins

sw-test:
	python3 -m unittest software/ab/test_ab.py

oracle: build
	cd tests/oracle && $(BLOOD) check && $(BLOOD) lint && $(BLOOD) test

hygiene: emit
	python3 scripts/check_hygiene.py
	python3 -m unittest scripts/test_validate_pages.py

serve: emit
	python3 viewer/server.py --host 127.0.0.1 --port 8765

serve-pages:
	@test -f build/site/index.html || $(MAKE) pages
	python3 -m http.server --bind 127.0.0.1 8766 --directory build/site

pages: build
	python3 viewer/export_static.py --out build/site

pages-check: pages
	python3 scripts/validate_pages.py --site build/site --expected-commit "$$(git rev-parse HEAD)"
