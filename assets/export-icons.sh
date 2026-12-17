#!/bin/bash
set -eu
cd "$(dirname "$0")/.."
tmp="$(mktemp -d "${TMPDIR:-/tmp}/xopc-icons.XXXXXX")"
setdir="$tmp/xopc.iconset"
mkdir "$setdir"
# macOS uses a padded canvas. Windows uses the full rounded tile.
cp assets/prism/xopc.png "$tmp/1024.png"
for n in 16 20 24 32 40 48 64 96 128 256 512; do
  sips -Z "$n" "$tmp/1024.png" --out "$tmp/$n.png" >/dev/null
done
for n in 16 32 128 256 512; do
  sips -Z "$n" assets/prism/mac.png --out "$setdir/icon_${n}x${n}.png" >/dev/null
  sips -Z "$((n*2))" assets/prism/mac.png --out "$setdir/icon_${n}x${n}@2x.png" >/dev/null
done
iconutil -c icns "$setdir" -o apps/macos/xopc.icns
python3 - "$tmp" <<'PY'
import sys,struct
from pathlib import Path
sizes=[16,20,24,32,40,48,64,96,128,256]
header=struct.pack('<HHH',0,1,len(sizes))
body=b''
for n in sizes:
    png=(Path(sys.argv[1])/f'{n}.png').read_bytes()
    assert struct.unpack('>II',png[16:24])==(n,n) and png[25]==6
    header+=struct.pack('<BBBBHHII',n%256,n%256,0,0,1,32,len(png),6+16*len(sizes)+len(body))
    body+=png
Path('apps/windows/xopc.ico').write_bytes(header+body)
PY
echo "$tmp"
