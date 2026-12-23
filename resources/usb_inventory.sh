#!/bin/bash
# Inventory only: no attachment changes or guest power operations.
set -eu
target=${1:-}
hosts=$(xe host-list --minimal)
for host in ${hosts//,/ }; do xe pusb-scan host-uuid="$host" >/dev/null; done
devices=$(xe pusb-list --minimal)
clean() { printf '%s' "$1" | tr '\t\r\n' '   '; }
for device in ${devices//,/ }; do
  description=$(xe pusb-param-get uuid="$device" param-name=description)
  vendor=$(xe pusb-param-get uuid="$device" param-name=vendor-desc)
  product=$(xe pusb-param-get uuid="$device" param-name=product-desc)
  serial=$(xe pusb-param-get uuid="$device" param-name=serial)
  enabled=$(xe pusb-param-get uuid="$device" param-name=passthrough-enabled)
  path=$(xe pusb-param-get uuid="$device" param-name=path)
  speed=$(xe pusb-param-get uuid="$device" param-name=speed)
  controller=$(readlink -f "/sys/bus/usb/devices/$path" | grep -oE '[0-9a-f]{4}:[0-9a-f]{2}:[0-9a-f]{2}\.[0-7]' | tail -n 1)
  if [ -r "/sys/bus/usb/devices/$path/product" ]; then product=$(cat "/sys/bus/usb/devices/$path/product"); fi
  groups=$(xe usb-group-list PUSB-uuids="$device" --minimal)
  owner=''; owner_uuid=''; attached=false
  for group in ${groups//,/ }; do
    records=$(xe vusb-list usb-group-uuid="$group" --minimal)
    for record in ${records//,/ }; do
      vm=$(xe vusb-list uuid="$record" params=vm-uuid --minimal)
      [ -n "$vm" ] || { echo "Cannot resolve USB owner for $record" >&2; exit 1; }
      owner_uuid=$vm
      owner=$(xe vm-param-get uuid="$vm" param-name=name-label)
      live=$(xe vusb-param-get uuid="$record" param-name=currently-attached)
      if [ -z "$target" ] || [ "$target" = "$vm" ]; then [ "$live" != true ] || attached=true; fi
    done
  done
  # Terminal sentinel protects trailing empty fields from SSH output trimming.
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\tEND\n' "$device" "$(clean "$description")" "$(clean "$vendor")" "$(clean "$product")" "$(clean "$serial")" "$enabled" "$attached" "$(clean "$owner")" "$owner_uuid" "$path" "$speed" "$controller"
done
