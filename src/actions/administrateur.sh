#!/bin/bash
# Le programme et ses arguments sont choisis dans le script de Calypso.
set -eu
[[ $# -ge 2 && $1 == /* && -x $1 ]] || { echo "Programme introuvable : $1" >&2; exit 1; }
cd /
if (( EUID == 0 )); then
    "$@" </dev/null >/dev/null 2>&1 &
    exit 0
fi
askpass="$HOME/.config/packarch/scripts/rofi_askpass"
if [[ -z ${SUDO_ASKPASS:-} && -x $askpass ]]; then
    export SUDO_ASKPASS="$askpass"
fi
# sudo demande le mot de passe avant de détacher la fenêtre de la file des travaux.
exec /usr/bin/sudo -A -H -b -- "$@"
