# Lightforge Android

Pacote Android do **Lightforge**: marca própria sobre a base LightCraft
(código MIT ou Apache-2.0; a marca ArtCraft não é open source e não aparece
na interface Android — só o crédito à base, na tela Sobre). Gradle +
`NativeActivity` (subclasse `LightforgeActivity` só para picker/share/
MediaStore), cdylib Rust em `apps/lightcraft-android`, biblioteca copy-in
no sandbox do app, shell adaptativa para celular pequeno/grande e tablet,
retrato e paisagem. pt-BR primeiro na v1.

- `applicationId` definitivo: `br.ferreira.lightforge` (namespace idem).
  Trocar depois significa app novo e biblioteca local perdida.
- Versão: `versionName 0.24.0-lightforge.1`, `versionCode 1`.
  **Regra do versionCode (monotônica, sem exceção):** inteiro que só sobe,
  +1 a cada APK que sai desta máquina (entregue, loja ou teste externo),
  nunca reutilizar nem diminuir; rebuild local de desenvolvimento pode
  repetir o número. O `versionName` acompanha (`<base>-lightforge.<n>`).
  Próximo APK entregue: `versionCode 2`. A regra também está comentada em
  `app/build.gradle`, ao lado do número.
- Licenças dentro do APK, em `assets/licenses/`: `NOTICE`, `LICENSE-MIT`,
  `LICENSE-APACHE`, `ATTRIBUTION.md`, `OFL-Inter.txt` (fonte Inter) e
  `ISC-Lucide.txt` (ícones). A tarefa Gradle `copiarLicencas` copia das
  fontes canônicas do repo a cada build (gerado em
  `app/build/generated/lightforgeAssets/`, nada duplicado no git) e falha
  se alguma fonte sumir. A tela Sobre credita a base LightCraft
  (MIT/Apache-2.0) e as fontes OFL em pt-BR.
- Sem updater próprio e sem agentes no Android: atualização chega como
  pacote novo do Lightforge; a aba AI Agents e os links da comunidade
  ArtCraft são gated por `cfg(target_os = "android")` no `ui-egui`.
- Permissões mínimas: nenhuma para picker/share/câmera do sistema;
  `WRITE_EXTERNAL_STORAGE` só até o API 28 (galeria em Android antigo).
  Nada de acesso amplo a arquivos nem `READ_MEDIA_IMAGES`.
- arm64-v8a apenas; split por ABI é obrigatório pelo tamanho.
- Rotação/redimensionamento sem recriar a Activity (`configChanges`): a
  shell recalcula o layout e a edição não se perde. Janela dividida idem.
- Build: `packaging/android/build-apk.sh [debug|release]` com a toolchain
  local em `~/workspace/toolchains` (rustup, JDK 17, SDK/NDK, Gradle).
  Perfil `android` no `Cargo.toml` raiz copia o perfil `web` já medido.
  Sem Gradle (daemon não responde na VM): `packaging/android/
  montar-apk-manual.sh` faz o mesmo empacotamento com aapt2 + javac/d8
  (dex da `LightforgeActivity`) + licenças em `assets/licenses/`,
  assinando com a chave debug de fora do repo — só para medir/testar.
- Tamanho/empacotamento: o `.so` cru tem 69,52 MB (`.text` 41,53 MB,
  `.rodata` 15,59 MB, unwind `.eh_frame`+hdr 7,99 MB) e vai **comprimido
  (DEFLATED) no APK**, com `android:extractNativeLibs="true"` no
  manifest e `useLegacyPackaging true` no Gradle: APK de download
  28,61 MB medidos (meta 35–60 MB), contra 69,94 MB com o `.so` stored. Preço:
  o Android extrai o `.so` na instalação (disco instalado maior).
  `extractNativeLibs=false` (`.so` stored/alinhado, mmap direto) só
  fecha a meta via AAB/Play; canal e chave de release seguem sem
  decisão, então não trocar sem ela. Unwind mantido de propósito:
  remover `.eh_frame` economizaria ~8 MB crus (pouco no APK
  comprimido) e degradaria tombstone/backtrace de crash.
- Sem keystore por enquanto: assinatura de release entra na fase de
  release, com backup da chave (trocar a chave depois obriga desinstalar
  e perder a biblioteca local).
- SAM/candle pesado, MCP, Immich e CLI fora da v1; um renderizador só
  (wgpu/Vulkan com fallback CPU).
