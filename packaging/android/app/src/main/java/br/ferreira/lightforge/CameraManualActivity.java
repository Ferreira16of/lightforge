package br.ferreira.lightforge;

import android.Manifest;
import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.ImageFormat;
import android.graphics.SurfaceTexture;
import android.hardware.camera2.CameraAccessException;
import android.hardware.camera2.CameraCaptureSession;
import android.hardware.camera2.CameraCharacteristics;
import android.hardware.camera2.CameraDevice;
import android.hardware.camera2.CameraManager;
import android.hardware.camera2.CaptureRequest;
import android.hardware.camera2.CaptureResult;
import android.hardware.camera2.DngCreator;
import android.hardware.camera2.TotalCaptureResult;
import android.hardware.camera2.params.StreamConfigurationMap;
import android.media.Image;
import android.media.ImageReader;
import android.os.Bundle;
import android.os.Handler;
import android.os.HandlerThread;
import android.util.Range;
import android.util.Size;
import android.view.Gravity;
import android.view.Surface;
import android.view.TextureView;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.SeekBar;
import android.widget.TextView;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Date;
import java.util.List;
import java.util.Locale;

/**
 * Câmera manual do Lightforge (Camera2): preview + ISO/tempo/foco/branco
 * manuais dentro das faixas que o aparelho declara, RAW/DNG via
 * {@link DngCreator} da plataforma quando o aparelho declara RAW, JPEG
 * sempre. Sem RAW: salva JPEG e diz isso na tela ANTES de fotografar e no
 * resultado — nunca finge DNG.
 *
 * A foto sai para {@code files/biblioteca/tmp/} e volta por resultado para a
 * {@link LightforgeActivity}, que entrega ao Rust importar na biblioteca
 * copy-in (hash/dedup). Permissão CAMERA só aqui, só ao abrir a câmera;
 * negada = volta com código, sem crash e sem insistir.
 *
 * O que só aparelho real prova: faixas reais, cor das matrizes declaradas,
 * comportamento do HAL. Este código trata ausência de cada capacidade como
 * estado normal, não como exceção.
 */
public class CameraManualActivity extends Activity {
    public static final String EXTRA_CAMINHOS = "caminhos";
    public static final String EXTRA_CODIGO = "codigo";
    public static final String EXTRA_DETALHE = "detalhe";
    private static final int PEDIDO_PERMISSAO = 4201;

    private TextureView preview;
    private TextView status;
    private TextView rotuloIso;
    private TextView rotuloTempo;
    private TextView rotuloFoco;
    private TextView rotuloBranco;
    private SeekBar sliderIso;
    private SeekBar sliderTempo;
    private SeekBar sliderFoco;
    private SeekBar sliderBranco;
    private Button botaoCapturar;

    private HandlerThread thread;
    private Handler fundo;
    private CameraManager gerente;
    private String[] cameras = new String[0];
    private int indiceCamera = 0;
    private String cameraId;
    private CameraCharacteristics caracteristicas;
    private CameraDevice aparelho;
    private CameraCaptureSession sessao;
    private ImageReader leitorJpeg;
    private ImageReader leitorRaw;
    private boolean temRaw;
    private Range<Integer> faixaIso;
    private Range<Long> faixaTempo;
    private float focoMaximo; // dioptrias; 0 = sem foco manual
    private boolean exposicaoManual;
    private boolean focoManual;
    private boolean brancoManual;
    private boolean capturando;
    private boolean terminou;
    private boolean preparado;

    // Captura em andamento: pares imagem/resultado chegam em qualquer ordem.
    private Image imagemJpeg;
    private Image imagemRaw;
    private TotalCaptureResult resultadoCaptura;
    private String carimbo;

    @Override
    protected void onCreate(Bundle estado) {
        super.onCreate(estado);
        montarTela();
        gerente = (CameraManager) getSystemService(Context.CAMERA_SERVICE);
        if (checkSelfPermission(Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED) {
            status.setText("O Lightforge precisa da permissão de câmera só para fotografar aqui.");
            requestPermissions(new String[]{Manifest.permission.CAMERA}, PEDIDO_PERMISSAO);
        } else {
            preparar();
        }
    }

    @Override
    public void onRequestPermissionsResult(int pedido, String[] permissoes, int[] resultados) {
        super.onRequestPermissionsResult(pedido, permissoes, resultados);
        if (pedido != PEDIDO_PERMISSAO) {
            return;
        }
        boolean concedida = resultados != null && resultados.length > 0
                && resultados[0] == PackageManager.PERMISSION_GRANTED;
        if (concedida) {
            preparar();
        } else {
            terminar(new String[0], "permissao-negada", "");
        }
    }

    // ---- tela (programática, pt-BR, toque ≥ 48dp) ----

    private int dp(int valor) {
        return Math.round(valor * getResources().getDisplayMetrics().density);
    }

    private TextView texto(String conteudo, float tamanho) {
        TextView t = new TextView(this);
        t.setText(conteudo);
        t.setTextSize(tamanho);
        t.setTextColor(0xFFF2F2F5);
        t.setPadding(dp(16), dp(6), dp(16), dp(2));
        return t;
    }

    private SeekBar slider(int maximo, int inicial) {
        SeekBar s = new SeekBar(this);
        s.setMax(maximo);
        s.setProgress(inicial);
        s.setMinimumHeight(dp(56));
        s.setPadding(dp(16), dp(8), dp(16), dp(8));
        return s;
    }

    private Button botao(String rotulo, int alturaDp) {
        Button b = new Button(this);
        b.setText(rotulo);
        b.setMinHeight(dp(alturaDp));
        b.setAllCaps(false);
        return b;
    }

    private void montarTela() {
        FrameLayout raiz = new FrameLayout(this);
        raiz.setBackgroundColor(0xFF050507);
        preview = new TextureView(this);
        raiz.addView(preview, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        LinearLayout painel = new LinearLayout(this);
        painel.setOrientation(LinearLayout.VERTICAL);
        painel.setBackgroundColor(0xE617171D);
        status = texto("Abrindo a câmera…", 15);
        painel.addView(status);
        rotuloIso = texto("ISO", 14);
        sliderIso = slider(1000, 200);
        rotuloTempo = texto("Tempo", 14);
        sliderTempo = slider(1000, 500);
        rotuloFoco = texto("Foco", 14);
        sliderFoco = slider(1000, 500);
        rotuloBranco = texto("Branco", 14);
        sliderBranco = slider(1000, 600);
        painel.addView(rotuloIso);
        painel.addView(sliderIso);
        painel.addView(rotuloTempo);
        painel.addView(sliderTempo);
        painel.addView(rotuloFoco);
        painel.addView(sliderFoco);
        painel.addView(rotuloBranco);
        painel.addView(sliderBranco);

        LinearLayout linha = new LinearLayout(this);
        linha.setOrientation(LinearLayout.HORIZONTAL);
        linha.setGravity(Gravity.CENTER);
        Button fechar = botao("Fechar", 56);
        fechar.setOnClickListener(v -> terminar(new String[0], "cancelado", ""));
        Button automatico = botao("Automático", 56);
        automatico.setOnClickListener(v -> {
            exposicaoManual = false;
            focoManual = false;
            brancoManual = false;
            atualizarRotulos();
            repetirPreview();
        });
        Button trocar = botao("Trocar câmera", 56);
        trocar.setOnClickListener(v -> {
            if (cameras.length > 1 && !capturando) {
                indiceCamera = (indiceCamera + 1) % cameras.length;
                fecharAparelho();
                abrirCamera();
            }
        });
        botaoCapturar = botao("Fotografar", 72);
        botaoCapturar.setOnClickListener(v -> capturar());
        linha.addView(fechar, new LinearLayout.LayoutParams(0, dp(56), 1));
        linha.addView(automatico, new LinearLayout.LayoutParams(0, dp(56), 1));
        linha.addView(trocar, new LinearLayout.LayoutParams(0, dp(56), 1));
        linha.addView(botaoCapturar, new LinearLayout.LayoutParams(0, dp(72), 1.4f));
        painel.addView(linha);

        ScrollView rolagem = new ScrollView(this);
        rolagem.addView(painel);
        FrameLayout.LayoutParams params = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        params.gravity = Gravity.BOTTOM;
        raiz.addView(rolagem, params);
        setContentView(raiz);

        SeekBar.OnSeekBarChangeListener ouvinte = new SeekBar.OnSeekBarChangeListener() {
            @Override
            public void onProgressChanged(SeekBar s, int progresso, boolean doUsuario) {
                if (!doUsuario) {
                    return;
                }
                if (s == sliderIso || s == sliderTempo) {
                    exposicaoManual = faixaIso != null && faixaTempo != null;
                } else if (s == sliderFoco) {
                    focoManual = focoMaximo > 0f;
                } else if (s == sliderBranco) {
                    brancoManual = true;
                }
                atualizarRotulos();
            }

            @Override
            public void onStartTrackingTouch(SeekBar s) {
            }

            @Override
            public void onStopTrackingTouch(SeekBar s) {
                repetirPreview();
            }
        };
        sliderIso.setOnSeekBarChangeListener(ouvinte);
        sliderTempo.setOnSeekBarChangeListener(ouvinte);
        sliderFoco.setOnSeekBarChangeListener(ouvinte);
        sliderBranco.setOnSeekBarChangeListener(ouvinte);
    }

    // ---- valores manuais a partir dos sliders (escala log onde importa) ----

    private int isoAtual() {
        if (faixaIso == null) {
            return 100;
        }
        double t = sliderIso.getProgress() / 1000.0;
        double iso = faixaIso.getLower() * Math.pow(
                (double) faixaIso.getUpper() / Math.max(1, faixaIso.getLower()), t);
        return (int) Math.round(Math.max(faixaIso.getLower(), Math.min(faixaIso.getUpper(), iso)));
    }

    private long tempoAtualNs() {
        if (faixaTempo == null) {
            return 10_000_000L;
        }
        double t = sliderTempo.getProgress() / 1000.0;
        double tempo = faixaTempo.getLower() * Math.pow(
                (double) faixaTempo.getUpper() / Math.max(1L, faixaTempo.getLower()), t);
        return Math.max(faixaTempo.getLower(), Math.min(faixaTempo.getUpper(), Math.round(tempo)));
    }

    private float focoAtualDioptria() {
        // Slider à direita = perto (dioptria alta); esquerda = infinito (0).
        return focoMaximo * (sliderFoco.getProgress() / 1000f);
    }

    private int brancoAtualKelvin() {
        return 2500 + (int) Math.round(5000.0 * sliderBranco.getProgress() / 1000.0);
    }

    /**
     * Modo AWB preset do HAL mais perto do Kelvin pedido (mesma tabela do
     * Rust em camera.rs), só entre os que o aparelho declara em
     * CONTROL_AWB_AVAILABLE_MODES; -1 = nenhum preset declarado.
     *
     * Preset, e não COLOR_CORRECTION_GAINS soltos: ganho manual exige
     * COLOR_CORRECTION_MODE_TRANSFORM_MATRIX junto de uma
     * COLOR_CORRECTION_TRANSFORM coerente com o sensor. Sem a matriz (era o
     * caso: ganhos setados, transform nunca), o HAL aplica matriz
     * ausente/identidade, o verde some e o preview fica roxo/magenta —
     * confirmado em aparelho real. No preset quem aplica matriz+ganhos é o
     * HAL, calibrados pro sensor; o Kelvin vira aproximação em degraus
     * (o rótulo já diz "manual, aproximado").
     */
    private int modoBrancoManual(int kelvin) {
        // {Kelvin aproximado do preset, CONTROL_AWB_MODE_*}
        int[][] tabela = {
                {2700, CaptureRequest.CONTROL_AWB_MODE_INCANDESCENT},
                {3200, CaptureRequest.CONTROL_AWB_MODE_WARM_FLUORESCENT},
                {4000, CaptureRequest.CONTROL_AWB_MODE_FLUORESCENT},
                {5500, CaptureRequest.CONTROL_AWB_MODE_DAYLIGHT},
                {6500, CaptureRequest.CONTROL_AWB_MODE_CLOUDY_DAYLIGHT},
                {7500, CaptureRequest.CONTROL_AWB_MODE_SHADE}};
        int[] disponiveis = caracteristicas == null ? null
                : caracteristicas.get(CameraCharacteristics.CONTROL_AWB_AVAILABLE_MODES);
        if (disponiveis == null) {
            return -1;
        }
        int melhor = -1;
        double menorDistancia = Double.MAX_VALUE;
        for (int[] linha : tabela) {
            boolean declarado = false;
            for (int modo : disponiveis) {
                if (modo == linha[1]) {
                    declarado = true;
                    break;
                }
            }
            if (!declarado) {
                continue;
            }
            // Distância em mired (1e6/K): é a escala em que branco muda
            // por igual, Kelvin cru pesa demais no extremo frio.
            double distancia = Math.abs(1_000_000.0 / kelvin - 1_000_000.0 / linha[0]);
            if (distancia < menorDistancia) {
                menorDistancia = distancia;
                melhor = linha[1];
            }
        }
        return melhor;
    }

    private String tempoLegivel(long ns) {
        double segundos = ns / 1e9;
        if (segundos >= 1.0) {
            return String.format(Locale.ROOT, "%.1fs", segundos);
        }
        return "1/" + Math.max(1, Math.round(1.0 / segundos));
    }

    private void atualizarRotulos() {
        runOnUiThread(() -> {
            rotuloIso.setText(faixaIso == null
                    ? "ISO manual: não neste aparelho"
                    : "ISO " + isoAtual() + (exposicaoManual ? " (manual)" : " (automático)"));
            rotuloTempo.setText(faixaTempo == null
                    ? "Tempo manual: não neste aparelho"
                    : "Tempo " + tempoLegivel(tempoAtualNs()) + (exposicaoManual ? " (manual)" : " (automático)"));
            rotuloFoco.setText(focoMaximo <= 0f
                    ? "Foco manual: não neste aparelho"
                    : "Foco " + (focoManual
                            ? (focoAtualDioptria() < 0.05f ? "infinito" : String.format(Locale.ROOT, "%.1f m", 1.0 / focoAtualDioptria()))
                            : "automático"));
            // Automático não mostra Kelvin: nenhum valor do slider está
            // sendo aplicado (o "5500 K (automático)" fazia parecer que sim).
            rotuloBranco.setText(brancoManual
                    ? "Branco " + brancoAtualKelvin() + " K (manual, aproximado)"
                    : "Branco automático");
            sliderIso.setEnabled(faixaIso != null);
            sliderTempo.setEnabled(faixaTempo != null);
            sliderFoco.setEnabled(focoMaximo > 0f);
        });
    }

    // ---- ciclo da câmera ----

    private void preparar() {
        if (preparado) {
            return;
        }
        preparado = true;
        thread = new HandlerThread("lightforge-camera");
        thread.start();
        fundo = new Handler(thread.getLooper());
        try {
            List<String> lista = new ArrayList<>();
            for (String id : gerente.getCameraIdList()) {
                CameraCharacteristics c = gerente.getCameraCharacteristics(id);
                Integer lente = c.get(CameraCharacteristics.LENS_FACING);
                if (lente != null && lente == CameraCharacteristics.LENS_FACING_BACK) {
                    lista.add(0, id); // traseira primeiro
                } else {
                    lista.add(id);
                }
            }
            cameras = lista.toArray(new String[0]);
        } catch (CameraAccessException | RuntimeException e) {
            cameras = new String[0];
        }
        if (cameras.length == 0) {
            terminar(new String[0], "sem-camera", "");
            return;
        }
        if (preview.isAvailable()) {
            abrirCamera();
        } else {
            preview.setSurfaceTextureListener(new TextureView.SurfaceTextureListener() {
                @Override
                public void onSurfaceTextureAvailable(SurfaceTexture s, int w, int h) {
                    abrirCamera();
                }

                @Override
                public void onSurfaceTextureSizeChanged(SurfaceTexture s, int w, int h) {
                }

                @Override
                public boolean onSurfaceTextureDestroyed(SurfaceTexture s) {
                    return true;
                }

                @Override
                public void onSurfaceTextureUpdated(SurfaceTexture s) {
                }
            });
        }
    }

    private void abrirCamera() {
        if (terminou || cameras.length == 0) {
            return;
        }
        cameraId = cameras[indiceCamera % cameras.length];
        try {
            caracteristicas = gerente.getCameraCharacteristics(cameraId);
            int[] capacidades = caracteristicas.get(
                    CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES);
            temRaw = false;
            if (capacidades != null) {
                for (int cap : capacidades) {
                    if (cap == CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES_RAW) {
                        temRaw = true;
                        break;
                    }
                }
            }
            faixaIso = caracteristicas.get(CameraCharacteristics.SENSOR_INFO_SENSITIVITY_RANGE);
            faixaTempo = caracteristicas.get(CameraCharacteristics.SENSOR_INFO_EXPOSURE_TIME_RANGE);
            Float foco = caracteristicas.get(CameraCharacteristics.LENS_INFO_MINIMUM_FOCUS_DISTANCE);
            focoMaximo = foco == null ? 0f : foco;
            StreamConfigurationMap mapa = caracteristicas.get(
                    CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP);
            if (mapa == null) {
                terminar(new String[0], "sem-camera", "");
                return;
            }
            Size jpeg = maior(mapa.getOutputSizes(ImageFormat.JPEG));
            Size raw = temRaw ? maior(mapa.getOutputSizes(ImageFormat.RAW_SENSOR)) : null;
            temRaw = raw != null;
            if (jpeg == null) {
                terminar(new String[0], "sem-camera", "");
                return;
            }
            leitorJpeg = ImageReader.newInstance(jpeg.getWidth(), jpeg.getHeight(),
                    ImageFormat.JPEG, 2);
            leitorJpeg.setOnImageAvailableListener(leitor -> {
                imagemJpeg = leitor.acquireLatestImage();
                tentarFinalizarCaptura();
            }, fundo);
            if (temRaw) {
                leitorRaw = ImageReader.newInstance(raw.getWidth(), raw.getHeight(),
                        ImageFormat.RAW_SENSOR, 2);
                leitorRaw.setOnImageAvailableListener(leitor -> {
                    imagemRaw = leitor.acquireLatestImage();
                    tentarFinalizarCaptura();
                }, fundo);
            }
            runOnUiThread(() -> {
                status.setText(temRaw
                        ? "RAW/DNG disponível neste aparelho: a foto sai em DNG + JPEG."
                        : "Este aparelho não libera RAW/DNG para apps: a foto sai só em JPEG.");
                atualizarRotulos();
            });
            gerente.openCamera(cameraId, new CameraDevice.StateCallback() {
                @Override
                public void onOpened(CameraDevice camera) {
                    aparelho = camera;
                    criarSessao();
                }

                @Override
                public void onDisconnected(CameraDevice camera) {
                    camera.close();
                    if (!capturando) {
                        terminar(new String[0], "camera-ocupada", "");
                    }
                }

                @Override
                public void onError(CameraDevice camera, int erro) {
                    camera.close();
                    terminar(new String[0], "camera-ocupada", "erro " + erro);
                }
            }, fundo);
        } catch (CameraAccessException e) {
            terminar(new String[0], "camera-ocupada", String.valueOf(e.getMessage()));
        } catch (SecurityException e) {
            terminar(new String[0], "permissao-negada", "");
        } catch (RuntimeException e) {
            terminar(new String[0], "erro-captura", String.valueOf(e.getMessage()));
        }
    }

    private static Size maior(Size[] tamanhos) {
        if (tamanhos == null || tamanhos.length == 0) {
            return null;
        }
        Size melhor = tamanhos[0];
        for (Size s : tamanhos) {
            if ((long) s.getWidth() * s.getHeight() > (long) melhor.getWidth() * melhor.getHeight()) {
                melhor = s;
            }
        }
        return melhor;
    }

    private void criarSessao() {
        try {
            SurfaceTexture textura = preview.getSurfaceTexture();
            if (textura == null) {
                terminar(new String[0], "erro-captura", "preview indisponível");
                return;
            }
            textura.setDefaultBufferSize(1280, 720);
            Surface superficiePreview = new Surface(textura);
            List<Surface> saidas = new ArrayList<>();
            saidas.add(superficiePreview);
            saidas.add(leitorJpeg.getSurface());
            if (temRaw && leitorRaw != null) {
                saidas.add(leitorRaw.getSurface());
            }
            aparelho.createCaptureSession(saidas, new CameraCaptureSession.StateCallback() {
                @Override
                public void onConfigured(CameraCaptureSession s) {
                    sessao = s;
                    repetirPreview();
                }

                @Override
                public void onConfigureFailed(CameraCaptureSession s) {
                    terminar(new String[0], "erro-captura", "sessão recusada pelo aparelho");
                }
            }, fundo);
        } catch (CameraAccessException | RuntimeException e) {
            terminar(new String[0], "erro-captura", String.valueOf(e.getMessage()));
        }
    }

    private void aplicarManuais(CaptureRequest.Builder pedido) {
        if (exposicaoManual && faixaIso != null && faixaTempo != null) {
            pedido.set(CaptureRequest.CONTROL_AE_MODE, CaptureRequest.CONTROL_AE_MODE_OFF);
            pedido.set(CaptureRequest.SENSOR_SENSITIVITY, isoAtual());
            pedido.set(CaptureRequest.SENSOR_EXPOSURE_TIME, tempoAtualNs());
        } else {
            pedido.set(CaptureRequest.CONTROL_AE_MODE, CaptureRequest.CONTROL_AE_MODE_ON);
        }
        if (focoManual && focoMaximo > 0f) {
            pedido.set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_OFF);
            pedido.set(CaptureRequest.LENS_FOCUS_DISTANCE, focoAtualDioptria());
        } else {
            pedido.set(CaptureRequest.CONTROL_AF_MODE,
                    CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE);
        }
        // Branco: automático de verdade, ou preset do HAL quando o usuário
        // mexe no slider — nunca ganhos forçados sem matriz (preview roxo
        // em aparelho real). Tudo explícito em todo pedido, sem confiar no
        // template nem no HAL limpar estado anterior: CONTROL_MODE_AUTO é
        // o interruptor geral do 3A (sem ele os modos individuais podem
        // ser ignorados), AWB destravado, correção de cor do HAL em
        // HIGH_QUALITY (FAST pode reusar a matriz do frame anterior) e
        // ganhos/transform removidos do pedido (set null apaga a chave).
        pedido.set(CaptureRequest.CONTROL_MODE, CaptureRequest.CONTROL_MODE_AUTO);
        int modoPreset = brancoManual ? modoBrancoManual(brancoAtualKelvin()) : -1;
        if (modoPreset >= 0) {
            pedido.set(CaptureRequest.CONTROL_AWB_LOCK, false);
            pedido.set(CaptureRequest.CONTROL_AWB_MODE, modoPreset);
        } else if (brancoManual) {
            // Aparelho sem preset de branco declarado: trava o AWB atual
            // (se ele declarar trava) em vez de forçar ganho sem matriz.
            Boolean trava = caracteristicas == null ? null
                    : caracteristicas.get(CameraCharacteristics.CONTROL_AWB_LOCK_AVAILABLE);
            pedido.set(CaptureRequest.CONTROL_AWB_MODE, CaptureRequest.CONTROL_AWB_MODE_AUTO);
            pedido.set(CaptureRequest.CONTROL_AWB_LOCK, trava != null && trava);
        } else {
            pedido.set(CaptureRequest.CONTROL_AWB_LOCK, false);
            pedido.set(CaptureRequest.CONTROL_AWB_MODE, CaptureRequest.CONTROL_AWB_MODE_AUTO);
        }
        pedido.set(CaptureRequest.COLOR_CORRECTION_MODE,
                CaptureRequest.COLOR_CORRECTION_MODE_HIGH_QUALITY);
        pedido.set(CaptureRequest.COLOR_CORRECTION_GAINS, null);
        pedido.set(CaptureRequest.COLOR_CORRECTION_TRANSFORM, null);
    }

    private void repetirPreview() {
        if (sessao == null || aparelho == null || preview.getSurfaceTexture() == null) {
            return;
        }
        try {
            CaptureRequest.Builder pedido =
                    aparelho.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW);
            pedido.addTarget(new Surface(preview.getSurfaceTexture()));
            aplicarManuais(pedido);
            sessao.setRepeatingRequest(pedido.build(), null, fundo);
        } catch (CameraAccessException | RuntimeException ignorado) {
            // Preview é melhor esforço; a captura reporta erro de verdade.
        }
    }

    private int orientacaoJpeg() {
        Integer sensor = caracteristicas.get(CameraCharacteristics.SENSOR_ORIENTATION);
        int rotacao = android.os.Build.VERSION.SDK_INT >= 30 && getDisplay() != null
                ? getDisplay().getRotation()
                : getWindowManager().getDefaultDisplay().getRotation();
        int graus = 0;
        switch (rotacao) {
            case Surface.ROTATION_90: graus = 90; break;
            case Surface.ROTATION_180: graus = 180; break;
            case Surface.ROTATION_270: graus = 270; break;
            default: graus = 0; break;
        }
        int base = sensor == null ? 90 : sensor;
        Integer lente = caracteristicas.get(CameraCharacteristics.LENS_FACING);
        if (lente != null && lente == CameraCharacteristics.LENS_FACING_FRONT) {
            return (base + graus) % 360;
        }
        return (base - graus + 360) % 360;
    }

    private void capturar() {
        if (capturando || sessao == null || aparelho == null) {
            return;
        }
        capturando = true;
        botaoCapturar.setEnabled(false);
        status.setText("Fotografando…");
        carimbo = new SimpleDateFormat("yyyyMMdd-HHmmss", Locale.ROOT).format(new Date());
        imagemJpeg = null;
        imagemRaw = null;
        resultadoCaptura = null;
        try {
            CaptureRequest.Builder pedido =
                    aparelho.createCaptureRequest(CameraDevice.TEMPLATE_STILL_CAPTURE);
            pedido.addTarget(leitorJpeg.getSurface());
            if (temRaw && leitorRaw != null) {
                pedido.addTarget(leitorRaw.getSurface());
            }
            aplicarManuais(pedido);
            pedido.set(CaptureRequest.JPEG_ORIENTATION, orientacaoJpeg());
            pedido.set(CaptureRequest.JPEG_QUALITY, (byte) 95);
            sessao.capture(pedido.build(), new CameraCaptureSession.CaptureCallback() {
                @Override
                public void onCaptureCompleted(CameraCaptureSession s, CaptureRequest r,
                                               TotalCaptureResult resultado) {
                    resultadoCaptura = resultado;
                    tentarFinalizarCaptura();
                }

                @Override
                public void onCaptureFailed(CameraCaptureSession s, CaptureRequest r,
                                            android.hardware.camera2.CaptureFailure falha) {
                    terminar(new String[0], "erro-captura", "falha " + falha.getReason());
                }
            }, fundo);
            // Rede de segurança: HAL que nunca entrega não prende a tela.
            fundo.postDelayed(() -> {
                if (capturando && !terminou) {
                    tentarFinalizarCaptura();
                    if (capturando && !terminou) {
                        terminar(new String[0], "erro-captura", "a câmera não entregou a foto");
                    }
                }
            }, 20_000);
        } catch (CameraAccessException | RuntimeException e) {
            terminar(new String[0], "erro-captura", String.valueOf(e.getMessage()));
        }
    }

    /** Escreve DNG/JPEG quando as peças chegam; roda na thread de fundo. */
    private synchronized void tentarFinalizarCaptura() {
        if (!capturando || terminou || imagemJpeg == null) {
            return;
        }
        if (temRaw && (imagemRaw == null || resultadoCaptura == null)) {
            return; // espera o RAW + resultado (timeout cobre HAL mudo)
        }
        capturando = false;
        List<String> caminhos = new ArrayList<>();
        String codigo;
        File pasta = new File(new File(getFilesDir(), "biblioteca"), "tmp");
        //noinspection ResultOfMethodCallIgnored
        pasta.mkdirs();
        File arquivoJpeg = new File(pasta, "Lightforge-" + carimbo + ".jpg");
        boolean jpegOk = escreverJpeg(imagemJpeg, arquivoJpeg);
        if (jpegOk) {
            caminhos.add(arquivoJpeg.getAbsolutePath());
        }
        boolean dngOk = false;
        if (temRaw && imagemRaw != null && resultadoCaptura != null) {
            File arquivoDng = new File(pasta, "Lightforge-" + carimbo + ".dng");
            dngOk = escreverDng(imagemRaw, resultadoCaptura, arquivoDng);
            if (dngOk) {
                caminhos.add(arquivoDng.getAbsolutePath());
            }
        }
        fecharImagens();
        if (caminhos.isEmpty()) {
            terminar(new String[0], "erro-captura", "não consegui gravar a foto");
            return;
        }
        if (dngOk && jpegOk) {
            codigo = "ok-dng-jpeg";
        } else if (dngOk) {
            codigo = "ok-so-dng";
        } else if (!temRaw) {
            codigo = "ok-so-jpeg-sem-raw";
        } else {
            codigo = "ok-so-jpeg-raw-falhou";
        }
        terminar(caminhos.toArray(new String[0]), codigo, "");
    }

    private boolean escreverJpeg(Image imagem, File destino) {
        try {
            ByteBuffer buffer = imagem.getPlanes()[0].getBuffer();
            byte[] bytes = new byte[buffer.remaining()];
            buffer.get(bytes);
            try (FileOutputStream saida = new FileOutputStream(destino)) {
                saida.write(bytes);
                saida.getFD().sync();
            }
            return destino.length() > 0;
        } catch (IOException | RuntimeException e) {
            //noinspection ResultOfMethodCallIgnored
            destino.delete();
            return false;
        }
    }

    private boolean escreverDng(Image imagem, CaptureResult resultado, File destino) {
        try (DngCreator criador = new DngCreator(caracteristicas, resultado);
             FileOutputStream saida = new FileOutputStream(destino)) {
            criador.setOrientation(orientacaoExif());
            criador.writeImage(saida, imagem);
            saida.getFD().sync();
            return destino.length() > 0;
        } catch (IOException | RuntimeException e) {
            //noinspection ResultOfMethodCallIgnored
            destino.delete();
            return false;
        }
    }

    private int orientacaoExif() {
        switch (orientacaoJpeg()) {
            case 90: return 6;  // ORIENTATION_ROTATE_90
            case 180: return 3; // ORIENTATION_ROTATE_180
            case 270: return 8; // ORIENTATION_ROTATE_270
            default: return 1;  // ORIENTATION_NORMAL
        }
    }

    private void fecharImagens() {
        if (imagemJpeg != null) {
            imagemJpeg.close();
            imagemJpeg = null;
        }
        if (imagemRaw != null) {
            imagemRaw.close();
            imagemRaw = null;
        }
    }

    private void fecharAparelho() {
        try {
            if (sessao != null) {
                sessao.close();
                sessao = null;
            }
            if (aparelho != null) {
                aparelho.close();
                aparelho = null;
            }
            if (leitorJpeg != null) {
                leitorJpeg.close();
                leitorJpeg = null;
            }
            if (leitorRaw != null) {
                leitorRaw.close();
                leitorRaw = null;
            }
        } catch (RuntimeException ignorado) {
            // Fechar é melhor esforço; o processo não cai por isso.
        }
    }

    private void terminar(String[] caminhos, String codigo, String detalhe) {
        if (terminou) {
            return;
        }
        terminou = true;
        Intent resultado = new Intent();
        resultado.putExtra(EXTRA_CAMINHOS, caminhos);
        resultado.putExtra(EXTRA_CODIGO, codigo);
        resultado.putExtra(EXTRA_DETALHE, detalhe == null ? "" : detalhe);
        setResult(caminhos.length > 0 ? RESULT_OK : RESULT_CANCELED, resultado);
        finish();
    }

    @Override
    protected void onResume() {
        super.onResume();
        // Voltou do fundo (onPause fechou o aparelho): reabre, senão o
        // preview fica morto e Fotografar não faz nada.
        if (preparado && !terminou && aparelho == null && cameras.length > 0
                && preview.isAvailable()
                && checkSelfPermission(Manifest.permission.CAMERA)
                        == PackageManager.PERMISSION_GRANTED) {
            abrirCamera();
        }
    }

    @Override
    protected void onPause() {
        fecharAparelho();
        super.onPause();
    }

    @Override
    protected void onDestroy() {
        fecharAparelho();
        fecharImagens();
        if (thread != null) {
            thread.quitSafely();
        }
        super.onDestroy();
    }

}
