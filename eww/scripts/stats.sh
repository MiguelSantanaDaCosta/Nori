#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# CPU / RAM / disco / temperatura num JSON só (para o canvas).
read -r _ u1 n1 s1 i1 w1 q1 sq1 st1 _ < /proc/stat
sleep 0.5
read -r _ u2 n2 s2 i2 w2 q2 sq2 st2 _ < /proc/stat
t1=$((u1+n1+s1+i1+w1+q1+sq1+st1)); t2=$((u2+n2+s2+i2+w2+q2+sq2+st2))
dt=$((t2-t1)); di=$(((i2+w2)-(i1+w1)))
cpu=0; [ "$dt" -gt 0 ] && cpu=$((100*(dt-di)/dt))
ram=$(free | awk '/^Mem:/ {printf "%d", $3*100/$2}')
disk=$(df --output=pcent / 2>/dev/null | tail -n1 | tr -dc '0-9')
temp=0
for z in /sys/class/thermal/thermal_zone*/temp; do [ -r "$z" ] && { temp=$(( $(<"$z") / 1000 )); break; }; done
jq -cn --argjson cpu "${cpu:-0}" --argjson ram "${ram:-0}" --argjson disk "${disk:-0}" --argjson temp "${temp:-0}" '{cpu:$cpu,ram:$ram,disk:$disk,temp:$temp}'
