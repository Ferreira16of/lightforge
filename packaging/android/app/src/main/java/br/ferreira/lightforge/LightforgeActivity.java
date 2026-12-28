package br.ferreira.lightforge;

import android.Manifest;
import android.app.AlertDialog;
import android.app.Dialog;
import android.app.NativeActivity;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.StateListDrawable;
import android.media.MediaScannerConnection;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.provider.MediaStore;
import android.provider.OpenableColumns;
import android.util.Log;
import android.view.Gravity;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.Toast;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileNotFoundException;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicReference;

/**
 * Casca Android do Lightforge: só o que o Rust não alcança sozinho.
 *
 * A janela/edição continua 100% Rust (NativeActivity + egui). Esta Activity
 * existe porque photo picker, share intent, "Abrir com", MediaStore e share
 * sheet precisam de callbacks do Android que o NativeActivity puro não
 * entrega (onActivityResult/onNewIntent). Ela não decide nada de produto:
 * extrai URIs, copia bytes e devolve códigos estáveis; quem classifica,
 * deduplica por hash e escreve o pt-BR acionável é o Rust
 * (apps/lightcraft-android/src/biblioteca.rs + ponte_android.rs).
 *
 * Rede de segurança permanente (aparelho real, 2026-12-28: tela preta do
 * egui = importar inacessível): barra Java flutuante "Importar fotos" ao
 * lado de "Câmera manual", visível mesmo se o egui não desenhar nenhum
 * frame. Ela mora numa JANELA PRÓPRIA não-modal (Dialog NOT_FOCUSABLE +
 * NOT_TOUCH_MODAL), nunca numa view da hierarquia da Activity: o
 * NativeActivity toma a surface e a fila de entrada da janela
 * (takeSurface/takeInputQueue), então view Java adicionada com
 * addContentView não desenha sobre o egui nem recebe toque — foi o que o
 * Galaxy A32 mostrou na v4 (barra invisível, só o botão egui aparecia).
 * Toque fora da barra atravessa para a janela nativa (egui); toque nos
 * botões é do Java. O toque abre o picker aqui no Java; o
 * resultado vai para a ponte Rust, que copia para a biblioteca copy-in em
 * thread própria (sem depender do frame do egui drenar fila) e devolve o
 * resumo para {@link #mostrarResultadoImportacao(String)} mostrar em
 * diálogo pt-BR. Share intent segue o mesmo caminho.
 *
 * Permissões: nenhuma para picker/share. WRITE_EXTERNAL_STORAGE só até o
 * API 28 (exportar para a galeria em Android antigo); do 29 em diante é
 * MediaStore sem permissão. Nada de READ_MEDIA_IMAGES.
 */
public class LightforgeActivity extends NativeActivity {
    // A ponte Java -> Rust SÓ liga se ESTA classe carregar a biblioteca.
    // O NativeActivity do framework abre o .so por caminho (dlopen no
    // loadNativeCode dele) só para achar o ANativeActivity_onCreate — isso
    // NÃO registra a biblioteca no classloader do app, então os métodos
    // `native` declarados aqui embaixo não resolviam símbolo nenhum e toda
    // chamada Java -> Rust morria com UnsatisfiedLinkError antes de entrar
    // no Rust (Galaxy A32, v7: egui e botão laranja vivos, picker abria, e
    // o retorno caía no diálogo "a parte interna não respondeu"). O
    // loadLibrary abaixo roda na inicialização da classe, antes do
    // onCreate, associa o mesmo .so ao classloader do app e dispara o
    // JNI_OnLoad do Rust, que ainda registra os callbacks via
    // RegisterNatives (ponte_android.rs). Sem esta linha, importar,
    // compartilhar, backup e câmera nunca chegam ao Rust.
    private static final boolean PONTE_CARREGADA = carregarPonteNativa();

    private static boolean carregarPonteNativa() {
        try {
            System.loadLibrary("lightcraft_android");
            Log.i("Lightforge", "ponte nativa carregada (lightcraft_android)");
            return true;
        } catch (UnsatisfiedLinkError | RuntimeException e) {
            // Não derruba a inicialização da classe: o egui ainda pode
            // abrir pelo caminho do framework, e cada chamada à ponte vai
            // mostrar o erro certo (biblioteca não carregou), com o stack
            // inteiro aqui no log — nunca mais diagnóstico cego.
            Log.e("Lightforge", "ponte nativa NÃO carregou (lightcraft_android)", e);
            return false;
        }
    }

    private static final int PEDIDO_SELETOR = 4101;
    private static final int PEDIDO_PERMISSAO_GALERIA = 4102;
    private static final int PEDIDO_BACKUP = 4103;
    private static final int PEDIDO_CAMERA = 4104;
    public static final String ACAO_IMPORTAR = "br.ferreira.lightforge.IMPORTAR";

    // Exportação antiga (API <= 28) aguardando a permissão do usuário.
    private String[] exportacaoPendente;

    // Rede de segurança Java (ver doc da classe). A barra vive numa janela
    // própria não-modal sobre a surface do NativeActivity;
    // resultadoPendente segura o diálogo até o onResume (share com o app
    // fechado chega antes da janela retomar).
    private Dialog barraSeguranca;
    private Button botaoImportar;
    private boolean seletorAberto;
    private boolean retomada;
    private String resultadoPendente;

    // ---- Rust -> Java (chamados via JNI pela ponte) ----

    /** Abre o photo picker do sistema (API 33+) ou o seletor de documentos. */
    public void abrirSeletorFotos() {
        runOnUiThread(() -> {
            if (seletorAberto) {
                return; // toque duplo / egui + barra Java: um picker só
            }
            Intent intent;
            if (Build.VERSION.SDK_INT >= 33) {
                // Photo picker: sem permissão nenhuma, só o que o usuário tocar.
                intent = new Intent(MediaStore.ACTION_PICK_IMAGES);
                intent.setType("image/*");
                intent.putExtra(MediaStore.EXTRA_PICK_IMAGES_MAX, 100);
            } else {
                intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
                intent.addCategory(Intent.CATEGORY_OPENABLE);
                intent.setType("image/*");
                intent.putExtra(Intent.EXTRA_MIME_TYPES, new String[]{
                        "image/*",
                        "image/x-adobe-dng", "image/x-canon-cr2", "image/x-canon-cr3",
                        "image/x-nikon-nef", "image/x-sony-arw", "image/x-fuji-raf",
                        "image/x-olympus-orf", "image/x-panasonic-rw2",
                        "application/octet-stream"
                });
                intent.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true);
                intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION
                        | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
            }
            try {
                seletorAberto = true;
                atualizarBotaoImportar();
                startActivityForResult(intent, PEDIDO_SELETOR);
            } catch (RuntimeException e) { // inclui ActivityNotFoundException
                seletorAberto = false;
                atualizarBotaoImportar();
                mostrarToast("Não encontrei o seletor de fotos neste aparelho. "
                        + "Abra a galeria, compartilhe a foto e escolha o Lightforge.", true);
                avisarNativoSeguro("ponte-indisponivel", "seletor de fotos");
            }
        });
    }

    /** Abre a câmera manual (Camera2/DNG); permissão só lá dentro. */
    public void abrirCameraManual() {
        runOnUiThread(() -> {
            try {
                startActivityForResult(
                        new Intent(this, CameraManualActivity.class), PEDIDO_CAMERA);
            } catch (ActivityNotFoundException e) {
                mostrarToast("Não consegui abrir a câmera manual neste aparelho. "
                        + "Use Importar fotos para trazer uma foto da galeria.", true);
                avisarCameraSeguro(new String[0], "sem-camera", "");
            } catch (RuntimeException e) {
                mostrarToast("Não consegui abrir a câmera manual neste aparelho. "
                        + "Use Importar fotos para trazer uma foto da galeria.", true);
                avisarCameraSeguro(new String[0], "erro-captura", String.valueOf(e.getMessage()));
            }
        });
    }

    /** Abre o seletor de documentos para restaurar um backup .lfbak. */
    public void abrirSeletorBackup() {
        runOnUiThread(() -> {
            Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
            intent.addCategory(Intent.CATEGORY_OPENABLE);
            intent.setType("*/*");
            intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            try {
                startActivityForResult(intent, PEDIDO_BACKUP);
            } catch (RuntimeException e) { // inclui ActivityNotFoundException
                mostrarToast("Não encontrei o seletor de arquivos neste aparelho "
                        + "para restaurar o backup.", true);
                avisarNativoSeguro("ponte-indisponivel", "seletor de backup");
            }
        });
    }

    /**
     * Copia os bytes de uma URI (picker/share) para um arquivo temporário no
     * sandbox. Devolve {status, nome, mime, bytes}: status "ok" ou código de
     * erro estável que o Rust traduz. Nunca lança para o JNI.
     */
    public String[] copiarUri(String uriTexto, String destinoTexto) {
        String nome = "foto";
        String mime = "";
        File destino = null;
        try {
            if (uriTexto == null || uriTexto.isEmpty()
                    || destinoTexto == null || destinoTexto.isEmpty()) {
                return new String[]{"arquivo-sumiu", nome, mime, "0"};
            }
            Uri uri = Uri.parse(uriTexto);
            if (uri == null) {
                return new String[]{"arquivo-sumiu", nome, mime, "0"};
            }
            String exibicao = nomeDeExibicao(uri);
            if (exibicao != null && !exibicao.isEmpty()) {
                nome = exibicao;
            }
            try {
                String tipo = getContentResolver().getType(uri);
                mime = tipo == null ? "" : tipo;
            } catch (RuntimeException ignorado) {
                mime = "";
            }
            destino = new File(destinoTexto);
            File pai = destino.getParentFile();
            if (pai != null && !pai.exists() && !pai.mkdirs() && !pai.exists()) {
                return new String[]{"io", nome, mime, "0"};
            }
            // Abre a entrada ANTES de criar/truncar o destino.
            InputStream entrada;
            try {
                entrada = getContentResolver().openInputStream(uri);
            } catch (SecurityException e) {
                return new String[]{"leitura-negada", nome, mime, "0"};
            } catch (FileNotFoundException e) {
                return new String[]{"arquivo-sumiu", nome, mime, "0"};
            }
            if (entrada == null) {
                return new String[]{"arquivo-sumiu", nome, mime, "0"};
            }
            long bytes;
            try (InputStream in = entrada;
                 FileOutputStream saida = new FileOutputStream(destino)) {
                bytes = copiar(in, saida);
                saida.getFD().sync();
            }
            return new String[]{"ok", nome, mime, Long.toString(bytes)};
        } catch (SecurityException e) {
            apagar(destino);
            return new String[]{"leitura-negada", nome, mime, "0"};
        } catch (FileNotFoundException e) {
            apagar(destino);
            return new String[]{"arquivo-sumiu", nome, mime, "0"};
        } catch (IOException e) {
            apagar(destino);
            return new String[]{codigoIo(e), nome, mime, "0"};
        } catch (RuntimeException e) {
            apagar(destino);
            return new String[]{"io", nome, mime, "0"};
        }
    }

    /**
     * Exporta um arquivo já pronto (sem GPS, conferido no Rust) para
     * Pictures/Lightforge na galeria. Devolve {status, detalhe}.
     */
    public String[] exportarParaGaleria(String caminho, String nome, String mime) {
        if (caminho == null || caminho.isEmpty()) {
            return new String[]{"arquivo-sumiu", nome == null ? "foto" : nome};
        }
        if (nome == null || nome.isEmpty()) {
            nome = "foto-lightforge.jpg";
        }
        if (mime == null || mime.isEmpty()) {
            mime = "image/jpeg";
        }
        File origem = new File(caminho);
        if (!origem.isFile()) {
            return new String[]{"arquivo-sumiu", nome};
        }
        if (Build.VERSION.SDK_INT >= 29) {
            return exportarMediaStore(origem, nome, mime);
        }
        if (checkSelfPermission(Manifest.permission.WRITE_EXTERNAL_STORAGE)
                != PackageManager.PERMISSION_GRANTED) {
            exportacaoPendente = new String[]{caminho, nome, mime};
            runOnUiThread(() -> requestPermissions(
                    new String[]{Manifest.permission.WRITE_EXTERNAL_STORAGE},
                    PEDIDO_PERMISSAO_GALERIA));
            return new String[]{"aguardando-permissao", nome};
        }
        return exportarLegado(origem, nome, mime);
    }

    /**
     * Abre o share sheet com o arquivo que o Rust preparou em
     * cache/compartilhar (servido pelo LightforgeFileProvider).
     * Devolve {status, detalhe}.
     */
    public String[] compartilhar(String nome, String mime, String titulo) {
        if (nome == null || nome.isEmpty() || nome.contains("/") || nome.contains("\\")) {
            return new String[]{"arquivo-sumiu", nome == null ? "foto" : nome};
        }
        File arquivo = new File(new File(getCacheDir(), "compartilhar"), nome);
        if (!arquivo.isFile()) {
            return new String[]{"arquivo-sumiu", nome};
        }
        Uri uri = new Uri.Builder()
                .scheme("content")
                .authority(LightforgeFileProvider.AUTORIDADE)
                .appendPath(nome)
                .build();
        Intent intent = new Intent(Intent.ACTION_SEND);
        intent.setType(mime == null || mime.isEmpty() ? "application/octet-stream" : mime);
        intent.putExtra(Intent.EXTRA_STREAM, uri);
        // ClipData + flag: a permissão vai só para quem o usuário escolher
        // no chooser. Nada de grantUriPermission("*", ...).
        intent.setClipData(ClipData.newRawUri("foto", uri));
        intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        Intent chooser = Intent.createChooser(intent, titulo);
        chooser.setClipData(ClipData.newRawUri("foto", uri));
        chooser.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        // Espera a UI thread confirmar: ActivityNotFound assíncrono não pode
        // virar "ok" mentiroso para o Rust.
        CountDownLatch trava = new CountDownLatch(1);
        AtomicReference<String> resultado = new AtomicReference<>("ok");
        runOnUiThread(() -> {
            try {
                startActivity(chooser);
            } catch (ActivityNotFoundException e) {
                resultado.set("sem-app");
            } catch (RuntimeException e) {
                resultado.set("sem-app");
            } finally {
                trava.countDown();
            }
        });
        try {
            if (!trava.await(10, TimeUnit.SECONDS)) {
                return new String[]{"io", nome};
            }
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            return new String[]{"io", nome};
        }
        return new String[]{resultado.get(), nome};
    }

    // ---- rede de segurança Java: importar visível sem o egui ----

    /**
     * Barra flutuante permanente sobre a surface nativa, no canto onde o
     * egui põe os botões dele (inferior direito, acima da barra de abas):
     * "Importar fotos" à esquerda de "Câmera manual", os dois em Java. Se o
     * egui desenhar, a barra cobre os botões egui (mesmos rótulos, mesmas
     * ações) e nada duplica na tela; se o egui ficar preto, os dois
     * continuam visíveis e tocáveis.
     *
     * A barra é uma JANELA PRÓPRIA (Dialog não-modal), não uma view da
     * Activity: o NativeActivity toma a surface e a entrada da janela
     * (takeSurface/takeInputQueue), então view em addContentView não
     * desenha sobre o egui nem recebe toque (Galaxy A32, v4: barra
     * invisível). NOT_FOCUSABLE: não rouba foco/teclado/Voltar do nativo.
     * NOT_TOUCH_MODAL: toque fora da barra atravessa para a janela nativa
     * (o egui recebe o dedo normalmente); só os botões consomem toque.
     * Falha ao montar/mostrar a barra nunca derruba a Activity — e fica no
     * log, nunca silenciosa.
     */
    private void instalarBarraSeguranca() {
        if (barraSeguranca != null) {
            return;
        }
        try {
            LinearLayout barra = new LinearLayout(this);
            barra.setOrientation(LinearLayout.HORIZONTAL);
            barra.setGravity(Gravity.CENTER_VERTICAL);
            barra.setPadding(dp(6), dp(6), dp(6), dp(6));
            // O fundo da barra não consome toque: só os botões. Toque no
            // respiro entre eles atravessa para o egui (NOT_TOUCH_MODAL).
            barra.setClickable(false);
            barra.setFocusable(false);
            GradientDrawable fundo = new GradientDrawable();
            // Opaco de verdade: os botões egui de reserva moram logo abaixo
            // (mesmo canto, host.rs) e com fundo translúcido o fantasma deles
            // aparecia através da barra — duplicado piscando no A32 (v7).
            fundo.setColor(0xFF17130E); // carvão da marca, opaco
            fundo.setCornerRadius(dp(20));
            fundo.setStroke(dp(1), 0xFF3A2E22);
            barra.setBackground(fundo);
            barra.setElevation(dp(8));

            botaoImportar = botaoSeguranca("Importar fotos", 0xFFFF6A00, 0xFFD35400, 0xFF17130E);
            botaoImportar.setTypeface(Typeface.DEFAULT_BOLD);
            botaoImportar.setContentDescription("Importar fotos da galeria");
            botaoImportar.setOnClickListener(v -> abrirSeletorFotos());
            Button botaoCamera = botaoSeguranca("Câmera manual", 0xFF2A2118, 0xFF3A2E22, 0xFFE8E0D4);
            botaoCamera.setContentDescription("Abrir a câmera manual");
            botaoCamera.setOnClickListener(v -> abrirCameraManual());

            // Largura livre com mínimo: fontScale grande expande a barra
            // em vez de cortar o rótulo.
            botaoImportar.setMinWidth(dp(148));
            barra.addView(botaoImportar, new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.WRAP_CONTENT, dp(56)));
            botaoCamera.setMinWidth(dp(132));
            LinearLayout.LayoutParams paramsCamera = new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.WRAP_CONTENT, dp(56));
            paramsCamera.leftMargin = dp(8);
            barra.addView(botaoCamera, paramsCamera);

            Dialog janela = new Dialog(this, android.R.style.Theme_Translucent_NoTitleBar);
            janela.setContentView(barra);
            janela.setCancelable(false);
            Window janelaAndroid = janela.getWindow();
            if (janelaAndroid != null) {
                janelaAndroid.setBackgroundDrawable(new ColorDrawable(Color.TRANSPARENT));
                // Sem véu nenhum: setDimAmount(0) sozinho não basta — se o
                // tema do Dialog ligar FLAG_DIM_BEHIND, o WindowManager
                // desenha a camada de escurecimento atrás da janela (o véu
                // cinza do A32 na v7). Limpa a flag E zera a quantidade.
                janelaAndroid.clearFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND);
                janelaAndroid.setDimAmount(0f);
                janelaAndroid.addFlags(WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE
                        | WindowManager.LayoutParams.FLAG_NOT_TOUCH_MODAL
                        | WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN
                        // Camada acelerada: compor a barra em software sobre a
                        // surface Vulkan do egui é caminho de flicker em GPU
                        // fraca (Mali do A32).
                        | WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED);
                WindowManager.LayoutParams params = janelaAndroid.getAttributes();
                params.width = ViewGroup.LayoutParams.WRAP_CONTENT;
                params.height = ViewGroup.LayoutParams.WRAP_CONTENT;
                // Mesmo canto dos botões egui (host.rs): 12dp da direita,
                // 76dp acima da barra de abas + barra de navegação.
                params.gravity = Gravity.BOTTOM | Gravity.RIGHT;
                params.x = dp(12);
                params.y = dp(76) + alturaBarraNavegacao();
                // Sem animação de janela: o fade/scale padrão de Dialog é
                // outra fonte de véu piscando ao mostrar a barra.
                params.windowAnimations = 0;
                // E sem dim herdado do tema nos atributos finais também.
                params.dimAmount = 0f;
                params.flags &= ~WindowManager.LayoutParams.FLAG_DIM_BEHIND;
                janelaAndroid.setAttributes(params);
            }
            barraSeguranca = janela;
            Log.i("Lightforge", "barra de segurança montada (janela própria não-modal)");
        } catch (RuntimeException e) {
            barraSeguranca = null;
            Log.e("Lightforge", "barra de segurança não montou", e);
        }
    }

    /**
     * Mostra a barra UMA vez (onResume/onWindowFocusChanged); remontar se
     * preciso. Já mostrando, é no-op: show/dismiss repetido a cada
     * pause/resume/foco é o ciclo que fazia o véu piscar no A32 (v7) —
     * cada show() recria a camada da janela sobre a surface do egui.
     */
    private void mostrarBarraSeguranca() {
        instalarBarraSeguranca();
        if (barraSeguranca == null || barraSeguranca.isShowing() || !retomada
                || isFinishing() || isDestroyed()) {
            return;
        }
        try {
            barraSeguranca.show();
            Log.i("Lightforge", "barra de segurança visível sobre a surface");
        } catch (RuntimeException e) {
            // Janela ainda sem token válido (resume cedo demais): o próximo
            // onWindowFocusChanged tenta de novo; nunca crash por causa dela.
            Log.e("Lightforge", "barra de segurança não mostrou agora", e);
        }
    }

    /**
     * Dispensa a barra só na morte da Activity. Picker/câmera/fundo NÃO
     * herdam a barra: a janela dela pertence a esta Activity, então outra
     * Activity por cima (picker, câmera) ou o app em fundo já a tiram de
     * cena sem dismiss — e voltar não precisa de show() novo. Era esse
     * dismiss/show a cada pause/resume que piscava o véu no A32 (v7).
     */
    private void esconderBarraSeguranca() {
        if (barraSeguranca != null && barraSeguranca.isShowing()) {
            try {
                barraSeguranca.dismiss();
            } catch (RuntimeException ignorado) {
                // Activity morrendo: a janela morre com ela de qualquer jeito.
            }
        }
    }

    private Button botaoSeguranca(String rotulo, int fundo, int fundoPressionado, int texto) {
        Button b = new Button(this);
        b.setText(rotulo);
        b.setAllCaps(false);
        b.setTextSize(15);
        b.setTextColor(texto);
        b.setMinHeight(dp(56));
        b.setPadding(dp(12), 0, dp(12), 0);
        StateListDrawable estados = new StateListDrawable();
        estados.addState(new int[]{android.R.attr.state_pressed}, fundoBotao(fundoPressionado));
        estados.addState(new int[]{}, fundoBotao(fundo));
        b.setBackground(estados);
        return b;
    }

    private GradientDrawable fundoBotao(int cor) {
        GradientDrawable d = new GradientDrawable();
        d.setColor(cor);
        d.setCornerRadius(dp(14));
        return d;
    }

    private int alturaBarraNavegacao() {
        int id = getResources().getIdentifier(
                "navigation_bar_height", "dimen", "android");
        return id == 0 ? 0 : getResources().getDimensionPixelSize(id);
    }

    private int dp(int valor) {
        return Math.round(valor * getResources().getDisplayMetrics().density);
    }

    private void atualizarBotaoImportar() {
        if (botaoImportar == null) {
            return;
        }
        botaoImportar.setEnabled(!seletorAberto);
        botaoImportar.setText(seletorAberto ? "Abrindo…" : "Importar fotos");
    }

    /**
     * Resultado da importação vindo da ponte Rust (picker/share), já em
     * pt-BR com quantas importaram/duplicaram/falharam. Diálogo, não só
     * toast: com a tela do egui preta, ninguém pode perder esse aviso.
     * Chamado de thread do Rust; seguro antes do onResume (guarda e mostra
     * ao retomar) e com a Activity morrendo (cai para toast).
     */
    public void mostrarResultadoImportacao(String texto) {
        if (texto == null || texto.isEmpty()) {
            return;
        }
        runOnUiThread(() -> {
            seletorAberto = false;
            atualizarBotaoImportar();
            if (isFinishing() || isDestroyed()) {
                mostrarToast(texto, true);
            } else if (!retomada) {
                resultadoPendente = texto;
            } else {
                mostrarDialogoResultado(texto);
            }
        });
    }

    private void mostrarDialogoResultado(String texto) {
        try {
            new AlertDialog.Builder(this, android.R.style.Theme_Material_Dialog_Alert)
                    .setTitle("Importação de fotos")
                    .setMessage(texto)
                    .setPositiveButton("Entendi", null)
                    .show();
        } catch (RuntimeException e) {
            mostrarToast(texto, true);
        }
    }

    private void mostrarToast(String texto, boolean longo) {
        runOnUiThread(() -> {
            try {
                Toast.makeText(getApplicationContext(), texto,
                        longo ? Toast.LENGTH_LONG : Toast.LENGTH_SHORT).show();
            } catch (RuntimeException ignorado) {
                // Toast é o último recurso; se nem ele vai, nada a fazer aqui.
            }
        });
    }

    // Falha da ponte Java -> Rust: SEMPRE com a exceção real no log
    // (Log.e + stack) e mensagem ao usuário que distingue as causas —
    // biblioteca não carregou na abertura, símbolo nativo ausente nesta
    // versão, ou erro interno inesperado. O diálogo genérico de antes
    // ("a parte interna não respondeu") escondeu um UnsatisfiedLinkError
    // por uma versão inteira no aparelho real (v7); nunca mais.
    private static void registrarFalhaPonte(String onde, Throwable e) {
        Log.e("Lightforge", "ponte Java->Rust falhou em " + onde
                + " (biblioteca carregada=" + PONTE_CARREGADA + ")", e);
    }

    private static String mensagemFalhaPonte(String acao, Throwable e) {
        String detalhe = e.getClass().getSimpleName()
                + (e.getMessage() == null ? "" : ": " + e.getMessage());
        if (detalhe.length() > 220) {
            detalhe = detalhe.substring(0, 220) + "…";
        }
        if (!PONTE_CARREGADA) {
            return "Não consegui " + acao + ": a biblioteca interna do "
                    + "Lightforge não carregou na abertura do app, então nada "
                    + "foi guardado. Reinstale o app por cima (sem apagar os "
                    + "dados) e tente de novo. Detalhe: " + detalhe;
        }
        if (e instanceof UnsatisfiedLinkError) {
            return "Não consegui " + acao + ": esta versão do Lightforge "
                    + "está com a ponte interna quebrada (símbolo nativo "
                    + "ausente), então nada foi guardado. Instale a versão "
                    + "mais nova por cima, sem apagar os dados. Detalhe: "
                    + detalhe;
        }
        return "Não consegui " + acao + " por um erro interno inesperado, "
                + "então nada foi guardado. Feche e abra o app de novo e "
                + "tente outra vez. Detalhe: " + detalhe;
    }

    // Chamadas nativas que não podem derrubar a Activity se o símbolo da
    // ponte sumir (versão desencontrada): o usuário vê o aviso em pt-BR e
    // a barra continua viva, em vez de crash ao voltar do picker/share.
    // O aviso já foi dado por quem chamou; aqui fica o registro no log.
    private void avisarNativoSeguro(String codigo, String detalhe) {
        try {
            nativeMensagem(codigo, detalhe);
        } catch (UnsatisfiedLinkError | RuntimeException e) {
            registrarFalhaPonte("nativeMensagem(" + codigo + ")", e);
        }
    }

    private void avisarCameraSeguro(String[] caminhos, String codigo, String detalhe) {
        try {
            nativeCameraResultado(caminhos, codigo, detalhe);
        } catch (UnsatisfiedLinkError | RuntimeException e) {
            registrarFalhaPonte("nativeCameraResultado(" + codigo + ")", e);
        }
    }

    // ---- Android -> Rust (callbacks nativos) ----

    private native void nativeIntent(String acao, String tipo, String[] uris);

    private native void nativeSeletorResultado(String[] uris, boolean cancelado);

    private native void nativeMensagem(String codigo, String detalhe);

    private native void nativeBackupResultado(String uri, boolean cancelado);

    private native void nativeCameraResultado(String[] caminhos, String codigo, String detalhe);

    @Override
    protected void onCreate(Bundle estado) {
        super.onCreate(estado); // NativeActivity carrega o .so aqui
        instalarBarraSeguranca(); // monta a janela; quem mostra é o onResume
        entregarIntent(getIntent());
    }

    @Override
    protected void onResume() {
        super.onResume();
        retomada = true;
        mostrarBarraSeguranca(); // janela própria: visível mesmo sem egui
        if (resultadoPendente != null) {
            String texto = resultadoPendente;
            resultadoPendente = null;
            mostrarDialogoResultado(texto);
        }
    }

    @Override
    protected void onPause() {
        retomada = false;
        // A barra NÃO é dispensada aqui: a janela dela é desta Activity e
        // sai de cena sozinha sob picker/câmera/fundo. Dismiss+show a cada
        // pause/resume recriava a camada sobre a surface e piscava (v7).
        super.onPause();
    }

    @Override
    public void onWindowFocusChanged(boolean temFoco) {
        super.onWindowFocusChanged(temFoco);
        if (temFoco && retomada) {
            // Segunda chance se o show() do onResume veio cedo demais para
            // o token da janela; com foco, a barra tem que estar na tela.
            mostrarBarraSeguranca();
        }
    }

    @Override
    protected void onDestroy() {
        esconderBarraSeguranca();
        barraSeguranca = null;
        super.onDestroy();
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        entregarIntent(intent);
    }

    /** Extrai ação/tipo/URIs e entrega ao Rust classificar. Nada é descartado aqui. */
    private void entregarIntent(Intent intent) {
        if (intent == null) {
            return;
        }
        String acao = intent.getAction();
        if (acao == null || Intent.ACTION_MAIN.equals(acao)) {
            return; // abertura normal pelo ícone: não é importação
        }
        if (ACAO_IMPORTAR.equals(acao)) {
            // Atalho "Importar da galeria" (long-press no ícone / share
            // target): abre o picker direto no Java, sem depender de o
            // Rust/egui responder primeiro. O resultado volta pela ponte.
            abrirSeletorFotos();
            return;
        }
        List<String> uris = new ArrayList<>();
        try {
            ClipData clipe = intent.getClipData();
            if (clipe != null) {
                for (int i = 0; i < clipe.getItemCount(); i++) {
                    ClipData.Item item = clipe.getItemAt(i);
                    Uri uri = item == null ? null : item.getUri();
                    if (uri != null && !uris.contains(uri.toString())) {
                        uris.add(uri.toString());
                    }
                }
            }
        } catch (RuntimeException ignorado) {
            // Segue para EXTRA_STREAM/data abaixo.
        }
        if (Intent.ACTION_SEND_MULTIPLE.equals(acao)) {
            ArrayList<Uri> lista = extrairLista(intent);
            if (lista != null) {
                for (Uri uri : lista) {
                    if (uri != null && !uris.contains(uri.toString())) {
                        uris.add(uri.toString());
                    }
                }
            }
        } else if (Intent.ACTION_SEND.equals(acao)) {
            Uri uri = extrairUm(intent);
            if (uri != null && !uris.contains(uri.toString())) {
                uris.add(uri.toString());
            }
        } else if (intent.getData() != null
                && !uris.contains(intent.getData().toString())) {
            uris.add(intent.getData().toString());
        }
        // Feedback imediato no Java (o diálogo com o resultado vem da
        // ponte); share continua entrando pela classificação do Rust.
        if (uris.isEmpty()) {
            mostrarToast("Nenhuma foto chegou ao Lightforge. Compartilhe a foto "
                    + "(não o link) ou toque em Importar fotos.", true);
        } else {
            mostrarToast(uris.size() == 1
                    ? "Importando a foto compartilhada…"
                    : "Importando " + uris.size() + " fotos compartilhadas…", false);
        }
        // Lista vazia também vai: share de texto/link vira erro acionável no
        // Rust, nunca silêncio (bug do JPG arrastado, versão Android).
        try {
            nativeIntent(acao, intent.getType(), uris.toArray(new String[0]));
        } catch (UnsatisfiedLinkError | RuntimeException e) {
            registrarFalhaPonte("nativeIntent(" + acao + ")", e);
            mostrarToast(mensagemFalhaPonte("importar a foto compartilhada", e)
                    + " Depois, toque em Importar fotos.", true);
        }
    }

    @SuppressWarnings("deprecation")
    private Uri extrairUm(Intent intent) {
        if (Build.VERSION.SDK_INT >= 33) {
            return intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri.class);
        }
        return intent.getParcelableExtra(Intent.EXTRA_STREAM);
    }

    @SuppressWarnings("deprecation")
    private ArrayList<Uri> extrairLista(Intent intent) {
        if (Build.VERSION.SDK_INT >= 33) {
            return intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri.class);
        }
        return intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM);
    }

    @Override
    protected void onActivityResult(int pedido, int resultado, Intent dados) {
        super.onActivityResult(pedido, resultado, dados);
        if (pedido == PEDIDO_CAMERA) {
            String[] caminhos = dados == null ? null
                    : dados.getStringArrayExtra(CameraManualActivity.EXTRA_CAMINHOS);
            String codigo = dados == null ? null
                    : dados.getStringExtra(CameraManualActivity.EXTRA_CODIGO);
            String detalhe = dados == null ? null
                    : dados.getStringExtra(CameraManualActivity.EXTRA_DETALHE);
            String[] fotos = caminhos == null ? new String[0] : caminhos;
            if (fotos.length > 0) {
                mostrarToast(fotos.length == 1
                        ? "Foto da câmera recebida, guardando na biblioteca…"
                        : fotos.length + " fotos da câmera recebidas, guardando na biblioteca…",
                        false);
            } else if (!"cancelado".equals(codigo)) {
                mostrarToast("A câmera manual não entregou foto. "
                        + "Tente de novo ou toque em Importar fotos.", true);
            }
            avisarCameraSeguro(fotos,
                    codigo == null ? "cancelado" : codigo,
                    detalhe == null ? "" : detalhe);
            return;
        }
        if (pedido == PEDIDO_BACKUP) {
            try {
                if (resultado != RESULT_OK || dados == null || dados.getData() == null) {
                    nativeBackupResultado("", true);
                } else {
                    nativeBackupResultado(dados.getData().toString(), false);
                }
            } catch (UnsatisfiedLinkError | RuntimeException e) {
                registrarFalhaPonte("nativeBackupResultado", e);
                mostrarToast(mensagemFalhaPonte("restaurar o backup", e), true);
            }
            return;
        }
        if (pedido != PEDIDO_SELETOR) {
            return;
        }
        seletorAberto = false;
        atualizarBotaoImportar();
        if (resultado != RESULT_OK || dados == null) {
            mostrarToast("Importação cancelada — nenhuma foto foi escolhida.", false);
            try {
                nativeSeletorResultado(new String[0], true);
            } catch (UnsatisfiedLinkError | RuntimeException e) {
                // Cancelamento já avisado no toast; nada a importar. Mas se
                // nem o cancelamento atravessa, a ponte está quebrada e o
                // próximo import vai falhar igual: fica no log.
                registrarFalhaPonte("nativeSeletorResultado(cancelado)", e);
            }
            return;
        }
        List<String> uris = new ArrayList<>();
        ClipData clipe = dados.getClipData();
        if (clipe != null) {
            for (int i = 0; i < clipe.getItemCount(); i++) {
                ClipData.Item item = clipe.getItemAt(i);
                Uri uri = item == null ? null : item.getUri();
                if (uri != null && !uris.contains(uri.toString())) {
                    uris.add(uri.toString());
                }
            }
        } else if (dados.getData() != null) {
            uris.add(dados.getData().toString());
        }
        for (String texto : uris) {
            try {
                getContentResolver().takePersistableUriPermission(
                        Uri.parse(texto), Intent.FLAG_GRANT_READ_URI_PERMISSION);
            } catch (SecurityException ignorado) {
                // Picker não oferece permissão persistida; a cópia imediata
                // para o sandbox é o que importa (copy-in).
            }
        }
        // Feedback imediato; o diálogo final (quantas importaram/falharam)
        // vem da ponte via mostrarResultadoImportacao, sem depender do egui.
        if (!uris.isEmpty()) {
            mostrarToast(uris.size() == 1
                    ? "Importando 1 foto…"
                    : "Importando " + uris.size() + " fotos…", false);
        }
        try {
            nativeSeletorResultado(uris.toArray(new String[0]), false);
        } catch (UnsatisfiedLinkError | RuntimeException e) {
            registrarFalhaPonte("nativeSeletorResultado(" + uris.size() + " fotos)", e);
            mostrarResultadoImportacao(mensagemFalhaPonte("importar agora", e)
                    + " Depois, toque em Importar fotos.");
        }
    }

    @Override
    public void onRequestPermissionsResult(int pedido, String[] permissoes, int[] resultados) {
        super.onRequestPermissionsResult(pedido, permissoes, resultados);
        if (pedido != PEDIDO_PERMISSAO_GALERIA || exportacaoPendente == null) {
            return;
        }
        String[] pendente = exportacaoPendente;
        boolean concedida = resultados != null && resultados.length > 0
                && resultados[0] == PackageManager.PERMISSION_GRANTED;
        exportacaoPendente = null;
        // Quem retoma é a fila no Rust (cópia segura re-preparada); o Java
        // não exporta direto por fora da fila nem com o arquivo original.
        avisarNativoSeguro(concedida ? "permissao-concedida" : "permissao-negada", pendente[1]);
    }

    // ---- internos ----

    private String[] exportarMediaStore(File origem, String nome, String mime) {
        ContentResolver resolver = getContentResolver();
        ContentValues valores = new ContentValues();
        valores.put(MediaStore.Images.Media.DISPLAY_NAME, nome);
        valores.put(MediaStore.Images.Media.MIME_TYPE, mime);
        valores.put(MediaStore.Images.Media.RELATIVE_PATH, "Pictures/Lightforge");
        valores.put(MediaStore.Images.Media.IS_PENDING, 1);
        Uri destino;
        try {
            destino = resolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, valores);
        } catch (RuntimeException e) {
            return new String[]{"io", nome};
        }
        if (destino == null) {
            return new String[]{"io", nome};
        }
        try {
            long copiados;
            try (InputStream entrada = new FileInputStream(origem);
                 OutputStream saida = resolver.openOutputStream(destino)) {
                if (saida == null) {
                    throw new IOException("MediaStore sem saída");
                }
                copiados = copiar(entrada, saida);
            }
            if (copiados != origem.length()) {
                throw new IOException("cópia incompleta para a galeria");
            }
            valores.clear();
            valores.put(MediaStore.Images.Media.IS_PENDING, 0);
            int atualizados;
            try {
                atualizados = resolver.update(destino, valores, null, null);
            } catch (RuntimeException e) {
                atualizados = 0;
            }
            if (atualizados != 1) {
                // IS_PENDING não limpou: não anuncia sucesso com foto invisível.
                apagarMediaStore(resolver, destino);
                return new String[]{"io", nome};
            }
            return new String[]{"ok", destino.toString()};
        } catch (IOException e) {
            apagarMediaStore(resolver, destino);
            return new String[]{codigoIo(e), nome};
        } catch (RuntimeException e) {
            apagarMediaStore(resolver, destino);
            return new String[]{"io", nome};
        }
    }

    private static void apagarMediaStore(ContentResolver resolver, Uri destino) {
        try {
            resolver.delete(destino, null, null); // nada pela metade na galeria
        } catch (RuntimeException ignorado) {
            // Melhor esforço; o erro original já vai ser reportado.
        }
    }

    @SuppressWarnings("deprecation")
    private String[] exportarLegado(File origem, String nome, String mime) {
        File pasta = new File(
                Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_PICTURES),
                "Lightforge");
        if (!pasta.exists() && !pasta.mkdirs() && !pasta.exists()) {
            return new String[]{"io", nome};
        }
        File destino = new File(pasta, nome);
        // Temporário único + rename: falha não trunca foto que já estava lá.
        File temporario = new File(pasta,
                ".exportar-" + android.os.Process.myPid() + "-"
                        + System.nanoTime() + ".part");
        try {
            long copiados;
            try (InputStream entrada = new FileInputStream(origem);
                 FileOutputStream saida = new FileOutputStream(temporario)) {
                copiados = copiar(entrada, saida);
                saida.getFD().sync();
            }
            if (copiados != origem.length()) {
                throw new IOException("cópia incompleta para a galeria");
            }
            if (!temporario.renameTo(destino)) {
                throw new IOException("não consegui finalizar a foto na galeria");
            }
        } catch (IOException e) {
            apagar(temporario);
            return new String[]{codigoIo(e), nome};
        } catch (RuntimeException e) {
            apagar(temporario);
            return new String[]{"io", nome};
        }
        MediaScannerConnection.scanFile(this, new String[]{destino.getAbsolutePath()},
                new String[]{mime}, null);
        return new String[]{"ok", destino.getAbsolutePath()};
    }

    private String nomeDeExibicao(Uri uri) {
        try (Cursor cursor = getContentResolver().query(
                uri, new String[]{OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (cursor != null && cursor.moveToFirst() && cursor.getColumnCount() > 0) {
                String nome = cursor.getString(0);
                if (nome != null && !nome.isEmpty()) {
                    return nome;
                }
            }
        } catch (RuntimeException ignorado) {
            // Sem nome de exibição: cai para o último segmento da URI.
        }
        String ultimo = uri.getLastPathSegment();
        return ultimo == null || ultimo.isEmpty() ? "foto" : ultimo;
    }

    private static long copiar(InputStream entrada, OutputStream saida) throws IOException {
        byte[] buffer = new byte[64 * 1024];
        long total = 0;
        int lidos;
        while ((lidos = entrada.read(buffer)) != -1) {
            saida.write(buffer, 0, lidos);
            total += lidos;
        }
        saida.flush();
        return total;
    }

    private static String codigoIo(IOException e) {
        String mensagem = e.getMessage();
        if (mensagem != null && mensagem.contains("No space") || mensagem.contains("no space")) {
            return "sem-espaco";
        }
        return "io";
    }

    private static void apagar(File arquivo) {
        if (arquivo != null && arquivo.exists()) {
            //noinspection ResultOfMethodCallIgnored
            arquivo.delete();
        }
    }
}
