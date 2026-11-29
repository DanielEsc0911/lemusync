#!/usr/bin/env bash
# Builds this checkout and installs it for the current user (Linux): the CLI and daemon into
# ~/.cargo/bin, the desktop app into ~/.local/opt/lemusync (linked as ~/.cargo/bin/lemusync-gui)
# with a desktop entry and icon. Spec: docs/specs/release.md §Local install.
#
#   scripts/install-local.sh            build and install (also: just install-local)
#   scripts/install-local.sh --dry-run  print the steps, change nothing
#
# Never touches config, keys, state or saves. Refuses while an emulator runs. The old binaries
# are kept as *.bak-<YYYYMMDD> (the first backup of the day wins) and the old app bundle as
# ~/.local/opt/lemusync.bak. lemusyncd.service is stopped for the swap and started again even
# if a later step fails.
set -euo pipefail

dry=0
case "${1:-}" in
  "") ;;
  --dry-run) dry=1 ;;
  *) echo "usage: $0 [--dry-run]" >&2; exit 2 ;;
esac

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
bin="${CARGO_HOME:-$HOME/.cargo}/bin"
opt="$HOME/.local/opt/lemusync"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
app_id=io.github.danielesc0911.lemusync
desktop="$data/applications/$app_id.desktop"
icon="$data/icons/hicolor/256x256/apps/$app_id.png"
unit=lemusyncd.service
stamp="$(date +%Y%m%d)"

# Runs a command, or prints it with --dry-run.
run() {
  if ((dry)); then
    printf '+'; printf ' %q' "$@"; printf '\n'
  else
    "$@"
  fi
}

step() { printf '==> %s\n' "$*"; }

# Every bundled profile's process names, cut to the 15 characters the kernel keeps (`comm`):
# `pgrep -x` compares against that, so a longer name would never match.
emulator_processes() {
  sed -n 's/^process[[:space:]]*=[[:space:]]*\[\(.*\)\][[:space:]]*$/\1/p' "$repo"/profiles/*.toml |
    tr ',' '\n' | sed -n 's/^[[:space:]]*"\([^"]*\)".*$/\1/p' | cut -c1-15 | sort -u
}

running=()
while IFS= read -r name; do
  [[ -n $name ]] || continue
  if pgrep -x -- "$name" >/dev/null 2>&1; then
    running+=("$name")
  fi
done < <(emulator_processes)
if ((${#running[@]})); then
  echo "An emulator is running (${running[*]}). Close it and run this again." >&2
  exit 1
fi

if ((!dry)); then
  for tool in cargo flutter; do
    command -v "$tool" >/dev/null || { echo "$tool is not on PATH" >&2; exit 1; }
  done
fi

step "Build the CLI and the daemon (release)"
run cargo build --release --locked -p lemusync-cli -p lemusync-daemon --manifest-path "$repo/Cargo.toml"
step "Build the desktop app (Linux release bundle)"
case "$(uname -m)" in
  aarch64 | arm64) flutter_arch=arm64 ;;
  *) flutter_arch=x64 ;;
esac
bundle="$repo/app/build/linux/$flutter_arch/release/bundle"
if ((dry)); then
  run sh -c "cd '$repo/app' && flutter build linux --release"
else
  (cd "$repo/app" && flutter build linux --release)
  [[ -x $bundle/lemusync-gui ]] || { echo "no app bundle at $bundle" >&2; exit 1; }
fi

step "Back up the installed CLI and daemon"
run mkdir -p "$bin"
for b in lemusync lemusyncd; do
  if [[ -f $bin/$b && ! -L $bin/$b ]]; then
    if [[ -e $bin/$b.bak-$stamp ]]; then
      echo "    $b.bak-$stamp already exists: kept (first backup of the day)"
    else
      run cp -p "$bin/$b" "$bin/$b.bak-$stamp"
    fi
  fi
done

restart=0
start_again() {
  if ((restart)); then
    step "Start $unit"
    run systemctl --user start "$unit" || echo "    could not start $unit" >&2
  fi
}
trap start_again EXIT

if command -v systemctl >/dev/null && systemctl --user is-active --quiet "$unit"; then
  step "Stop $unit"
  restart=1
  run systemctl --user stop "$unit"
fi

step "Install the CLI and the daemon into $bin"
for b in lemusync lemusyncd; do
  # A copy next to the target, then a rename: a crash never leaves half a binary.
  run install -m 0755 "$repo/target/release/$b" "$bin/.$b.new"
  run mv -f "$bin/.$b.new" "$bin/$b"
done

step "Install the desktop app into $opt"
run mkdir -p "$(dirname "$opt")"
run rm -rf "$opt.new"
run cp -a "$bundle" "$opt.new"
if [[ -e $opt ]]; then
  run rm -rf "$opt.bak"
  run mv "$opt" "$opt.bak"
fi
run mv "$opt.new" "$opt"
run ln -sfn "$opt/lemusync-gui" "$bin/lemusync-gui"

step "Desktop entry and icon"
run mkdir -p "$(dirname "$desktop")" "$(dirname "$icon")"
run install -m 0644 "$repo/packaging/icons/lemusync.png" "$icon"
entry="$(sed "s|^Exec=.*|Exec=\"$opt/lemusync-gui\"|" "$repo/packaging/linux/$app_id.desktop")"
if ((dry)); then
  printf '+ write %q:\n%s\n' "$desktop" "$entry"
else
  printf '%s\n' "$entry" >"$desktop.new"
  mv -f "$desktop.new" "$desktop"
fi

start_again
restart=0

step "Check"
run "$bin/lemusync" status || true
run "$bin/lemusync" doctor || true
