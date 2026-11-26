import { CheckCircle2, Clock, ShieldAlert } from 'lucide-react';
import type { SystemBootReadiness } from '../types/domain';
import styles from './ReadinessTracker.module.css';

export interface ReadinessTrackerProps {
  readiness: SystemBootReadiness;
  consoleSlug?: string;
}

export function ReadinessTracker({ readiness, consoleSlug = 'ps3' }: ReadinessTrackerProps) {
  const isXbox360 = consoleSlug === 'xbox360';
  const heading = isXbox360
    ? 'Dashboard Parcial (dash.xex · Opcional — 4 Estágios)'
    : 'Prontidão de Boot Autêntico (4 Estágios Independentes)';
  const stage1Title = isXbox360 ? '1. Arquivo dash.xex (XEX2)' : '1. Pacote de Firmware';
  const stage1Ok = isXbox360 ? 'dash.xex (XEX2) validado' : 'PS3UPDAT.PUP validado';
  const stage2Title = isXbox360 ? '2. Presença no Disco' : '2. Arquivos de Sistema';
  const stage2Ok = isXbox360 ? 'dash.xex presente' : 'vsh.self e dev_hdd0 presentes';
  const stage2Pending = isXbox360 ? 'Opcional (jogos diretos ativos)' : 'Arquivos ausentes';
  const stage3Pending = isXbox360 ? 'Indisponível (sem dash.xex)' : 'Bloqueado (sem vsh.self)';
  const stage4Title = isXbox360 ? '4. Confirmação Runtime (dash.xex)' : '4. Confirmação Runtime do XMB';
  const stage4Pending = isXbox360 ? 'Não confirmado (Fase 5)' : 'Não confirmado (Fase 3)';

  return (
    <section className={styles.panel} aria-label="Diagnóstico de prontidão em 4 estágios">
      <h3 className={styles.heading}>{heading}</h3>

      <ol className={styles.list}>
        <li className={styles.stage}>
          <div className={styles.stageHeader}>
            <span>{stage1Title}</span>
            {readiness.firmwarePackageValidated ? (
              <CheckCircle2 size={15} className={styles.ok} aria-hidden="true" />
            ) : (
              <Clock size={15} className={styles.pending} aria-hidden="true" />
            )}
          </div>
          <div
            className={`${styles.stageValue} ${
              readiness.firmwarePackageValidated ? styles.ok : styles.pending
            }`}
          >
            {readiness.firmwarePackageValidated ? stage1Ok : 'Não validado'}
          </div>
        </li>

        <li className={styles.stage}>
          <div className={styles.stageHeader}>
            <span>{stage2Title}</span>
            {readiness.systemFilesPresent ? (
              <CheckCircle2 size={15} className={styles.ok} aria-hidden="true" />
            ) : (
              <Clock size={15} className={styles.pending} aria-hidden="true" />
            )}
          </div>
          <div
            className={`${styles.stageValue} ${
              readiness.systemFilesPresent ? styles.ok : styles.pending
            }`}
          >
            {readiness.systemFilesPresent ? stage2Ok : stage2Pending}
          </div>
        </li>

        <li className={styles.stage}>
          <div className={styles.stageHeader}>
            <span>3. Comando Seguro Gerado</span>
            {readiness.commandBuildable ? (
              <CheckCircle2 size={15} className={styles.ok} aria-hidden="true" />
            ) : (
              <Clock size={15} className={styles.pending} aria-hidden="true" />
            )}
          </div>
          <div
            className={`${styles.stageValue} ${
              readiness.commandBuildable ? styles.ok : styles.pending
            }`}
          >
            {readiness.commandBuildable ? 'Pronto (sem shell)' : stage3Pending}
          </div>
        </li>

        <li className={styles.stage}>
          <div className={styles.stageHeader}>
            <span>{stage4Title}</span>
            {readiness.xmbRuntimeConfirmed ? (
              <CheckCircle2 size={15} className={styles.ok} aria-hidden="true" />
            ) : (
              <ShieldAlert size={15} className={styles.unconfirmed} aria-hidden="true" />
            )}
          </div>
          <div
            className={`${styles.stageValue} ${
              readiness.xmbRuntimeConfirmed ? styles.ok : styles.unconfirmed
            }`}
          >
            {readiness.xmbRuntimeConfirmed ? 'Confirmado em execução' : stage4Pending}
          </div>
        </li>
      </ol>

      {readiness.generatedCommand ? (
        <div className={styles.commandBox} aria-label="Comando seguro preparado">
          <code>
            {readiness.generatedCommand.executable}{' '}
            {readiness.generatedCommand.args.map((a) => `"${a}"`).join(' ')}
          </code>
        </div>
      ) : null}

      {readiness.notes.length > 0 ? (
        <ul className={styles.notes}>
          {readiness.notes.map((note) => (
            <li key={note}>{note}</li>
          ))}
        </ul>
      ) : null}
    </section>
  );
}
