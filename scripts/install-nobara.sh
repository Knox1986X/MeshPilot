#!/usr/bin/env bash
set -Eeuo pipefail

REPOSITORY_URL="https://github.com/Knox1986X/MeshPilot.git"
DEFAULT_REF="arena/56768f82-meshpilot"
INSTALL_REF="${MESHPILOT_REF:-$DEFAULT_REF}"
INSTALL_DIR="${MESHPILOT_INSTALL_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/meshpilot/source}"

say() { printf '\nMeshPilot: %s\n' "$*"; }
die() { printf '\nMeshPilot install error: %s\n' "$*" >&2; exit 1; }

[[ "$(uname -s)" == "Linux" ]] || die "This installer supports Linux only."
[[ "${EUID}" -ne 0 ]] || die "Run this installer as your desktop user, not as root."
[[ -r /etc/os-release ]] || die "Cannot identify this distribution (/etc/os-release missing)."
# shellcheck disable=SC1091
. /etc/os-release
case "${ID:-}" in
  nobara|fedora) ;;
  *)
    [[ " ${ID_LIKE:-} " == *" fedora "* ]] \
      || die "Detected ${PRETTY_NAME:-unknown}. This script is for Nobara/Fedora-based systems."
    ;;
esac

if ! command -v dnf >/dev/null 2>&1; then
  die "dnf was not found; install the dependencies manually, then rerun this script."
fi

required_packages=(git python3 python3-pip nodejs npm cmake gcc-c++ gtk3 webkit2gtk4.1 python3-gobject libayatana-appindicator-gtk3)
missing_packages=()
for package in "${required_packages[@]}"; do
  case "$package" in
    git) command -v git >/dev/null 2>&1 || missing_packages+=("$package") ;;
    python3) command -v python3 >/dev/null 2>&1 || missing_packages+=("$package") ;;
    python3-pip) python3 -m pip --version >/dev/null 2>&1 || missing_packages+=("$package") ;;
    nodejs) command -v node >/dev/null 2>&1 || missing_packages+=("$package") ;;
    npm) command -v npm >/dev/null 2>&1 || missing_packages+=("$package") ;;
    *) rpm -q "$package" >/dev/null 2>&1 || missing_packages+=("$package") ;;
  esac
done
if ((${#missing_packages[@]})); then
  say "Missing packages: ${missing_packages[*]}"
  read -r -p "Install them with dnf now? [y/N] " answer
  [[ "$answer" == [yY] || "$answer" == [yY][eE][sS] ]] || die "Install the missing packages and rerun this script."
  if command -v sudo >/dev/null 2>&1; then
    sudo dnf install -y "${missing_packages[@]}"
  else
    die "sudo is required to install system packages."
  fi
fi

python3 - <<'PY' || die "Python 3.11 or newer is required."
import sys
if sys.version_info < (3, 11):
    raise SystemExit(1)
PY
node -e 'if (Number(process.versions.node.split(".")[0]) < 20) process.exit(1)' \
  || die "Node.js 20 or newer is required. Update Node.js and rerun this script."

if [[ -e "$INSTALL_DIR" ]]; then
  [[ -d "$INSTALL_DIR/.git" ]] || die "Install directory exists but is not a Git checkout: $INSTALL_DIR"
  existing_remote=$(git -C "$INSTALL_DIR" remote get-url origin 2>/dev/null || true)
  [[ "$existing_remote" == "$REPOSITORY_URL" ]] || die "Install directory belongs to a different repository: $INSTALL_DIR"
  if [[ -n "$(git -C "$INSTALL_DIR" status --porcelain)" ]]; then
    die "Existing checkout has local changes. Keep them safe, or set MESHPILOT_INSTALL_DIR to a new path."
  fi
  say "Updating existing MeshPilot checkout at $INSTALL_DIR"
  previous_head=$(git -C "$INSTALL_DIR" rev-parse HEAD)
  git -C "$INSTALL_DIR" fetch --deepen=100 origin "$INSTALL_REF"
  git -C "$INSTALL_DIR" merge --ff-only FETCH_HEAD \
    || die "Could not update safely; check out the install ref or set MESHPILOT_INSTALL_DIR to a new path."
  updated_head=$(git -C "$INSTALL_DIR" rev-parse HEAD)
  if [[ "$previous_head" != "$updated_head" ]] \
    && ! git -C "$INSTALL_DIR" diff --quiet "$previous_head" "$updated_head" -- scripts/install-nobara.sh; then
    say "The installer was updated; restarting with the new version."
    exec bash "$INSTALL_DIR/scripts/install-nobara.sh"
  fi
else
  mkdir -p "$(dirname "$INSTALL_DIR")"
  say "Cloning ref '$INSTALL_REF' to $INSTALL_DIR"
  git clone --depth 1 --branch "$INSTALL_REF" "$REPOSITORY_URL" "$INSTALL_DIR"
fi

say "Creating or refreshing the isolated Python environment"
if [[ -x "$INSTALL_DIR/.venv/bin/python" ]]; then
  python3 -m venv --upgrade --system-site-packages "$INSTALL_DIR/.venv"
else
  python3 -m venv --system-site-packages "$INSTALL_DIR/.venv"
fi
VENV_PYTHON="$INSTALL_DIR/.venv/bin/python"
"$VENV_PYTHON" -m pip install --upgrade pip

say "Installing the local GGUF runtime"
CUDA_ARCH=""
if command -v nvidia-smi >/dev/null 2>&1 && command -v nvcc >/dev/null 2>&1; then
  compute_cap=$(nvidia-smi --query-gpu=compute_cap --format=csv,noheader 2>/dev/null | head -n 1 | tr -d '.[:space:]' || true)
  [[ "$compute_cap" =~ ^[0-9]{2,3}$ ]] && CUDA_ARCH="$compute_cap"
  cuda_signature="${CUDA_ARCH:-auto}"
  cuda_marker="$INSTALL_DIR/.venv/.meshpilot-cuda-build"
  gpu_backend_ready=false
  if [[ -f "$cuda_marker" && "$(cat "$cuda_marker")" == "$cuda_signature" ]] \
    && "$VENV_PYTHON" -c 'import llama_cpp; raise SystemExit(0 if llama_cpp.llama_supports_gpu_offload() else 1)' >/dev/null 2>&1; then
    gpu_backend_ready=true
  fi
  if [[ "$gpu_backend_ready" == false ]]; then
    say "CUDA toolkit and NVIDIA GPU detected; building llama.cpp with CUDA${CUDA_ARCH:+ (compute ${CUDA_ARCH:0:1}.${CUDA_ARCH:1})}. This may take several minutes."
    cuda_cmake_args="-DGGML_CUDA=on"
    [[ -n "$CUDA_ARCH" ]] && cuda_cmake_args+=" -DCMAKE_CUDA_ARCHITECTURES=$CUDA_ARCH"
    if CMAKE_ARGS="$cuda_cmake_args" FORCE_CMAKE=1 "$VENV_PYTHON" -m pip install \
      --force-reinstall --no-cache-dir 'llama-cpp-python>=0.2.70,<1.0' \
      && "$VENV_PYTHON" -c 'import llama_cpp; assert llama_cpp.llama_supports_gpu_offload()'; then
      printf '%s' "$cuda_signature" > "$cuda_marker"
    else
      say "CUDA build failed or was unavailable; falling back to the CPU llama.cpp backend."
      "$VENV_PYTHON" -m pip install --force-reinstall --no-cache-dir 'llama-cpp-python>=0.2.70,<1.0' \
        || die "Could not build either CUDA or CPU llama.cpp. Install compiler dependencies and rerun."
      rm -f "$cuda_marker"
    fi
  else
    say "Existing CUDA-enabled llama.cpp build detected"
  fi
else
  if command -v nvidia-smi >/dev/null 2>&1; then
    say "NVIDIA GPU detected, but nvcc is missing. Installing CPU inference; install the CUDA toolkit and rerun to enable GPU offload."
  else
    say "No CUDA toolkit detected; installing CPU inference."
  fi
fi
"$VENV_PYTHON" -m pip install -e "${INSTALL_DIR}[desktop,local-inference]"

say "Building the web interface"
(
  cd "$INSTALL_DIR/ui"
  npm ci
  npm run build
)

LOCAL_BIN="${HOME}/.local/bin"
mkdir -p "$LOCAL_BIN"
if [[ ! -e "$LOCAL_BIN/meshpilot" && ! -L "$LOCAL_BIN/meshpilot" ]]; then
  ln -s "$INSTALL_DIR/.venv/bin/meshpilot" "$LOCAL_BIN/meshpilot"
  say "Added $LOCAL_BIN/meshpilot"
elif [[ -L "$LOCAL_BIN/meshpilot" && "$(readlink "$LOCAL_BIN/meshpilot")" == "$INSTALL_DIR/.venv/bin/meshpilot" ]]; then
  say "Launcher already points to this installation"
else
  say "Not replacing existing $LOCAL_BIN/meshpilot; use the venv executable directly."
fi

ICON_DIR="${HOME}/.local/share/icons/hicolor/scalable/apps"
APPLICATION_DIR="${HOME}/.local/share/applications"
mkdir -p "$ICON_DIR" "$APPLICATION_DIR"
install -m 0644 "$INSTALL_DIR/assets/meshpilot.svg" "$ICON_DIR/meshpilot.svg"
DESKTOP_EXEC=$(printf '%s' "$INSTALL_DIR/.venv/bin/meshpilot" | sed 's/\\/\\\\/g; s/"/\\"/g')
cat > "$APPLICATION_DIR/meshpilot.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=MeshPilot
Comment=Local AI desktop application
Exec="$DESKTOP_EXEC" --desktop
Icon=meshpilot
Terminal=false
Categories=Utility;Network;
StartupNotify=true
EOF
chmod 0644 "$APPLICATION_DIR/meshpilot.desktop"

# A running desktop instance keeps its previous frontend loaded in WebKit and
# closing its window only hides it to the tray. Restart it so the fresh build
# is actually shown after this installer completes.
mapfile -t running_desktop_pids < <(
  python3 - <<'PY'
from pathlib import Path

for process in Path("/proc").iterdir():
    if not process.name.isdigit():
        continue
    try:
        arguments = [arg.decode(errors="replace") for arg in (process / "cmdline").read_bytes().split(b"\0") if arg]
    except (OSError, PermissionError):
        continue
    # The app may have been launched through ~/.local/bin, a desktop-menu
    # alias, or an older checkout. Match its command identity, not one path.
    if "--desktop" in arguments and any("meshpilot" in arg.lower() for arg in arguments):
        print(process.name)
PY
)

if ((${#running_desktop_pids[@]})); then
  say "Restarting the open MeshPilot desktop so it loads the updated interface."
  for pid in "${running_desktop_pids[@]}"; do
    kill -TERM "$pid" 2>/dev/null || true
  done
  remaining=1
  for _ in {1..10}; do
    remaining=0
    for pid in "${running_desktop_pids[@]}"; do
      if kill -0 "$pid" 2>/dev/null; then remaining=1; fi
    done
    ((remaining == 0)) && break
    sleep 1
  done
  if ((remaining)); then
    say "The old desktop process did not exit. Choose Quit from its system-tray menu, then run this installer again."
  else
    STATE_DIR="${XDG_STATE_HOME:-$HOME/.local/state}/meshpilot"
    mkdir -p "$STATE_DIR"
    nohup "$INSTALL_DIR/.venv/bin/meshpilot" --desktop >"$STATE_DIR/desktop.log" 2>&1 </dev/null &
    new_pid=$!
    sleep 2
    if kill -0 "$new_pid" 2>/dev/null; then
      say "Started the updated desktop app in the background (log: $STATE_DIR/desktop.log)."
    else
      say "The updated desktop app did not stay running. Check $STATE_DIR/desktop.log, then launch it from the application menu."
    fi
  fi
else
  say "No running MeshPilot desktop process was detected; the files were updated, but no window was restarted."
fi

say "Installation and production build complete."
printf '\nNext steps:\n'
printf '  %s setup\n' "$INSTALL_DIR/.venv/bin/meshpilot"
printf '  %s doctor\n' "$INSTALL_DIR/.venv/bin/meshpilot"
printf '  %s --desktop\n' "$INSTALL_DIR/.venv/bin/meshpilot"
printf '  %s\n' "$INSTALL_DIR/.venv/bin/meshpilot"
printf '\nThe app listens on http://localhost:8420. Provider keys are optional and use the OS keyring.\n'
printf 'The Nobara application menu now includes MeshPilot; closing its window minimizes it to the system tray.\n'
printf 'If you have ~/.local/bin on PATH, you can use: meshpilot\n'
