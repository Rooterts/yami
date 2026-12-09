# ./install.sh --uninstall. The shell, its apps and files go, backups come
# back, the login screen goes (login.sh), the settings file stays.
# shellcheck shell=bash

uninstall() {
  printf '\e[H\e[J'
  banner 1
  say "$(t "удаляю YAMI" "removing YAMI" "removendo YAMI")"
  ((DRY)) && { note "--dry-run"; return; }
  if ((!YES)); then
    printf '  %s%s%s %s[%s]%s ' "$T" "$(t "Удалить yami с этой машины? Из конфига niri уйдёт только строка yami, настройки останутся в ~/.config/yami." "Remove yami from this machine? Only yami's line leaves the niri config, the settings stay in ~/.config/yami." "Remover o yami desta máquina? Só a linha do yami sai da configuração do niri; as configurações ficam em ~/.config/yami.")" "$R" "$F" "$(t "y — да, enter — нет" "y yes, enter no" "y sim, enter não")" "$R"
    local a
    read -r a || a=n
    [[ $a =~ ^[yYдД] ]] || bye
  fi
  # первым: скрипт экрана входа лежит в том, что удаляется ниже
  uninstall_login
  # строки yami из конфига niri (всё остальное в нём — твоё и остаётся), пока бинарь ещё есть
  [[ -x $BIN/yami-shell ]] && "$BIN/yami-shell" niri disconnect
  # и из конфига Hyprland: иначе он грузил бы клавиши yami и звал шелл, которого нет
  [[ -x $BIN/yami-shell ]] && { [[ -f $CFG/hypr/hyprland.lua || -f $CFG/hypr/hyprland.conf ]]; } && "$BIN/yami-shell" hypr disconnect
  # Firefox / LibreWolf / Floorp / Zen: убрать наши правки userChrome.css и user.js, пока бинарь знает профили
  if [[ -x $BIN/yami-shell ]]; then
    local prof
    while IFS= read -r prof; do
      [[ -d $prof ]] || continue
      head -1 "$prof/chrome/userChrome.css" 2>/dev/null | grep -q '^/\* YAMI:' && rm -f -- "$prof/chrome/userChrome.css"
      if [[ -f $prof/user.js ]]; then
        sed -i '/^\/\/ yami: file dialogs through the portal (yami-files)$/{N;/widget\.use-xdg-desktop-portal\.file-picker/d;}' "$prof/user.js"
        sed -i '/^\/\/ yami: lets the browser read chrome\/userChrome\.css/{N;/toolkit\.legacyUserProfileCustomizations\.stylesheets/d;}' "$prof/user.js"
        [[ -s $prof/user.js ]] || rm -f -- "$prof/user.js"
      fi
    done < <("$BIN/yami-shell" recolor --profiles 2>/dev/null)
  fi
  pgrep -x yami-shell >/dev/null && "$BIN/yami-shell" msg quit 2>/dev/null
  [[ -x $HOME/.local/lib/yami-niri/yami-niri.sh ]] && "$HOME/.local/lib/yami-niri/yami-niri.sh" off
  rm -rf "$HOME/.local/lib/yami-niri" "$HOME/.local/lib/yami"
  rm -f "$BIN/yami-shell" "$BIN/yami" "$STATE/install.json" "$STATE/no-monocraft" "$STATE/update.json" "$STATE/update-keys" "$CFG/environment.d/60-yami-path.conf" "$CFG/systemd/user/niri.service.d/60-yami-path.conf" "$CFG/fontconfig/conf.d/50-yami-pixel.conf" \
    "$CFG"/niri/yami-{local,binds,fx,colors,cursor}.kdl "$CFG/niri/.yami"
  local data="${XDG_DATA_HOME:-$HOME/.local/share}"
  pkill -f 'yami-files --portal' 2>/dev/null
  pkill -x yami-agents 2>/dev/null
  [[ -x $BIN/yami-connect ]] && "$BIN/yami-connect" quit >/dev/null 2>&1
  rm -f "$BIN/yami-setup" "$BIN/yami-shot" "$BIN/yami-connect" "$BIN/yami-agents" "${XDG_DATA_HOME:-$HOME/.local/share}/applications/yami-connect.desktop" "$data/xdg-desktop-portal/portals/yami-agents.portal" "$data/dbus-1/services/org.freedesktop.impl.portal.desktop.yamiagents.service" "$STATE/first-run" "$STATE/source"
  # ~/.config/yami: its niri and Hyprland parts go, the settings (*.json), themes, templates and scripts stay
  rm -rf -- "$data/yami/modules" "$data/yami/src" "$CFG/yami/niri" "$CFG/yami/hypr"
  # the portal files yami wrote (one without the mark is the user's own — never touch it)
  local pf
  for pf in "$CFG"/xdg-desktop-portal/{niri,hyprland,sway}-portals.conf; do
    head -1 "$pf" 2>/dev/null | grep -q '^# yami:' && rm -f -- "$pf"
  done
  rm -f "$BIN/yami-files" "$BIN/yami-view" "$BIN/yami-play" "$data/applications/yami-files.desktop" "$data/applications/yami-view.desktop" "$data/applications/yami-play.desktop" "$data/xdg-desktop-portal/portals/yami.portal" \
    "$data/dbus-1/services/org.freedesktop.impl.portal.desktop.yami.service" "$data/dbus-1/services/org.freedesktop.FileManager1.service" \
    "$CFG/btop/themes/yami.theme" "$CFG/foot/yami-colors.ini" "$CFG/fastfetch/yami-logo.txt"
  # the apps' own icons recolor drew in the palette
  rm -f "$data/icons/hicolor/scalable/apps/yami-files.svg" "$data/icons/hicolor/scalable/apps/yami-view.svg" "$data/icons/hicolor/scalable/apps/yami-play.svg" "$data/icons/hicolor/scalable/apps/yami-connect.svg"
  # pixel cursors: yami-<accent>, and yami-<accent>-l for the light theme (POSIX-portable, works on BusyBox)
  local cur_d
  for cur_d in "$data/icons"/yami-*; do
    [[ -d $cur_d && ! -L $cur_d && ${cur_d##*/} =~ ^yami-[0-9a-f]{6}(-l)?$ ]] && rm -rf -- "$cur_d"
  done
  # the MangoHud config recolor wrote (one without its mark is the user's own)
  head -1 "$CFG/MangoHud/MangoHud.conf" 2>/dev/null | grep -qE '^# yami: written by (tools/theme.py|yami recolor)' && rm -f -- "$CFG/MangoHud/MangoHud.conf"
  # keep user backups ($data/yami/backups) and paired phone keys ($data/yami/connect); remove only fonts and empty dir
  rm -rf -- "$data/fonts/yami" "$CFG/qt6ct/qss/yami"
  rmdir "$data/yami" 2>/dev/null || true
  # the one file 2.7 could put outside the home folder for NVIDIA (only if it exists and sudo is allowed)
  if ((SUDO)) && [[ -e /etc/nvidia/nvidia-application-profiles-rc.d/50-niri-vram.json ]] && { [[ -n $SU ]] || ((EUID == 0)); }; then
    $SU rm -f -- /etc/nvidia/nvidia-application-profiles-rc.d/50-niri-vram.json
  fi
  rm -f "$STATE/packages-needed" "$STATE/components-known" "$STATE/settings-newer.json" "$STATE/theme.py" "$STATE/restyle.json" "$STATE/templates.json" "$STATE/counted" "$STATE/niri-disconnected" "$STATE/hypr-disconnected"
  rm -rf -- "$STATE/built" "$STATE/snapshots"
  mime_forget yami-files.desktop
  mime_forget yami-view.desktop
  mime_forget yami-play.desktop
  # the build cache (gigabytes); yami-niri sources only without patch work in them
  rm -rf -- "$CACHE/target" "$CACHE/sddm-yami" "$CACHE/yami-cursor" "$CACHE/update.log" "$CACHE/update.lock" "$CACHE/prebuilt" "$CACHE/prebuilt-dl" "$CACHE/missing-packages" "$CACHE/packages-stale" "$CACHE/step-tail.pid"
  local src="${YAMI_NIRI_SRC:-$CACHE/niri-src}"
  if niri_src_plain "$src"; then
    rm -rf -- "$src"
  elif [[ -d $src ]]; then
    note "$(t "в {} твоя работа над патчами — оставил" "your patch work is in {}: kept" "seus patches estão em {}: preservados" "$src")"
  fi
  rm -f "$CFG/qt6ct/qss/yami.qss" "$CFG/qt6ct/colors/yami.conf"
  # GTK: our yami.css and its import line; a gtk.css yami wrote whole before 3.0 goes too
  local g
  for g in "$CFG/gtk-3.0" "$CFG/gtk-4.0"; do
    rm -f "$g/yami.css"
    [[ -f $g/gtk.css ]] || continue
    if head -1 "$g/gtk.css" | grep -q '^/\* YAMI'; then rm -f "$g/gtk.css"
    else sed -i '/^@import url("yami.css");$/d; /^\/\* yami: its colours live in yami.css/d' "$g/gtk.css"; fi
  done
  fc-cache -f >/dev/null 2>&1
  if [[ -f "$CFG/kitty/kitty.conf" ]]; then
    sed -i '/^# YAMI/d; /^include yami.conf$/d' "$CFG/kitty/kitty.conf"
    rm -f "$CFG/kitty/yami.conf"
  fi
  if [[ -f "$CFG/foot/foot.ini" ]]; then
    sed -i '/^# YAMI: settings → color → apps → foot off/{N;/^.*\[main\]/{N;/yami-colors\.ini/d;};}' "$CFG/foot/foot.ini"
    sed -i '/^include=.*foot\/yami-colors\.ini$/d; /^# YAMI: settings → color → apps → foot off/d' "$CFG/foot/foot.ini"
  fi
  if ((SYSTEMD)); then
    systemctl --user daemon-reload 2>/dev/null
    if systemctl --user is-active -q xdg-desktop-portal 2>/dev/null; then
      busctl --user call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus ReloadConfig >/dev/null 2>&1
      systemctl --user restart xdg-desktop-portal 2>/dev/null
    fi
  fi
  # yami before 3.0 replaced the whole niri folder and kept the old one next to it
  local b
  b="$(ls -d "$CFG"/niri.bak-* 2>/dev/null | sort | tail -n1)"
  # (only while config.kdl is still yami's, the old one or its starting one: not a config you made since)
  if [[ -n $b ]] && grep -qE '"yami-binds.kdl"|^// niri.s config: yours. yami adds itself' "$CFG/niri/config.kdl" 2>/dev/null; then
    mv "$CFG/niri" "$CFG/niri.yami-$STAMP" && mv "$b" "$CFG/niri"
    say "$(t "niri: вернул" "niri: restored" "niri: restaurado") $b"
  fi
  while IFS= read -r b; do
    [[ -f $b || -L $b ]] && mv -f -- "$b" "${b%.bak-yami}"
  done < <(find "$CFG" -maxdepth 3 -name '*.bak-yami' 2>/dev/null)
  say "$(t "готово. настройки шелла остались в" "done. shell settings are kept in" "concluído. as configurações do shell ficam em") $CFG/yami"
  exit 0
}
