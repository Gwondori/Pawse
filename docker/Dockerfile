# Image used to build this app inside a Linux container.
#
# It serves two purposes:
#   - Linux AppImage : built natively for the image architecture. An x86_64
#                      result needs an amd64 image, emulated where necessary.
#   - Windows NSIS   : cross-built with cargo-xwin for x86_64-pc-windows-msvc.
#                      Being a cross build it does not care about the host
#                      architecture, so it runs at full speed on arm64 too.
#
# The Windows toolchain is opt-in because it takes a long time to compile.
# Putting it in the emulated image would mean compiling something that image
# never uses.
FROM node:22-bookworm

ARG INCLUDE_WINDOWS_TOOLCHAIN=false

ENV DEBIAN_FRONTEND=noninteractive

# The first group is what Tauri needs on Linux, the second what the Windows
# cross build needs.
RUN apt-get update && apt-get install -y --no-install-recommends \
        build-essential \
        ca-certificates \
        curl \
        desktop-file-utils \
        file \
        libayatana-appindicator3-dev \
        librsvg2-dev \
        libssl-dev \
        libwebkit2gtk-4.1-dev \
        libxdo-dev \
        patchelf \
        pkg-config \
        squashfs-tools \
        wget \
        xdg-utils \
        clang \
        lld \
        llvm \
        nsis \
    && rm -rf /var/lib/apt/lists/*

# Set the rustup paths first so the toolchain lands somewhere shared rather
# than in a home directory.
ENV RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    PATH=/usr/local/cargo/bin:$PATH

RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
        | sh -s -- -y --profile minimal --default-toolchain stable

RUN if [ "$INCLUDE_WINDOWS_TOOLCHAIN" = "true" ]; then \
        rustup target add x86_64-pc-windows-msvc \
        && cargo install --locked cargo-xwin; \
    fi

# The CLI is the only thing the container needs out of npm: the frontend is
# built on the host and shipped in, and `beforeBuildCommand` is switched off.
# Installing it globally here keeps the build off the project's lockfile, which
# is not committed and, when one is lying around, was written for another
# platform. `--rebuild-image` picks up a newer CLI.
ARG TAURI_CLI_VERSION=^2

RUN npm install --global --no-audit --no-fund "@tauri-apps/cli@${TAURI_CLI_VERSION}"

# Lets appimagetool run in a container that has no FUSE.
ENV APPIMAGE_EXTRACT_AND_RUN=1

# The Tauri CLI runs linuxdeploy (and its bundled appimage plugin, which wraps
# appimagetool) to package the AppImage. Those are themselves type-2 AppImages
# whose runtime self-locates via /proc/self/exe -- a call that fails under
# qemu-user emulation of any version ("Read of e_ident from /proc/self/exe
# failed"). Extracting the AppImage once at build time sidesteps the runtime:
# linuxdeploy is a static binary and the appimage plugin + appimagetool live in
# the same tree, so the extracted copy runs with no emulator-version
# dependency. amd64 only -- the only image that bundles an AppImage. The tree is
# wired into the Tauri cache at run time by scripts/lib/docker.mjs.
ARG LINUXDEPLOY=https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/linuxdeploy-x86_64.AppImage

RUN if [ "$(uname -m)" = "x86_64" ]; then \
        curl --proto '=https' --tlsv1.2 -fsSL -o /tmp/linuxdeploy.AppImage "$LINUXDEPLOY" \
        && off=$(( $(readelf -h /tmp/linuxdeploy.AppImage | awk '/Start of section headers/{print $5}') \
            + $(readelf -h /tmp/linuxdeploy.AppImage | awk '/Size of section headers/{print $5}') \
            * $(readelf -h /tmp/linuxdeploy.AppImage | awk '/Number of section headers/{print $5}') )) \
        && unsquashfs -o "$off" -d /opt/linuxdeploy /tmp/linuxdeploy.AppImage \
        && rm -f /tmp/linuxdeploy.AppImage \
        && /opt/linuxdeploy/usr/bin/linuxdeploy --version \
        && printf '%s\n' '#include <unistd.h>' '#include <string.h>' 'int main(int argc,char**argv){char*n[argc+1];int c=0;n[c++]="/opt/linuxdeploy/usr/bin/linuxdeploy";for(int i=1;i<argc;i++){if(!strncmp(argv[i],"--appimage-",11))continue;n[c++]=argv[i];}n[c]=0;execv("/opt/linuxdeploy/usr/bin/linuxdeploy",n);return 127;}' > /tmp/ld-shim.c \
        && cc -static -O2 -o /opt/ld-shim /tmp/ld-shim.c \
        && rm -f /tmp/ld-shim.c; \
    fi

ENV PATH=/root/.cache/tauri:$PATH

# The NSIS installer template of Tauri CLI 2.12 includes Win\RestartManager.nsh,
# which NSIS ships from 3.09 on, while bookworm's nsis package is 3.08
# ("!include: could not find"). The header is taken from the NSIS 3.11 sources
# and checked against its hash. It only builds on LogicLib.nsh, Util.nsh and
# the System plugin, which 3.08 already has.
ARG NSIS_RESTART_MANAGER=https://raw.githubusercontent.com/kichik/nsis/v311/Include/Win/RestartManager.nsh
ARG NSIS_RESTART_MANAGER_SHA256=67149978412da9b283e2e1abe48a360093df9caf6363373e2cabe463978b7c0e

RUN curl --proto '=https' --tlsv1.2 -fsSL -o /usr/share/nsis/Include/Win/RestartManager.nsh "$NSIS_RESTART_MANAGER" \
    && echo "$NSIS_RESTART_MANAGER_SHA256  /usr/share/nsis/Include/Win/RestartManager.nsh" | sha256sum -c -

WORKDIR /work
