#!/usr/bin/env bash
# Builds this checkout and installs it for the current user (Linux): the CLI and daemon into
# ~/.cargo/bin, the desktop app into ~/.local/opt/lemusync (linked as ~/.cargo/bin/lemusync-gui)
# with a desktop entry and icon. Spec: docs/specs/release.md §Local install.
#
#   scripts/install-local.sh            build and install (also: just install-local)
#   scripts/install-local.sh --dry-run  print the steps, change nothing
#
# Never touches config, keys, state or saves. Refuses while an emulator or the app runs. The
# old binaries are kept as *.bak-<YYYYMMDD> (a later build the same day gets
# *.bak-<YYYYMMDD-HHMMSS>; no backup is ever overwritten) and the old app bundle as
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
export PATH="$PATH:$HOME/development/flutter/bin"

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

# Exits if an emulator runs. Called at the start and again right before the service stops,
# since the build takes minutes.
refuse_if_emulator_runs() {
  local running=() name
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
}

# Exits if the desktop app runs: its bundle is about to be swapped under it.
refuse_if_app_runs() {
  if pgrep -x lemusync-gui >/dev/null 2>&1; then
    echo "The LemuSync app is open. Close it and run this again." >&2
    exit 1
  fi
}

refuse_if_emulator_runs

if ((!dry)); then
  for tool in cargo flutter; do
    command -v "$tool" >/dev/null || { echo "$tool is not on PATH" >&2; exit 1; }
  done
fi

# Cargo's target folder may be elsewhere (CARGO_TARGET_DIR, .cargo/config.toml): ask cargo.
target="$(cargo metadata --format-version 1 --no-deps --manifest-path "$repo/Cargo.toml" |
  sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')"
[[ -n $target ]] || { echo "could not read cargo's target directory" >&2; exit 1; }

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
    if [[ ! -e $bin/$b.bak-$stamp ]]; then
      run cp -p "$bin/$b" "$bin/$b.bak-$stamp"
    elif cmp -s "$bin/$b" "$bin/$b.bak-$stamp"; then
      echo "    $b.bak-$stamp already holds the installed build: kept"
    else
      extra="$bin/$b.bak-$(date +%Y%m%d-%H%M%S)"
      if [[ -e $extra ]]; then
        echo "    $extra already exists: kept" >&2
      else
        run cp -p "$bin/$b" "$extra"
      fi
    fi
  fi
done

restart=0
started_at=""
start_again() {
  if ((restart)); then
    step "Start $unit"
    started_at="$(date +%s)"
    run systemctl --user start "$unit" || echo "    could not start $unit" >&2
  fi
}
trap start_again EXIT

# Both checked again here, before anything stops: a refusal never leaves the daemon stopped.
refuse_if_app_runs
refuse_if_emulator_runs
if command -v systemctl >/dev/null && systemctl --user is-active --quiet "$unit"; then
  step "Stop $unit"
  restart=1
  run systemctl --user stop "$unit"
fi

step "Install the CLI and the daemon into $bin"
for b in lemusync lemusyncd; do
  # A copy next to the target, then a rename: a crash never leaves half a binary.
  run install -m 0755 "$target/release/$b" "$bin/.$b.new"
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
# Exec= is built in bash, not with a sed replacement (the path may hold | & or \). Per the
# desktop entry spec: a path with a reserved character is quoted, and inside the quotes
# \ " ` $ get a backslash; then every \ is doubled, since the value is itself an escaped
# string; a literal % is written %%.
gui_path="$opt/lemusync-gui"
exec_arg=${gui_path//%/%%}
if [[ $gui_path == *[[:space:]\"\'\\\>\<\~\|\&\;\$\*\?\#\(\)\`]* ]]; then
  exec_arg=${exec_arg//\\/\\\\}
  exec_arg=${exec_arg//\"/\\\"}
  exec_arg=${exec_arg//\`/\\\`}
  exec_arg=${exec_arg//\$/\\\$}
  exec_arg=${exec_arg//\\/\\\\}
  exec_arg="\"$exec_arg\""
fi
entry=""
while IFS= read -r line || [[ -n $line ]]; do
  if [[ $line == Exec=* ]]; then
    line="Exec=$exec_arg"
  fi
  entry+="$line"$'\n'
done <"$repo/packaging/linux/$app_id.desktop"
entry="${entry%$'\n'}"
if ((dry)); then
  printf '+ write %q:\n%s\n' "$desktop" "$entry"
else
  printf '%s\n' "$entry" >"$desktop.new"
  mv -f "$desktop.new" "$desktop"
fi

start_again
restart=0

step "Check"
# Wait (up to 20 s) for the restarted daemon before `status` and `doctor`. Not by running
# `lemusync`: while the daemon doesn't answer yet, a command runs in-process and takes the data
# lock, and the starting daemon exits "already running" (systemd retries it). The daemon creates
# its socket only after it holds the lock and removes it on a clean stop, so a socket newer than
# the start means it is up.
sock="${XDG_RUNTIME_DIR:-}/lemusync/daemon.sock"
if ((!dry)) && [[ -n $started_at && -n ${XDG_RUNTIME_DIR:-} ]]; then
  for _ in $(seq 1 40); do
    if [[ -S $sock ]] && (($(stat -c %Y "$sock" 2>/dev/null || echo 0) >= started_at)); then
      break
    fi
    sleep 0.5
  done
fi
run "$bin/lemusync" status || true
run "$bin/lemusync" doctor || true
