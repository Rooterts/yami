# ./install.sh --uninstall. The shell, its apps and files go, backups come
# back, the login screen goes (login.sh), the settings file stays.
# shellcheck shell=bash

# symlink-safe filter: write transformed content without replacing a symlink with a regular file
_edit_safe() { # file awk_or_sed_args...
  local f=$1 tmp
  shift
  [[ -f $f ]] || return 0
  tmp="$(mktemp "${f%/*}/.yami-edit.XXXXXX")" || return 1
  if "$@" "$f" >"$tmp"; then
    if cmp -s "$tmp" "$f"; then
      rm -f -- "$tmp"
    elif [[ -L $f ]]; then
      cat "$tmp" >"$f" && rm -f -- "$tmp"
    else
      mv -f -- "$tmp" "$f"
    fi
  else
    rm -f -- "$tmp"
    return 1
  fi
}

uninstall() {
  printf '\e[H\e[J'
  banner 1
  say "$(t "удаляю YAMI" "removing YAMI" "removendo YAMI")"
  if ((DRY)); then
    note "$(t "--dry-run: отключение niri/Hyprland, откат тем (recolor --revert), удаление бинарей и кэша (настройки в ~/.config/yami останутся)" "--dry-run: disconnect niri/Hyprland, revert restyling (recolor --revert), remove binaries and caches (settings in ~/.config/yami stay)" "--dry-run: desconectar niri/Hyprland, reverter temas (recolor --revert), remover binários e caches (configurações em ~/.config/yami ficam)")"
    exit 0
  fi
  # refuse while the lock screen is active (would break Hyprland session lock)
  if ((!FORCE)) && [[ -f ${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/yami-locked ]]; then
    warn "$(t "экран заблокирован — не удаляю (используй --force)" "the screen is locked: refusing to uninstall (use --force)" "a tela está bloqueada: não vou desinstalar (use --force)")"
    exit 3
  fi
  if ((!YES)); then
    printf '  %s%s%s %s[%s]%s ' "$T" "$(t "Удалить yami с этой машины? Из конфига niri уйдёт только строка yami, настройки останутся в ~/.config/yami." "Remove yami from this machine? Only yami's line leaves the niri config, the settings stay in ~/.config/yami." "Remover o yami desta máquina? Só a linha do yami sai da configuração do niri; as configurações ficam em ~/.config/yami.")" "$R" "$F" "$(t "y — да, enter — нет" "y yes, enter no" "y sim, enter não")" "$R"
    local a
    read -r a || a=n
    [[ $a =~ ^[yYдД] ]] || bye
  fi
  # acquire the same update.lock as yami update so uninstall and update never race
  mkdir -p "$CACHE"
  local lock_fd=""
  if command -v flock >/dev/null 2>&1; then
    exec {lock_fd}>"$CACHE/update.lock"
    if ! flock -n "$lock_fd"; then
      warn "$(t "сейчас идёт обновление yami — дождись его и повтори" "a yami update is running: wait for it to finish and try again" "uma atualização do yami está em andamento: aguarde terminar e tente de novo")"
      exit 1
    fi
  fi
  local yami_bin=""
  if [[ -x $BIN/yami-shell ]]; then
    yami_bin="$BIN/yami-shell"
  else
    yami_bin="$(command -v yami-shell 2>/dev/null || true)"
  fi
  # первым: скрипт экрана входа лежит в том, что удаляется ниже
  uninstall_login
  # строки yami из конфига niri и Hyprland, пока бинарь ещё есть
  if [[ -n $yami_bin ]]; then
    "$yami_bin" niri disconnect
    { [[ -f $CFG/hypr/hyprland.lua || -f $CFG/hypr/hyprland.conf ]]; } && "$yami_bin" hypr disconnect
    # симметричный откат всех правок перекраски (gsettings, курсоры, KDE/Qt, GTK, kitty, foot, fastfetch, btop, cava, starship, MangoHud, Firefox)
    "$yami_bin" recolor --revert
  else
    # fallback без бинаря: убрать строки include/source yami из конфигов композиторов
    [[ -f $CFG/niri/config.kdl ]] && _edit_safe "$CFG/niri/config.kdl" sed -E '/yami\/niri\/yami\.kdl/d'
    [[ -f $CFG/hypr/hyprland.lua ]] && _edit_safe "$CFG/hypr/hyprland.lua" sed -E '/yami\/hypr\/yami\.lua/d'
    [[ -f $CFG/hypr/hyprland.conf ]] && _edit_safe "$CFG/hypr/hyprland.conf" sed -E '/yami\/hypr\/yami\.conf/d'
  fi
  local me_uid
  me_uid="$(id -u)"
  if pgrep -u "$me_uid" -x yami-shell >/dev/null 2>&1 && [[ -n $yami_bin ]]; then
    "$yami_bin" msg quit 2>/dev/null
  fi
  [[ -x $HOME/.local/lib/yami-niri/yami-niri.sh ]] && "$HOME/.local/lib/yami-niri/yami-niri.sh" off
  # убрать и битую ссылку ~/.local/bin/niri на yami-niri, даже если yami-niri.sh уже удалён
  if [[ -L $BIN/niri ]] && [[ "$(readlink "$BIN/niri" 2>/dev/null || true)" == *yami-niri* ]]; then
    rm -f -- "$BIN/niri"
  fi
  rm -rf -- "$HOME/.local/lib/yami-niri" "$HOME/.local/lib/yami"
  rm -f -- "$BIN/yami-shell" "$BIN/yami" "$STATE/install.json" "$STATE/no-monocraft" "$STATE/update.json" "$STATE/update-keys" \
    "$CFG/environment.d/60-yami-path.conf" "$CFG/systemd/user/niri.service.d/60-yami-path.conf" "$CFG/fontconfig/conf.d/50-yami-pixel.conf" \
    "$CFG"/niri/yami-{local,binds,fx,colors,cursor}.kdl "$CFG/niri/.yami"
  local data="${XDG_DATA_HOME:-$HOME/.local/share}"
  pkill -u "$me_uid" -f 'yami-files --portal' 2>/dev/null
  pkill -u "$me_uid" -x yami-agents 2>/dev/null
  [[ -x $BIN/yami-connect ]] && "$BIN/yami-connect" quit >/dev/null 2>&1
  rm -f -- "$BIN/yami-setup" "$BIN/yami-shot" "$BIN/yami-connect" "$BIN/yami-agents" "$data/applications/yami-connect.desktop" \
    "$data/xdg-desktop-portal/portals/yami-agents.portal" "$data/dbus-1/services/org.freedesktop.impl.portal.desktop.yamiagents.service" \
    "$STATE/first-run" "$STATE/source"
  # ~/.config/yami: its niri and Hyprland parts go, the settings (*.json), themes, templates and scripts stay
  rm -rf -- "$data/yami/modules" "$data/yami/src" "$CFG/yami/niri" "$CFG/yami/hypr"
  # the portal files yami wrote (one without the mark is the user's own — never touch it)
  local pf
  for pf in "$CFG"/xdg-desktop-portal/{niri,hyprland,sway}-portals.conf; do
    head -1 "$pf" 2>/dev/null | grep -q '^# yami:' && rm -f -- "$pf"
  done
  rm -f -- "$BIN/yami-files" "$BIN/yami-view" "$BIN/yami-play" "$data/applications/yami-files.desktop" "$data/applications/yami-view.desktop" "$data/applications/yami-play.desktop" \
    "$data/xdg-desktop-portal/portals/yami.portal" "$data/dbus-1/services/org.freedesktop.impl.portal.desktop.yami.service" "$data/dbus-1/services/org.freedesktop.FileManager1.service" \
    "$CFG/btop/themes/yami.theme" "$CFG/foot/yami-colors.ini" "$CFG/fastfetch/yami-logo.txt" "$CFG/fastfetch/yami.jsonc" "$CFG/kitty/yami-colors.conf" "$CFG/kitty/yami-font.conf"
  # the apps' own icons recolor drew in the palette
  rm -f -- "$data/icons/hicolor/scalable/apps/yami-files.svg" "$data/icons/hicolor/scalable/apps/yami-view.svg" "$data/icons/hicolor/scalable/apps/yami-play.svg" "$data/icons/hicolor/scalable/apps/yami-connect.svg"
  # pixel cursors: yami-<accent>, and yami-<accent>-l for the light theme (POSIX-portable, works on BusyBox)
  local cur_d
  for cur_d in "$data/icons"/yami-*; do
    [[ -d $cur_d && ! -L $cur_d && ${cur_d##*/} =~ ^yami-[0-9a-f]{6}(-l)?$ ]] && rm -rf -- "$cur_d"
  done
  if grep -qs 'Inherits=yami-' "$data/icons/default/index.theme" 2>/dev/null; then
    rm -f -- "$data/icons/default/index.theme"
  fi
  rm -f -- "$data/color-schemes/Yami.colors"
  # the MangoHud config recolor wrote (one without its mark is the user's own)
  head -1 "$CFG/MangoHud/MangoHud.conf" 2>/dev/null | grep -qE '^# yami: written by (tools/theme.py|yami recolor)' && rm -f -- "$CFG/MangoHud/MangoHud.conf"
  # keep user backups ($data/yami/backups) and paired phone keys ($data/yami/connect); remove only fonts and empty dir
  rm -rf -- "$data/fonts/yami" "$CFG/qt6ct/qss/yami"
  rmdir "$data/yami" 2>/dev/null || true
  # the one file 2.7 could put outside the home folder for NVIDIA (only if it exists and sudo is allowed)
  if ((SUDO)) && [[ -e /etc/nvidia/nvidia-application-profiles-rc.d/50-niri-vram.json ]] && { [[ -n $SU ]] || ((EUID == 0)); }; then
    $SU rm -f -- /etc/nvidia/nvidia-application-profiles-rc.d/50-niri-vram.json
  fi
  # remove all yami runtime state except `counted` (prevents double-counting on reinstall)
  rm -f -- "$STATE/packages-needed" "$STATE/components-known" "$STATE/settings-newer.json" "$STATE/theme.py" "$STATE/restyle.json" "$STATE/templates.json" \
    "$STATE/niri-off" "$STATE/hypr-off" "$STATE/niri-disconnected" "$STATE/hypr-disconnected" \
    "$STATE/palette.json" "$STATE/wallpaper.png" "$STATE/wallpaper.tmp.png" "$STATE/session.json" "$STATE/stacking" "$STATE/login-wall.key" "$STATE/gsettings.orig"
  rm -rf -- "$STATE/built" "$STATE/snapshots" "$STATE/pam"
  mime_forget yami-files.desktop
  mime_forget yami-view.desktop
  mime_forget yami-play.desktop
  mime_forget yami-connect.desktop
  # the build cache (gigabytes); yami-niri sources only without patch work in them
  rm -rf -- "$CACHE/target" "$CACHE/sddm-yami" "$CACHE/yami-cursor" "$CACHE/update.log" "$CACHE/prebuilt" "$CACHE/prebuilt-dl" "$CACHE/missing-packages" "$CACHE/packages-stale" "$CACHE/step-tail.pid" "$CACHE/snapshot-now"
  local src="${YAMI_NIRI_SRC:-$CACHE/niri-src}"
  if niri_src_plain "$src"; then
    rm -rf -- "$src"
  elif [[ -d $src ]]; then
    note "$(t "в {} твоя работа над патчами — оставил" "your patch work is in {}: kept" "seus patches estão em {}: preservados" "$src")"
  fi
  rm -f -- "$CFG/qt6ct/qss/yami.qss" "$CFG/qt6ct/colors/yami.conf"
  # GTK: our yami.css and its import line; a gtk.css yami wrote whole before 3.0 goes too
  local g
  for g in "$CFG/gtk-3.0" "$CFG/gtk-4.0"; do
    rm -f -- "$g/yami.css"
    [[ -f $g/gtk.css ]] || continue
    if head -1 "$g/gtk.css" | grep -q '^/\* YAMI'; then
      rm -f -- "$g/gtk.css"
    else
      _edit_safe "$g/gtk.css" sed '/^@import url("yami.css");$/d; /^\/\* yami: its colours live in yami.css/d'
    fi
  done
  fc-cache -f >/dev/null 2>&1
  command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q "$data/applications" 2>/dev/null || true
  command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t -f "$data/icons/hicolor" 2>/dev/null || true
  if [[ -f "$CFG/kitty/kitty.conf" ]]; then
    _edit_safe "$CFG/kitty/kitty.conf" sed '/^# YAMI/d; /^include yami.conf$/d'
    rm -f -- "$CFG/kitty/yami.conf"
  fi
  if [[ -f "$CFG/foot/foot.ini" ]]; then
    _edit_safe "$CFG/foot/foot.ini" sed '/^# YAMI: settings → color → apps → foot off/{N;/^.*\[main\]/{N;/yami-colors\.ini/d;};}'
    _edit_safe "$CFG/foot/foot.ini" sed '/^include=.*foot\/yami-colors\.ini$/d; /^# YAMI: settings → color → apps → foot off/d'
  fi
  # reload D-Bus session config on both systemd and non-systemd distros
  busctl --user call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus ReloadConfig >/dev/null 2>&1 || true
  if ((SYSTEMD)); then
    systemctl --user daemon-reload 2>/dev/null
    if systemctl --user is-active -q xdg-desktop-portal 2>/dev/null; then
      systemctl --user restart xdg-desktop-portal 2>/dev/null
    fi
  fi
  # yami before 3.0 replaced the whole niri folder and kept the old one next to it
  local b orig
  b="$(ls -d "$CFG"/niri.bak-* 2>/dev/null | sort | tail -n1)"
  # (only while config.kdl is still yami's, the old one or its starting one: not a config you made since)
  if [[ -n $b ]] && grep -qE '"yami-binds.kdl"|^// niri.s config: yours. yami adds itself' "$CFG/niri/config.kdl" 2>/dev/null; then
    mv "$CFG/niri" "$CFG/niri.yami-$STAMP" && mv "$b" "$CFG/niri"
    say "$(t "niri: вернул" "niri: restored" "niri: restaurado") $b"
  fi
  # restore *.bak-yami safely: never overwrite user-edited gtk.css or fastfetch/config.jsonc
  while IFS= read -r b; do
    [[ -f $b || -L $b ]] || continue
    orig="${b%.bak-yami}"
    case "$orig" in
      */gtk-3.0/gtk.css | */gtk-4.0/gtk.css | */fastfetch/config.jsonc)
        if [[ -e $orig ]]; then
          rm -f -- "$b"
          continue
        fi ;;
    esac
    mv -f -- "$b" "$orig"
  done < <(find "$CFG" -maxdepth 3 -name '*.bak-yami' 2>/dev/null)
  # inform the user if upstream niri was compiled into /usr/local by the installer
  if [[ -x /usr/local/bin/niri || -f /etc/systemd/user/niri.service ]]; then
    note "$(t "в /usr/local/bin/niri остался собранный из исходников niri — при необходимости удали его вручную (root)" "a source-built niri remains in /usr/local/bin/niri: remove it manually with root if no longer needed" "um niri compilado permanece em /usr/local/bin/niri: remova manualmente com root se não precisar mais")"
  fi
  # release lock and drop cache log/lock so uninstall leaves no trailing junk
  [[ -n $lock_fd ]] && exec {lock_fd}>&-
  rm -f -- "$CACHE/update.lock" "$LOG" "$MISSING_F"
  rmdir "$CACHE" 2>/dev/null || true
  say "$(t "готово. настройки шелла остались в" "done. shell settings are kept in" "concluído. as configurações do shell ficam em") $CFG/yami"
  exit 0
}
