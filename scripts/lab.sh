#!/usr/bin/env bash
# Builds a closed Linux network with three hosts and runs a command in it, such as the test of
# masscan with nmap. Nothing leaves the machine.
#
# Run a command in a network of its own, where a scan can send and nothing leaves this machine:
#
#   sudo env "PATH=$PATH" scripts/lab.sh COMMAND...
#
# Name every other variable the command needs in the same way: not every sudo knows -E.
#
# Two network namespaces are joined by one cable. The command runs in the first, 192.0.2.1; the second
# has the hosts 192.0.2.7, 192.0.2.8 and 192.0.2.9 and its name in WEAPON_LAB. Neither has another way
# out, and both are gone when the command ends. Linux only, as root.
set -euo pipefail

[ "$(uname)" = Linux ] || { echo "network namespaces need Linux" >&2; exit 1; }
[ "$(id -u)" = 0 ] || { echo "a network namespace is made by root; use sudo" >&2; exit 1; }
[ $# -gt 0 ] || { echo "usage: sudo $0 COMMAND..." >&2; exit 1; }

ours="weapon-$$-scans"
export WEAPON_LAB="weapon-$$-hosts"
gone() {
    ip netns del "$ours" 2>/dev/null || true
    ip netns del "$WEAPON_LAB" 2>/dev/null || true
}
trap gone EXIT
ip netns add "$ours"
ip netns add "$WEAPON_LAB"
ip link add scans netns "$ours" type veth peer name hosts netns "$WEAPON_LAB"
ip -n "$ours" address add 192.0.2.1/24 dev scans
for host in 7 8 9; do ip -n "$WEAPON_LAB" address add "192.0.2.$host/24" dev hosts; done
for link in lo scans; do ip -n "$ours" link set "$link" up; done
for link in lo hosts; do ip -n "$WEAPON_LAB" link set "$link" up; done
# masscan sends everything to a router. This one forwards nothing.
ip -n "$ours" route add default via 192.0.2.7
ip netns exec "$WEAPON_LAB" sysctl -qw net.ipv4.ip_forward=0
# What reaches each host is counted, so that a test sees a probe that made no connection.
for host in 7 8 9; do ip netns exec "$WEAPON_LAB" iptables -A INPUT -d "192.0.2.$host" -j ACCEPT; done
ip netns exec "$ours" "$@"
