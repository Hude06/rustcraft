# UPSTREAM — pinned vanilla 1.16.5 data

Nothing here is stored in the repository; the check image downloads and
verifies these at build time (docker/Dockerfile).

| artifact | URL | SHA1 | size |
|---|---|---|---|
| version manifest | https://launchermeta.mojang.com/mc/game/version_manifest_v2.json | — | — |
| 1.16.5 version json | https://piston-meta.mojang.com/v1/packages/fba9f7833e858a1257d810d21a3a9e3c967f9077/1.16.5.json | — | — |
| client.jar | https://piston-data.mojang.com/v1/objects/37fd3c903861eeff3bc24b71eed48f828b5269c8/client.jar | 37fd3c903861eeff3bc24b71eed48f828b5269c8 | 17547153 |
| server.jar | https://piston-data.mojang.com/v1/objects/1b557e7b033b583cd9f66746b7a9ab1ec1673ced/server.jar | 1b557e7b033b583cd9f66746b7a9ab1ec1673ced | 37962360 |
| asset index 1.16 | https://piston-meta.mojang.com/v1/packages/f3c4aa96e12951cd2781b3e1c0e8ab82bf719cf2/1.16.json | f3c4aa96e12951cd2781b3e1c0e8ab82bf719cf2 | — |

Protocol version: 754. Java: 8 (jre-legacy).

Mojang EULA: the jars and assets are Mojang's; they live in the image only,
never in git. The port itself is clean-room Rust written against observed
behaviour.