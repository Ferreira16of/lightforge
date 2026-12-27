# Lightforge — revele suas fotos

Fork pessoal para Android, baseado no [LightCraft](https://github.com/storytold/lightcraft)
(`storytold/lightcraft`), o revelador RAW open source da suíte Craft.
O código original é MIT/Apache-2.0 (ver `LICENSE-MIT`, `LICENSE-APACHE` e
`NOTICE`); a marca ArtCraft **não** é nossa nem é usada na interface — o
crédito ao projeto original fica neste README, nas licenças e na tela Sobre.
Marca própria: **Lightforge** — forja + luz, paleta carvão quente, brasa e âmbar.

## O que este fork faz

- **Android nativo em Rust** sobre o motor do LightCraft: RAW, pipeline,
  catálogo, máscaras, presets e exportação profissionais, sem conta, sem
  nuvem obrigatória e sem assinatura.
- **Adaptativo de verdade**: celular pequeno, celular grande e tablet, de pé
  e deitado, mais janela dividida. Retrato de celular é foto dominante +
  navegação inferior rotulada + folha de ajustes; paisagem usa painel lateral
  estreito recolhível; tablet ganha rail rotulado e painel sem esmagar a foto.
  Alvos de toque de ~48dp, nada essencial só em hover, sliders com −/+ e modo
  fino, antes/depois segurando o dedo.
- **pt-BR por padrão** na primeira abertura, independente do idioma do
  sistema. Trocar o idioma nas configurações continua possível e a escolha
  persiste.
- **Biblioteca dentro do app**: importar da galeria/compartilhamento, exportar
  para a galeria e compartilhar sem vazar GPS por padrão.
- **Memória orçada por classe de aparelho**: celular fraco não recebe
  orçamento de máquina grande.

## Estado

Produção em andamento. Análise completa em `RELATORIO-ANDROID.md` e andamento
com provas em `PROGRESSO-ANDROID.md`. Esqueleto Android em
`packaging/android/` (build com `packaging/android/build-apk.sh`), host Rust
em `apps/lightcraft-android/`, shell adaptativa em
`crates/ui-egui/src/mobile_layout.rs` e orçamento de memória em
`crates/engine/src/mobile_memory.rs`.

O README original do LightCraft continua em `README.md` como referência do upstream. O remote `upstream` aponta para
`storytold/lightcraft` para sincronizar depois.
