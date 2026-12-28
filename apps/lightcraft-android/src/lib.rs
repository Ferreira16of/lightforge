//! Host Android do LightCraft (fork pessoal, não publicado).
//!
//! Entrada via `NativeActivity`: o Android carrega `liblightcraft_android.so`
//! e chama `android_main`. O ciclo de vida (surface nasce/morre, pause/resume,
//! rotação, janela dividida) chega pelo winit/android-activity; a shell
//! adaptativa recalcula o layout a cada tamanho útil sem perder a edição.

// O ponto de entrada do NativeActivity é `unsafe` por contrato da plataforma;
// é a única exceção neste crate (o AGENTS.md do repo restringe unsafe a
// sysmem/wincolor/cameras — desvio documentado para o host Android).
#![allow(unsafe_code)]

pub mod biblioteca;
pub mod camera;
pub mod catalogo;
pub mod fila_backup;
pub mod locale;
pub mod memoria;
pub mod renderizador;

#[cfg(target_os = "android")]
mod host;

#[cfg(target_os = "android")]
pub mod ponte_android;

#[cfg(target_os = "android")]
pub use host::android_main;
