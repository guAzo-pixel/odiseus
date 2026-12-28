#!/usr/bin/env python3
"""Starts the trial image in a simulated computer, presses keys and shows what is on the screen.

Usage: drive.py <image> <folder of the disks> <uefi|bios> <memory in MB> <file:SERIAL:kind[:first]>... -- <step>...
A step is `see:words` (waits until they are on the screen), `not:words`, `keys:abc` (`\\n` is Enter, `<` Esc), `press:delete` (a key by
its name), `click:30,50` (hundredths of the screen), `gone:SERIAL`
(takes that disk out), `run:order` (inside, only in the trial image), `cable:off`, `cable:on`, `wait:seconds`, `ended:`
(it restarted), `serial:words` or `photo:name` (name.ppm). It ends with 1 if something is not seen.
"""
import json
import os
import re
import shutil
import signal
import socket
import subprocess
import sys
import time

image, folder, way, memory = sys.argv[1:5]
cut = sys.argv.index("--")
disks, steps = sys.argv[5:cut], sys.argv[cut + 1:]
os.chdir(folder)
args = ["qemu-system-x86_64", "-machine", "q35,smm=on", "-cpu", "max", "-smp", "3", "-m", memory, "-display", "none",
        "-device", "ich9-ahci,id=h", "-device", "qemu-xhci,id=x", "-no-reboot",
        "-device", "usb-tablet,bus=x.0", "-qmp", "unix:qmp,server,nowait", "-nic", "user,id=net", "-monitor", "unix:monitor,server,nowait", "-chardev", "socket,id=s,path=serial,server=on,wait=off,logfile=serial.log", "-serial", "chardev:s"]
if os.access("/dev/kvm", os.W_OK):
    args += ["-enable-kvm"]
else:
    # What it remembers of the programs it translates would take 1 GB more.
    args += ["-accel", "tcg,thread=multi,tb-size=256"]
if way == "uefi":
    shutil.copy("/usr/share/OVMF/OVMF_VARS_4M.ms.fd", "vars.fd")
    args += ["-global", "driver=cfi.pflash01,property=secure,value=on",
             "-drive", "if=pflash,format=raw,unit=0,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.ms.fd",
             "-drive", "if=pflash,format=raw,unit=1,file=vars.fd"]
if os.environ.get("STICK") != "no":
    args += ["-drive", f"if=none,id=u,format=raw,readonly=on,file={image}",
             "-device", "usb-storage,bus=x.0,drive=u,bootindex=0,serial=STICK,id=kSTICK"]
for n, disk in enumerate(disks):
    # `first` is the one the computer starts from.
    name, serial, kind, *first = disk.split(":")
    args += ["-drive", f"if=none,id=d{n},format=raw,cache=unsafe,discard=unmap,file={name}.disk"]
    args += ["-device", {
        "ssd": f"ide-hd,drive=d{n},bus=h.{n},rotation_rate=1",
        "hdd": f"ide-hd,drive=d{n},bus=h.{n},rotation_rate=7200",
        "nvme": f"nvme,drive=d{n}",
        "usb": f"usb-storage,bus=x.0,drive=d{n}",
    }[kind] + f",serial={serial},id=k{serial}" + (",bootindex=0" if first else "")]
for old in ("monitor", "qmp", "serial", "serial.log"):
    if os.path.exists(old):
        os.remove(old)
# Stopped from outside, it does not leave the computer on.
signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
computer = subprocess.Popen(args)
while not os.path.exists("monitor"):
    time.sleep(0.2)
monitor = socket.socket(socket.AF_UNIX)
monitor.connect("monitor")


def tell(order):
    monitor.sendall((order + "\n").encode())
    time.sleep(0.15)


def point(events):
    with socket.socket(socket.AF_UNIX) as qmp:
        qmp.connect("qmp")
        for order in ({"execute": "qmp_capabilities"}, {"execute": "input-send-event", "arguments": {"events": events}}):
            qmp.sendall(json.dumps(order).encode() + b"\n")
            time.sleep(0.1)


def screen():
    with open("serial.log", encoding="utf-8", errors="replace") as f:
        seen = re.findall(r"SCREEN (\d+)\n(.*?)\nSEEN", f.read().replace("\r", ""), re.S)
    if not seen:
        return ""
    wide, text = int(seen[-1][0]), seen[-1][1]
    return "\n".join(text[i:i + wide] for i in range(0, len(text), wide))


def flat(text):
    # What is written at the left, without the cuts of the lines.
    left = (line[(len(line) - 80) // 2:][:43].strip() for line in text.split("\n"))
    return " ".join(" ".join(left).split())


bad, clicked = 0, False
try:
    for step in steps:
        what, _, value = step.partition(":")
        if what in ("see", "not"):
            limit = time.time() + (int(os.environ.get("LIMIT", 240)) if what == "see" else 4)
            while time.time() < limit and value not in flat(screen()) and computer.poll() is None:
                time.sleep(0.5)
                if "quedado a medias" in flat(screen()) and "medias" not in value:
                    tell("sendkey 2")
                    time.sleep(3)
                    break
            if (value in flat(screen())) != (what == "see"):
                bad = 1
                print(f"BAD  {step}\n{screen()}")
                break
            if what == "see":
                # What is pressed before it can be read does not count, and painting takes some 3 seconds in here. The
                # first time there is an opening too.
                time.sleep(25 if value == "Soy Odiseus" else 5)
        elif what == "run":
            with socket.socket(socket.AF_UNIX) as serial:
                serial.connect("serial")
                serial.sendall(value.encode() + b"\n")
                time.sleep(1)
        elif what == "keys":
            for c in value.replace("\\n", "\n"):
                name = {"\n": "ret", "<": "esc", "-": "backspace", " ": "spc"}.get(c, c.lower())
                tell(f"sendkey {name}")
        elif what == "press":
            tell(f"sendkey {value}")
        elif what == "click":
            # Hundredths of the screen, from its top left.
            x, y = (int(v) * 32767 // 100 for v in value.split(","))
            for button in (0, 1, 0):
                events = [{"type": "abs", "data": {"axis": axis, "value": v}} for axis, v in (("x", x), ("y", y))]
                if button or clicked:
                    events.append({"type": "btn", "data": {"button": "left", "down": bool(button)}})
                clicked = bool(button)
                point(events)
        elif what == "gone":
            tell(f"device_del k{value}")
        elif what == "ended":
            # `-no-reboot` turns a restart into the end.
            try:
                computer.wait(60)
            except subprocess.TimeoutExpired:
                bad = 1
                print("BAD  it did not restart")
        elif what == "serial":
            limit = time.time() + 400
            while time.time() < limit and f"\n{value}" not in open("serial.log", errors="replace").read():
                time.sleep(1)
            if time.time() >= limit:
                bad = 1
                print(f"BAD  {step}")
        elif what == "cable":
            tell(f"set_link net {value}")
        elif what == "wait":
            time.sleep(int(value))
        elif what == "photo":
            time.sleep(1)
            tell(f"screendump {value}.ppm")
        print(f"ok   {step}", flush=True)
finally:
    monitor.close()
    computer.kill()
    computer.wait()
sys.exit(bad)
