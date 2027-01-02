#!/bin/sh
# Builds what a release publishes, in dist/ (spec: docs/specs/ready-download.md).
set -eu

if [ -n "${ODISEUS_SELF_URL+x}${ODISEUS_SELF_KEYS+x}" ]; then
    echo "Unset ODISEUS_SELF_URL and ODISEUS_SELF_KEYS before building a release." >&2
    exit 1
fi

cd "$(dirname "$0")/.."
cargo build --release --locked
version=$(target/release/odiseus --version | cut -d' ' -f2)
rm -rf dist
mkdir dist
tar -czf dist/odiseus-linux-amd64.tar.gz --owner=0 --group=0 \
    -C "$PWD/target/release" odiseus -C "$PWD" LICENSE
sha256=$(sha256sum dist/odiseus-linux-amd64.tar.gz | cut -d' ' -f1)
sed -e "s/@VERSION@/$version/g" -e "s/@SHA256@/$sha256/g" scripts/install.sh.in > dist/install.sh
sh -n dist/install.sh
echo "$version"
