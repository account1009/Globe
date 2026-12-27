#!/bin/sh
# Starts a GoBird, and checks that it draws a page. It needs no graphics card, only xvfb-run, ImageMagick and Python.
# usage: smoke.sh <output folder> <program> [arguments...]
here=$(dirname "$(realpath "$0")"); out=$(realpath -m "$1"); shift
if [ -z "$SMOKE_DISPLAY" ]; then
  export SMOKE_DISPLAY=1
  exec xvfb-run -a -s "-screen 0 1280x800x24" sh "$0" "$out" "$@"
fi
rm -rf "$out/profile"; mkdir -p "$out"
python3 "$here/server.py" 8790 > "$out/server.log" 2>&1 & server=$!
GDK_BACKEND=x11 GSETTINGS_BACKEND=memory GOBIRD_DATA_DIR="$out/profile" "$@" http://127.0.0.1:8790/smoke.html > "$out/gobird.log" 2>&1 & app=$!
result=1
for _ in $(seq 45); do
  sleep 1
  kill -0 $app 2>/dev/null || { echo "GoBird ended by itself."; break; }
  import -window root "$out/screen.png" 2>/dev/null || continue
  # The page is all in this colour, and says when its script ran.
  color=$(convert "$out/screen.png" -format '%[fx:round(255*p{400,400}.r)],%[fx:round(255*p{400,400}.g)],%[fx:round(255*p{400,400}.b)]' info:)
  if [ "$color" = 18,171,52 ] && grep -q "page: smoke" "$out/server.log"; then result=0; break; fi
done
kill $app $server 2>/dev/null
if [ $result = 0 ]; then echo "GoBird draws the page."; else echo "GoBird did not draw the page. Color: $color"; tail -n 40 "$out/server.log" "$out/gobird.log"; fi
exit $result
