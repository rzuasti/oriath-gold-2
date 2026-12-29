#!/usr/bin/env bash
# Build the app from this working tree (committed or not), copy it to a host and restart its dev daemon there.
# Needs `nix.settings.trusted-users` to include you on the host.
# Usage: scripts/deploy.sh [host]   (default umbu)
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
host="${1:-umbu}"
link=".local/state/oriath-gold/dev" # GC root on the host; its bin/ is what the Hyprland bind runs
unit="oriath-gold-dev"

# No local agent (an SSH session): use the newest agent forwarded into ~/.ssh/agent (OpenSSH >= 10.1).
if ssh-add -l >/dev/null 2>&1; [[ $? -eq 2 ]]; then
  forwarded="$(ls -t "$HOME"/.ssh/agent/s.* 2>/dev/null | head -1 || true)"
  if [[ -n "$forwarded" ]]; then export SSH_AUTH_SOCK="$forwarded"; fi
fi

# Uncommitted and untracked files count, ignored ones do not: Nix would read all of target/.
src="$(mktemp -d)"
trap 'rm -rf "$src"' EXIT
(cd "$root" && git ls-files -z --cached --others --exclude-standard |
  while IFS= read -r -d '' file; do if [[ -e "$file" ]]; then printf '%s\0' "$file"; fi; done |
  tar --null --files-from=- -c) | tar -x -C "$src"
out="$(nix build --no-link --print-out-paths "path:$src#default")"
nix copy --to "ssh://$host" "$out"

ssh "$host" bash -s -- "$out" "$link" "$unit" <<'EOF'
set -euo pipefail
out="$1" link="$HOME/$2" unit="$3"
mkdir -p "$(dirname "$link")"
nix-store --add-root "$link" --realise "$out" >/dev/null
# One at a time: a unit that does not exist would keep the other from stopping.
systemctl --user stop oriath-gold 2>/dev/null || true # the installed service
systemctl --user stop "$unit" 2>/dev/null || true
systemctl --user reset-failed "$unit" 2>/dev/null || true
systemd-run --user --unit="$unit" --quiet "$link/bin/oriath-gold" daemon
EOF

echo "Deployed $out to $host. Logs: ssh $host journalctl --user -u $unit -f"
