#!/usr/bin/env bash
set -euo pipefail

if [[ $# != 5 ]]; then
  echo 'Usage: bash workbench-pxe-server.sh INTERFACE LAN_IPV4 OPTIPLEX_MAC PREPARED_DIRECTORY SNPONLY_EFI' >&2
  exit 2
fi
nic=$1
address=$2
mac=$3
assets=$(realpath -- "$4")
loader=$(realpath -- "$5")
[[ $nic =~ ^[A-Za-z0-9_.-]+$ && $mac =~ ^([[:xdigit:]]{2}:){5}[[:xdigit:]]{2}$ ]]
command -v dnsmasq >/dev/null
prefix=$(ip -4 -o addr show dev "$nic" | awk -v addr="$address" 'split($4,a,"/") && a[1]==addr {print $4; exit}')
netmask=$(python3 -c 'import ipaddress, sys; print(ipaddress.IPv4Interface(sys.argv[1]).netmask)' "$prefix")
url="http://$address:8080"
for file in boot.ipxe vmlinuz initrd ubuntu.iso meta-data user-data workbench.tar.gz; do
  test -s "$assets/$file" || { echo "Missing prepared file: $file" >&2; exit 1; }
done
grep -Fq "kernel $url/vmlinuz " "$assets/boot.ipxe" || {
  echo "Prepare the installer with BASE_URL=$url before starting this server." >&2
  exit 1
}
sudo -v
runtime=$(mktemp -d)
chmod 755 "$runtime"
trap 'if [[ -n ${dns_pid:-} ]]; then sudo kill "$dns_pid" 2>/dev/null || true; fi; if [[ -n ${http_pid:-} ]]; then kill "$http_pid" 2>/dev/null || true; fi; rm -f -- "$runtime/snponly.efi" "$runtime/dnsmasq.conf"; rmdir -- "$runtime"' EXIT
install -m 644 "$loader" "$runtime/snponly.efi"
# ProxyDHCP chainloading pattern from the iPXE project, https://ipxe.org/appnote/proxydhcp
cat > "$runtime/dnsmasq.conf" <<EOF
port=0
interface=$nic
bind-interfaces
dhcp-range=$address,proxy,$netmask
dhcp-host=$mac,set:optiplex
dhcp-ignore=tag:!optiplex
dhcp-no-override
dhcp-option=vendor:PXEClient,6,2b
dhcp-userclass=set:ipxe,iPXE
pxe-service=tag:!ipxe,BC_EFI,WorkBench Ubuntu,snponly.efi,$address
pxe-service=tag:!ipxe,X86-64_EFI,WorkBench Ubuntu,snponly.efi,$address
dhcp-boot=tag:ipxe,$url/boot.ipxe,,$address
enable-tftp
tftp-root=$runtime
log-dhcp
EOF
sudo dnsmasq --test --conf-file="$runtime/dnsmasq.conf"
python3 -m http.server 8080 --bind "$address" --directory "$assets" &
http_pid=$!
curl --fail --silent --retry 4 --retry-connrefused "$url/boot.ipxe" >/dev/null
kill -0 "$http_pid"
echo "Serving WorkBench Ubuntu for $mac at $url. Press Ctrl+C to stop."
if [[ ${HYPERBRIDGE_PXE_MANAGED:-} == 1 ]]; then
  dnsmasq --keep-in-foreground --conf-file="$runtime/dnsmasq.conf" &
  dns_pid=$!
  while kill -0 "$dns_pid" 2>/dev/null && kill -0 "$http_pid" 2>/dev/null; do
    if read -r -t 1; then break; else
      [[ $? -gt 128 ]] || break
    fi
  done
else
  sudo dnsmasq --keep-in-foreground --conf-file="$runtime/dnsmasq.conf"
fi
