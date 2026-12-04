#!/bin/sh
# Check that a built Riffle.app can open no connection: none of its binaries links a
# networking library or imports a symbol that opens a socket or makes a request.
# Usage: scripts/check-no-network.sh path/to/Riffle.app
set -eu

app=${1:?"usage: check-no-network.sh path/to/Riffle.app"}
libraries='Network\.framework|CFNetwork\.framework|WebKit\.framework|MultipeerConnectivity|CloudKit'
symbols='URLSession|NSURLConnection|NSURLRequest|nw_connection|nw_listener|CFSocket|CFStream|CFHTTP|WKWebView|_socket$|_connect$|_getaddrinfo$|_sendto$|_recvfrom$'
failed=0
checked=0

for file in $(find "$app" -type f); do
    if file -b "$file" | grep -q 'Mach-O'; then
        checked=$((checked + 1))
        echo "Checking $(basename "$file")."
        if otool -L "$file" | grep -E "$libraries"; then
            echo "  It links a networking library."
            failed=1
        fi
        if nm -u "$file" 2>/dev/null | grep -E "$symbols"; then
            echo "  It imports a networking symbol."
            failed=1
        fi
    fi
done

if [ "$checked" -eq 0 ]; then
    echo "No binary was found in $app."
    exit 1
fi
if [ "$failed" -ne 0 ]; then
    echo "The app could open a connection."
    exit 1
fi
echo "No binary in the app links or imports anything that opens a connection ($checked checked)."
