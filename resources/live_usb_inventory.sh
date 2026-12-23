#!/bin/bash
# Live physical USB inventory for the Settings listener. Unlike XAPI PUSB,
# this includes USB storage devices that XCP-ng intentionally filters out.
set -eu
clean() { printf '%s' "$1" | tr '\t\r\n' '   '; }
seen_blocks=''
for node in /sys/bus/usb/devices/*-*; do
  [ -d "$node" ] || continue
  name=${node##*/}
  case "$name" in *:*) continue;; esac
  [ -r "$node/idVendor" ] || continue
  vendor_id=$(cat "$node/idVendor")
  product_id=$(cat "$node/idProduct")
  vendor=$(cat "$node/manufacturer" 2>/dev/null || true)
  product=$(cat "$node/product" 2>/dev/null || true)
  serial=$(cat "$node/serial" 2>/dev/null || true)
  real_node=$(readlink -f "$node")
  block=$(find "$real_node" -maxdepth 8 -type d -path '*/block/*' -printf '%f\n' 2>/dev/null | head -n 1 || true)
  if [ -n "$block" ] && [ -b "/dev/$block" ]; then
    seen_blocks="$seen_blocks $block "
    model=$(lsblk -dn -o MODEL "/dev/$block" 2>/dev/null | sed 's/[[:space:]]*$//' || true)
    [ -z "$model" ] || product=$model
  fi
  [ -n "$vendor" ] || vendor=$vendor_id
  if [ -z "$product" ]; then
    usb_name=$(lsusb -d "$vendor_id:$product_id" 2>/dev/null | sed -E 's/^.*ID [0-9a-fA-F]{4}:[0-9a-fA-F]{4}[[:space:]]*//' | head -n 1 || true)
    product=${usb_name:-$vendor_id:$product_id}
  fi
  path=$(basename "$node")
  speed=$(cat "$node/speed" 2>/dev/null || printf 0)
  controller=$(readlink -f "$node" | grep -oE '[0-9a-f]{4}:[0-9a-f]{2}:[0-9a-f]{2}\.[0-7]' | tail -n 1 || true)
  identity=${serial:-$vendor_id:$product_id}
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\tEND\n' "$(clean "$identity")" "$(clean "$vendor")" "$(clean "$product")" "$(clean "$serial")" "$(clean "$path")" "$(clean "$speed")" "$(clean "$controller")"
done

# XCP-ng can expose a USB hard drive through the SCSI/block layer while omitting
# useful product data from its PUSB inventory. Reconcile host-visible USB disks
# here so devices such as BUFFALO external drives remain available to the live
# port listener. Devices already emitted above are skipped.
for block_node in /sys/class/block/sd*; do
  [ -e "$block_node" ] || continue
  [ ! -e "$block_node/partition" ] || continue
  block=${block_node##*/}
  case "$seen_blocks" in *" $block "*) continue;; esac
  real_block=$(readlink -f "$block_node")
  printf '%s' "$real_block" | grep -q '/usb[0-9]*/' || continue

  usb_node=''
  cursor=$(dirname "$real_block")
  while [ "$cursor" != / ] && [ -n "$cursor" ]; do
    if [ -r "$cursor/idVendor" ] && [ -r "$cursor/idProduct" ]; then usb_node=$cursor; break; fi
    cursor=$(dirname "$cursor")
  done

  vendor=$(cat "$real_block/device/vendor" 2>/dev/null | sed 's/^[[:space:]]*//;s/[[:space:]]*$//' || true)
  product=$(cat "$real_block/device/model" 2>/dev/null | sed 's/^[[:space:]]*//;s/[[:space:]]*$//' || true)
  serial=$(udevadm info --query=property --path="$block_node" 2>/dev/null | sed -n 's/^ID_SERIAL_SHORT=//p' | head -n 1 || true)
  [ -n "$serial" ] || serial=$(cat "$real_block/device/serial" 2>/dev/null | sed 's/^[[:space:]]*//;s/[[:space:]]*$//' || true)
  size_bytes=$(lsblk -bdn -o SIZE "/dev/$block" 2>/dev/null | tr -d '[:space:]' || true)
  size_label=''
  if [ -n "$size_bytes" ]; then size_label=$(awk -v b="$size_bytes" 'BEGIN {printf "%.0f GB", b/1000/1000/1000}'); fi
  [ -n "$vendor" ] || vendor='USB storage'
  [ -n "$product" ] || product="$block"
  [ -z "$size_label" ] || product="$product ($size_label)"
  path=${usb_node##*/}
  [ -n "$path" ] || path=$block
  speed=0
  [ -z "$usb_node" ] || speed=$(cat "$usb_node/speed" 2>/dev/null || printf 0)
  controller=$(printf '%s' "$real_block" | grep -oE '[0-9a-f]{4}:[0-9a-f]{2}:[0-9a-f]{2}\.[0-7]' | tail -n 1 || true)
  identity=${serial:-block:$block}
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\tEND\n' "$(clean "$identity")" "$(clean "$vendor")" "$(clean "$product")" "$(clean "$serial")" "$(clean "$path")" "$(clean "$speed")" "$(clean "$controller")"
done
