package br.ferreira.lightforge;

import android.Manifest;
import android.app.NativeActivity;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.media.MediaScannerConnection;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.provider.MediaStore;
import android.provider.OpenableColumns;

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
 * Permissões: nenhuma para picker/share. WRITE_EXTERNAL_STORAGE só até o
 * API 28 (exportar para a galeria em Android antigo); do 29 em diante é
 * MediaStore sem permissão. Nada de READ_MEDIA_IMAGES.
 */
public class LightforgeActivity extends NativeActivity {
    private static final int PEDIDO_SELETOR = 4101;
    private static final int PEDIDO_PERMISSAO_GALERIA = 4102;
    private static final int PEDIDO_BACKUP = 4103;
    private static final int PEDIDO_CAMERA = 4104;
    public static final String ACAO_IMPORTAR = "br.ferreira.lightforge.IMPORTAR";

    // Exportação antiga (API <= 28) aguardando a permissão do usuário.
    private String[] exportacaoPendente;

    // ---- Rust -> Java (chamados via JNI pela ponte) ----

    /** Abre o photo picker do sistema (API 33+) ou o seletor de documentos. */
    public void abrirSeletorFotos() {
        runOnUiThread(() -> {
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
                startActivityForResult(intent, PEDIDO_SELETOR);
            } catch (ActivityNotFoundException e) {
                nativeMensagem("ponte-indisponivel", "seletor de fotos");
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
                nativeCameraResultado(new String[0], "sem-camera", "");
            } catch (RuntimeException e) {
                nativeCameraResultado(new String[0], "erro-captura", String.valueOf(e.getMessage()));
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
            } catch (ActivityNotFoundException e) {
                nativeMensagem("ponte-indisponivel", "seletor de backup");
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

    // ---- Android -> Rust (callbacks nativos) ----

    private native void nativeIntent(String acao, String tipo, String[] uris);

    private native void nativeSeletorResultado(String[] uris, boolean cancelado);

    private native void nativeMensagem(String codigo, String detalhe);

    private native void nativeBackupResultado(String uri, boolean cancelado);

    private native void nativeCameraResultado(String[] caminhos, String codigo, String detalhe);

    @Override
    protected void onCreate(Bundle estado) {
        super.onCreate(estado); // NativeActivity carrega o .so aqui
        entregarIntent(getIntent());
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
            // Atalho "Importar da galeria" (long-press no ícone / share target).
            nativeMensagem("abrir-seletor", "");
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
        // Lista vazia também vai: share de texto/link vira erro acionável no
        // Rust, nunca silêncio (bug do JPG arrastado, versão Android).
        nativeIntent(acao, intent.getType(), uris.toArray(new String[0]));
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
            nativeCameraResultado(
                    caminhos == null ? new String[0] : caminhos,
                    codigo == null ? "cancelado" : codigo,
                    detalhe == null ? "" : detalhe);
            return;
        }
        if (pedido == PEDIDO_BACKUP) {
            if (resultado != RESULT_OK || dados == null || dados.getData() == null) {
                nativeBackupResultado("", true);
            } else {
                nativeBackupResultado(dados.getData().toString(), false);
            }
            return;
        }
        if (pedido != PEDIDO_SELETOR) {
            return;
        }
        if (resultado != RESULT_OK || dados == null) {
            nativeSeletorResultado(new String[0], true);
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
        nativeSeletorResultado(uris.toArray(new String[0]), false);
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
        nativeMensagem(concedida ? "permissao-concedida" : "permissao-negada", pendente[1]);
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
