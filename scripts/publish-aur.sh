#!/usr/bin/env bash
# Publishes packaging/aur/ (mchose-control-bin) to the Arch User Repository.
#
# Before publishing, packaging/aur/.SRCINFO is validated against PKGBUILD with
# `makepkg --printsrcinfo`; stale metadata or missing makepkg aborts the run.
#
# One-time setup:
#   1. Create an account at https://aur.archlinux.org/register
#   2. Add your SSH public key under https://aur.archlinux.org/account
#   3. Make sure `ssh -T aur@aur.archlinux.org` authenticates (it is normal for
#      the remote shell to close the connection after greeting you).
#
# Then run this script from the repository:
#   ./scripts/publish-aur.sh
#
# Validate packaging/aur/.SRCINFO locally without cloning or pushing:
#   ./scripts/publish-aur.sh --check
#
# After the first push, users can install with:
#   yay -S mchose-control-bin    # or: paru -S mchose-control-bin

set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
aur_src="$repo_root/packaging/aur"
pkgbase="mchose-control-bin"
check_only=0

usage() {
  cat <<'EOF'
Usage: scripts/publish-aur.sh [--check]

  --check   Validate packaging/aur/.SRCINFO against PKGBUILD and exit without
            accessing the AUR.
  -h, --help
            Show this help.
EOF
}

die() {
  echo "error: $*" >&2
  exit 1
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --check)
      check_only=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

for file in PKGBUILD .SRCINFO mchose-control.desktop; do
  if [[ ! -f "$aur_src/$file" ]]; then
    echo "Missing $aur_src/$file" >&2
    exit 1
  fi
done

tmp_dir="$(mktemp -d)" || die "could not create a temporary directory"
trap 'rm -rf "$tmp_dir"' EXIT

validate_srcinfo() {
  if ! command -v makepkg >/dev/null 2>&1; then
    cat >&2 <<'EOF'
error: makepkg is required to validate packaging/aur/.SRCINFO against PKGBUILD.
Install Arch Linux's base-devel package (which provides makepkg), or run inside
an Arch container with the repository mounted:
  docker run --rm -v "$PWD:/repo" -w /repo archlinux:base-devel \
    bash scripts/publish-aur.sh --check
EOF
    return 1
  fi

  local generated
  if ! generated="$(cd "$aur_src" && makepkg --printsrcinfo 2>"$tmp_dir/makepkg.log")"; then
    cat "$tmp_dir/makepkg.log" >&2
    echo "error: makepkg --printsrcinfo failed; cannot validate packaging/aur/.SRCINFO." >&2
    return 1
  fi
  if [[ -z "$generated" ]]; then
    echo "error: makepkg --printsrcinfo produced no output; cannot validate packaging/aur/.SRCINFO." >&2
    return 1
  fi

  if ! diff -u "$aur_src/.SRCINFO" <(printf '%s\n' "$generated") >"$tmp_dir/srcinfo.diff"; then
    cat "$tmp_dir/srcinfo.diff" >&2
    cat >&2 <<'EOF'
error: packaging/aur/.SRCINFO is out of date with packaging/aur/PKGBUILD.
Regenerate it on an Arch system with:
  (cd packaging/aur && makepkg --printsrcinfo > .SRCINFO)
EOF
    return 1
  fi
}

if ! validate_srcinfo; then
  exit 1
fi

if [[ "$check_only" -eq 1 ]]; then
  echo "packaging/aur/.SRCINFO matches packaging/aur/PKGBUILD."
  exit 0
fi

pkgver="$(sed -n "s/^pkgver=//p" "$aur_src/PKGBUILD")"
pkgrel="$(sed -n "s/^pkgrel=//p" "$aur_src/PKGBUILD")"
[[ -n "$pkgver" && -n "$pkgrel" ]] || die "could not read pkgver/pkgrel from $aur_src/PKGBUILD"

echo "==> Cloning AUR repository ssh://aur@aur.archlinux.org/${pkgbase}.git"
if ! git clone --quiet "ssh://aur@aur.archlinux.org/${pkgbase}.git" "$tmp_dir/repo" 2>"$tmp_dir/clone.log"; then
  cat "$tmp_dir/clone.log" >&2
  cat >&2 <<'EOF'

Could not access the AUR repository.
Make sure:
  1. You have an AUR account (https://aur.archlinux.org/register).
  2. Your SSH public key is added at https://aur.archlinux.org/account.
  3. Your SSH key is available (for example: ssh-add ~/.ssh/id_ed25519).
Try again once `ssh -T aur@aur.archlinux.org` greets you.
EOF
  exit 1
fi

cp "$aur_src/PKGBUILD" "$aur_src/.SRCINFO" "$aur_src/mchose-control.desktop" "$tmp_dir/repo/"

cd "$tmp_dir/repo"
git add PKGBUILD .SRCINFO mchose-control.desktop

if git diff --cached --quiet; then
  echo "AUR package ${pkgbase} is already up to date (${pkgver}-${pkgrel})."
  exit 0
fi

git commit -m "${pkgbase}: update to ${pkgver}-${pkgrel}"
git push origin HEAD:master
echo "Published ${pkgbase} ${pkgver}-${pkgrel} to the AUR."
