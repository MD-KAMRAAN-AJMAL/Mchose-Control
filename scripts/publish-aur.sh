#!/usr/bin/env bash
# Publishes packaging/aur/ (mchose-control-bin) to the Arch User Repository.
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
# After the first push, users can install with:
#   yay -S mchose-control-bin    # or: paru -S mchose-control-bin

set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
aur_src="$repo_root/packaging/aur"
pkgbase="mchose-control-bin"
pkgver="$(sed -n "s/^pkgver=//p" "$aur_src/PKGBUILD")"
pkgrel="$(sed -n "s/^pkgrel=//p" "$aur_src/PKGBUILD")"

for file in PKGBUILD .SRCINFO mchose-control.desktop; do
  if [[ ! -f "$aur_src/$file" ]]; then
    echo "Missing $aur_src/$file" >&2
    exit 1
  fi
done

tmp_dir="$(mktemp -d)"
trap 'rm -rf "$tmp_dir"' EXIT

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
