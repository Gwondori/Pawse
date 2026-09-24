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

# The Tauri CLI downloads this plugin the first time it bundles an AppImage.
# Seeding it here lets the AppImage magic be cleared out of the ELF header:
# Rosetta (an emulated amd64 image on Apple Silicon) refuses to exec a
# static-pie binary whose EI_ABIVERSION is not zero, and the AppImage type-2
# magic writes "AI\x02" over exactly those bytes. The plugin runs fine without
# them, and the AppImage it produces is unaffected. amd64 only, since that is
# the only image that bundles an AppImage.
ARG LINUXDEPLOY_APPIMAGE_PLUGIN=https://github.com/linuxdeploy/linuxdeploy-plugin-appimage/releases/download/continuous/linuxdeploy-plugin-appimage-x86_64.AppImage

RUN if [ "$(uname -m)" = "x86_64" ]; then \
        mkdir -p /root/.cache/tauri \
        && curl --proto '=https' --tlsv1.2 -fsSL \
            -o /root/.cache/tauri/linuxdeploy-plugin-appimage.AppImage \
            "$LINUXDEPLOY_APPIMAGE_PLUGIN" \
        && printf '\0\0\0' | dd of=/root/.cache/tauri/linuxdeploy-plugin-appimage.AppImage \
            bs=1 seek=8 conv=notrunc status=none \
        && chmod +x /root/.cache/tauri/linuxdeploy-plugin-appimage.AppImage; \
    fi

WORKDIR /work
