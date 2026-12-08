#!/usr/bin/env bash
#
# Generate SHA256SUMS for the installers attached to a GitHub release, sign it
# with Sigstore keyless OIDC, verify the result, and upload both files.
#
# This script is intended to run inside a trusted GitHub Actions job with:
#   permissions:
#     contents: write
#     id-token: write
#
# Required environment:
#   GH_TOKEN  GitHub token with contents:write for the release repository.
#
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: release-integrity.sh --tag TAG --repo OWNER/REPO --identity IDENTITY [options]

Options:
  --tag TAG          Release tag to sign
  --repo OWNER/REPO  GitHub repository that owns the release
  --identity VALUE   Exact Sigstore certificate identity for this workflow/ref
  --issuer VALUE     OIDC issuer (default: https://token.actions.githubusercontent.com)
  --dir PATH         Working directory for downloaded assets (default: release-assets)
  -h, --help         Show this help
EOF
}

tag=""
repo=""
identity=""
issuer="https://token.actions.githubusercontent.com"
work_dir="release-assets"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --tag)
      tag="${2:-}"
      shift 2
      ;;
    --repo)
      repo="${2:-}"
      shift 2
      ;;
    --identity)
      identity="${2:-}"
      shift 2
      ;;
    --issuer)
      issuer="${2:-}"
      shift 2
      ;;
    --dir)
      work_dir="${2:-}"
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

if [[ -z "$tag" || -z "$repo" || -z "$identity" ]]; then
  echo "error: --tag, --repo and --identity are required" >&2
  usage >&2
  exit 2
fi
if [[ -z "${GH_TOKEN:-}" ]]; then
  echo "error: GH_TOKEN is required" >&2
  exit 2
fi

for command in gh cosign find sha256sum sort; do
  if ! command -v "$command" >/dev/null 2>&1; then
    echo "error: required command not found: $command" >&2
    exit 2
  fi
done

mkdir -p "$work_dir"
gh release download "$tag" --repo "$repo" --dir "$work_dir" --clobber

# A previous run may have uploaded a manifest. It must never be part of the
# new hash set or be signed accidentally.
rm -f "$work_dir/SHA256SUMS" "$work_dir/SHA256SUMS.sigstore.json"

artifacts=()
while IFS= read -r -d '' file; do
  artifacts+=("$file")
done < <(
  find "$work_dir" -maxdepth 1 -type f \
    \( -name '*.exe' -o -name '*.msi' -o -name '*.dmg' -o -name '*.AppImage' \
       -o -name '*.deb' -o -name '*.rpm' -o -name '*.tar.gz' \) \
    -printf '%f\0' | LC_ALL=C sort -z
)

if [[ ${#artifacts[@]} -eq 0 ]]; then
  echo "error: no distributable installers found in $work_dir" >&2
  exit 1
fi

(
  cd "$work_dir"
  sha256sum -- "${artifacts[@]}" > SHA256SUMS
)

test -s "$work_dir/SHA256SUMS"
echo "Generated $work_dir/SHA256SUMS:"
cat "$work_dir/SHA256SUMS"

# Verify the manifest matches the downloaded files before signing it.
(
  cd "$work_dir"
  sha256sum --check SHA256SUMS
)

echo "Signing SHA256SUMS with Sigstore keyless OIDC..."
cosign sign-blob \
  --yes \
  --bundle "$work_dir/SHA256SUMS.sigstore.json" \
  "$work_dir/SHA256SUMS"

test -s "$work_dir/SHA256SUMS.sigstore.json"

echo "Verifying the generated signature..."
cosign verify-blob \
  "$work_dir/SHA256SUMS" \
  --bundle "$work_dir/SHA256SUMS.sigstore.json" \
  --certificate-identity "$identity" \
  --certificate-oidc-issuer "$issuer"

echo "Uploading SHA256SUMS and its Sigstore bundle..."
gh release upload "$tag" \
  "$work_dir/SHA256SUMS" \
  "$work_dir/SHA256SUMS.sigstore.json" \
  --repo "$repo" \
  --clobber

echo "Release integrity files uploaded for $tag"
