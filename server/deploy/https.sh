#!/usr/bin/env bash
# Gives the Marelle server a secure address (https) for your own devices, by
# Tailscale: nothing is opened on the internet. A phone needs it to receive
# notifications. Run once: sudo bash /opt/marelle-server/deploy/https.sh
# To go back: sudo bash /opt/marelle-server/deploy/https.sh --remove
set -euo pipefail

ENV=/opt/marelle-server/.env
die() { printf '\nErreur : %s\n' "$1" >&2; exit 1; }
[ "$(id -u)" = 0 ] || die "lancez-le avec sudo : sudo bash $0"
[ -f "$ENV" ] || die "le serveur Marelle n'est pas installé ici."
command -v tailscale >/dev/null || die "installez d'abord Tailscale : https://tailscale.com/download/linux, puis « sudo tailscale up »."

value() { sed -n "s/^$1=//p" "$ENV" | tail -n 1; }
write() {
  if grep -q "^$1=" "$ENV"; then sed -i "s|^$1=.*|$1=$2|" "$ENV"; else printf '%s=%s\n' "$1" "$2" >>"$ENV"; fi
}
PORT="$(value PORT)"
PORT="${PORT:-3000}"
# The page of the owner beside ours (PHONE_LINK=Name|:port/path) gets the same address
OTHER="$(value PHONE_LINK | sed -n 's/^[^|]*|:\([0-9]\{1,5\}\).*/\1/p')"

if [ "${1:-}" = --remove ]; then
  tailscale serve --https=443 off || true
  [ -z "$OTHER" ] || tailscale serve --https="$OTHER" off || true
  write TRUST_PROXY 0
  systemctl restart marelle-server
  echo "L'adresse sécurisée est retirée. Les autres adresses marchent comme avant."
  exit 0
fi

NAME="$(tailscale status --json | node -e 'let t="";process.stdin.on("data",d=>t+=d).on("end",()=>console.log((JSON.parse(t).Self?.DNSName??"").replace(/\.$/,"")))')"
[ -n "$NAME" ] || die "Tailscale n'est pas connecté : lancez « sudo tailscale up »."
case "$(value TRUST_PROXY)" in
  1 | true) die "un autre serveur est déjà devant Marelle (TRUST_PROXY=1 dans $ENV) : il donne sûrement déjà une adresse https." ;;
esac
# Asks for the certificate now: the error says what to turn on in Tailscale
# (tailscale keeps its own copy, and refuses to write to /dev/null)
ASKED="$(mktemp -d)"
trap 'rm -rf "$ASKED"' EXIT
tailscale cert --cert-file "$ASKED/cert" --key-file "$ASKED/key" "$NAME" ||
  die "Tailscale refuse le certificat. Sur https://login.tailscale.com/admin/dns, activez « MagicDNS » puis « HTTPS Certificates », et relancez ce script."
tailscale serve --bg --https=443 "http://127.0.0.1:$PORT"
[ -z "$OTHER" ] || tailscale serve --bg --https="$OTHER" "http://127.0.0.1:$OTHER"
# The server believes what this machine's Tailscale says of a visitor, and nobody else
write TRUST_PROXY local
systemctl restart marelle-server
printf '\nAdresse sécurisée, pour vos appareils où Tailscale est allumé :\n  https://%s/phone\n' "$NAME"
