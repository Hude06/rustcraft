# Check environment for rustcraft: Java 8 (jre-legacy) for the vanilla 1.16.5
# server, Rust toolchain, python3. Pinned jars downloaded and SHA1-verified at
# build time (ref/UPSTREAM.md); they live in the image, never in git.
FROM eclipse-temurin:8-jre

RUN apt-get update && apt-get install -y --no-install-recommends \
      curl ca-certificates python3 git build-essential \
    && rm -rf /var/lib/apt/lists/*

# Rust toolchain
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain stable
ENV PATH="/root/.cargo/bin:${PATH}"

WORKDIR /opt/mc
RUN set -eux; \
    curl -fsSL -o server.jar \
      https://piston-data.mojang.com/v1/objects/1b557e7b033b583cd9f66746b7a9ab1ec1673ced/server.jar; \
    echo "1b557e7b033b583cd9f66746b7a9ab1ec1673ced  server.jar" | sha1sum -c -; \
    curl -fsSL -o client.jar \
      https://piston-data.mojang.com/v1/objects/37fd3c903861eeff3bc24b71eed48f828b5269c8/client.jar; \
    echo "37fd3c903861eeff3bc24b71eed48f828b5269c8  client.jar" | sha1sum -c -; \
    curl -fsSL -o assets-1.16.json \
      https://piston-meta.mojang.com/v1/packages/f3c4aa96e12951cd2781b3e1c0e8ab82bf719cf2/1.16.json; \
    echo "f3c4aa96e12951cd2781b3e1c0e8ab82bf719cf2  assets-1.16.json" | sha1sum -c -

ENV RUSTCRAFT_SERVER_JAR=/opt/mc/server.jar \
    RUSTCRAFT_CLIENT_JAR=/opt/mc/client.jar \
    RUSTCRAFT_ASSETS=/opt/mc/assets-1.16.json

WORKDIR /work