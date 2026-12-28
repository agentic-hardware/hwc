#!/bin/sh
# Mount dm-verity root_a or root_b verified against signed FIT verity-roots.env.
set -eu
ROOT_DEV="${OPENPHONE_ROOT_DEV:-/dev/disk/by-partlabel/root_a}"
ROOT_HASH="${OPENPHONE_VERITY_ROOT_HASH:-}"
HASH_OFFSET="${OPENPHONE_VERITY_HASH_OFFSET:-}"
if [ -z "$ROOT_HASH" ] || [ -z "$HASH_OFFSET" ]; then
	echo "openphone-verity: missing signed root hash or offset" >&2
	exit 1
fi
exec veritysetup open "$ROOT_DEV" openphone_root "$ROOT_DEV" "$ROOT_HASH" --hash-offset="$HASH_OFFSET"
