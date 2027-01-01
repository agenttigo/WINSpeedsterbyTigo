#!/usr/bin/env bash
set -euo pipefail

AUTO_CONFIRM=0
KEEP_DRAFT=0
ARGS=()
for arg in "$@"; do
  case "$arg" in
    --yes) AUTO_CONFIRM=1 ;;
    --keep-draft) KEEP_DRAFT=1 ;;
    *) ARGS+=("$arg") ;;
  esac
done

if [ "${#ARGS[@]}" -lt 1 ] || [ "${#ARGS[@]}" -gt 2 ]; then
  echo "Usage: $0 <tag> [private_key_path] [--yes] [--keep-draft] (or set WS_SIGNING_KEY)" >&2
  exit 2
fi

TAG="${ARGS[0]}"
KEY_PATH="${ARGS[1]:-${WS_SIGNING_KEY:-}}"
if [ -z "$KEY_PATH" ]; then
  echo "Usage: $0 <tag> <private_key_path> [--yes] [--keep-draft]" >&2
  echo "Or set WS_SIGNING_KEY=/path/to/key" >&2
  exit 2
fi
REPO="agenttigo/WINSpeedsterbyTigo"

if ! [[ "$TAG" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "Error: tag must match vX.Y.Z (got: $TAG)" >&2
  exit 2
fi

if [ ! -f "$KEY_PATH" ] || [ -L "$KEY_PATH" ]; then
  echo "Error: private key file not found or is a symlink: $KEY_PATH" >&2
  exit 1
fi

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd -P)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd -P)"
KEY_REAL="$(cd "$(dirname "$KEY_PATH")" && pwd -P)/$(basename "$KEY_PATH")"

case "$KEY_REAL" in
  "$REPO_ROOT"/*)
    echo "Error: refusing to use a private key located inside the git repository." >&2
    exit 1
    ;;
esac

PUBKEY_HEX="$(awk '
  /RELEASE_SIGNING_PUBLIC_KEY_HEX/ { found=1 }
  found && match($0, /[0-9a-f]{64}/) { print substr($0, RSTART, RLENGTH); exit }
' "$REPO_ROOT/src-tauri/src/updater.rs")"
if [ -z "$PUBKEY_HEX" ]; then
  echo "Error: could not extract embedded public key hex from src-tauri/src/updater.rs." >&2
  exit 1
fi

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

echo "Downloading release assets for $TAG..."
IS_DRAFT="$(gh release view "$TAG" --repo "$REPO" --json isDraft --jq '.isDraft')"
gh release download "$TAG" --repo "$REPO" -D "$TMP"

if [ ! -f "$TMP/SHA256SUMS.txt" ]; then
  echo "Error: SHA256SUMS.txt is missing from release $TAG." >&2
  exit 1
fi

if [ -f "$TMP/SHA256SUMS.txt.sig" ] && [ "$AUTO_CONFIRM" -ne 1 ]; then
  echo "Warning: SHA256SUMS.txt.sig already exists on release $TAG." >&2
  read -r -p "Overwrite existing signature? [y/N] " REPLY_OV
  if ! [[ "$REPLY_OV" =~ ^[Yy]$ ]]; then
    echo "Aborted."
    exit 1
  fi
fi

echo "Verifying SHA-256 checksums against downloaded binaries..."
# Strip CRLF only for sha256sum -c; keep original SHA256SUMS.txt bytes untouched for attestation and signing.
tr -d '\r' < "$TMP/SHA256SUMS.txt" > "$TMP/.verify.sums"
if command -v sha256sum >/dev/null 2>&1; then
  (cd "$TMP" && sha256sum -c .verify.sums)
else
  (cd "$TMP" && shasum -a 256 -c .verify.sums)
fi
rm -f "$TMP/.verify.sums"

echo "Verifying GitHub Build Provenance Attestations for $TAG..."
for f in "$TMP"/*; do
  base="$(basename "$f")"
  case "$base" in
    SHA256SUMS.txt.sig) continue ;;
    *)
      gh attestation verify "$f" --repo "$REPO" --source-ref "refs/tags/$TAG"
      ;;
  esac
done

echo ""
echo "Manifest to sign ($TAG/SHA256SUMS.txt):"
cat "$TMP/SHA256SUMS.txt"
echo ""

if [ "$AUTO_CONFIRM" -ne 1 ]; then
  if [ "$IS_DRAFT" = "true" ] && [ "$KEEP_DRAFT" -ne 1 ]; then
    PROMPT="Sign, upload SHA256SUMS.txt.sig, and publish draft release $TAG? [y/N] "
  else
    PROMPT="Sign and upload SHA256SUMS.txt.sig for $TAG? [y/N] "
  fi
  read -r -p "$PROMPT" REPLY
  if ! [[ "$REPLY" =~ ^[Yy]$ ]]; then
    echo "Aborted."
    exit 1
  fi
fi

SIG_OUT="$TMP/SHA256SUMS.txt.sig.new"
cargo run --manifest-path "$REPO_ROOT/Cargo.toml" -p ws-sign --locked -- sign \
  --key "$KEY_REAL" \
  --in "$TMP/SHA256SUMS.txt" \
  --out "$SIG_OUT"

cargo run --manifest-path "$REPO_ROOT/Cargo.toml" -p ws-sign --locked -- verify \
  --pubkey "$PUBKEY_HEX" \
  --in "$TMP/SHA256SUMS.txt" \
  --sig "$SIG_OUT"

mv "$SIG_OUT" "$TMP/SHA256SUMS.txt.sig"
gh release upload "$TAG" "$TMP/SHA256SUMS.txt.sig" --repo "$REPO" --clobber
gh release view "$TAG" --repo "$REPO" --json assets --jq '.assets[].name' | grep -qx 'SHA256SUMS.txt.sig' || {
  echo "Error: SHA256SUMS.txt.sig was not confirmed on release $TAG." >&2
  exit 1
}

if [ "$IS_DRAFT" = "true" ] && [ "$KEEP_DRAFT" -ne 1 ]; then
  gh release edit "$TAG" --repo "$REPO" --draft=false
  echo "Published signed release $TAG."
else
  echo "Signed, verified, and uploaded SHA256SUMS.txt.sig for $TAG."
fi
