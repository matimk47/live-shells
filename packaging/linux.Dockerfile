# Where build-local.sh builds the Linux release: the Ubuntu that release.yml uses, so that the
# game runs on older distributions too.
FROM ubuntu:22.04
RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential ca-certificates pkg-config \
    libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev
RUN mkdir -p /cargo && chmod 1777 /cargo
