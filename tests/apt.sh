#!/usr/bin/env bash
# Run on a Debian-family build host without touching system sources or installing software.
set -euo pipefail
site=$(realpath "$1")
(cd "$site" && sha256sum -c SHA256SUMS)
gpgv --keyring "$site/hydradek.gpg" "$site/SHA256SUMS.asc" "$site/SHA256SUMS"
gpgv --keyring "$site/hydradek.gpg" "$site/dists/stable/InRelease"
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
cd "$tmp"
dpkg-deb -x "$site/hydradek-archive-keyring.deb" bootstrap
cmp "$site/hydradek.gpg" bootstrap/usr/share/keyrings/hydradek.gpg
grep -Fx 'Signed-By: /usr/share/keyrings/hydradek.gpg' bootstrap/etc/apt/sources.list.d/hydradek.sources
test "$(find bootstrap -type f | wc -l)" -eq 3
sed -e "s|^URIs: .*|URIs: file:$site|" -e "s|/usr/share/keyrings/|$tmp/bootstrap/usr/share/keyrings/|" \
    bootstrap/etc/apt/sources.list.d/hydradek.sources > hydradek.sources
mkdir -p lists/partial cache/archives/partial
touch status
opts=(-o "Dir::Etc::SourceList=$tmp/hydradek.sources" -o Dir::Etc::SourceParts=-
      -o "Dir::Etc::PreferencesParts=$tmp/bootstrap/etc/apt/preferences.d"
      -o "Dir::State::Lists=$tmp/lists" -o "Dir::State::status=$tmp/status" -o "Dir::Cache=$tmp/cache"
      -o APT::Update::Error-Mode=any)
apt-get "${opts[@]}" update
apt-get "${opts[@]}" download hydradek
cmp hydradek_*_amd64.deb "$site"/pool/main/h/hydradek/hydradek_*_amd64.deb
dpkg-deb -x hydradek_*_amd64.deb extracted
PATH="$tmp/extracted/usr/bin:$PATH" hdek --version
test -x extracted/usr/bin/hdek-setup
test -x extracted/usr/bin/hdek-voice
