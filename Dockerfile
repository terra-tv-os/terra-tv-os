# Everything needed to build Terra TV OS. Used by build.sh, locally and in CI.
FROM debian:trixie
RUN apt-get update && apt-get install -y --no-install-recommends \
      build-essential ca-certificates curl git pkg-config libfontconfig-dev libxkbcommon-dev libwayland-dev \
      zip librsvg2-bin apt-utils gnupg gpgv live-build shellcheck \
    && rm -rf /var/lib/apt/lists/*
# A hung mirror connection must not stall the build for wget's default 15 minutes.
RUN printf 'timeout = 20\ntries = 5\n' >> /etc/wgetrc
# Debian's Rust is older than Slint needs.
ENV RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo PATH=/opt/cargo/bin:$PATH
RUN curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain 1.96.0
WORKDIR /src
