#!/usr/bin/env python3
"""Pure stdlib OPBN/OPEM A/B image builder & verifier matching firmware/openphone-ec/src/ec_boot.c."""

from __future__ import annotations

import hashlib
import hmac
import struct
import zlib

OPBN_MAGIC = b"OPBN"
OPBN_VERSION = 1
OPBN_HEADER_SIZE = 128
OPBN_STRUCT = struct.Struct("<4sIIIII32s64s8s")

OPEM_MAGIC = b"OPEM"
OPEM_RECORD_SIZE = 64
OPEM_STRUCT = struct.Struct("<4sIIIIIII32s")
MAX_TRIES = 3

FLAG_NORMAL = 0
FLAG_RECOVERY = 1
FLAG_IDB = 2


def mock_sign(key: bytes, hdr56: bytes) -> bytes:
    if len(key) != 32 or len(hdr56) != 56:
        raise ValueError("key must be 32 B and hdr56 must be 56 B")
    return hashlib.sha256(key + hdr56).digest() + hashlib.sha256(key + b"\x01" + hdr56).digest()


def pack_opbn(slot_id: int, rollback_counter: int, payload: bytes, flags: int, key: bytes) -> bytes:
    if slot_id not in (0, 1) or rollback_counter < 1 or not payload:
        raise ValueError("invalid OPBN arguments")
    digest = hashlib.sha256(payload).digest()
    hdr56 = struct.pack("<4sIIIII32s", OPBN_MAGIC, OPBN_VERSION, slot_id, rollback_counter, len(payload), flags, digest)
    sig = mock_sign(key, hdr56)
    header = OPBN_STRUCT.pack(OPBN_MAGIC, OPBN_VERSION, slot_id, rollback_counter, len(payload), flags, digest, sig, b"\x00" * 8)
    return header + payload


def verify_opbn(region: bytes, expected_slot: int, expected_flag: int, floor: int, key: bytes) -> bool:
    if len(region) < OPBN_HEADER_SIZE or floor < 1:
        return False
    magic, ver, slot, rbc, psz, flags, digest, sig, reserved = OPBN_STRUCT.unpack(region[:OPBN_HEADER_SIZE])
    if magic != OPBN_MAGIC or ver != OPBN_VERSION or slot != expected_slot or flags != expected_flag:
        return False
    if reserved != b"\x00" * 8:
        return False
    if rbc < floor or psz == 0 or psz > len(region) - OPBN_HEADER_SIZE:
        return False
    payload = region[OPBN_HEADER_SIZE : OPBN_HEADER_SIZE + psz]
    if not hmac.compare_digest(hashlib.sha256(payload).digest(), digest):
        return False
    return hmac.compare_digest(mock_sign(key, region[:56]), sig)


def encode_opem(sequence: int, active_slot: int, tries: int, boot_ok: int, floor: int, last_good: int) -> bytes:
    if active_slot not in (0, 1) or last_good not in (0, 1) or not (0 <= tries <= MAX_TRIES) or floor < 1:
        raise ValueError("invalid OPEM arguments")
    # bool is a subclass of int, so `True` would otherwise be packed as a valid flag.
    if isinstance(boot_ok, bool) or boot_ok not in (0, 1):
        raise ValueError("OPEM boot_ok must be the integer 0 or 1")
    body = struct.pack("<4sIIIIII", OPEM_MAGIC, sequence, active_slot, tries, boot_ok, floor, last_good)
    crc = zlib.crc32(body) & 0xFFFFFFFF
    body_crc = body + struct.pack("<I", crc)
    sha = hashlib.sha256(body_crc).digest()
    return body_crc + sha


def decode_opem(raw: bytes) -> dict[str, int] | None:
    if len(raw) != OPEM_RECORD_SIZE:
        return None
    magic, seq, slot, tries, boot_ok, floor, last_good, crc, sha = OPEM_STRUCT.unpack(raw)
    if magic != OPEM_MAGIC or slot not in (0, 1) or last_good not in (0, 1) or tries > MAX_TRIES or boot_ok not in (0, 1) or floor < 1:
        return None
    if (zlib.crc32(raw[:28]) & 0xFFFFFFFF) != crc:
        return None
    if not hmac.compare_digest(hashlib.sha256(raw[:32]).digest(), sha):
        return None
    return {
        "sequence": seq,
        "active_slot": slot,
        "tries_remaining": tries,
        "boot_ok": boot_ok,
        "min_rollback_counter": floor,
        "last_good_slot": last_good,
    }


def step_rollback(rec: dict[str, int]) -> dict[str, int]:
    nxt = dict(rec)
    if nxt["boot_ok"] == 1:
        return nxt
    if nxt["sequence"] >= 0xFFFFFFFF:
        raise ValueError("OPEM sequence overflow")
    nxt["sequence"] += 1
    if nxt["tries_remaining"] > 0:
        nxt["tries_remaining"] -= 1
    if nxt["tries_remaining"] == 0:
        lg = nxt["last_good_slot"]
        nxt["active_slot"] = lg if lg in (0, 1) and lg != nxt["active_slot"] else (1 - nxt["active_slot"])
        nxt["tries_remaining"] = MAX_TRIES
    return nxt
