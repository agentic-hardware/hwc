#!/usr/bin/env python3
"""Unit tests for software/ab/ab_image.py."""

from __future__ import annotations

import hashlib
import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ab_image  # noqa: E402


class AbImageTests(unittest.TestCase):
    def setUp(self) -> None:
        self.key = hashlib.sha256(b"openphone-v2-test-key").digest()

    def test_flash_layout_non_overlapping(self) -> None:
        layout = json.loads((Path(__file__).resolve().parent / "flash_layout.json").read_text())
        nor = layout["nor_chip"]
        self.assertEqual(nor["mpn"], "W25Q256JWEIM")
        self.assertEqual(nor["qe_bit"], 0)
        cursor = 0
        for part in layout["partitions"]:
            self.assertEqual(part["offset"], cursor)
            self.assertEqual(part["size"] % nor["erase_block_bytes"], 0)
            cursor += part["size"]
        self.assertEqual(cursor, nor["capacity_bytes"])

    def test_opbn_pack_verify_and_tamper(self) -> None:
        img = ab_image.pack_opbn(0, 3, b"bootloader-slot-a", ab_image.FLAG_NORMAL, self.key)
        self.assertTrue(ab_image.verify_opbn(img, 0, ab_image.FLAG_NORMAL, 3, self.key))
        self.assertFalse(ab_image.verify_opbn(img, 0, ab_image.FLAG_NORMAL, 4, self.key))
        self.assertFalse(ab_image.verify_opbn(img, 1, ab_image.FLAG_NORMAL, 3, self.key))
        bad = bytearray(img)
        bad[-1] ^= 0x55
        self.assertFalse(ab_image.verify_opbn(bytes(bad), 0, ab_image.FLAG_NORMAL, 3, self.key))
        bad_rsv = bytearray(img)
        bad_rsv[120] = 0xAA
        self.assertFalse(ab_image.verify_opbn(bytes(bad_rsv), 0, ab_image.FLAG_NORMAL, 3, self.key))

    def test_opem_roundtrip_and_rollback(self) -> None:
        raw = ab_image.encode_opem(7, 0, 3, 0, 2, 1)
        dec = ab_image.decode_opem(raw)
        assert dec is not None
        self.assertEqual(dec["sequence"], 7)
        self.assertEqual(dec["active_slot"], 0)
        bad = bytearray(raw)
        bad[8] ^= 1
        self.assertIsNone(ab_image.decode_opem(bytes(bad)))
        st = dec
        for _ in range(3):
            st = ab_image.step_rollback(st)
        self.assertEqual(st["active_slot"], 1)
        self.assertEqual(st["tries_remaining"], 3)
        self.assertEqual(st["sequence"], 10)

    def test_opem_rejects_invalid_boot_ok(self) -> None:
        for good in (0, 1):
            dec = ab_image.decode_opem(ab_image.encode_opem(7, 0, 3, good, 2, 1))
            assert dec is not None
            self.assertEqual(dec["boot_ok"], good)
        for bad in (2, -1, 0xFFFFFFFF, True, False, None, "1"):
            with self.subTest(boot_ok=bad), self.assertRaises(ValueError):
                ab_image.encode_opem(7, 0, 3, bad, 2, 1)


if __name__ == "__main__":
    unittest.main()
