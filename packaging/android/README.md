# LightCraft Android (fork pessoal, não publicado)

Esqueleto Android do fork: Gradle + `NativeActivity`, cdylib Rust em
`apps/lightcraft-android`, biblioteca dentro do app, shell adaptativa para
celular pequeno/grande e tablet, retrato e paisagem.

- `applicationId` provisório pessoal: `dev.anthony.lightcraft`. Identidade
  própria definitiva antes de qualquer publicação (a marca ArtCraft não é
  open source; o código é MIT/Apache-2.0).
- Permissões mínimas: nenhuma na v1 (photo picker e câmera do sistema não
  pedem permissão). Nada de acesso amplo a arquivos.
- arm64-v8a apenas; split por ABI é obrigatório pelo tamanho.
- Rotação/redimensionamento sem recriar a Activity (`configChanges`): a shell
  recalcula o layout e a edição não se perde. Janela dividida idem.
- Build: `packaging/android/build-apk.sh [debug|release]` com a toolchain
  local em `~/workspace/toolchains` (rustup, JDK 17, SDK/NDK, Gradle).
  Perfil `android` no `Cargo.toml` raiz copia o perfil `web` já medido.
- SAM/candle, MCP, Immich e CLI fora da v1; um renderizador só (wgpu/Vulkan
  com fallback CPU).
