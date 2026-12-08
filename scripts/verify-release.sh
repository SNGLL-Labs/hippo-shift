#!/usr/bin/env bash
#
# Verify a Hippo Shift release using Sigstore Cosign and SHA-256.
# Works on Linux and macOS.
#
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: verify-release.sh --identity IDENTITY [options]

Options:
  --identity VALUE   Exact signer identity, e.g.
                     https://github.com/SNGLL-Labs/hippo-shift/.github/workflows/preview-builds.yml@refs/tags/v0.1.0-unsigned.3
  --issuer VALUE     OIDC issuer (default: https://token.actions.githubusercontent.com)
  --dir PATH         Directory containing the downloaded release files (default: .)
  -h, --help         Show this help

The signature is verified before any SHA-256 checks. A release is not trusted
until the Cosign identity and issuer match the values documented for that release.
EOF
}

identity=""
issuer="https://token.actions.githubusercontent.com"
release_dir="."

while [[ $# -gt 0 ]]; do
  case "$1" in
    --identity)
      identity="${2:-}"
      shift 2
      ;;
    --issuer)
      issuer="${2:-}"
      shift 2
      ;;
    --dir)
      release_dir="${2:-}"
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "error: unknown argument: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

if [[ -z "$identity" ]]; then
  echo "error: --identity is required; use the exact workflow/ref that signed this release." >&2
  usage >&2
  exit 2
fi

if ! command -v cosign >/dev/null 2>&1; then
  echo "error: cosign is not installed." >&2
  echo "See https://docs.sigstore.dev/cosign/system_config/installation/" >&2
  exit 2
fi

manifest="$release_dir/SHA256SUMS"
bundle="$release_dir/SHA256SUMS.sigstore.json"

if [[ ! -f "$manifest" ]]; then
  echo "error: missing $manifest" >&2
  exit 1
fi
if [[ ! -f "$bundle" ]]; then
  echo "error: missing $bundle" >&2
  exit 1
fi

echo "Verifying Sigstore signature for identity:"
echo "  $identity"
cosign verify-blob \
  "$manifest" \
  --bundle "$bundle" \
  --certificate-identity "$identity" \
  --certificate-oidc-issuer "$issuer"

echo "Signature valid. Verifying SHA-256 hashes..."
if command -v sha256sum >/dev/null 2>&1; then
  (
    cd "$release_dir"
    sha256sum --check SHA256SUMS
  )
elif command -v shasum >/dev/null 2>&1; then
  (
    cd "$release_dir"
    shasum -a 256 -c SHA256SUMS
  )
else
  echo "error: neither sha256sum nor shasum is available." >&2
  exit 2
fi

echo "Release verified: signature identity is valid and every listed artifact matches."
