package br.ferreira.lightforge;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;
import android.webkit.MimeTypeMap;

import java.io.File;
import java.io.FileNotFoundException;
import java.io.IOException;

/**
 * Serve, só para leitura, o arquivo que o Rust preparou em
 * cache/compartilhar para o share sheet — o FileProvider do AndroidX sem
 * arrastar o AndroidX inteiro para o APK. Exported=false com
 * grantUriPermissions: só quem recebeu o intent lê, e só aquele arquivo.
 * Caminho fora da pasta de compartilhamento é recusado (sem travessia).
 */
public class LightforgeFileProvider extends ContentProvider {
    public static final String AUTORIDADE = "br.ferreira.lightforge.arquivos";

    private File arquivoDe(Uri uri) throws FileNotFoundException {
        String nome = uri.getLastPathSegment();
        if (nome == null || nome.isEmpty() || nome.contains("/") || nome.contains("\\")) {
            throw new FileNotFoundException("nome inválido");
        }
        if (getContext() == null || getContext().getCacheDir() == null) {
            throw new FileNotFoundException("sem contexto");
        }
        File pasta = new File(getContext().getCacheDir(), "compartilhar");
        File arquivo = new File(pasta, nome);
        try {
            String canonico = arquivo.getCanonicalPath();
            if (!canonico.startsWith(pasta.getCanonicalPath() + File.separator)) {
                throw new FileNotFoundException("fora da pasta de compartilhamento");
            }
        } catch (IOException e) {
            throw new FileNotFoundException(e.getMessage());
        }
        if (!arquivo.isFile()) {
            throw new FileNotFoundException(nome);
        }
        return arquivo;
    }

    @Override
    public boolean onCreate() {
        return true;
    }

    @Override
    public Cursor query(Uri uri, String[] projecao, String selecao,
                        String[] argumentos, String ordem) {
        try {
            File arquivo = arquivoDe(uri);
            MatrixCursor cursor = new MatrixCursor(
                    new String[]{OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE});
            cursor.addRow(new Object[]{arquivo.getName(), arquivo.length()});
            return cursor;
        } catch (FileNotFoundException e) {
            return new MatrixCursor(
                    new String[]{OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE});
        }
    }

    @Override
    public String getType(Uri uri) {
        String nome = uri.getLastPathSegment();
        if (nome != null) {
            int ponto = nome.lastIndexOf('.');
            if (ponto >= 0) {
                String mime = MimeTypeMap.getSingleton()
                        .getMimeTypeFromExtension(nome.substring(ponto + 1).toLowerCase());
                if (mime != null) {
                    return mime;
                }
            }
        }
        return nome != null && nome.endsWith(".lfbak")
                ? "application/octet-stream" : "image/jpeg";
    }

    @Override
    public ParcelFileDescriptor openFile(Uri uri, String modo) throws FileNotFoundException {
        if (!"r".equals(modo)) {
            throw new FileNotFoundException("somente leitura");
        }
        return ParcelFileDescriptor.open(arquivoDe(uri), ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override
    public Uri insert(Uri uri, ContentValues valores) {
        throw new UnsupportedOperationException("somente leitura");
    }

    @Override
    public int update(Uri uri, ContentValues valores, String selecao, String[] argumentos) {
        throw new UnsupportedOperationException("somente leitura");
    }

    @Override
    public int delete(Uri uri, String selecao, String[] argumentos) {
        throw new UnsupportedOperationException("somente leitura");
    }
}
