#!/usr/bin/env bash
# Cargo runner: flashes an ELF to the MKR WiFi 1010 through its SAM-BA bootloader over USB.
#
# Usage: scripts/flash.sh <elf>   (cargo run passes the ELF path)
# Env:   BOSSAC  path to bossac (default: the one shipped with the arduino:samd core)
set -euo pipefail

readonly ARDUINO_VID=2341
readonly BOOTLOADER_PID=0054
readonly WAIT_SECONDS=15

elf=${1:?usage: flash.sh <elf>}
bin="${elf}.bin"
bossac=${BOSSAC:-$(ls -d ~/.arduino15/packages/arduino/tools/bossac/*/bossac 2>/dev/null | sort -V | tail -1)}
[[ -x $bossac ]] || { echo "bossac not found; install arduino:samd or set BOSSAC" >&2; exit 1; }

# Prints the /dev path of the first ttyACM whose USB device matches vendor $1 and, if given, product $2.
find_port() {
    local tty dev
    for tty in /sys/class/tty/ttyACM*; do
        [[ -e $tty ]] || continue
        dev=$(readlink -f "$tty/device/..")
        [[ $(cat "$dev/idVendor" 2>/dev/null) == "$1" ]] || continue
        [[ -z ${2:-} || $(cat "$dev/idProduct" 2>/dev/null) == "$2" ]] || continue
        echo "/dev/${tty##*/}"
        return 0
    done
    return 1
}

llvm-objcopy -O binary "$elf" "$bin"

# A running app that speaks USB serial jumps to the bootloader when opened at 1200 baud.
if ! find_port "$ARDUINO_VID" "$BOOTLOADER_PID" >/dev/null; then
    if app_port=$(find_port "$ARDUINO_VID"); then
        stty -F "$app_port" 1200 2>/dev/null || true
    else
        echo "No USB serial from the app: double-tap the reset button now." >&2
    fi
fi

for ((i = 0; i < WAIT_SECONDS * 4; i++)); do
    port=$(find_port "$ARDUINO_VID" "$BOOTLOADER_PID") && break
    sleep 0.25
done
[[ -n ${port:-} ]] || { echo "Bootloader did not appear within ${WAIT_SECONDS}s." >&2; exit 1; }

# The Arduino build of bossac places the image at 0x2000 on its own.
"$bossac" -p "${port#/dev/}" -U true -i -e -w -v -R "$bin"
