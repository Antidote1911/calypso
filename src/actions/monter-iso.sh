#!/bin/bash
# La sortie standard est le chemin que Calypso ouvrira dans un nouvel onglet.
set -eu
export LC_ALL=C
iso=$1
[[ -f $iso && ${iso,,} == *.iso ]] || { echo "Sélectionnez une image ISO" >&2; exit 1; }

# Réutiliser un montage existant sans réserver un deuxième périphérique.
while read -r device; do
    if point=$(findmnt --noheadings --first-only --output TARGET --source "$device"); then
        printf '%s\n' "$point"
        exit 0
    fi
done < <(losetup --associated "$iso" --noheadings --output NAME)

# Une ISO hybride peut contenir sa propre table de partitions.
mapping=$(udisksctl loop-setup --read-only --no-partition-scan --file "$iso")
[[ $mapping =~ (/dev/loop[0-9]+)\.?$ ]] || { echo "$mapping" >&2; exit 1; }
device=${BASH_REMATCH[1]}
# Un gestionnaire de volumes peut avoir devancé la demande de montage.
if ! udisksctl mount --block-device "$device" --options ro >&2 &&
   ! findmnt --noheadings --source "$device" >/dev/null; then
    udisksctl loop-delete --block-device "$device" >&2
    exit 1
fi
# Libérer le périphérique en boucle au démontage.
gdbus call --system --dest org.freedesktop.UDisks2 \
    --object-path "/org/freedesktop/UDisks2/block_devices/${device##*/}" \
    --method org.freedesktop.UDisks2.Loop.SetAutoclear true '{}' >&2 || true
findmnt --noheadings --first-only --output TARGET --source "$device"
