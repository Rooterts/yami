#!/usr/bin/env bash
# One command before every commit: build without warnings, i18n (static + every panel rendered
# in English), the English and Russian docs in step, shell syntax, niri config,
# installer dry run in a throwaway HOME.
# Touches nothing outside the repo and the temp dir. Usage: tools/check.sh [--fast]
#   --fast  skip the installer dry run
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
FAST=0
[[ ${1:-} == --fast ]] && FAST=1
fail=0
step() { printf '\e[1m── %s\e[0m\n' "$1"; }
bad() { printf '\e[31m✗ %s\e[0m\n' "$1"; fail=1; }
ok() { printf '\e[32m✓ %s\e[0m\n' "$1"; }

# fast linker when available (mold → lld)
if [[ -z ${CARGO_ENCODED_RUSTFLAGS:-} ]]; then
  for _ld in mold lld; do
    if command -v "ld.$_ld" >/dev/null 2>&1 || command -v "$_ld" >/dev/null 2>&1; then
      if "${CC:-cc}" "-fuse-ld=$_ld" -Wl,--version -o /dev/null >/dev/null 2>&1; then
        export RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }-C link-arg=-fuse-ld=$_ld"
        break
      fi
    fi
  done
fi
[[ -z ${RUSTC_WRAPPER:-} ]] && command -v sccache >/dev/null 2>&1 && export RUSTC_WRAPPER=sccache

step "build (release, warnings are errors)"
out="$(cargo build --release --locked --workspace --message-format short --manifest-path "$ROOT/shell/Cargo.toml" 2>&1)"
if [[ $? -ne 0 ]]; then
  printf '%s\n' "$out" | grep -E '^(error|.*: error)' | head -20
  bad "build failed"
elif grep -q 'warning:' <<<"$out"; then
  grep 'warning:' <<<"$out" | grep -v 'generated [0-9]* warning' | head -20
  bad "build has warnings"
else
  ok "build"
fi
BIN="$ROOT/shell/target/release/yami-shell"

step "versions"
want="$(cat "$ROOT/VERSION")"
vbad=0
for f in "$ROOT"/shell/Cargo.toml "$ROOT"/shell/*/Cargo.toml; do
  [[ -f $f ]] || continue
  # yami-px has its own version: the modules take it by the tag px-vX.Y.Z (see shell/px/Cargo.toml)
  [[ $f == */shell/px/Cargo.toml ]] && continue
  v="$(sed -n '0,/^version = "\(.*\)"/s//\1/p' "$f")"
  [[ $v == "$want" ]] || { echo "${f#"$ROOT"/}: $v, VERSION: $want"; vbad=1; }
done
((vbad)) && bad "crate versions differ from VERSION (tools/release.sh sets them)" || ok "every crate is $want"

step "i18n"
DEV="$ROOT/shell/target/release/yami-dev"
"$DEV" check-i18n || bad "static i18n"
# README, CHANGELOG, docs/* and their .ru.md twins: one skeleton, links, anchors
"$DEV" check-docs && ok "docs: English and Russian in step" || bad "docs EN/RU (yami-dev check-docs)"
# every language in parallel: --fit checks layout overflow, and --lang en / pt-BR also fail on untranslated text
langs=(ru en pt-BR es de fr uk pl)
if [[ -x $BIN ]]; then
  pids=()
  for lang in "${langs[@]}"; do
    "$BIN" shot --defaults --fit --lang "$lang" -o "$TMP/$lang" >"$TMP/fit-$lang.log" 2>&1 &
    pids+=("$!")
  done
  fit=0
  for i in "${!langs[@]}"; do
    lang="${langs[$i]}"
    if ! wait "${pids[$i]}"; then
      echo "[$lang]"
      grep -E "layout:|untranslated" "$TMP/fit-$lang.log" | head -10
      fit=1
    fi
  done
  ((fit)) && bad "yami-shell shot --fit (untranslated text or layout overflow)" || ok "yami-shell shot --fit: all eight languages, every text fits"
else
  bad "yami-shell binary missing"
fi
# the services' windows (yami-agents): both looks, all eight languages in parallel
AG="$ROOT/shell/target/release/yami-agents"
printf '{"preset":"plain"}\n' >"$TMP/plain.json"
printf '{"preset":"yami","palette":"ash"}\n' >"$TMP/yami.json"
ag=0
if [[ -x $AG ]]; then
  ag_pids=() ag_tags=()
  for look in plain yami; do
    for lang in "${langs[@]}"; do
      YAMI_STYLE="$TMP/$look.json" "$AG" shot --lang "$lang" -o "$TMP/ag-$look-$lang" >"$TMP/ag-$look-$lang.log" 2>&1 &
      ag_pids+=("$!")
      ag_tags+=("$look-$lang")
    done
  done
  for i in "${!ag_pids[@]}"; do
    if ! wait "${ag_pids[$i]}"; then
      tail -5 "$TMP/ag-${ag_tags[$i]}.log"
      ag=1
    fi
  done
  ((ag)) && bad "yami-agents shot" || ok "yami-agents shot: plain and yami, every language"
else
  bad "yami-agents binary missing"
fi
step "unit tests"
cargo test --release --locked --workspace --quiet --manifest-path "$ROOT/shell/Cargo.toml" >"$TMP/test.log" 2>&1 && ok "cargo test" || { tail -20 "$TMP/test.log"; bad "cargo test"; }
# a package manager's build (Nix, distro packages): the updater is off (docs/PACKAGING.md)
cargo test --release --locked -p yami-shell --features package-managed --quiet --manifest-path "$ROOT/shell/Cargo.toml" package_manager_owns_updates >"$TMP/managed.log" 2>&1 && ok "cargo test (package-managed)" || { tail -20 "$TMP/managed.log"; bad "cargo test --features package-managed"; }

step "scripts"
for f in "$ROOT"/install.sh "$ROOT"/installer/*.sh "$ROOT"/installer/lang/*.sh "$ROOT"/tools/*.sh "$ROOT"/packaging/*.sh; do
  bash -n "$f" || bad "syntax: ${f#"$ROOT"/}"
done
if command -v shellcheck >/dev/null; then
  shellcheck -S error -x "$ROOT"/install.sh "$ROOT"/installer/*.sh "$ROOT"/installer/lang/*.sh "$ROOT"/tools/*.sh "$ROOT"/packaging/*.sh || bad "shellcheck"
fi
ok "scripts parsed"

# checks of a local checkout that are not part of the repository
if [[ -x $ROOT/tools/check.local.sh ]]; then
  step "local"
  "$ROOT/tools/check.local.sh" || bad "tools/check.local.sh"
fi

step "niri config"
if command -v niri >/dev/null; then
  # what a new home gets: the starting config.kdl with yami's part (base, binds, rules) through one
  # include, and a config of one's own with the include line added at its top
  h="$TMP/niri-home"
  box=(env -u DBUS_SESSION_BUS_ADDRESS -u NIRI_CONFIG HOME="$h" XDG_CONFIG_HOME= XDG_STATE_HOME= XDG_CACHE_HOME= XDG_DATA_HOME= XDG_RUNTIME_DIR="$h" NIRI_SOCKET= WAYLAND_DISPLAY=)
  mkdir -p "$h"
  if "${box[@]}" "$BIN" niri connect >/dev/null && "${box[@]}" "$BIN" niri write && "${box[@]}" niri validate -c "$h/.config/niri/config.kdl" >/dev/null 2>&1; then
    ok "the starting config with yami's part validates"
  else
    bad "niri validate: the starting config"
  fi
  printf '// mine\ninput {\n}\nbinds {\n    Mod+Space { spawn "true"; }\n}\n' >"$h/.config/niri/config.kdl"
  if "${box[@]}" "$BIN" niri connect >/dev/null && grep -q "yami/niri/yami.kdl" "$h/.config/niri/config.kdl" && "${box[@]}" niri validate -c "$h/.config/niri/config.kdl" >/dev/null 2>&1; then
    ok "a config of one's own with yami's line validates"
  else
    bad "niri validate: a config of one's own with yami's line"
  fi
else
  echo "niri not installed, skipped"
fi

if ((!FAST)); then
  step "installer dry run (throwaway HOME)"
  mkdir -p "$TMP/home"
  # a first install, the same with root (the plan only: --dry-run never asks for it), an update
  for args in "--no-sudo" "" "--update" "--full" "--apply files\ shot\ agents" "--lang pt-BR --no-sudo" "--lang de --full"; do
    eval "argv=($args)"
    if HOME="$TMP/home" NIRI_SOCKET='' XDG_CONFIG_HOME='' XDG_CACHE_HOME='' XDG_STATE_HOME='' XDG_DATA_HOME='' \
      timeout 60 "$ROOT/install.sh" --yes --dry-run --no-anim --lang en "${argv[@]}" >"$TMP/dry.log" 2>&1; then
      ok "install.sh --dry-run $args"
    else
      tail -20 "$TMP/dry.log"
      bad "install.sh --dry-run $args"
    fi
  done
fi

echo
if ((fail)); then
  printf '\e[31mcheck: FAILED\e[0m\n'
  exit 1
fi
printf '\e[32mcheck: all good\e[0m\n'
