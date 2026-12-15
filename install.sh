#!/bin/sh
# Installs or updates the prebuilt s10x CLI and the s10x Claude Code plugin from GitHub, at the newest stable version.
# Usage: curl -fsSL https://raw.githubusercontent.com/saltchang/s10x/main/install.sh | sh
# S10X_CHANNEL picks another channel: beta, canary, or any release tag that has binaries. S10X_INSTALL_DIR picks the
# directory of the binary, ~/.local/bin by default.
set -eu

repo=saltchang/s10x

# Wrapped in a function so a download cut short by `curl | sh` runs nothing.
main() {
  missing=0
  need() {
    if ! command -v "$1" >/dev/null 2>&1; then
      echo "s10x install: $1 is missing; install it from $2, then run this again." >&2
      missing=1
    fi
  }
  need git https://git-scm.com/downloads
  need curl https://curl.se/download.html
  need claude https://code.claude.com/docs/en/setup
  [ "$missing" -eq 0 ] || exit 1

  channel=${S10X_CHANNEL:-stable}
  dir=${S10X_INSTALL_DIR:-$HOME/.local/bin}
  # The same table is target() in cli/src/update.rs.
  case "$(uname -s) $(uname -m)" in
    "Linux x86_64") target=x86_64-unknown-linux-musl ;;
    "Linux aarch64" | "Linux arm64") target=aarch64-unknown-linux-musl ;;
    "Darwin x86_64") target=x86_64-apple-darwin ;;
    "Darwin arm64" | "Darwin aarch64") target=aarch64-apple-darwin ;;
    *)
      echo "s10x install: there is no prebuilt s10x binary for $(uname -s) $(uname -m); build it from source with: cargo install --locked --git https://github.com/$repo.git --branch $channel s10x" >&2
      exit 1
      ;;
  esac
  case $channel in
    stable) url=https://github.com/$repo/releases/latest/download ;;
    beta)
      # The newest beta release is the tag at the head of the beta branch, which moves only once the release has its binaries.
      # beta_tag() in cli/src/update.rs does the same.
      refs=$(git ls-remote "https://github.com/$repo.git" refs/heads/beta 'refs/tags/v*')
      head=$(echo "$refs" | awk '$2 == "refs/heads/beta" { print $1 }')
      tag=$(echo "$refs" | awk -v h="$head" '$1 == h && $2 ~ /^refs\/tags\// { sub(/^refs\/tags\//, "", $2); sub(/\^\{\}$/, "", $2); print $2; exit }')
      if [ -z "$tag" ]; then
        echo "s10x install: the beta channel has no release yet" >&2
        exit 1
      fi
      url=https://github.com/$repo/releases/download/$tag
      ;;
    *) url=https://github.com/$repo/releases/download/$channel ;;
  esac

  mkdir -p "$dir"
  # Staged in the same directory, so the move that installs the binary is atomic.
  stage=$(mktemp -d "$dir/.s10x-install-XXXXXX")
  trap 'rm -rf "$stage"' EXIT
  get() {
    if ! curl -fsSL --retry 2 -o "$stage/$1" "$url/$1"; then
      echo "s10x install: cannot download $url/$1; nothing was installed. When the $channel channel has no binaries yet, pick another channel with S10X_CHANNEL." >&2
      exit 1
    fi
  }
  get "s10x-$target"
  get SHA256SUMS
  want=$(awk -v f="s10x-$target" '$2 == f { print $1 }' "$stage/SHA256SUMS")
  got=$( (sha256sum "$stage/s10x-$target" 2>/dev/null || shasum -a 256 "$stage/s10x-$target") | awk '{ print $1 }')
  if [ -z "$want" ] || [ "$want" != "$got" ]; then
    echo "s10x install: the checksum of s10x-$target does not match SHA256SUMS; nothing was installed" >&2
    exit 1
  fi
  chmod 755 "$stage/s10x-$target"
  mv "$stage/s10x-$target" "$dir/s10x"
  # s10x update and s10x --version read the channel from this record of the binary; record_path() in
  # cli/src/update.rs names the same file.
  mkdir -p "$HOME/.config/s10x/installs"
  record=$(printf '%s' "$(cd "$dir" && pwd -P)/s10x" | tr / %)
  if ! printf '{"channel":"%s","source":false}\n' "$(printf '%s' "$channel" | sed 's/[\\"]/\\&/g')" 2>/dev/null > "$HOME/.config/s10x/installs/$record.json"; then
    echo "s10x install: cannot record the channel of $dir/s10x; s10x update will use stable." >&2
  fi

  # The plugin installs from the branch of the same name as the channel.
  if ! claude plugin marketplace add "$repo#$channel"; then
    # Claude Code adds a marketplace again only from the same source, as on another channel or an install from before channels.
    claude plugin marketplace remove s10x
    claude plugin marketplace add "$repo#$channel"
  fi
  claude plugin marketplace update s10x
  claude plugin install s10x@s10x --scope user
  claude plugin update s10x@s10x --scope user

  case ":$PATH:" in
    *":$dir:"*)
      # An s10x that cargo installed before binaries existed may come first on PATH.
      found=$(command -v s10x)
      [ "$found" = "$dir/s10x" ] || echo "s10x install: $found comes before $dir/s10x on PATH; remove it, such as with cargo uninstall s10x."
      ;;
    *) echo "s10x install: add $dir to PATH to run s10x." ;;
  esac
  echo "s10x install: done. Restart Claude Code to load the s10x plugin."
}

main
