//! Memória real do aparelho, lida do `ActivityManager` via JNI e entregue ao
//! engine como números (`lightcraft_engine::memory::set_mobile_memory_profile`).
//!
//! O engine não chama JNI: quem conhece a plataforma é o host. Sem esta
//! leitura o orçamento cairia no envelope conservador de aparelho
//! desconhecido (192 MiB) — nunca mais no teto fixo de 1,5 GiB do desktop,
//! que num celular de 4 GB faz o sistema matar o app.
//!
//! O que é lido, na abertura, antes de qualquer janela/cache:
//! - RAM total: `ActivityManager.MemoryInfo.totalMem` (via `getMemoryInfo`);
//! - limite por app: `getMemoryClass()` e `getLargeMemoryClass()`;
//! - `isLowRamDevice()` (Android Go e afins).
//!
//! `getLargeMemoryClass()` só vale com `android:largeHeap="true"` no
//! manifest — que o Lightforge **não** declara. Os dois números são lidos e
//! registrados no log, mas o limite efetivo passado ao engine é o
//! `getMemoryClass()`: acreditar no large sem largeHeap seria orçar acima do
//! que o sistema tolera. Se um dia o manifest ganhar largeHeap, vire
//! [`LARGE_HEAP_HABILITADO`] junto.

/// O manifest declara `android:largeHeap`? Hoje não — ver o cabeçalho do
/// módulo. Esta constante é o único lugar que precisa mudar se declarar.
pub const LARGE_HEAP_HABILITADO: bool = false;

/// 1 MiB em bytes. O `ActivityManager` informa as classes de memória em
/// "megabytes" de 1024×1024 bytes.
const MIB: u64 = 1 << 20;

/// Os números do aparelho que o engine consome, já convertidos para bytes.
/// `None` = a plataforma não informou (ou informou lixo): o orçamento trata
/// como desconhecido e erra para baixo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoriaAparelho {
    /// RAM física total (`MemoryInfo.totalMem`).
    pub ram_total_bytes: Option<u64>,
    /// Limite efetivo por app (classe de memória aplicável, em bytes).
    pub limite_por_app_bytes: Option<u64>,
    /// `getMemoryClass()` cru, em MB, para o log.
    pub memory_class_mb: i32,
    /// `getLargeMemoryClass()` cru, em MB, para o log.
    pub large_memory_class_mb: i32,
    /// `isLowRamDevice()`.
    pub low_ram: bool,
}

impl MemoriaAparelho {
    /// Monta a partir das leituras cruas do JNI. Conversão pura, testável
    /// fora do Android.
    pub fn de_leituras(
        total_mem_bytes: i64,
        memory_class_mb: i32,
        large_memory_class_mb: i32,
        low_ram: bool,
        large_heap_habilitado: bool,
    ) -> MemoriaAparelho {
        MemoriaAparelho {
            ram_total_bytes: u64::try_from(total_mem_bytes).ok().filter(|b| *b > 0),
            limite_por_app_bytes: limite_efetivo_bytes(
                memory_class_mb,
                large_memory_class_mb,
                large_heap_habilitado,
            ),
            memory_class_mb,
            large_memory_class_mb,
            low_ram,
        }
    }
}

/// O limite por app que o sistema realmente cobra, em bytes: a classe normal,
/// ou a large quando (e só quando) o manifest habilita largeHeap. Zero ou
/// negativo é leitura inválida e vira `None`, nunca um limite de verdade.
pub fn limite_efetivo_bytes(
    memory_class_mb: i32,
    large_memory_class_mb: i32,
    large_heap_habilitado: bool,
) -> Option<u64> {
    let mb = if large_heap_habilitado {
        memory_class_mb.max(large_memory_class_mb)
    } else {
        memory_class_mb
    };
    u64::try_from(mb).ok().filter(|mb| *mb > 0).map(|mb| mb * MIB)
}

/// Lê a memória do aparelho via JNI. `None` em qualquer falha (exceção Java,
/// serviço ausente): o chamador registra o perfil desconhecido e o app abre
/// com o envelope conservador em vez de não abrir.
#[cfg(target_os = "android")]
pub fn ler_memoria_aparelho(app: &android_activity::AndroidApp) -> Option<MemoriaAparelho> {
    use jni::objects::{Global, JObject};
    use jni::{jni_sig, jni_str, JValue};

    // SAFETY: ponteiros do `AndroidApp` vivo durante toda a leitura; o
    // `JavaVM` é o singleton do processo e a Activity é uma referência
    // global emprestada (não tomamos posse dela, ver `as_cast_raw`).
    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) };
    let activity_global = app.activity_as_ptr() as jni::sys::jobject;
    let resultado = vm.attach_current_thread(|env| -> jni::errors::Result<MemoriaAparelho> {
        let leitura = (|| -> jni::errors::Result<MemoriaAparelho> {
            // SAFETY: referência global válida enquanto o `AndroidApp` vive;
            // o `Cast` empresta sem deletar ao sair.
            let activity = unsafe { env.as_cast_raw::<Global<JObject>>(&activity_global)? };

            // activity.getSystemService(Context.ACTIVITY_SERVICE) -> ActivityManager
            let servico = env.new_string("activity")?;
            let am = env
                .call_method(
                    &activity,
                    jni_str!("getSystemService"),
                    jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;"),
                    &[JValue::Object(&servico)],
                )?
                .l()?;

            let memory_class_mb = env
                .call_method(&am, jni_str!("getMemoryClass"), jni_sig!("()I"), &[])?
                .i()?;
            let large_memory_class_mb = env
                .call_method(&am, jni_str!("getLargeMemoryClass"), jni_sig!("()I"), &[])?
                .i()?;
            let low_ram = env
                .call_method(&am, jni_str!("isLowRamDevice"), jni_sig!("()Z"), &[])?
                .z()?;

            // MemoryInfo info = new MemoryInfo(); am.getMemoryInfo(info);
            // long total = info.totalMem;
            let info = env.new_object(
                jni_str!("android/app/ActivityManager$MemoryInfo"),
                jni_sig!("()V"),
                &[],
            )?;
            env.call_method(
                &am,
                jni_str!("getMemoryInfo"),
                jni_sig!("(Landroid/app/ActivityManager$MemoryInfo;)V"),
                &[JValue::Object(&info)],
            )?;
            let total_mem = env.get_field(&info, jni_str!("totalMem"), jni_sig!("J"))?.j()?;

            Ok(MemoriaAparelho::de_leituras(
                total_mem,
                memory_class_mb,
                large_memory_class_mb,
                low_ram,
                LARGE_HEAP_HABILITADO,
            ))
        })();
        if leitura.is_err() {
            // Não deixar exceção Java pendente na thread do android_main:
            // ela estouraria no próximo retorno ao runtime.
            env.exception_clear();
        }
        leitura
    });
    match resultado {
        Ok(memoria) => Some(memoria),
        Err(erro) => {
            log::warn!(
                "Nao consegui ler a memoria do aparelho ({erro:?}); \
                 usando o orcamento conservador de aparelho desconhecido."
            );
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sem_large_heap_o_limite_e_a_classe_normal() {
        // O caso real do Lightforge hoje: large maior no papel, mas sem
        // largeHeap no manifest quem manda é o getMemoryClass().
        assert_eq!(limite_efetivo_bytes(512, 1024, false), Some(512 * MIB));
        assert_eq!(limite_efetivo_bytes(256, 512, false), Some(256 * MIB));
    }

    #[test]
    fn com_large_heap_o_limite_e_a_classe_large() {
        assert_eq!(limite_efetivo_bytes(512, 1024, true), Some(1024 * MIB));
        // Large menor que a normal (não deveria acontecer) não encolhe.
        assert_eq!(limite_efetivo_bytes(512, 256, true), Some(512 * MIB));
    }

    #[test]
    fn leitura_invalida_vira_desconhecido() {
        assert_eq!(limite_efetivo_bytes(0, 0, false), None);
        assert_eq!(limite_efetivo_bytes(-1, -1, true), None);
        let m = MemoriaAparelho::de_leituras(0, 0, 0, false, false);
        assert_eq!(m.ram_total_bytes, None);
        assert_eq!(m.limite_por_app_bytes, None);
        let m = MemoriaAparelho::de_leituras(-4, 512, 1024, true, false);
        assert_eq!(m.ram_total_bytes, None);
        assert_eq!(m.limite_por_app_bytes, Some(512 * MIB));
        assert!(m.low_ram);
    }

    #[test]
    fn aparelho_de_4gb_converte_os_numeros_do_activity_manager() {
        // Celular de 4 GB, classe de 512 MB, large de 1 GB, sem low-ram.
        let m = MemoriaAparelho::de_leituras(4 << 30, 512, 1024, false, LARGE_HEAP_HABILITADO);
        assert_eq!(m.ram_total_bytes, Some(4 << 30));
        assert_eq!(m.limite_por_app_bytes, Some(512 * MIB));
        assert_eq!(m.memory_class_mb, 512);
        assert_eq!(m.large_memory_class_mb, 1024);
        assert!(!m.low_ram);
    }
}
