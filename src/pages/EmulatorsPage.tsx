import { useState, type FormEvent } from 'react';
import { CapabilityBadge } from '../components/CapabilityBadge';
import { FilePathField } from '../components/FilePathField';
import { ReadinessTracker } from '../components/ReadinessTracker';
import type {
  EmulatorInspectionDto,
  EmulatorRecord,
  FirmwareRecordDto,
  Rpcs3InspectionDto,
} from '../types/domain';
import {
  formatFirmwareValidationStatus,
  formatIntegrationStage,
} from '../utils/formatters';
import styles from './Pages.module.css';

export interface EmulatorsPageProps {
  emulators: EmulatorRecord[];
  firmwareRecords: FirmwareRecordDto[];
  rpcs3Inspection: Rpcs3InspectionDto;
  emulatorInspections?: Record<string, EmulatorInspectionDto>;
  onConfigureEmulator: (slug: string, exePath: string) => Promise<void>;
  onInspectRpcs3: () => Promise<void>;
  onInspectEmulator?: (slug: string) => Promise<void>;
  onRegisterFirmware: (
    consoleSlug: string,
    emulatorSlug: string,
    filePath: string
  ) => Promise<FirmwareRecordDto | void>;
}

type ConfigurableEmulatorTab = 'rpcs3' | 'xenia-canary';

export function EmulatorsPage({
  emulators,
  firmwareRecords,
  rpcs3Inspection,
  emulatorInspections,
  onConfigureEmulator,
  onInspectRpcs3,
  onInspectEmulator,
  onRegisterFirmware,
}: EmulatorsPageProps) {
  const [activeTab, setActiveTab] = useState<ConfigurableEmulatorTab>('rpcs3');

  const rpcs3 = emulators.find((e) => e.slug === 'rpcs3');
  const latestPs3Firmware = firmwareRecords.find(
    (f) => f.consoleSlug === 'ps3' && f.emulatorSlug === 'rpcs3'
  );
  const xenia = emulators.find((e) => e.slug === 'xenia-canary');
  const latestXbox360Dash = firmwareRecords.find(
    (f) => f.consoleSlug === 'xbox360' && f.emulatorSlug === 'xenia-canary'
  );

  const [rpcs3Path, setRpcs3Path] = useState(rpcs3?.executablePath ?? '');
  const [firmwarePath, setFirmwarePath] = useState(latestPs3Firmware?.filePath ?? '');
  const [xeniaPath, setXeniaPath] = useState(xenia?.executablePath ?? '');
  const [dashXexPath, setDashXexPath] = useState(latestXbox360Dash?.filePath ?? '');
  const [feedback, setFeedback] = useState<{ kind: 'ok' | 'err'; text: string } | null>(null);
  const [busy, setBusy] = useState(false);

  const xeniaInspection: EmulatorInspectionDto = emulatorInspections?.['xenia-canary'] ?? {
    emulatorSlug: 'xenia-canary',
    consoleSlug: 'xbox360',
    configured: Boolean(xenia?.executablePath),
    installation: null,
    readiness: null,
    diagnostic: xenia?.executablePath
      ? 'Xenia Canary configurado localmente. Clique em Reinspecionar Disco para atualizar o diagnóstico.'
      : 'Xenia Canary ainda não configurado. Informe o caminho local do xenia_canary.exe para jogar títulos Xbox 360 (.xex, .iso, .zar e GOD/XBLA) diretamente.',
  };

  const handleSaveRpcs3 = async (event: FormEvent) => {
    event.preventDefault();
    setFeedback(null);
    setBusy(true);
    try {
      await onConfigureEmulator('rpcs3', rpcs3Path);
      setFeedback({
        kind: 'ok',
        text: 'Caminho do RPCS3 validado e salvo. Diagnóstico de 4 estágios atualizado.',
      });
    } catch (err) {
      setFeedback({ kind: 'err', text: String(err) });
    } finally {
      setBusy(false);
    }
  };

  const handleValidateFirmware = async (event: FormEvent) => {
    event.preventDefault();
    setFeedback(null);
    setBusy(true);
    try {
      const rec = await onRegisterFirmware('ps3', 'rpcs3', firmwarePath);
      if (rec && rec.validationStatus !== 'package_header_and_hash_validated') {
        setFeedback({
          kind: 'err',
          text:
            rec.notes ||
            'Cabeçalho SCEUF não reconhecido. Forneça um arquivo PS3UPDAT.PUP legítimo.',
        });
      } else {
        setFeedback({
          kind: 'ok',
          text: 'Firmware validado localmente via SHA-256 e salvo no banco. Para habilitar o boot do PS3 XMB, instale este .PUP dentro do RPCS3 (File → Install Firmware) e clique em Reinspecionar Disco.',
        });
      }
    } catch (err) {
      setFeedback({ kind: 'err', text: String(err) });
    } finally {
      setBusy(false);
    }
  };

  const handleReinspectRpcs3 = async () => {
    setFeedback(null);
    setBusy(true);
    try {
      await onInspectRpcs3();
      setFeedback({ kind: 'ok', text: 'Inspeção local do RPCS3 atualizada.' });
    } catch (err) {
      setFeedback({ kind: 'err', text: String(err) });
    } finally {
      setBusy(false);
    }
  };

  const handleSaveXenia = async (event: FormEvent) => {
    event.preventDefault();
    setFeedback(null);
    setBusy(true);
    try {
      await onConfigureEmulator('xenia-canary', xeniaPath);
      setFeedback({
        kind: 'ok',
        text: 'Caminho do Xenia Canary validado e salvo. Jogos Xbox 360 (.xex, .iso, .zar e GOD/XBLA) já podem ser iniciados diretamente.',
      });
    } catch (err) {
      setFeedback({ kind: 'err', text: String(err) });
    } finally {
      setBusy(false);
    }
  };

  const handleValidateDashXex = async (event: FormEvent) => {
    event.preventDefault();
    setFeedback(null);
    setBusy(true);
    try {
      const rec = await onRegisterFirmware('xbox360', 'xenia-canary', dashXexPath);
      if (rec && rec.validationStatus !== 'xex2_header_and_hash_validated') {
        setFeedback({
          kind: 'err',
          text:
            rec.notes ||
            'Cabeçalho XEX2 não encontrado. Forneça um arquivo dash.xex legítimo do seu console.',
        });
      } else {
        setFeedback({
          kind: 'ok',
          text: xeniaInspection.configured
            ? 'Arquivo opcional dash.xex validado localmente (cabeçalho XEX2 + SHA-256). O botão Dashboard Parcial (dash.xex) agora fica disponível no ambiente Xbox 360.'
            : 'Arquivo opcional dash.xex validado localmente (cabeçalho XEX2 + SHA-256). Configure o xenia_canary.exe acima para habilitar o botão Dashboard Parcial (dash.xex).',
        });
      }
    } catch (err) {
      setFeedback({ kind: 'err', text: String(err) });
    } finally {
      setBusy(false);
    }
  };

  const handleReinspectXenia = async () => {
    setFeedback(null);
    setBusy(true);
    try {
      if (onInspectEmulator) {
        await onInspectEmulator('xenia-canary');
      } else {
        await onInspectRpcs3();
      }
      setFeedback({ kind: 'ok', text: 'Inspeção local do Xenia Canary atualizada.' });
    } catch (err) {
      setFeedback({ kind: 'err', text: String(err) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className={styles.page}>
      <header className={styles.header}>
        <div>
          <h1 className={styles.title}>Emuladores &amp; Firmware</h1>
          <p className={styles.subtitle}>
            O Universal Console Hub nunca distribui BIOS, NAND, chaves ou firmware proprietário.
            Configure seus próprios executáveis e valide arquivos obtidos legalmente localmente.
          </p>
        </div>
      </header>

      <section className={styles.section}>
        <div
          role="tablist"
          aria-label="Selecionar emulador para configurar"
          className={styles.actionsRow}
          style={{ marginBottom: 14 }}
        >
          <button
            type="button"
            role="tab"
            aria-selected={activeTab === 'rpcs3'}
            className={activeTab === 'rpcs3' ? styles.btnPrimary : styles.btnSecondary}
            onClick={() => {
              setActiveTab('rpcs3');
              setFeedback(null);
            }}
          >
            PlayStation 3 · RPCS3
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={activeTab === 'xenia-canary'}
            className={activeTab === 'xenia-canary' ? styles.btnPrimary : styles.btnSecondary}
            onClick={() => {
              setActiveTab('xenia-canary');
              setFeedback(null);
            }}
          >
            Xbox 360 · Xenia Canary
          </button>
        </div>

        {activeTab === 'rpcs3' ? (
          <>
            <h2 className={styles.sectionTitle}>
              Preparação RPCS3 (PlayStation 3 · Execução Ao Vivo)
            </h2>
            <p className={styles.muted}>{rpcs3Inspection.diagnostic}</p>

            <form onSubmit={handleSaveRpcs3} className={styles.formGrid}>
              <div className={styles.field}>
                <label className={styles.label} htmlFor="rpcs3-exe-path">
                  Caminho local do rpcs3.exe
                </label>
                <FilePathField
                  id="rpcs3-exe-path"
                  mode="file"
                  dialogTitle="Selecionar executável rpcs3.exe"
                  filters={[{ name: 'Executáveis Windows', extensions: ['exe'] }]}
                  required
                  value={rpcs3Path}
                  onChange={setRpcs3Path}
                  placeholder="C:\Emulators\RPCS3\rpcs3.exe"
                  disabled={busy}
                />
              </div>
              <div className={styles.actionsRow} style={{ alignSelf: 'end' }}>
                <button type="submit" className={styles.btnPrimary} disabled={busy}>
                  Validar e Salvar RPCS3
                </button>
                <button
                  type="button"
                  className={styles.btnSecondary}
                  disabled={busy}
                  onClick={() => void handleReinspectRpcs3()}
                >
                  Reinspecionar Disco
                </button>
              </div>
            </form>

            <form onSubmit={handleValidateFirmware} className={styles.formGrid}>
              <div className={styles.field}>
                <label className={styles.label} htmlFor="ps3-pup-path">
                  Validar pacote PS3UPDAT.PUP fornecido pelo usuário (SHA-256 local)
                </label>
                <FilePathField
                  id="ps3-pup-path"
                  mode="file"
                  dialogTitle="Selecionar pacote PS3UPDAT.PUP fornecido pelo usuário"
                  filters={[{ name: 'Firmware PS3', extensions: ['pup', 'PUP'] }]}
                  required
                  value={firmwarePath}
                  onChange={setFirmwarePath}
                  placeholder="C:\Firmware\PS3UPDAT.PUP"
                  disabled={busy}
                />
              </div>
              <div className={styles.actionsRow} style={{ alignSelf: 'end' }}>
                <button type="submit" className={styles.btnSecondary} disabled={busy}>
                  Validar Firmware Local
                </button>
              </div>
            </form>

            {feedback ? (
              <div
                role="status"
                aria-live="polite"
                className={`${styles.banner} ${
                  feedback.kind === 'ok' ? styles.bannerSuccess : styles.bannerError
                }`}
              >
                {feedback.text}
              </div>
            ) : null}

            {rpcs3Inspection.readiness ? (
              <ReadinessTracker readiness={rpcs3Inspection.readiness} consoleSlug="ps3" />
            ) : null}
          </>
        ) : (
          <>
            <h2 className={styles.sectionTitle}>
              Preparação Xenia Canary / Xenia Edge (Xbox 360 · Fase 5 Ao Vivo)
            </h2>
            <p className={styles.muted}>{xeniaInspection.diagnostic}</p>
            <div className={`${styles.banner} ${styles.bannerInfo}`} role="note">
              <strong>Compatível com Xenia Canary e Xenia Edge.</strong> Jogos{' '}
              <code>.xex</code>, <code>.iso</code>, <code>.zar</code> e pacotes <code>GOD/XBLA</code>{' '}
              funcionam assim que o <code>xenia_canary.exe</code> (ou <code>xenia_edge.exe</code>) for
              configurado. Para dashboard original (<code>dash.xex</code>, recomendado Metro{' '}
              <code>2.0.17559.0</code> com arquivos do seu próprio console), o Hub audita o{' '}
              <code>.toml</code> em modo somente leitura e só aplica ajustes recomendados se você
              confirmar explicitamente (sempre criando backup <code>.bak</code> antes).
            </div>

            <form onSubmit={handleSaveXenia} className={styles.formGrid}>
              <div className={styles.field}>
                <label className={styles.label} htmlFor="xenia-exe-path">
                  Caminho local do xenia_canary.exe ou xenia_edge.exe
                </label>
                <FilePathField
                  id="xenia-exe-path"
                  mode="file"
                  dialogTitle="Selecionar executável xenia_canary.exe ou xenia_edge.exe"
                  filters={[{ name: 'Executáveis Windows', extensions: ['exe'] }]}
                  required
                  value={xeniaPath}
                  onChange={setXeniaPath}
                  placeholder="C:\Emulators\Xenia Canary\xenia_canary.exe"
                  disabled={busy}
                />
              </div>
              <div className={styles.actionsRow} style={{ alignSelf: 'end' }}>
                <button type="submit" className={styles.btnPrimary} disabled={busy}>
                  Validar e Salvar Xenia Canary
                </button>
                <button
                  type="button"
                  className={styles.btnSecondary}
                  disabled={busy}
                  onClick={() => void handleReinspectXenia()}
                >
                  Reinspecionar Disco
                </button>
              </div>
            </form>

            <form onSubmit={handleValidateDashXex} className={styles.formGrid}>
              <div className={styles.field}>
                <label className={styles.label} htmlFor="xbox360-dash-path">
                  Validar dash.xex (Opcional · PARTIAL_DASHBOARD · SHA-256 local)
                </label>
                <FilePathField
                  id="xbox360-dash-path"
                  mode="file"
                  dialogTitle="Selecionar arquivo opcional dash.xex fornecido pelo usuário"
                  filters={[{ name: 'Executável Xbox 360', extensions: ['xex', 'XEX'] }]}
                  required
                  value={dashXexPath}
                  onChange={setDashXexPath}
                  placeholder="C:\Emulators\Xenia Canary\dash.xex"
                  disabled={busy}
                />
              </div>
              <div className={styles.actionsRow} style={{ alignSelf: 'end' }}>
                <button type="submit" className={styles.btnSecondary} disabled={busy}>
                  Validar dash.xex
                </button>
              </div>
            </form>

            {feedback ? (
              <div
                role="status"
                aria-live="polite"
                className={`${styles.banner} ${
                  feedback.kind === 'ok' ? styles.bannerSuccess : styles.bannerError
                }`}
              >
                {feedback.text}
              </div>
            ) : null}

            {xeniaInspection.readiness ? (
              <ReadinessTracker readiness={xeniaInspection.readiness} consoleSlug="xbox360" />
            ) : null}
          </>
        )}
      </section>

      <section className={styles.section}>
        <h2 className={styles.sectionTitle}>Catálogo de Emuladores ({emulators.length})</h2>
        <div className={styles.tableWrap}>
          <table className={styles.table}>
            <thead>
              <tr>
                <th scope="col">Emulador</th>
                <th scope="col">Console</th>
                <th scope="col">Estágio</th>
                <th scope="col">Capacidades</th>
                <th scope="col">Executável Configurado</th>
              </tr>
            </thead>
            <tbody>
              {emulators.map((emu) => (
                <tr key={emu.id}>
                  <td>
                    <strong>{emu.name}</strong>
                  </td>
                  <td className={styles.mono}>{emu.consoleSlug.toUpperCase()}</td>
                  <td>{formatIntegrationStage(emu.integrationPhase)}</td>
                  <td>
                    <div className={styles.badgeRow}>
                      {emu.capabilities.supportedStates.map((s) => (
                        <CapabilityBadge key={s} state={s} />
                      ))}
                    </div>
                  </td>
                  <td className={styles.mono}>{emu.executablePath ?? 'Não configurado'}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>

      <section className={styles.section}>
        <h2 className={styles.sectionTitle}>Registros Locais de Firmware ({firmwareRecords.length})</h2>
        {firmwareRecords.length === 0 ? (
          <p className={styles.muted}>Nenhum pacote validado localmente ainda.</p>
        ) : (
          <ul className={styles.list}>
            {firmwareRecords.map((fw) => (
              <li key={fw.id} className={styles.listItem}>
                <div>
                  <div className={styles.mono}>{fw.filePath}</div>
                  <div className={styles.muted}>
                    {fw.consoleSlug.toUpperCase()} ·{' '}
                    {formatFirmwareValidationStatus(fw.validationStatus)} · SHA-256: {fw.sha256}
                  </div>
                </div>
                <span className={styles.mono}>{fw.validatedAt}</span>
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  );
}
