#!/bin/sh
# Check that the app's String Catalog holds every string the app's code shows a person, and
# nothing the code no longer shows. The compiler lists the strings when it builds the app, so
# build it first.
# Usage: scripts/check-strings.sh path/to/DerivedData
set -eu

derived=${1:?"usage: check-strings.sh path/to/DerivedData"}
catalog="$(dirname "$0")/../App/Riffle/Localizable.xcstrings"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

set --
for file in $(find "$derived/Build/Intermediates.noindex" -path '*/Riffle.build/Objects-normal/*' -name '*.stringsdata'); do
    set -- "$@" --stringsdata "$file"
done
if [ "$#" -eq 0 ]; then
    echo "No list of strings was found under $derived. Build the app first."
    exit 1
fi

echo "Comparing the catalog with the strings the build lists ($(($# / 2)) files)."
cp "$catalog" "$work/Localizable.xcstrings"
xcrun xcstringstool sync "$work/Localizable.xcstrings" "$@"
if ! diff -u "$catalog" "$work/Localizable.xcstrings"; then
    echo "The catalog is out of step with the code. Lines marked + are strings to add; a string marked stale is no longer shown."
    echo "Open the app in Xcode and build it to bring the catalog up to date, then write any plural forms it needs."
    exit 1
fi
echo "Every string the app shows is in the catalog."
