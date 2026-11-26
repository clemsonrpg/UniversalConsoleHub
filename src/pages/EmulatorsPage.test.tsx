import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { EmulatorInspectionDto, EmulatorRecord, Rpcs3InspectionDto } from '../types/domain';
import { EmulatorsPage } from './EmulatorsPage';

const emulators: EmulatorRecord[] = [
  {
    id: 'emu-rpcs3',
    slug: 'rpcs3',
    name: 'RPCS3',
    consoleId: 'console-ps3',
    consoleSlug: 'ps3',
    executablePath: null,
    configPath: null,
    detectedVersion: null,
    integrationPhase: 'phase_3_playable',
    capabilities: {
      supportedStates: ['FULL_SYSTEM_BOOT', 'ORIGINAL_DASHBOARD', 'DIRECT_GAME_ONLY'],
      features: [],
    },
  },
  {
    id: 'emu-xenia-canary',
    slug: 'xenia-canary',
    name: 'Xenia Canary',
    consoleId: 'console-xbox360',
    consoleSlug: 'xbox360',
    executablePath: null,
    configPath: null,
    detectedVersion: null,
    integrationPhase: 'phase_5_live',
    capabilities: {
      supportedStates: ['DIRECT_GAME_ONLY', 'PARTIAL_DASHBOARD'],
      features: [],
    },
  },
];

const rpcs3Inspection: Rpcs3InspectionDto = {
  configured: false,
  installation: null,
  readiness: null,
  diagnostic: 'RPCS3 ainda não configurado.',
};

const xeniaInspection: EmulatorInspectionDto = {
  emulatorSlug: 'xenia-canary',
  consoleSlug: 'xbox360',
  configured: false,
  installation: null,
  readiness: null,
  diagnostic:
    'Xenia Canary ainda não configurado. Informe o caminho local do xenia_canary.exe para jogar títulos Xbox 360 (.xex, .iso, .zar e GOD/XBLA) diretamente.',
};

describe('EmulatorsPage (Multi-Emulator PS3 + Xbox 360 Xenia Canary)', () => {
  it('switches to Xbox 360 · Xenia Canary, saves executable, validates optional dash.xex, and preserves RPCS3 setup', async () => {
    const onConfigureEmulator = vi.fn().mockResolvedValue(undefined);
    const onInspectRpcs3 = vi.fn().mockResolvedValue(undefined);
    const onInspectEmulator = vi.fn().mockResolvedValue(undefined);
    const onRegisterFirmware = vi.fn().mockResolvedValue(undefined);

    render(
      <EmulatorsPage
        emulators={emulators}
        firmwareRecords={[]}
        rpcs3Inspection={rpcs3Inspection}
        emulatorInspections={{
          rpcs3: { emulatorSlug: 'rpcs3', consoleSlug: 'ps3', ...rpcs3Inspection },
          'xenia-canary': xeniaInspection,
        }}
        onConfigureEmulator={onConfigureEmulator}
        onInspectRpcs3={onInspectRpcs3}
        onInspectEmulator={onInspectEmulator}
        onRegisterFirmware={onRegisterFirmware}
      />
    );

    // Default tab preserves RPCS3 setup labels for Phase 1-4 compatibility
    expect(screen.getByLabelText(/Caminho local do rpcs3\.exe/i)).toBeInTheDocument();

    // Switch to Xbox 360 · Xenia Canary
    fireEvent.click(screen.getByRole('tab', { name: /Xbox 360 · Xenia Canary/i }));

    const exeInput = screen.getByLabelText(/Caminho local do xenia_canary\.exe/i);
    fireEvent.change(exeInput, { target: { value: 'D:\\Emulators\\Xenia\\xenia_canary.exe' } });
    fireEvent.click(screen.getByRole('button', { name: /Validar e Salvar Xenia Canary/i }));

    await waitFor(() =>
      expect(onConfigureEmulator).toHaveBeenCalledWith(
        'xenia-canary',
        'D:\\Emulators\\Xenia\\xenia_canary.exe'
      )
    );

    const dashInput = screen.getByLabelText(/Validar dash\.xex \(Opcional/i);
    fireEvent.change(dashInput, { target: { value: 'D:\\Emulators\\Xenia\\dash.xex' } });
    fireEvent.click(screen.getByRole('button', { name: /Validar dash\.xex/i }));

    await waitFor(() =>
      expect(onRegisterFirmware).toHaveBeenCalledWith(
        'xbox360',
        'xenia-canary',
        'D:\\Emulators\\Xenia\\dash.xex'
      )
    );

    fireEvent.click(screen.getByRole('button', { name: /Reinspecionar Disco/i }));
    await waitFor(() => expect(onInspectEmulator).toHaveBeenCalledWith('xenia-canary'));
  });

  it('shows honest error feedback when an invalid non-XEX2 file is submitted as dash.xex', async () => {
    const onRegisterFirmware = vi.fn().mockResolvedValue({
      id: 'fw-bad',
      consoleSlug: 'xbox360',
      emulatorSlug: 'xenia-canary',
      fileRole: 'system_firmware_package',
      filePath: 'D:\\bad.xex',
      fileSizeBytes: 128,
      sha256: '0'.repeat(64),
      validationStatus: 'unrecognized_xex2_header',
      notes: 'Cabeçalho XEX2 não encontrado nos primeiros 4 bytes.',
      validatedAt: '2026-11-26T12:00:00Z',
    });

    render(
      <EmulatorsPage
        emulators={emulators}
        firmwareRecords={[]}
        rpcs3Inspection={rpcs3Inspection}
        emulatorInspections={{ 'xenia-canary': xeniaInspection }}
        onConfigureEmulator={async () => {}}
        onInspectRpcs3={async () => {}}
        onRegisterFirmware={onRegisterFirmware}
      />
    );

    fireEvent.click(screen.getByRole('tab', { name: /Xbox 360 · Xenia Canary/i }));
    fireEvent.change(screen.getByLabelText(/Validar dash\.xex \(Opcional/i), {
      target: { value: 'D:\\bad.xex' },
    });
    fireEvent.click(screen.getByRole('button', { name: /Validar dash\.xex/i }));

    await waitFor(() =>
      expect(screen.getByText(/Cabeçalho XEX2 não encontrado/i)).toBeInTheDocument()
    );
    expect(
      screen.queryByText(/O botão Dashboard Parcial \(dash\.xex\) agora fica disponível/i)
    ).not.toBeInTheDocument();
  });
});
