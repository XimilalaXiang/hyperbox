#!/bin/sh
# Hyperbox installer: curl -fsSL https://hyperbox.email/install.sh | sh
#
# It installs the AppImage for your user, as ~/Applications/Hyperbox.AppImage (the usual place
# for AppImages, a folder you can write to, so the app updates itself in place), links
# ~/.local/bin/hyperbox to it, and adds Hyperbox to your launcher. It looks only at that file: an
# older one is updated, the same one repaired, a newer one left as it is. AppImages in other
# places are the person's; it does not look for them. Run it again to update or repair;
# `sh -s -- --uninstall` removes it. With the AUR package installed, it stops; `--force` installs
# the AppImage anyway.
# docs/install.md has the same steps by hand. Everything runs from main() at the end, so a cut
# download runs nothing.
#
# Environment (all optional):
#   HYPERBOX_VERSION=X.Y.Z      install this release, not the latest (the same as --version)
#   HYPERBOX_RELEASE_BASE_URL   a mirror of https://github.com/daedlock/hyperbox/releases, with
#                               the same layout: latest/download/<file>, download/vX.Y.Z/<file>
#   HYPERBOX_INSTALL_DIR        the AppImage's folder (default ~/Applications); on macOS
#                               the folder of Hyperbox.app (default /Applications)
#   HYPERBOX_BIN_DIR            where the `hyperbox` link goes (default ~/.local/bin)
#   NO_COLOR=1                  no colors and no animation
# Use the same HYPERBOX_INSTALL_DIR and HYPERBOX_BIN_DIR for --uninstall.
# On a terminal with UTF-8 and 256 colors, it animates (the icon, spinners, a progress bar); in a
# pipe or a log it writes plain lines.
set -eu

REPO="daedlock/hyperbox"
APP_ID="email.hyperbox.Hyperbox"
# The first version whose AppImage has `--register`. An older one starts the whole app with it.
REGISTER_SINCE="0.1.2"
# The AppImage is built on Ubuntu 22.04 (x86_64) and Ubuntu 24.04 (aarch64: Qt's build needs it).
GLIBC_MIN="2.35"
GLIBC_MIN_AARCH64="2.39"
# The line that the app writes in a desktop entry it owns (crates/app/src/appimage.rs).
MARKER="X-Hyperbox-AppImage=true"

usage() {
    cat <<EOF
Install Hyperbox: hyper fast email client for the modern human, written in Rust.

  curl -fsSL https://hyperbox.email/install.sh | sh
  curl -fsSL https://hyperbox.email/install.sh | sh -s -- [options]

Options:
  --version X.Y.Z   install this release, not the latest (the app then updates itself)
  --uninstall       remove Hyperbox; your mail, settings and secrets stay
  --force           install, also when the AUR package (hyperbox-bin) is installed
  -h, --help        show this help

Environment:
  HYPERBOX_VERSION=X.Y.Z      the same as --version
  HYPERBOX_RELEASE_BASE_URL   a mirror of https://github.com/daedlock/hyperbox/releases
                              (latest/download/<file>, download/vX.Y.Z/<file>)
  HYPERBOX_INSTALL_DIR        the AppImage's folder (default ~/Applications);
                              on macOS the folder of Hyperbox.app (default /Applications)
  HYPERBOX_BIN_DIR            where the hyperbox link goes (default ~/.local/bin)
  NO_COLOR=1                  no colors and no animation
Give --uninstall the same HYPERBOX_INSTALL_DIR and HYPERBOX_BIN_DIR.

Run it again to update or repair an install.
EOF
}

# --- output -----------------------------------------------------------------------------------

# Colors on a terminal. `fancy` (UTF-8 and 256 colors or more) adds the animations; `depth` is 24
# for true color, else 256; `cols` is the terminal's width.
setup_colors() {
    fancy=no depth=256 cols=80 esc="" hide="" show="" spin_pid="" dl_pid=""
    sign_say=">" sign_ok=">" sign_warn="!" sign_err="x"
    if [ -t 1 ] && [ -z "${NO_COLOR:-}" ] && [ "${TERM:-dumb}" != dumb ]; then
        esc=$(printf '\033')
        bold="$esc[1m" dim="$esc[2m" reset="$esc[0m"
        green="$esc[32m" yellow="$esc[33m" red="$esc[31m"
        accent="$esc[38;5;105m"
    else
        bold="" dim="" reset="" green="" yellow="" red="" accent=""
        return 0
    fi
    case "${LC_ALL:-${LC_CTYPE:-${LANG:-}}}" in
        *[Uu][Tt][Ff]-8* | *[Uu][Tt][Ff]8*) ;;
        *) return 0 ;;
    esac
    case "${COLORTERM:-}" in
        truecolor | 24bit) depth=24 ;;
        *)
            case "$TERM" in
                *256col* | *kitty* | alacritty* | foot* | *ghostty* | wezterm*) ;;
                *) return 0 ;;
            esac
            ;;
    esac
    fancy=yes hide="$esc[?25l" show="$esc[?25h"
    sign_say="›" sign_ok="✓" sign_warn="▲" sign_err="✗"
    rgb 138 128 255
    accent=$rgb
    size=$(stty size 2>/dev/null </dev/tty) || size=""
    cols=${size#* }
    case "$cols" in
        "" | 0 | *[!0-9]*) cols=80 ;;
    esac
}

# rgb R G B: sets `rgb` to the escape for that text color (or the nearest of the 256 colors).
rgb() {
    if [ "$depth" = 24 ]; then
        rgb="$esc[38;2;$1;$2;${3}m"
        return
    fi
    set -- "$(level "$1")" "$(level "$2")" "$(level "$3")"
    rgb="$esc[38;5;$((16 + 36 * $1 + 6 * $2 + $3))m"
}
level() { if [ "$1" -lt 48 ]; then echo 0; elif [ "$1" -lt 115 ]; then echo 1; else echo $((($1 - 35) / 40)); fi; }

# gradient I N: `rgb` for step I of N on the icon's front, from its light rim to its face.
gradient() {
    rgb $((169 - 63 * $1 / $2)) $((162 - 71 * $1 / $2)) $((255 - 10 * $1 / $2))
}

header() {
    if [ "$fancy" = yes ] && [ "$cols" -ge 52 ]; then
        # Ctrl-C in the intro: show the cursor again. linux_install sets its own trap later.
        trap 'printf "%s" "$reset$show"' EXIT
        trap 'exit 130' INT TERM
        printf '\n'
        intro
        printf '\n'
        return
    fi
    printf '\n'
    printf '   %s┌───────┐%s\n' "$accent" "$reset"
    printf '   %s│ ┌───┐ │%s  %sHyperbox%s installer\n' "$accent" "$reset" "$bold" "$reset"
    printf '   %s└─┴───┴─┘%s  %shyperbox.email%s\n' "$accent" "$reset" "$dim" "$reset"
    printf '\n'
}

# The brand's icon (crates/desktop/data/icons/brand/hyperbox.svg) at 12x12 pixels builds up from
# its base, then the floor of the box lights up; beside it the wordmark (10 pixels high) writes
# itself in behind a bright edge. A cell holds two pixels (▀ and ▄), about square, so the icon
# keeps its even hexagon. A terminal under 80 columns gets the name in text.
intro() {
    printf '%s' "$hide"
    wide=0
    [ "$cols" -lt 80 ] || wide=1
    awk -v depth="$depth" -v wide="$wide" \
        -v tag1="Hyper fast email client" -v tag2="for the modern human," \
        -v tag3="written in Rust." '
        function sq(x) { return x * x }
        # The nearest of the 256 colors: of the cube colors around it, the one with the least
        # distance in each channel and in the hue (r - g, g - b), so indigo does not turn purple.
        function c256(r, g, b,    key, i, j, k, cr, cg, cb, d, best, pick) {
            key = r "," g "," b
            if (key in memo) return memo[key]
            best = -1
            for (i = 0; i < 2; i++) for (j = 0; j < 2; j++) for (k = 0; k < 2; k++) {
                cr = lv(r, i); cg = lv(g, j); cb = lv(b, k)
                d = sq(r - cv(cr)) + sq(g - cv(cg)) + sq(b - cv(cb)) + sq(r - g - cv(cr) + cv(cg)) + sq(g - b - cv(cg) + cv(cb))
                if (best < 0 || d < best) { best = d; pick = 16 + 36 * cr + 6 * cg + cb }
            }
            return memo[key] = pick
        }
        # lv(x, up): the cube level just under x, or the one just over it.
        function lv(x, up,    l) {
            for (l = 5; l > 0 && cv(l) > x; l--) ;
            return up && l < 5 ? l + 1 : l
        }
        function cv(i) { return i ? 55 + 40 * i : 0 }
        function col(layer, r, g, b) {
            r = int(r + .5); g = int(g + .5); b = int(b + .5)
            if (depth == 24) return "\033[" layer ";2;" r ";" g ";" b "m"
            return "\033[" layer ";5;" c256(r, g, b) "m"
        }
        function mix(a, b, t) { return a + (b - a) * t }
        function clamp(v) { return v < 0 ? 0 : (v > 1 ? 1 : v) }
        # pixel(x, y, f): 1 and R G B when the icon pixel shows at frame f. A new pixel flashes.
        function pixel(x, y, f,    c, k, a) {
            c = substr(icon[y], x + 1, 1)
            if (c == "." || c == "" || f < due[x, y]) return 0
            R = pr[c]; G = pg[c]; B = pb[c]
            if (lit[x, y]) {
                k = clamp((f - 9) / 8)
                R = mix(52, R, k); G = mix(38, G, k); B = mix(170, B, k)
            }
            a = f - due[x, y]
            if (a < 2) {
                k = 0.7 * (1 - a / 2)
                R = mix(R, 255, k); G = mix(G, 255, k); B = mix(B, 255, k)
            }
            return 1
        }
        function typed(text, f, start,    n) {
            n = f < last ? int((f - start) * 4) : length(text)
            return n > 0 ? substr(text, 1, n) : ""
        }
        # One row of cells of the wordmark: the bright edge cools to the text color behind it.
        function wordrow(r, f,    s, x, front, d, cur, want, t, b, ch) {
            if (r == wh / 2) return "\033[2m" typed(tag1 " " tag2, f, 14)
            if (r == wh / 2 + 1) return "\033[2m" typed(tag3, f, 22)
            if (r >= wh / 2) return ""
            front = (f - 7) * 4.5
            s = ""; cur = ""
            for (x = 0; x < ww && x <= front; x++) {
                t = substr(word[2 * r], x + 1, 1) == "#"
                b = substr(word[2 * r + 1], x + 1, 1) == "#"
                ch = t && b ? "█" : (t ? "▀" : (b ? "▄" : " "))
                d = front - x
                want = d < 10 ? col(38, mix(235, 138, d / 10), mix(232, 128, d / 10), 255) : "\033[39m"
                if (ch != " " && want != cur) { s = s want; cur = want }
                s = s ch
            }
            return s
        }
        function textrow(r, f) {
            if (r == 1) return "\033[1m" typed("Hyperbox", f, 7)
            if (r == 2) return "\033[2m" typed(tag1, f, 10)
            if (r == 3) return "\033[2m" typed(tag2, f, 12)
            if (r == 4) return "\033[2m" typed(tag3, f, 14)
            if (r == 6) return col(38, 138, 128, 255) typed("hyperbox.email", f, 16)
            return ""
        }
        $1 == "P" { pr[$2] = $3; pg[$2] = $4; pb[$2] = $5 }
        $1 == "I" { icon[ih++] = $2 }
        $1 == "W" { word[wh++] = $2 }
        END {
            last = 28
            srand(7)
            # One more row under the icon for the last line of text.
            iw = length(icon[0]); ww = length(word[0]); rows = ih / 2 + 1
            for (y = 0; y < ih; y++) for (x = 0; x < iw; x++) {
                due[x, y] = (ih - 1 - y) * 0.55 + rand() * 3
                c = substr(icon[y], x + 1, 1)
                lit[x, y] = c != "." && 0.3 * pr[c] + 0.59 * pg[c] + 0.11 * pb[c] > 170
            }
            for (f = 0; f <= last; f++) {
                out = f ? "\033[" rows "A" : ""
                for (r = 0; r < rows; r++) {
                    line = "\r  "
                    for (x = 0; x < iw; x++) {
                        t = pixel(x, 2 * r, f); tr = R; tg = G; tb = B
                        b = pixel(x, 2 * r + 1, f)
                        if (t && b) line = line col(38, tr, tg, tb) col(48, R, G, B) "▀\033[0m"
                        else if (t) line = line col(38, tr, tg, tb) "▀\033[0m"
                        else if (b) line = line col(38, R, G, B) "▄\033[0m"
                        else line = line " "
                    }
                    line = line "    " (wide ? wordrow(r, f) : textrow(r, f))
                    out = out line "\033[0m\033[K\n"
                }
                printf "%s", out
                fflush()
                if (f < last) system("sleep 0.03")
            }
        }' <<'EOF'
P a 238 237 254
P b 167 160 243
P c 149 142 220
P d 131 120 251
P e 111 97 245
P f 107 92 246
P g 102 87 238
P h 97 82 235
P i 77 64 190
P j 64 48 195
P k 60 44 193
P l 50 35 172
I .....cc.....
I ...cillic...
I .bhllccllib.
I dbicaaaacidh
I eedbaaaabejj
I eeefdbbhkkjj
I feeeffjkjjjj
I ffffffjkkkkj
I geggfgjkkkjk
I .ggfghjkjkk.
I ...hgfjkk...
I .....il.....
W ##................................##..................
W ##................................##..................
W ######.##..##.######.######.#####.######.######.##..##
W ######.##..##.######.##..##.#####.######.######.##..##
W ##..##.##..##.##..##.######.##....##..##.##..##..####.
W ##..##.##..##.##..##.##.....##....##..##.##..##..####.
W ##..##.######.######.######.##....######.######.##..##
W ##..##.######.######.######.##....######.######.##..##
W ...........##.##......................................
W .......######.##......................................
EOF
    printf '%s' "$show"
}

say() { spin_stop; printf '  %s%s%s %s\n' "$accent" "$sign_say" "$reset" "$1"; }
# ok: a step that is done.
ok() { spin_stop; printf '  %s%s%s %s\n' "$green" "$sign_ok" "$reset" "$1"; }
note() { printf '    %s\n' "$1"; }
warn() { spin_stop; printf '  %s%s%s %s\n' "$yellow" "$sign_warn" "$reset" "$1"; }
cmd() { printf '\n      %s%s%s\n\n' "$bold" "$1" "$reset"; }
# err WHAT [NEXT STEP]: stops the installer.
err() {
    spin_stop
    printf '  %s%s%s %s\n' "$red" "$sign_err" "$reset" "$1" >&2
    [ -z "${2:-}" ] || printf '    %s\n' "$2" >&2
    exit 1
}

# spin_start LABEL: a spinner and LABEL with a light that runs over it, until spin_stop (or the
# next line of output). The work runs in the foreground meanwhile and writes nothing.
spin_start() {
    [ "$fancy" = yes ] || return 0
    spin_stop
    printf '%s' "$hide"
    (
        i=0
        while :; do
            case $((i % 10)) in
                0) f='⠋' ;; 1) f='⠙' ;; 2) f='⠹' ;; 3) f='⠸' ;; 4) f='⠼' ;;
                5) f='⠴' ;; 6) f='⠦' ;; 7) f='⠧' ;; 8) f='⠇' ;; *) f='⠏' ;;
            esac
            light=$((i % (${#1} + 12) - 4))
            line="" rest=$1 j=0
            while [ -n "$rest" ]; do
                c=${rest%"${rest#?}"}
                rest=${rest#?}
                if [ $j -ge $((light - 1)) ] && [ $j -le $((light + 1)) ]; then
                    line="$line$reset$c"
                else
                    line="$line$dim$c"
                fi
                j=$((j + 1))
            done
            printf '\r  %s%s%s %s%s%s' "$accent" "$f" "$reset" "$line" "$reset" "$esc[K"
            i=$((i + 1))
            sleep 0.08
        done
    ) &
    spin_pid=$!
}

spin_stop() {
    [ -n "${spin_pid:-}" ] || return 0
    kill "$spin_pid" 2>/dev/null || true
    wait "$spin_pid" 2>/dev/null || true
    spin_pid=""
    printf '\r%s%s%s' "$reset" "$esc[K" "$show"
}

# stop_output: stops the spinner and the download and shows the cursor (the EXIT trap).
stop_output() {
    spin_stop
    if [ -n "${dl_pid:-}" ]; then
        kill "$dl_pid" 2>/dev/null || true
        wait "$dl_pid" 2>/dev/null || true
        dl_pid=""
        [ "${frame:-0}" = 0 ] || printf '\r%s%s' "$esc[1A" "$esc[J"
    fi
    printf '%s' "$show"
}

# clock: sets `now` to a time in centiseconds: since boot on Linux, from the epoch (whole seconds)
# where there is no /proc (macOS).
clock() {
    if [ ! -r /proc/uptime ]; then
        now=$(($(date +%s) * 100))
        return 0
    fi
    now=0
    read -r up _ </proc/uptime || return 0
    secs=${up%.*} cs=${up#*.}
    cs=${cs#0}
    now=$((secs * 100 + ${cs:-0}))
}

# mb BYTES: sets `mb` to BYTES in MB with one decimal.
mb() { mb="$(($1 / 1048576)).$(($1 % 1048576 * 10 / 1048576)) MB"; }

# download URL FILE: fetch with a progress bar (a light runs over it), the size, the speed and the
# time left. Sets `got` to the size and `took` to the time.
download() {
    spin_stop
    if [ "$fancy" = no ]; then
        say "Downloading $label..."
        bar=yes
        status=0
        fetch "$1" "$2" || status=$?
        bar=no
        return $status
    fi
    : >"$tmp/headers"
    dl_file=$2
    fetch "$1" "$2" "$tmp/headers" 2>"$tmp/error" &
    dl_pid=$!
    # The bar takes the width that the numbers leave; a narrow terminal gets no speed and time.
    if [ "$cols" -ge 80 ]; then bw=$((cols - 58)); else bw=$((cols - 33)); fi
    [ $bw -le 40 ] || bw=40
    [ $bw -ge 10 ] || bw=10
    i=0
    while [ $i -lt $bw ]; do
        gradient $i $bw
        eval "bar_$i=\$rgb"
        i=$((i + 1))
    done
    total=0 got=0 frame=0 speed=0
    clock
    start=$now mark_t=$now mark_b=0
    printf '%s' "$hide"
    while kill -0 "$dl_pid" 2>/dev/null; do
        progress
        sleep 0.1
    done
    status=0
    wait "$dl_pid" || status=$?
    dl_pid=""
    [ $status != 0 ] || { [ "$total" = 0 ] || got=$total; progress; }
    [ $frame = 0 ] || printf '\r%s%s' "$esc[1A" "$esc[J"
    printf '%s' "$show"
    clock
    took="$(((now - start) / 100)).$(((now - start) % 100 / 10)) s"
    return $status
}

# One frame of the download: two lines, drawn over the last frame.
progress() {
    got=0
    [ ! -f "$dl_file" ] || got=$(wc -c <"$dl_file")
    got=$((got + 0))
    if [ "$total" = 0 ] && [ "$got" -gt 0 ]; then
        total=$(awk '{ k = tolower($1) } k == "content-length:" { n = $2 + 0 } END { print n + 0 }' "$tmp/headers")
    fi
    clock
    if [ $((now - mark_t)) -ge 50 ]; then
        rate=$(((got - mark_b) * 100 / (now - mark_t)))
        if [ "$speed" = 0 ]; then speed=$rate; else speed=$(((2 * speed + rate) / 3)); fi
        mark_t=$now mark_b=$got
    fi
    case $((frame % 10)) in
        0) f='⠋' ;; 1) f='⠙' ;; 2) f='⠹' ;; 3) f='⠸' ;; 4) f='⠼' ;;
        5) f='⠴' ;; 6) f='⠦' ;; 7) f='⠧' ;; 8) f='⠇' ;; *) f='⠏' ;;
    esac
    bar="" i=0
    if [ "$total" -gt 0 ]; then
        units=$((got * bw * 8 / total))
        [ $units -le $((bw * 8)) ] || units=$((bw * 8))
        full=$((units / 8))
        light=$((frame % (full + 16) - 8))
        while [ $i -lt $full ]; do
            if [ $i -ge $((light - 1)) ] && [ $i -le $((light + 1)) ]; then
                c="$esc[38;5;255m"
                [ "$depth" != 24 ] || c="$esc[38;2;226;223;255m"
            else
                eval "c=\$bar_$i"
            fi
            bar="$bar${c}█"
            i=$((i + 1))
        done
        if [ $i -lt $bw ] && [ $((units % 8)) -gt 0 ]; then
            case $((units % 8)) in
                1) p='▏' ;; 2) p='▎' ;; 3) p='▍' ;; 4) p='▌' ;; 5) p='▋' ;; 6) p='▊' ;; *) p='▉' ;;
            esac
            eval "c=\$bar_$i"
            bar="$bar$c$p"
            i=$((i + 1))
        fi
        mb "$got"
        info="$(printf '%3d%%' $((got * 100 / total)))  $mb"
        mb "$total"
        info="$info / $mb"
    else
        # No size: a light that goes to and fro.
        pos=$((frame % (2 * bw - 12)))
        [ $pos -lt $((bw - 6)) ] || pos=$((2 * bw - 12 - pos))
        while [ $i -lt $bw ]; do
            if [ $i -ge $pos ] && [ $i -lt $((pos + 6)) ]; then
                eval "c=\$bar_$i"
                bar="$bar${c}█"
            else
                bar="$bar$reset${dim}─"
            fi
            i=$((i + 1))
        done
        mb "$got"
        info=$mb
    fi
    bar="$bar$reset$dim"
    while [ $i -lt $bw ]; do
        bar="${bar}─"
        i=$((i + 1))
    done
    if [ "$speed" -gt 0 ] && [ "$cols" -ge 80 ]; then
        mb "$speed"
        info="$info  ${dim}·$reset  $mb/s"
        if [ "$total" -gt "$got" ]; then
            left=$(((total - got) / speed))
            if [ $left -ge 60 ]; then
                info="$info  ${dim}·$reset  $((left / 60))m $(printf '%02d' $((left % 60)))s"
            else
                info="$info  ${dim}·$reset  ${left}s"
            fi
        fi
    fi
    [ $frame = 0 ] || printf '%s' "$esc[1A"
    printf '\r  %s%s%s %sDownloading %s%s%s\n' "$accent" "$f" "$reset" "$bold" "$label" "$reset" "$esc[K"
    printf '\r    %s%s  %s%s' "$bar" "$reset" "$info" "$esc[K"
    frame=$((frame + 1))
}

# ready_card TITLE LINE...: the last words, in a box in the brand colors. The text is ASCII.
ready_card() {
    w=0
    for text in "$@"; do
        [ ${#text} -le $w ] || w=${#text}
    done
    w=$((w + 10))
    if [ $((w + 4)) -gt "$cols" ]; then
        ok "$1"
        shift
        for text in "$@"; do
            note "$text"
        done
        return
    fi
    edge="" i=0
    while [ $i -lt $w ]; do
        gradient $i $w
        edge="$edge${rgb}─"
        i=$((i + 1))
    done
    gradient 0 $w
    left=$rgb
    gradient $((w - 1)) $w
    right=$rgb
    title=$1
    shift
    printf '%s' "$hide"
    card_line "${left}╭$edge${right}╮"
    card_text ""
    card_line "${left}│$reset  ${accent}✦$reset  $bold$title$reset$(pad $((w - 5 - ${#title})))${right}│"
    card_text ""
    for text in "$@"; do
        card_text "$text"
    done
    card_text ""
    card_line "${left}╰$edge${right}╯"
    # The star twinkles.
    up=$(($# + 4))
    for star in '✧' '✦' '✧' '✦' '✧' '✦'; do
        printf '%s\r%s%s%s%s%s' "$esc[${up}A" "$esc[5C" "$accent" "$star" "$reset" "$esc[${up}B"
        sleep 0.09
    done
    printf '\r%s' "$show"
}
card_line() { printf '  %s%s\n' "$1" "$reset"; sleep 0.025; }
card_text() { card_line "${left}│$reset     $1$(pad $((w - 5 - ${#1})))${right}│"; }
pad() {
    p="" n=$1
    while [ "$n" -gt 0 ]; do
        p="$p " n=$((n - 1))
    done
    printf '%s' "$p"
}

have() { command -v "$1" >/dev/null 2>&1; }

# A question for the person at the terminal; "no" without one (curl | sh has no stdin).
ask() {
    if ! (: </dev/tty) 2>/dev/null; then
        return 1
    fi
    printf '  %s?%s %s [y/N] ' "$yellow" "$reset" "$1" >/dev/tty
    read -r answer </dev/tty || return 1
    case "$answer" in
        y | Y | yes | Yes) return 0 ;;
        *) return 1 ;;
    esac
}

# --- downloads --------------------------------------------------------------------------------

# fetch URL FILE [HEADERS]: retries, a connect timeout, and a stop when the transfer stalls for a
# minute. With HEADERS, it writes the response headers there for the progress bar, and it runs in
# the background (download): exec, so that a kill of its pid stops the transfer. With `bar=yes`
# (the app's download in plain output) on a terminal, curl draws its own bar; other fetches are
# quiet. A retry that then succeeds also writes errors, so they go to a file, and only the last
# one shows, when the fetch fails.
fetch() {
    if have curl; then
        set -- "$1" "$2" "${3:-}"
        if [ -n "$3" ]; then
            exec curl -fL -sS -D "$3" --retry 3 --retry-delay 2 --connect-timeout 15 \
                --speed-limit 1024 --speed-time 60 --proto-redir =https -o "$2" "$1"
        fi
        if [ "${bar:-no}" = yes ] && [ -t 2 ]; then
            curl -fL -# --retry 3 --retry-delay 2 --connect-timeout 15 \
                --speed-limit 1024 --speed-time 60 --proto-redir =https -o "$2" "$1"
            return
        fi
        fetch_status=0
        curl -fL -sS --retry 3 --retry-delay 2 --connect-timeout 15 \
            --speed-limit 1024 --speed-time 60 --proto-redir =https -o "$2" "$1" 2>"$tmp/fetch-error" ||
            fetch_status=$?
        [ $fetch_status = 0 ] || tail -n 1 "$tmp/fetch-error" >&2
        return $fetch_status
    elif [ -n "${3:-}" ]; then
        exec wget -S --tries=3 --timeout=60 -O "$2" "$1" 2>"$3"
    else
        wget -q --tries=3 --timeout=60 -O "$2" "$1"
    fi
}

sha256() {
    if have sha256sum; then
        sha256sum "$1" | awk '{ print $1 }'
    elif have shasum; then
        shasum -a 256 "$1" | awk '{ print $1 }'
    else
        openssl dgst -sha256 "$1" | awk '{ print $NF }'
    fi
}

# dir_path NAME VALUE: VALUE without trailing slashes and absolute (from the current folder), so
# the paths that the installer writes and compares have no `//`. The AppImage's path goes into a
# desktop entry, which cannot hold some characters.
dir_path() {
    p=$2
    while [ "${p%/}" != "$p" ] && [ "$p" != / ]; do p=${p%/}; done
    case "$p" in
        "") err "$1 is empty." "Unset it, or give it a folder." ;;
        /*) ;;
        *) p="$PWD/$p" ;;
    esac
    case "$p" in
        *[\"\`\$\\%*?[{}^]* | *]*) err "$1 has a character Hyperbox cannot use in a path: $p" "Choose a folder without \" \` \$ \\ % * ? [ ] { } ^." ;;
    esac
    printf '%s\n' "$p"
}

# version_ge A B: A is B or later (X.Y.Z).
version_ge() {
    printf '%s\n%s\n' "$2" "$1" | sort -t. -k1,1n -k2,2n -k3,3n -C
}

# find_asset PLATFORM EXT: the release's file for this system, from the names in its SHA256SUMS
# ($tmp/SHA256SUMS), in $asset with its SHA-256 in $expected. Each file names its version,
# Hyperbox-X.Y.Z-PLATFORM.EXT, so the latest release's file also names the version this installs
# (in $label and $release_version); the releases before that name it Hyperbox-PLATFORM.EXT.
find_asset() {
    asset=$(awk -v p="$1" -v e="$2" '{ f = $2; sub(/^\*/, "", f) }
        f ~ ("^Hyperbox-[0-9]+\\.[0-9]+\\.[0-9]+-" p "\\." e "$") { print f; exit }' "$tmp/SHA256SUMS")
    if [ -n "$asset" ]; then
        found=${asset#Hyperbox-}
        release_version=${found%%-*}
        label="Hyperbox $release_version"
    else
        asset="Hyperbox-$1.$2"
        release_version=$version
    fi
    expected=$(awk -v f="$asset" '$2 == f || $2 == "*" f { print $1; exit }' "$tmp/SHA256SUMS")
    [ -n "$expected" ] || err "The release has no Hyperbox-$1.$2." "Pick another version, or see https://github.com/$REPO/releases"
}

# --- main -------------------------------------------------------------------------------------

main() {
    action=install
    force=no
    version="${HYPERBOX_VERSION:-}"
    while [ $# -gt 0 ]; do
        case "$1" in
            --uninstall) action=uninstall ;;
            --force) force=yes ;;
            --version)
                [ $# -ge 2 ] || { setup_colors; err "--version needs a version, for example --version 0.1.0"; }
                version=$2
                shift
                ;;
            --version=*) version=${1#--version=} ;;
            -h | --help) usage; exit 0 ;;
            *) setup_colors; err "unknown option: $1" "Run with --help to see the options." ;;
        esac
        shift
    done
    setup_colors
    header

    case "$(uname -s)" in
        Linux) os=linux ;;
        Darwin) os=macos ;;
        *) err "This installer does not run on $(uname -s)." "It installs Hyperbox on Linux and macOS. On Windows, run this in PowerShell: irm https://hyperbox.email/install.ps1 | iex" ;;
    esac
    case "$(uname -m)" in
        x86_64 | amd64) arch=x86_64 ;;
        aarch64 | arm64) arch=aarch64 ;;
        *) err "Hyperbox has no build for $(uname -m)." "It runs on x86_64 and aarch64 Linux and on Macs. Tell us what you use: https://github.com/$REPO/issues" ;;
    esac
    # A shell under Rosetta says x86_64 on Apple silicon: the hardware gets the native build.
    if [ "$os" = macos ] && [ "$(sysctl -n hw.optional.arm64 2>/dev/null)" = 1 ]; then
        arch=aarch64
    fi
    if [ "$(id -u)" = 0 ]; then
        err "Do not run this as root: Hyperbox installs for your user." \
            "Run it again as yourself, without sudo. It asks before it uses sudo."
    fi
    if [ -n "$version" ]; then
        case "$version" in
            v*) version=${version#v} ;;
        esac
        printf '%s\n' "$version" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$' ||
            err "version \"$version\" is not X.Y.Z" "For example: --version 0.1.0"
    fi

    case "$os" in
        linux) linux_main ;;
        macos) macos_main ;;
    esac
}

# macOS: the DMG of the release for the Mac's architecture, checked against SHA256SUMS, mounted,
# and its Hyperbox.app copied to /Applications (or ~/Applications when /Applications is not yours), with
# ~/.local/bin/hyperbox linked to the binary. The app then updates itself. As on Linux, it looks
# only at that Hyperbox.app: an older one is updated, the same one repaired (its signature checked,
# nothing downloaded), a newer one left as it is.
macos_main() {
    case "$arch" in
        aarch64) dmg_arch=arm64 ;;
        *) dmg_arch=x86_64 ;;
    esac
    if [ -w /Applications ]; then apps_dir=/Applications; else apps_dir="$HOME/Applications"; fi
    apps_dir=$(dir_path HYPERBOX_INSTALL_DIR "${HYPERBOX_INSTALL_DIR:-$apps_dir}") || exit 1
    app="$apps_dir/Hyperbox.app"
    bin_dir=$(dir_path HYPERBOX_BIN_DIR "${HYPERBOX_BIN_DIR:-$HOME/.local/bin}") || exit 1
    link="$bin_dir/hyperbox"
    case "$action" in
        install) macos_install ;;
        uninstall) macos_uninstall ;;
    esac
}

macos_install() {
    have curl || err "This installer needs curl." "macOS has it; check your PATH, then run it again."
    releases="${HYPERBOX_RELEASE_BASE_URL:-https://github.com/$REPO/releases}"
    while [ "${releases%/}" != "$releases" ]; do releases=${releases%/}; done
    if [ -n "$version" ]; then
        base="$releases/download/v$version"
        label="Hyperbox $version"
    else
        base="$releases/latest/download"
        label="the latest Hyperbox"
    fi
    mkdir -p "$apps_dir" || err "Cannot make $apps_dir." "Check that you can write to its parent folder."
    tmp=$(mktemp -d "${TMPDIR:-/tmp}/hyperbox-install.XXXXXX")
    mount_dir="$tmp/dmg"
    trap 'stop_output; macos_unmount; rm -rf "$tmp"' EXIT
    trap 'exit 130' INT TERM

    spin_start "Finding $label"
    if ! fetch "$base/SHA256SUMS" "$tmp/SHA256SUMS" 2>"$tmp/error"; then
        if [ -n "$version" ]; then
            err "Cannot download Hyperbox $version." "Check the version on https://github.com/$REPO/releases and your network, then run this again."
        fi
        err "Cannot download the list of files from $releases." "Check your network, then run this again."
    fi
    find_asset "macos-$dmg_arch" dmg
    macos_check_installed

    [ -z "$installed" ] || [ "$installed" != "$release_version" ] || spin_start "Checking the installed copy"
    if [ -n "$installed" ] && [ "$installed" = "$release_version" ] &&
        codesign --verify --deep --strict "$app" >/dev/null 2>&1; then
        ok "$label is installed already; checking the rest."
    else
        if macos_running; then
            err "Hyperbox is running." "Quit it first (Hyperbox > Quit, or Cmd+Q), then run this again."
        fi
        download "$base/$asset" "$tmp/$asset" ||
            err "The download did not finish." "Check your network, then run this again: it starts from the beginning."
        if [ "$fancy" = yes ]; then
            mb "$got"
            ok "Downloaded $label ($mb in $took)."
        fi
        spin_start "Checking the SHA-256 of the download"
        actual=$(sha256 "$tmp/$asset")
        if [ "$actual" != "$expected" ]; then
            err "The download is not the file of the release (SHA-256 is $actual, the release says $expected). Nothing was installed." \
                "Run this again. If it happens again, tell us: https://github.com/$REPO/issues"
        fi
        ok "Checksum OK."

        spin_start "Installing $app"
        mkdir -p "$mount_dir"
        hdiutil attach -nobrowse -readonly -quiet -mountpoint "$mount_dir" "$tmp/$asset" ||
            err "Cannot open the disk image." "Run this again. If it happens again, tell us: https://github.com/$REPO/issues"
        [ -d "$mount_dir/Hyperbox.app" ] || err "The disk image has no Hyperbox.app." "Tell us: https://github.com/$REPO/issues"
        rm -rf "$tmp/Hyperbox.app"
        ditto "$mount_dir/Hyperbox.app" "$tmp/Hyperbox.app"
        macos_unmount
        rm -rf "$app"
        mv "$tmp/Hyperbox.app" "$app"
        ok "Installed $app"
    fi
    macos_unquarantine
    install_link
    path_help
    printf '\n'
    case "$apps_dir" in
        /Applications | "$HOME/Applications") where="Open it from Launchpad or the Applications folder" ;;
        *) where="Open $app" ;;
    esac
    if [ "$fancy" = yes ]; then
        ready_card "Hyperbox is installed." "$where, or run: hyperbox" \
            "It updates itself. Run this installer again to repair it."
    else
        say "${bold}Hyperbox is installed.${reset} $where, or run: hyperbox"
        note "It updates itself. Run this installer again to repair it."
    fi
    if [ "$gatekeeper" = yes ]; then
        printf '\n'
        warn "This build is not notarized by Apple, so the first open asks you to allow it:"
        note "open Hyperbox once, click Done, then System Settings > Privacy & Security > Open Anyway."
    fi
    printf '\n'
}

macos_running() {
    have pgrep && pgrep -f -- "^$app/Contents/MacOS/hyperbox( |\$)" >/dev/null 2>&1
}

# The app at $app updates itself, so it can be newer than the release this installs (an older
# --version, or a release that is still on its way): leave it as it is. Sets `installed`.
macos_check_installed() {
    installed=""
    [ -d "$app" ] && [ -n "$release_version" ] || return 0
    installed=$(plutil -extract CFBundleShortVersionString raw -o - "$app/Contents/Info.plist" 2>/dev/null) || installed=""
    [ -n "$installed" ] && ! version_ge "$release_version" "$installed" || return 0
    say "Hyperbox $installed is installed at $app, newer than $release_version. ${bold}Nothing to do.${reset}"
    printf '\n'
    exit 0
}

# Hyperbox is signed with its own certificate, not notarized by Apple, so Gatekeeper blocks a copy
# that carries the download quarantine (a DMG from the browser). curl sets none; a copy that has
# one (dragged from such a DMG, then repaired here) is the release this run checked, so the
# installer takes the quarantine off. Sets `gatekeeper` when it stays.
macos_unquarantine() {
    gatekeeper=no
    xattr -p com.apple.quarantine "$app/Contents/MacOS/hyperbox" >/dev/null 2>&1 || return 0
    if xattr -dr com.apple.quarantine "$app" 2>/dev/null; then
        ok "Removed the download quarantine, so Hyperbox opens with no Gatekeeper prompt."
    elif ! spctl --assess --type execute "$app" >/dev/null 2>&1; then
        gatekeeper=yes
    fi
}

macos_unmount() {
    [ -n "${mount_dir:-}" ] && [ -d "$mount_dir" ] || return 0
    hdiutil detach -quiet "$mount_dir" 2>/dev/null || true
}

macos_uninstall() {
    if have pgrep && pgrep -f -- "^$app/Contents/MacOS/hyperbox( |\$)" >/dev/null 2>&1; then
        err "Hyperbox is running." "Quit it first (Hyperbox > Quit, or Cmd+Q), then run this again."
    fi
    removed=0
    if [ -d "$app" ]; then
        rm -rf "$app"
        ok "Removed $app"
        removed=1
    fi
    if [ -L "$link" ] && [ "$(readlink "$link")" = "$app/Contents/MacOS/hyperbox" ]; then
        rm -f "$link"
        ok "Removed $link"
    fi
    if [ "$removed" = 0 ]; then
        say "Hyperbox was not installed in $apps_dir; nothing to remove."
        printf '\n'
        return
    fi
    printf '\n'
    ok "${bold}Hyperbox is removed.${reset}"
    note "Your mail, settings and secrets stay. To remove them too (this cannot be undone):"
    cmd "rm -rf ~/.hyperbox"
    note "The secrets are in Keychain Access, under $APP_ID."
    printf '\n'
}

linux_main() {
    [ "$arch" = x86_64 ] || GLIBC_MIN=$GLIBC_MIN_AARCH64
    data_home="${XDG_DATA_HOME:-$HOME/.local/share}"
    config_home="${XDG_CONFIG_HOME:-$HOME/.config}"
    install_dir=$(dir_path HYPERBOX_INSTALL_DIR "${HYPERBOX_INSTALL_DIR:-$HOME/Applications}") || exit 1
    app="$install_dir/Hyperbox.AppImage"
    # Where the installers before ~/Applications put it. That copy is this installer's own: an
    # install moves it, an uninstall removes it.
    old_app=""
    [ -n "${HYPERBOX_INSTALL_DIR:-}" ] || old_app="$HOME/.local/share/hyperbox/Hyperbox.AppImage"
    bin_dir=$(dir_path HYPERBOX_BIN_DIR "${HYPERBOX_BIN_DIR:-$HOME/.local/bin}") || exit 1
    link="$bin_dir/hyperbox"
    entry="$data_home/applications/$APP_ID.desktop"
    service="$data_home/dbus-1/services/$APP_ID.service"

    case "$action" in
        install) linux_install ;;
        uninstall) linux_uninstall ;;
    esac
}

linux_install() {
    check_glibc
    have curl || have wget || err "This installer needs curl or wget." "Install curl with your package manager, then run it again."
    have sha256sum || have shasum || have openssl || err "This installer needs sha256sum to check the download." "Install coreutils, then run it again."
    move_old_copy

    releases="${HYPERBOX_RELEASE_BASE_URL:-https://github.com/$REPO/releases}"
    while [ "${releases%/}" != "$releases" ]; do releases=${releases%/}; done
    if [ -n "$version" ]; then
        base="$releases/download/v$version"
        label="Hyperbox $version"
    else
        base="$releases/latest/download"
        label="the latest Hyperbox"
    fi
    mkdir -p "$install_dir" || err "Cannot make $install_dir." "Check that you can write to its parent folder."
    # A folder next to the AppImage: the download goes in place with one rename, and a large
    # download does not fill /tmp.
    tmp=$(mktemp -d "$install_dir/.install.XXXXXX")
    mount_pid="" mount_dir=""
    trap 'stop_output; unmount; rm -rf "$tmp"; rmdir "$install_dir" 2>/dev/null || true' EXIT
    trap 'exit 130' INT TERM

    spin_start "Finding $label"
    if ! fetch "$base/SHA256SUMS" "$tmp/SHA256SUMS" 2>"$tmp/error"; then
        if [ -n "$version" ]; then
            err "Cannot download Hyperbox $version." "Check the version on https://github.com/$REPO/releases and your network, then run this again."
        fi
        err "Cannot download the list of files from $releases." "Check your network, then run this again."
    fi
    find_asset "linux-$arch" AppImage
    check_aur
    check_installed
    if have pacman && [ "$aur" = no ]; then
        say "Arch Linux: the AUR package is the native choice (pacman updates it):"
        cmd "yay -S hyperbox-bin"
        say "Installing the AppImage."
    fi

    [ ! -f "$app" ] || spin_start "Checking the installed copy"
    if [ -f "$app" ] && [ "$(sha256 "$app")" = "$expected" ]; then
        ok "$label is installed already; checking the rest."
    else
        download "$base/$asset" "$tmp/$asset" ||
            err "The download did not finish." "Check your network, then run this again: it starts from the beginning."
        if [ "$fancy" = yes ]; then
            mb "$got"
            ok "Downloaded $label ($mb in $took)."
        fi
        spin_start "Checking the SHA-256 of the download"
        actual=$(sha256 "$tmp/$asset")
        if [ "$actual" != "$expected" ]; then
            err "The download is not the file of the release (SHA-256 is $actual, the release says $expected). Nothing was installed." \
                "Run this again. If it happens again, tell us: https://github.com/$REPO/issues"
        fi
        ok "Checksum OK."
        chmod 755 "$tmp/$asset"
        mv -f "$tmp/$asset" "$app"
        ok "Installed $app"
    fi

    install_link

    if fuse_ok; then
        inspect
        register
    else
        fuse_help
    fi
    appimagelauncher_help
    gapplication_help
    path_help
    session_help
    printf '\n'
    if [ "$fancy" = yes ]; then
        name="Hyperbox${app_version:+ $app_version}"
        if [ "$registered" = yes ]; then
            ready_card "$name is ready." "Start it from your launcher, or run: hyperbox" \
                "It updates itself. Run this installer again to repair it."
        else
            ready_card "$name is installed." "Run: hyperbox" "The first start adds Hyperbox to your launcher." \
                "It updates itself. Run this installer again to repair it."
        fi
    else
        if [ "$registered" = yes ]; then
            say "${bold}Hyperbox is ready.${reset} Start it from your launcher, or run: hyperbox"
        else
            say "${bold}Hyperbox is installed.${reset} Run: hyperbox"
            note "The first start adds Hyperbox to your launcher."
        fi
        note "It updates itself. Run this installer again to repair it."
    fi
    if [ "$aur" = yes ]; then
        printf '\n'
        warn "Two copies of Hyperbox are installed now: the AUR package and this AppImage. Keep only one."
        note "To remove the AUR package: sudo pacman -R hyperbox-bin"
        note "To remove this one: curl -fsSL https://hyperbox.email/install.sh | sh -s -- --uninstall"
    fi
    printf '\n'
}

# The AppImage of an older installer moves to $app with one rename, so the person keeps one copy.
# The launcher entry names the old path until `--register` writes it again (the entry has the
# AppImage's marker, so the app takes it over).
move_old_copy() {
    [ -n "$old_app" ] && [ -f "$old_app" ] && [ ! -L "$old_app" ] && [ ! -e "$app" ] || return 0
    if running "$old_app"; then
        err "Hyperbox is running from $old_app." \
            "Quit it first (tray menu > Quit, or Ctrl+Q), then run this again: it moves Hyperbox to $install_dir."
    fi
    mkdir -p "$install_dir" || err "Cannot make $install_dir." "Check that you can write to its parent folder."
    mv "$old_app" "$app" || err "Cannot move $old_app to $app." "Check that you can write to $install_dir."
    rmdir "${old_app%/*}" 2>/dev/null || true
    ok "Moved Hyperbox to $app"
}

# running PATH: a Hyperbox runs from the AppImage at PATH. The running app's command line starts
# with the AppImage's path; its name is not "hyperbox".
running() {
    have pgrep && pgrep -f -- "^$1( |\$)" >/dev/null 2>&1
}

# --- what is installed -----------------------------------------------------------------------

# The AUR package updates itself with pacman: a second copy means two updaters and two launcher
# entries. Without --force, say so and stop. Sets `aur`.
check_aur() {
    aur=no
    if have pacman && pacman -Q hyperbox-bin >/dev/null 2>&1; then
        aur=yes
    fi
    [ "$aur" = yes ] || return 0
    if [ "$force" = yes ]; then
        warn "Hyperbox is installed with pacman (hyperbox-bin) already."
        say "--force: installing the AppImage too."
        return 0
    fi
    say "Hyperbox is installed with pacman (hyperbox-bin). Update it with:"
    cmd "yay -Syu hyperbox-bin"
    say "${bold}Nothing to do.${reset}"
    note "To install the AppImage anyway (two copies, two updaters), add --force:"
    note "curl -fsSL https://hyperbox.email/install.sh | sh -s -- --force"
    printf '\n'
    exit 0
}

# The AppImage at $app updates itself, so it can be newer than the release this installs (an
# older --version, or a release that is still on its way): leave it as it is.
check_installed() {
    [ -f "$app" ] && [ -n "$release_version" ] || return 0
    installed=$(appimage_version "$app")
    [ -n "$installed" ] && ! version_ge "$release_version" "$installed" || return 0
    say "Hyperbox $installed is installed at $app, newer than $release_version. ${bold}Nothing to do.${reset}"
    printf '\n'
    exit 0
}

# appimage_version PATH: the version of the Hyperbox AppImage at PATH (its Velopack sq.version),
# empty when it cannot be read (no FUSE, a file that does not start).
appimage_version() {
    fuse_ok && [ -x "$1" ] || return 0
    mount_appimage "$1" && sed -n 's:.*<version>\(.*\)</version>.*:\1:p' "$mount_dir/usr/bin/sq.version" 2>/dev/null
    unmount
}

check_glibc() {
    glibc=$(getconf GNU_LIBC_VERSION 2>/dev/null | awk '{ print $2 }') || glibc=""
    if [ -z "$glibc" ]; then
        err "This system has no glibc (Alpine and other musl systems): the AppImage needs it." \
            "Use a glibc distribution, or build from source: https://github.com/$REPO"
    fi
    version_ge "$glibc" "$GLIBC_MIN" ||
        err "Hyperbox needs glibc $GLIBC_MIN or later; this system has $glibc." \
            "Ubuntu 22.04, Debian 12, Fedora 36 and later have it."
}

install_link() {
    mkdir -p "$bin_dir"
    if [ -e "$link" ] && [ ! -L "$link" ]; then
        warn "$link is another install of Hyperbox (not a link); it stays."
        note "Remove it to use this one from a terminal: rm $link"
        return
    fi
    if [ "$os" = macos ]; then
        ln -sfn "$app/Contents/MacOS/hyperbox" "$link"
    else
        ln -sfn "$app" "$link"
    fi
}

# The AppImage runtime (static type2-runtime) needs /dev/fuse and fusermount3 or fusermount; it
# does not need libfuse2.
fuse_ok() {
    [ -e /dev/fuse ] && { have fusermount3 || have fusermount; }
}

fuse_help() {
    registered=no
    if [ ! -e /dev/fuse ] && { have fusermount3 || have fusermount; }; then
        warn "FUSE is installed, but /dev/fuse is missing (a container, or the fuse module is off)."
        note "Load it with: sudo modprobe fuse"
    else
        warn "The AppImage needs FUSE to start, and this system has no fusermount. Install it:"
        if have apt-get; then cmd "sudo apt install fuse3"
        elif have dnf; then cmd "sudo dnf install fuse3"
        elif have zypper; then cmd "sudo zypper install fuse3"
        elif have pacman; then cmd "sudo pacman -S fuse3"
        else cmd "the package \"fuse3\" (it gives fusermount3)"
        fi
    fi
    note "Then run this installer again: it checks the libraries and adds Hyperbox to your"
    note "launcher. Without FUSE (slower start):"
    note "APPIMAGE_EXTRACT_AND_RUN=1 hyperbox"
}

# Mounts the AppImage once: its version, and the system libraries it needs (like `ldd`).
# mount_appimage PATH: mounts the AppImage at PATH with its runtime (in $mount_dir); fails when it
# cannot. `unmount` ends the mount.
mount_appimage() {
    # Empty before the start: the background job opens the file later than the wait below reads it.
    : >"$tmp/mount"
    "$1" --appimage-mount >"$tmp/mount" 2>/dev/null &
    mount_pid=$!
    tries=0
    while [ ! -s "$tmp/mount" ] && [ $tries -lt 50 ] && kill -0 "$mount_pid" 2>/dev/null; do
        sleep 0.2
        tries=$((tries + 1))
    done
    mount_dir=$(head -n 1 "$tmp/mount")
    [ -n "$mount_dir" ] && [ -d "$mount_dir/usr" ]
}

inspect() {
    app_version=""
    spin_start "Checking the libraries"
    if mount_appimage "$app"; then
        dir=$mount_dir
        app_version=$(sed -n 's:.*<version>\(.*\)</version>.*:\1:p' "$dir/usr/bin/sq.version" 2>/dev/null) || true
        if have ldd; then
            missing=$(for f in "$dir/usr/bin/hyperbox" "$dir"/usr/plugins/platforms/*.so; do
                [ -f "$f" ] && ldd "$f" 2>/dev/null
            done | sed -n 's/^[[:space:]]*\(.*\) => not found$/\1/p' | sort -u)
            if [ -n "$missing" ]; then
                warn "This system misses libraries that Hyperbox needs:"
                printf '%s\n' "$missing" | sed 's/^/      /'
                if have apt-get; then note "Find their packages with: apt-file search <name>"
                elif have dnf; then note "Find their packages with: dnf provides <name>"
                elif have zypper; then note "Find their packages with: zypper search --provides <name>"
                elif have pacman; then note "Find their packages with: pacman -F <name>"
                fi
                note "Install them, or Hyperbox will not start."
            else
                ok "Libraries: all found."
            fi
        fi
    else
        warn "Cannot mount the AppImage to check it; FUSE may not work here."
    fi
    spin_stop
    unmount
}

# Ends the mount of inspect, also when the installer stops in it (the EXIT trap). The runtime
# starts a FUSE process of its own (it leaves the process group), which ends only when the folder
# is unmounted; then the runtime that waits for it.
unmount() {
    if [ -n "$mount_dir" ] && grep -qF " $mount_dir " /proc/self/mounts 2>/dev/null; then
        fusermount3 -u "$mount_dir" 2>/dev/null || fusermount -u "$mount_dir" 2>/dev/null ||
            fusermount3 -uz "$mount_dir" 2>/dev/null || fusermount -uz "$mount_dir" 2>/dev/null || true
    fi
    if [ -n "$mount_pid" ]; then
        kill "$mount_pid" 2>/dev/null || true
        wait "$mount_pid" 2>/dev/null || true
    fi
    mount_pid="" mount_dir=""
}

# The launcher entry, the D-Bus service file and the icons, from the AppImage itself.
register() {
    registered=no
    if [ -z "$app_version" ] || ! version_ge "$app_version" "$REGISTER_SINCE"; then
        return
    fi
    spin_start "Adding Hyperbox to your launcher"
    status=0
    "$app" --register >"$tmp/register" 2>&1 || status=$?
    case "$status" in
        0) registered=yes; ok "Added Hyperbox to your launcher." ;;
        2)
            warn "Your launcher has the entry of another Hyperbox install; it stays:"
            note "$entry"
            note "Remove it, then run this installer again, to use this one."
            ;;
        *)
            warn "Cannot add Hyperbox to your launcher:"
            sed 's/^/      /' "$tmp/register"
            note "The first start tries again."
            ;;
    esac
}

# AppImageLauncher added its own entry for an AppImage before 0.1.2, which says
# X-AppImage-Integrate=false (packaging/appimage/build.sh): a second "Hyperbox" in the launcher.
# It is the person's file; only show it.
appimagelauncher_help() {
    for old in "$data_home"/applications/appimagekit_*-Hyperbox.desktop; do
        [ -f "$old" ] || continue
        warn "AppImageLauncher added a second Hyperbox entry to your launcher. To remove it:"
        cmd "rm \"$old\""
    done
}

# The launcher entry asks a running Hyperbox over D-Bus with gapplication (GLib); without it, a
# launch starts the AppImage, which then hands over to the running Hyperbox: seconds, not ms.
gapplication_help() {
    have gapplication && return 0
    warn "gapplication (GLib) is missing: Hyperbox starts, but opening it while it runs is slower."
    if have apt-get; then cmd "sudo apt install libglib2.0-bin"
    elif have dnf; then cmd "sudo dnf install glib2"
    elif have zypper; then cmd "sudo zypper install glib2-tools"
    elif have pacman; then cmd "sudo pacman -S glib2"
    else cmd "the package that gives gapplication (GLib)"
    fi
}

path_help() {
    case ":$PATH:" in
        *":$bin_dir:"*) return ;;
    esac
    [ -L "$link" ] || return 0
    warn "$bin_dir is not on your PATH, so \"hyperbox\" does not run from a terminal yet. Add it:"
    # \$HOME in the line that goes in the shell's config, when the folder is in the home folder.
    shown=$bin_dir
    case "$bin_dir" in
        "$HOME"/*) shown="\$HOME${bin_dir#"$HOME"}" ;;
    esac
    case "${SHELL:-}" in
        */zsh) cmd "echo 'export PATH=\"$shown:\$PATH\"' >> ~/.zshrc && . ~/.zshrc" ;;
        */fish) cmd "fish_add_path -U \"$bin_dir\"" ;;
        *) cmd "echo 'export PATH=\"$shown:\$PATH\"' >> ~/.bashrc && . ~/.bashrc" ;;
    esac
}

# A desktop without a keyring of its own needs one before the first account.
session_help() {
    case "${XDG_CURRENT_DESKTOP:-}" in
        *sway* | *Hyprland* | *i3* | *niri* | *river*)
            note "On ${XDG_CURRENT_DESKTOP}, start a keyring (gnome-keyring or KeePassXC) before you add an account."
            ;;
    esac
}

# --- uninstall --------------------------------------------------------------------------------

# names_app FILE: a launcher file names this installer's AppImage, at $app or at $old_app.
names_app() {
    for p in "$app" ${old_app:+"$old_app"}; do
        if grep -qxF "TryExec=$p" "$1" || grep -qF "\"$p\"" "$1"; then
            return 0
        fi
    done
    return 1
}

linux_uninstall() {
    if running "$app" || { [ -n "$old_app" ] && running "$old_app"; }; then
        err "Hyperbox is running." "Quit it first (tray menu > Quit, or Ctrl+Q), then run this again."
    fi
    removed=0
    if [ -e "$app" ]; then
        rm -f "$app"
        ok "Removed $app"
        removed=1
    fi
    rmdir "$install_dir" 2>/dev/null || true
    if [ -n "$old_app" ] && [ -f "$old_app" ] && [ ! -L "$old_app" ]; then
        rm -f "$old_app"
        ok "Removed $old_app"
        rmdir "${old_app%/*}" 2>/dev/null || true
        removed=1
    fi
    if [ -L "$link" ] && { [ "$(readlink "$link")" = "$app" ] || { [ -n "$old_app" ] && [ "$(readlink "$link")" = "$old_app" ]; }; }; then
        rm -f "$link"
        ok "Removed $link"
    fi

    # The launcher files: only the ones that the AppImage at this path (or the old one) wrote
    # (the same test as the app: a tool that edits desktop entries may drop the marker, not the
    # path).
    owned=no
    if [ -f "$entry" ]; then
        if names_app "$entry" || { grep -qx "$MARKER" "$entry" && ! grep -q '^TryExec=' "$entry"; }; then
            owned=yes
        else
            warn "The launcher entry $entry is of another install; it stays."
        fi
    elif [ -f "$service" ] && names_app "$service"; then
        owned=yes
    fi
    if [ "$owned" = yes ]; then
        rm -f "$entry" "$service"
        for icon in "$data_home"/icons/hicolor/*/apps/"$APP_ID".* "$data_home"/icons/hicolor/*/apps/"$APP_ID"-*; do
            [ -f "$icon" ] && rm -f "$icon"
        done
        hicolor="$data_home/icons/hicolor"
        if [ -f "$hicolor/icon-theme.cache" ]; then
            gtk-update-icon-cache -f -t -q "$hicolor" >/dev/null 2>&1 ||
                gtk4-update-icon-cache -f -t -q "$hicolor" >/dev/null 2>&1 ||
                touch "$hicolor" 2>/dev/null || true
        elif [ -d "$hicolor" ]; then
            touch "$hicolor" 2>/dev/null || true
        fi
        if have update-desktop-database && [ -d "$data_home/applications" ]; then
            update-desktop-database "$data_home/applications" >/dev/null 2>&1 || true
        fi
        if have busctl; then
            busctl --user call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus ReloadConfig >/dev/null 2>&1 || true
        elif have dbus-send; then
            dbus-send --session --type=method_call --dest=org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus.ReloadConfig >/dev/null 2>&1 || true
        fi
        ok "Removed the launcher entry, the D-Bus service file and the icons."
        removed=1
    fi
    autostart="$config_home/autostart/$APP_ID.desktop"
    if [ -f "$autostart" ] && { grep -qF "$app" "$autostart" || { [ -n "$old_app" ] && grep -qF "$old_app" "$autostart"; }; }; then
        rm -f "$autostart"
        ok "Removed the start-at-login entry."
    fi
    # Updates that the app downloaded and did not apply.
    if [ -d /var/tmp/velopack/Hyperbox ] && [ -w /var/tmp/velopack/Hyperbox ]; then
        rm -rf /var/tmp/velopack/Hyperbox
        ok "Removed the waiting updates in /var/tmp/velopack/Hyperbox"
    fi
    if [ "$removed" = 0 ]; then
        say "Hyperbox was not installed by this installer; nothing to remove."
        printf '\n'
        return
    fi
    printf '\n'
    ok "${bold}Hyperbox is removed.${reset}"
    note "Your mail, settings and secrets stay. To remove them too (this cannot be undone):"
    note "  data:       rm -rf \"$HOME/.hyperbox\""
    note "  Qt cache:   rm -rf \"${XDG_CACHE_HOME:-$HOME/.cache}/Hyperbox\""
    note "  secrets:    secret-tool clear application hyperbox"
    printf '\n'
}

main "$@"
