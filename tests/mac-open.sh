#!/bin/bash
# Opens Dust for the Mac as people do: from the disk image, marked as downloaded, more than once, and after closing it.
# Usage: tests/mac-open.sh <Dust-mac.dmg> <folder for what it saw>. Only for a Mac that nobody uses: it ends every Dust and empties its data.
set -u
image=$1 out=$2 app=/Applications/Dust.app id=io.github.24kjoe.dust failed=0
mkdir -p "$out"
say() { echo "$*" | tee -a "$out/said.txt"; }
main() { pgrep -f "Dust.app/Contents/MacOS/Dust( |$)" | head -1; }
# How many of its windows the Mac has on the screen, and how large they are.
windows() { osascript -l JavaScript -e "ObjC.import('CoreGraphics'); JSON.stringify(ObjC.deepUnwrap(ObjC.castRefToObject(\$.CGWindowListCopyWindowInfo(17, 0))).filter(w => w.kCGWindowOwnerName === 'Dust').map(w => [w.kCGWindowBounds.Width, w.kCGWindowBounds.Height]))" 2>&1; }
stuck() { # What its first thread does, when it doesn't answer.
  local pid; pid=$(main); [ -n "$pid" ] || return
  sample "$pid" 2 -mayDie -file "$out/sample-$1.txt" >/dev/null 2>&1
  say "--- what $1 hangs in:"; grep -A70 "Call graph" "$out/sample-$1.txt" | cut -c1-170 | head -70 | tee -a "$out/said.txt"
}
opened() { # name, seconds
  local began=$SECONDS answer code seen
  answer=$(open "$app" 2>&1); code=$?
  while [ $((SECONDS - began)) -lt "$2" ]; do seen=$(windows); [ "$seen" != "[]" ] && [ -n "$(main)" ] && break; sleep 1; done
  local after=$((SECONDS - began)) again again_code asked
  sleep 4; again=$(open "$app" 2>&1); again_code=$?
  # A program that hangs doesn't answer the Mac's own questions.
  asked=$(perl -e 'alarm 12; exec @ARGV' osascript -e "with timeout of 8 seconds" -e "tell application id \"$id\" to activate" -e "end timeout" 2>&1); local asked_code=$?
  screencapture -x "$out/$1.png" 2>/dev/null
  if [ $code = 0 ] && [ $again_code = 0 ] && [ $asked_code = 0 ] && [ -n "$(main)" ] && [ "$(windows)" != "[]" ]; then say "ok    $1: window after $after s, $(windows)"
  else failed=1; say "FAIL  $1: open said $code '$answer', again $again_code '$again', asked $asked_code '$asked', process '$(main)', windows $(windows)"; stuck "$1"; fi
}
ended() { # name, seconds: it has to be gone by then
  for _ in $(seq "$2"); do [ -z "$(main)" ] && { say "ok    $1"; return; }; sleep 1; done
  failed=1; say "FAIL  $1: it still runs after $2 s, windows $(windows)"; stuck "$1"
}
finish() { pkill -9 -f "Dust.app/Contents/" ; sleep 2; }

say "macOS $(sw_vers -productVersion) $(uname -m); Gatekeeper: $(spctl --status 2>&1)"
finish; rm -rf "$HOME/Library/Application Support/Dust" "$app"
hdiutil attach "$image" -nobrowse -quiet -mountpoint "$out/disk" && cp -R "$out/disk/Dust.app" /Applications/ && hdiutil detach "$out/disk" -quiet
say "Gatekeeper on Dust: $(spctl -a -vv "$app" 2>&1 | tr '\n' ' ')"

# As a browser marks what it downloaded, and the person chose Open Anyway: 0040 is the mark of that choice.
xattr -r -w com.apple.quarantine "01c1;$(printf %x "$(date +%s)");Safari;$(uuidgen)" "$app"
opened "downloaded-and-allowed" 90
say "it runs from: $(ps -o command= -p "$(main)" 2>/dev/null)"
[ -f "$HOME/Library/Application Support/Dust/Engine/chromium.log" ] && { say "--- chromium.log"; tail -15 "$HOME/Library/Application Support/Dust/Engine/chromium.log" | cut -c1-250 | tee -a "$out/said.txt"; }
finish; xattr -dr com.apple.quarantine "$app"; rm -rf "$HOME/Library/Application Support/Dust"

opened "first-start" 60
osascript -e "ignoring application responses" -e "tell application id \"$id\" to quit" -e "end ignoring" >/dev/null 2>&1
ended "quit-ends-it" 15; finish
opened "second-start" 30; finish
opened "start-after-it-was-killed" 30; finish

log show --last 4m --style compact --predicate 'eventMessage CONTAINS[c] "Dust" AND (process == "syspolicyd" OR process == "launchservicesd" OR process == "amfid" OR process == "CoreServicesUIAgent" OR process == "ReportCrash")' 2>/dev/null | grep -iE "den|fail|error|timeout|hang|crash|reject|translocat" | cut -c1-260 | tail -25 > "$out/system.txt"
ls "$HOME/Library/Logs/DiagnosticReports" 2>/dev/null | grep -i dust >> "$out/system.txt"
exit $failed
